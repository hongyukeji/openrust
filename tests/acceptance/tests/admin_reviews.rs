//! 人工重试须重新授权，同一审核批次只能有一份最终回执。
#[path = "../../support/live_http.rs"]
pub mod http;
use acceptance::{Scratch, build, run, source};
use std::{fs, path::Path, process::Command};

use serde_json::{Value, json};
use std::collections::BTreeMap;

#[path = "admin_reviews/imports.rs"]
mod imports;

struct Session<'a> {
    server: &'a http::Server,
    cookies: BTreeMap<String, String>,
    token: String,
}

impl<'a> Session<'a> {
    fn login(server: &'a http::Server, user: &str) -> Self {
        let mut session = Self {
            server,
            cookies: BTreeMap::new(),
            token: String::new(),
        };
        session.call("GET", "session", Value::Null, 200);
        session.call(
            "POST",
            "login",
            json!({"email":format!("{user}@example.test"),"password":"admin-session-fixture"}),
            200,
        );
        session
    }

    fn call(&mut self, method: &str, path: &str, body: Value, status: u16) -> Value {
        let cookies = self
            .cookies
            .values()
            .cloned()
            .collect::<Vec<_>>()
            .join("; ");
        let mut headers = vec![("Content-Type", "application/json")];
        if !cookies.is_empty() {
            headers.push(("Cookie", &cookies));
        }
        if !self.token.is_empty() {
            headers.push(("X-CSRF-TOKEN", &self.token));
        }
        let data = if body.is_null() {
            String::new()
        } else {
            body.to_string()
        };
        let reply = self.server.send_body(
            method,
            &format!("/api/admin/v1/{path}"),
            "application/json",
            headers,
            &data,
        );
        assert_eq!(reply.status(), status, "{method} {path}");
        for cookie in reply.values("set-cookie") {
            let pair = cookie.split(';').next().unwrap();
            self.cookies
                .insert(pair.split_once('=').unwrap().0.to_owned(), pair.to_owned());
        }
        if status == 204 {
            return Value::Null;
        }
        let mut result = serde_json::from_str::<Value>(&reply.body).unwrap();
        let data = result["data"].take();
        if let Some(csrf) = data["csrf_token"].as_str() {
            self.token = csrf.to_owned();
        }
        data
    }
}

#[test]
fn retry_rechecks_permissions_and_corrects_the_same_receipt() {
    let source = source();
    let binary = build(&source, &["admin", "blog"]);
    scenario(&binary, None);
    if let Some(client) = std::env::var_os("ADMIN_CLIENT_DIR") {
        scenario(&binary, Some(Path::new(&client)));
    }
}

fn scenario(binary: &Path, client: Option<&Path>) {
    let scratch = Scratch::new("admin-reviews");
    let root = scratch.path();
    let database = root.join("reviews.sqlite");
    let db = rusqlite::Connection::open(&database).unwrap();
    let app = || {
        let mut cmd = Command::new(binary);
        cmd.current_dir(root)
            .env("APP_BASE_PATH", root)
            .env("DB_DATABASE", &database)
            .envs([
                ("APP_ENV", "testing"),
                ("APP_KEY", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
                ("APP_URL", "http://127.0.0.1"),
                ("DB_CONNECTION", "sqlite"),
                ("DB_URL", ""),
                ("DATABASE_URL", ""),
                ("DB_PREFIX", ""),
                ("CACHE_STORE", "file"),
                ("QUEUE_CONNECTION", "database"),
                ("APP_DISABLED_RUNNERS", "queue,schedule"),
                ("BCRYPT_ROUNDS", "4"),
                ("SESSION_DRIVER", "file"),
                ("SESSION_SECURE_COOKIE", "false"),
            ]);
        cmd
    };
    assert!(run(app().args(["artisan", "migrate", "--force"]), 60).success());
    db.execute("INSERT INTO users(name,email,password) VALUES ('Fixture','admin@example.test','$2y$04$NiFeH4RpBAK.Tren4LgyiuuCBTXFHvWablgIKzxOLkEgC11QG0rO2')",[]).unwrap();
    assert!(run(app().args(["artisan", "admin:user", "1"]), 30).success());
    db.execute("INSERT INTO users(name,email,password) SELECT 'Author','author@example.test',password FROM users WHERE id=1",[]).unwrap();
    assert!(run(app().args(["artisan", "admin:user", "2"]), 30).success());
    let server = http::Server::launch(&mut app());
    let mut author = Session::login(&server, "author");
    let mut editor = Session::login(&server, "admin");
    for title in ["First", "Second"] {
        let article = author.call(
            "POST",
            "blog-articles",
            json!({"title":title,"content":"Draft"}),
            201,
        );
        let id = article["id"].as_i64().unwrap();
        author.call(
            "POST",
            &format!("blog-articles/{id}/actions/submit"),
            json!({"versions":{(id.to_string()):1}}),
            200,
        );
    }
    let rows = editor.call("GET", "blog-reviews", Value::Null, 200);
    let ids: Vec<_> = rows
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["id"].as_i64().unwrap())
        .collect();
    assert_eq!(ids.len(), 2);
    let path = "blog-reviews/bulk/reject/batches";
    let data = json!({"ids":ids,"versions":{(ids[0].to_string()):1,(ids[1].to_string()):1},"reason":"Revise"});
    let skipped = editor.call("POST", path, data.clone(), 202);
    let cancelled = skipped["id"].as_str().unwrap();
    let cancel = format!("dashboard/batches/{cancelled}/cancel");
    editor.call("POST", &cancel, Value::Null, 204);
    editor.call("POST", &cancel, Value::Null, 409);
    let batch = editor.call("POST", path, data.clone(), 202);
    let id = batch["id"].as_str().unwrap();
    let receipt = format!("{path}/{id}");
    author.call("GET", &receipt, Value::Null, 404);
    let worker = || {
        assert!(
            run(
                app().args([
                    "artisan",
                    "queue:work",
                    "database",
                    "--stop-when-empty",
                    "--tries=1",
                    "--memory=256"
                ]),
                60
            )
            .success()
        )
    };
    let count = |sql: &str| db.query_row(sql, [], |row| row.get::<_, i64>(0)).unwrap();
    let role = count("SELECT id FROM admin_roles WHERE name='administrator'");
    assert_eq!(
        db.execute(
            "DELETE FROM admin_role_permissions WHERE role_id=? AND ability='blog.review.reject'",
            [role]
        )
        .unwrap(),
        1
    );
    worker();
    assert_eq!(count("SELECT COUNT(*) FROM failed_jobs"), 1);
    let batches = editor.call("GET", "dashboard/batches", Value::Null, 200);
    let skipped = batches["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == cancelled)
        .unwrap();
    assert_eq!(skipped["failed"], 0);
    assert_eq!(skipped["retryable"], 0);
    assert!(skipped["cancelled_at"].is_number());
    editor.call("GET", &receipt, Value::Null, 403);
    assert_eq!(
        count("SELECT COUNT(*) FROM blog_article_revisions WHERE review_state='pending'"),
        2
    );
    assert_eq!(
        count("SELECT COUNT(*) FROM notifications WHERE type='blog.review'"),
        0
    );
    db.execute(
        "INSERT INTO admin_role_permissions(role_id,ability) VALUES (?,'blog.review.reject')",
        [role],
    )
    .unwrap();
    assert_eq!(
        editor.call("GET", &receipt, Value::Null, 200)["status"],
        "failed"
    );
    let failures = editor.call("GET", "dashboard/failures?page=1", Value::Null, 200);
    let failure = &failures["items"][0];
    assert_eq!(failure["batch"], id);
    assert_eq!(failure["job"], "admin.bulk.blog-reviews");
    assert!(failure.get("payload").is_none());
    let failed_id = failure["id"].as_str().unwrap();
    editor.call(
        "POST",
        "dashboard/failures/retry",
        json!({"ids":[failed_id,failed_id]}),
        422,
    );
    let batches = editor.call("GET", "dashboard/batches", Value::Null, 200);
    assert_eq!(batches["items"][0]["id"], id);
    assert_eq!(batches["items"][0]["retryable"], 1);
    let older = editor.call(
        "GET",
        &format!("dashboard/batches?before={id}"),
        Value::Null,
        200,
    );
    assert_eq!(older["items"].as_array().unwrap().len(), 1);
    assert_eq!(older["items"][0]["id"], cancelled);
    editor.call("PUT", &format!("notifications/{id}/read"), json!({}), 204);
    let extra = if let Some(client) = client {
        let extra = editor.call("POST", path, data, 202);
        let second = extra["id"].as_str().unwrap();
        let spec = app().args(["artisan", "admin:openapi"]).output().unwrap();
        assert!(spec.status.success());
        generated_client(client, server.address.port(), &spec.stdout, id, second);
        Some(second.to_owned())
    } else {
        assert!(run(app().args(["artisan", "queue:retry-batch", id]), 30).success());
        None
    };
    worker();
    assert_eq!(
        editor.call("GET", &receipt, Value::Null, 200)["status"],
        "completed"
    );
    assert_eq!(
        count("SELECT COUNT(*) FROM blog_article_revisions WHERE review_state='rejected'"),
        2
    );
    assert_eq!(
        count("SELECT COUNT(*) FROM notifications WHERE type='blog.review' AND notifiable_id=2"),
        2
    );
    let inbox = editor.call("GET", "notifications?type=admin.bulk", Value::Null, 200);
    let messages = inbox.as_array().unwrap();
    assert_eq!(messages.len(), 2 + usize::from(extra.is_some()));
    let message = |key: &str| messages.iter().find(|item| item["id"] == key).unwrap();
    assert_eq!(message(cancelled)["title"], "批量操作已取消");
    if let Some(extra) = extra {
        assert_eq!(message(&extra)["title"], "批量操作已取消");
    }
    assert_eq!(message(id)["title"], "批量操作已完成");
    assert_eq!(message(id)["unread"], true);
    assert_eq!(count("SELECT COUNT(*) FROM failed_jobs"), 0);
    assert_eq!(
        run(app().args(["artisan", "queue:retry-batch", id]), 30).code(),
        Some(1)
    );
    assert_eq!(count("SELECT COUNT(*) FROM jobs"), 0);
    let batches = editor.call("GET", "dashboard/batches", Value::Null, 200);
    let finished = batches["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == id)
        .unwrap();
    assert_eq!(finished["failed"], 1);
    assert_eq!(finished["retryable"], 0);
    assert_eq!(finished["progress"], 100);
    for action in ["retry", "cancel"] {
        editor.call(
            "POST",
            &format!("dashboard/batches/{id}/{action}"),
            Value::Null,
            409,
        );
    }
    let missing = editor.call(
        "POST",
        "dashboard/failures/delete",
        json!({"ids":[failed_id]}),
        200,
    );
    assert_eq!(
        missing["items"],
        json!([{"id":failed_id,"status":"missing"}])
    );
    if client.is_none() {
        imports::verify(&mut author, &mut editor, &db, worker, app);
    }
}

// 与其他独立客户端共用隔离的 Node 依赖和登录夹具，生成文件只写入本次临时子目录。
fn generated_client(client: &Path, port: u16, spec: &[u8], batch: &str, cancelled: &str) {
    let client = client.canonicalize().unwrap();
    assert!(
        client.starts_with(
            acceptance::target_dir()
                .canonicalize()
                .unwrap()
                .ancestors()
                .nth(2)
                .unwrap()
        )
    );
    let dir = client.join(format!("reviews-{batch}"));
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("admin.json"), spec).unwrap();
    fs::write(
        dir.join("session.mts"),
        include_str!("../../fixtures/admin/session.mts").replace("18754", &port.to_string()),
    )
    .unwrap();
    fs::write(
        dir.join("jobs.mts"),
        include_str!("../../fixtures/admin/jobs.mts"),
    )
    .unwrap();
    let tools = client.join("node_modules");
    let node = || {
        let mut cmd = Command::new("node");
        cmd.current_dir(&dir);
        cmd
    };
    assert!(
        run(
            node()
                .arg(tools.join("openapi-typescript/bin/cli.js"))
                .args(["admin.json", "-o", "schema.d.ts"]),
            90
        )
        .success()
    );
    assert!(
        run(
            node().arg(tools.join("typescript/bin/tsc")).args([
                "--strict",
                "--noEmit",
                "--allowImportingTsExtensions",
                "--module",
                "nodenext",
                "--target",
                "es2022",
                "jobs.mts"
            ]),
            90
        )
        .success()
    );
    assert!(run(node().args(["jobs.mts", batch, cancelled]), 90).success());
    fs::remove_dir_all(dir).unwrap();
}
