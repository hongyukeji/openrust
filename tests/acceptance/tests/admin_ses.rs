//! 后台邮件试发使用部署选择的邮件器，SES 两个版本均只访问回环夹具。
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
pub mod site;

use acceptance::{HostFile, Scratch, build, run, source};
use serde_json::{Value, Value::Null, json};
use session::Session;

const SETTINGS: &str = "settings/ui_mail";
const TRIAL: &str = "settings/ui_mail/send-test";

#[test]
fn admin_uses_the_configured_mailer() {
    let src = source();
    let _provider = HostFile::edit(
        src.join("app/providers/app_service_provider.rs"),
        &[(
            "fn boot(&mut self, _app: &Application) -> HttpFuture<'_, ProviderResult> {\n        Box::pin(async {",
            r#"fn boot(&mut self, _app: &Application) -> HttpFuture<'_, ProviderResult> {
            Box::pin(async {
                use openrust::support::facades::Config;
                if let Ok(endpoint) = std::env::var("ADMIN_SES_FIXTURE_ENDPOINT") {
                    for (name, transport) in [("fixture-v1","ses"),("fixture-v2","ses-v2")] {
                        Config::set(&format!("mail.mailers.{name}"), serde_json::json!({
                            "transport":transport,
                            "endpoint":endpoint,
                            "region":"us-east-1",
                            "key":"local-fixture-key",
                            "secret":"local-fixture-secret"
                        }))?;
                    }
                }
            "#,
        )],
    );
    let bin = build(&src, &["admin-api"]);
    let scratch = Scratch::new("admin-ses");
    let root = scratch.path();
    let driver = match (
        std::env::var_os("REQUIRE_POSTGRES"),
        std::env::var_os("REQUIRE_MYSQL"),
    ) {
        (Some(_), None) => "pgsql",
        (None, Some(_)) => "mysql",
        (None, None) => "sqlite",
        _ => panic!("一次只使用一个隔离数据库"),
    };
    let db = db::Database::new(driver, root);
    let fixture = fixture::Fixture::new();
    let command = |mailer: &str| {
        let mut cmd = site::command(&bin, root);
        db.configure(&mut cmd);
        for key in [
            "ALL_PROXY",
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "all_proxy",
            "http_proxy",
            "https_proxy",
        ] {
            cmd.env_remove(key);
        }
        cmd.env("ADMIN_MAILER", mailer)
            .env("ADMIN_SES_FIXTURE_ENDPOINT", fixture.url())
            .env("AWS_EC2_METADATA_DISABLED", "true");
        cmd
    };
    assert!(run(command("smtp").args(["artisan", "migrate", "--force"]), 60).success());
    db.fixture_write(site::ACCOUNT);
    assert!(run(command("smtp").args(["artisan", "admin:user", "1"]), 60).success());

    let v1 = http::Server::launch(&mut command("fixture-v1"));
    let v2 = http::Server::launch(&mut command("fixture-v2"));
    let mut admin = Session::login(&v1, "admin");
    let mut peer = Session::login(&v2, "admin");
    let initial = admin.call("GET", SETTINGS, Null, 200);
    let sender = json!({"enabled":true,"from_address":"desk@example.test","from_name":"Support"});
    admin.call(
        "PATCH",
        SETTINGS,
        json!({"original":initial["values"],"revision":initial["revision"],"values":sender}),
        204,
    );
    let current = peer.call("GET", SETTINGS, Null, 200);
    assert_eq!(current["values"], sender);
    assert!(!current.to_string().contains("local-fixture"));
    let payload = json!({"revision":current["revision"]});

    let mut xml = fixture::Reply::json(Null);
    xml.raw = Some(br#"<SendRawEmailResponse xmlns="http://ses.amazonaws.com/doc/2010-12-01/"><SendRawEmailResult><MessageId>fixture-v1-id</MessageId></SendRawEmailResult><ResponseMetadata><RequestId>fixture</RequestId></ResponseMetadata></SendRawEmailResponse>"#.to_vec());
    let (statuses, calls) = fixture.respond(
        2,
        |index, request| {
            eprintln!("SES 夹具请求 {} {}", request.method, request.uri);
            if index == 0 {
                xml.clone()
            } else {
                fixture::Reply::json(json!({"MessageId":"fixture-v2-id"}))
            }
        },
        || {
            [
                admin.request("POST", TRIAL, payload.clone()).status(),
                peer.request("POST", TRIAL, payload.clone()).status(),
            ]
        },
    );
    assert_eq!(statuses, [204, 204], "SES、SESv2 的后台受理状态");
    let [legacy, current] = calls.as_slice() else {
        panic!("应各发送一条邮件")
    };
    assert_eq!(&legacy.method, "POST");
    assert!(String::from_utf8_lossy(&legacy.body).contains("Action=SendRawEmail"));
    assert!(String::from_utf8_lossy(&legacy.body).contains("admin%40example.test"));
    assert_eq!(current.uri, "/v2/email/outbound-emails");
    let request: Value = serde_json::from_slice(&current.body).unwrap();
    assert_eq!(
        request["Destination"]["ToAddresses"],
        json!(["admin@example.test"])
    );
    assert!(current.header("authorization").is_some());

    let separate = |profile, fixture_name| {
        let cache = root.join(fixture_name);
        http::Server::launch(command(profile).env("APP_STORAGE_PATH", cache))
    };
    let (_, calls) = fixture.exchange(&[], || {
        let off = separate("missing", "missing");
        let mut admin = Session::login(&off, "admin");
        admin.call("POST", TRIAL, payload.clone(), 503);
        let log = separate("log", "log");
        Session::login(&log,"admin").call("POST",TRIAL,payload.clone(),503);
        let role = db.column("SELECT id FROM admin_roles WHERE name='administrator'");
        db.fixture_write(&format!("DELETE FROM admin_role_permissions WHERE role_id={} AND ability='admin.settings.ui_mail.update'",role[0]));
        let denied = separate("fixture-v1","denied");
        Session::login(&denied,"admin").call("POST",TRIAL,payload.clone(),403);
    });
    assert!(calls.is_empty());
}
