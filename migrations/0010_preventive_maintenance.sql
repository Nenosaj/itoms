CREATE TABLE maintenance_templates (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    title text NOT NULL CHECK (char_length(btrim(title)) BETWEEN 1 AND 160),
    description text NOT NULL DEFAULT '' CHECK (char_length(description)<=8000),
    category text NOT NULL CHECK (char_length(btrim(category)) BETWEEN 1 AND 80),
    procedure_reference text NOT NULL DEFAULT '' CHECK (char_length(procedure_reference)<=240),
    checklist jsonb NOT NULL CHECK (jsonb_typeof(checklist)='array' AND jsonb_array_length(checklist)<=24),
    assignee_1 bigint REFERENCES auth_users(id),
    assignee_2 bigint REFERENCES auth_users(id),
    CHECK (assignee_2 IS NULL OR (assignee_1 IS NOT NULL AND assignee_1<>assignee_2)),
    priority text NOT NULL CHECK (priority IN ('low','medium','high','urgent')),
    archived boolean NOT NULL DEFAULT false,
    version integer NOT NULL DEFAULT 1 CHECK (version>0)
);

CREATE TABLE maintenance_schedules (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    template_id bigint NOT NULL REFERENCES maintenance_templates(id),
    created_by bigint NOT NULL REFERENCES auth_users(id),
    inherit_assignment boolean NOT NULL DEFAULT true,
    assignee_1 bigint REFERENCES auth_users(id),
    assignee_2 bigint REFERENCES auth_users(id),
    CHECK (assignee_2 IS NULL OR (assignee_1 IS NOT NULL AND assignee_1<>assignee_2)),
    CHECK (NOT inherit_assignment OR (assignee_1 IS NULL AND assignee_2 IS NULL)),
    start_date date NOT NULL,
    end_date date CHECK (end_date>=start_date),
    frequency text NOT NULL CHECK (frequency IN ('daily','weekly','monthly','quarterly','annual','custom')),
    interval_unit text CHECK (interval_unit IN ('days','weeks','months')),
    interval_count integer CHECK (interval_count BETWEEN 1 AND 366),
    lead_days integer NOT NULL CHECK (lead_days BETWEEN 0 AND 90),
    CHECK ((frequency='custom' AND interval_unit IS NOT NULL AND interval_count IS NOT NULL)
        OR (frequency<>'custom' AND interval_unit IS NULL AND interval_count IS NULL)),
    status text NOT NULL DEFAULT 'active' CHECK (status IN ('active','paused','archived')),
    next_number integer NOT NULL DEFAULT 0 CHECK (next_number>=0),
    next_date date CHECK (next_date>=start_date),
    last_generated_at timestamptz,
    version integer NOT NULL DEFAULT 1 CHECK (version>0)
);
CREATE INDEX maintenance_due_schedules ON maintenance_schedules(next_date,id) WHERE status='active';

CREATE VIEW maintenance_schedule_display WITH (security_invoker=true) AS
SELECT s.id,s.template_id,s.created_by,s.start_date,s.end_date,s.frequency,s.interval_unit,s.interval_count,s.lead_days,
       s.status,s.version,s.inherit_assignment,t.title,t.category,
       'PM-'||lpad(s.id::text,greatest(6,length(s.id::text)),'0') AS reference,
       CASE WHEN s.next_date<=coalesce(s.end_date,date '9999-12-31') THEN s.next_date END AS next_date,
       array_remove(CASE WHEN s.inherit_assignment THEN ARRAY[t.assignee_1,t.assignee_2]
                         ELSE ARRAY[s.assignee_1,s.assignee_2] END,NULL) AS assignee_ids
FROM maintenance_schedules s JOIN maintenance_templates t ON t.id=s.template_id;

-- Each date is calculated from the original anchor. PostgreSQL clips an invalid
-- day to the target month's last day without shifting the following occurrence.
CREATE FUNCTION maintenance_date(anchor date, frequency text, unit text, step integer, occurrence integer)
RETURNS date LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $$
    SELECT CASE WHEN candidate<=date '9999-12-31' THEN candidate END
    FROM (SELECT CASE frequency
        WHEN 'daily' THEN anchor+occurrence
        WHEN 'weekly' THEN anchor+7*occurrence
        WHEN 'monthly' THEN (anchor+make_interval(months=>occurrence))::date
        WHEN 'quarterly' THEN (anchor+make_interval(months=>3*occurrence))::date
        WHEN 'annual' THEN (anchor+make_interval(years=>occurrence))::date
        WHEN 'custom' THEN CASE unit
            WHEN 'days' THEN anchor+step*occurrence
            WHEN 'weeks' THEN anchor+7*step*occurrence
            WHEN 'months' THEN (anchor+make_interval(months=>step*occurrence))::date
        END
    END AS candidate) recurrence
$$;

-- Calendar ranges are capped at 42 dates. Jump near the range using the
-- cadence, then evaluate from the original anchor for exact clipped dates.
CREATE FUNCTION maintenance_future(from_date date,to_date date)
RETURNS TABLE(schedule_id bigint,scheduled_date date)
LANGUAGE sql STABLE AS $$
    SELECT s.id, occurrence.day
    FROM maintenance_schedules s JOIN maintenance_templates t ON t.id=s.template_id
    CROSS JOIN LATERAL (SELECT
        CASE s.frequency WHEN 'monthly' THEN 1 WHEN 'quarterly' THEN 3 WHEN 'annual' THEN 12
             WHEN 'custom' THEN CASE WHEN s.interval_unit='months' THEN s.interval_count END END AS months,
        CASE s.frequency WHEN 'daily' THEN 1 WHEN 'weekly' THEN 7
             WHEN 'custom' THEN CASE WHEN s.interval_unit='weeks' THEN 7*s.interval_count ELSE s.interval_count END END AS days
    ) cadence
    CROSS JOIN LATERAL (SELECT greatest(s.next_number,
        CASE WHEN cadence.months IS NOT NULL THEN
            (((extract(year FROM from_date)-extract(year FROM s.start_date))*12
             +extract(month FROM from_date)-extract(month FROM s.start_date))::int / cadence.months)-1
        ELSE (from_date-s.start_date)/cadence.days-1 END) AS first_number) lower_bound
    CROSS JOIN LATERAL generate_series(lower_bound.first_number,lower_bound.first_number+43) n(value)
    CROSS JOIN LATERAL (SELECT maintenance_date(s.start_date,s.frequency,s.interval_unit,s.interval_count,n.value) AS day) occurrence
    WHERE to_date-from_date BETWEEN 1 AND 42 AND s.status='active' AND NOT t.archived AND s.next_date<to_date
      AND occurrence.day>=from_date AND occurrence.day<to_date
      AND occurrence.day<=coalesce(s.end_date,date '9999-12-31')
$$;

CREATE TABLE maintenance_occurrences (
    task_id bigint PRIMARY KEY REFERENCES tasks(id),
    schedule_id bigint NOT NULL REFERENCES maintenance_schedules(id),
    original_date date NOT NULL,
    procedure_reference text NOT NULL,
    category text NOT NULL,
    checklist jsonb NOT NULL CHECK (jsonb_typeof(checklist)='array' AND jsonb_array_length(checklist)<=24),
    completed_items integer[] NOT NULL DEFAULT '{}',
    completion_notes text NOT NULL DEFAULT '' CHECK (char_length(completion_notes)<=8000),
    UNIQUE (schedule_id,original_date)
);

CREATE TABLE maintenance_activity (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    template_id bigint REFERENCES maintenance_templates(id),
    schedule_id bigint REFERENCES maintenance_schedules(id),
    task_id bigint REFERENCES maintenance_occurrences(task_id),
    actor_id bigint REFERENCES auth_users(id),
    event text NOT NULL,
    details jsonb NOT NULL,
    occurred_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    CHECK (num_nonnulls(template_id,schedule_id,task_id)=1),
    CHECK ((actor_id IS NULL)=(event='generated'))
);
CREATE INDEX maintenance_activity_schedule ON maintenance_activity(schedule_id,id DESC) WHERE schedule_id IS NOT NULL;
CREATE INDEX maintenance_activity_task ON maintenance_activity(task_id,id DESC) WHERE task_id IS NOT NULL;

CREATE TABLE maintenance_evidence (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    task_id bigint NOT NULL REFERENCES maintenance_occurrences(task_id),
    actor_id bigint NOT NULL REFERENCES auth_users(id),
    filename text NOT NULL CHECK (char_length(filename) BETWEEN 1 AND 120),
    file_bytes bytea NOT NULL CHECK (octet_length(file_bytes) BETWEEN 1 AND 26214400),
    uploaded_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX maintenance_evidence_task ON maintenance_evidence(task_id,id);

CREATE TABLE maintenance_links (
    schedule_id bigint NOT NULL REFERENCES maintenance_schedules(id),
    finding_id bigint REFERENCES findings(id),
    risk_id bigint REFERENCES risks(id),
    project_id bigint REFERENCES projects(id),
    change_id bigint REFERENCES changes(id),
    CHECK (num_nonnulls(finding_id,risk_id,project_id,change_id)=1),
    UNIQUE NULLS NOT DISTINCT (schedule_id,finding_id,risk_id,project_id,change_id)
);

CREATE TABLE maintenance_scheduler (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    last_run timestamptz,
    last_success timestamptz,
    failed boolean NOT NULL DEFAULT false,
    generated integer NOT NULL DEFAULT 0 CHECK (generated>=0)
);
INSERT INTO maintenance_scheduler DEFAULT VALUES;

ALTER TABLE auth_audit ADD COLUMN maintenance_template_id bigint REFERENCES maintenance_templates(id),
    ADD COLUMN maintenance_schedule_id bigint REFERENCES maintenance_schedules(id);
GRANT INSERT (maintenance_template_id,maintenance_schedule_id) ON auth_audit TO itoms_runtime;
GRANT SELECT,INSERT,UPDATE ON maintenance_templates,maintenance_schedules,maintenance_occurrences TO itoms_runtime;
GRANT SELECT,INSERT ON maintenance_activity,maintenance_evidence TO itoms_runtime;
GRANT SELECT,INSERT,DELETE ON maintenance_links TO itoms_runtime;
GRANT SELECT,UPDATE ON maintenance_scheduler TO itoms_runtime;
GRANT SELECT ON maintenance_schedule_display TO itoms_runtime;
