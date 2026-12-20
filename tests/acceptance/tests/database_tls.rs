//! 只对本次独占的临时数据库设置 TLS。CA 私钥留在容器 tmpfs。
#[path = "../../support/cargo_artifacts.rs"]
mod artifacts;
#[path = "../../support/docker_service.rs"]
pub mod service;
use acceptance::{Scratch, run};
use service::Service;
use socket2::{Domain, Socket, Type};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::OnceLock,
    thread,
    time::Duration,
};

fn binary() -> &'static Path {
    static PROBE: OnceLock<PathBuf> = OnceLock::new();
    PROBE.get_or_init(|| {
        artifacts::binary(
            &artifacts::build(&[
                "test",
                "--offline",
                "--no-run",
                "-p",
                "openrust-framework",
                "--test",
                "database_sql",
            ]),
            "database_sql",
        )
    })
}

fn check(cmd: &mut Command, case: &str, ignored: bool) {
    let dir = Scratch::new("tls-log");
    let out = dir.path().join("stdout");
    cmd.current_dir(acceptance::source().join("vendor/openrust-framework"))
        .args(["--exact", case])
        .stdout(fs::File::create_new(&out).unwrap());
    if ignored {
        cmd.arg("--ignored");
    }
    let status = run(cmd, 600);
    let output = fs::read_to_string(out).unwrap();
    print!("{output}");
    assert!(
        status.success() && output.contains("test result: ok. 1 passed; 0 failed; 0 ignored;"),
        "{case}: {status}"
    );
}

fn client_path(key: &str, names: &[&str]) -> Option<std::ffi::OsString> {
    let dir = PathBuf::from(env::var_os(key)?).canonicalize().unwrap();
    for name in names {
        let exe = dir.join(format!("{name}{}", env::consts::EXE_SUFFIX));
        assert!(exe.is_file(), "请核对 {key} 下的 {name}");
        assert!(run(Command::new(exe).arg("--version"), 10).success());
    }
    let current = env::var_os("PATH").unwrap();
    Some(env::join_paths(std::iter::once(dir).chain(env::split_paths(&current))).unwrap())
}
fn password() -> String {
    let mut random = [0; 16];
    getrandom::fill(&mut random).unwrap();
    format!("{:032x}", u128::from_be_bytes(random))
}

struct Fixture {
    container: Service,
    user: &'static str,
    data: String,
    stage: Scratch,
}
impl Fixture {
    fn command(&self) -> Command {
        let mut cmd = Command::new("docker");
        cmd.args([
            "exec",
            "-u",
            self.user,
            "-w",
            &self.data,
            self.container.id(),
        ]);
        cmd
    }
    fn script(&self, script: &str) {
        assert!(run(self.command().args(["sh", "-ec", script]), 60).success());
    }
    fn path(&self, name: &str) -> PathBuf {
        self.stage.path().join(name)
    }
    fn export(&self, names: &[&str]) {
        for name in names {
            let mut options = fs::File::options();
            options.create_new(true).write(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let file = options.open(self.path(name)).unwrap();
            assert!(run(self.command().args(["cat", name]).stdout(file), 60).success());
        }
    }
    fn ready(&self, command: &mut Command, attempts: u32) {
        for _ in 0..attempts {
            if run(command.stdout(Stdio::null()).stderr(Stdio::null()), 10).success() {
                return;
            }
            thread::sleep(Duration::from_millis(500));
        }
        panic!("{} 启动超时", self.user);
    }
}

#[test]
fn mysql() {
    let test = binary();
    let path = client_path("TEST_MYSQL_CLIENT_BIN", &["mysql", "mysqldump"]);
    let secret = password();
    let db = Fixture {
        container: Service::configured(
            "mysql:8.4",
            &[3306],
            &[
                ("MYSQL_ROOT_HOST", "%"),
                ("MYSQL_DATABASE", "fixture"),
                ("MYSQL_ROOT_PASSWORD", &secret),
            ],
        ),
        data: "/var/lib/mysql".into(),
        user: "mysql",
        stage: Scratch::new("mysql-tls"),
    };
    let admin = || {
        let mut cmd = Command::new("docker");
        cmd.env("MYSQL_PWD", &secret).args([
            "exec",
            "-e",
            "MYSQL_PWD",
            db.container.id(),
            "mysql",
            "-uroot",
        ]);
        cmd
    };
    let version = db.container.exec(&["mysqld", "--version"]);
    assert!(version.contains("Ver 8.4."), "{version}");
    println!("{version}");
    db.ready(admin().args(["-h127.0.0.1", "-e", "SELECT 1"]), 90);
    db.script(r#"printf 'subjectAltName=IP:127.0.0.1\nextendedKeyUsage=serverAuth\n' >extensions
openssl req -new -key server-key.pem -subj /CN=server -out server.csr
openssl x509 -req -in server.csr -CA ca.pem -CAkey ca-key.pem -CAcreateserial -days 1 -extfile extensions -out server-cert.pem"#);
    assert!(run(admin().args(["-e", "ALTER INSTANCE RELOAD TLS;"]), 30).success());
    db.script("openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -days 1 -subj /CN=unrelated-ca -keyout wrong-ca.key -out wrong-ca.pem");
    db.export(&[
        "ca.pem",
        "client-cert.pem",
        "client-key.pem",
        "wrong-ca.pem",
    ]);
    let url = format!(
        "mysql://root:{secret}@{}/fixture",
        db.container.address(3306)
    );
    let query = form_urlencoded::Serializer::new(String::new())
        .append_pair("ssl-mode", "verify_identity")
        .append_pair("ssl-ca", db.path("ca.pem").to_str().unwrap())
        .finish();
    check(
        Command::new(test)
            .env("TEST_MYSQL_TLS_URL", format!("{url}?{query}"))
            .env("TEST_MYSQL_TLS_WRONG_CA", db.path("wrong-ca.pem")),
        "mysql_tls_distinguishes_ca_and_server_identity",
        true,
    );
    let Some(path) = path else {
        println!("未指定 TEST_MYSQL_CLIENT_BIN，仅验收证书与主机身份");
        return;
    };
    assert!(
        run(
            admin().args(["-e", "ALTER USER 'root'@'%' REQUIRE X509;"]),
            30
        )
        .success()
    );
    check(
        Command::new(test)
            .env("REQUIRE_MYSQL_TYPED_TLS", "1")
            .env("TEST_MYSQL_TYPED_TLS_URL", url)
            .env("TEST_MYSQL_TYPED_CA", db.path("ca.pem"))
            .env("TEST_MYSQL_TYPED_CERT", db.path("client-cert.pem"))
            .env("TEST_MYSQL_TYPED_KEY", db.path("client-key.pem"))
            .env("PATH", path),
        "mysql_typed_options_reach_queries_and_artisan_over_mutual_tls",
        false,
    );
}

#[test]
fn postgres() {
    let test = binary();
    let path = client_path(
        "TEST_POSTGRES_CLIENT_BIN",
        &["pg_dump", "psql", "pg_restore"],
    );
    let secret = password();
    let container = Service::configured(
        "postgres:18",
        &[5432],
        &[("POSTGRES_USER", "fixture"), ("POSTGRES_PASSWORD", &secret)],
    );
    let data = container.exec(&["printenv", "PGDATA"]);
    assert!(data.starts_with("/var/lib/postgresql/"));
    let db = Fixture {
        container,
        data,
        user: "postgres",
        stage: Scratch::new("postgres-tls"),
    };
    let version = db.container.exec(&["postgres", "--version"]);
    assert!(version.contains("PostgreSQL) 18."), "{version}");
    println!("{version}");
    db.ready(
        db.command()
            .args(["pg_isready", "-h", "127.0.0.1", "-U", "fixture"]),
        60,
    );
    db.script(r#"umask 077
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -days 1 -subj /CN=test-ca -keyout ca.key -out ca.crt
for name in server client; do
    if test "$name" = server; then
        cn=server
        printf 'subjectAltName=IP:127.0.0.1\nextendedKeyUsage=serverAuth\n' > extensions
    else
        cn=typed-client
        printf 'extendedKeyUsage=clientAuth\n' > extensions
    fi
    openssl req -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -subj "/CN=$cn" -keyout "$name.key" -out "$name.csr"
    openssl x509 -req -in "$name.csr" -CA ca.crt -CAkey ca.key -CAcreateserial -days 1 -extfile extensions -out "$name.crt"
done"#);
    db.export(&["ca.crt", "client.crt", "client.key"]);
    let sql = |query: &str| {
        assert!(
            run(
                db.command().args([
                    "psql",
                    "-U",
                    "fixture",
                    "-v",
                    "ON_ERROR_STOP=1",
                    "-c",
                    query
                ]),
                60
            )
            .success()
        )
    };
    sql("ALTER SYSTEM SET ssl_ca_file = 'ca.crt'");
    sql("ALTER SYSTEM SET ssl = on");
    sql("SELECT pg_reload_conf()");
    let url = format!(
        "postgres://fixture:{secret}@{}/fixture",
        db.container.address(5432)
    );
    check(
        Command::new(test).env("TEST_POSTGRES_DUAL_TLS_URL", &url),
        "postgres_tls_modes_select_transport_on_live_server",
        true,
    );
    db.script(r#"printf 'local all all trust\nhostnossl all all all reject\nhostssl all all all scram-sha-256 clientcert=verify-ca\n' >pg_hba.conf"#);
    sql("SELECT pg_reload_conf()");
    let typed = || {
        let mut cmd = Command::new(test);
        for (k, _) in env::vars_os() {
            let key = k.to_string_lossy();
            if key.starts_with("TEST_POSTGRES_TYPED_") || key.starts_with("REQUIRE_POSTGRES_TYPED_")
            {
                cmd.env_remove(k);
            }
        }
        cmd.env("REQUIRE_POSTGRES_TYPED_OPTIONS", "1")
            .env("TEST_POSTGRES_TYPED_OPTIONS_URL", &url)
            .env("TEST_POSTGRES_TYPED_CA", db.path("ca.crt"))
            .env("TEST_POSTGRES_TYPED_CERT", db.path("client.crt"))
            .env("TEST_POSTGRES_TYPED_KEY", db.path("client.key"));
        cmd
    };
    check(
        &mut typed(),
        "postgres_typed_options_apply_tls_and_startup_settings",
        false,
    );
    let Some(path) = path else {
        println!("未指定 TEST_POSTGRES_CLIENT_BIN，未执行快照恢复");
        return;
    };
    sql(
        "CREATE TABLE snapshot_archive_probe (id integer PRIMARY KEY); INSERT INTO snapshot_archive_probe VALUES (42)",
    );
    let archive = db.path("probe.dump");
    assert!(
        run(
            db.command()
                .args([
                    "pg_dump",
                    "-U",
                    "fixture",
                    "-Fc",
                    "-t",
                    "snapshot_archive_probe",
                    "fixture"
                ])
                .stdout(fs::File::create_new(&archive).unwrap()),
            60
        )
        .success()
    );
    sql("DROP TABLE snapshot_archive_probe");
    // 占用回环端口但不监听，确保拒连端点不会被其他程序抢占。
    let refused = Socket::new(Domain::IPV4, Type::STREAM, None).unwrap();
    refused
        .bind(&std::net::SocketAddr::from(([127, 0, 0, 1], 0)).into())
        .unwrap();
    let mut cmd = typed();
    cmd.env("TEST_POSTGRES_TYPED_SNAPSHOT_ARCHIVE", archive)
        .env("REQUIRE_POSTGRES_TYPED_SNAPSHOT", "1")
        .env("PATH", path)
        .env(
            "TEST_POSTGRES_TYPED_REFUSED_PORT",
            refused
                .local_addr()
                .unwrap()
                .as_socket()
                .unwrap()
                .port()
                .to_string(),
        );
    check(
        &mut cmd,
        "postgres_typed_options_restore_an_artisan_snapshot_over_mutual_tls",
        false,
    );
}
