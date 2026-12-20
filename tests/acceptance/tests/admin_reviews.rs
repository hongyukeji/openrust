//! 人工重试须重新授权，同一审核批次只能有一份最终回执。
#[path = "../../support/live_http.rs"]
pub mod http;
use acceptance::{Scratch, build, run, source};
use std::process::Command;

use serde_json::{Value, json};
use std::collections::BTreeMap;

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
    let scratch = Scratch::new("admin-reviews");
    let root = scratch.path();
    let database = root.join("reviews.sqlite");
    let db = rusqlite::Connection::open(&database).unwrap();
    let app = || {
        let mut cmd = Command::new(&binary);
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
    let batch = editor.call("POST", path, data, 202);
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
    editor.call("PUT", &format!("notifications/{id}/read"), json!({}), 204);
    assert!(run(app().args(["artisan", "queue:retry-batch", id]), 30).success());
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
    assert_eq!(inbox.as_array().unwrap().len(), 1);
    assert_eq!(inbox[0]["id"], id);
    assert_eq!(inbox[0]["title"], "批量操作已完成");
    assert_eq!(inbox[0]["unread"], true);
    assert_eq!(
        run(app().args(["artisan", "queue:retry-batch", id]), 30).code(),
        Some(1)
    );
    assert_eq!(count("SELECT COUNT(*) FROM jobs"), 0);
}
