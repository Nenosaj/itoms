use super::ticket_tests::{fixture, json_call, regression::Sandbox, send};
use axum::{Router, body::Body, http::StatusCode};
use serde_json::{Value, json};

const ORIGIN: &str = "http://127.0.0.1:5173";

async fn request(
    app: &Router,
    method: &str,
    path: &str,
    token: &str,
    body: Value,
    expected: StatusCode,
) -> Value {
    let (status, value) = json_call(app, method, path, token, body).await;
    assert_eq!(status, expected, "{method} {path}");
    value
}

async fn get(app: &Router, path: &str, token: &str) -> Value {
    request(app, "GET", path, token, Value::Null, StatusCode::OK).await
}

fn edit(fields: &Value, row: &Value, status: &str) -> Value {
    let mut fields = fields.clone();
    fields["version"] = row["record"]["version"].clone();
    fields["status"] = json!(status);
    fields
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn governance_calculates_every_rating_pair_and_rejects_history_mutation() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (actor, token) = fixture(&db.owner, "governance-score-auditor").await;
        for likelihood in 1..=5 {
            for impact in 1..=5 {
                let score = likelihood * impact;
                let classification = match score {
                    1..=4 => "low",
                    5..=11 => "medium",
                    12..=19 => "high",
                    20..=25 => "critical",
                    _ => unreachable!(),
                };
                let data = json!({
                    "title":format!("Synthetic pair {likelihood} × {impact}"),"description":"Synthetic risk grid",
                    "strategy":"mitigate","initial_likelihood":likelihood,"initial_impact":impact,
                    "residual_likelihood":impact,"residual_impact":likelihood,
                    "initial_score":999,"residual_score":999,"initial_class":"forged","residual_class":"forged"
                });
                let row = request(&app,"POST","/api/risks",&token,data,StatusCode::CREATED).await;
                assert_eq!(row["record"]["initial_score"],score);
                assert_eq!(row["record"]["residual_score"],score);
                assert_eq!(row["record"]["initial_class"],classification);
                assert_eq!(row["record"]["residual_class"],classification);
            }
        }
        for field in ["residual_likelihood","residual_impact"] {
            let mut data = json!({"title":"Synthetic invalid pair","description":"Rating",
                "initial_likelihood":1,"initial_impact":1,"strategy":"mitigate"});
            data[field] = json!(0);
            request(&app,"POST","/api/risks",&token,data,StatusCode::BAD_REQUEST).await;
        }
        let history = get(&app,"/api/risks/1/history",&token).await;
        assert_eq!(history["items"][0]["actor_id"],actor);
        assert_eq!(history["items"][0]["details"]["record"]["initial_score"],1);
        for statement in [
            "UPDATE service_activity SET details='{}' WHERE risk_id=1",
            "DELETE FROM service_activity WHERE risk_id=1",
            "UPDATE auth_audit SET event='manipulated' WHERE risk_id=1",
        ] {
            let error=sqlx::query(statement).execute(&db.runtime).await.unwrap_err();
            assert_eq!(error.as_database_error().unwrap().code().as_deref(),Some("42501"));
        }
        assert_eq!(get(&app,"/api/risks/1/history",&token).await,history);
    }).await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn governance_risk_scores_lifecycle_and_concurrent_assessment_history() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (owner, token) = fixture(&db.owner, "risk-author").await;
        let (_, reviewer) = fixture(&db.owner, "risk-reviewer").await;
        let classes: Vec<String> = sqlx::query_scalar(
            "SELECT governance_risk_class(n) FROM unnest(ARRAY[1,4,5,11,12,19,20,25]) n",
        ).fetch_all(&db.runtime).await.unwrap();
        assert_eq!(classes, ["low","low","medium","medium","high","high","critical","critical"]);
        let mut fields = json!({"title":"Synthetic availability risk","description":"Synthetic outage",
            "consequences":"Synthetic interrupted work","controls":"Synthetic backup",
            "initial_likelihood":5,"initial_impact":4,"residual_likelihood":2,"strategy":"accept","assignee_ids":[owner],
            "initial_score":1,"residual_class":"critical"});
        let path = "/api/risks/1";
        let invalid = json!({"title":"Synthetic invalid","description":"Rating","initial_likelihood":6,"initial_impact":1,"strategy":"mitigate"});
        request(&app,"POST","/api/risks",&token,invalid,StatusCode::BAD_REQUEST).await;
        let draft = request(&app,"POST","/api/risks",&token,fields.clone(),StatusCode::CREATED).await;
        assert_eq!(draft["record"]["reference"],"RSK-000001");
        assert_eq!(draft["record"]["initial_score"],20);
        assert_eq!(draft["record"]["initial_class"],"critical");
        assert!(draft["record"]["residual_score"].is_null());
        request(&app,"PUT",path,&token,edit(&fields,&draft,"treatment_in_progress"),StatusCode::BAD_REQUEST).await;
        request(&app,"PUT",path,&token,edit(&fields,&draft,"assessed"),StatusCode::BAD_REQUEST).await;
        fields["review_notes"] = json!("Synthetic assessment documented");
        request(&app,"PUT",path,&token,edit(&fields,&draft,"assessed"),StatusCode::BAD_REQUEST).await;
        fields["review_date"] = json!("2026-12-24");
        fields["justification"] = json!("Synthetic documented acceptance");
        let assessment = request(&app,"PUT",path,&reviewer,edit(&fields,&draft,"assessed"),StatusCode::OK).await;
        assert!(assessment["record"]["assessed_at"].is_string());
        assert_eq!(assessment["record"]["status"],"assessed");
        let mut altered = fields.clone(); altered["initial_likelihood"]=json!(1);
        request(&app,"PUT",path,&token,edit(&altered,&assessment,"monitoring"),StatusCode::BAD_REQUEST).await;
        request(&app,"PUT",path,&token,edit(&fields,&assessment,"treatment_in_progress"),StatusCode::BAD_REQUEST).await;
        let monitoring = request(&app,"PUT",path,&token,edit(&fields,&assessment,"monitoring"),StatusCode::OK).await;
        fields["treatment_outcome"] = json!("Synthetic monitored acceptance");
        request(&app,"PUT",path,&token,edit(&fields,&monitoring,"closed"),StatusCode::BAD_REQUEST).await;
        fields["residual_impact"] = json!(3);
        let action = edit(&fields,&monitoring,"closed");
        let (first, second) = tokio::join!(json_call(&app,"PUT",path,&token,action.clone()), json_call(&app,"PUT",path,&reviewer,action));
        assert!(matches!((first.0,second.0),(StatusCode::OK,StatusCode::CONFLICT)|(StatusCode::CONFLICT,StatusCode::OK)));
        let closed = get(&app,path,&token).await;
        assert_eq!(closed["record"]["residual_score"],6);
        assert_eq!(closed["record"]["residual_class"],"medium");
        request(&app,"PUT",path,&token,edit(&fields,&closed,"reopened"),StatusCode::BAD_REQUEST).await;
        fields["reason"] = json!("Synthetic control changed");
        let reopened = request(&app,"PUT",path,&token,edit(&fields,&closed,"reopened"),StatusCode::OK).await;
        assert_eq!(reopened["record"]["treatment_outcome"],"");
        let history = get(&app,"/api/risks/1/history",&token).await;
        assert_eq!(history["items"][0]["details"]["previous"]["treatment_outcome"],"Synthetic monitored acceptance");
        assert_eq!(history["items"][0]["details"]["previous"]["residual_score"],6);
        assert_eq!(history["items"][3]["actor"],"risk-reviewer");
        assert_eq!(history["items"][3]["details"]["record"]["initial_score"],20);
    }).await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn governance_links_deadlines_evidence_and_audit_are_integrated() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (owner, token) = fixture(&db.owner,"finding-author").await;
        let (peer, colleague) = fixture(&db.owner,"finding-peer").await;
        let dates: (String,String,String) = sqlx::query_as("SELECT (today-1)::text,today::text,(today+1)::text FROM (SELECT (now() AT TIME ZONE 'Asia/Manila')::date AS today) d").fetch_one(&db.owner).await.unwrap();
        let fields = json!({"title":"Synthetic review finding","description":"Synthetic correction needed",
            "category":"security","source":"assessment","source_reference":"SYNTHETIC-A1",
            "severity":"high","recommended_action":"Synthetic remediation","assignee_ids":[owner,peer],"deadline":dates.0});
        request(&app,"GET","/api/findings","",Value::Null,StatusCode::UNAUTHORIZED).await;
        let (status,_,_) = send(&app,"POST","/api/findings",&token,"http://example.invalid",Body::from(fields.to_string())).await;
        assert_eq!(status,StatusCode::FORBIDDEN);
        let mut finding = request(&app,"POST","/api/findings",&token,fields.clone(),StatusCode::CREATED).await;
        assert_eq!(finding["record"]["reference"],"FND-000001");
        let risk = request(&app,"POST","/api/risks",&token,json!({"title":"Synthetic control risk","description":"Synthetic impact",
            "initial_likelihood":4,"initial_impact":4,"strategy":"mitigate","deadline":dates.1,"review_date":dates.1,
            "assignee_ids":[owner]}),StatusCode::CREATED).await;
        let task = request(&app,"POST","/api/tasks",&token,json!({"title":"Synthetic remedial task","priority":"medium"}),StatusCode::CREATED).await;
        let project = request(&app,"POST","/api/projects",&token,json!({"title":"Synthetic mitigation project","priority":"medium"}),StatusCode::CREATED).await;
        let problem = request(&app,"POST","/api/problems",&token,json!({"title":"Synthetic recurring issue","description":"Synthetic","priority":"medium"}),StatusCode::CREATED).await;
        let change = request(&app,"POST","/api/changes",&token,json!({"title":"Synthetic planned correction","description":"Synthetic","change_type":"normal","risk":"low"}),StatusCode::CREATED).await;
        for (kind,id) in [("risk",&risk["record"]["id"]),("task",&task["id"]),("project",&project["id"]),
            ("problem",&problem["record"]["id"]),("change",&change["record"]["id"])] {
            finding = request(&app,"PUT","/api/findings/1/links",&token,json!({"version":finding["record"]["version"],
                "kind":kind,"target_id":id,"linked":true}),StatusCode::OK).await;
        }
        request(&app,"PUT","/api/findings/1/links",&token,json!({"version":finding["record"]["version"],
            "kind":"project","target_id":999,"linked":true}),StatusCode::NOT_FOUND).await;
        for kind in ["risk","task","project","problem","change"] {
            let links = get(&app,&format!("/api/service-links/{kind}/1"),&colleague).await;
            assert_eq!(links["items"][0]["kind"],"finding");
        }
        let visible = get(&app,"/api/findings?q=SYNTHETIC-A1&category=security&source=assessment&due=overdue",&colleague).await;
        assert_eq!(visible["items"].as_array().unwrap().len(),1);
        let dashboard = get(&app,"/api/dashboard",&token).await;
        for section in ["findings","risks","elevated_risks","remediation_overdue","risk_reviews"] {
            assert_eq!(dashboard["sections"][section]["total"],1, "{section}");
        }
        assert_eq!(get(&app,"/api/workspace",&colleague).await["sections"]["findings"]["total"],1);
        assert_eq!(get(&app,"/api/workspace",&colleague).await["sections"]["risks"]["total"],0);
        let calendar = get(&app,&format!("/api/calendar?from={}&to={}&assignee={owner}",dates.0,dates.2),&token).await;
        let entries = calendar["items"].as_array().unwrap();
        let kinds: Vec<_> = entries.iter().filter_map(|entry|entry["kind"].as_str()).collect();
        assert_eq!(kinds,["remediation_deadline","risk_review","treatment_deadline"]);
        assert_eq!(entries[0]["overdue"],true);
        let upload = format!("/api/findings/1/evidence?name=verification.txt&version={}",finding["record"]["version"]);
        let (code,_,bytes) = send(&app,"POST",&upload,&colleague,ORIGIN,Body::from("Synthetic evidence")).await;
        assert_eq!(code,StatusCode::CREATED);
        let finding: Value = serde_json::from_slice(&bytes).unwrap();
        let evidence = finding["evidence"][0]["id"].as_i64().unwrap();
        let download = format!("/api/findings/1/evidence/{evidence}");
        assert_eq!(send(&app,"GET",&download,"",ORIGIN,Body::empty()).await.0,StatusCode::UNAUTHORIZED);
        assert_eq!(send(&app,"GET",&format!("/api/risks/1/evidence/{evidence}"),&token,ORIGIN,Body::empty()).await.0,StatusCode::NOT_FOUND);
        request(&app,"PUT","/api/findings/1",&token,edit(&fields,&finding,"resolved"),StatusCode::BAD_REQUEST).await;
        let mut resolution = fields.clone(); resolution["resolution"]=json!("Synthetic remediation results");
        sqlx::raw_sql("CREATE FUNCTION reject_governance_audit() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN
            IF NEW.event='finding_resolved' THEN RAISE EXCEPTION 'test audit failure'; END IF; RETURN NEW; END $$;
            CREATE TRIGGER reject_governance BEFORE INSERT ON auth_audit FOR EACH ROW EXECUTE FUNCTION reject_governance_audit();")
            .execute(&db.owner).await.unwrap();
        request(&app,"PUT","/api/findings/1",&token,edit(&resolution,&finding,"resolved"),StatusCode::INTERNAL_SERVER_ERROR).await;
        assert_eq!(get(&app,"/api/findings/1",&token).await["record"]["version"],finding["record"]["version"]);
        assert_eq!(get(&app,"/api/findings/1/history",&token).await["items"][0]["event"],"evidence_added");
        sqlx::query("DROP TRIGGER reject_governance ON auth_audit").execute(&db.owner).await.unwrap();
        let resolved = request(&app,"PUT","/api/findings/1",&token,edit(&resolution,&finding,"resolved"),StatusCode::OK).await;
        let contributed = get(&app,"/api/workspace?section=contributions",&token).await;
        assert_eq!(contributed["sections"]["contributions"]["items"][0]["actor"],"finding-author");
        assert_eq!(contributed["sections"]["contributions"]["items"][0]["action"],"resolved");
        assert_eq!(get(&app,"/api/workspace?section=contributions",&colleague).await["sections"]["contributions"]["total"],0);
        assert_eq!(get(&app,"/api/risks/1",&token).await["record"]["status"],"identified");
        assert_eq!(get(&app,"/api/tasks/1",&token).await["status"],"open");
        request(&app,"PUT","/api/findings/1",&token,edit(&resolution,&resolved,"reopened"),StatusCode::BAD_REQUEST).await;
        resolution["reason"]=json!("Synthetic recurrence");
        let reopened=request(&app,"PUT","/api/findings/1",&colleague,edit(&resolution,&resolved,"reopened"),StatusCode::OK).await;
        assert_eq!(reopened["record"]["resolution"],"");
        assert_eq!(get(&app,"/api/findings/1/history",&token).await["items"][0]["details"]["previous"]["resolution"],"Synthetic remediation results");
        request(&app,"PUT","/api/findings/1",&token,edit(&fields,&reopened,"cancelled"),StatusCode::BAD_REQUEST).await;
    }).await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn governance_reviews_and_deadlines_switch_at_manila_midnight() {
    Sandbox::with(|db| async move {
        let (actor, _) = fixture(&db.owner, "governance-clock").await;
        sqlx::query("INSERT INTO findings(title,description,category,severity,source,deadline,created_by)
            VALUES ('Synthetic Manila finding','Synthetic','operations','high','inspection','2000-01-01',$1)")
            .bind(actor).execute(&db.owner).await.unwrap();
        sqlx::query("INSERT INTO risks(title,description,initial_likelihood,initial_impact,strategy,deadline,review_date,created_by)
            VALUES ('Synthetic Manila current','Synthetic',1,1,'mitigate','2000-01-01','2000-01-01',$1),
                   ('Synthetic Manila review boundary','Synthetic',2,2,'mitigate',NULL,'2000-01-08',$1)")
            .bind(actor).execute(&db.owner).await.unwrap();
        sqlx::query("INSERT INTO service_assignments(finding_id,user_id,slot) VALUES (1,$1,1)")
            .bind(actor).execute(&db.owner).await.unwrap();
        sqlx::query("INSERT INTO service_assignments(risk_id,user_id,slot) VALUES (1,$1,1)")
            .bind(actor).execute(&db.owner).await.unwrap();
        for (clock, day, deadline_section, overdue, upcoming_review) in [
            ("TIMESTAMPTZ '2000-01-01 15:59:59+00'","2000-01-01","due_today",false,1),
            ("TIMESTAMPTZ '2000-01-01 16:00:00+00'","2000-01-02","overdue",true,2),
        ] {
            let query = crate::calendar::QUERY.replace("statement_timestamp()",clock);
            let result: String = sqlx::query_scalar(&query)
                .bind("2000-01-01").bind("2000-01-02").bind(None::<&str>).bind("active").bind(actor)
                .bind(None::<&str>).bind(None::<&str>).bind(None::<i64>).bind(251_i64)
                .fetch_one(&db.runtime).await.unwrap();
            let calendar: Value = serde_json::from_str(&result).unwrap();
            assert_eq!(calendar["today"],day);
            let entries = calendar["items"].as_array().unwrap();
            assert_eq!(entries.len(),3);
            assert!(entries.iter().all(|entry|entry["overdue"]==overdue));
            let query = crate::operations::QUERY.replace("statement_timestamp()",clock);
            for viewer in [None,Some(actor)] {
                let result: String = sqlx::query_scalar(&query).bind(viewer).bind(None::<&str>)
                    .bind(None::<i64>).bind(None::<&str>).bind(None::<i64>).bind(9_i64)
                    .fetch_one(&db.runtime).await.unwrap();
                let operations: Value = serde_json::from_str(&result).unwrap();
                if viewer.is_some() {
                    assert_eq!(operations["sections"][deadline_section]["total"],2);
                    assert_eq!(operations["sections"]["risk_reviews"]["items"][0]["id"],1);
                    assert_eq!(operations["sections"]["risk_reviews"]["items"][0]["overdue"],overdue);
                } else {
                    assert_eq!(operations["sections"]["risk_reviews"]["total"],1);
                    assert_eq!(operations["sections"]["risk_reviews"]["items"][0]["id"],upcoming_review);
                    assert_eq!(operations["sections"]["remediation_overdue"]["total"], i64::from(overdue));
                }
            }
        }
    }).await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn governance_json_accepts_multilingual_and_escaped_maximum_fields() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (_, token) = fixture(&db.owner,"governance-json-author").await;
        let text = "🧪".repeat(8000);
        let mut fields = json!({"title":"🧪".repeat(160),"initial_likelihood":3,"initial_impact":3,"strategy":"mitigate"});
        for field in ["description","consequences","controls","treatment_plan","justification","review_notes","treatment_outcome","reason"] {
            fields[field] = json!(&text);
        }
        let escaped = fields.to_string().replace('🧪',r"\ud83e\uddea");
        let (status,_,_) = send(&app,"POST","/api/risks",&token,ORIGIN,Body::from(escaped)).await;
        assert_eq!(status,StatusCode::CREATED);
        let risk = get(&app,"/api/risks/1",&token).await;
        let escaped = edit(&fields,&risk,"identified").to_string().replace('🧪',r"\ud83e\uddea");
        assert_eq!(send(&app,"PUT","/api/risks/1",&token,ORIGIN,Body::from(escaped)).await.0,StatusCode::OK);
        let mut finding = json!({"title":"🧪".repeat(160),"description":&text,"source_reference":"🧪".repeat(200),
            "recommended_action":&text,"resolution":&text,"reason":&text,"category":"documentation","source":"audit","severity":"low"});
        let escaped = finding.to_string().replace('🧪',r"\ud83e\uddea");
        assert_eq!(send(&app,"POST","/api/findings",&token,ORIGIN,Body::from(escaped)).await.0,StatusCode::CREATED);
        let saved = get(&app,"/api/findings/1",&token).await;
        finding = edit(&finding,&saved,"in_progress");
        let escaped = finding.to_string().replace('🧪',r"\ud83e\uddea");
        assert_eq!(send(&app,"PUT","/api/findings/1",&token,ORIGIN,Body::from(escaped)).await.0,StatusCode::OK);
        fields["consequences"] = json!("界".repeat(8001));
        request(&app,"POST","/api/risks",&token,fields,StatusCode::BAD_REQUEST).await;
        assert_eq!(send(&app,"POST","/api/findings",&token,ORIGIN,Body::from(" ".repeat(1024*1024))).await.0,StatusCode::PAYLOAD_TOO_LARGE);
    }).await;
}
