# Simplified architecture
Confirmed stack: Vue 3 + TypeScript + Vite + Tailwind + shadcn-vue; Rust + Axum + Tokio; PostgreSQL + SQLx; REST + OpenAPI; Git + Docker Compose. Initial host Windows development workstation with Linux containers. No production changes yet.

Approved simplification direction: single Rust crate with feature modules; incremental database/API design; concise docs; no generic outbox, multi-crate workspace, Redis, broker, microservices or Kubernetes. Keep business rules in backend services and SQL in owning modules. Cross-module reads allowed for reports; writes through owning service. Use foreign keys and transactions. Add explicit version checks to important editable records. Prefer simple durable scheduled work and idempotency over elaborate job frameworks.

Proposed deployment: Caddy internal HTTPS -> Axum serving Vue assets and API on same origin -> private PostgreSQL. Dedicated attachment volume, no public file directory. Separate dev/prod Compose projects and secrets. Only proxy publishes production port. Backup process outside normal app privileges. No Docker socket in app. Build multi-stage versioned Linux images. Manual releases.

Proposed defaults (validate as needed): UTC timestamps, Asia/Manila display, UUID keys plus human references, opaque hashed session identifiers, encrypted TOTP secrets, hashed single-use recovery codes, notification polling, PostgreSQL search. Use typed API contracts. Keep module-specific tables rather than premature universal polymorphic models.

Pending: exact dependency versions, repository location, host resources, port/DNS/CA/firewall, backup destination and key custody, retention and upload allowlist, report libraries/templates, review thresholds, maintenance catch-up policy. Resolve only when relevant; production blockers must be resolved before deployment.
