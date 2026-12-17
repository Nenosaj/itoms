CREATE TABLE problems (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    title text NOT NULL CHECK (char_length(btrim(title)) BETWEEN 1 AND 160),
    description text NOT NULL CHECK (char_length(btrim(description)) BETWEEN 1 AND 8000),
    priority text NOT NULL CHECK (priority IN ('low','medium','high','urgent')),
    status text NOT NULL DEFAULT 'open' CHECK (status IN ('open','investigating','known_error','resolved','closed','reopened','cancelled')),
    root_cause text NOT NULL DEFAULT '', investigation text NOT NULL DEFAULT '', workaround text NOT NULL DEFAULT '',
    resolution text NOT NULL DEFAULT '', reason text NOT NULL DEFAULT '',
    version integer NOT NULL DEFAULT 1 CHECK (version > 0),
    created_by bigint NOT NULL REFERENCES auth_users(id),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    CHECK (status NOT IN ('resolved','closed') OR btrim(resolution) <> ''),
    CHECK (status NOT IN ('reopened','cancelled') OR btrim(reason) <> '')
);

CREATE TABLE changes (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    title text NOT NULL CHECK (char_length(btrim(title)) BETWEEN 1 AND 160),
    description text NOT NULL CHECK (char_length(btrim(description)) BETWEEN 1 AND 8000),
    change_type text NOT NULL CHECK (change_type IN ('standard','normal','emergency')),
    risk text NOT NULL CHECK (risk IN ('low','medium','high','critical')),
    status text NOT NULL DEFAULT 'draft' CHECK (status IN ('draft','pending_review','planned','in_progress','completed','failed','rolled_back','cancelled')),
    justification text NOT NULL DEFAULT '', risk_assessment text NOT NULL DEFAULT '', impact text NOT NULL DEFAULT '',
    implementation_plan text NOT NULL DEFAULT '', rollback_plan text NOT NULL DEFAULT '',
    procedure_reference text NOT NULL DEFAULT '', procedure_confirmed boolean NOT NULL DEFAULT false,
    planned_start timestamptz, planned_end timestamptz,
    actual_start timestamptz, actual_end timestamptz, started_by bigint REFERENCES auth_users(id),
    outcome text NOT NULL DEFAULT '', validation text NOT NULL DEFAULT '', reason text NOT NULL DEFAULT '',
    review_revision integer NOT NULL DEFAULT 1 CHECK (review_revision > 0),
    version integer NOT NULL DEFAULT 1 CHECK (version > 0),
    submitted_by bigint REFERENCES auth_users(id), revision_author bigint REFERENCES auth_users(id),
    created_by bigint NOT NULL REFERENCES auth_users(id),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(), updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    CHECK (change_type <> 'standard' OR risk = 'low'),
    CHECK ((planned_start IS NULL AND planned_end IS NULL) OR (planned_start IS NOT NULL AND planned_end IS NOT NULL AND planned_start < planned_end)),
    CHECK ((actual_start IS NULL) = (started_by IS NULL)),
    CHECK (actual_end IS NULL OR (actual_start IS NOT NULL AND actual_start <= actual_end)),
    CHECK (status NOT IN ('completed','failed','rolled_back') OR (actual_end IS NOT NULL AND btrim(outcome) <> ''))
);

CREATE INDEX problems_by_update ON problems(updated_at DESC,id DESC);
CREATE INDEX changes_by_update ON changes(updated_at DESC,id DESC);
CREATE INDEX changes_by_window ON changes(planned_start,planned_end) WHERE planned_start IS NOT NULL;

CREATE TABLE service_assignments (
    problem_id bigint REFERENCES problems(id), change_id bigint REFERENCES changes(id),
    user_id bigint NOT NULL REFERENCES auth_users(id), slot smallint NOT NULL CHECK (slot BETWEEN 1 AND 2),
    CHECK (num_nonnulls(problem_id,change_id)=1),
    UNIQUE NULLS NOT DISTINCT (problem_id,change_id,user_id),
    UNIQUE NULLS NOT DISTINCT (problem_id,change_id,slot)
);
CREATE INDEX service_assignments_by_user ON service_assignments(user_id,problem_id,change_id);

CREATE TABLE service_links (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    problem_id bigint REFERENCES problems(id), change_id bigint REFERENCES changes(id),
    ticket_id bigint REFERENCES tickets(id), task_id bigint REFERENCES tasks(id), project_id bigint REFERENCES projects(id),
    CHECK (num_nonnulls(problem_id,change_id,ticket_id,task_id,project_id)=2),
    CHECK (problem_id IS NOT NULL OR change_id IS NOT NULL), CHECK (project_id IS NULL OR change_id IS NOT NULL),
    UNIQUE NULLS NOT DISTINCT (problem_id,change_id,ticket_id,task_id,project_id)
);
CREATE INDEX service_links_by_change ON service_links(change_id) WHERE change_id IS NOT NULL;
CREATE INDEX service_links_by_ticket ON service_links(ticket_id) WHERE ticket_id IS NOT NULL;
CREATE INDEX service_links_by_task ON service_links(task_id) WHERE task_id IS NOT NULL;
CREATE INDEX service_links_by_project ON service_links(project_id) WHERE project_id IS NOT NULL;

CREATE TABLE service_activity (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    problem_id bigint REFERENCES problems(id), change_id bigint REFERENCES changes(id),
    actor_id bigint NOT NULL REFERENCES auth_users(id), occurred_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    event text NOT NULL, details jsonb NOT NULL, CHECK (num_nonnulls(problem_id,change_id)=1)
);
CREATE INDEX service_activity_by_problem ON service_activity(problem_id,id DESC) WHERE problem_id IS NOT NULL;
CREATE INDEX service_activity_by_change ON service_activity(change_id,id DESC) WHERE change_id IS NOT NULL;

CREATE TABLE change_reviews (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    change_id bigint NOT NULL REFERENCES changes(id), revision integer NOT NULL CHECK (revision > 0),
    reviewer_id bigint NOT NULL REFERENCES auth_users(id), reviewed_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    phase text NOT NULL CHECK (phase IN ('prior','retrospective')),
    decision text NOT NULL CHECK (decision IN ('approved','rejected')),
    comment text NOT NULL CHECK (char_length(btrim(comment)) BETWEEN 1 AND 4000),
    UNIQUE (change_id,revision,phase)
);

CREATE TABLE service_evidence (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    problem_id bigint REFERENCES problems(id), change_id bigint REFERENCES changes(id),
    actor_id bigint NOT NULL REFERENCES auth_users(id), uploaded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    filename text NOT NULL CHECK (char_length(filename) BETWEEN 1 AND 120),
    file_bytes bytea NOT NULL CHECK (octet_length(file_bytes) BETWEEN 1 AND 26214400),
    CHECK (num_nonnulls(problem_id,change_id)=1)
);
CREATE INDEX service_evidence_by_problem ON service_evidence(problem_id,id) WHERE problem_id IS NOT NULL;
CREATE INDEX service_evidence_by_change ON service_evidence(change_id,id) WHERE change_id IS NOT NULL;

CREATE VIEW service_catalog WITH (security_invoker=true) AS
SELECT 'problem'::text AS kind,id,'PRB-'||lpad(id::text,greatest(6,length(id::text)),'0') AS reference,
       title,description,status,priority,NULL::text AS change_type,updated_at FROM problems
UNION ALL
SELECT 'change',id,'CHG-'||lpad(id::text,greatest(6,length(id::text)),'0'),title,description,status,risk,change_type,updated_at FROM changes;

CREATE VIEW current_change_review WITH (security_invoker=true) AS
SELECT c.id, r.decision, r.reviewer_id,
       array_remove(ARRAY[c.submitted_by,c.revision_author,c.started_by],NULL)
           || ARRAY(SELECT a.user_id FROM service_assignments a WHERE a.change_id=c.id)
           || ARRAY(SELECT DISTINCT a.actor_id FROM service_activity a WHERE a.change_id=c.id
                     AND a.details @> '{"transition":{"implementation_actor":true}}') AS ineligible_reviewers,
       CASE WHEN c.change_type='normal' AND c.risk IN ('high','critical') AND c.status='pending_review' AND r.id IS NULL THEN 'prior'
            WHEN c.change_type='emergency' AND c.status IN ('completed','failed','rolled_back') AND r.id IS NULL THEN 'retrospective' END AS outstanding
FROM changes c LEFT JOIN change_reviews r ON r.change_id=c.id AND r.revision=c.review_revision
    AND r.phase=CASE WHEN c.change_type='emergency' THEN 'retrospective' ELSE 'prior' END;

ALTER TABLE auth_audit ADD COLUMN problem_id bigint REFERENCES problems(id), ADD COLUMN change_id bigint REFERENCES changes(id);
GRANT INSERT (problem_id,change_id) ON auth_audit TO itoms_runtime;
GRANT SELECT, INSERT, UPDATE ON problems,changes TO itoms_runtime;
GRANT SELECT, INSERT, DELETE ON service_assignments,service_links TO itoms_runtime;
GRANT SELECT, INSERT ON service_activity,change_reviews,service_evidence TO itoms_runtime;
GRANT SELECT ON service_catalog,current_change_review TO itoms_runtime;
