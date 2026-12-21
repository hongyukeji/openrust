//! 应用侧支付权限、精确金额、账单归属和回调落库的跨进程验收。
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/http_fixture.rs"]
pub mod fixture;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/session.rs"]
mod session;
#[path = "admin/site.rs"]
mod site;

use acceptance::{HostFile, Scratch, build, run, source};
use hmac::{Hmac, KeyInit, Mac};
use serde_json::{Value, Value::Null, json};
use sha2::Sha256;
use std::{
    fs,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

const SIGNING_KEY: &str = "admin-cashier-fixture-signing-secret";

#[test]
fn payment_and_billing_follow_host_scope() {
    let src = source();
    let _config = HostFile::edit(
        src.join("config/mod.rs"),
        &[(
            "    Ok(values)",
            r#"
    use serde_json::json;
    let endpoint = env.get_utf8("ADMIN_BILLING_FIXTURE_URL")?.unwrap();
    let receipt = env.get_utf8("ADMIN_BILLING_FIXTURE_REFUND")?.unwrap();
    values.insert("pay".into(), json!({"default":"fixture","drivers":{
        "fixture":{"driver":"admin_fixture","receipt":receipt}
    }}));
    values.insert("cashier".into(), json!({"default":"fixture_stripe","drivers":{
        "fixture_stripe":{"driver":"stripe","endpoint":endpoint,
            "secret":"sk_test_admin-cashier-fixture",
            "webhook_secret":"admin-cashier-fixture-signing-secret"}
    }}));
    Ok(values)"#,
        )],
    );
    let _routes = HostFile::edit(
        src.join("routes/api.rs"),
        &[
            (
                "pub fn routes(route: &mut Router)",
                r#"
pub(crate) mod billing_fixture {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/admin_billing.rs"));
}
pub fn routes(route: &mut Router)"#,
            ),
            (
                "    route.get",
                r#"    route.post("/billing-fixture/attach", billing_fixture::attach);
    route.post("/billing-fixture/webhook", billing_fixture::callback);
    route.get"#,
            ),
        ],
    );
    let _register = HostFile::edit(
        src.join("app/providers/app_service_provider.rs"),
        &[
            (
                "fn boot(&mut self, _app: &Application)",
                "fn boot<'a>(&'a mut self, app: &'a Application)",
            ),
            (
                "fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'_, ProviderResult> {\n        Box::pin(async {\n            //\n            Ok(())\n        })",
                "fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {\n        Box::pin(async move { crate::routes::api::billing_fixture::register(app) })",
            ),
        ],
    );
    let binary = build(&src, &["admin"]);
    let scratch = Scratch::new("admin-billing");
    let root = scratch.path();
    let driver = match (
        std::env::var_os("REQUIRE_MYSQL"),
        std::env::var_os("REQUIRE_POSTGRES"),
    ) {
        (None, None) => "sqlite",
        (Some(_), None) => "mysql",
        (None, Some(_)) => "pgsql",
        _ => panic!("一次只用一个隔离数据库"),
    };
    let db = db::Database::new(driver, root);
    let remote = fixture::Fixture::new();
    let refund = root.join("refund.json");
    let cmd = || {
        let mut cmd = site::command(&binary, root);
        db.configure(&mut cmd);
        cmd.env("ADMIN_BILLING_FIXTURE_URL", remote.url())
            .env("ADMIN_BILLING_FIXTURE_REFUND", &refund)
            .env("APP_DISABLED_RUNNERS", "queue,schedule");
        cmd
    };
    assert!(run(cmd().args(["artisan", "migrate", "--force"]), 60).success());
    db.fixture_write(site::ACCOUNT);
    assert!(run(cmd().args(["artisan", "admin:user", "1"]), 45).success());
    let a = http::Server::launch(&mut cmd());
    let b = http::Server::launch(&mut cmd());
    let mut admin = session::Session::login(&a, "admin");
    let mut peer = session::Session::login(&b, "admin");

    let pay = "pages/pay-orders/submit";
    let pay_form = |operation| json!({"operation":operation,"reference":"payment-1"});
    let summary = admin.call("POST", pay, pay_form("order"), 200).to_string();
    assert!(summary.contains("150") && summary.contains("一致"));
    assert!(!summary.contains("provider-fixture-must-not-render"));
    peer.call(
        "POST",
        pay,
        json!({"operation":"order","reference":"other"}),
        404,
    );
    peer.call("POST", pay, pay_form("refund-status"), 409);
    admin.call(
        "POST",
        pay,
        json!({"operation":"refund","reference":"amount-conflict"}),
        409,
    );
    assert!(!refund.exists());
    assert!(
        admin
            .call("POST", pay, pay_form("refund"), 200)
            .to_string()
            .contains("40")
    );
    let saved = fs::read(&refund).unwrap();
    assert!(
        peer.call("POST", pay, pay_form("refund-status"), 200)
            .to_string()
            .contains("refund-1")
    );
    admin.call("POST", pay, pay_form("refund"), 200);
    assert_eq!(fs::read(&refund).unwrap(), saved);

    let (attached, sent) =
        remote.exchange(&[fixture::Reply::json(json!({"id":"cus_fixture"}))], || {
            let reply = a.send(
                "POST",
                "/api/billing-fixture/attach",
                "application/json",
                None,
            );
            assert_eq!(reply.status(), 204, "关联计费客户 {}", reply.body);
            reply
        });
    assert_eq!(attached.status(), 204);
    assert_eq!(sent[0].uri, "/v1/customers/cus_fixture");

    let invoice = json!({"id":"in_fixture","customer":"cus_fixture","status":"paid","total":1234,
        "currency":"usd","hosted_invoice_url":"https://private.example/hidden"});
    let (received, calls) = remote.exchange(&[fixture::Reply::json(invoice.clone())], || {
        let status = event(&a, "evt_invoice", "invoice.paid", &invoice);
        assert_eq!(status, 204, "账单回调");
        status
    });
    assert_eq!(received, 204);
    assert_eq!(calls[0].uri, "/v1/invoices/in_fixture");
    let (duplicate, calls) =
        remote.exchange(&[], || event(&b, "evt_invoice", "invoice.paid", &invoice));
    assert_eq!(duplicate, 204);
    assert!(calls.is_empty());
    assert_eq!(
        db.column("SELECT COUNT(*) FROM billing_fixture_effects WHERE event_id='evt_invoice'"),
        ["1"]
    );

    let billing = "pages/cashier-billing/submit";
    let read_invoice =
        |reference| json!({"operation":"invoice","reference":reference,"invoice":"in_fixture"});
    let shown = peer
        .call("POST", billing, read_invoice("subscriber-1"), 200)
        .to_string();
    assert!(shown.contains("1234 usd") && !shown.contains("private.example"));
    peer.call("POST", billing, read_invoice("subscriber-2"), 404);
    peer.call(
        "POST",
        billing,
        json!({"operation":"invoice","reference":"subscriber-1"}),
        422,
    );

    let subscription = |status| {
        json!({"id":"sub_fixture","customer":"cus_fixture",
        "created":1700000000,"status":status,"items":{"data":[{"id":"si_fixture","price":{"id":"price_fixture"},"quantity":1}]}})
    };
    let initial = subscription("active");
    let (status, calls) = remote.exchange(&[fixture::Reply::json(initial.clone())], || {
        let status = event(
            &a,
            "evt_subscription",
            "customer.subscription.updated",
            &initial,
        );
        assert_eq!(status, 204, "订阅回调");
        status
    });
    assert_eq!(status, 204);
    assert_eq!(calls[0].uri, "/v1/subscriptions/sub_fixture");
    let query = |operation| json!({"operation":operation,"reference":"subscriber-1"});
    assert!(
        admin
            .call("POST", billing, query("subscription"), 200)
            .to_string()
            .contains("active")
    );
    let (after, calls) = remote.exchange(&[fixture::Reply::json(subscription("past_due"))], || {
        admin.call("POST", billing, query("synchronize"), 200)
    });
    assert!(after.to_string().contains("past_due"));
    assert_eq!(calls[0].uri, "/v1/subscriptions/sub_fixture");
    assert!(
        peer.call("POST", billing, query("subscription"), 200)
            .to_string()
            .contains("past_due")
    );

    let mut browser = Command::new("node");
    browser
        .current_dir(&src)
        .arg("tests/admin/billing.mjs")
        .arg(format!("http://{}", a.address));
    assert!(run(&mut browser, 45).success());

    let read_only = http::Server::launch(cmd().env("ADMIN_BILLING_FIXTURE_READ_ONLY", "1"));
    let mut read_only = session::Session::login(&read_only, "admin");
    read_only.call("POST", pay, pay_form("order"), 200);
    read_only.call("POST", pay, pay_form("refund"), 403);
    read_only.call("POST", billing, query("subscription"), 200);
    read_only.call("POST", billing, query("synchronize"), 403);

    let [role]: [String; 1] = db
        .column("SELECT id FROM admin_roles WHERE name='administrator'")
        .try_into()
        .unwrap();
    db.fixture_write(&format!("DELETE FROM admin_role_permissions WHERE role_id={role} AND ability IN ('admin.pages.cashier-billing.submit','admin.pages.pay-orders.submit')"));
    for actor in [&mut admin, &mut peer] {
        actor.call("POST", billing, query("synchronize"), 403);
        actor.call("POST", pay, pay_form("refund"), 403);
        actor.call("GET", "schemas/pay-orders", Null, 200);
        actor.call("GET", "schemas/cashier-billing", Null, 200);
    }
}

fn event(server: &http::Server, id: &str, kind: &str, object: &Value) -> u16 {
    let body = json!({
        "id":id,"type":kind,"object":"event","livemode":false,"data":{"object":object}
    })
    .to_string();
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let mut signature = Hmac::<Sha256>::new_from_slice(SIGNING_KEY.as_bytes()).unwrap();
    signature.update(format!("{timestamp}.{body}").as_bytes());
    let header = format!(
        "t={timestamp},v1={}",
        hex::encode(signature.finalize().into_bytes())
    );
    server
        .send_body(
            "POST",
            "/api/billing-fixture/webhook",
            "application/json",
            [
                ("Content-Type", "application/json"),
                ("Stripe-Signature", &header),
            ],
            &body,
        )
        .status()
}
