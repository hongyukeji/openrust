//! 将审核决定送到独立 Worker。队列中的旧决定不能覆盖新内容或人工决定。
use super::{BOARDS, DESK, Host, REPLIES, Session, TOPICS, Topic, act, http, run};
use serde_json::{Value::Null, json};
use std::path::Path;

fn enqueue(user: &mut Session, resource: &str, op: &str, rows: &[u64], revision: u64) -> String {
    let target = format!("{resource}/bulk/{op}/batches");
    let mut versions = json!({});
    for row in rows {
        versions[row.to_string()] = json!(revision);
    }
    let result = user.call(
        "POST",
        &target,
        json!({"ids":rows,"versions":versions}),
        202,
    );
    assert_eq!(result["status"], "pending");
    format!("{target}/{}", result["id"].as_str().unwrap())
}
fn check(user: &mut Session, path: &str, expected: &str) {
    assert_eq!(user.call("GET", path, Null, 200)["status"], expected);
}
fn inspect(user: &mut Session, resource: &str, id: u64, revision: u64, state: &str) {
    let row = user.call("GET", &format!("{resource}/{id}"), Null, 200);
    assert_eq!(row["revision"], revision);
    assert_eq!(row["state"], state);
}

pub(super) fn verify(
    host: &Host,
    binary: &Path,
    admin: &mut Session,
    alice: &mut Session,
    writer: &mut Session,
) {
    let cmd = || {
        let mut cmd = host.command(binary);
        cmd.env("QUEUE_CONNECTION", "database");
        cmd
    };
    let server = http::Server::launch(cmd().env("APP_DISABLED_RUNNERS", "queue"));
    let work = || {
        assert!(
            run(
                cmd().args([
                    "artisan",
                    "queue:work",
                    "database",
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
    let mut queued = Session {
        server: &server,
        cookies: alice.cookies.clone(),
        token: alice.token.clone(),
        prefix: alice.prefix,
    };
    let board = admin.call(
        "POST",
        BOARDS,
        json!({"name":"Queued reviews","visibility":"public","review_required":true}),
        201,
    )["id"]
        .as_u64()
        .unwrap();
    act(admin, BOARDS, board, 1, "assign", 200, json!({"user_id":2}));
    let [a, b, c] = ["First", "Second", "Third"].map(|name| {
        let key = writer.call(
            "POST",
            TOPICS,
            json!({"title":name,"kind":"question","content":"Queue review"}),
            201,
        )["id"]
            .as_u64()
            .unwrap();
        act(
            writer,
            TOPICS,
            key,
            1,
            "post",
            200,
            json!({"board_id":board}),
        );
        key
    });
    alice.call(
        "POST",
        "forum-moderation/bulk/approve/batches",
        json!({"ids":[a],"versions":{(a.to_string()):2}}),
        503,
    );
    // 根应用的 admin-api 已启用内容审核。未配置驱动时也不允许给出建议。
    let missing = host
        .command(binary)
        .env("MODERATION_DRIVER", "not-configured")
        .args(["artisan", "forum:screen", "topic", &a.to_string(), "2"])
        .output()
        .unwrap();
    assert!(!missing.status.success(), "{missing:?}");
    let screening = super::screening::Fixture::build(host, binary);
    let late = screening.waiting("topic", b, 2, "Second\nQueue review");
    screening.check("topic", a, 2, "First\nQueue review", "partial", false);
    screening.check("topic", a, 2, "First\nQueue review", "allow", true);
    screening.check("topic", a, 2, "First\nQueue review", "block", false);
    screening.advice(alice, DESK, a, json!("allow"));
    let stale = enqueue(&mut queued, DESK, "approve", &[a, b], 2);
    inspect(alice, DESK, a, 2, "pending");
    // 执行前人工拒绝第二条，旧批次必须整批回滚。
    act(alice, DESK, b, 2, "reject", 200, json!({}));
    late.discard();
    screening.advice(alice, DESK, b, Null);
    work();
    check(&mut queued, &stale, "failed");
    assert_eq!(
        host.db.column(&format!(
            "SELECT COUNT(*) FROM forum_topics WHERE id={a} AND published_at IS NOT NULL"
        )),
        ["0"]
    );
    inspect(alice, DESK, a, 2, "pending");
    inspect(alice, DESK, b, 3, "rejected");
    let delivered = enqueue(&mut queued, DESK, "approve", &[a], 2);
    let batch = delivered.rsplit('/').next().unwrap();
    screening.interrupt(batch);
    check(&mut queued, &delivered, "pending");
    inspect(alice, DESK, a, 2, "pending");
    // 已领取的单次审核不能擅自重复执行。过期后由管理员按原批次重试。
    std::thread::sleep(std::time::Duration::from_secs(4));
    assert!(
        run(
            cmd().env("DB_QUEUE_RETRY_AFTER", "3").args([
                "artisan",
                "queue:work",
                "database",
                "--once",
                "--timeout=1",
                "--tries=1",
                "--memory=256"
            ]),
            60
        )
        .success()
    );
    check(&mut queued, &delivered, "failed");
    inspect(alice, DESK, a, 2, "pending");
    assert!(run(cmd().args(["artisan", "queue:retry-batch", batch]), 30).success());
    let duplicate = enqueue(&mut queued, DESK, "reject", &[a], 2);
    work();
    check(&mut queued, &delivered, "completed");
    check(&mut queued, &duplicate, "failed");
    assert_eq!(host.db.column("SELECT COUNT(*) FROM jobs"), ["0"]);
    assert_eq!(
        host.db.column(&format!(
            "SELECT COUNT(*) FROM notifications WHERE id='{batch}' AND type='admin.bulk'"
        )),
        ["1"]
    );
    println!(
        "{} interrupted review, expired reservation, explicit retry and one receipt PASS",
        host.db.driver
    );
    inspect(alice, DESK, a, 3, "open");
    assert_eq!(
        host.db.column(&format!(
            "SELECT COUNT(*) FROM forum_topics WHERE id={a} AND published_at IS NOT NULL"
        )),
        ["1"]
    );
    assert_eq!(
        host.db.column(&format!(
            "SELECT COUNT(*) FROM forum_topics WHERE id={b} AND published_at IS NOT NULL"
        )),
        ["0"]
    );
    screening.advice(alice, DESK, a, Null);
    let topic = Topic {
        first: alice.server,
        second: &server,
        id: a,
    };
    assert_eq!(
        topic.post(
            writer,
            &json!({"content":"Queued reply","request_id":"queue-reply-id-001"}),
            201
        )["state"],
        "pending"
    );
    let post = alice.call("GET", &format!("{REPLIES}?filter[topic_id]={a}"), Null, 200)[0]["id"]
        .as_u64()
        .unwrap();
    let late = screening.waiting("reply", post, 1, "Queued reply");
    let earlier = enqueue(&mut queued, REPLIES, "reject", &[post], 1);
    act(alice, REPLIES, post, 1, "approve", 200, json!({}));
    let cookie = writer
        .cookies
        .values()
        .cloned()
        .collect::<Vec<_>>()
        .join("; ");
    let response = http::request(
        server.address,
        "POST",
        &format!("/forum/topics/{a}/replies/1/edit"),
        "application/json",
        [
            ("Cookie", cookie.as_str()),
            ("X-CSRF-TOKEN", writer.token.as_str()),
            ("Content-Type", "application/x-www-form-urlencoded"),
        ],
        "version=2&content=Revised",
        std::time::Duration::from_secs(10),
    )
    .unwrap();
    assert_eq!(response.status(), 303);
    late.discard();
    screening.advice(alice, REPLIES, post, Null);
    screening.check("reply", post, 3, "Revised", "block", true);
    screening.advice(alice, REPLIES, post, json!("block"));
    work();
    check(&mut queued, &earlier, "failed");
    inspect(alice, REPLIES, post, 3, "pending");
    assert_eq!(topic.guest(200), json!([]));
    let revised = enqueue(&mut queued, REPLIES, "approve", &[post], 3);
    work();
    check(&mut queued, &revised, "completed");
    screening.advice(alice, REPLIES, post, Null);
    println!(
        "Forum text screening: partial, duplicate, late rejection, new revision and human override PASS"
    );
    assert_eq!(topic.guest(200)[0]["content"], "Revised");
    let revoked = enqueue(&mut queued, DESK, "approve", &[c], 2);
    act(admin, BOARDS, board, 2, "remove", 200, json!({"user_id":2}));
    work();
    check(&mut queued, &revoked, "failed");
    inspect(writer, TOPICS, c, 2, "pending");
    act(admin, BOARDS, board, 3, "assign", 200, json!({"user_id":2}));
    inspect(alice, DESK, c, 2, "pending");
    admin.call(
        "PATCH",
        &format!("{BOARDS}/{board}"),
        json!({"review_required":false,"versions":{(board.to_string()):4}}),
        200,
    );
    super::capacity::verify(host, binary, admin, writer, board);
    println!(
        "Independent review worker, stale decision, full rollback, revision, duplicate and revocation PASS"
    );
}
