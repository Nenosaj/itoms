CREATE INDEX ticket_activity_reporting_dates ON ticket_activity(occurred_at,id)
    WHERE kind IN ('resolved','work_update','updated');
CREATE INDEX task_activity_reporting_dates ON task_activity(occurred_at,id)
    WHERE event IN ('completed','reopened');
CREATE INDEX project_activity_reporting_dates ON project_activity(occurred_at,id)
    WHERE event IN ('completed','reopened');
CREATE INDEX service_activity_reporting_dates ON service_activity(occurred_at,id)
    WHERE event IN ('resolved','reopened','completed','assessed','reassessed','treatment_in_progress','monitoring','reviewed','in_progress','closed');
CREATE INDEX maintenance_activity_reporting_dates ON maintenance_activity(occurred_at,id)
    WHERE task_id IS NOT NULL AND event IN ('completed','reopened','skipped');
CREATE INDEX knowledge_revision_reporting_dates ON knowledge_revisions(updated_at,article_id,version)
    WHERE status='published';
