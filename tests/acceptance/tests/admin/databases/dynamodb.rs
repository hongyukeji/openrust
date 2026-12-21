//! 使用临时 SQLite 站点和 DynamoDB Local，区分 SQL 元数据与缓存仓储。
use super::*;
use acceptance::run;

const READ: &str = "dashboard/cache";
const CLEAR: &str = "dashboard/cache/front-page/invalidate";

#[test]
fn cache_panel() {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let src = source();
    let tmp = Scratch::new("admin-dynamo");
    let site = Site {
        host: modes::Host::new(tmp.path().join("app"), "sqlite"),
        bin: build(&src, &["admin", "dynamodb"]),
    };
    site.cli(&["migrate", "--force"]);
    site.db.fixture_write(site::ACCOUNT);
    site.cli(&["admin:user", "1"]);
    let initial = site.tables();
    let (_service, url) = dynamodb_local::start();
    let keys = [
        "site-blog:private-list",
        "site-blog:private-list-next",
        "peer-blog:private-list",
    ];
    for key in keys {
        dynamodb_local::call(
            &url,
            "PutItem",
            json!({"TableName":"cache","Item":{"key":{"S":key},"value":{"S":"private-value"},"expires_at":{"N":"4102444800"}}}),
            None,
        );
    }
    let exists = |key: &str| {
        let row = dynamodb_local::call(
            &url,
            "GetItem",
            json!({"TableName":"cache","ConsistentRead":true,"Key":{"key":{"S":key}}}),
            None,
        );
        row["Item"]["value"]["S"] == "private-value"
    };
    let launch = |table: &str| {
        let mut cmd = configured::application(
            &site.root,
            || {
                let mut cmd = site.command();
                cmd.envs([
                    ("AWS_DEFAULT_REGION", "us-east-1"),
                    ("AWS_EC2_METADATA_DISABLED", "true"),
                    ("AWS_ACCESS_KEY_ID", "fixture"),
                    ("AWS_SECRET_ACCESS_KEY", "local-only"),
                    ("CACHE_STORE", "dynamodb"),
                    ("CACHE_PREFIX", "site-"),
                    ("DYNAMODB_ENDPOINT", &url),
                    ("DYNAMODB_CACHE_TABLE", table),
                ])
                .env_remove("AWS_SESSION_TOKEN");
                cmd
            },
            |admin| admin["cache_scopes"] = json!({"front-page":"blog:private-list"}),
        );
        // 使用业务别名，确认界面不靠仓储名推测驱动。
        let path = site.root.join("storage/framework/config.json");
        let mut config: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        config["cache"]["stores"]["editorial"] = config["cache"]["stores"]["dynamodb"].take();
        config["cache"]["stores"]
            .as_object_mut()
            .unwrap()
            .remove("dynamodb");
        config["cache"]["default"] = json!("editorial");
        fs::write(&path, serde_json::to_vec(&config).unwrap()).unwrap();
        let server = http::Server::launch(&mut cmd);
        fs::remove_file(path).unwrap();
        server
    };
    let local = site.launch(&site.bin);
    let mut manager = Session::login(&local, "admin");
    let report = get(&mut manager, READ);
    assert_eq!(report["configured_driver"], "file");
    let a = launch("cache");
    let b = launch("cache");
    let mut actor = on(&manager, &a);
    let mut peer = on(&manager, &b);
    let review = |report: Value, expected: &str| {
        assert_eq!(report["store"], "editorial");
        assert_eq!(report["configured_driver"], "dynamodb");
        assert_eq!(report["probe"]["status"], expected, "{report}");
        assert_eq!(report["scopes"], json!(["front-page"]));
        for sensitive in ["private-", "fixture", "local-only", "127.0.0.1"] {
            assert!(!report.to_string().contains(sensitive));
        }
    };
    review(get(&mut actor, READ), "ok");
    let role = one(
        &site.db,
        "SELECT id FROM admin_roles WHERE name='administrator'",
    );
    for (ability, method, path) in [
        ("admin.system.view", "GET", READ),
        ("admin.cache.invalidate", "POST", CLEAR),
    ] {
        site.db.fixture_write(&format!(
            "DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='{ability}'"
        ));
        peer.call(method, path, json!({}), 403);
        site.db.fixture_write(&format!(
            "INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'{ability}')"
        ));
        review(get(&mut peer, READ), "ok");
    }
    actor.call("POST", CLEAR, json!({"key":keys[1]}), 422);
    actor.call("POST", "dashboard/cache/other/invalidate", json!({}), 404);
    let broken = launch("absent");
    review(get(&mut on(&manager, &broken), READ), "error");
    for key in keys {
        assert!(exists(key));
    }
    let mut browser = Command::new("node");
    browser
        .current_dir(src)
        .arg("tests/admin/dynamodb.mjs")
        .arg(format!("http://{}", a.address));
    assert!(run(&mut browser, 60).success());
    assert!(!exists(keys[0]));
    for key in &keys[1..] {
        assert!(exists(key));
    }
    review(get(&mut peer, READ), "ok");
    assert_eq!(get(&mut manager, READ)["configured_driver"], "file");
    assert_eq!(site.tables(), initial);
}
