use super::{CHANGED, Node, ORIGINAL, Scratch, binary, child, db, http};
use hmac::{Hmac, KeyInit, Mac};
use serde_json::{Value, json};
use sha2::Sha256;
use std::{
    fs,
    io::ErrorKind,
    net::SocketAddr,
    thread,
    time::{Duration, Instant},
};
impl Node<'_> {
    fn probe(&self, n: u32) {
        assert_eq!(
            serde_json::from_str::<Value>(&self.artisan(&["drivers:pay"])).unwrap(),
            receipt(n)
        );
    }
}
fn receipt(count: u32) -> Value {
    json!({"payment":"merchant-original:order-1","orders":count,"notifications":count})
}
#[derive(Clone, Copy, Debug)]
enum Case {
    Invalid,
    Tampered,
    Rollback,
    WrongMerchant,
    Hold,
    Observe,
    Normal,
}
fn callback(addr: SocketAddr, case: Case) -> std::io::Result<http::Reply> {
    let merchant = if matches!(case, Case::WrongMerchant) {
        CHANGED
    } else {
        ORIGINAL
    };
    let mut payload = format!("{merchant}:order-1:fx-tx:150");
    let mut mac = Hmac::<Sha256>::new_from_slice(b"openrust-pay-fixture-hmac").unwrap();
    mac.update(payload.as_bytes());
    let signature = if matches!(case, Case::Invalid) {
        "0".repeat(64)
    } else {
        hex::encode(mac.finalize().into_bytes())
    };
    let mut headers = vec![
        ("Content-Type", "application/octet-stream"),
        ("X-Fixture-Auth", signature.as_str()),
    ];
    match case {
        Case::Hold => headers.push(("X-Fixture-Hold", "1")),
        Case::Observe => headers.push(("X-Fixture-Observe", "1")),
        Case::Rollback => headers.push(("X-Fixture-Rollback", "1")),
        Case::Tampered => payload.push('\n'),
        _ => {}
    }
    http::request(
        addr,
        "POST",
        "/api/drivers/pay",
        "application/json",
        headers,
        &payload,
        Duration::from_secs(18),
    )
}
fn rejects(n: &Node<'_>, case: Case, status: u16) {
    let r = callback(n.addr, case).unwrap();
    assert_eq!(r.status(), status, "{case:?}: {}", r.body);
}
fn accepted(n: &Node<'_>, case: Case, outcome: &str) {
    let r = callback(n.addr, case).unwrap();
    assert_eq!(r.status(), 202, "{case:?}: {}", r.body);
    assert_eq!(r.header("X-Fixture-Outcome"), Some(outcome));
    assert_eq!(r.header("Content-Type"), Some("text/plain"));
    assert_eq!(r.body, "accepted by fixture");
}
fn wait(seconds: u64, mut ready: impl FnMut() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(
            start.elapsed() < Duration::from_secs(seconds),
            "等待事务同步超时"
        );
        thread::sleep(Duration::from_millis(20));
    }
}
fn concurrent(a: &Node<'_>, b: &Node<'_>) {
    let entered = a.dir.join("entered");
    let _second = b.serve();
    thread::scope(|scope| {
        let mut first = a.serve();
        let crashed = scope.spawn(|| callback(a.addr, Case::Hold));
        wait(5, || entered.is_file());
        b.probe(0);
        first.child.kill().unwrap();
        assert!(!child::wait(&mut first.child, 5).success());
        wait(5, || crashed.is_finished());
        let error = crashed
            .join()
            .unwrap()
            .err()
            .expect("强杀的接收进程不应返回 HTTP 响应");
        assert!(
            matches!(
                error.kind(),
                ErrorKind::ConnectionReset | ErrorKind::UnexpectedEof
            ),
            "{error}"
        );
    });
    b.probe(0);
    fs::remove_file(&entered).unwrap();
    let _first = a.serve();
    thread::scope(|scope| {
        let primary = scope.spawn(|| accepted(a, Case::Hold, "processed"));
        wait(5, || entered.is_file());
        let duplicate = scope.spawn(|| accepted(b, Case::Observe, "duplicate"));
        let verdict = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            wait(5, || b.dir.join("verified").is_file());
            thread::sleep(Duration::from_millis(200));
            assert!(!duplicate.is_finished(), "重复回调在原事务提交前已返回");
            b.probe(0);
        }));
        fs::File::create_new(a.dir.join("release")).unwrap();
        if let Err(e) = verdict {
            std::panic::resume_unwind(e)
        }
        wait(10, || primary.is_finished() && duplicate.is_finished());
        primary.join().unwrap();
        duplicate.join().unwrap();
    });
    rejects(b, Case::WrongMerchant, 400);
}

fn exercise(driver: &'static str) {
    let binary = binary();
    let tmp = Scratch::new("pay");
    let database = db::Database::new(driver, tmp.path());
    let mut a = Node::new(&binary, &database, tmp.path().join("first"));
    let mut b = Node::new(&binary, &database, tmp.path().join("second"));
    a.artisan(&["migrate", "--force"]);
    {
        let _first = a.serve();
        rejects(&a, Case::Invalid, 400);
        rejects(&a, Case::Tampered, 400);
        rejects(&a, Case::Rollback, 500);
        b.probe(0);
    }
    a.freeze();
    b.freeze();
    b.probe(0);
    if driver == "sqlite" {
        let _first = a.serve();
        rejects(&a, Case::WrongMerchant, 400);
        accepted(&a, Case::Normal, "processed");
        accepted(&a, Case::Normal, "duplicate");
    } else {
        concurrent(&a, &b)
    }
    b.probe(1);
    let output = b.dir.join("worker.json");
    a.artisan(&["drivers:pay", "--queue-output", output.to_str().unwrap()]);
    assert!(!output.exists());
    b.artisan(&["queue:work", "database", "--queue=pay-probe", "--once"]);
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(output).unwrap()).unwrap(),
        receipt(1)
    );
}

#[test]
fn sqlite() {
    exercise("sqlite")
}
#[test]
fn mysql() {
    db::isolated("pay::mysql", "mysql", || exercise("mysql"))
}
#[test]
fn postgres() {
    db::isolated("pay::postgres", "postgres", || exercise("pgsql"))
}
