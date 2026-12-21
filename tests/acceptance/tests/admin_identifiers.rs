//! 以三库、双进程验证管理员多标识策略及移动端旧表单。
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/http_fixture.rs"]
pub mod fixture;
#[path = "admin/host.rs"]
mod host;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/session.rs"]
mod session;
#[path = "admin/site.rs"]
pub mod site;
use acceptance::{Scratch, build, run, source};
use serde_json::{Value, json};
use session::Session;
use std::{fs, process::Command, sync::Mutex};
const DIRECTORY: &str = "roles/members";
const SECURITY: &str = "settings/ui_security";

fn policy(admin: &mut Session<'_>, mode: &str) {
    let settings = admin.call("GET", SECURITY, Value::Null, 200);
    admin.call("PATCH",SECURITY,json!({"original":settings["values"],"revision":settings["revision"],"values":{"login_mode":mode}}),204);
}
fn fields(peer: &mut Session<'_>) -> Value {
    let mut response = peer.call("GET", DIRECTORY, Value::Null, 200);
    response.get_mut("initial_identifiers").unwrap().take()
}
// 每组使用独立站点文件目录，保留每分钟十次的登录限流。常驻副本核对策略热更新。
fn login_matrix(
    admin: &mut Session<'_>,
    peer: &mut Session<'_>,
    exe: &std::path::Path,
    db: &db::Database,
) {
    for mode in [
        "email",
        "username",
        "phone",
        "email_username",
        "email_phone",
        "username_phone",
        "email_username_phone",
    ] {
        policy(admin, mode);
        let expected = mode.split('_').collect::<Vec<_>>();
        assert_eq!(
            peer.call("GET", "session", Value::Null, 200)["login_fields"],
            json!(expected)
        );
        let isolated = Scratch::new("identifier-login");
        let mut app = site::command(exe, isolated.path());
        db.configure(&mut app);
        let server = &http::Server::launch(&mut app);
        for (field, login) in [
            ("email", "admin@example.test"),
            ("username", "root"),
            ("phone", "13800000001"),
        ] {
            let mut guest = Session {
                server,
                prefix: "/api",
                cookies: Default::default(),
                token: String::new(),
            };
            let data = guest.call("GET", "session", Value::Null, 200);
            assert_eq!(data["login_fields"], json!(expected), "{mode}");
            let allowed = expected.contains(&field);
            let reply = guest.request(
                "POST",
                "login",
                json!({"login":login,"password":"admin-session-fixture"}),
            );
            assert_eq!(
                reply.status(),
                if allowed { 200 } else { 401 },
                "{mode} {field}"
            );
        }
    }
    policy(admin, "configured");
}

fn verify(driver: &'static str) {
    let src = source();
    let scratch = Scratch::new("admin-identifiers");
    let root = scratch.path();
    let config = src.join("config/mod.rs");
    let marker = r#"        ("app".to_owned(), app.config),"#;
    assert!(
        !fs::read_to_string(&config)
            .unwrap()
            .contains("\"member_fields\"")
    );
    let binary = {
        let _config = host::HostFile::edit(
            config,
            &[(
                marker,
                r#"        ("app".to_owned(), app.config),
        ("admin".to_owned(), serde_json::json!({
            "login_fields":["email","username","phone"],"member_fields":["username","phone"]
        })),"#,
            )],
        );
        build(&src, &["admin", "blog", "forum"])
    };
    let exe = root.join(binary.file_name().unwrap());
    fs::copy(binary, &exe).unwrap();
    let db = db::Database::new(driver, root);
    let app = || {
        let mut c = site::command(&exe, root);
        db.configure(&mut c);
        c
    };
    assert!(run(app().args(["artisan", "migrate", "--force"]), 45).success());
    for field in ["username", "phone"] {
        db.fixture_schema(&format!("ALTER TABLE users ADD COLUMN {field} VARCHAR(64)"));
        db.fixture_schema(&format!(
            "CREATE UNIQUE INDEX users_{field}_index ON users ({field})"
        ));
    }
    db.fixture_write("INSERT INTO users(name,email,password,username,phone) VALUES ('Fixture','admin@example.test','$2y$04$NiFeH4RpBAK.Tren4LgyiuuCBTXFHvWablgIKzxOLkEgC11QG0rO2','root','13800000001')");
    assert!(run(app().args(["artisan", "admin:user", "1"]), 45).success());
    let first = http::Server::launch(&mut app());
    let second = http::Server::launch(&mut app());
    let mut admin = Session::login(&first, "admin");
    let mut peer = Session::login(&second, "admin");
    login_matrix(&mut admin, &mut peer, &exe, &db);
    let role = admin.call(
        "POST",
        "roles",
        json!({"name":"Desk editor","abilities":["admin.access"]}),
        201,
    )["id"]
        .as_i64()
        .unwrap();
    let count = || db.column("SELECT COUNT(*) FROM users");
    assert_eq!(fields(&mut peer), Value::Null);
    policy(&mut admin, "username_phone");
    assert_eq!(fields(&mut peer), json!(["username", "phone"]));
    let data = json!({"name":"User","email":"new@example.test","password":"New!Account7843","password_confirmation":"New!Account7843","role_id":role});
    let errors = peer.envelope("POST", DIRECTORY, data.clone(), 422);
    assert!(errors["errors"].get("username").is_some());
    for (key, value) in [("username", "root"), ("phone", "13800000001")] {
        let mut form = data.clone();
        form[key] = json!(value);
        peer.call("POST", DIRECTORY, form, 409);
    }
    assert_eq!(count(), ["1"]);
    let clients = Mutex::new((admin, peer));
    let server = fixture::Fixture::default();
    let (status, _) = server.respond(
        3,
        |i, request| {
            let phase = ["phone", "stale", "configured"][i];
            assert_eq!(request.method, "POST");
            assert_eq!(request.uri, format!("/{phase}"));
            let mut clients = clients.lock().unwrap();
            if i < 2 {
                assert_eq!(count(), ["1"]);
            }
            if i == 0 {
                policy(&mut clients.0, "phone");
                assert_eq!(fields(&mut clients.1), json!(["phone"]));
            }
            if i == 2 {
                policy(&mut clients.0, "configured");
            }
            fixture::Reply::json(json!({"step":phase}))
        },
        || {
            run(
                Command::new("node")
                    .current_dir(&src)
                    .arg("tests/admin/identifiers.mjs")
                    .arg(format!("http://{}", first.address))
                    .arg(format!("http://{}", second.address))
                    .arg(server.url()),
                120,
            )
        },
    );
    assert!(status.success());
    let (mut admin, mut peer) = clients.into_inner().unwrap();
    policy(&mut admin, "username_phone");
    for (key, value) in [("phone", "13800000003"), ("username", "member_4")] {
        let mut form = data.clone();
        form[key] = json!(value);
        form["email"] = json!(if key == "phone" {
            "phone@example.test"
        } else {
            "name@example.test"
        });
        peer.call("POST", DIRECTORY, form, 201);
    }
    assert_eq!(count(), ["4"]);
}
fn exercise(driver: &'static str) {
    static LOCK: Mutex<()> = Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    verify(driver);
}
#[test]
fn sqlite() {
    exercise("sqlite");
}
#[test]
fn mysql() {
    db::isolated("mysql", "mysql", || exercise("mysql"));
}
#[test]
fn postgres() {
    db::isolated("postgres", "postgres", || exercise("pgsql"));
}
