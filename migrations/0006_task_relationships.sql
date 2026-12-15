ALTER TABLE tasks ADD COLUMN parent_id bigint REFERENCES tasks(id);
ALTER TABLE tasks ADD CHECK (parent_id IS NULL OR parent_id <> id);
CREATE INDEX tasks_by_parent ON tasks(parent_id) WHERE parent_id IS NOT NULL;
GRANT INSERT (parent_id) ON tasks TO itoms_runtime;

CREATE TABLE task_dependencies (
    task_id bigint NOT NULL REFERENCES tasks(id),
    prerequisite_id bigint NOT NULL REFERENCES tasks(id),
    PRIMARY KEY (task_id, prerequisite_id),
    CHECK (task_id <> prerequisite_id)
);
CREATE INDEX task_dependencies_by_prerequisite ON task_dependencies(prerequisite_id, task_id);
GRANT SELECT, INSERT, DELETE ON task_dependencies TO itoms_runtime;

ALTER TABLE task_activity DROP CONSTRAINT task_activity_event_check;
ALTER TABLE task_activity ADD CHECK (event IN (
    'created', 'edited', 'status_changed', 'completed', 'reopened', 'cancelled',
    'subtask_added', 'prerequisites_changed'
));
ALTER TABLE task_activity ADD COLUMN relationship_change jsonb;

CREATE VIEW task_relationship_state WITH (security_invoker = true) AS
SELECT t.id, t.parent_id, parent.status AS parent_status,
       children.child_count, children.eligible_children, children.done_children,
       children.active_children,
       t.status IN ('open', 'in_progress', 'on_hold') AND EXISTS (
           SELECT 1 FROM task_dependencies d JOIN tasks p ON p.id = d.prerequisite_id
           WHERE d.task_id = t.id AND p.status <> 'done'
       ) AS blocked
FROM tasks t
LEFT JOIN tasks parent ON parent.id = t.parent_id
CROSS JOIN LATERAL (
    SELECT count(*) AS child_count,
           count(*) FILTER (WHERE c.status <> 'cancelled') AS eligible_children,
           count(*) FILTER (WHERE c.status = 'done') AS done_children,
           count(*) FILTER (WHERE c.status IN ('open', 'in_progress', 'on_hold')) AS active_children
    FROM tasks c WHERE c.parent_id = t.id
) children;

GRANT SELECT ON task_relationship_state TO itoms_runtime;
