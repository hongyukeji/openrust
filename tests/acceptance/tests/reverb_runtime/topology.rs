use super::*;
fn observe(port: u16, disconnected: bool) {
    let until = Instant::now() + Duration::from_secs(12);
    loop {
        let reply = request(port, "", "/apps/42/connections", None, None);
        match reply.status() {
            503 => {
                if disconnected {
                    return;
                }
            }
            200 => {
                let counts = ok(reply);
                if !disconnected && counts == json!({"connections":3}) {
                    return;
                }
            }
            code => panic!("连接计数请求意外返回 {code}"),
        }
        assert!(Instant::now() < until, "Redis 订阅状态与分区预期不符");
        thread::sleep(Duration::from_millis(200));
    }
}
pub(super) fn partition(binary: &Path, addr: SocketAddr) {
    let gate = backend::Endpoint::new(addr);
    let channel = uuid::Uuid::new_v4().to_string();
    let nodes = [gate.address, addr].map(|address| {
        let mut n = Node::scaled(binary, &channel, address);
        n.env.extend([
            ("REVERB_SCALING_ENABLED", "true".into()),
            ("REDIS_TIMEOUT", "2".into()),
        ]);
        n
    });
    let servers = nodes.each_ref().map(Node::standalone);
    let [a, b] = nodes.each_ref().map(|n| n.port);
    let mut first = Peer::open(a, "probe");
    let mut second = Peer::open(b, "probe");
    let mut other = Peer::open(b, "probe");
    let user = first.login("007");
    second.login("007");
    other.login("009");
    let send = |port, event: &str| {
        request(
            port,
            "",
            "/apps/42/events",
            Some(json!({"channel":user,"name":event,"data":"{\"source\":\"fixture\"}"})),
            None,
        )
    };
    let deliver = |port, event: &str, peers: &mut [&mut Peer]| {
        assert_eq!(ok(send(port, event)), json!({}));
        for peer in peers {
            assert_eq!(peer.event(event), json!({"source":"fixture"}));
        }
    };
    deliver(a, "before-partition", &mut [&mut first, &mut second]);
    first.quiet();
    second.quiet();
    other.quiet();
    gate.change(None);
    observe(a, true);
    assert_eq!(send(a, "isolated-publish").status(), 503);
    deliver(b, "during-partition", &mut [&mut second]);
    first.quiet();
    second.quiet();
    other.quiet();
    gate.change(Some(addr));
    observe(a, false);
    first.quiet();
    second.quiet();
    other.quiet();
    deliver(a, "after-recovery", &mut [&mut first, &mut second]);
    first.quiet();
    second.quiet();
    other.quiet();
    let old = first.id.clone();
    first.close();
    let mut fresh = Peer::open(a, "probe");
    assert_ne!(fresh.id, old);
    fresh.signin_as(&old, "007");
    assert_eq!(fresh.event("pusher:error")["code"], 4009);
    fresh.login("007");
    deliver(b, "after-sign-in", &mut [&mut fresh, &mut second]);
    fresh.quiet();
    second.quiet();
    other.quiet();
    fresh.close();
    second.close();
    other.close();
    for s in servers {
        s.stop(8);
    }
}
const ROOM: &str = "presence-room";
const PRIVATE: &str = "private-room";
fn members(peer: &mut Peer, user: &str, expected: &[&str]) -> Value {
    let data = peer.subscribe(ROOM, Some(user));
    let presence = &data["presence"];
    assert_eq!(presence["ids"], json!(expected));
    assert_eq!(presence["count"], expected.len());
    presence.clone()
}
fn added(peer: &mut Peer, user: &str) {
    assert_eq!(peer.event("pusher_internal:member_added")["user_id"], user);
}
fn removed(peer: &mut Peer, user: &str) {
    assert_eq!(
        peer.event("pusher_internal:member_removed")["user_id"],
        user
    );
}

pub(super) fn presence_redis_timeout(a: u16, b: u16, redis: &service::Service) {
    const CHANNEL: &str = "presence-redis-timeout";
    let mut member = Peer::open(a, "probe");
    let users = || {
        request(
            b,
            "",
            &format!("/apps/42/channels/{CHANNEL}/users"),
            None,
            None,
        )
    };

    assert_eq!(redis.cli("6379", &["CLIENT", "PAUSE", "1200", "ALL"]), "OK");
    member.subscribe_request(CHANNEL, Some("member"));
    member.quiet();
    assert_eq!(
        member.event("pusher_internal:subscription_succeeded")["presence"]["ids"],
        json!(["member"])
    );
    assert_eq!(ok(users()), json!({"users":[{"id":"member"}]}));

    member.send(json!({"event":"pusher:unsubscribe","data":{"channel":CHANNEL}}));
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let reply = users();
        if reply.status() == 404 {
            assert_eq!(reply.body, "{}");
            break;
        }
        assert_eq!(reply.status(), 200, "{}", reply.body);
        assert!(Instant::now() < deadline, "退订后成员仍存在");
        thread::sleep(Duration::from_millis(30));
    }

    assert_eq!(redis.cli("6379", &["CLIENT", "PAUSE", "2600", "ALL"]), "OK");
    member.subscribe_request(CHANNEL, Some("timed-out"));
    assert_eq!(member.event("pusher:error")["code"], 4200);
    assert_eq!(redis.cli("6379", &["PING"]), "PONG");
    let absent = users();
    assert_eq!(absent.status(), 404);
    assert_eq!(absent.body, "{}");
    assert_eq!(
        member.subscribe(CHANNEL, Some("recovered"))["presence"]["ids"],
        json!(["recovered"])
    );
    assert_eq!(ok(users()), json!({"users":[{"id":"recovered"}]}));
    member.close();
}
pub(super) fn cluster(binary: &Path, db: &db::Database, restart: bool) {
    // Docker Desktop 可能在 restart 时重新分配动态映射。保持本次回环端口不变。
    let port = port();
    let redis = service::Service::mirrored("redis:8", &[port], &["--port", &port.to_string()]);
    cache::wait_redis8(&redis, port, 30);
    let address = redis.address(port);
    let channel = uuid::Uuid::new_v4().to_string();
    let nodes = [0, 1, 2].map(|i| {
        let mut n = Node::scaled(binary, &channel, address);
        n.env.extend([
            ("REVERB_MODE", "embedded".into()),
            ("APP_DISABLED_RUNNERS", "queue,schedule".into()),
            ("REVERB_SCALING_ENABLED", "true".into()),
            ("REDIS_TIMEOUT", "2".into()),
            ("DB_CONNECTION", db.driver.into()),
            ("DB_URL", std::env::var("TEST_MYSQL_URL").unwrap()),
        ]);
        if i == 2 {
            n.env.extend([
                ("REVERB_APP_KEY", "other".into()),
                ("REVERB_APP_ID", "43".into()),
            ]);
        }
        n
    });
    nodes[0].command(&["migrate", "--force"]);
    assert!(
        nodes[1]
            .command(&["migrate:status"])
            .contains("create_users_table")
    );
    let [first_node, second_node, third_node] = nodes.each_ref().map(Node::embedded);
    let [a, b, c] = nodes.each_ref().map(|n| n.port);
    let mut first = Peer::open(a, "probe");
    let mut duplicate = Peer::open(b, "probe");
    let mut second = Peer::open(b, "probe");
    let mut outsider = Peer::open(a, "probe");
    let mut other = Peer::open(c, "other");
    let p = members(&mut first, "alice", &["alice"]);
    assert_eq!(p["hash"]["alice"]["nested"], json!([]));
    assert_eq!(p["hash"]["alice"]["serial"], 9007199254740993_u64);
    members(&mut duplicate, "alice", &["alice"]);
    first.quiet();
    members(&mut second, "bob", &["alice", "bob"]);
    added(&mut first, "bob");
    added(&mut duplicate, "bob");
    members(&mut other, "eve", &["eve"]);
    first.quiet();
    duplicate.quiet();
    second.quiet();
    for peer in [&mut first, &mut second, &mut other] {
        peer.subscribe(PRIVATE, None);
    }
    outsider.subscribe("private-other-room", None);
    outsider.send(
        json!({"event":"pusher:subscribe","data":{"channel":PRIVATE,"auth":"probe:invalid"}}),
    );
    assert_eq!(outsider.event("pusher:error")["code"], 4009);
    outsider.client(PRIVATE, "client-denied");
    assert_eq!(outsider.event("pusher:error")["code"], 4009);
    first.client(PRIVATE, "client-private");
    let (msg, payload) = second.frame("client-private");
    assert!(msg.get("user_id").is_none());
    assert_eq!(payload["message"], "client-private");
    for peer in [
        &mut first,
        &mut second,
        &mut duplicate,
        &mut outsider,
        &mut other,
    ] {
        peer.quiet();
    }
    first.client(ROOM, "client-presence");
    for peer in [&mut duplicate, &mut second] {
        let (msg, payload) = peer.frame("client-presence");
        assert_eq!(msg["user_id"], "alice");
        assert_eq!(payload["message"], "client-presence");
    }
    for peer in [
        &mut first,
        &mut second,
        &mut duplicate,
        &mut outsider,
        &mut other,
    ] {
        peer.quiet();
    }
    duplicate.close();
    first.quiet();
    second.quiet();
    first.close();
    removed(&mut second, "alice");
    let mut reconnected = Peer::open(a, "probe");
    assert_eq!(
        reconnected.subscribe(ROOM, Some("alice"))["presence"]["count"],
        2
    );
    added(&mut second, "alice");
    first_node.kill();
    second.timeout(16);
    removed(&mut second, "alice");
    second.timeout(3);
    let restarted = nodes[0].embedded();
    let mut fresh = Peer::open(a, "probe");
    members(&mut fresh, "carol", &["bob", "carol"]);
    added(&mut second, "carol");
    second.quiet();
    other.quiet();
    if restart {
        let mut cmd = std::process::Command::new("docker");
        cmd.args(["restart", redis.id()]);
        assert!(acceptance::run(&mut cmd, 15).success());
        assert_eq!(redis.address(port), address);
        thread::scope(|s| {
            for peer in [&mut fresh, &mut second, &mut other] {
                s.spawn(|| peer.closed(10));
            }
        });
        let until = Instant::now() + Duration::from_secs(16);
        let mut recovered = loop {
            assert!(Instant::now() < until, "Redis 订阅没有恢复到干净的成员表");
            let mut peer = Peer::open(a, "probe");
            peer.subscribe_request(ROOM, Some("recovered"));
            if let Some(data) = peer.try_subscription() {
                let ids = data["presence"]["ids"].as_array().unwrap();
                assert!(ids.iter().any(|id| id == "recovered"));
                if ids.len() == 1 {
                    break peer;
                }
            }
            peer.close();
            thread::sleep(Duration::from_millis(250));
        };
        let mut remaining = Peer::open(b, "probe");
        assert_eq!(
            remaining.subscribe(ROOM, Some("dana"))["presence"]["count"],
            2
        );
        added(&mut recovered, "dana");
        restarted.stop(5);
        removed(&mut remaining, "recovered");
        remaining.quiet();
    } else {
        restarted.stop(5);
        removed(&mut second, "carol");
        second.quiet();
    }
    second_node.stop(8);
    third_node.stop(8);
}
