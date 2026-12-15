CREATE TABLE tasks (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    version integer NOT NULL DEFAULT 1 CHECK (version > 0),
    title text NOT NULL CHECK (char_length(btrim(title)) BETWEEN 1 AND 160),
    description text NOT NULL DEFAULT '' CHECK (char_length(description) <= 8000),
    priority text NOT NULL CHECK (priority IN ('low', 'medium', 'high', 'urgent')),
    status text NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'in_progress', 'on_hold', 'done', 'cancelled')),
    deadline date,
    created_by bigint NOT NULL REFERENCES auth_users(id),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    completed_by bigint REFERENCES auth_users(id),
    completed_at timestamptz,
    cancellation_reason text CHECK (char_length(btrim(cancellation_reason)) BETWEEN 1 AND 1000),
    CHECK ((status = 'done') = (completed_by IS NOT NULL)),
    CHECK ((status = 'done') = (completed_at IS NOT NULL)),
    CHECK ((status = 'cancelled') = (cancellation_reason IS NOT NULL))
);
CREATE INDEX tasks_updated ON tasks(updated_at DESC, id DESC);

CREATE TABLE task_assignments (
    task_id bigint NOT NULL REFERENCES tasks(id),
    user_id bigint NOT NULL REFERENCES auth_users(id),
    slot smallint NOT NULL CHECK (slot BETWEEN 1 AND 2),
    PRIMARY KEY (task_id, user_id),
    UNIQUE (task_id, slot)
);
CREATE INDEX task_assignments_by_user ON task_assignments(user_id, task_id);

CREATE TABLE task_activity (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    task_id bigint NOT NULL REFERENCES tasks(id),
    actor_id bigint NOT NULL REFERENCES auth_users(id),
    occurred_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    event text NOT NULL CHECK (event IN ('created', 'edited', 'status_changed', 'completed', 'reopened', 'cancelled')),
    previous_status text,
    snapshot jsonb NOT NULL
);
CREATE INDEX task_activity_by_task ON task_activity(task_id, id DESC);

CREATE FUNCTION task_is_overdue(task_status text, due_date date, as_of timestamptz)
RETURNS boolean LANGUAGE sql STABLE AS $$
    SELECT task_status IN ('open', 'in_progress', 'on_hold')
       AND COALESCE(due_date < (as_of AT TIME ZONE 'Asia/Manila')::date, false)
$$;

CREATE VIEW task_display WITH (security_invoker = true) AS
SELECT t.*, creator.username AS creator, completer.username AS completer,
       task_is_overdue(t.status, t.deadline, statement_timestamp()) AS overdue,
       COALESCE((
           SELECT jsonb_agg(jsonb_build_object('id', u.id, 'username', u.username) ORDER BY u.username, u.id)
           FROM task_assignments a JOIN auth_users u ON u.id = a.user_id WHERE a.task_id = t.id
       ), '[]'::jsonb) AS assignees
FROM tasks t
JOIN auth_users creator ON creator.id = t.created_by
LEFT JOIN auth_users completer ON completer.id = t.completed_by;

ALTER TABLE auth_audit ADD COLUMN task_id bigint REFERENCES tasks(id);
GRANT INSERT (task_id) ON auth_audit TO itoms_runtime;
GRANT SELECT ON task_display TO itoms_runtime;
GRANT SELECT ON tasks TO itoms_runtime;
GRANT INSERT (title, description, priority, deadline, created_by) ON tasks TO itoms_runtime;
GRANT UPDATE (title, description, priority, deadline, status, version, updated_at,
              completed_by, completed_at, cancellation_reason) ON tasks TO itoms_runtime;
GRANT SELECT, INSERT, DELETE ON task_assignments TO itoms_runtime;
GRANT SELECT, INSERT ON task_activity TO itoms_runtime;
