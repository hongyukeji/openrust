//! 隔离三库中双节点审核、回复并发、撤权与楼层统计。
#[path = "forum/capacity.rs"]
mod capacity;
#[path = "forum/continuity.rs"]
mod continuity;
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "forum/direct.rs"]
mod direct;
#[path = "admin/host.rs"]
mod host;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "admin/modes.rs"]
pub mod modes;
#[path = "forum/review_queue.rs"]
mod review_queue;
#[path = "forum/screening.rs"]
mod screening;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/session.rs"]
mod session;
#[path = "admin/site.rs"]
pub mod site;
use acceptance::{Scratch, build, source};
use modes::Host;
use session::Session;
#[path = "admin/export.rs"]
mod export;
use acceptance::run;
use serde_json::{Value, Value::Null, json};
use std::{
    collections::BTreeSet,
    process::Command,
    sync::{Barrier, Mutex},
    thread,
    time::Duration,
};
const TOPICS: &str = "forum-topics";
const BOARDS: &str = "forum-boards";
const DESK: &str = "forum-moderation";
const REPLIES: &str = "forum-replies";
fn version(key: u64, n: u64) -> Value {
    json!({"versions":{(key.to_string()):n}})
}
fn act(
    client: &mut Session,
    resource: &str,
    key: u64,
    n: u64,
    action: &str,
    status: u16,
    mut body: Value,
) {
    body["versions"] = version(key, n)["versions"].take();
    client.call(
        "POST",
        &format!("{resource}/{key}/actions/{action}"),
        body,
        status,
    );
}
fn grant(admin: &mut Session, name: &str, prefix: &str, actions: &[&str], ids: &[u64]) {
    let mut abilities = vec!["admin.access".to_owned()];
    abilities.extend(actions.iter().map(|action| format!("{prefix}.{action}")));
    let role = admin.call(
        "POST",
        "roles",
        json!({"name":name,"abilities":abilities}),
        201,
    )["id"]
        .as_u64()
        .unwrap();
    for id in ids {
        admin.call("PUT", &format!("roles/{role}/users/{id}"), json!({}), 204);
    }
}

struct Topic<'a> {
    first: &'a http::Server,
    second: &'a http::Server,
    id: u64,
}
impl Topic<'_> {
    fn replies(
        &self,
        api: Option<&Session>,
        server: &http::Server,
        body: &Value,
        query: &str,
        csrf: bool,
        statuses: &[u16],
    ) -> (u16, Value) {
        let mut headers = vec![("Content-Type", "application/json")];
        let cookie;
        if let Some(session) = api {
            cookie = session
                .cookies
                .values()
                .cloned()
                .collect::<Vec<_>>()
                .join("; ");
            headers.push(("Cookie", cookie.as_str()));
            if csrf {
                headers.push(("X-CSRF-TOKEN", session.token.as_str()));
            }
        }
        let method = if body.is_null() { "GET" } else { "POST" };
        let request = if body.is_null() {
            String::new()
        } else {
            body.to_string()
        };
        let response = http::request(
            server.address,
            method,
            &format!("/forum/topics/{}/replies{query}", self.id),
            "application/json",
            headers,
            &request,
            Duration::from_secs(10),
        )
        .unwrap();
        let status = response.status();
        assert!(
            statuses.contains(&status),
            "{status} {statuses:?} {}",
            response.body
        );
        let data = if matches!(status, 200 | 201) {
            assert!(
                response
                    .header("cache-control")
                    .unwrap()
                    .contains("no-store")
            );
            serde_json::from_str::<Value>(&response.body).unwrap()["data"].take()
        } else {
            Null
        };
        (status, data)
    }
    fn guest(&self, status: u16) -> Value {
        self.replies(None, self.first, &Null, "", false, &[status])
            .1
    }
    fn post(&self, session: &Session, body: &Value, status: u16) -> Value {
        self.replies(Some(session), session.server, body, "", true, &[status])
            .1
    }
    fn concurrent(
        &self,
        a: &Session,
        b: &Session,
        first: &Value,
        second: &Value,
    ) -> [(u16, Value); 2] {
        let barrier = Barrier::new(2);
        let send = |session: &Session, server: &http::Server, payload: &Value| {
            barrier.wait();
            self.replies(Some(session), server, payload, "", true, &[200, 201])
        };
        thread::scope(|scope| {
            let first = scope.spawn(|| send(a, self.first, first));
            let other = send(b, self.second, second);
            [first.join().unwrap(), other]
        })
    }
}
fn replies(
    topic: &Topic<'_>,
    db: &db::Database,
    alice: &mut Session,
    bob: &mut Session,
    writer: &Session,
) -> u64 {
    let first = topic.first;
    let second = topic.second;
    let x = topic.id;
    let payload = json!({"content":"First reply","request_id":"0123456789abcdef"});
    let peer = json!({"content":"Peer reply","request_id":"fedcba9876543210"});
    assert_eq!(topic.guest(200), json!([]));
    topic.replies(Some(writer), second, &payload, "", false, &[403]);
    let mut guest = Session {
        prefix: "/api",
        server: first,
        cookies: Default::default(),
        token: String::new(),
    };
    guest.call("GET", "session", Null, 200);
    topic.post(&guest, &payload, 401);
    assert_eq!(db.column("SELECT COUNT(*) FROM forum_replies"), ["0"]);
    if db.driver == "sqlite" {
        db.fixture_schema("CREATE TRIGGER reject_stats BEFORE UPDATE OF reply_count ON forum_topics BEGIN SELECT RAISE(ABORT,'stats fault'); END");
        topic.post(writer, &payload, 500);
        db.fixture_schema("DROP TRIGGER reject_stats");
        assert_eq!(db.column("SELECT COUNT(*) FROM forum_replies"), ["0"]);
        assert_eq!(
            db.column(&format!(
                "SELECT reply_count FROM forum_topics WHERE id={x} AND last_reply_at IS NULL"
            )),
            ["0"]
        );
    }
    for (key, value) in [("author_id", 1), ("quoted_floor", 8)] {
        let mut invalid = payload.clone();
        invalid[key] = json!(value);
        topic.post(writer, &invalid, 422);
    }
    let results = topic.concurrent(alice, writer, &payload, &peer);
    let mut floors = results.each_ref().map(|(status, row)| {
        assert_eq!(*status, 201);
        row["floor"].as_u64().unwrap()
    });
    floors.sort_unstable();
    assert_eq!(floors, [1, 2]);
    assert_eq!(topic.post(alice, &payload, 200), results[0].1);
    let mut changed = payload.clone();
    changed["content"] = json!("Changed");
    topic.post(alice, &changed, 409);
    let mut duplicate =
        json!({"request_id":"duplicate-post-02","content":"Quote","quoted_floor":1});
    let also_alice = Session::login(second, "alice");
    let mut pair = topic.concurrent(alice, &also_alice, &duplicate, &duplicate);
    pair.sort_by_key(|r| r.0);
    assert_eq!(pair, [(200, json!({"floor":3})), (201, json!({"floor":3}))]);
    let items = topic.guest(200);
    let rows = items.as_array().unwrap();
    assert_eq!(
        rows.iter().map(|v| v["floor"].clone()).collect::<Vec<_>>(),
        [1, 2, 3]
    );
    for row in rows {
        assert_eq!(row["attachments"], json!([]));
        assert_eq!(
            row.as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect::<BTreeSet<_>>(),
            BTreeSet::from([
                "floor",
                "quoted_floor",
                "content",
                "created_at",
                "attachments"
            ])
        );
    }
    assert_eq!(items[2]["quoted_floor"], 1);
    assert_eq!(
        topic
            .replies(None, first, &Null, "?after=2", false, &[200])
            .1,
        json!(rows[2..])
    );
    assert_eq!(
        db.column(&format!(
            "SELECT reply_count FROM forum_topics WHERE id={x} AND last_reply_at IS NOT NULL"
        )),
        ["3"]
    );
    let list = alice.call("GET", REPLIES, Null, 200);
    let rid = list
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["floor"] == 1)
        .unwrap()["id"]
        .as_u64()
        .unwrap();
    act(bob, REPLIES, rid, 1, "hide", 404, json!({}));
    act(alice, REPLIES, rid, 1, "hide", 200, json!({}));
    let visible = topic.replies(None, second, &Null, "", false, &[200]).1;
    assert_eq!(
        visible
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["floor"].clone())
            .collect::<Vec<_>>(),
        [2, 3]
    );
    duplicate["request_id"] = json!("invalid-quote-0001");
    topic.post(writer, &duplicate, 422);
    act(alice, REPLIES, rid, 2, "show_reply", 200, json!({}));
    act(alice, DESK, x, 2, "lock", 200, json!({}));
    changed = payload.clone();
    changed["request_id"] = json!("locked-topic-0001");
    topic.post(writer, &changed, 409);
    assert_eq!(topic.post(alice, &payload, 200), results[0].1);
    assert_eq!(
        topic
            .replies(None, second, &Null, "", false, &[200])
            .1
            .as_array()
            .unwrap()
            .len(),
        3
    );
    act(alice, DESK, x, 2, "lock", 409, json!({}));
    rid
}
static LOCK: Mutex<()> = Mutex::new(());
fn verify(driver: &'static str) {
    let _guard = LOCK.lock().unwrap_or_else(|err| err.into_inner());
    let tmp = Scratch::new("forum-moderation");
    let host = Host::new(tmp.path().join("site"), driver);
    let app = build(&source(), &["admin", "blog", "cms", "forum"]);
    let binary = host.root.join(app.file_name().unwrap());
    std::fs::copy(&app, &binary).unwrap();
    host.artisan(&binary, &["migrate", "--force"]);
    host.artisan(&binary, &["module:migrate", "Forum", "--force"]);
    for name in [
        "2026_12_21_020016_create_forum_topic_marks",
        "2026_12_21_020015_create_forum_sanctions",
        "2026_12_21_020014_add_forum_replies_screening",
        "2026_12_21_020013_add_forum_topics_screening",
    ] {
        let steps=host.db.column(&format!("SELECT COUNT(*) FROM migrations WHERE id >= (SELECT id FROM migrations WHERE migration='{name}')"));
        host.artisan(
            &binary,
            &[
                "migrate:rollback",
                "--force",
                &format!("--step={}", steps[0]),
                &format!("--path=modules/forum/database/migrations/{name}.rs"),
            ],
        );
        assert_eq!(
            host.db.column(&format!(
                "SELECT COUNT(*) FROM migrations WHERE migration='{name}'"
            )),
            ["0"]
        );
    }
    host.artisan(&binary, &["module:migrate", "Forum", "--force"]);
    let review = "2026_12_21_020012_add_forum_board_review";
    let steps=host.db.column(&format!("SELECT COUNT(*) FROM migrations WHERE id >= (SELECT id FROM migrations WHERE migration='{review}')"));
    host.artisan(
        &binary,
        &[
            "migrate:rollback",
            "--force",
            &format!("--step={}", steps[0]),
            &format!("--path=modules/forum/database/migrations/{review}.rs"),
        ],
    );
    assert_eq!(
        host.db.column(&format!(
            "SELECT COUNT(*) FROM migrations WHERE migration='{review}'"
        )),
        ["0"]
    );
    for _ in 0..2 {
        host.artisan(&binary, &["module:migrate", "Forum", "--force"]);
    }
    let history = "2026_12_21_020011_create_forum_reply_revisions";
    let steps=host.db.column(&format!("SELECT COUNT(*) FROM migrations WHERE id >= (SELECT id FROM migrations WHERE migration='{history}')"));
    host.artisan(
        &binary,
        &[
            "migrate:rollback",
            "--force",
            &format!("--step={}", steps[0]),
            &format!("--path=modules/forum/database/migrations/{history}.rs"),
        ],
    );
    assert_eq!(
        host.db.column(&format!(
            "SELECT COUNT(*) FROM migrations WHERE migration='{history}'"
        )),
        ["0"]
    );
    for _ in 0..2 {
        host.artisan(&binary, &["module:migrate", "Forum", "--force"]);
    }
    let redirects = "2026_12_21_020010_add_forum_topic_redirects";
    let steps=host.db.column(&format!("SELECT COUNT(*) FROM migrations WHERE id >= (SELECT id FROM migrations WHERE migration='{redirects}')"));
    host.artisan(
        &binary,
        &[
            "migrate:rollback",
            "--force",
            &format!("--step={}", steps[0]),
            &format!("--path=modules/forum/database/migrations/{redirects}.rs"),
        ],
    );
    assert_eq!(
        host.db.column(&format!(
            "SELECT COUNT(*) FROM migrations WHERE migration='{redirects}'"
        )),
        ["0"]
    );
    for _ in 0..2 {
        host.artisan(&binary, &["module:migrate", "Forum", "--force"]);
    }
    let spec: Value = serde_json::from_str(&host.artisan(&binary, &["admin:openapi"])).unwrap();
    let spec = &spec["paths"];
    assert!(
        spec["/forum-topics/{record}/actions/post"]
            .get("post")
            .is_some()
    );
    assert!(
        spec["/forum-moderation/{record}"]
            .as_object()
            .unwrap()
            .get("delete")
            .is_none()
    );
    assert!(spec["/forum-moderation/bulk/lock"].get("post").is_some());
    assert!(
        spec["/forum-boards"]["get"]["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["name"] == "related[moderator_ids]")
    );
    assert_eq!(
        spec["/forum-boards/options/moderator_ids"]["get"]["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == "filter")
            .unwrap()["required"],
        true
    );
    assert!(spec["/forum-boards"]["post"]["requestBody"]["content"]["application/json"]["schema"]["properties"].as_object().unwrap().get("moderator_ids").is_none());
    host.db
        .fixture_write(&site::ACCOUNT.replace("'Fixture'", "'Admin'"));
    for name in ["alice", "bob", "editor"] {
        host.db.fixture_write(&format!("INSERT INTO users(name,email,password) SELECT '{name}','{name}@example.test',password FROM users WHERE id=1"));
    }
    host.artisan(&binary, &["admin:user", "1"]);
    let bad = run(
        host.command(&binary)
            .env("FORUM_POSTS_PER_MINUTE", "-1")
            .args(["artisan", "route:list"]),
        60,
    );
    assert!(!bad.success());
    host.artisan(&binary, &["vendor:publish", "--tag=forum-config"]);
    let published = host.root.join("config/forum.rs");
    assert_eq!(
        std::fs::read(&published).unwrap(),
        std::fs::read(source().join("modules/forum/config/forum.rs")).unwrap()
    );
    let screens = || {
        http::Server::launch(
            host.command(&binary)
                .env("FORUM_POSTS_PER_MINUTE", "3")
                .env("FORUM_MAX_LINKS", "1")
                .env("FORUM_REVIEW_TERMS", "Promotion,广告测试"),
        )
    };
    let limited_a = screens();
    let limited_b = screens();
    let first = host.launch(&binary);
    let second = host.launch(&binary);
    let mut admin = Session::login(&first, "admin");
    grant(
        &mut admin,
        "Authors",
        "forum.topic",
        &["create", "view", "view_any", "delete", "update", "post"],
        &[4],
    );
    grant(
        &mut admin,
        "Moderators",
        "forum.moderation",
        &[
            "view_any", "view", "lock", "unlock", "move", "export", "pin", "feature", "merge",
            "recount", "approve", "reject",
        ],
        &[2, 3],
    );
    grant(
        &mut admin,
        "Reply access",
        "forum.reply",
        &[
            "view_any",
            "view",
            "hide",
            "show_reply",
            "approve",
            "reject",
        ],
        &[2, 3],
    );
    grant(
        &mut admin,
        "Report reviewers",
        "forum.report",
        &[
            "view_any",
            "view",
            "accept",
            "refer",
            "dismiss",
            "close_topic",
            "close_reply",
            "mute",
            "ban",
        ],
        &[2, 3, 4],
    );
    grant(
        &mut admin,
        "Authors media",
        "admin.media",
        &["view", "upload", "delete"],
        &[4],
    );
    grant(
        &mut admin,
        "Appeal reviewers",
        "forum.appeal",
        &["view_any", "view", "release", "uphold"],
        &[2, 3, 4],
    );
    grant(
        &mut admin,
        "Board reader",
        "forum.board",
        &["view_any"],
        &[3],
    );
    let mut alice = Session::login(&first, "alice");
    let mut bob = Session::login(&second, "bob");
    let mut writer = Session::login(&second, "editor");
    let mut board = |body| {
        admin.call("POST", BOARDS, body, 201)["id"]
            .as_u64()
            .unwrap()
    };
    let from = board(json!({"name":"Design","visibility":"public"}));
    let target = board(json!({"name":"UX","parent_id":from,"visibility":"members"}));
    let closed = board(json!({"name":"Archive","visibility":"closed"}));
    for (id, v, who, status) in [
        (from, 1, 1, 403),
        (from, 1, 9999, 404),
        (from, 1, 2, 200),
        (from, 2, 2, 409),
        (target, 1, 3, 200),
    ] {
        act(
            &mut admin,
            BOARDS,
            id,
            v,
            "assign",
            status,
            json!({"user_id":who}),
        );
    }
    assert!(
        admin.envelope("GET", &format!("{BOARDS}/{from}?blocks=1"), Null, 200)["blocks"]
            .to_string()
            .contains("#2")
    );
    alice.call("GET", BOARDS, Null, 403);
    act(
        &mut alice,
        BOARDS,
        target,
        2,
        "assign",
        403,
        json!({"user_id":2}),
    );
    let [x, y, z] = ["Theme", "Detail", "Draft"].map(|title| {
        writer.call(
            "POST",
            TOPICS,
            json!({"title":title,"kind":"discussion","content":"Discussion"}),
            201,
        )["id"]
            .as_u64()
            .unwrap()
    });
    for (id, board, status) in [
        (x, closed, 404),
        (x, from, 200),
        (y, target, 200),
        (x, from, 409),
    ] {
        act(
            &mut writer,
            TOPICS,
            id,
            1,
            "post",
            status,
            json!({"board_id":board}),
        );
    }
    let mut change = version(x, 2);
    change["title"] = json!("Bypass");
    writer.call("PATCH", &format!("{TOPICS}/{x}"), change, 409);
    writer.call("DELETE", &format!("{TOPICS}/{x}"), version(x, 2), 409);
    let bulk =
        |revision| json!({"ids":[x,y],"versions":{(x.to_string()):revision,(y.to_string()):2}});
    for (who, visible, hidden) in [(&mut alice, x, y), (&mut bob, y, x)] {
        let list = who.call("GET", DESK, Null, 200);
        assert_eq!(
            list.as_array()
                .unwrap()
                .iter()
                .map(|v| v["id"].clone())
                .collect::<Vec<_>>(),
            [visible]
        );
        for key in [hidden, z] {
            who.call("GET", &format!("{DESK}/{key}"), Null, 404);
        }
        act(who, DESK, hidden, 2, "lock", 404, json!({}));
        who.call("POST", "forum-moderation/bulk/lock", bulk(2), 404);
    }
    let states = "SELECT state FROM forum_topics ORDER BY id";
    assert_eq!(host.db.column(states), ["open", "open", "draft"]);
    let report = export::grid(&alice, DESK, "");
    assert!(report.contains("Theme") && !report.contains("Detail"));
    assert_eq!(
        alice.call(
            "GET",
            &format!("{DESK}?filter[board_id]={target}"),
            Null,
            200
        ),
        json!([])
    );
    assert!(
        run(
            Command::new("node")
                .current_dir(source())
                .arg("modules/forum/tests/moderation.mjs")
                .arg(format!("http://localhost:{}/admin", first.address.port()))
                .arg(x.to_string()),
            90
        )
        .success()
    );
    act(
        &mut alice,
        DESK,
        x,
        2,
        "move",
        404,
        json!({"board_id":target}),
    );
    let topic = Topic {
        first: &first,
        second: &second,
        id: x,
    };
    for id in [z, y] {
        Topic { id, ..topic }.guest(404);
    }
    let rid = replies(&topic, &host.db, &mut alice, &mut bob, &writer);
    act(
        &mut admin,
        BOARDS,
        target,
        2,
        "assign",
        200,
        json!({"user_id":2}),
    );
    act(
        &mut alice,
        DESK,
        x,
        3,
        "move",
        200,
        json!({"board_id":target}),
    );
    assert_eq!(
        bob.call("GET", &format!("{DESK}/{x}"), Null, 200)["state"],
        "locked"
    );
    act(
        &mut admin,
        BOARDS,
        target,
        3,
        "remove",
        200,
        json!({"user_id":2}),
    );
    act(&mut alice, DESK, x, 4, "unlock", 404, json!({}));
    assert_eq!(alice.call("GET", DESK, Null, 200), json!([]));
    topic.guest(404);
    assert_eq!(topic.post(&writer, &Null, 200).as_array().unwrap().len(), 3);
    act(&mut alice, REPLIES, rid, 3, "hide", 404, json!({}));
    act(&mut bob, REPLIES, rid, 3, "hide", 200, json!({}));
    assert_eq!(topic.post(&writer, &Null, 200).as_array().unwrap().len(), 2);
    act(&mut bob, DESK, x, 4, "unlock", 200, json!({}));
    bob.call("POST", "forum-moderation/bulk/lock", bulk(5), 200);
    assert_eq!(host.db.column(states), ["locked", "locked", "draft"]);
    assert_eq!(
        host.db
            .column("SELECT revision FROM forum_topics ORDER BY id"),
        ["6", "3", "1"]
    );
    admin.call(
        "DELETE",
        &format!("{BOARDS}/{target}"),
        version(target, 4),
        409,
    );
    if driver == "sqlite" {
        host.db.fixture_schema("CREATE TRIGGER reject_case BEFORE UPDATE OF decision ON forum_reports WHEN NEW.decision='Rollback' BEGIN SELECT RAISE(ABORT,'fixture failure'); END");
    }
    // 三种分页均插入恰好多一条的可见记录，另有关闭版、草稿和隐藏楼层。
    host.db
        .fixture_write("INSERT INTO forum_boards(id,name) VALUES (1000,'Members')");
    let boards = (1..=32)
        .map(|i| {
            format!(
                "({},1000,'Board {i}','{}')",
                1000 + i,
                if i == 1 { "closed" } else { "public" }
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    host.db.fixture_write(&format!(
        "INSERT INTO forum_boards(id,parent_id,name,visibility) VALUES {boards}"
    ));
    let topics = (1..=22)
        .map(|i| {
            format!(
                "({},1000,1,'Topic {i}','discussion','Text','{}')",
                1000 + i,
                if i == 22 { "draft" } else { "open" }
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    host.db.fixture_write(&format!(
        "INSERT INTO forum_topics(id,board_id,author_id,title,kind,content,state) VALUES {topics}"
    ));
    host.db
        .fixture_write("UPDATE forum_topics SET content='中文检索 & Rust' WHERE board_id=1000");
    host.db
        .fixture_write("UPDATE forum_topics SET content='中文检索 & Rust %_!' WHERE id=1001");
    let replies = (1..=32)
        .map(|i| {
            format!(
                "(1001,1,{i},'fixture-{i}','Floor {i}','2026-12-20T00:00:00Z','{}')",
                if i == 2 { "hidden" } else { "visible" }
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    host.db.fixture_write(&format!("INSERT INTO forum_replies(topic_id,author_id,floor,request_id,content,created_at,state) VALUES {replies}"));
    host.db.fixture_write(
        "UPDATE forum_replies SET content='隐藏线索' WHERE topic_id=1001 AND floor=2",
    );
    host.db.fixture_write(
        "UPDATE forum_replies SET content='可见线索' WHERE topic_id=1001 AND floor=3",
    );
    assert!(
        run(
            Command::new("node")
                .current_dir(source())
                .env("FORUM_TEST_DRIVER", driver)
                .env("FORUM_LIMIT_A", format!("http://{}", limited_a.address))
                .env("FORUM_LIMIT_B", format!("http://{}", limited_b.address))
                .arg("modules/forum/tests/directory.mjs")
                .arg(format!("http://{}", first.address))
                .arg(format!("http://{}", second.address)),
            100
        )
        .success()
    );
    assert_eq!(
        host.db
            .column("SELECT state FROM forum_reports ORDER BY id"),
        [
            "topic_locked",
            "reply_hidden",
            "dismissed",
            "dismissed",
            "sanctioned",
            "sanctioned"
        ]
    );
    assert_eq!(
        host.db
            .column("SELECT COUNT(*) FROM forum_topics WHERE state='merged'"),
        ["3"]
    );
    assert_eq!(
        host.db.column(
            "SELECT COUNT(*) FROM admin_media_references WHERE settings_group LIKE '@r:forum-%'"
        ),
        ["3"]
    );
    assert_eq!(
        host.db
            .column("SELECT state FROM forum_sanctions ORDER BY id"),
        ["released", "issued"]
    );
    // 只移动隔离夹具的截止时间，未运行调度器，下一次访问就应恢复。
    let blocked = host
        .db
        .column("SELECT id FROM forum_topics WHERE title='Restricted author'")[0]
        .parse::<u64>()
        .unwrap();
    let limited = Topic {
        first: &first,
        second: &second,
        id: blocked,
    };
    limited.post(
        &writer,
        &json!({"content":"Expired","request_id":"after-ban-expired"}),
        404,
    );
    host.db
        .fixture_write("UPDATE forum_sanctions SET expires_at=1 WHERE kind='ban'");
    limited.post(
        &writer,
        &json!({"content":"Expired","request_id":"after-ban-expired"}),
        201,
    );
    let appeal = "forum-appeals";
    let id = host
        .db
        .column("SELECT id FROM forum_sanctions WHERE kind='ban'")[0]
        .parse::<u64>()
        .unwrap();
    act(
        &mut alice,
        appeal,
        id,
        1,
        "release",
        409,
        json!({"reason":"Expired"}),
    );
    assert_eq!(host.db.column("SELECT notifiable_id FROM notifications WHERE type='forum.interaction' ORDER BY notifiable_id"),["1","1","3"]);
    assert_eq!(host.db.column("SELECT COUNT(*) FROM notifications WHERE type='forum.interaction' AND read_at IS NOT NULL"),["2"]);
    let migration = "2026_12_21_020016_create_forum_topic_marks";
    let steps=host.db.column(&format!("SELECT COUNT(*) FROM migrations WHERE id >= (SELECT id FROM migrations WHERE migration='{migration}')"));
    assert!(
        !run(
            host.command(&binary).args([
                "artisan",
                "migrate:rollback",
                "--force",
                &format!("--step={}", steps[0]),
                &format!("--path=modules/forum/database/migrations/{migration}.rs")
            ]),
            60
        )
        .success()
    );
    assert_eq!(
        host.db
            .column("SELECT COUNT(*) FROM forum_topic_marks WHERE user_id=4"),
        ["3"]
    );
    let migration = "2026_12_21_020015_create_forum_sanctions";
    let steps=host.db.column(&format!("SELECT COUNT(*) FROM migrations WHERE id >= (SELECT id FROM migrations WHERE migration='{migration}')"));
    assert!(
        !run(
            host.command(&binary).args([
                "artisan",
                "migrate:rollback",
                "--force",
                &format!("--step={}", steps[0]),
                &format!("--path=modules/forum/database/migrations/{migration}.rs")
            ]),
            60
        )
        .success()
    );
    assert_eq!(
        host.db.column("SELECT COUNT(*) FROM forum_sanctions"),
        ["2"]
    );
    review_queue::verify(&host, &binary, &mut admin, &mut alice, &mut writer);
    continuity::verify(&host, &binary, &first);
    let steps=host.db.column(&format!("SELECT COUNT(*) FROM migrations WHERE id >= (SELECT id FROM migrations WHERE migration='{review}')"));
    let rollback = run(
        host.command(&binary).args([
            "artisan",
            "migrate:rollback",
            "--force",
            &format!("--step={}", steps[0]),
            &format!("--path=modules/forum/database/migrations/{review}.rs"),
        ]),
        60,
    );
    assert!(!rollback.success());
    assert_eq!(
        host.db.column(&format!(
            "SELECT COUNT(*) FROM migrations WHERE migration='{review}'"
        )),
        ["1"]
    );
    assert_eq!(
        host.db
            .column("SELECT COUNT(*) FROM forum_boards WHERE review_required=true"),
        ["1"]
    );
    // 真实合并后不允许直接撤掉旧链接映射。确认失败没有改写账本。
    let steps=host.db.column(&format!("SELECT COUNT(*) FROM migrations WHERE id >= (SELECT id FROM migrations WHERE migration='{redirects}')"));
    let failed = run(
        host.command(&binary).args([
            "artisan",
            "migrate:rollback",
            "--force",
            &format!("--step={}", steps[0]),
            &format!("--path=modules/forum/database/migrations/{redirects}.rs"),
        ]),
        60,
    );
    assert!(!failed.success());
    assert_eq!(
        host.db.column(&format!(
            "SELECT COUNT(*) FROM migrations WHERE migration='{redirects}'"
        )),
        ["1"]
    );
    assert_eq!(
        host.db
            .column("SELECT COUNT(*) FROM forum_topics WHERE merged_into IS NOT NULL"),
        ["3"]
    );
    let highlights = "2026_12_21_020009_add_forum_topic_highlights";
    let steps=host.db.column(&format!("SELECT COUNT(*) FROM migrations WHERE id >= (SELECT id FROM migrations WHERE migration='{highlights}')"));
    host.artisan(
        &binary,
        &[
            "migrate:rollback",
            "--force",
            &format!("--step={}", steps[0]),
            &format!("--path=modules/forum/database/migrations/{highlights}.rs"),
        ],
    );
    assert_eq!(
        host.db.column(&format!(
            "SELECT COUNT(*) FROM migrations WHERE migration='{highlights}'"
        )),
        ["0"]
    );
    assert_eq!(
        host.db
            .column("SELECT title FROM forum_topics WHERE id=1001"),
        ["Topic 1"]
    );
    let report = "2026_12_21_020008_create_forum_reports";
    let depth=host.db.column(&format!("SELECT COUNT(*) FROM migrations WHERE id >= (SELECT id FROM migrations WHERE migration='{report}')"));
    assert!(
        !run(
            host.command(&binary).args([
                "artisan",
                "migrate:rollback",
                "--force",
                &format!("--step={}", depth[0]),
                &format!("--path=modules/forum/database/migrations/{report}.rs")
            ]),
            60
        )
        .success()
    );
    assert_eq!(
        host.db
            .column("SELECT COUNT(*) FROM forum_reports WHERE state='sanctioned'"),
        ["2"]
    );
    // 仅清理本例新增的两份隔离处分和关联举报，再复验原来四份举报的回滚。
    host.db
        .fixture_write("DELETE FROM forum_sanctions WHERE user_id=4");
    host.db
        .fixture_write("DELETE FROM forum_reports WHERE state='sanctioned'");
    assert_eq!(host.db.column("SELECT COUNT(*) FROM forum_reports"), ["4"]);
    let steps=host.db.column(&format!("SELECT COUNT(*) FROM migrations WHERE id >= (SELECT id FROM migrations WHERE migration='{report}')"));
    host.artisan(
        &binary,
        &[
            "migrate:rollback",
            "--force",
            &format!("--step={}", steps[0]),
            &format!("--path=modules/forum/database/migrations/{report}.rs"),
        ],
    );
    assert_eq!(
        host.db.column(&format!(
            "SELECT COUNT(*) FROM migrations WHERE migration='{report}'"
        )),
        ["0"]
    );
    // 回滚只涉及锁定列，旧版块必须保留，重装后未锁定。
    host.db
        .fixture_write("INSERT INTO forum_boards(id,name) VALUES (99000,'Existing')");
    let migration = "2026_12_21_020007_add_forum_board_lock";
    let steps=host.db.column(&format!("SELECT COUNT(*) FROM migrations WHERE id >= (SELECT id FROM migrations WHERE migration='{migration}')"));
    host.artisan(
        &binary,
        &[
            "migrate:rollback",
            "--force",
            &format!("--step={}", steps[0]),
            &format!("--path=modules/forum/database/migrations/{migration}.rs"),
        ],
    );
    assert_eq!(
        host.db.column(&format!(
            "SELECT COUNT(*) FROM migrations WHERE migration='{migration}'"
        )),
        ["0"]
    );
    assert_eq!(
        host.db
            .column("SELECT name FROM forum_boards WHERE id=99000"),
        ["Existing"]
    );
    for _ in 0..2 {
        host.artisan(&binary, &["module:migrate", "Forum", "--force"]);
    }
    assert_eq!(
        host.db
            .column("SELECT title FROM forum_topics WHERE id=1001 AND NOT pinned AND NOT featured"),
        ["Topic 1"]
    );
    assert_eq!(
        host.db
            .column("SELECT name FROM forum_boards WHERE NOT locked AND id=99000"),
        ["Existing"]
    );
    host.db
        .fixture_write("DELETE FROM forum_boards WHERE id=99000");
    println!("{driver} 双节点审核、分版撤权、并发楼层、导出及窄屏通过");
}
#[test]
fn sqlite() {
    verify("sqlite")
}
#[test]
fn mysql() {
    db::isolated("mysql", "mysql", || verify("mysql"))
}
#[test]
fn postgres() {
    db::isolated("postgres", "postgres", || verify("pgsql"))
}
