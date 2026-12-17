CREATE TABLE findings (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    title text NOT NULL CHECK (char_length(btrim(title)) BETWEEN 1 AND 160),
    description text NOT NULL CHECK (char_length(btrim(description)) BETWEEN 1 AND 8000),
    category text NOT NULL CHECK (category IN ('infrastructure','security','operations','documentation','other')),
    severity text NOT NULL CHECK (severity IN ('low','medium','high','critical')),
    source text NOT NULL CHECK (source IN ('assessment','inspection','incident','audit','other')),
    source_reference text NOT NULL DEFAULT '', recommended_action text NOT NULL DEFAULT '',
    deadline date, resolution text NOT NULL DEFAULT '', reason text NOT NULL DEFAULT '',
    status text NOT NULL DEFAULT 'open' CHECK (status IN ('open','in_progress','resolved','closed','reopened','cancelled')),
    version integer NOT NULL DEFAULT 1 CHECK (version > 0),
    created_by bigint NOT NULL REFERENCES auth_users(id),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    CHECK (status NOT IN ('resolved','closed') OR btrim(resolution) <> ''),
    CHECK (status NOT IN ('reopened','cancelled') OR btrim(reason) <> '')
);

CREATE FUNCTION governance_risk_class(score integer) RETURNS text
LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE
RETURN CASE WHEN score <= 4 THEN 'low' WHEN score <= 11 THEN 'medium'
            WHEN score <= 19 THEN 'high' ELSE 'critical' END;

CREATE TABLE risks (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    title text NOT NULL CHECK (char_length(btrim(title)) BETWEEN 1 AND 160),
    description text NOT NULL CHECK (char_length(btrim(description)) BETWEEN 1 AND 8000),
    consequences text NOT NULL DEFAULT '', controls text NOT NULL DEFAULT '',
    initial_likelihood integer NOT NULL CHECK (initial_likelihood BETWEEN 1 AND 5),
    initial_impact integer NOT NULL CHECK (initial_impact BETWEEN 1 AND 5),
    residual_likelihood integer CHECK (residual_likelihood BETWEEN 1 AND 5),
    residual_impact integer CHECK (residual_impact BETWEEN 1 AND 5),
    initial_score integer GENERATED ALWAYS AS (initial_likelihood * initial_impact) STORED,
    initial_class text GENERATED ALWAYS AS (governance_risk_class(initial_likelihood * initial_impact)) STORED,
    residual_score integer GENERATED ALWAYS AS (residual_likelihood * residual_impact) STORED,
    residual_class text GENERATED ALWAYS AS (governance_risk_class(residual_likelihood * residual_impact)) STORED,
    strategy text NOT NULL CHECK (strategy IN ('mitigate','accept','avoid','transfer')),
    treatment_plan text NOT NULL DEFAULT '', justification text NOT NULL DEFAULT '',
    deadline date, review_date date, review_notes text NOT NULL DEFAULT '',
    treatment_outcome text NOT NULL DEFAULT '', reason text NOT NULL DEFAULT '',
    assessed_at timestamptz,
    status text NOT NULL DEFAULT 'identified' CHECK (status IN ('identified','assessed','treatment_in_progress','monitoring','closed','reopened','cancelled')),
    version integer NOT NULL DEFAULT 1 CHECK (version > 0),
    created_by bigint NOT NULL REFERENCES auth_users(id),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    CHECK (status NOT IN ('assessed','treatment_in_progress','monitoring','closed') OR (assessed_at IS NOT NULL AND btrim(review_notes) <> '')),
    CHECK (status <> 'closed' OR (residual_likelihood IS NOT NULL AND residual_impact IS NOT NULL AND btrim(treatment_outcome) <> '')),
    CHECK (strategy <> 'accept' OR status IN ('identified','cancelled') OR (review_date IS NOT NULL AND btrim(justification) <> '')),
    CHECK (status NOT IN ('reopened','cancelled') OR btrim(reason) <> '')
);

CREATE INDEX findings_by_update ON findings(updated_at DESC,id DESC);
CREATE INDEX findings_by_deadline ON findings(deadline) WHERE deadline IS NOT NULL;
CREATE INDEX risks_by_update ON risks(updated_at DESC,id DESC);
CREATE INDEX risks_by_deadline ON risks(deadline) WHERE deadline IS NOT NULL;
CREATE INDEX risks_by_review ON risks(review_date) WHERE review_date IS NOT NULL;

-- Extend the existing record ownership and relationship checks without changing existing rows.
DO $$
DECLARE item record;
BEGIN
    FOR item IN SELECT conrelid::regclass AS relation, conname
        FROM pg_constraint
        WHERE (conrelid IN ('service_assignments'::regclass,'service_links'::regclass) AND contype IN ('c','u'))
           OR (conrelid IN ('service_activity'::regclass,'service_evidence'::regclass) AND contype='c'
               AND pg_get_constraintdef(oid) LIKE '%num_nonnulls%')
    LOOP
        EXECUTE format('ALTER TABLE %s DROP CONSTRAINT %I',item.relation,item.conname);
    END LOOP;
END $$;

ALTER TABLE service_assignments
    ADD COLUMN finding_id bigint REFERENCES findings(id), ADD COLUMN risk_id bigint REFERENCES risks(id),
    ADD CHECK (slot BETWEEN 1 AND 2), ADD CHECK (num_nonnulls(problem_id,change_id,finding_id,risk_id)=1),
    ADD UNIQUE NULLS NOT DISTINCT (problem_id,change_id,finding_id,risk_id,user_id),
    ADD UNIQUE NULLS NOT DISTINCT (problem_id,change_id,finding_id,risk_id,slot);
ALTER TABLE service_links
    ADD COLUMN finding_id bigint REFERENCES findings(id), ADD COLUMN risk_id bigint REFERENCES risks(id),
    ADD CHECK (num_nonnulls(problem_id,change_id,ticket_id,task_id,project_id,finding_id,risk_id)=2),
    ADD CHECK (problem_id IS NOT NULL OR change_id IS NOT NULL OR finding_id IS NOT NULL OR risk_id IS NOT NULL),
    ADD CHECK (ticket_id IS NULL OR (finding_id IS NULL AND risk_id IS NULL)),
    ADD CHECK (project_id IS NULL OR problem_id IS NULL),
    ADD UNIQUE NULLS NOT DISTINCT (problem_id,change_id,ticket_id,task_id,project_id,finding_id,risk_id);
ALTER TABLE service_activity
    ADD COLUMN finding_id bigint REFERENCES findings(id), ADD COLUMN risk_id bigint REFERENCES risks(id),
    ADD CHECK (num_nonnulls(problem_id,change_id,finding_id,risk_id)=1);
ALTER TABLE service_evidence
    ADD COLUMN finding_id bigint REFERENCES findings(id), ADD COLUMN risk_id bigint REFERENCES risks(id),
    ADD CHECK (num_nonnulls(problem_id,change_id,finding_id,risk_id)=1);
ALTER TABLE auth_audit ADD COLUMN finding_id bigint REFERENCES findings(id), ADD COLUMN risk_id bigint REFERENCES risks(id);

CREATE INDEX service_assignments_by_finding ON service_assignments(finding_id,user_id) WHERE finding_id IS NOT NULL;
CREATE INDEX service_assignments_by_risk ON service_assignments(risk_id,user_id) WHERE risk_id IS NOT NULL;
CREATE INDEX service_links_by_finding ON service_links(finding_id) WHERE finding_id IS NOT NULL;
CREATE INDEX service_links_by_risk ON service_links(risk_id) WHERE risk_id IS NOT NULL;
CREATE INDEX service_activity_by_finding ON service_activity(finding_id,id DESC) WHERE finding_id IS NOT NULL;
CREATE INDEX service_activity_by_risk ON service_activity(risk_id,id DESC) WHERE risk_id IS NOT NULL;
CREATE INDEX service_evidence_by_finding ON service_evidence(finding_id,id) WHERE finding_id IS NOT NULL;
CREATE INDEX service_evidence_by_risk ON service_evidence(risk_id,id) WHERE risk_id IS NOT NULL;

CREATE OR REPLACE VIEW service_catalog WITH (security_invoker=true) AS
SELECT 'problem'::text AS kind,id,'PRB-'||lpad(id::text,greatest(6,length(id::text)),'0') AS reference,
       title,description,status,priority,NULL::text AS change_type,updated_at FROM problems
UNION ALL
SELECT 'change',id,'CHG-'||lpad(id::text,greatest(6,length(id::text)),'0'),title,description,status,risk,change_type,updated_at FROM changes
UNION ALL
SELECT 'finding',id,'FND-'||lpad(id::text,greatest(6,length(id::text)),'0'),title,description,status,severity,NULL,updated_at FROM findings
UNION ALL
SELECT 'risk',id,'RSK-'||lpad(id::text,greatest(6,length(id::text)),'0'),title,description,status,coalesce(residual_class,initial_class),NULL,updated_at FROM risks;

GRANT INSERT (finding_id,risk_id) ON auth_audit TO itoms_runtime;
GRANT SELECT, INSERT, UPDATE ON findings,risks TO itoms_runtime;
