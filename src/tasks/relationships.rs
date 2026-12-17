use super::{Error, Result, Status, lock_task, read_detail, record, write_transaction};
use crate::auth::{Auth, Staff};
use axum::{
    Json,
    extract::{Path, State},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::PgConnection;
use std::sync::Arc;

pub(super) enum Restriction {
    Blocked,
    Rule(&'static str),
}

impl Restriction {
    pub(super) fn message(&self) -> &'static str {
        match self {
            Self::Blocked => {
                "Complete all unsatisfied prerequisites before making this transition."
            }
            Self::Rule(message) => message,
        }
    }
}

#[derive(Deserialize)]
pub(super) struct RelationshipState {
    parent_status: Option<String>,
    active_children: i64,
    blocked: bool,
    project_status: Option<String>,
    milestone_status: Option<String>,
}

impl RelationshipState {
    pub(super) async fn read(conn: &mut PgConnection, id: i64) -> Result<Self> {
        let state: Value = sqlx::query_scalar(
            "SELECT to_jsonb(r) || jsonb_build_object('project_status',m.project_status,'milestone_status',m.milestone_status)
             FROM task_relationship_state r JOIN task_project_membership m USING (id) WHERE r.id=$1",
        )
        .bind(id)
        .fetch_one(conn)
        .await?;
        serde_json::from_value(state).map_err(|_| Error::Internal)
    }

    pub(super) fn restriction(&self, current: Status, next: Status) -> Option<Restriction> {
        if current == next {
            return None;
        }
        match (current, next) {
            (Status::Done, Status::Open) if self.project_status.as_deref() == Some("cancelled") => {
                Some(Restriction::Rule(
                    "A task in a cancelled project cannot be reopened.",
                ))
            }
            (Status::Done, Status::Open) if self.project_status.as_deref() == Some("completed") => {
                Some(Restriction::Rule(
                    "Reopen the project before reopening this task.",
                ))
            }
            (Status::Done, Status::Open)
                if self.milestone_status.as_deref() == Some("cancelled") =>
            {
                Some(Restriction::Rule(
                    "A task in a cancelled milestone cannot be reopened.",
                ))
            }
            (Status::Done, Status::Open)
                if self.milestone_status.as_deref() == Some("completed") =>
            {
                Some(Restriction::Rule(
                    "Reopen the milestone before reopening this task.",
                ))
            }
            (Status::Done, Status::Open) if self.parent_status.as_deref() == Some("cancelled") => {
                Some(Restriction::Rule(
                    "A subtask of a cancelled parent cannot be reopened.",
                ))
            }
            (Status::Done, Status::Open) if self.parent_status.as_deref() == Some("done") => Some(
                Restriction::Rule("Reopen the parent task before reopening this subtask."),
            ),
            (_, Status::Done | Status::Cancelled) if self.active_children > 0 => Some(
                Restriction::Rule("Complete or cancel the active subtasks first."),
            ),
            (_, Status::InProgress | Status::Done) if self.blocked => Some(Restriction::Blocked),
            _ => None,
        }
    }
}

pub(super) async fn transition_error(
    conn: &mut PgConnection,
    id: i64,
    reason: Restriction,
) -> Result<Error> {
    if let Restriction::Rule(message) = reason {
        return Ok(Error::Invalid(message));
    }
    let blockers: Vec<(i64, String, String)> = sqlx::query_as(
        "SELECT p.id, p.title, p.status FROM task_dependencies d
         JOIN tasks p ON p.id=d.prerequisite_id
         WHERE d.task_id=$1 AND p.status<>'done' ORDER BY p.id",
    )
    .bind(id)
    .fetch_all(conn)
    .await?;
    Ok(Error::Blocked(blockers))
}

#[derive(Deserialize)]
pub(super) struct DependencyEdit {
    version: i32,
    prerequisite_ids: Vec<i64>,
}

pub(super) async fn update_prerequisites(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Path(id): Path<i64>,
    Json(mut input): Json<DependencyEdit>,
) -> Result<Json<Value>> {
    let requested = &mut input.prerequisite_ids;
    requested.sort_unstable();
    if requested.iter().any(|&other| other <= 0 || other == id)
        || requested.windows(2).any(|pair| pair[0] == pair[1])
    {
        return Err(Error::Invalid(
            "Choose distinct prerequisites other than this task.",
        ));
    }
    let mut tx = write_transaction(&auth, &staff).await?;
    let task = lock_task(&mut tx, id, input.version).await?;
    crate::maintenance::execution::exclude_relationship(&mut tx, id).await?;
    if !task.status.is_active() {
        return Err(Error::Invalid(
            "Only active tasks can change prerequisites.",
        ));
    }
    let previous: Vec<i64> = sqlx::query_scalar(
        "SELECT prerequisite_id FROM task_dependencies WHERE task_id=$1 ORDER BY prerequisite_id",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    let added: Vec<i64> = requested
        .iter()
        .copied()
        .filter(|other| previous.binary_search(other).is_err())
        .collect();
    if !added.is_empty() {
        if task.status != Status::Open {
            return Err(Error::Invalid("Add prerequisites while the task is Open."));
        }
        let existing: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM tasks WHERE id=ANY($1) AND status<>'cancelled'
             AND NOT EXISTS (SELECT 1 FROM maintenance_occurrences o WHERE o.task_id=tasks.id)",
        )
        .bind(&added)
        .fetch_one(&mut *tx)
        .await?;
        if existing != added.len() as i64 {
            return Err(Error::Invalid(
                "Choose existing prerequisites that are not cancelled.",
            ));
        }
        // Follow explicit prerequisites and the children each parent waits for.
        let cyclic: bool = sqlx::query_scalar(
            "WITH RECURSIVE reachable(id) AS (
                SELECT unnest($1::bigint[])
                UNION
                SELECT next.id FROM reachable r
                CROSS JOIN LATERAL (
                    SELECT prerequisite_id AS id FROM task_dependencies WHERE task_id=r.id
                    UNION ALL SELECT id FROM tasks WHERE parent_id=r.id
                ) next
                WHERE r.id<>$2
             ) SELECT EXISTS(SELECT 1 FROM reachable WHERE id=$2)",
        )
        .bind(&added)
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if cyclic {
            return Err(Error::Invalid(
                "This prerequisite would create a circular dependency.",
            ));
        }
    }
    if previous.as_slice() != requested.as_slice() {
        sqlx::query("DELETE FROM task_dependencies WHERE task_id=$1 AND prerequisite_id<>ALL($2)")
            .bind(id)
            .bind(&*requested)
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT INTO task_dependencies SELECT $1, unnest($2::bigint[])")
            .bind(id)
            .bind(&added)
            .execute(&mut *tx)
            .await?;
        super::touch_task(&mut tx, id).await?;
        record(
            &mut tx,
            id,
            staff.id,
            "prerequisites_changed",
            Some(task.status),
            Some(json!({ "before": previous, "after": requested })),
        )
        .await?;
    }
    let detail = read_detail(&mut tx, id).await?;
    tx.commit().await?;
    Ok(detail)
}
