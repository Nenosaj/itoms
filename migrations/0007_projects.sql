CREATE TABLE projects (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    version integer NOT NULL DEFAULT 1 CHECK (version > 0),
    title text NOT NULL CHECK (char_length(btrim(title)) BETWEEN 1 AND 160),
    description text NOT NULL DEFAULT '' CHECK (char_length(description) <= 8000),
    priority text NOT NULL CHECK (priority IN ('low','medium','high','urgent')),
    start_date date,
    deadline date,
    CHECK (start_date <= deadline),
    status text NOT NULL DEFAULT 'planned'
        CHECK (status IN ('planned','in_progress','on_hold','completed','cancelled')),
    created_by bigint NOT NULL REFERENCES auth_users(id),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    completed_by bigint REFERENCES auth_users(id),
    completed_at timestamptz,
    cancellation_reason text CHECK (char_length(btrim(cancellation_reason)) BETWEEN 1 AND 1000),
    CHECK ((status = 'completed') = (completed_by IS NOT NULL)),
    CHECK ((status = 'completed') = (completed_at IS NOT NULL)),
    CHECK ((status = 'cancelled') = (cancellation_reason IS NOT NULL))
);
CREATE INDEX projects_updated ON projects(updated_at DESC, id DESC);

CREATE TABLE project_assignments (
    project_id bigint NOT NULL REFERENCES projects(id),
    user_id bigint NOT NULL REFERENCES auth_users(id),
    slot smallint NOT NULL CHECK (slot BETWEEN 1 AND 2),
    PRIMARY KEY (project_id, user_id),
    UNIQUE (project_id, slot)
);
CREATE INDEX project_assignments_by_user ON project_assignments(user_id, project_id);

CREATE TABLE project_milestones (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    project_id bigint NOT NULL REFERENCES projects(id),
    version integer NOT NULL DEFAULT 1 CHECK (version > 0),
    title text NOT NULL CHECK (char_length(btrim(title)) BETWEEN 1 AND 160),
    description text NOT NULL DEFAULT '' CHECK (char_length(description) <= 8000),
    deadline date,
    status text NOT NULL DEFAULT 'planned'
        CHECK (status IN ('planned','in_progress','completed','cancelled')),
    created_by bigint NOT NULL REFERENCES auth_users(id),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    completed_by bigint REFERENCES auth_users(id),
    completed_at timestamptz,
    cancellation_reason text CHECK (char_length(btrim(cancellation_reason)) BETWEEN 1 AND 1000),
    CHECK ((status = 'completed') = (completed_by IS NOT NULL)),
    CHECK ((status = 'completed') = (completed_at IS NOT NULL)),
    CHECK ((status = 'cancelled') = (cancellation_reason IS NOT NULL)),
    UNIQUE (project_id, id)
);

ALTER TABLE tasks ADD COLUMN project_id bigint REFERENCES projects(id);
ALTER TABLE tasks ADD COLUMN milestone_id bigint;
ALTER TABLE tasks ADD FOREIGN KEY (project_id, milestone_id) REFERENCES project_milestones(project_id, id);
ALTER TABLE tasks ADD CHECK (parent_id IS NULL OR project_id IS NULL);
ALTER TABLE tasks ADD CHECK (milestone_id IS NULL OR project_id IS NOT NULL);
CREATE INDEX tasks_by_project ON tasks(project_id, milestone_id) WHERE project_id IS NOT NULL;

CREATE TABLE project_activity (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    project_id bigint NOT NULL REFERENCES projects(id),
    milestone_id bigint,
    FOREIGN KEY (project_id, milestone_id) REFERENCES project_milestones(project_id, id),
    actor_id bigint NOT NULL REFERENCES auth_users(id),
    occurred_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    event text NOT NULL CHECK (event IN (
        'created','edited','status_changed','completed','reopened','cancelled','task_membership_changed'
    )),
    details jsonb NOT NULL
);
CREATE INDEX project_activity_history ON project_activity(project_id, milestone_id, id DESC);
ALTER TABLE auth_audit ADD COLUMN project_id bigint REFERENCES projects(id);
ALTER TABLE auth_audit ADD COLUMN milestone_id bigint;
ALTER TABLE auth_audit ADD FOREIGN KEY (project_id, milestone_id) REFERENCES project_milestones(project_id, id);
ALTER TABLE auth_audit ADD CHECK (milestone_id IS NULL OR project_id IS NOT NULL);

ALTER TABLE task_activity DROP CONSTRAINT task_activity_event_check;
ALTER TABLE task_activity ADD CHECK (event IN (
    'created','edited','status_changed','completed','reopened','cancelled',
    'subtask_added','prerequisites_changed','membership_changed'
));

CREATE FUNCTION project_is_overdue(status text, deadline date, as_of timestamptz)
RETURNS boolean LANGUAGE sql STABLE AS $$
    SELECT status IN ('planned','in_progress','on_hold')
       AND COALESCE(deadline < (as_of AT TIME ZONE 'Asia/Manila')::date, false)
$$;

CREATE FUNCTION project_has_unfinished_work(project bigint, milestone bigint)
RETURNS boolean LANGUAGE sql STABLE AS $$
    SELECT EXISTS (
        SELECT 1 FROM tasks WHERE project_id=$1 AND ($2 IS NULL OR milestone_id=$2)
            AND status NOT IN ('done','cancelled')
    ) OR ($2 IS NULL AND EXISTS (
        SELECT 1 FROM project_milestones WHERE project_id=$1
            AND status NOT IN ('completed','cancelled')
    ))
$$;

CREATE VIEW project_display WITH (security_invoker = true) AS
SELECT p.*, 'PRJ-' || lpad(p.id::text, greatest(6, length(p.id::text)), '0') AS reference,
       project_is_overdue(p.status, p.deadline, statement_timestamp()) AS overdue,
       completer.username AS completer, progress.eligible_tasks, progress.done_tasks,
       COALESCE((SELECT jsonb_agg(jsonb_build_object('id', u.id, 'username', u.username) ORDER BY a.slot)
          FROM project_assignments a JOIN auth_users u ON u.id=a.user_id WHERE a.project_id=p.id), '[]'::jsonb) AS assignees
FROM projects p LEFT JOIN auth_users completer ON completer.id=p.completed_by
CROSS JOIN LATERAL (
    SELECT count(*) FILTER (WHERE t.status<>'cancelled') AS eligible_tasks,
           count(*) FILTER (WHERE t.status='done') AS done_tasks
    FROM tasks t WHERE t.project_id=p.id
) progress;

CREATE VIEW milestone_display WITH (security_invoker = true) AS
SELECT m.*, project_is_overdue(m.status, m.deadline, statement_timestamp()) AS overdue,
       completer.username AS completer, progress.eligible_tasks, progress.done_tasks
FROM project_milestones m LEFT JOIN auth_users completer ON completer.id=m.completed_by
CROSS JOIN LATERAL (
    SELECT count(*) FILTER (WHERE t.status<>'cancelled') AS eligible_tasks,
           count(*) FILTER (WHERE t.status='done') AS done_tasks
    FROM tasks t WHERE t.project_id=m.project_id AND t.milestone_id=m.id
) progress;

CREATE VIEW task_project_membership WITH (security_invoker = true) AS
SELECT t.id, p.id AS project_id, m.id AS milestone_id, p.status AS project_status, m.status AS milestone_status,
       CASE WHEN p.id IS NOT NULL THEN jsonb_build_object('id', p.id, 'title', p.title,
           'reference', 'PRJ-' || lpad(p.id::text, greatest(6, length(p.id::text)), '0'), 'status', p.status) END AS project,
       CASE WHEN m.id IS NOT NULL THEN jsonb_build_object('id', m.id, 'title', m.title, 'status', m.status) END AS milestone
FROM tasks t LEFT JOIN tasks parent ON parent.id=t.parent_id
LEFT JOIN projects p ON p.id=COALESCE(t.project_id, parent.project_id)
LEFT JOIN project_milestones m ON m.id=COALESCE(t.milestone_id, parent.milestone_id);

GRANT SELECT ON projects, project_milestones, project_display, milestone_display, task_project_membership TO itoms_runtime;
GRANT INSERT (title, description, priority, start_date, deadline, created_by) ON projects TO itoms_runtime;
GRANT UPDATE (title, description, priority, start_date, deadline, status, version, updated_at,
              completed_by, completed_at, cancellation_reason) ON projects TO itoms_runtime;
GRANT INSERT (project_id, title, description, deadline, created_by) ON project_milestones TO itoms_runtime;
GRANT UPDATE (title, description, deadline, status, version, updated_at,
              completed_by, completed_at, cancellation_reason) ON project_milestones TO itoms_runtime;
GRANT SELECT, INSERT, DELETE ON project_assignments TO itoms_runtime;
GRANT SELECT, INSERT ON project_activity TO itoms_runtime;
GRANT INSERT (project_id, milestone_id), UPDATE (project_id, milestone_id) ON tasks TO itoms_runtime;
GRANT INSERT (project_id, milestone_id) ON auth_audit TO itoms_runtime;
