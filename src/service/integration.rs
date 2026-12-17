use super::ticket_tests::{fixture, json_call, regression::Sandbox, send};
use axum::{
    Router,
    body::Body,
    http::{StatusCode, header},
};
use serde_json::{Value, json};

const ORIGIN: &str = "http://127.0.0.1:5173";

async fn call(
    app: &Router,
    method: &str,
    path: &str,
    token: &str,
    fields: Value,
    expected: StatusCode,
) -> Value {
    let (code, row) = json_call(app, method, path, token, fields).await;
    assert_eq!(code, expected, "{method} {path}: {row}");
    row
}

async fn get(app: &Router, path: &str, token: &str) -> Value {
    call(app, "GET", path, token, Value::Null, StatusCode::OK).await
}
async fn post(app: &Router, path: &str, token: &str, fields: Value) -> Value {
    call(app, "POST", path, token, fields, StatusCode::CREATED).await
}
async fn edit(
    app: &Router,
    path: &str,
    token: &str,
    base: &Value,
    record: &Value,
    next: &str,
    expected: StatusCode,
) -> Value {
    let mut input = base.clone();
    input["version"] = record["record"]["version"].clone();
    input["status"] = json!(next);
    call(app, "PUT", path, token, input, expected).await
}
fn change_fields(kind: &str, risk: &str, assignee: i64) -> Value {
    json!({"title":"Synthetic service change","description":"Synthetic implementation record","change_type":kind,"risk":risk,
        "assignee_ids":[assignee],"justification":"Synthetic urgency and business reason","impact":"Synthetic impact",
        "implementation_plan":"Synthetic manual implementation","rollback_plan":"Synthetic manual rollback"})
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn completion_requires_recorded_validation_or_evidence_from_implementation() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (actor, token) = fixture(&db.owner, "validation-implementer").await;
        let mut fields = change_fields("normal", "low", actor);
        fields["planned_start_local"] = json!("2026-12-22T10:00");
        fields["planned_end_local"] = json!("2026-12-22T11:00");
        let draft = post(&app, "/api/changes", &token, fields.clone()).await;
        let path = "/api/changes/1";
        let upload = |filename: &str, row: &Value| {
            format!(
                "{path}/evidence?name={filename}&version={}",
                row["record"]["version"]
            )
        };
        let (status, _, bytes) = send(
            &app,
            "POST",
            &upload("planning.txt", &draft),
            &token,
            ORIGIN,
            Body::from("Synthetic pre-implementation planning notes"),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        let draft: Value = serde_json::from_slice(&bytes).unwrap();
        let planned = edit(
            &app,
            path,
            &token,
            &fields,
            &draft,
            "planned",
            StatusCode::OK,
        )
        .await;
        let running = edit(
            &app,
            path,
            &token,
            &fields,
            &planned,
            "in_progress",
            StatusCode::OK,
        )
        .await;
        let mut outcome = fields.clone();
        outcome["outcome"] = json!("Synthetic implementation finished");
        edit(
            &app,
            path,
            &token,
            &outcome,
            &running,
            "completed",
            StatusCode::BAD_REQUEST,
        )
        .await;
        outcome["validation"] = json!(" \t\n\u{00a0}");
        edit(
            &app,
            path,
            &token,
            &outcome,
            &running,
            "completed",
            StatusCode::BAD_REQUEST,
        )
        .await;
        assert_eq!(
            get(&app, path, &token).await["record"]["version"],
            running["record"]["version"]
        );
        let (status, _, bytes) = send(
            &app,
            "POST",
            &upload("verification.txt", &running),
            &token,
            ORIGIN,
            Body::from("Synthetic validation performed during implementation"),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        let running: Value = serde_json::from_slice(&bytes).unwrap();
        let completed = edit(
            &app,
            path,
            &token,
            &outcome,
            &running,
            "completed",
            StatusCode::OK,
        )
        .await;
        assert_eq!(completed["record"]["validation"], "");
        assert_eq!(completed["evidence"].as_array().unwrap().len(), 2);

        let draft = post(&app, "/api/changes", &token, fields.clone()).await;
        let path = "/api/changes/2";
        let planned = edit(
            &app,
            path,
            &token,
            &fields,
            &draft,
            "planned",
            StatusCode::OK,
        )
        .await;
        let running = edit(
            &app,
            path,
            &token,
            &fields,
            &planned,
            "in_progress",
            StatusCode::OK,
        )
        .await;
        outcome["validation"] = json!("  Documented synthetic verification results  ");
        let completed = edit(
            &app,
            path,
            &token,
            &outcome,
            &running,
            "completed",
            StatusCode::OK,
        )
        .await;
        assert_eq!(
            completed["record"]["validation"],
            "Documented synthetic verification results"
        );
        assert!(completed["evidence"].as_array().unwrap().is_empty());
    })
    .await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn service_record_json_accepts_maximum_escaped_unicode_and_remains_bounded() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (actor, token) = fixture(&db.owner, "json-limit-implementer").await;
        let text = "🧪".repeat(8000);
        let mut change = change_fields("normal", "low", actor);
        change["title"] = json!("🧪".repeat(160));
        change["procedure_reference"] = json!("🧪".repeat(200));
        for field in ["description", "justification", "risk_assessment", "impact", "implementation_plan",
            "rollback_plan", "outcome", "validation", "reason"] {
            change[field] = json!(&text);
        }
        let send_record = |method: &'static str, path: &'static str, data: &Value| {
            // A fully escaped supplementary character needs both UTF-16 code units.
            let escaped = data.to_string().replace('🧪', r"\ud83e\uddea");
            send(&app, method, path, &token, ORIGIN, Body::from(escaped))
        };
        let (status, _, bytes) = send_record("POST", "/api/changes", &change).await;
        assert_eq!(status, StatusCode::CREATED);
        let draft: Value = serde_json::from_slice(&bytes).unwrap();
        change["version"] = draft["record"]["version"].clone();
        change["status"] = json!("draft");
        let (status, _, bytes) = send_record("PUT", "/api/changes/1", &change).await;
        assert_eq!(status, StatusCode::OK);
        let updated: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(updated["record"]["validation"], text);
        change["description"] = json!("🧪".repeat(8001));
        let (status, _, _) = send_record("POST", "/api/changes", &change).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        let mixed = "研🧪\"\\\n".repeat(1600);
        let mut problem = json!({"title":"最大長の問題", "priority":"high", "description":mixed,
            "investigation":mixed,"root_cause":mixed,"workaround":mixed,"resolution":mixed,"reason":mixed});
        let (status, _, bytes) = send_record("POST", "/api/problems", &problem).await;
        assert_eq!(status, StatusCode::CREATED);
        let open: Value = serde_json::from_slice(&bytes).unwrap();
        problem["version"] = open["record"]["version"].clone();
        problem["status"] = json!("investigating");
        let (status, _, _) = send_record("PUT", "/api/problems/1", &problem).await;
        assert_eq!(status, StatusCode::OK);
        problem["investigation"] = json!("界".repeat(8001));
        let (status, _, _) = send_record("POST", "/api/problems", &problem).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        let oversized = format!("{}{}", " ".repeat(1024 * 1024), change);
        let (status, _, _) = send(&app, "POST", "/api/changes", &token, ORIGIN, Body::from(oversized)).await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    }).await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn problems_keep_linked_work_independent_and_preserve_resolution_evidence() {
    Sandbox::with(|db| async move {
        let app=db.app();
        let (alice,token)=fixture(&db.owner,"problem-author").await;
        let (bob,peer)=fixture(&db.owner,"problem-peer").await;
        call(&app,"GET","/api/problems","",Value::Null,StatusCode::UNAUTHORIZED).await;
        let problem=json!({"title":"Synthetic recurring failure","description":"Synthetic investigation","priority":"high","assignee_ids":[alice,bob]});
        assert_eq!(send(&app,"POST","/api/problems",&token,"",Body::from(problem.to_string())).await.0,StatusCode::FORBIDDEN);
        let row=post(&app,"/api/problems",&token,problem.clone()).await;
        assert_eq!(row["record"]["reference"],"PRB-000001");
        let path="/api/problems/1";
        edit(&app,path,&token,&problem,&row,"resolved",StatusCode::BAD_REQUEST).await;
        edit(&app,path,&token,&problem,&row,"known_error",StatusCode::BAD_REQUEST).await;
        let mut investigating=problem.clone(); investigating["investigation"]=json!("Synthetic evidence reviewed");
        let row=edit(&app,path,&peer,&investigating,&row,"investigating",StatusCode::OK).await;
        edit(&app,path,&token,&problem,&row,"cancelled",StatusCode::BAD_REQUEST).await;
        let ticket=post(&app,"/api/tickets",&token,json!({"title":"Synthetic incident","description":"Synthetic details","quick":false,"requester":"Sample","department":"Synthetic","category":"General","kind":"incident","impact":1,"urgency":1})).await;
        let task=post(&app,"/api/tasks",&peer,json!({"title":"Synthetic corrective task","priority":"medium"})).await;
        let change=post(&app,"/api/changes",&peer,change_fields("normal","low",bob)).await;
        let mut row=row;
        for (kind,id) in [("ticket",&ticket["id"]),("task",&task["id"]),("change",&change["record"]["id"])] {
            row=call(&app,"PUT",&format!("{path}/links"),&token,json!({"version":row["record"]["version"],"kind":kind,"target_id":id,"linked":true}),StatusCode::OK).await;
        }
        let expected=get(&app,"/api/service-links/problem/1",&token).await;
        assert_eq!(expected["items"].as_array().unwrap().len(),3);
        assert_eq!(get(&app,"/api/service-links/ticket/1",&peer).await["items"][0]["kind"],"problem");
        assert_eq!(get(&app,"/api/service-links/change/1",&peer).await["items"][0]["id"],1);
        assert_eq!(get(&app,"/api/changes/1/history",&peer).await["items"][0]["event"],"linked");
        call(&app,"PUT",&format!("{path}/links"),&token,json!({"version":row["record"]["version"],"kind":"ticket","target_id":999,"linked":true}),StatusCode::NOT_FOUND).await;
        let upload=format!("{path}/evidence?name=evidence.txt&version={}",row["record"]["version"]);
        assert_eq!(send(&app,"POST",&upload,&token,ORIGIN,Body::from("Synthetic proof")).await.0,StatusCode::CREATED);
        assert_eq!(send(&app,"GET","/api/problems/1/evidence/1","",ORIGIN,Body::empty()).await.0,StatusCode::UNAUTHORIZED);
        let (code,headers,bytes)=send(&app,"GET","/api/problems/1/evidence/1",&peer,ORIGIN,Body::empty()).await;
        assert_eq!(code,StatusCode::OK);assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS],"nosniff");assert!(headers[header::CONTENT_DISPOSITION].to_str().unwrap().starts_with("attachment;"));assert_eq!(bytes.as_ref(),b"Synthetic proof");
        assert_eq!(send(&app,"GET","/api/changes/1/evidence/1",&peer,ORIGIN,Body::empty()).await.0,StatusCode::NOT_FOUND);
        let row=get(&app,path,&token).await;
        let mut resolution=investigating; resolution["resolution"]=json!("Original synthetic resolution");
        // Rejecting an audit insert must roll back the matching workflow write and history.
        sqlx::raw_sql("CREATE FUNCTION reject_problem_audit() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN
            IF NEW.event='problem_resolved' THEN RAISE EXCEPTION 'test rollback'; END IF; RETURN NEW; END $$;
            CREATE TRIGGER reject_problem_audit BEFORE INSERT ON auth_audit FOR EACH ROW EXECUTE FUNCTION reject_problem_audit();")
            .execute(&db.owner).await.unwrap();
        edit(&app,path,&token,&resolution,&row,"resolved",StatusCode::INTERNAL_SERVER_ERROR).await;
        assert_eq!(get(&app,path,&token).await["record"]["version"],row["record"]["version"]);
        let history=get(&app,"/api/problems/1/history",&token).await;
        assert!(history["items"].as_array().unwrap().iter().all(|event|event["event"]!="resolved"));
        sqlx::query("DROP TRIGGER reject_problem_audit ON auth_audit").execute(&db.owner).await.unwrap();
        let row=edit(&app,path,&token,&resolution,&row,"resolved",StatusCode::OK).await;
        assert_eq!(get(&app,"/api/tickets/1",&token).await["status"],"open");
        assert_eq!(get(&app,"/api/tasks/1",&token).await["status"],"open");
        edit(&app,path,&peer,&resolution,&row,"reopened",StatusCode::BAD_REQUEST).await;
        resolution["reason"]=json!("Recurred");
        let row=edit(&app,path,&peer,&resolution,&row,"reopened",StatusCode::OK).await;
        assert_eq!(row["record"]["resolution"],"");
        let history=get(&app,"/api/problems/1/history",&token).await;
        assert_eq!(history["items"][0]["details"]["previous"]["resolution"],"Original synthetic resolution");
        assert_eq!(history["items"][0]["actor"],"problem-peer");
        assert_eq!(get(&app,"/api/workspace",&peer).await["sections"]["problems"]["total"],1);
        assert_eq!(get(&app,"/api/dashboard",&token).await["sections"]["problems"]["total"],1);
    }).await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn high_risk_change_serializes_peer_approval_and_invalidates_material_edits() {
    Sandbox::with(|db| async move {
        let app=db.app(); let (owner,token)=fixture(&db.owner,"change-submitter").await;
        let (reviewer,peer)=fixture(&db.owner,"change-reviewer").await;
        sqlx::query("UPDATE auth_users SET role='operator' WHERE id=$1").bind(reviewer).execute(&db.owner).await.unwrap();
        let (tomorrow,after,to):(String,String,String)=sqlx::query_as("SELECT (d+1)::text,(d+2)::text,(d+4)::text FROM (SELECT (now() AT TIME ZONE 'Asia/Manila')::date d) x").fetch_one(&db.owner).await.unwrap();
        let mut fields=change_fields("normal","high",owner);
        fields["planned_start_local"]=json!(format!("{tomorrow}T23:30")); fields["planned_end_local"]=json!(format!("{after}T00:30"));
        let path="/api/changes/1";
        let draft=post(&app,"/api/changes",&token,fields.clone()).await;
        assert_eq!(draft["record"]["reference"],"CHG-000001");
        edit(&app,path,&token,&fields,&draft,"in_progress",StatusCode::BAD_REQUEST).await;
        let pending=edit(&app,path,&token,&fields,&draft,"pending_review",StatusCode::OK).await;
        let review_path="/api/changes/1/reviews";
        let approve=|row:&Value| json!({"version":row["record"]["version"],"decision":"approved","comment":"Independent review"});
        call(&app,"POST",review_path,&token,approve(&pending),StatusCode::FORBIDDEN).await;
        assert_eq!(get(&app,"/api/workspace",&peer).await["sections"]["reviews"]["total"],1);
        assert_eq!(get(&app,"/api/workspace",&token).await["sections"]["reviews"]["total"],0);
        let approved=call(&app,"POST",review_path,&peer,approve(&pending),StatusCode::OK).await;
        assert_eq!(approved["record"]["status"],"planned");
        assert_eq!(get(&app,"/api/dashboard",&token).await["sections"]["scheduled_changes"]["total"],1);
        let calendar=get(&app,&format!("/api/calendar?from={tomorrow}&to={to}&record_type=change&assignee={owner}"),&token).await;
        let items=calendar["items"].as_array().unwrap();assert_eq!(items.len(),2);assert_eq!(items[0]["date"],tomorrow);assert_eq!(items[1]["date"],after);assert_ne!(items[0]["id"],items[1]["id"]);
        let mut peer_revision=fields.clone();peer_revision["risk_assessment"]=json!("Updated risk assessment by the prior reviewer");
        let peer_revision=edit(&app,path,&peer,&peer_revision,&approved,"planned",StatusCode::OK).await;
        call(&app,"POST",review_path,&peer,approve(&peer_revision),StatusCode::FORBIDDEN).await;
        call(&app,"POST",review_path,&token,approve(&peer_revision),StatusCode::FORBIDDEN).await;
        let draft=edit(&app,path,&token,&fields,&peer_revision,"draft",StatusCode::OK).await;
        let pending=edit(&app,path,&token,&fields,&draft,"pending_review",StatusCode::OK).await;
        let approved=call(&app,"POST",review_path,&peer,approve(&pending),StatusCode::OK).await;
        fields["rollback_plan"]=json!("Revised synthetic rollback");
        edit(&app,path,&token,&fields,&approved,"in_progress",StatusCode::BAD_REQUEST).await;
        let invalidated=edit(&app,path,&token,&fields,&approved,"planned",StatusCode::OK).await;
        assert_eq!(invalidated["record"]["status"],"pending_review");assert_eq!(invalidated["review"]["outstanding"],"prior");
        assert_eq!(invalidated["review"]["history"].as_array().unwrap().len(),2);
        let (one,two)=tokio::join!(json_call(&app,"POST",review_path,&peer,approve(&invalidated)),json_call(&app,"POST",review_path,&peer,approve(&invalidated)));
        assert!(matches!((one.0,two.0),(StatusCode::OK,StatusCode::CONFLICT)|(StatusCode::CONFLICT,StatusCode::OK)));
        let planned=get(&app,path,&token).await;
        edit(&app,path,&peer,&fields,&planned,"in_progress",StatusCode::FORBIDDEN).await;
        let running=edit(&app,path,&token,&fields,&planned,"in_progress",StatusCode::OK).await;
        assert!(running["record"]["actual_start"].is_string());
        fields["outcome"]=json!("Synthetic implementation completed");
        edit(&app,path,&token,&fields,&running,"completed",StatusCode::BAD_REQUEST).await;
        edit(&app,path,&peer,&fields,&running,"completed",StatusCode::FORBIDDEN).await;
        let upload=format!("{path}/evidence?name=validation.txt&version={}",running["record"]["version"]);
        assert_eq!(send(&app,"POST",&upload,&token,ORIGIN,Body::from("Synthetic validation evidence")).await.0,StatusCode::CREATED);
        let running=get(&app,path,&token).await;
        let completed=edit(&app,path,&token,&fields,&running,"completed",StatusCode::OK).await;
        assert!(completed["record"]["actual_end"].is_string());
        assert_eq!(completed["record"]["started_by"],owner);
    }).await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn standard_and_emergency_paths_enforce_distinct_review_and_outcome_rules() {
    Sandbox::with(|db| async move {
        let app=db.app(); let (actor,token)=fixture(&db.owner,"change-implementer").await;
        let (_,peer)=fixture(&db.owner,"change-independent").await;
        call(&app,"POST","/api/changes",&token,change_fields("standard","medium",actor),StatusCode::BAD_REQUEST).await;
        let mut standard=change_fields("standard","low",actor);
        standard["planned_start_local"]=json!("2026-12-22T10:00");standard["planned_end_local"]=json!("2026-12-22T11:00");
        let row=post(&app,"/api/changes",&token,standard.clone()).await;
        edit(&app,"/api/changes/1",&token,&standard,&row,"planned",StatusCode::BAD_REQUEST).await;
        standard["procedure_reference"]=json!("SYNTHETIC-SOP");standard["procedure_confirmed"]=json!(true);
        let row=edit(&app,"/api/changes/1",&token,&standard,&row,"planned",StatusCode::OK).await;
        edit(&app,"/api/changes/1",&token,&standard,&row,"in_progress",StatusCode::OK).await;
        let mut emergency=change_fields("emergency","critical",actor);
        let row=post(&app,"/api/changes",&token,emergency.clone()).await;
        let path="/api/changes/2";
        let mut missing=emergency.clone();missing["justification"]=json!("");
        edit(&app,path,&token,&missing,&row,"in_progress",StatusCode::BAD_REQUEST).await;
        let row=edit(&app,path,&token,&emergency,&row,"in_progress",StatusCode::OK).await;
        edit(&app,path,&token,&emergency,&row,"failed",StatusCode::BAD_REQUEST).await;
        emergency["outcome"]=json!("Synthetic implementation failed");
        let failed=edit(&app,path,&token,&emergency,&row,"failed",StatusCode::OK).await;
        assert_eq!(failed["review"]["outstanding"],"retrospective");
        let decision=|row:&Value|json!({"version":row["record"]["version"],"decision":"rejected","comment":"Synthetic follow-up required"});
        call(&app,"POST","/api/changes/2/reviews",&token,decision(&failed),StatusCode::FORBIDDEN).await;
        let reviewed=call(&app,"POST","/api/changes/2/reviews",&peer,decision(&failed),StatusCode::OK).await;
        assert!(reviewed["review"]["outstanding"].is_null());
        emergency["outcome"]=json!("Synthetic rollback restored normal operation");
        let rolled=edit(&app,path,&token,&emergency,&reviewed,"rolled_back",StatusCode::OK).await;
        assert_eq!(rolled["review"]["outstanding"],"retrospective");
        assert_eq!(get(&app,"/api/changes?review=true&eligible=true",&peer).await["items"].as_array().unwrap().len(),1);
        let mut medium=change_fields("normal","medium",actor);
        medium["planned_start_local"]=json!("2026-12-22T10:00");medium["planned_end_local"]=json!("2026-12-22T11:00");
        let row=post(&app,"/api/changes",&token,medium.clone()).await;
        let row=edit(&app,"/api/changes/3",&token,&medium,&row,"planned",StatusCode::OK).await;
        let row=edit(&app,"/api/changes/3",&token,&medium,&row,"in_progress",StatusCode::OK).await;
        medium["outcome"]=json!("Synthetic implementation result");medium["validation"]=json!("Synthetic recorded validation result");
        edit(&app,"/api/changes/3",&token,&medium,&row,"completed",StatusCode::OK).await;
        let path="/api/changes/4";
        let row=post(&app,"/api/changes",&token,emergency.clone()).await;
        let row=edit(&app,path,&token,&emergency,&row,"in_progress",StatusCode::OK).await;
        let failed=edit(&app,path,&peer,&emergency,&row,"failed",StatusCode::OK).await;
        assert_eq!(failed["review"]["outstanding"],"retrospective");
        call(&app,"POST","/api/changes/4/reviews",&peer,decision(&failed),StatusCode::FORBIDDEN).await;
    }).await;
}
