//! 真实队列 Worker 复验授权、重放和通知边界，不与联动选择共用账号或限流状态。
use super::{Host, Session, cache, fixture, http};
use acceptance::{run, source};
use serde_json::{Value, Value::Null, json};
use std::{path::Path, process::Command};
const RESOURCE: &str = "blog-articles";
const TARGET: &str = "blog-articles/bulk/annotate/batches";

fn read(api: &mut Session, ids: [u64; 2]) -> [Value; 2] {
    ids.map(|key| {
        let row = api.call("GET", &format!("{RESOURCE}/{key}"), Null, 200);
        json!([row["revision"], row["summary"]])
    })
}
fn queue(api: &mut Session, submitted: &mut Vec<String>, data: &Value) -> String {
    let result = api.call("POST", TARGET, data.clone(), 202);
    for id in data["ids"].as_array().unwrap() {
        let response = api.envelope("GET", &format!("{RESOURCE}/{id}?blocks=1"), Null, 200);
        let entry = &response["history"][0];
        assert_eq!(entry["status"], 202);
        assert_eq!(entry["action"], "annotate");
        assert!(entry.get("ids").is_none());
    }
    assert_eq!(result["status"], "pending");
    let id = result["id"].as_str().unwrap().to_owned();
    let path = format!("{TARGET}/{id}");
    submitted.push(id);
    assert_eq!(api.call("GET", &path, Null, 200), result);
    path
}
fn notices(api: &mut Session, submitted: &[String]) -> Vec<Value> {
    api.call("GET", "notifications", Null, 200)
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| submitted.iter().any(|id| v["id"] == *id))
        .cloned()
        .collect()
}
fn inbox(
    api: &mut Session,
    peer: &mut Session,
    submitted: &[String],
    first: &str,
    host: &Host,
    role: u64,
) {
    let inbox = notices(api, submitted);
    assert_eq!(inbox.len(), 6);
    assert_eq!(submitted.len(), 6);
    let mut days = vec![];
    for item in &inbox {
        let id = item["id"].as_str().unwrap();
        assert_eq!(
            item["title"],
            if first.ends_with(id) {
                "批量操作已完成"
            } else {
                "批量操作失败"
            }
        );
        assert_eq!(item["body"], id);
        assert_eq!(item["unread"], true);
        assert_eq!(item["type"], "admin.bulk");
        assert_eq!(item["resource"], RESOURCE);
        let date = item["created_at"].as_str().unwrap();
        let normalized = date.replacen(' ', "T", 1);
        time::PrimitiveDateTime::parse(
            &normalized,
            &time::format_description::well_known::Iso8601::DEFAULT,
        )
        .unwrap();
        days.push(&date[..10]);
    }
    let query = "notifications?type=admin.bulk";
    let dates = format!(
        "{query}&created_from={}&created_through={}",
        days.iter().min().unwrap(),
        days.iter().max().unwrap()
    );
    let selected = api.call("GET", &dates, Null, 200);
    assert!(
        inbox
            .iter()
            .all(|row| selected.as_array().unwrap().contains(row))
    );
    for path in [
        "notifications?type=admin.bulk&created_through=2000-01-01",
        "notifications?type=unregistered",
    ] {
        assert_eq!(api.call("GET", path, Null, 200), json!([]));
    }
    for filter in [
        "created_from=2025-02-29",
        "created_from=2026-03-01&created_through=2026-02-28",
    ] {
        api.call("GET", &format!("{query}&{filter}"), Null, 422);
    }
    host.db.fixture_write(&format!("DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='blog.article.view_any'"));
    let missing = notices(api, submitted);
    assert_eq!(missing.len(), 6);
    assert!(missing.iter().all(|v| v.get("resource") == Some(&Null)));
    api.call("GET", RESOURCE, Null, 403);
    host.db.fixture_write(&format!(
        "INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'blog.article.view_any')"
    ));
    assert!(notices(peer, submitted).is_empty());
    api.call(
        "PUT",
        &format!("notifications/{}/read", inbox[0]["id"].as_str().unwrap()),
        json!({}),
        204,
    );
}
fn browser(server: &http::Server, keys: [u64; 2], work: impl Fn() + Sync) {
    let bridge = fixture::Fixture::new();
    let (status, _) = bridge.respond(
        2,
        |_, request| {
            assert_eq!(request.method, "POST");
            assert_eq!(request.uri, "/work");
            work();
            fixture::Reply::json(json!({}))
        },
        || {
            run(
                Command::new("node")
                    .current_dir(source())
                    .arg("tests/admin/batches.mjs")
                    .arg(format!("http://localhost:{}/admin", server.address.port()))
                    .arg(bridge.url())
                    .args(keys.map(|id| id.to_string())),
                230,
            )
        },
    );
    assert!(status.success());
}
fn verify(host: &Host, bin: &Path, kind: &str, redis: Option<&str>) {
    let cmd = || {
        let mut cmd = host.command(bin);
        cmd.env("QUEUE_CONNECTION", kind);
        if let Some(url) = redis {
            cmd.env("REDIS_URL", url)
                .env("REDIS_HOST", "127.0.0.1")
                .env("REDIS_PORT", url.rsplit_once(':').unwrap().1)
                .env("REDIS_DB", "0");
        }
        cmd
    };
    let work = || {
        assert!(
            run(
                cmd().args([
                    "artisan",
                    "queue:work",
                    kind,
                    "--queue=default",
                    "--stop-when-empty",
                    "--tries=1",
                    "--memory=256"
                ]),
                60
            )
            .success()
        )
    };
    // 由独立 Worker 在权限或版本变更后领取，防止 HTTP 内置 Worker 抢先执行。
    let server = http::Server::launch(cmd().env("APP_DISABLED_RUNNERS", "queue"));
    let mut api = Session::login(&server, "admin");
    let keys = [1, 2].map(|i| {
        api.call(
            "POST",
            RESOURCE,
            json!({"title":format!("{kind} {i}"),"content":"Batch","formats":["pdf"]}),
            201,
        )["id"]
            .as_u64()
            .unwrap()
    });
    let before = read(&mut api, keys);
    let [a, b] = keys.map(|id| id.to_string());
    let mut payload = json!({"ids":keys,"note":"Worker","versions":{(a.clone()):1,(b.clone()):1}});
    if kind == "sync" {
        api.call("POST", TARGET, payload, 503);
        assert_eq!(read(&mut api, keys), before);
        return;
    }
    let mut submitted = vec![];
    for (key, bad, status) in [
        ("versions", json!({}), 422),
        ("note", json!(""), 422),
        ("versions", json!({(a.clone()):2,(b.clone()):2}), 409),
    ] {
        let mut invalid = payload.clone();
        invalid[key] = bad;
        api.call("POST", TARGET, invalid, status);
    }
    api.call(
        "POST",
        "blog-articles/bulk/restore/batches",
        payload.clone(),
        404,
    );
    let path = queue(&mut api, &mut submitted, &payload);
    assert_eq!(read(&mut api, keys), before);
    let db = &host.db;
    let one = |query: &str| {
        let records = db.column(query);
        let [v] = records.as_slice() else {
            panic!("期望唯一记录")
        };
        v.parse::<u64>().unwrap()
    };
    let role = one("SELECT id FROM admin_roles WHERE name='administrator'");
    db.fixture_write(&format!("INSERT INTO users(name,email,password) SELECT 'Peer','peer-{kind}@example.test',password FROM users WHERE id=1"));
    let other = one(&format!(
        "SELECT id FROM users WHERE email='peer-{kind}@example.test'"
    ));
    db.fixture_write(&format!(
        "INSERT INTO admin_role_users(role_id,user_id) VALUES({role},{other})"
    ));
    let mut peer = Session::login(&server, &format!("peer-{kind}"));
    peer.call("GET", &path, Null, 404);
    peer.call("POST", TARGET, payload.clone(), 404);
    db.fixture_write(&format!("DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='blog.article.annotate'"));
    api.call("GET", &path, Null, 403);
    work();
    db.fixture_write(&format!(
        "INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'blog.article.annotate')"
    ));
    let state = |api: &mut Session, path: &str, expected: &str| {
        let actual = api.call("GET", path, Null, 200);
        assert_eq!(actual["status"], expected, "{kind} {path} {actual}")
    };
    state(&mut api, &path, "failed");
    assert_eq!(read(&mut api, keys), before);
    let path = queue(&mut api, &mut submitted, &payload);
    db.fixture_write("INSERT INTO admin_suspensions(user_id) VALUES (1)");
    work();
    db.fixture_write("DELETE FROM admin_suspensions WHERE user_id=1");
    state(&mut api, &path, "failed");
    assert_eq!(read(&mut api, keys), before);
    let mut fail = payload.clone();
    fail["note"] = json!(b);
    let path = queue(&mut api, &mut submitted, &fail);
    work();
    state(&mut api, &path, "failed");
    assert_eq!(read(&mut api, keys), before);
    let stale = queue(&mut api, &mut submitted, &payload);
    api.call(
        "PATCH",
        &format!("{RESOURCE}/{b}"),
        json!({"title":"Changed","versions":{(b.clone()):1}}),
        200,
    );
    let changed = read(&mut api, keys);
    work();
    state(&mut api, &stale, "failed");
    assert_eq!(read(&mut api, keys), changed);
    payload["versions"][&b] = json!(2);
    let first = queue(&mut api, &mut submitted, &payload);
    let duplicate = queue(&mut api, &mut submitted, &payload);
    work();
    state(&mut api, &first, "completed");
    state(&mut api, &duplicate, "failed");
    assert_eq!(
        read(&mut api, keys),
        [json!([2, "Worker"]), json!([3, "Worker"])]
    );
    inbox(&mut api, &mut peer, &submitted, &first, host, role);
    work();
    let messages = notices(&mut api, &submitted);
    assert_eq!(messages.len(), 6);
    assert_eq!(messages.iter().filter(|r| r["unread"] == true).count(), 5);
    if kind == "database" {
        browser(&server, keys, work);
        assert_eq!(
            read(&mut api, keys),
            [json!([3, "Browser"]), json!([4, "Browser"])]
        );
        assert_eq!(
            api.envelope("GET", "notifications?unread=1", Null, 200)["meta"]["total"],
            0
        );
        assert!(
            notices(&mut api, &submitted)
                .iter()
                .all(|v| v["unread"] == false)
        );
        if db.driver == "sqlite" {
            db.fixture_schema("CREATE TRIGGER reject_notice BEFORE INSERT ON notifications BEGIN SELECT RAISE(ABORT,'notification fault'); END");
            payload["versions"] = json!({(a):3,(b):4});
            let path = queue(&mut api, &mut submitted, &payload);
            work();
            work();
            state(&mut api, &path, "completed");
            assert_eq!(
                read(&mut api, keys),
                [json!([4, "Worker"]), json!([5, "Worker"])]
            );
            let filtered = notices(&mut api, &submitted);
            assert!(
                !filtered
                    .iter()
                    .any(|v| v["id"] == *submitted.last().unwrap())
            );
            db.fixture_schema("DROP TRIGGER reject_notice");
        }
    }
    println!("队列 {kind} 授权、事务回滚、重放与通知通过");
}
pub(super) fn check(host: &Host, bin: &Path, spec: &Value) {
    let paths = &spec["paths"];
    let path = format!("/{TARGET}");
    assert!(paths[&path]["post"]["responses"].get("202").is_some());
    assert!(
        paths[format!("{path}/{{batch}}")]["get"]["responses"]
            .get("200")
            .is_some()
    );
    assert!(paths.get("/blog-articles/bulk/restore/batches").is_none());
    verify(host, bin, "sync", None);
    verify(host, bin, "database", None);
    let backend = cache::redis_image(
        "redis@sha256:e490f9a6ba3361161b216cfd6f2fc4126c6e41d63b4c3611fb36dd3f14757030",
        20,
    );
    verify(
        host,
        bin,
        "redis",
        Some(&format!("redis://{}", backend.address(6379))),
    );
}
