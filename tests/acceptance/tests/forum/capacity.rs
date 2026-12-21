//! 同一热点主题经两个应用同时写入。测量窗口仅包含回复 HTTP 请求。
use super::{BOARDS, Host, Session, TOPICS, Topic, act};
use serde_json::{Value::Null, json};
use std::{collections::BTreeSet, sync::Barrier, thread, time::Instant};

pub(super) fn verify(
    host: &Host,
    binary: &std::path::Path,
    admin: &mut Session,
    writer: &mut Session,
    board: u64,
) {
    let id = writer.call(
        "POST",
        TOPICS,
        json!({"title":"Hot topic","kind":"discussion","content":"Capacity probe"}),
        201,
    )["id"]
        .as_u64()
        .unwrap();
    act(
        writer,
        TOPICS,
        id,
        1,
        "post",
        200,
        json!({"board_id":board}),
    );
    // 独立站点的两个节点共用原库与同一个新文件缓存目录，完整保留每分钟十次的登录限制。
    let site = acceptance::Scratch::new("forum-hot");
    let node = || {
        super::http::Server::launch(
            host.command(binary)
                .current_dir(site.path())
                .env("APP_BASE_PATH", site.path()),
        )
    };
    let first = node();
    let second = node();
    let topic = Topic {
        first: &first,
        second: &second,
        id,
    };
    assert_eq!(topic.guest(200), json!([]));
    const CLIENTS: usize = 8;
    const COUNT: usize = 32;
    let clients:Vec<_>=(0..CLIENTS).map(|i|{
        let name=format!("capacity{i}");
        host.db.fixture_write(&format!("INSERT INTO users(name,email,password) SELECT '{name}','{name}@example.test',password FROM users WHERE id=1"));
        let id=&host.db.column(&format!("SELECT id FROM users WHERE name='{name}'"))[0];
        host.artisan(binary,&["admin:user",id]);
        Session::login(if i%2==0{topic.first}else{topic.second},&name)
    }).collect();
    let barrier = Barrier::new(CLIENTS);
    let request = |i: usize| json!({"content":format!("Post {i}"),"request_id":format!("capacity-request-{i:02}")});
    let mut times = Vec::new();
    let mut floors = BTreeSet::new();
    let start = Instant::now();
    for base in (0..COUNT).step_by(CLIENTS) {
        thread::scope(|scope| {
            let mut joins = Vec::new();
            for (i, client) in clients.iter().enumerate() {
                let input = request(base + i);
                let (barrier, topic) = (&barrier, &topic);
                joins.push(scope.spawn(move || {
                    barrier.wait();
                    let begin = Instant::now();
                    let result = topic.post(client, &input, 201);
                    (begin.elapsed(), result["floor"].as_u64().unwrap())
                }));
            }
            for job in joins {
                let (elapsed, floor) = job.join().unwrap();
                times.push(elapsed);
                assert!(floors.insert(floor));
            }
        });
    }
    let elapsed = start.elapsed();
    times.sort_unstable();
    assert_eq!(floors, (1..=COUNT as u64).collect());
    println!(
        "Hot {} 2 nodes, {CLIENTS} sessions, {COUNT} writes, {:.2} req/s, p95 {:?}, max {:?}",
        host.db.driver,
        COUNT as f64 / elapsed.as_secs_f64(),
        times[(COUNT * 95).div_ceil(100) - 1],
        times.last().unwrap()
    );
    let read = |node| topic.replies(None, node, &Null, "", false, &[200]).1;
    for node in [topic.first, topic.second] {
        let rows = read(node);
        assert_eq!(rows.as_array().unwrap().len(), 30);
        let tail = topic
            .replies(None, node, &Null, "?after=30", false, &[200])
            .1;
        let page = rows
            .as_array()
            .unwrap()
            .iter()
            .chain(tail.as_array().unwrap());
        let mut bodies = BTreeSet::new();
        for (index, row) in page.enumerate() {
            assert_eq!(row["floor"], index + 1);
            assert!(bodies.insert(row["content"].as_str().unwrap().to_string()));
        }
        assert_eq!(bodies, (0..COUNT).map(|n| format!("Post {n}")).collect());
    }
    topic.replies(
        Some(&clients[0]),
        topic.second,
        &request(0),
        "",
        true,
        &[200],
    );
    assert_eq!(
        host.db.column(&format!(
            "SELECT reply_count FROM forum_topics WHERE id={id}"
        )),
        ["32"]
    );
    assert_eq!(
        host.db.column(&format!(
            "SELECT COUNT(*) FROM forum_replies WHERE topic_id={id}"
        )),
        ["32"]
    );
    let path = format!("{BOARDS}/{board}");
    let change = |admin: &mut Session, visibility: &str| {
        let rev = admin.call("GET", &path, Null, 200)["revision"]
            .as_u64()
            .unwrap();
        admin.call(
            "PATCH",
            &path,
            json!({"visibility":visibility,"versions":{(board.to_string()):rev}}),
            200,
        );
    };
    change(admin, "members");
    for node in [topic.first, topic.second] {
        topic.replies(None, node, &Null, "", false, &[404]);
        topic.replies(Some(&clients[0]), node, &Null, "", true, &[200]);
    }
    change(admin, "public");
    assert_eq!(read(topic.first), read(topic.second));
    println!(
        "{} hot topic, cursor, duplicate and two-node visibility revocation PASS",
        host.db.driver
    );
}
