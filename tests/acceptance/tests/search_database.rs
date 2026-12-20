//! 复用 Search、模型写入及 Scout 的真实测试，独立数据库由已有夹具管理。
use openrust_acceptance::{Scratch, run, source};
use std::{env, fs, process::Command};

fn cargo() -> Command {
    let mut command = Command::new(env!("CARGO"));
    command.current_dir(source()).args([
        "test",
        "--locked",
        "-p",
        "openrust-framework",
        "-p",
        "openrust-scout",
    ]);
    command
}

fn verify_backend(backend: &str) {
    let (driver, count) = match backend {
        "MYSQL" => ("mysql", 3),
        "POSTGRES" => ("pgsql", 6),
        _ => panic!("未知 Search 测试数据库"),
    };
    assert!(
        env::var_os(format!("ACCEPTANCE_{backend}_CONTAINER")).is_some_and(|id| !id.is_empty())
    );
    assert_eq!(env::var(format!("REQUIRE_{backend}")).as_deref(), Ok("1"));
    let url = env::var(format!("TEST_{backend}_URL")).unwrap();
    let scheme = if driver == "mysql" {
        "mysql"
    } else {
        "postgresql"
    };
    let address = url.rsplit_once('@').expect("需要独立数据库的回环地址").1;
    assert!(url.starts_with(&format!("{scheme}://")) && address.starts_with("127.0.0.1:"));
    let scratch = Scratch::new("search-database");
    let check = |target: &str, expected: usize, filters: &[&str]| {
        let log = scratch.path().join(target);
        let status = run(
            cargo()
                .args(["--test", target, "--"])
                .args(filters)
                .env("SCOUT_TEST_DRIVER", driver)
                .env("TEST_SEARCH_EXPRESSION_DRIVER", driver)
                .env("REQUIRE_SEARCH_EXPRESSION", "1")
                .env("TEST_SEARCH_EXPRESSION_URL", &url)
                .env(format!("TEST_SEARCH_{backend}_URL"), &url)
                .env(format!("REQUIRE_SEARCH_{backend}"), "1")
                .stdout(fs::File::create(&log).unwrap()),
            180,
        );
        let text = fs::read_to_string(log).unwrap();
        println!("{driver} {target}\n{text}");
        assert!(
            status.success() && text.contains(&format!("test result: ok. {expected} passed;")),
            "{driver} {target}"
        );
    };
    let name = backend.to_ascii_lowercase();
    check(
        "search",
        count,
        &[
            &format!("{name}_"),
            "public_search_matches_ranks_and_uses_the_http_consumer",
        ],
    );
    check(
        "search_write_sync",
        1,
        &["--exact", &format!("{name}_model_write_sync")],
    );
    check(
        "integration",
        3,
        &[
            "--test-threads=1",
            "--exact",
            "scout_database_driver_filters_ranks_and_paginates_in_sql",
            "observer_waits_for_outer_commit_discards_rollback_and_tracks_soft_delete_lifecycle",
            "native_queue_reloads_latest_models_deletes_tombstones_and_import_commands_use_chunks",
        ],
    );
    println!("search-database-complete {driver}");
}

#[test]
fn search_databases() {
    if let Ok(backend) = env::var("OPENRUST_SEARCH_FIXTURE") {
        return verify_backend(&backend);
    }

    // 先完成编译，再开始计算每个目标的执行时限。不要用历史目录中的可执行文件。
    assert!(
        run(
            cargo().args([
                "--no-run",
                "--test",
                "search",
                "--test",
                "search_write_sync",
                "--test",
                "integration"
            ]),
            600
        )
        .success()
    );
    for db in ["mysql", "postgres"] {
        #[cfg(unix)]
        let mut fixture = Command::new("python3");
        #[cfg(windows)]
        let mut fixture = {
            let mut command = Command::new("py");
            command.arg("-3");
            command
        };
        let output = fixture
            .current_dir(source())
            .arg("-B")
            .arg(format!("scripts/fixtures/{db}_acceptance.py"))
            .arg("--")
            .arg(env::current_exe().unwrap())
            .args(["--exact", "search_databases", "--nocapture"])
            .env("OPENRUST_SEARCH_FIXTURE", db.to_ascii_uppercase())
            .output()
            .unwrap();
        let text = String::from_utf8(output.stdout).unwrap();
        println!("{text}");
        eprint!("{}", String::from_utf8_lossy(&output.stderr));
        let driver = if db == "mysql" { "mysql" } else { "pgsql" };
        assert!(
            output.status.success() && text.contains(&format!("search-database-complete {driver}")),
            "{db} {}",
            output.status
        );
    }
}
