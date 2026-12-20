//! 从会话上传到独立 Worker，再到全局批次与个人回执。
use super::*;

const HISTORY: &str = "blog-articles/transfers";

fn upload(user: &Session<'_>) -> Value {
    let cookies = user
        .cookies
        .values()
        .cloned()
        .collect::<Vec<_>>()
        .join("; ");
    let reply=user.server.send_body(
        "POST","/api/admin/v1/blog-articles/import/queue","application/json",
        [("Content-Type","multipart/form-data; boundary=csv"),("Cookie",&cookies),("X-CSRF-TOKEN",&user.token)],
        "--csv\r\nContent-Disposition: form-data; name=\"file\"; filename=\"draft.csv\"\r\nContent-Type: text/csv\r\n\r\ntitle,content\r\nAtomic,First draft\r\nAtomic,Second draft\r\n--csv--\r\n");
    assert_eq!(reply.status(), 202, "{}", reply.body);
    serde_json::from_str::<Value>(&reply.body).unwrap()["data"].take()
}

fn last(user: &mut Session<'_>) -> Value {
    user.call("GET", HISTORY, Value::Null, 200)[0].take()
}

pub(super) fn verify(
    author: &mut Session<'_>,
    editor: &mut Session<'_>,
    db: &rusqlite::Connection,
    worker: impl Fn(),
    app: impl Fn() -> Command,
) {
    let count = |sql: &str| db.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
    let articles = || count("SELECT count(*) FROM blog_articles WHERE title='Atomic'");
    let item = upload(author);
    let batch = item["batch"].as_str().unwrap();
    assert_eq!(last(author)["status"], "queued");
    assert_eq!(editor.call("GET", HISTORY, Value::Null, 200), json!([]));
    editor.call(
        "POST",
        &format!("{HISTORY}/{}/cancel", item["id"]),
        json!({"attempt":1}),
        404,
    );
    editor.call(
        "POST",
        &format!("dashboard/batches/{batch}/cancel"),
        Value::Null,
        204,
    );
    worker();
    assert_eq!(last(author)["status"], "cancelled");
    assert_eq!(articles(), 0);
    let item = upload(author);
    let id = &item["id"];
    let change = |action: &str| format!("{HISTORY}/{id}/{action}");
    let retry = change("retry");
    let first = json!({"attempt":1});
    let role = count("SELECT id FROM admin_roles WHERE name='administrator'");
    assert_eq!(
        db.execute(
            "DELETE FROM admin_role_permissions WHERE role_id=? AND ability='blog.article.create'",
            [role]
        )
        .unwrap(),
        1
    );
    worker();
    assert_eq!(last(author)["status"], "failed");
    author.call("POST", &retry, first.clone(), 403);
    db.execute(
        "INSERT INTO admin_role_permissions(role_id,ability) VALUES (?,'blog.article.create')",
        [role],
    )
    .unwrap();
    db.execute(
        "CREATE UNIQUE INDEX article_title ON blog_articles(title)",
        [],
    )
    .unwrap();
    assert_eq!(
        author.call("POST", &retry, first.clone(), 202)["attempt"],
        2
    );
    author.call("POST", &change("cancel"), first, 409);
    worker();
    assert_eq!(articles(), 0, "第二行失败应回滚第一行和对应版本");
    assert_eq!(
        count("SELECT count(*) FROM blog_article_revisions WHERE title='Atomic'"),
        0
    );
    assert_eq!(last(author)["failed"], 2);
    db.execute("DROP INDEX article_title", []).unwrap();
    let receipt = author.call("POST", &retry, json!({"attempt":2}), 202);
    assert_eq!(&receipt["id"], id);
    assert_eq!(receipt["attempt"], 3);
    // 两次领取后进程退出，第三次领取仍应进入处理器。重投的同一成员不能重复结算。
    assert_eq!(
        db.execute("UPDATE jobs SET attempts=2, reserved_at=1", [])
            .unwrap(),
        1
    );
    assert_eq!(db.execute("INSERT INTO jobs(queue,payload,attempts,available_at,created_at) SELECT queue,payload,attempts,available_at,created_at FROM jobs WHERE payload LIKE '%admin.import.blog-articles%'",[]).unwrap(),1);
    assert_eq!(
        count("SELECT count(*) FROM jobs WHERE payload LIKE '%Atomic%'"),
        0
    );
    worker();
    assert_eq!(count("SELECT count(*) FROM jobs"), 0);
    assert_eq!(articles(), 2);
    assert_eq!(
        count("SELECT count(*) FROM blog_article_revisions WHERE title='Atomic'"),
        2
    );
    let row = last(author);
    assert_eq!(row["status"], "completed");
    assert_eq!(row["succeeded"], 2);
    assert_eq!(row["batch"], receipt["batch"]);
    assert_eq!(
        count(
            "SELECT count(*) FROM job_batches WHERE name LIKE 'admin:%:import:%' AND pending_jobs=0 AND failed_jobs=0 AND cancelled_at IS NULL"
        ),
        1
    );
    upload(author);
    db.execute("UPDATE admin_transfers SET expires_at=1", [])
        .unwrap();
    assert!(run(app().args(["artisan", "admin:transfers:prune"]), 30).success());
    worker();
    assert_eq!(last(author)["status"], "expired");
    assert_eq!(articles(), 2);
    assert_eq!(
        count("SELECT count(*) FROM admin_transfers WHERE file_key IS NOT NULL"),
        0
    );
}
