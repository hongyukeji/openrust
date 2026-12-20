//! 验证独立服务和触屏浏览器的令牌，只有测试快照开启文章令牌。
use super::{Shop, fixture, http, session::Session};
use acceptance::{run, source};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{process::Command, time::Duration};

fn issue(db: &Connection, owner: i64, abilities: Value) -> (i64, String) {
    let secret = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    let hash = hex::encode(Sha256::digest(secret.as_bytes()));
    db.execute("INSERT INTO personal_access_tokens(tokenable_type,tokenable_id,name,token,abilities,created_at,updated_at) VALUES ('app::models::User',?,'Blog',?,?,CURRENT_TIMESTAMP,CURRENT_TIMESTAMP)",params![owner,hash,abilities.to_string()]).unwrap();
    let key = db.last_insert_rowid();
    (key, format!("Bearer {key}|{secret}"))
}

pub(super) fn verify(host: &Shop, db: &Connection, peer: &http::Server, client: &mut Session) {
    let spec: Value = serde_json::from_str(&host.artisan(&["admin:openapi", "--bearer"])).unwrap();
    assert_eq!(spec["servers"].as_array().unwrap().len(), 1);
    assert_eq!(spec["servers"][0]["url"], "/api/admin/token/v1");
    for key in ["/blog-tags", "/forum-topics", "/roles", "/products"] {
        assert!(spec["paths"].get(key).is_none());
    }
    let read = spec["paths"]["/blog-articles"]["get"]["x-ability"]
        .as_str()
        .unwrap();
    let scopes = json!(["admin.access", read]);
    db.execute("INSERT INTO users(id,name,email,password) VALUES (2,'Service','service@example.test','unused')",[]).unwrap();
    db.execute(
        "INSERT INTO blog_articles(author_id,title,content) VALUES(2,'Service draft','body')",
        [],
    )
    .unwrap();
    let other = db.last_insert_rowid();
    let item = client.call(
        "POST",
        "blog-articles",
        json!({"title":"Editor draft","content":"body"}),
        201,
    )["id"]
        .as_i64()
        .unwrap();
    assert_ne!(item, other);
    let role = client.call(
        "POST",
        "roles",
        json!({"name":"Service","abilities":scopes}),
        201,
    )["id"]
        .as_u64()
        .unwrap();
    let grant = format!("roles/{role}/users/2");
    client.call("PUT", &grant, Value::Null, 204);
    let (service_id, service) = issue(db, 2, json!(["*"]));
    let (mobile_id, mobile) = issue(db, 1, scopes);
    let query = |method, status| {
        let reply = http::request(
            peer.address,
            method,
            "/api/admin/token/v1/blog-articles",
            "application/json",
            [("Authorization", service.as_str())],
            "",
            Duration::from_secs(10),
        )
        .unwrap();
        assert_eq!(reply.status(), status);
        assert!(reply.values("set-cookie").next().is_none());
        if status == 200 {
            let data: Value = serde_json::from_str(&reply.body).unwrap();
            assert_eq!(
                data["data"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v["id"].as_i64().unwrap())
                    .collect::<Vec<_>>(),
                [other]
            );
        }
    };
    query("GET", 200);
    query("POST", 403);
    let bridge = fixture::Fixture::new();
    let (status, _) = bridge.respond(
        3,
        |step, req| {
            assert_eq!(req.method, "POST");
            assert_eq!(req.uri, ["/issue", "/revoke", "/delete"][step]);
            if step == 0 {
                return fixture::Reply::json(json!({"token":mobile,"id":item}));
            }
            let mut admin = Session::login(client.server, "admin");
            if step == 1 {
                admin.call("DELETE", &grant, Value::Null, 204);
                query("GET", 403);
            } else {
                assert_eq!(
                    host.db()
                        .execute(
                            "DELETE FROM personal_access_tokens WHERE id IN (?,?)",
                            [mobile_id, service_id]
                        )
                        .unwrap(),
                    2
                );
                query("GET", 401);
            }
            fixture::Reply::json(json!({}))
        },
        || {
            run(
                Command::new("node")
                    .current_dir(source())
                    .arg("tests/admin/blog_tokens.mjs")
                    .arg(format!("http://localhost:{}", peer.address.port()))
                    .arg(bridge.url()),
                90,
            )
        },
    );
    assert!(status.success());
}
