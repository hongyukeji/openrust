//! 后台邮件与短信设置的双节点一致性、限流、试发和审计脱敏。所有出站仅访问回环夹具。
#[path = "../../support/redis_service.rs"]
pub mod cache;
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/http_fixture.rs"]
pub mod fixture;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "admin/mail.rs"]
mod mail;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/session.rs"]
mod session;
#[path = "admin/site.rs"]
pub mod site;
use acceptance::{Scratch, build, run, source};
use serde_json::{Value, Value::Null, json};
use session::Session;
use std::{process::Command, sync::Barrier, thread};

const PATH: &str = "settings/ui_sms";
const SEND: &str = "settings/ui_sms/send-test";
const REDIS: &str = "redis@sha256:e490f9a6ba3361161b216cfd6f2fc4126c6e41d63b4c3611fb36dd3f14757030";

fn channel_race(mut command: Command, store: &str, url: &str) {
    command.env_remove("MAIL_URL").envs([
        ("CACHE_STORE", store),
        ("REDIS_URL", url),
        ("MAIL_HOST", "127.0.0.1"),
        ("MAIL_PORT", "2525"),
        ("MAIL_SCHEME", "smtp"),
        ("MAIL_FROM_ADDRESS", "admin@example.test"),
    ]);
    let a = http::Server::launch(&mut command);
    command.env_remove("APP_PORT");
    let b = http::Server::launch(&mut command);
    let mut admin = Session::login(&a, "admin");
    let mut peer = Session::login(&b, "admin");
    let mail = "settings/ui_mail";
    let security = "settings/ui_security";
    let sender = json!({"enabled":true,"from_name":"Fixture","from_address":"admin@example.test"});
    let original = admin.call("GET", mail, Null, 200);
    admin.call(
        "PATCH",
        mail,
        json!({"original":original["values"],"values":sender}),
        204,
    );
    let before = peer.call("GET", security, Null, 200);
    assert_eq!(before["values"]["email_code"], false);
    let start = Barrier::new(2);
    let changes = [
        (
            &admin,
            mail,
            json!({"original":sender,"values":{"enabled":false}}),
        ),
        (
            &peer,
            security,
            json!({"original":before["values"],"values":{"email_code":true}}),
        ),
    ];
    let mut status = thread::scope(|scope| {
        let tasks = changes.map(|(client, path, body)| {
            let gate = &start;
            scope.spawn(move || {
                gate.wait();
                client.request("PATCH", path, body).status()
            })
        });
        tasks.map(|h| h.join().unwrap())
    });
    status.sort();
    assert!(matches!(status, [204, 409 | 422]), "{status:?}");
    let latest = admin.call("GET", security, Null, 200);
    assert_eq!(
        peer.call("GET", mail, Null, 200)["values"]["enabled"],
        latest["values"]["email_code"].as_bool().unwrap()
    );
    admin.call(
        "POST",
        "settings/ui_security/reset",
        json!({"original":latest["values"]}),
        204,
    );
    println!("登录与渠道并发 {store} 通过");
}

fn message_trial(client: &mut Session<'_>, channel: &str) -> String {
    let input = json!({"code":"editor","locale":"en","channel":channel,"draft":{
        "title":"Notice {{name}}","body":"Review {{name}}","variables":["name"]
    }});
    let id = client.call("POST", "message-templates", input, 201)["id"]
        .as_i64()
        .unwrap();
    let path = format!("message-templates/{id}/test");
    client.call(
        "POST",
        &path,
        json!({"revision":1,"values":{"name":"Issue"},"to":"other@example.test"}),
        422,
    );
    path
}

// 从同一个真实 HTTP 入口发起、在独立进程中执行，不允许通过回执泄露地址或原文。
fn queued_notice(client: &mut Session<'_>, test_path: &str) -> i64 {
    let template = test_path.strip_suffix("/test").unwrap();
    let id = template.rsplit('/').next().unwrap().parse::<i64>().unwrap();
    client.call(
        "PATCH",
        template,
        json!({"action":"publish","revision":1}),
        204,
    );
    let sample = client.call(
        "POST",
        "deliveries/preview",
        json!({"template":id,"version":1,"values":{"name":"Issue"},"audience":{"users":[1]}}),
        200,
    );
    client.call(
        "POST",
        "deliveries",
        json!({"ticket":sample["ticket"]}),
        202,
    )["id"]
        .as_i64()
        .unwrap()
}
fn consume(mut cmd: Command) {
    assert!(
        run(
            cmd.args([
                "artisan",
                "queue:work",
                "database",
                "--once",
                "--tries=3",
                "--memory=256"
            ]),
            60
        )
        .success()
    );
}
fn check_status(client: &mut Session<'_>, batch: i64, status: &str, mask: &str) {
    let rows = client.call("GET", &format!("deliveries?batch_id={batch}"), Null, 200);
    assert_eq!(rows.as_array().unwrap().len(), 1);
    assert_eq!(rows[0]["status"], status);
    assert_eq!(rows[0]["masked_address"], mask);
    let saved = rows.to_string();
    for secret in [
        "Review Issue",
        "private-fixture",
        "admin@example.test",
        "15555550122",
    ] {
        assert!(!saved.contains(secret));
    }
    client.call(
        "POST",
        &format!("deliveries/{batch}/retry/{}", rows[0]["id"]),
        json!({"attempt":1}),
        409,
    );
}

#[test]
fn delivery() {
    let bin = build(&source(), &["admin-api"]);
    let scratch = Scratch::new("admin-sms");
    let root = scratch.path();
    let db = db::Database::new("sqlite", root);
    let provider = fixture::Fixture::new();
    let endpoint = provider.url();
    let command = || {
        let mut cmd = site::command(&bin, root);
        db.configure(&mut cmd);
        cmd.env("QUEUE_CONNECTION", "database");
        cmd.env("SMS_SENDER", "log")
            .env("TELNYX_KEY", "sms-private-fixture")
            .env("TELNYX_ENDPOINT", &endpoint)
            .env("SMS_FROM", "+15555550199");
        cmd
    };
    let artisan = |args: &[&str]| assert!(run(command().arg("artisan").args(args), 45).success());
    artisan(&["migrate", "--force"]);
    db.fixture_write(site::ACCOUNT);
    artisan(&["admin:user", "1"]);
    let read = |c: &mut Session<'_>| c.call("GET", PATH, Null, 200);
    let defaults = json!({"enabled":false,"profile":"","sender":"","template":""});
    let enabled = json!({"enabled":true,"profile":"telnyx","sender":"+15555550177","template":""});
    let (saved,original)=provider.exchange(&[],||{
 {
 let server=http::Server::launch(command().env("SMS_SENDER","telnyx"));
 let previous=read(&mut Session::login(&server,"admin"));
 assert_eq!(previous["values"],json!({"enabled":true,"profile":"telnyx","sender":"","template":""}));
 }
 {
 let server=http::Server::launch(command().env("TELNYX_KEY","").env("TELNYX_API_KEY",""));
 let mut client=Session::login(&server,"admin");
 let before=read(&mut client);
 client.call("PATCH",PATH,json!({"original":before["values"],"values":{"profile":"telnyx","enabled":true}}),503);
 assert_eq!(read(&mut client)["values"],before["values"]);
 }
 let a=http::Server::launch(&mut command());
 let b=http::Server::launch(&mut command());
 let mut admin=Session::login(&a,"admin");
 let mut peer=Session::login(&b,"admin");
 let original=read(&mut admin);
 assert_eq!(original["values"],defaults);
 let profiles=original["context"]["profiles"].as_array().unwrap();
 assert!(profiles.contains(&json!(["telnyx","telnyx"])));
 assert!(profiles.iter().all(|p|p[1].as_str().unwrap()!="log"));
 for mut invalid in [json!({"profile":"log"}),json!({"profile":"absent"}),json!({"profile":"telnyx","template":"x"}),json!({"profile":"tencent","sender":"not-allowed","template":"5"}),json!({"endpoint":"http://example.test"})]{
 invalid["enabled"]=json!(true);
 admin.call("PATCH",PATH,json!({"original":defaults,"values":invalid}),422);
 }
 admin.call("PATCH",PATH,json!({"original":defaults,"values":enabled}),204);
 let saved=read(&mut peer);
 assert_eq!(saved["values"],enabled);
 peer.call("PATCH",PATH,json!({"original":enabled,"revision":original["revision"],"values":{"enabled":false}}),409);
 let body=json!({"revision":saved["revision"]});
 admin.call("POST",SEND,body.clone(),422);
 db.fixture_schema("ALTER TABLE users ADD COLUMN phone VARCHAR(64)");
 db.fixture_write("UPDATE users SET phone='+15555550122' WHERE id=1");
 admin.call("POST",SEND,json!({"revision":saved["revision"],"to":"+15555550123"}),422);
 admin.call("POST",SEND,json!({"revision":original["revision"]}),409);
 peer.call("POST",SEND,body.clone(),429);
 let server=http::Server::launch(command().env("APP_STORAGE_PATH",root.join("access-storage")));
 let mut client=Session::login(&server,"admin");
 let roles=db.column("SELECT role_id FROM admin_role_permissions WHERE ability='admin.settings.ui_sms.update'");
 let [role]=roles.as_slice() else{panic!("试发角色不唯一")};
 let role=role.parse::<u64>().unwrap();
 for action in ["update","view"]{
 let ability=format!("admin.settings.ui_sms.{action}");
 db.fixture_write(&format!("DELETE FROM admin_role_permissions WHERE ability='{ability}'"));
 client.call("POST",SEND,body.clone(),403);
 if action=="update"{
 client.call("PATCH",PATH,json!({"original":enabled,"values":{"enabled":false}}),403);
 }else{client.call("GET",PATH,Null,403);}
 db.fixture_write(&format!("INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'{ability}')"));
 }
 db.fixture_write("INSERT INTO users(name,email,password,phone) VALUES ('Duplicate','duplicate@example.test','unused','+15555550122')");
 client.call("POST",SEND,body,422);
 db.fixture_write("DELETE FROM users WHERE email='duplicate@example.test'");
 (saved,original)
 }).0;
    let next = || {
        let mut cmd = command();
        cmd.env("APP_STORAGE_PATH", root.join("next-storage"));
        cmd
    };
    let server = http::Server::launch(&mut next());
    let mut client = Session::login(&server, "admin");
    let path = message_trial(&mut client, "sms");
    let (_, messages) = provider.exchange(
        &[fixture::Reply::json(json!({"data":{"id":"notice"}}))],
        || {
            client.call(
                "POST",
                &path,
                json!({"revision":1,"values":{"name":"Issue"}}),
                204,
            );
        },
    );
    assert_eq!(messages.len(), 1);
    let body: Value = serde_json::from_slice(&messages[0].body).unwrap();
    assert_eq!(body["text"], "Review Issue");
    assert_eq!(body["to"], "+15555550122");
    assert_eq!(body["from"], "+15555550177");
    let batch = queued_notice(&mut client, &path);
    let (_, queued) = provider.exchange(
        &[fixture::Reply::json(json!({"data":{"id":"outbound"}}))],
        || consume(command()),
    );
    assert_eq!(queued.len(), 1);
    let queued_body: Value = serde_json::from_slice(&queued[0].body).unwrap();
    assert_eq!(queued_body["text"], "Review Issue");
    assert_eq!(queued_body["to"], "+15555550122");
    check_status(&mut client, batch, "sent", "***22");
    let success = fixture::Reply::json(json!({"data":{"id":"local"}}));
    let failure = fixture::Reply {
        code: 400,
        ..fixture::Reply::json(json!({"detail":"private-error-fixture"}))
    };
    let (public, requests) = provider.exchange(&[success, failure], || {
        let revision = saved["revision"].clone();
        let body = json!({"revision":revision});
        client.call("POST", SEND, body.clone(), 204);
        let failure = client.envelope("POST", SEND, body, 502);
        client.call(
            "PATCH",
            PATH,
            json!({"original":enabled,"values":{"template":"illegal-text-template"}}),
            422,
        );
        client.call(
            "POST",
            "settings/ui_sms/reset",
            json!({"original":enabled,"revision":revision}),
            204,
        );
        let reset = read(&mut client);
        assert_eq!(reset["values"], defaults);
        client.call("POST", SEND, json!({"revision":reset["revision"]}), 409);
        let audit = client.call(
            "GET",
            "audit?event=admin.api.settings.ui_sms.send_test",
            Null,
            200,
        );
        let events = audit["items"].as_array().unwrap();
        for status in [204, 502, 409] {
            assert!(events.iter().any(|event| event["status"] == status));
        }
        json!([events, failure, original, saved, reset]).to_string()
    });
    for sensitive in [
        &endpoint,
        "sms-private-fixture",
        "private-error-fixture",
        "+15555550122",
    ] {
        assert!(!public.contains(sensitive));
    }
    for request in requests {
        assert_eq!(request.method, "POST");
        assert_eq!(request.uri, "/v2/messages");
        assert_eq!(
            request.header("authorization"),
            Some("Bearer sms-private-fixture")
        );
        assert!(!request.header("idempotency-key").unwrap().is_empty());
        let payload: Value = serde_json::from_slice(&request.body).unwrap();
        assert_eq!(payload["to"], "+15555550122");
        assert_eq!(payload["from"], "+15555550177");
        let code = payload["text"]
            .as_str()
            .unwrap()
            .strip_prefix("OpenRust Admin: ")
            .unwrap();
        assert!(code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit()));
        assert!(
            !public
                .split(|c: char| !c.is_ascii_digit())
                .any(|v| v == code)
        );
    }
    for store in ["file", "database"] {
        channel_race(next(), store, "");
    }
    let redis = cache::redis_image(REDIS, 20);
    channel_race(next(), "redis", &format!("redis://{}", redis.address(6379)));
}
