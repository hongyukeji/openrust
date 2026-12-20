//! 让同一应用进程经同一地址切换数据库主节点，复验会话和迁移。
#[path = "../../support/cargo_artifacts.rs"]
mod artifacts;
#[path = "../../support/backend_gate.rs"]
mod gate;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "../../support/docker_service.rs"]
pub mod service;

use acceptance::{Scratch, run};
use service::{Network, Service};
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::OnceLock,
    thread,
    time::{Duration, Instant},
};

fn binary() -> &'static std::path::Path {
    static APP: OnceLock<PathBuf> = OnceLock::new();
    APP.get_or_init(|| {
        artifacts::binary(
            &artifacts::build(&["build", "--offline", "--bin", "main"]),
            "main",
        )
    })
}
fn password() -> String {
    let mut bytes = [0u8; 24];
    getrandom::fill(&mut bytes).unwrap();
    use std::fmt::Write as _;
    bytes.iter().fold(String::with_capacity(48), |mut s, b| {
        write!(s, "{b:02x}").unwrap();
        s
    })
}
#[derive(Clone, Copy)]
enum Backend {
    Postgres,
    MySql,
}
use Backend::{MySql, Postgres};
struct Node {
    db: Service,
    backend: Backend,
}
impl Node {
    fn address(&self) -> std::net::SocketAddr {
        self.db.address(match self.backend {
            Postgres => 5432,
            MySql => 3306,
        })
    }
    fn query(&self, statement: &str, ready: bool) -> Option<String> {
        // 不在进程参数或日志中展开数据库及复制口令。
        let script = match self.backend {
            Postgres => {
                r#"PGPASSWORD="$POSTGRES_PASSWORD" psql -h 127.0.0.1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -v ON_ERROR_STOP=1 -Atc "$PROBE_SQL""#
            }
            MySql => {
                r#"MYSQL_PWD="$MYSQL_ROOT_PASSWORD" mysql --protocol=TCP -h127.0.0.1 -uroot -Ns "$MYSQL_DATABASE" -e "$PROBE_SQL""#
            }
        };
        let tmp = Scratch::new("node-query");
        let output = tmp.path().join("out");
        let error = tmp.path().join("err");
        let status = run(
            Command::new("docker")
                .env("PROBE_SQL", statement)
                .args(["exec", "-e", "PROBE_SQL", self.db.id(), "sh", "-ec", script])
                .stdout(fs::File::create_new(&output).unwrap())
                .stderr(fs::File::create_new(&error).unwrap()),
            if ready { 8 } else { 25 },
        );
        if status.success() {
            return Some(fs::read_to_string(output).unwrap().trim().into());
        }
        if ready {
            return None;
        }
        let err = fs::read_to_string(error).unwrap();
        let code = err
            .lines()
            .find_map(|s| s.strip_prefix("ERROR ")?.split_whitespace().next())
            .filter(|s| s.bytes().all(|c| c.is_ascii_digit()));
        panic!("主备数据库 SQL 失败 {status} {code:?}");
    }
    fn sql(&self, query: &str) -> String {
        self.query(query, false).unwrap()
    }
    fn ready(&self) {
        let start = Instant::now();
        let stmt = match self.backend {
            Postgres => "SHOW server_version_num",
            MySql => "SELECT VERSION()",
        };
        while start.elapsed() < Duration::from_secs(90) {
            if let Some(v) = self.query(stmt, true) {
                match self.backend {
                    Postgres => assert!((180000..190000).contains(&v.parse::<u32>().unwrap())),
                    MySql => assert!(v.starts_with("8.4.")),
                }
                println!("{} 版本 {v}", self.db.id());
                return;
            }
            assert_eq!(service::inspect(self.db.id(), "State.Running"), true);
            thread::sleep(Duration::from_millis(250));
        }
        panic!("数据库启动超时");
    }
}
fn postgres_pair(net: &Network, secret: &str) -> (Node, Node) {
    let env = [
        ("POSTGRES_PASSWORD", secret),
        ("POSTGRES_USER", "acceptance"),
        ("POSTGRES_DB", "acceptance_fixture"),
    ];
    let primary = Node {
        db: net.member("primary", "postgres:18", 5432, &env, &[]),
        backend: Postgres,
    };
    primary.ready();
    primary.db.exec(&[
        "sh",
        "-ec",
        r#"echo "host replication acceptance all scram-sha-256" >> "$PGDATA/pg_hba.conf""#,
    ]);
    assert_eq!(primary.sql("SELECT pg_reload_conf()"), "t");
    let standby = Node {
        db: net.member(
            "standby",
            "postgres:18",
            5432,
            &env,
            &[
                "bash",
                "-ec",
                r#"install -d -o postgres -g postgres -m 700 "$PGDATA"
export PGPASSWORD="$POSTGRES_PASSWORD"
gosu postgres pg_basebackup -d "host=primary user=acceptance" -D "$PGDATA" -R -X stream -c fast
exec gosu postgres postgres -c listen_addresses='*'"#,
            ],
        ),
        backend: Postgres,
    };
    standby.ready();
    assert_eq!(standby.sql("SELECT pg_is_in_recovery()"), "t");
    (primary, standby)
}
fn mysql_pair(net: &Network, secret: &str) -> (Node, Node) {
    let env = [
        ("MYSQL_ROOT_PASSWORD", secret),
        ("MYSQL_ROOT_HOST", "%"),
        ("MYSQL_DATABASE", "acceptance_fixture"),
    ];
    let make = |alias, id| Node {
        db: net.member(
            alias,
            "mysql:8.4",
            3306,
            &env,
            &[id, "--gtid-mode=ON", "--enforce-gtid-consistency=ON"],
        ),
        backend: MySql,
    };
    let primary = make("primary", "--server-id=1");
    let standby = make("standby", "--server-id=2");
    primary.ready();
    standby.ready();
    let baseline = primary.sql("SELECT @@GLOBAL.gtid_executed");
    if !baseline.is_empty() {
        standby.sql(&format!("SET GLOBAL gtid_purged = '+{baseline}'"));
    }
    let replica = &password()[..32];
    primary.sql(&format!("CREATE USER 'replica'@'%' IDENTIFIED BY '{replica}'; GRANT REPLICATION SLAVE ON *.* TO 'replica'@'%'"));
    standby.sql(&format!("CHANGE REPLICATION SOURCE TO SOURCE_HOST='primary', SOURCE_USER='replica', SOURCE_PASSWORD='{replica}', SOURCE_AUTO_POSITION=1, SOURCE_SSL=1; SET GLOBAL super_read_only=ON; START REPLICA"));
    assert_eq!(standby.sql("SELECT @@GLOBAL.super_read_only"), "1");
    (primary, standby)
}

fn verify(backend: Backend) {
    let executable = binary();
    let secret = password();
    let net = Network::isolated();
    let (driver, scheme, user, primary, standby) = match backend {
        Postgres => {
            let (a, b) = postgres_pair(&net, &secret);
            ("postgres", "postgresql", "acceptance", a, b)
        }
        MySql => {
            let (a, b) = mysql_pair(&net, &secret);
            ("mysql", "mysql", "root", a, b)
        }
    };
    assert_eq!(
        service::inspect(primary.db.id(), "Image"),
        service::inspect(standby.db.id(), "Image")
    );
    let gate = gate::Endpoint::new(primary.address());
    let tmp = Scratch::new("database-promotion");
    let root = tmp.path();
    for dir in ["database", "storage/logs", "bootstrap/cache"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    let command = || {
        let mut cmd = Command::new(executable);
        cmd.current_dir(root)
            .env("APP_BASE_PATH", root)
            .env("APP_ENV", "testing")
            .env("APP_KEY", "k".repeat(32))
            .env("APP_LOCALE", "en")
            .env("APP_FALLBACK_LOCALE", "en")
            .env("DB_CONNECTION", driver)
            .env("SESSION_DRIVER", "database")
            .env("SESSION_COOKIE", "promotion_session")
            .env("CACHE_STORE", "array")
            .env("QUEUE_CONNECTION", "sync")
            .env("APP_DISABLED_RUNNERS", "queue,schedule,grpc,reverb")
            .env("APP_HOME_URL", "/up")
            .env(
                "DATABASE_URL",
                format!(
                    "{scheme}://{user}:{secret}@{}/acceptance_fixture",
                    gate.address
                ),
            );
        cmd
    };
    let artisan = |args: &[&str]| {
        let log = root.join("artisan.log");
        let output = fs::File::create(&log).unwrap();
        let status = run(
            command()
                .arg("artisan")
                .args(args)
                .stdout(output.try_clone().unwrap())
                .stderr(output),
            40,
        );
        let result = fs::read_to_string(log)
            .unwrap()
            .replace(&secret, "[fixture]");
        print!("{result}");
        assert!(status.success(), "{args:?} {status}");
    };
    let migrate = ["migrate", "--force", "--no-interaction"];
    artisan(&migrate);
    let migrations = |node: &Node| {
        node.sql("SELECT count(*) FROM migrations")
            .parse::<usize>()
            .unwrap()
    };
    let initial = migrations(&primary);
    assert!(initial > 0);
    let mut http = http::Server::launch(&mut command());
    assert_eq!(http.send("GET", "/up", "*/*", None).status(), 200);
    let first = http.send("GET", "/", "*/*", Some(("User-Agent", "before-promotion")));
    assert_eq!(first.status(), 302);
    let cookie = first
        .values("Set-Cookie")
        .filter_map(|s| s.split(';').next())
        .find(|s| s.starts_with("promotion_session="))
        .unwrap();
    assert!(cookie.len() > "promotion_session=".len());
    primary.sql("CREATE TABLE promotion_probe (id integer PRIMARY KEY); INSERT INTO promotion_probe VALUES (7)");
    let session = "SELECT id FROM sessions WHERE user_agent = 'before-promotion'";
    let id = primary.sql(session);
    assert!(!id.is_empty());
    match backend {
        MySql => {
            let gtid = primary.sql("SELECT @@GLOBAL.gtid_executed");
            assert_eq!(
                standby.sql(&format!("SELECT WAIT_FOR_EXECUTED_GTID_SET('{gtid}',20)")),
                "0"
            );
        }
        Postgres => {
            let lsn = primary.sql("SELECT pg_current_wal_lsn()");
            let start = Instant::now();
            while standby.sql(&format!(
                "SELECT pg_last_wal_replay_lsn() >= '{lsn}'::pg_lsn"
            )) != "t"
            {
                assert!(
                    start.elapsed() < Duration::from_secs(30),
                    "等待 WAL 重放超时"
                );
                thread::sleep(Duration::from_millis(500));
            }
        }
    }
    assert_eq!(standby.sql(session), id);
    assert_eq!(standby.sql("SELECT id FROM promotion_probe"), "7");
    assert_eq!(migrations(&standby), initial);
    gate.change(None);
    primary.db.stop();
    match backend {
        MySql => {
            standby.sql("STOP REPLICA; RESET REPLICA ALL; SET GLOBAL read_only=OFF");
            assert_eq!(
                standby.sql("SELECT @@GLOBAL.read_only, @@GLOBAL.super_read_only"),
                "0\t0"
            );
        }
        Postgres => {
            assert_eq!(standby.sql("SELECT pg_promote(true,15)"), "t");
            assert_eq!(standby.sql("SELECT pg_is_in_recovery()"), "f");
        }
    }
    gate.change(Some(standby.address()));
    assert!(http.child.try_wait().unwrap().is_none());
    let second = http.send_headers(
        "GET",
        "/",
        "*/*",
        [("Cookie", cookie), ("User-Agent", "after-promotion")],
    );
    assert_eq!(second.status(), 302);
    assert_eq!(
        standby.sql("SELECT id FROM sessions WHERE user_agent = 'after-promotion'"),
        id
    );
    artisan(&["migrate:status"]);
    artisan(&[
        "migrate:rollback",
        "--step=1",
        "--force",
        "--no-interaction",
    ]);
    assert_eq!(migrations(&standby), initial - 1);
    artisan(&migrate);
    assert_eq!(migrations(&standby), initial);
    assert_eq!(standby.sql("SELECT id FROM promotion_probe"), "7");
    assert!(http.child.try_wait().unwrap().is_none());
}
#[test]
fn mysql() {
    verify(MySql);
}
#[test]
fn postgres() {
    verify(Postgres);
}
