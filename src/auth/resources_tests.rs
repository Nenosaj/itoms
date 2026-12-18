use super::{
    crypto,
    ticket_tests::{fixture, json_call, regression::Sandbox, send},
};
use axum::{
    Router,
    body::Body,
    http::{StatusCode, header},
};
use serde_json::{Value, json};

const ORIGIN: &str = "http://127.0.0.1:5173";
const PASSWORD: &str = "synthetic-only-admin-password";

async fn call(
    app: &Router,
    method: &str,
    path: &str,
    token: &str,
    body: Value,
    expected: StatusCode,
) -> Value {
    let (status, data) = json_call(app, method, path, token, body).await;
    assert_eq!(status, expected, "{method} {path}: {data}");
    data
}
fn article() -> Value {
    json!({"title":"Network runbook", "summary":"Synthetic notes", "article_type":"sop", "category":"Lab",
           "tags":["edge-router"],"content":"# Lab\nExample merienda and ログ","references_url":["http://docs.internal/runbook"],"status":"draft"})
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn knowledge_revisions_restore_links_and_secure_files() {
    Sandbox::with(|db| async move {
        let (actor,alpha)=fixture(&db.owner,"kb-alpha").await;
        let (_,beta)=fixture(&db.owner,"kb-beta").await;
        let app=db.app();
        let task:i64=sqlx::query_scalar("INSERT INTO tasks(title,priority,created_by) VALUES('Synthetic linked task','low',$1) RETURNING id")
            .bind(actor).fetch_one(&db.owner).await.unwrap();
        let mut source=article();
        source["links"]=json!([{"kind":"task","record_id":task},{"kind":"task","record_id":task}]);
        let created=call(&app,"POST","/api/knowledge",&alpha,source.clone(),StatusCode::CREATED).await;
        assert_eq!(created["links"].as_array().unwrap().len(),1);
        let id=created["id"].as_i64().unwrap();
        let path=format!("/api/knowledge/{id}");
        let backlinks=call(&app,"GET",&format!("/api/knowledge/links/task/{task}"),&beta,Value::Null,StatusCode::OK).await;
        assert_eq!(backlinks["items"][0]["id"],id);
        let targets=call(&app,"GET","/api/knowledge/targets?kind=task&q=Synthetic",&beta,Value::Null,StatusCode::OK).await;
        assert_eq!(targets[0]["record_id"],task);
        source["version"]=json!(1);
        source["status"]=json!("published");
        source["content"]=json!("Updated story");
        let (a,b)=tokio::join!(
            json_call(&app,"PUT",&path,&alpha,source.clone()),
            json_call(&app,"PUT",&path,&beta,source.clone()),
        );
        assert!([a.0,b.0].contains(&StatusCode::CONFLICT));
        assert!([a.0,b.0].contains(&StatusCode::OK));
        let rev=call(&app,"GET",&format!("{path}/revisions/1"),&beta,Value::Null,StatusCode::OK).await;
        assert_eq!(rev["status"],"draft");
        let restored=call(&app,"POST",&format!("{path}/revisions/1/restore"),&beta,json!({"version":2}),StatusCode::OK).await;
        assert_eq!(restored["version"],3);
        assert_eq!(restored["content"],rev["content"]);
        assert_eq!(restored["status"],"published");
        let list=call(&app,"GET","/api/knowledge?q=edge-router&category=Lab&article_type=sop",&beta,Value::Null,StatusCode::OK).await;
        assert_eq!(list["items"][0]["id"],id);
        let uploaded=send(&app,"POST",&format!("{path}/attachments?name=notes.txt"),&alpha,ORIGIN,
            Body::from("Synthetic evidence")).await;
        assert_eq!(uploaded.0,StatusCode::CREATED);
        let detail=call(&app,"GET",&path,&beta,Value::Null,StatusCode::OK).await;
        let file=detail["attachments"][0]["id"].as_i64().unwrap();
        let file_path=format!("{path}/attachments/{file}");
        let ok=send(&app,"GET",&file_path,&beta,ORIGIN,Body::empty()).await;
        assert_eq!(ok.1[header::CONTENT_DISPOSITION],"attachment; filename=\"notes.txt\"");
        assert_eq!(send(&app,"GET",&file_path,"",ORIGIN,Body::empty()).await.0,StatusCode::UNAUTHORIZED);
        assert_eq!(send(&app,"GET",&format!("/api/knowledge/{}/attachments/{file}",id+1),&beta,ORIGIN,Body::empty()).await.0,StatusCode::NOT_FOUND);
        source["version"]=json!(3);
        source["status"]=json!("archived");
        call(&app,"PUT",&path,&alpha,source.clone(),StatusCode::OK).await;
        let active=call(&app,"GET","/api/knowledge",&alpha,Value::Null,StatusCode::OK).await;
        assert_eq!(active["items"],json!([]));
        let archived=call(&app,"GET","/api/knowledge?status=archived",&alpha,Value::Null,StatusCode::OK).await;
        assert_eq!(archived["items"][0]["id"],id);
        source["links"]=json!([{"kind":"task","record_id":1000}]);
        call(&app,"POST","/api/knowledge",&alpha,source,StatusCode::NOT_FOUND).await;
        sqlx::raw_sql("CREATE FUNCTION reject_knowledge_audit() RETURNS trigger LANGUAGE plpgsql AS $$
            BEGIN IF NEW.event='knowledge_created' THEN RAISE EXCEPTION 'synthetic rollback'; END IF;
            RETURN NEW; END $$;
            CREATE TRIGGER reject_knowledge BEFORE INSERT ON auth_audit
            FOR EACH ROW EXECUTE FUNCTION reject_knowledge_audit()").execute(&db.owner).await.unwrap();
        call(&app,"POST","/api/knowledge",&alpha,article(),StatusCode::INTERNAL_SERVER_ERROR).await;
        assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM knowledge_articles").fetch_one(&db.owner).await.unwrap(),1);
        assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM knowledge_revisions").fetch_one(&db.owner).await.unwrap(),4);
        assert!(sqlx::query("UPDATE knowledge_revisions SET title='forged'").execute(&db.runtime).await.is_err());
    }).await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn knowledge_accepts_maximum_escaped_multilingual_json_and_paginates() {
    Sandbox::with(|db| async move {
        let (_, token) = fixture(&db.owner, "kb-long-json").await;
        let app = db.app();
        let escaped = "\\ud83d\\ude00";
        let mut draft = article();
        draft["title"] = json!("😀".repeat(160));
        draft["category"] = json!("資料".repeat(40));
        draft["summary"] = json!("😀".repeat(600));
        draft["content"] = json!(format!("{}\"\\", "😀".repeat(31_998)));
        draft["tags"] = json!(vec!["😀".repeat(40); 12]);
        draft["references_url"] = json!(vec![
            format!("http://docs.internal/{}", "a".repeat(2027));
            8
        ]);
        let input = serde_json::to_string(&draft)
            .unwrap()
            .replace('😀', escaped);
        let response = send(
            &app,
            "POST",
            "/api/knowledge",
            &token,
            ORIGIN,
            Body::from(input),
        )
        .await;
        assert_eq!(response.0, StatusCode::CREATED);
        draft["content"] = json!("a".repeat(32_001));
        call(
            &app,
            "POST",
            "/api/knowledge",
            &token,
            draft,
            StatusCode::BAD_REQUEST,
        )
        .await;
        let oversized = send(
            &app,
            "POST",
            "/api/knowledge",
            &token,
            ORIGIN,
            Body::from(" ".repeat(650_000)),
        )
        .await;
        assert_eq!(oversized.0, StatusCode::PAYLOAD_TOO_LARGE);
        for _ in 0..25 {
            call(
                &app,
                "POST",
                "/api/knowledge",
                &token,
                article(),
                StatusCode::CREATED,
            )
            .await;
        }
        let first = call(
            &app,
            "GET",
            "/api/knowledge?page=1",
            &token,
            Value::Null,
            StatusCode::OK,
        )
        .await;
        let second = call(
            &app,
            "GET",
            "/api/knowledge?page=2",
            &token,
            Value::Null,
            StatusCode::OK,
        )
        .await;
        assert_eq!(first["items"].as_array().unwrap().len(), 25);
        assert_eq!(second["items"].as_array().unwrap().len(), 1);
        assert_eq!(first["more"], true);
        assert_eq!(second["more"], false);
    })
    .await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn hub_and_activity_enforce_order_date_boundaries_and_audit_visibility() {
    Sandbox::with(|db| async move {
        let (actor,alpha)=fixture(&db.owner,"audit-alpha").await;
        let (operator,beta)=fixture(&db.owner,"audit-operator").await;
        sqlx::query("UPDATE auth_users SET role='operator' WHERE id=$1").bind(operator).execute(&db.owner).await.unwrap();
        let app=db.app();
        let mut hub=json!({"name":"Lab files","description":"Synthetic","category":"Tools","destination":"http://10.0.0.4:8080/docs",
            "icon":"folder","display_order":20,"archived":false});
        let first=call(&app,"POST","/api/applications",&alpha,hub.clone(),StatusCode::CREATED).await;
        hub["name"]=json!("Lab wiki");
        hub["display_order"]=json!(10);
        let second=call(&app,"POST","/api/applications",&beta,hub.clone(),StatusCode::CREATED).await;
        hub["destination"]=json!("javascript:alert(1)");
        call(&app,"POST","/api/applications",&beta,hub.clone(),StatusCode::BAD_REQUEST).await;
        let entries=call(&app,"GET","/api/applications?q=lab",&beta,Value::Null,StatusCode::OK).await;
        assert_eq!(entries["items"][0]["id"],second["id"]);
        let mut edit=first.clone();
        edit["archived"]=json!(true);
        let path=format!("/api/applications/{}",first["id"]);
        call(&app,"PUT",&path,&beta,edit.clone(),StatusCode::OK).await;
        call(&app,"PUT",&path,&beta,edit,StatusCode::CONFLICT).await;
        let archived=call(&app,"GET","/api/applications?archived=true",&alpha,Value::Null,StatusCode::OK).await;
        assert_eq!(archived["items"][0]["id"],first["id"]);
        assert_eq!(send(&app,"GET","/api/applications","",ORIGIN,Body::empty()).await.0,StatusCode::UNAUTHORIZED);
        let before:i64=sqlx::query_scalar("INSERT INTO auth_audit(occurred_at,actor_id,event,application_id) VALUES('2026-01-01 15:59:59Z',$1,'application_updated',$2) RETURNING id")
            .bind(actor).bind(first["id"].as_i64()).fetch_one(&db.owner).await.unwrap();
        let at:i64=sqlx::query_scalar("INSERT INTO auth_audit(occurred_at,actor_id,event,application_id,change_details) VALUES
          ('2026-01-01 16:00:00Z',$1,'application_updated',$2,'{\"password_hash\":\"synthetic marker\",\"after_active\":false}') RETURNING id")
            .bind(actor).bind(first["id"].as_i64()).fetch_one(&db.owner).await.unwrap();
        let security:i64=sqlx::query_scalar("INSERT INTO auth_audit(occurred_at,actor_id,subject_id,event,change_details)
            VALUES('2026-01-01 16:00:00Z',$1,$2,'password_changed','{\"password\":\"synthetic marker\"}') RETURNING id")
            .bind(actor).bind(operator).fetch_one(&db.owner).await.unwrap();
        let filtered=call(&app,"GET","/api/activity?from=2026-01-02&to=2026-01-02&actor=audit-alpha&module=applications&action=application_updated",&beta,Value::Null,StatusCode::OK).await;
        assert_eq!(filtered["items"].as_array().unwrap().len(),1);
        assert_eq!(filtered["items"][0]["id"],at);
        assert_ne!(filtered["items"][0]["id"],before);
        let details=call(&app,"GET",&format!("/api/activity/{at}"),&beta,Value::Null,StatusCode::OK).await;
        assert_eq!(details["details"],json!({"after_active":false}));
        let details=call(&app,"GET",&format!("/api/activity/{security}"),&alpha,Value::Null,StatusCode::OK).await;
        assert_eq!(details["details"],Value::Null);
        call(&app,"GET",&format!("/api/activity/{security}"),&beta,Value::Null,StatusCode::NOT_FOUND).await;
        call(&app,"GET","/api/activity?from=2026-02-29",&beta,Value::Null,StatusCode::BAD_REQUEST).await;
        call(&app,"POST","/api/activity",&alpha,json!({}),StatusCode::METHOD_NOT_ALLOWED).await;
    }).await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn settings_require_independent_admin_mfa_and_revoke_deactivated_sessions() {
    Sandbox::with(|db| async move {
        let (actor, alpha) = fixture(&db.owner, "settings-alpha").await;
        let (peer, beta) = fixture(&db.owner, "settings-beta").await;
        let (operator, gamma) = fixture(&db.owner, "settings-operator").await;
        sqlx::query("UPDATE auth_users SET role='operator' WHERE id=$1")
            .bind(operator)
            .execute(&db.owner)
            .await
            .unwrap();
        let secret = vec![47_u8; 20];
        let hash = crypto::hash(PASSWORD.into()).await.unwrap();
        let sealed = crypto::seal(&[0; 32], &secret).unwrap();
        sqlx::query("UPDATE auth_users SET password_hash=$1,totp_secret=$2 WHERE id=$3")
            .bind(hash)
            .bind(sealed)
            .bind(actor)
            .execute(&db.owner)
            .await
            .unwrap();
        let totp = totp_rs::TOTP::new(totp_rs::Algorithm::SHA1, 6, 1, 30, secret).unwrap();
        let code = totp.generate_current().unwrap();
        let app = db.app();
        let profile = call(
            &app,
            "GET",
            "/api/settings/profile",
            &alpha,
            Value::Null,
            StatusCode::OK,
        )
        .await;
        assert_eq!(profile["authenticator_enrolled"], true);
        let edit = json!({"version":profile["version"],"display_name":"Synthetic staff"});
        call(
            &app,
            "PUT",
            "/api/settings/profile",
            &alpha,
            edit.clone(),
            StatusCode::NO_CONTENT,
        )
        .await;
        call(
            &app,
            "PUT",
            "/api/settings/profile",
            &alpha,
            edit,
            StatusCode::CONFLICT,
        )
        .await;
        let sys = call(
            &app,
            "GET",
            "/api/settings/system",
            &alpha,
            Value::Null,
            StatusCode::OK,
        )
        .await;
        assert_eq!(sys.as_object().unwrap().len(), 3);
        assert_eq!(sys["timezone"], "Asia/Manila");
        call(
            &app,
            "GET",
            "/api/settings/users",
            &gamma,
            Value::Null,
            StatusCode::FORBIDDEN,
        )
        .await;
        let data = json!({"version":1,"active":false,"password":PASSWORD,"code":code});
        call(
            &app,
            "PUT",
            &format!("/api/settings/users/{actor}"),
            &alpha,
            data.clone(),
            StatusCode::FORBIDDEN,
        )
        .await;
        call(
            &app,
            "PUT",
            &format!("/api/settings/users/{peer}"),
            &gamma,
            data.clone(),
            StatusCode::FORBIDDEN,
        )
        .await;
        let mut wrong = data.clone();
        wrong["password"] = json!("synthetic incorrect password");
        call(
            &app,
            "PUT",
            &format!("/api/settings/users/{peer}"),
            &alpha,
            wrong,
            StatusCode::UNAUTHORIZED,
        )
        .await;
        let peer_path = format!("/api/settings/users/{peer}");
        let operator_path = format!("/api/settings/users/{operator}");
        let (a, b) = tokio::join!(
            json_call(&app, "PUT", &peer_path, &alpha, data.clone()),
            json_call(&app, "PUT", &operator_path, &alpha, data.clone()),
        );
        assert!([a.0, b.0].contains(&StatusCode::NO_CONTENT));
        assert!([a.0, b.0].contains(&StatusCode::UNAUTHORIZED));
        let revoked = if a.0 == StatusCode::NO_CONTENT {
            &beta
        } else {
            &gamma
        };
        call(
            &app,
            "GET",
            "/api/auth/session",
            revoked,
            Value::Null,
            StatusCode::UNAUTHORIZED,
        )
        .await;
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM auth_users WHERE NOT active")
            .fetch_one(&db.owner)
            .await
            .unwrap();
        assert_eq!(count, 1);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let path = if a.0 == StatusCode::NO_CONTENT { &peer_path } else { &operator_path };
        call(&app,"PUT",path,&alpha,
            json!({"version":2,"active":true,"password":PASSWORD,"code":totp.generate(now+30)}),
            StatusCode::NO_CONTENT).await;
        call(&app,"GET","/api/auth/session",revoked,Value::Null,StatusCode::UNAUTHORIZED).await;

        let other = hex::encode(crypto::random::<32>());
        sqlx::query("INSERT INTO auth_sessions(token_hash,user_id,verified,expires_at) VALUES ($1,$2,true,now()+interval '1 hour')")
            .bind(crypto::digest(&other)).bind(actor).execute(&db.owner).await.unwrap();
        let profile = call(&app,"GET","/api/settings/profile",&alpha,Value::Null,StatusCode::OK).await;
        assert_eq!(profile["other_sessions"],1);
        call(&app,"POST","/api/settings/sessions/revoke-others",&alpha,json!({}),StatusCode::NO_CONTENT).await;
        call(&app,"GET","/api/auth/session",&other,Value::Null,StatusCode::UNAUTHORIZED).await;
        call(&app,"GET","/api/auth/session",&alpha,Value::Null,StatusCode::OK).await;
    })
    .await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn activity_restricted_rows_do_not_affect_visibility_or_pagination() {
    Sandbox::with(|db| async move {
        let (admin, leader)=fixture(&db.owner,"audit-visibility-admin").await;
        let (operator, token)=fixture(&db.owner,"audit-visibility-operator").await;
        sqlx::query("UPDATE auth_users SET role='operator' WHERE id=$1").bind(operator).execute(&db.owner).await.unwrap();
        let app=db.app();
        let template=article();
        let row=call(&app,"POST","/api/knowledge",&leader,template,StatusCode::CREATED).await;
        let article_id=row["id"].as_i64().unwrap();
        sqlx::query("INSERT INTO auth_audit(occurred_at,actor_id,knowledge_id,event,change_details)
            SELECT '2026-12-03T00:00:00Z',$1,$2,'knowledge_updated',
            '{\"before_status\":{\"nested\":\"synthetic-private-marker\"},\"after_version\":\"synthetic-password-hash\",\"before_version\":1,\"after_status\":\"published\"}'
            FROM generate_series(1,25)")
            .bind(admin).bind(article_id).execute(&db.owner).await.unwrap();
        let hidden:i64=sqlx::query_scalar("INSERT INTO auth_audit(occurred_at,actor_id,subject_id,event)
             VALUES('2026-12-03T00:00:00Z',$1,$2,'account_created') RETURNING id")
            .bind(admin).bind(operator).fetch_one(&db.owner).await.unwrap();
        let date="/api/activity?from=2026-12-03&to=2026-12-03";
        let page=call(&app,"GET",date,&token,Value::Null,StatusCode::OK).await;
        assert_eq!(page["more"],false);
        let rows=page["items"].as_array().unwrap();
        assert_eq!(rows.len(),25);
        assert!(rows.windows(2).all(|p| p[0]["id"].as_i64().unwrap()>p[1]["id"].as_i64().unwrap()));
        let details=call(&app,"GET",&format!("/api/activity/{}",rows[0]["id"]),&token,Value::Null,StatusCode::OK).await;
        assert_eq!(details["details"],json!({"before_version":1,"after_status":"published"}));
        for filter in ["module=settings","action=account_created","q=account_created","page=2"] {
            let view=call(&app,"GET",&format!("{date}&{filter}"),&token,Value::Null,StatusCode::OK).await;
            assert_eq!(view,json!({"items":[],"more":false}));
        }
        let restricted=call(&app,"GET",&format!("/api/activity/{hidden}"),&token,Value::Null,StatusCode::NOT_FOUND).await;
        let missing=call(&app,"GET","/api/activity/9223372036854775807",&token,Value::Null,StatusCode::NOT_FOUND).await;
        assert_eq!(restricted,missing);
        let full=call(&app,"GET",date,&leader,Value::Null,StatusCode::OK).await;
        assert_eq!(full["items"][0]["id"],hidden);
        assert_eq!(full["more"],true);
    }).await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn settings_competing_administrators_keep_one_active_and_audit_failure_rolls_back() {
    Sandbox::with(|db| async move {
        let (actor,alpha)=fixture(&db.owner,"competing-alpha").await;
        let (peer,beta)=fixture(&db.owner,"competing-beta").await;
        let hash=crypto::hash(PASSWORD.into()).await.unwrap();
        let mut codes=vec![];
        for (id,byte) in [(actor,51_u8),(peer,72_u8)] {
            let seed=vec![byte;20];
            sqlx::query("UPDATE auth_users SET password_hash=$1,totp_secret=$2 WHERE id=$3")
                .bind(&hash).bind(crypto::seal(&[0;32],&seed).unwrap()).bind(id).execute(&db.owner).await.unwrap();
            codes.push(totp_rs::TOTP::new(totp_rs::Algorithm::SHA1,6,1,30,seed).unwrap());
        }
        let app=super::routes(std::sync::Arc::new(super::Auth {
            pool: db.runtime.clone(),
            key: [0;32],
            origin: ORIGIN.into(),
            secure: false,
            dummy_hash: hash,
        }));
        let peer_path=format!("/api/settings/users/{peer}");
        let actor_path=format!("/api/settings/users/{actor}");
        let payload=|index:usize| json!({"version":1,"active":false,"password":PASSWORD,"code":codes[index].generate_current().unwrap()});
        sqlx::raw_sql("CREATE FUNCTION reject_account_audit() RETURNS trigger LANGUAGE plpgsql AS $$
           BEGIN IF NEW.event='account_deactivated' THEN RAISE EXCEPTION 'synthetic rollback'; END IF; RETURN NEW; END $$;
           CREATE TRIGGER reject_account BEFORE INSERT ON auth_audit FOR EACH ROW EXECUTE FUNCTION reject_account_audit()")
           .execute(&db.owner).await.unwrap();
        call(&app,"PUT",&peer_path,&alpha,payload(0),StatusCode::INTERNAL_SERVER_ERROR).await;
        let unchanged: (bool,i64)=sqlx::query_as("SELECT active,settings_version FROM auth_users WHERE id=$1")
            .bind(peer).fetch_one(&db.owner).await.unwrap();
        assert_eq!(unchanged,(true,1));
        call(&app,"GET","/api/auth/session",&beta,Value::Null,StatusCode::OK).await;
        sqlx::query("DROP TRIGGER reject_account ON auth_audit").execute(&db.owner).await.unwrap();

        let (one,two)=tokio::join!(
            json_call(&app,"PUT",&peer_path,&alpha,payload(0)),
            json_call(&app,"PUT",&actor_path,&beta,payload(1)),
        );
        assert!([one.0,two.0].contains(&StatusCode::NO_CONTENT));
        assert!([one.0,two.0].contains(&StatusCode::UNAUTHORIZED));
        let (disabled,revoked)=if one.0==StatusCode::NO_CONTENT { ("competing-beta",&beta) } else { ("competing-alpha",&alpha) };
        call(&app,"GET","/api/auth/session",revoked,Value::Null,StatusCode::UNAUTHORIZED).await;
        call(&app,"POST","/api/auth/login","",json!({"username":disabled,"password":PASSWORD}),StatusCode::UNAUTHORIZED).await;
        let active:i64=sqlx::query_scalar("SELECT count(*) FROM auth_users WHERE active AND role='admin'").fetch_one(&db.owner).await.unwrap();
        let recorded:i64=sqlx::query_scalar("SELECT count(*) FROM auth_audit WHERE event='account_deactivated'").fetch_one(&db.owner).await.unwrap();
        assert_eq!((active,recorded),(1,1));
    }).await;
}
