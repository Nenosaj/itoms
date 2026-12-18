CREATE TABLE knowledge_articles (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    author_id bigint NOT NULL REFERENCES auth_users(id),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    version bigint NOT NULL DEFAULT 1 CHECK (version > 0)
);

CREATE TABLE knowledge_revisions (
    article_id bigint NOT NULL REFERENCES knowledge_articles(id),
    version bigint NOT NULL CHECK (version > 0),
    editor_id bigint NOT NULL REFERENCES auth_users(id),
    updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    title text NOT NULL CHECK (char_length(title) BETWEEN 1 AND 160),
    summary text NOT NULL CHECK (char_length(summary) BETWEEN 1 AND 600),
    article_type text NOT NULL CHECK (article_type IN ('sop','troubleshooting','known_error','technical','reference')),
    category text NOT NULL CHECK (char_length(category) BETWEEN 1 AND 80),
    tags text[] NOT NULL CHECK (cardinality(tags) <= 12),
    content text NOT NULL CHECK (char_length(content) BETWEEN 1 AND 32000),
    references_url text[] NOT NULL CHECK (cardinality(references_url) <= 8),
    status text NOT NULL CHECK (status IN ('draft','published','archived')),
    PRIMARY KEY (article_id, version)
);
ALTER TABLE knowledge_articles ADD CONSTRAINT knowledge_current_revision
    FOREIGN KEY (id, version) REFERENCES knowledge_revisions(article_id,version) DEFERRABLE INITIALLY DEFERRED;

CREATE TABLE knowledge_attachments (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    article_id bigint NOT NULL REFERENCES knowledge_articles(id),
    actor_id bigint NOT NULL REFERENCES auth_users(id),
    filename text NOT NULL,
    file_bytes bytea NOT NULL CHECK (octet_length(file_bytes) BETWEEN 1 AND 26214400),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX knowledge_attachments_article ON knowledge_attachments(article_id,id);

CREATE TABLE knowledge_links (
    article_id bigint NOT NULL REFERENCES knowledge_articles(id),
    ticket_id bigint REFERENCES tickets(id),
    problem_id bigint REFERENCES problems(id),
    change_id bigint REFERENCES changes(id),
    task_id bigint REFERENCES tasks(id),
    project_id bigint REFERENCES projects(id),
    finding_id bigint REFERENCES findings(id),
    risk_id bigint REFERENCES risks(id),
    maintenance_schedule_id bigint REFERENCES maintenance_schedules(id),
    maintenance_template_id bigint REFERENCES maintenance_templates(id),
    CHECK (num_nonnulls(ticket_id,problem_id,change_id,task_id,project_id,finding_id,risk_id,maintenance_schedule_id,maintenance_template_id) = 1),
    UNIQUE NULLS NOT DISTINCT (article_id,ticket_id,problem_id,change_id,task_id,project_id,finding_id,risk_id,maintenance_schedule_id,maintenance_template_id)
);
CREATE INDEX knowledge_links_ticket ON knowledge_links(ticket_id,article_id) WHERE ticket_id IS NOT NULL;
CREATE INDEX knowledge_links_problem ON knowledge_links(problem_id,article_id) WHERE problem_id IS NOT NULL;
CREATE INDEX knowledge_links_change ON knowledge_links(change_id,article_id) WHERE change_id IS NOT NULL;
CREATE INDEX knowledge_links_task ON knowledge_links(task_id,article_id) WHERE task_id IS NOT NULL;
CREATE INDEX knowledge_links_project ON knowledge_links(project_id,article_id) WHERE project_id IS NOT NULL;
CREATE INDEX knowledge_links_finding ON knowledge_links(finding_id,article_id) WHERE finding_id IS NOT NULL;
CREATE INDEX knowledge_links_risk ON knowledge_links(risk_id,article_id) WHERE risk_id IS NOT NULL;
CREATE INDEX knowledge_links_maintenance_schedule ON knowledge_links(maintenance_schedule_id,article_id) WHERE maintenance_schedule_id IS NOT NULL;
CREATE INDEX knowledge_links_maintenance_template ON knowledge_links(maintenance_template_id,article_id) WHERE maintenance_template_id IS NOT NULL;
CREATE VIEW knowledge_link_display WITH (security_invoker=true) AS
SELECT article_id, ticket_id,problem_id,change_id,task_id,project_id,finding_id,risk_id,maintenance_schedule_id,maintenance_template_id,
       CASE WHEN ticket_id IS NOT NULL THEN 'ticket'
            WHEN problem_id IS NOT NULL THEN 'problem'
            WHEN change_id IS NOT NULL THEN 'change'
            WHEN task_id IS NOT NULL THEN 'task'
            WHEN project_id IS NOT NULL THEN 'project'
            WHEN finding_id IS NOT NULL THEN 'finding'
            WHEN risk_id IS NOT NULL THEN 'risk'
            WHEN maintenance_schedule_id IS NOT NULL THEN 'maintenance_schedule'
            WHEN maintenance_template_id IS NOT NULL THEN 'maintenance_template' END AS kind,
       coalesce(ticket_id,problem_id,change_id,task_id,project_id,finding_id,risk_id,maintenance_schedule_id,maintenance_template_id) AS record_id,
       CASE WHEN ticket_id IS NOT NULL THEN 'IT-' || lpad(ticket_id::text,greatest(6,length(ticket_id::text)),'0')
            WHEN problem_id IS NOT NULL THEN 'PRB-' || lpad(problem_id::text,greatest(6,length(problem_id::text)),'0')
            WHEN change_id IS NOT NULL THEN 'CHG-' || lpad(change_id::text,greatest(6,length(change_id::text)),'0')
            WHEN task_id IS NOT NULL THEN 'TSK-' || lpad(task_id::text,greatest(6,length(task_id::text)),'0')
            WHEN project_id IS NOT NULL THEN 'PRJ-' || lpad(project_id::text,greatest(6,length(project_id::text)),'0')
            WHEN finding_id IS NOT NULL THEN 'FND-' || lpad(finding_id::text,greatest(6,length(finding_id::text)),'0')
            WHEN risk_id IS NOT NULL THEN 'RSK-' || lpad(risk_id::text,greatest(6,length(risk_id::text)),'0')
            WHEN maintenance_schedule_id IS NOT NULL THEN 'PM-' || lpad(maintenance_schedule_id::text,greatest(6,length(maintenance_schedule_id::text)),'0')
            WHEN maintenance_template_id IS NOT NULL THEN 'Template ' || maintenance_template_id END AS reference
FROM knowledge_links;

CREATE TABLE hub_entries (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 120),
    description text NOT NULL CHECK (char_length(description) <= 600),
    category text NOT NULL CHECK (char_length(category) BETWEEN 1 AND 80),
    destination text NOT NULL CHECK (char_length(destination) BETWEEN 1 AND 2048),
    icon text NOT NULL CHECK (icon IN ('globe','server','folder','book','shield','monitor')),
    display_order integer NOT NULL CHECK (display_order BETWEEN 0 AND 10000),
    archived boolean NOT NULL DEFAULT false,
    version bigint NOT NULL DEFAULT 1 CHECK (version > 0)
);
CREATE INDEX hub_display_order ON hub_entries(archived,lower(category),display_order,lower(name),id);

ALTER TABLE auth_users ADD COLUMN active boolean NOT NULL DEFAULT true,
    ADD COLUMN display_name text NOT NULL DEFAULT '' CHECK (char_length(display_name) <= 100),
    ADD COLUMN settings_version bigint NOT NULL DEFAULT 1 CHECK (settings_version > 0);
GRANT UPDATE (active,display_name,settings_version) ON auth_users TO itoms_runtime;

ALTER TABLE auth_audit ADD COLUMN knowledge_id bigint REFERENCES knowledge_articles(id),
    ADD COLUMN application_id bigint REFERENCES hub_entries(id),
    ADD COLUMN change_details jsonb;
GRANT INSERT (knowledge_id,application_id,change_details) ON auth_audit TO itoms_runtime;
CREATE INDEX auth_audit_date ON auth_audit(occurred_at DESC,id DESC);
CREATE INDEX auth_audit_actor_date ON auth_audit(actor_id,occurred_at DESC,id DESC);
CREATE INDEX auth_audit_action_date ON auth_audit(event,occurred_at DESC,id DESC);

CREATE VIEW activity_log AS
SELECT a.id, a.occurred_at, a.actor_id, actor.username AS actor, subject.username AS subject, a.event AS action,
       CASE WHEN a.milestone_id IS NOT NULL THEN 'projects'
            WHEN a.ticket_id IS NOT NULL THEN 'tickets'
            WHEN a.problem_id IS NOT NULL THEN 'problems'
            WHEN a.change_id IS NOT NULL THEN 'changes'
            WHEN a.task_id IS NOT NULL AND left(a.event,12)='maintenance_' THEN 'maintenance'
            WHEN a.task_id IS NOT NULL THEN 'tasks'
            WHEN a.project_id IS NOT NULL THEN 'projects'
            WHEN a.finding_id IS NOT NULL THEN 'findings'
            WHEN a.risk_id IS NOT NULL THEN 'risks'
            WHEN a.maintenance_schedule_id IS NOT NULL THEN 'maintenance'
            WHEN a.maintenance_template_id IS NOT NULL THEN 'maintenance'
            WHEN a.knowledge_id IS NOT NULL THEN 'knowledge'
            WHEN a.application_id IS NOT NULL THEN 'applications'
            WHEN a.event IN ('account_activated','account_deactivated','profile_updated','account_created','initial_admin_created','account_creation_denied','account_status_denied') THEN 'settings'
            ELSE 'security' END AS module,
       CASE WHEN a.milestone_id IS NOT NULL THEN 'milestone'
            WHEN a.ticket_id IS NOT NULL THEN 'ticket'
            WHEN a.problem_id IS NOT NULL THEN 'problem'
            WHEN a.change_id IS NOT NULL THEN 'change'
            WHEN a.task_id IS NOT NULL THEN 'task'
            WHEN a.project_id IS NOT NULL THEN 'project'
            WHEN a.finding_id IS NOT NULL THEN 'finding'
            WHEN a.risk_id IS NOT NULL THEN 'risk'
            WHEN a.maintenance_schedule_id IS NOT NULL THEN 'maintenance_schedule'
            WHEN a.maintenance_template_id IS NOT NULL THEN 'maintenance_template'
            WHEN a.knowledge_id IS NOT NULL THEN 'knowledge'
            WHEN a.application_id IS NOT NULL THEN 'application' END AS record_kind,
       coalesce(a.milestone_id,a.ticket_id,a.problem_id,a.change_id,a.task_id,a.project_id,a.finding_id,a.risk_id,a.maintenance_schedule_id,a.maintenance_template_id,a.knowledge_id,a.application_id) AS record_id,
       a.project_id,
       CASE WHEN a.milestone_id IS NOT NULL THEN 'Milestone ' || a.milestone_id
            WHEN a.ticket_id IS NOT NULL THEN 'IT-' || lpad(a.ticket_id::text,greatest(6,length(a.ticket_id::text)),'0')
            WHEN a.problem_id IS NOT NULL THEN 'PRB-' || lpad(a.problem_id::text,greatest(6,length(a.problem_id::text)),'0')
            WHEN a.change_id IS NOT NULL THEN 'CHG-' || lpad(a.change_id::text,greatest(6,length(a.change_id::text)),'0')
            WHEN a.task_id IS NOT NULL THEN 'TSK-' || lpad(a.task_id::text,greatest(6,length(a.task_id::text)),'0')
            WHEN a.project_id IS NOT NULL THEN 'PRJ-' || lpad(a.project_id::text,greatest(6,length(a.project_id::text)),'0')
            WHEN a.finding_id IS NOT NULL THEN 'FND-' || lpad(a.finding_id::text,greatest(6,length(a.finding_id::text)),'0')
            WHEN a.risk_id IS NOT NULL THEN 'RSK-' || lpad(a.risk_id::text,greatest(6,length(a.risk_id::text)),'0')
            WHEN a.maintenance_schedule_id IS NOT NULL THEN 'PM-' || lpad(a.maintenance_schedule_id::text,greatest(6,length(a.maintenance_schedule_id::text)),'0')
            WHEN a.maintenance_template_id IS NOT NULL THEN 'Template ' || a.maintenance_template_id
            WHEN a.knowledge_id IS NOT NULL THEN 'KB-' || lpad(a.knowledge_id::text,greatest(6,length(a.knowledge_id::text)),'0')
            WHEN a.application_id IS NOT NULL THEN 'APP-' || lpad(a.application_id::text,greatest(6,length(a.application_id::text)),'0')
            WHEN a.subject_id IS NOT NULL THEN 'Account ' || a.subject_id END AS reference,
       CASE WHEN a.event IN ('login_failed','mfa_failed','mfa_reset_failed','recovery_regeneration_failed','password_change_failed')
                 OR right(a.event,7) = '_denied' OR a.event='final_recovery_code_preserved'
            THEN 'rejected' ELSE 'recorded' END AS outcome,
       CASE a.event
            WHEN 'final_recovery_code_preserved' THEN 'The final recovery code is reserved for authenticator reset.'
            WHEN 'account_creation_denied' THEN 'Account provisioning requires administrator access.'
            WHEN 'account_status_denied' THEN 'Account status reauthentication was rejected.'
       END AS reason,
       CASE WHEN a.event IN ('knowledge_created','knowledge_updated','knowledge_restored','knowledge_attachment_added',
                            'application_created','application_updated','account_activated','account_deactivated')
            THEN jsonb_strip_nulls(jsonb_build_object(
              'before_version', CASE WHEN jsonb_typeof(a.change_details->'before_version')='number' THEN a.change_details->'before_version' END,
              'after_version', CASE WHEN jsonb_typeof(a.change_details->'after_version')='number' THEN a.change_details->'after_version' END,
              'before_status', CASE WHEN a.change_details->>'before_status' IN ('draft','published','archived') THEN a.change_details->'before_status' END,
              'after_status', CASE WHEN a.change_details->>'after_status' IN ('draft','published','archived') THEN a.change_details->'after_status' END,
              'restored_from', CASE WHEN jsonb_typeof(a.change_details->'restored_from')='number' THEN a.change_details->'restored_from' END,
              'attachment_id', CASE WHEN jsonb_typeof(a.change_details->'attachment_id')='number' THEN a.change_details->'attachment_id' END,
              'before_order', CASE WHEN jsonb_typeof(a.change_details->'before_order')='number' THEN a.change_details->'before_order' END,
              'after_order', CASE WHEN jsonb_typeof(a.change_details->'after_order')='number' THEN a.change_details->'after_order' END,
              'before_active', CASE WHEN jsonb_typeof(a.change_details->'before_active')='boolean' THEN a.change_details->'before_active' END,
              'after_active', CASE WHEN jsonb_typeof(a.change_details->'after_active')='boolean' THEN a.change_details->'after_active' END))
            END AS details
FROM auth_audit a
LEFT JOIN auth_users actor ON actor.id=a.actor_id
LEFT JOIN auth_users subject ON subject.id=a.subject_id;

GRANT SELECT ON activity_log TO itoms_runtime;
GRANT SELECT,INSERT ON knowledge_articles,knowledge_revisions,knowledge_attachments TO itoms_runtime;
GRANT UPDATE (version) ON knowledge_articles TO itoms_runtime;
GRANT SELECT,INSERT,DELETE ON knowledge_links TO itoms_runtime;
GRANT SELECT ON knowledge_link_display TO itoms_runtime;
GRANT SELECT,INSERT,UPDATE (name,description,category,destination,icon,display_order,archived,version)
ON hub_entries TO itoms_runtime;

