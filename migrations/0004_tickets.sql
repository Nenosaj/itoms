CREATE TABLE ticket_categories (
    name text PRIMARY KEY
);
INSERT INTO ticket_categories VALUES ('General'), ('Access'), ('Hardware'), ('Network'), ('Software'), ('Other');

CREATE TABLE tickets (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    version integer NOT NULL DEFAULT 1,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    created_by bigint NOT NULL REFERENCES auth_users(id),
    quick boolean NOT NULL,
    title text NOT NULL CHECK (char_length(title) BETWEEN 1 AND 160),
    description text NOT NULL CHECK (char_length(description) BETWEEN 1 AND 8000),
    kind text NOT NULL CHECK (kind IN ('incident', 'service_request')),
    requester text NOT NULL CHECK (char_length(requester) BETWEEN 1 AND 120),
    department text NOT NULL CHECK (char_length(department) BETWEEN 1 AND 120),
    category text NOT NULL REFERENCES ticket_categories(name),
    asset_reference text CHECK (char_length(asset_reference) BETWEEN 1 AND 300),
    impact smallint CHECK (impact BETWEEN 1 AND 3),
    urgency smallint CHECK (urgency BETWEEN 1 AND 3),
    priority_override smallint CHECK (priority_override BETWEEN 1 AND 4),
    override_reason text CHECK (char_length(override_reason) BETWEEN 1 AND 1000),
    priority smallint GENERATED ALWAYS AS (
        coalesce(priority_override, CASE
            WHEN impact IS NULL THEN 4
            ELSE least(4, impact + urgency - 1)
        END)
    ) STORED,
    status text NOT NULL CHECK (status IN (
        'open', 'in_progress', 'pending', 'resolved', 'closed', 'reopened', 'cancelled'
    )),
    pending_reason text CHECK (char_length(pending_reason) BETWEEN 1 AND 1000),
    resolution_notes text CHECK (char_length(resolution_notes) BETWEEN 1 AND 4000),
    CHECK ((impact IS NULL) = (urgency IS NULL)),
    CHECK (quick OR impact IS NOT NULL),
    CHECK ((priority_override IS NULL) = (override_reason IS NULL)),
    CHECK ((status = 'pending') = (pending_reason IS NOT NULL)),
    CHECK ((status IN ('resolved', 'closed')) = (resolution_notes IS NOT NULL))
);

CREATE TABLE ticket_assignments (
    ticket_id bigint NOT NULL REFERENCES tickets(id),
    user_id bigint NOT NULL REFERENCES auth_users(id),
    slot smallint NOT NULL CHECK (slot BETWEEN 1 AND 2),
    PRIMARY KEY (ticket_id, slot),
    UNIQUE (ticket_id, user_id)
);
CREATE INDEX ticket_assignments_by_user ON ticket_assignments(user_id, ticket_id);
CREATE INDEX tickets_updated ON tickets(updated_at DESC, id DESC);

CREATE TABLE ticket_activity (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    ticket_id bigint NOT NULL REFERENCES tickets(id),
    actor_id bigint NOT NULL REFERENCES auth_users(id),
    occurred_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    kind text NOT NULL CHECK (kind IN ('created', 'updated', 'resolved', 'comment', 'work_update', 'attachment')),
    note text CHECK (char_length(note) BETWEEN 1 AND 4000),
    snapshot jsonb
);
CREATE INDEX ticket_activity_by_ticket ON ticket_activity(ticket_id, id DESC);

CREATE TABLE ticket_attachments (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    ticket_id bigint NOT NULL REFERENCES tickets(id),
    actor_id bigint NOT NULL REFERENCES auth_users(id),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    filename text NOT NULL CHECK (char_length(filename) BETWEEN 1 AND 120),
    file_bytes bytea NOT NULL CHECK (octet_length(file_bytes) BETWEEN 1 AND 26214400),
    size integer GENERATED ALWAYS AS (octet_length(file_bytes)) STORED
);
CREATE INDEX ticket_attachments_by_ticket ON ticket_attachments(ticket_id, id);

CREATE VIEW ticket_display WITH (security_invoker = true) AS
SELECT t.*, 'IT-' || lpad(t.id::text, greatest(6, length(t.id::text)), '0') AS reference,
    coalesce((
        SELECT jsonb_agg(jsonb_build_object('id', u.id, 'username', u.username) ORDER BY a.slot)
        FROM ticket_assignments a JOIN auth_users u ON u.id = a.user_id WHERE a.ticket_id = t.id
    ), '[]'::jsonb) AS assignees
FROM tickets t;

GRANT SELECT ON ticket_categories, ticket_display TO itoms_runtime;
GRANT SELECT, INSERT ON tickets TO itoms_runtime;
GRANT UPDATE (
    version, updated_at, title, description, kind, requester, department, category, asset_reference,
    impact, urgency, priority_override, override_reason, status, pending_reason, resolution_notes
) ON tickets TO itoms_runtime;
GRANT SELECT, INSERT, DELETE ON ticket_assignments TO itoms_runtime;
GRANT SELECT, INSERT ON ticket_activity, ticket_attachments TO itoms_runtime;

ALTER TABLE auth_audit ADD COLUMN ticket_id bigint REFERENCES tickets(id);
GRANT INSERT (ticket_id) ON auth_audit TO itoms_runtime;
