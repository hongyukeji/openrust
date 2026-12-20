//! 在独立工作区中构建真实宿主，沿用同一套应用资源验证安装前后的行为。
#[path = "../../../../../tests/support/cargo_artifacts.rs"]
mod artifacts;
#[path = "../../../../../tests/support/copy_directory.rs"]
mod copy;
#[path = "../../../../../tests/support/live_http.rs"]
mod http;
use acceptance::{Scratch, run, source};
use http::{Reply, Server};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, Write},
    net::{SocketAddr, TcpListener},
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant},
};
const FIXTURE: &str = "vendor/openrust-framework/tests/fixtures/package";
const ID: &str = "0001_create_package_probe";

fn build_host(package: bool) -> Vec<Value> {
    let manifest = format!("{FIXTURE}/app/Cargo.toml");
    let mut args = vec!["build", "--offline", "--manifest-path", &manifest];
    if package {
        args.extend(["--features", "package"]);
    }
    artifacts::build(&args)
}

fn prepare() -> Value {
    let dir = source().join(FIXTURE);
    let lock = dir.join("Cargo.lock");
    let mut tree = acceptance::cargo();
    match fs::File::create_new(&lock) {
        Ok(mut file) => file
            .write_all(&fs::read(source().join("Cargo.lock")).unwrap())
            .unwrap(),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            assert!(lock.symlink_metadata().unwrap().is_file());
            tree.arg("--locked");
        }
        Err(error) => panic!("{error}"),
    }
    // 只对隔离快照中的独立清单解析一次锁文件，随后两种构建均要求 --locked。
    assert!(
        run(
            tree.current_dir(&dir)
                .args(["tree", "--offline", "--depth", "0"]),
            120
        )
        .success()
    );
    let meta = acceptance::cargo()
        .current_dir(dir)
        .args([
            "metadata",
            "--format-version=1",
            "--offline",
            "--locked",
            "--no-deps",
        ])
        .output()
        .unwrap();
    assert!(meta.status.success());
    let packages: Value = serde_json::from_slice(&meta.stdout).unwrap();
    packages["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "package-probe")
        .unwrap()["version"]
        .clone()
}

fn artisan(cmd: &mut Command, args: &[&str], seconds: u64) -> String {
    let scratch = Scratch::new("package-command");
    let stdout = scratch.path().join("stdout");
    let stderr = scratch.path().join("stderr");
    let status = run(
        cmd.arg("artisan")
            .args(args)
            .stdout(fs::File::create_new(&stdout).unwrap())
            .stderr(fs::File::create_new(&stderr).unwrap()),
        seconds,
    );
    let output = fs::read_to_string(stdout).unwrap();
    assert!(
        status.success(),
        "{args:?} {status} {output} {}",
        fs::read_to_string(stderr).unwrap()
    );
    output
}
fn get(server: &Server, path: &str, status: u16) -> Reply {
    let reply = server.send("GET", path, "*/*", None);
    assert_eq!(reply.status(), status, "{path} {}", reply.body);
    reply
}
fn config_section(binary: &Path) {
    let sandbox = Scratch::new("config-section");
    let root = sandbox.path();
    let port = TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
        .to_string();
    let command = || {
        let mut cmd = Command::new(binary);
        cmd.current_dir(root)
            .env_remove("APP_ENV")
            .env_remove("PROBE_API_PREFIX")
            .env("PROBE_HTTP_PORT", &port)
            .env("APP_CONFIG_CACHE", "cache/config.json");
        cmd
    };
    let cli = |args: &[&str]| artisan(&mut command(), args, 30);
    let routes = |active: &str, inactive: &str| {
        let server = Server::launch(command().env("APP_PORT", &port));
        assert_eq!(
            get(&server, &format!("/{active}/probe"), 200).body,
            "configuration probe"
        );
        get(&server, &format!("/{inactive}/probe"), 404);
    };
    let env = root.join(".env");
    let cache = root.join("cache/config.json");
    fs::write(&env, "PROBE_API_PREFIX=v2\n").unwrap();
    assert!(cli(&["config:show", "api"]).contains("v2"));
    cli(&["config:cache"]);
    assert!(cache.is_file());
    fs::write(&env, "PROBE_API_PREFIX=v3\n").unwrap();
    assert!(cli(&["config:show", "api"]).contains("v2"));
    routes("v2", "v3");
    cli(&["config:clear"]);
    assert!(!cache.exists());
    assert!(cli(&["config:show", "api"]).contains("v3"));
    routes("v3", "v2");
}

fn check_http(cmd: &mut Command, installed: bool) {
    let scratch = Scratch::new("package-http");
    let log = scratch.path().join("startup");
    let child = cmd
        .stdout(fs::File::create_new(&log).unwrap())
        .spawn()
        .unwrap();
    let mut server = Server {
        child,
        address: SocketAddr::from(([127, 0, 0, 1], 0)),
    };
    let start = Instant::now();
    loop {
        let text = fs::read_to_string(&log).unwrap();
        assert!(
            start.elapsed() < Duration::from_secs(10) && server.child.try_wait().unwrap().is_none(),
            "{text}"
        );
        if let Some((line, _)) = text.split_once('\n') {
            let url = line
                .trim()
                .strip_prefix("Server running on ")
                .unwrap()
                .trim_matches(['[', ']']);
            server.address = url.strip_prefix("http://").unwrap().parse().unwrap();
            assert!(server.address.ip().is_loopback() && server.address.port() > 0);
            break;
        }
        thread::sleep(Duration::from_millis(25));
    }
    assert_eq!(get(&server, "/health", 200).body, "ready");
    if !installed {
        get(&server, "/package", 404);
        return;
    }
    assert_eq!(get(&server, "/package", 200).body, "App welcome");
    assert_eq!(
        get(&server, "/package/fallback", 200).body.trim(),
        "Package fallback"
    );
    let messages = get(&server, "/package/messages", 200);
    assert!(
        messages
            .header("Content-Type")
            .unwrap()
            .starts_with("application/json")
    );
    assert_eq!(
        serde_json::from_str::<Value>(&messages.body).unwrap(),
        json!({
            "title":"App title","fallback":"Package fallback","json_title":"App JSON title","json_fallback":"Package JSON fallback"
        })
    );
    let html = get(&server, "/package/components", 200).body;
    assert!(
        html.contains("Typed package component") && html.contains("Anonymous package component")
    );
}

fn verify(binary: &Path, excluded: &[PathBuf], version: Value) {
    assert!(!excluded.is_empty());
    let release = Scratch::new("package-probe");
    let assets = release.path().join("resources-from-package");
    copy::copy_directory(&source().join(FIXTURE).join("package/resources"), &assets);
    let root = release.path().join("app");
    for (name, value) in [
        ("resources/views/vendor/probe/welcome.html", "App welcome"),
        (
            "lang/vendor/probe/en/messages.json",
            r#"{"title":"App title"}"#,
        ),
        ("lang/en.json", r#"{"JSON common":"App JSON title"}"#),
    ] {
        let file = root.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, value).unwrap();
    }
    let command = |bin: &Path| {
        let mut cmd = Command::new(bin);
        cmd.current_dir(&root)
            .env_remove("APP_PACKAGES_CACHE")
            .env_remove("PROBE_MYSQL_URL")
            .env("PROBE_RESOURCES", &assets)
            .env("PATH", "");
        cmd
    };
    let cli = |args: &[&str]| artisan(&mut command(binary), args, 20);
    let cache = root.join("bootstrap/cache/packages.json");
    check_http(&mut command(binary), true);
    assert!(!cache.exists());
    assert!(cli(&["help", "package:probe"]).contains("Verify the installed package"));
    assert!(cli(&["package:probe"]).contains("App title"));
    let published = root.join("resources/probe.txt");
    assert!(!published.exists());
    let publish = ["vendor:publish", "--tag=probe-assets"];
    cli(&publish);
    assert_eq!(fs::read(&published).unwrap(), b"package resource\n");
    fs::write(&published, b"application resource\n").unwrap();
    cli(&publish);
    assert_eq!(fs::read(&published).unwrap(), b"application resource\n");
    cli(&[publish[0], publish[1], "--force"]);
    assert_eq!(fs::read(&published).unwrap(), b"package resource\n");
    fs::remove_file(&published).unwrap();

    let sqlite = root.join("probe.sqlite");
    fs::File::create_new(&sqlite).unwrap();
    let up = ["migrate", "--force"];
    let down = ["migrate:rollback", "--force"];
    assert!(cli(&up).contains(ID));
    {
        let db = rusqlite::Connection::open(&sqlite).unwrap();
        db.execute("INSERT INTO package_probe DEFAULT VALUES", [])
            .unwrap();
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM package_probe", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
    }
    assert!(cli(&down).contains(ID));
    assert_eq!(
        rusqlite::Connection::open(&sqlite)
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name='package_probe'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        0
    );
    assert!(!cache.exists());

    let discover = ["package:discover"];
    let clear = ["clear-compiled"];
    let message = cli(&discover);
    assert!(message.contains("Discovering packages") && message.contains("package-probe"));
    let read = |p: &Path| serde_json::from_slice::<Value>(&fs::read(p).unwrap()).unwrap();
    let expected = read(&cache);
    assert_eq!(expected.as_array().unwrap().len(), 1);
    assert_eq!(expected[0]["name"], "package-probe");
    assert_eq!(expected[0]["library"], "probe_extension");
    assert_eq!(expected[0]["version"], version);
    assert_eq!(
        expected[0]["aliases"],
        json!([["PackageProbe", "ProbeProvider"]])
    );
    fs::write(&cache, "broken cache").unwrap();
    check_http(&mut command(binary), true);
    assert!(cli(&["package:probe"]).contains("App title"));
    assert_eq!(fs::read(&cache).unwrap(), b"broken cache");
    assert!(cli(&discover).contains("rebuilt"));
    assert_eq!(read(&cache), expected);
    assert!(cli(&clear).contains("cleared"));
    assert!(!cache.exists());
    check_http(&mut command(binary), true);
    assert!(cli(&clear).contains("cleared"));
    assert!(!cache.exists());
    let custom = || {
        let mut cmd = command(binary);
        cmd.env("APP_PACKAGES_CACHE", "runtime/packages.json");
        cmd
    };
    let custom_cache = root.join("runtime/packages.json");
    assert!(artisan(&mut custom(), &discover, 20).contains("rebuilt"));
    assert_eq!(read(&custom_cache), expected);
    assert!(artisan(&mut custom(), &clear, 20).contains("cleared"));
    assert!(!custom_cache.exists());
    check_http(&mut custom(), true);
    assert!(!custom_cache.exists() && !cache.exists());

    for off in excluded {
        fs::write(&cache, expected.to_string()).unwrap();
        check_http(&mut command(off), false);
        assert!(!artisan(&mut command(off), &["list"], 20).contains("package:probe"));
        artisan(&mut command(off), &publish, 20);
        assert!(!published.exists());
        assert_eq!(read(&cache), expected);
        assert!(artisan(&mut command(off), &discover, 20).contains("rebuilt"));
        assert_eq!(read(&cache), json!([]));
    }
    let url = env::var("TEST_MYSQL_URL").unwrap();
    let container = env::var("ACCEPTANCE_MYSQL_CONTAINER").unwrap();
    assert!(container.len() == 64 && container.bytes().all(|b| b.is_ascii_hexdigit()));
    let mapping = Command::new("docker")
        .args(["port", &container, "3306/tcp"])
        .output()
        .unwrap();
    assert!(mapping.status.success());
    let address = String::from_utf8(mapping.stdout)
        .unwrap()
        .trim()
        .parse::<SocketAddr>()
        .unwrap();
    assert!(address.ip().is_loopback() && address.port() != 0);
    assert!(
        url.starts_with("mysql://root:")
            && url.ends_with(&format!("@{address}/acceptance_fixture"))
    );
    for args in [up, down] {
        assert!(artisan(command(binary).env("PROBE_MYSQL_URL", &url), &args, 20).contains(ID));
    }
}

#[test]
fn installed_and_excluded_packages_and_cached_configuration() {
    assert_eq!(env::var("REQUIRE_MYSQL").as_deref(), Ok("1"));
    assert!(env::var_os("ACCEPTANCE_MYSQL_CONTAINER").is_some());
    let version = prepare();
    let temp = Scratch::new("package-binary");
    let off = temp
        .path()
        .join(format!("without-package{}", env::consts::EXE_SUFFIX));
    let plain = build_host(false);
    // 下一次构建会更新同名宿主，独立保留关闭模式的可执行文件，不复制缓存。
    let plain_host = artifacts::binary(&plain, "package-probe-app");
    if fs::hard_link(&plain_host, &off).is_err() {
        fs::copy(plain_host, &off).unwrap();
    }
    config_section(&artifacts::binary(&plain, "config-section-probe"));
    let enabled = build_host(true);
    let mut excluded = vec![off];
    if let Some(more) = env::var_os("PACKAGE_PROBE_EXCLUDED") {
        excluded.extend(env::split_paths(&more).map(|p| p.canonicalize().unwrap()));
    }
    verify(
        &artifacts::binary(&enabled, "package-probe-app"),
        &excluded,
        version,
    );
}
