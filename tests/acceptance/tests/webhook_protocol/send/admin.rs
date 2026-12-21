//! 真实后台调度人工重放并在独立 Worker 后复核投递结果。
use super::{BODY, SCOPE, SECRET, Site};
use crate::{WEBHOOK_ADMIN, db, http, session::Session, site};
use serde_json::{Value::Null, json};

fn verify(driver: &'static str) {
    Site::scenario(driver, WEBHOOK_ADMIN, false, |site| {
        site.app.db().fixture_write(site::ACCOUNT);
        site.cli(&["admin:user", "1"]);
        let replica = |name| {
            http::Server::launch(
                site.app
                    .cmd()
                    .env("WEBHOOK_HTTP", "1")
                    .env_remove("APP_PORT")
                    .env("APP_CONFIG_CACHE", site.path(name)),
            )
        };
        let a = replica("admin-a-config.json");
        let b = replica("admin-b-config.json");
        let mut user = Session::login(&a, "admin");
        let mut peer = Session::login(&b, "admin");
        let endpoints = "pages/webhook-endpoints/submit";
        let deliveries = "pages/webhook-deliveries/submit";
        site.admin(&["create", "replay"]);
        let meta = user.call("GET", "schemas/webhook-endpoints", Null, 200);
        assert!(meta.to_string().contains("已启用 · 修订 1"));
        let pause = json!({"operation":"pause","name":"replay","revision":1});
        user.call("POST", endpoints, pause.clone(), 200);
        peer.call("POST", endpoints, pause, 409);
        let held = peer
            .call("GET", "schemas/webhook-endpoints", Null, 200)
            .to_string();
        assert!(held.contains("已暂停"));
        assert!(!held.contains("outgoing-fixture.invalid"));
        assert!(!held.contains(SECRET));
        peer.call(
            "POST",
            endpoints,
            json!({"operation":"resume","name":"outside","revision":1}),
            404,
        );
        peer.call(
            "POST",
            endpoints,
            json!({"operation":"resume","name":"replay","revision":1}),
            200,
        );

        let key = "endpoint-replay-source";
        let failed = site.submit(key, "endpoint-replay", BODY, 202);
        site.expect_send(&failed, "failed");
        site.captured(key, 1, &[]);
        let queue = user.call("GET", "schemas/webhook-deliveries", Null, 200);
        assert!(queue.to_string().contains(&failed));
        crate::browser(&a, "deliveries", &failed);
        let failed_state = peer
            .call(
                "POST",
                deliveries,
                json!({"operation":"inspect","record":failed}),
                200,
            )
            .to_string();
        assert!(failed_state.contains("failed") && failed_state.contains("HTTP 503"));
        assert!(!failed_state.contains("sealed") && !failed_state.contains(SECRET));

        let pending = user.call(
            "POST",
            deliveries,
            json!({
                "operation":"replay","record":failed,"reason":"test-admin-endpoint"
            }),
            200,
        );
        assert!(pending.to_string().contains("已登记投递重放"));
        let child = pending[0]["body"]
            .as_str()
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap();
        assert!(super::valid(child));
        let attempts = site.attempts(child);
        assert!(attempts.is_empty());
        site.captured(key, 1, &[]);
        let recovered = super::parsed(&site.cli(&[super::RECOVER, "--scope", SCOPE]));
        assert_eq!(recovered["queued"], 1);
        site.work();
        assert_eq!(site.state(child), "succeeded\t1");
        site.captured(key, 2, &[]);
        assert!(site.attempts(child).contains("succeeded"));
        assert!(
            site.sql(&format!(
                "SELECT state FROM webhook_deliveries WHERE id='{failed}'"
            ))
            .contains("failed")
        );
        assert!(!site.send(&[child]).contains("running"));
        site.captured(key, 2, &[]);

        let [role]: [String; 1] = site
            .app
            .db()
            .column("SELECT id FROM admin_roles WHERE name='administrator'")
            .try_into()
            .unwrap();
        site.write(&format!("DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='admin.pages.webhook-deliveries.submit'"));
        for actor in [&mut user, &mut peer] {
            actor.call(
                "POST",
                deliveries,
                json!({"operation":"replay","record":failed,"reason":"test-revocation"}),
                403,
            );
            actor.call("GET", "schemas/webhook-deliveries", Null, 200);
        }
        let outside = site
            .app
            .json(&["webhook-server:inspect", &failed, "--scope", "wrong-scope"]);
        assert_eq!(outside, Null);
        assert_eq!(
            site.app
                .json(&["webhook-server:inspect", &failed, "--scope", SCOPE])["state"],
            "failed"
        );
    });
}

#[test]
fn admin_sqlite() {
    verify("sqlite");
}
#[test]
fn admin_mysql() {
    db::isolated("send::admin::admin_mysql", "mysql", || verify("mysql"));
}
#[test]
fn admin_postgres() {
    db::isolated("send::admin::admin_postgres", "postgres", || {
        verify("pgsql")
    });
}
