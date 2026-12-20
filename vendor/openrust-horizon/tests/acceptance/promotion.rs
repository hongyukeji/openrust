//! 使用两个隔离 Redis 和可切换的 TCP 代理，重现主节点丢失与接管。
#[path = "../../../../tests/support/backend_gate.rs"]
mod proxy;
use self::proxy::Endpoint;
use super::app::{App, Process, capture, until, wait_status};
use redis::Connection;
use serde_json::{Value, json};
use std::{fs, net::SocketAddr, process::Command, thread, time::Duration};
use uuid::Uuid;

fn docker(args: &[&str]) -> String {
    let mut cmd = Command::new("docker");
    cmd.args(args);
    capture(cmd, &[0], 25).trim().to_owned()
}

struct Replication {
    name: String,
    primary: String,
    replica: String,
    password: String,
}

impl Replication {
    fn new() -> Self {
        let name = format!("openrust-horizon-promotion-{}", Uuid::new_v4().simple());
        let mut bytes = [0u8; 24];
        getrandom::fill(&mut bytes).unwrap();
        let password: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let image = docker(&["image", "inspect", "redis:8", "--format", "{{.Id}}"]);
        let label = format!(
            "org.openrust.acceptance.run={}",
            name.rsplit('-').next().unwrap()
        );
        docker(&["network", "create", "--label", &label, &name]);
        let pair = Self {
            primary: format!("{name}-primary"),
            replica: format!("{name}-replica"),
            password,
            name,
        };
        for (node, alias) in [
            (&pair.primary, "fixture-primary"),
            (&pair.replica, "fixture-replica"),
        ] {
            let mut cmd = Command::new("docker");
            cmd.args([
                "run",
                "--detach",
                "--name",
                node,
                "--network",
                &pair.name,
                "--network-alias",
                alias,
                "--publish",
                "127.0.0.1::6379",
                "--tmpfs",
                "/data:rw,size=64m",
                "--label",
                &label,
                &image,
                "redis-server",
                "--save",
                "",
                "--appendonly",
                "no",
                "--requirepass",
                &pair.password,
                "--masterauth",
                &pair.password,
            ]);
            // 出错也不打印含凭据的命令行。
            assert!(
                wait_status(&mut cmd.spawn().unwrap(), 25).success(),
                "启动 Redis 节点失败"
            );
        }
        pair
    }
    fn address(&self, node: &str) -> SocketAddr {
        let addr = docker(&["port", node, "6379/tcp"])
            .parse::<SocketAddr>()
            .unwrap();
        assert_eq!(addr.ip(), std::net::Ipv4Addr::LOCALHOST);
        addr
    }
    fn url(&self, addr: SocketAddr) -> String {
        format!("redis://:{}@{addr}/0", self.password)
    }
    fn connect(&self, addr: SocketAddr) -> Connection {
        let client = redis::Client::open(self.url(addr)).unwrap();
        let conn = until(100, 25, || {
            client
                .get_connection_with_timeout(Duration::from_secs(1))
                .ok()
        });
        conn.set_read_timeout(Some(Duration::from_secs(25)))
            .unwrap();
        conn.set_write_timeout(Some(Duration::from_secs(25)))
            .unwrap();
        conn
    }
}
impl Drop for Replication {
    fn drop(&mut self) {
        let mut removed = true;
        for args in [
            vec!["rm", "-f", &self.replica],
            vec!["rm", "-f", &self.primary],
            vec!["network", "rm", &self.name],
        ] {
            removed &= Command::new("docker")
                .args(args)
                .status()
                .is_ok_and(|s| s.success());
        }
        if !removed {
            eprintln!("请检查专用 Redis 验收网络及节点 {}", self.name);
            assert!(thread::panicking(), "清理 Redis 验收网络失败");
        }
    }
}

#[cfg(unix)]
struct Watch(rustix::process::Pid);
#[cfg(unix)]
impl Watch {
    fn new(pid: u32) -> Self {
        Self(rustix::process::Pid::from_raw(pid.try_into().unwrap()).unwrap())
    }
    fn gone(&self) -> bool {
        rustix::process::test_kill_process(self.0) == Err(rustix::io::Errno::SRCH)
    }
}
#[cfg(windows)]
mod windows {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> RawHandle;
        fn WaitForSingleObject(handle: RawHandle, ms: u32) -> u32;
    }
    pub(super) struct Watch(OwnedHandle);
    impl Watch {
        pub(super) fn new(pid: u32) -> Self {
            // 仅请求 SYNCHRONIZE 权限，成功后只由 OwnedHandle 关闭一次。
            let handle = unsafe { OpenProcess(0x00100000, 0, pid) };
            assert!(!handle.is_null());
            Self(unsafe { OwnedHandle::from_raw_handle(handle) })
        }
        pub(super) fn gone(&self) -> bool {
            // 句柄在查询期间保持有效。零超时仅轮询退出状态。
            unsafe { WaitForSingleObject(self.0.as_raw_handle(), 0) == 0 }
        }
    }
}
#[cfg(windows)]
use windows::Watch;

#[derive(Clone, Copy, PartialEq)]
enum Scenario {
    Short,
    Missing,
    Replaced,
    Prolonged,
}

#[test]
fn short() {
    exercise(Scenario::Short)
}
#[test]
fn missing_owner() {
    exercise(Scenario::Missing)
}
#[test]
fn replacement_owner() {
    exercise(Scenario::Replaced)
}
#[test]
fn prolonged() {
    exercise(Scenario::Prolonged)
}

fn query(c: &mut Connection, args: &[&str]) -> String {
    redis::cmd(args[0])
        .arg(&args[1..])
        .query::<Option<String>>(c)
        .unwrap()
        .unwrap_or_default()
}

fn exercise(scenario: Scenario) {
    let pair = Replication::new();
    let primary = pair.address(&pair.primary);
    let replica = pair.address(&pair.replica);
    let mut first = pair.connect(primary);
    let mut second = pair.connect(replica);
    assert_eq!(
        query(&mut second, &["REPLICAOF", "fixture-primary", "6379"]),
        "OK"
    );
    until(100, 25, || {
        query(&mut second, &["INFO", "replication"])
            .contains("master_link_status:up")
            .then_some(())
    });
    assert!(query(&mut first, &["INFO", "server"]).contains("redis_version:8."));
    let proxy = Endpoint::new(primary);
    let mut app = App::new();
    let ready = format!(
        "{}:queues:default",
        app.root().file_name().unwrap().to_str().unwrap()
    );
    app.var("HORIZON_PREFIX", "horizon-promotion:");
    app.var("HORIZON_PROBE_MASTER_BASENAME", "Promotion");
    app.var("HORIZON_REQUIRE_REDIS", "1");
    app.var("HORIZON_PROBE_BLOCK_FOR", "5");
    app.var("HORIZON_PROBE_MEMORY_LIMIT", "256");
    app.var(
        "HORIZON_PROBE_FAST_TERMINATION",
        if scenario == Scenario::Prolonged {
            "1"
        } else {
            "0"
        },
    );
    app.var("HORIZON_TEST_REDIS_URL", pair.url(proxy.address));
    app.prepare();
    let mut cmd = app.artisan(&["horizon"]);
    let output = fs::File::create_new(app.root().join("master.log")).unwrap();
    cmd.stdout(output.try_clone().unwrap()).stderr(output);
    let mut master = Process::start(cmd);
    let pid = master.0.id();
    let live = |master: &mut Process| {
        until(100, 25, || {
            assert!(
                master.0.try_wait().unwrap().is_none(),
                "Master 提前退出 {}",
                app.read("master.log").replace(&pair.password, "[redacted]")
            );
            app.status(&[0, 1, 2])
                .into_iter()
                .find(|r| r["pid"] == pid && !r["workers"].as_array().unwrap().is_empty())
        })
    };
    let previous = live(&mut master);
    let workers = previous["workers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| Watch::new(w["pid"].as_u64().unwrap().try_into().unwrap()))
        .collect::<Vec<_>>();
    let exited = || until(100, 25, || workers.iter().all(Watch::gone).then_some(()));
    let dispatch = |addr| {
        let mut cmd = app.command(&[]);
        cmd.env(
            "HORIZON_PROBE_DISPATCH",
            json!({"record_start":true}).to_string(),
        )
        .env("HORIZON_PROBE_DISPATCH_UUID", "1")
        .env("HORIZON_TEST_REDIS_URL", pair.url(addr));
        let id = capture(cmd, &[0], 12).trim().to_owned();
        assert!(!id.is_empty());
        id
    };
    let completed = |job: &str| {
        app.read("completed.log")
            .lines()
            .filter(|line| *line == job)
            .count()
            == 1
    };
    let pending = |node: &mut Connection, job: &str| {
        let data: Value = serde_json::from_str(&query(node, &["LINDEX", &ready, "0"])).unwrap();
        let inner: Value = serde_json::from_str(data["payload"].as_str().unwrap()).unwrap();
        assert_eq!(inner["uuid"], job);
        assert_eq!(data["attempts"], 0);
        assert_eq!(query(node, &["ZCARD", &format!("{ready}:reserved")]), "0");
        assert!(!app.read("started.log").lines().any(|line| line == job));
    };
    let initial = dispatch(proxy.address);
    until(100, 25, || completed(&initial).then_some(()));
    let fence = format!("promotion-fence:{}", pair.name);
    let replies: (String, u64) = redis::pipe()
        .cmd("SET")
        .arg(&fence)
        .arg("ready")
        .cmd("WAIT")
        .arg(1)
        .arg(6000)
        .query(&mut first)
        .unwrap();
    assert_eq!(replies, ("OK".to_owned(), 1));
    assert_eq!(query(&mut second, &["GET", &fence]), "ready");
    use redis::Commands;
    let keys = second
        .scan_match::<_, String>("*master-owner:*")
        .unwrap()
        .collect::<redis::RedisResult<Vec<_>>>()
        .unwrap();
    assert_eq!(keys.len(), 1);
    let owner = &keys[0];
    let token = query(&mut first, &["GET", owner]);
    assert!(!token.is_empty());
    assert_eq!(query(&mut second, &["GET", owner]), token);
    proxy.change(None);
    if scenario == Scenario::Prolonged {
        let job = dispatch(primary);
        assert_ne!(wait_status(&mut master.0, 25).code(), Some(0));
        exited();
        pending(&mut first, &job);
        proxy.change(Some(primary));
        app.run(&["queue:work", "redis", "--once", "--force"]);
        assert!(completed(&job));
        return;
    }
    assert_eq!(query(&mut second, &["REPLICAOF", "NO", "ONE"]), "OK");
    let mut replacement = String::new();
    match scenario {
        Scenario::Missing => assert_eq!(query(&mut second, &["DEL", owner]), "1"),
        Scenario::Replaced => {
            replacement = Uuid::new_v4().to_string();
            assert_eq!(
                query(&mut second, &["SET", owner, &replacement, "EX", "30"]),
                "OK"
            );
        }
        _ => {}
    }
    let job = dispatch(replica);
    thread::sleep(Duration::from_secs(3));
    master.alive();
    pending(&mut second, &job);
    docker(&["stop", "--time", "1", &pair.primary]);
    proxy.change(Some(replica));
    let role: redis::Value = redis::cmd("ROLE").query(&mut second).unwrap();
    let redis::Value::Array(role) = role else {
        panic!("缺少主节点角色")
    };
    assert_eq!(role[0], redis::Value::BulkString(b"master".to_vec()));
    if scenario != Scenario::Short {
        assert_ne!(wait_status(&mut master.0, 15).code(), Some(0));
        exited();
        pending(&mut second, &job);
        assert_eq!(query(&mut second, &["GET", owner]), replacement);
        app.run(&["queue:work", "redis", "--once", "--force"]);
        assert!(completed(&job));
        return;
    }
    assert_eq!(live(&mut master)["name"], previous["name"]);
    until(100, 25, || completed(&job).then_some(()));
    assert!(completed(&initial));
    app.run(&["horizon:terminate"]);
    master.finish(15, 0);
    assert!(app.status(&[0, 1, 2]).is_empty());
}
