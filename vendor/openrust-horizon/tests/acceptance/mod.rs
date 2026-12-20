//! 通过真实 Horizon 应用验证 CLI、Redis 和多进程生命周期。
mod app;
use app::{App, Process, capture, isolated, until};
#[cfg(unix)]
use rustix::process::Signal;
use serde_json::{Value, json};
use std::{fs, io::Write};
#[cfg(unix)]
use std::{
    thread,
    time::{Duration, Instant},
};

const PAUSE: &str = r"Horizon\SupervisorCommands\Pause";
const TERMINATE: &str = r"Horizon\SupervisorCommands\Terminate";

#[test]
fn install() {
    isolated("install", || {
        let app = App::new();
        let root = app.root();
        for name in [
            "Cargo.toml",
            "config/mod.rs",
            "bootstrap/providers.rs",
            "app/providers/mod.rs",
        ] {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::copy(acceptance::source().join(name), path).unwrap();
        }
        let snapshot = || {
            [
                "config/horizon.rs",
                "config/mod.rs",
                "app/providers/horizon_service_provider.rs",
                "app/providers/mod.rs",
                "bootstrap/providers.rs",
            ]
            .map(|path| fs::read_to_string(root.join(path)).unwrap())
        };
        let install = || {
            capture(app.artisan(&["horizon:install"]), &[0], 20);
            snapshot()
        };
        let first = install();
        assert!(first[1].contains("mod horizon;"));
        assert!(first[1].contains(r#"values.insert("horizon".to_owned(), horizon::load(env)?);"#));
        assert_eq!(first[4].matches("Box::new(crate::app::providers::horizon_service_provider::HorizonServiceProvider)").count(),1);
        assert_eq!(install(), first);
        for path in [
            "config/horizon.rs",
            "app/providers/horizon_service_provider.rs",
        ] {
            fs::OpenOptions::new()
                .append(true)
                .open(root.join(path))
                .unwrap()
                .write_all(b"\n// application customization must survive\n")
                .unwrap();
        }
        let custom = snapshot();
        assert_eq!(install(), custom);
        assert!(
            capture(app.artisan(&["horizon:publish"]), &[0], 20).contains("no longer publishes")
        );
    });
}

#[cfg(unix)]
#[test]
fn monitor_cadence() {
    isolated("monitor_cadence", || {
        for (role, args) in [
            ("master", &["horizon", "--environment=empty"][..]),
            (
                "supervisor",
                &[
                    "horizon:supervisor",
                    "cadence:supervisor",
                    "redis",
                    "--queue=probe",
                    "--paused",
                ][..],
            ),
        ] {
            let mut app = App::new();
            app.var("HORIZON_PROBE_LOOP_CADENCE", role);
            app.var("HORIZON_PROBE_EMPTY_DEFAULTS", "1");
            let mut process = Process::start(app.artisan(args));
            let rows = until(25, 15, || {
                process.alive();
                let text = app.read("cadence.log");
                (text.lines().count() >= 4).then_some(text)
            });
            let entries: Vec<_> = rows
                .lines()
                .take(4)
                .map(|line| {
                    let (state, ts) = line.split_once(' ').unwrap();
                    (state, ts.parse::<u64>().unwrap())
                })
                .collect();
            assert_eq!(
                entries.iter().map(|e| e.0).collect::<Vec<_>>(),
                ["start", "completed", "start", "completed"]
            );
            let start = entries[0].1;
            let after = entries[2].1 - entries[1].1;
            assert!(start >= 950 && after >= 950, "{role} {rows}");
            process.signal(Signal::TERM);
            let sent = Instant::now();
            until(10, 1, {
                || {
                    let status = process.0.try_wait().unwrap();
                    assert!(sent.elapsed() <= Duration::from_millis(900));
                    status.map(|s| assert!(s.success()))
                }
            });
            assert!(app.read("cadence.log").lines().eq(rows.lines().take(4)));
            println!("{role}: {start} ms / {after} ms");
        }
    });
}

#[test]
fn command_handlers() {
    isolated("command_handlers", || {
        let mut app = App::new();
        app.var("HORIZON_PROBE_EMPTY_DEFAULTS", "1");
        app.var("HORIZON_PROBE_COMMAND_HANDLERS", "1");
        app.prepare();
        let receipts = || {
            app.read("command-handlers.jsonl")
                .lines()
                .map(|l| serde_json::from_str::<Value>(l).unwrap())
                .collect::<Vec<_>>()
        };
        let mut master = Process::start(app.artisan(&["horizon"]));
        let status = || app.status(&[0, 1, 2]);
        let name = until(150, 15, || {
            status()
                .first()
                .map(|v| v["name"].as_str().unwrap().to_string())
        });
        let child = format!("{name}:custom");
        let deployment = json!({"name":child,"queue":["default"],"maxProcesses":1});
        app.queue(&name, r"Probe\Wrong", json!({}), true);
        app.queue(&name, r"Probe\Deploy", deployment.clone(), true);
        until(150, 15, || {
            status()
                .iter()
                .any(|r| r["workers"].as_array().is_some_and(|rows| !rows.is_empty()))
                .then_some(())
        });
        let options = json!({"mode":"override","nested":[false,"東京"]});
        app.queue(&child, PAUSE, options.clone(), false);
        until(150, 15, || (receipts().len() == 2).then_some(()));
        assert!(
            app.run(&["horizon:supervisor-status", &child])
                .contains("is running")
        );
        let job = app.dispatch(json!({}));
        until(150, 15, || {
            app.read("completed.log").contains(&job).then_some(())
        });
        app.run(&["horizon:terminate"]);
        master.finish(15, 0);
        let mut standalone = Process::start(app.artisan(&[
            "horizon:supervisor",
            "standalone",
            "redis",
            "--timeout=5",
        ]));
        until(150, 15, || {
            app.supervisor_status("standalone")
                .contains("is running")
                .then_some(())
        });
        for action in [
            "horizon:supervisor-status",
            "horizon:pause-supervisor",
            "horizon:continue-supervisor",
        ] {
            let mut other = app.artisan(&[action, "standalone"]);
            other.env("HORIZON_PROBE_MASTER_BASENAME", "other-group");
            capture(other, &[1], 15);
        }
        assert!(
            app.run(&["horizon:supervisor-status", "standalone"])
                .contains("is running")
        );
        app.queue("standalone", r"Probe\Stop", json!(["last"]), false);
        standalone.finish(15, 23);
        assert_eq!(
            receipts(),
            [
                json!({"command":r"Probe\Deploy","name":name,"options":deployment}),
                json!({"command":PAUSE,"name":child,"options":options}),
                json!({"command":r"Probe\Stop","name":"standalone","options":["last"]}),
            ]
        );
        let mut command = app.artisan(&["horizon:supervisor", "ordinary", "redis", "--timeout=5"]);
        command.env("HORIZON_PROBE_COMMAND_HANDLERS", "0");
        let mut ordinary = Process::start(command);
        until(150, 15, || {
            app.supervisor_status("ordinary")
                .contains("is running")
                .then_some(())
        });
        app.queue("ordinary", PAUSE, options, false);
        until(150, 15, || {
            app.supervisor_status("ordinary")
                .contains("is paused")
                .then_some(())
        });
        app.queue("ordinary", TERMINATE, json!([]), false);
        ordinary.finish(15, 0);
    });
}

#[test]
fn output() {
    isolated("output", || {
        for mode in ["artisan", "silent", "master", "supervisor", "ansi"] {
            let app = App::new();
            app.prepare();
            let public = matches!(mode, "master" | "supervisor");
            let mut command = match mode {
                "master" | "supervisor" => {
                    let mut command = app.command(&[]);
                    command.env("HORIZON_PROBE_OUTPUT_CALLBACK", mode);
                    command
                }
                "ansi" => app.artisan(&[
                    "horizon:supervisor",
                    "callback",
                    "redis",
                    "--ansi",
                    "--timeout=5",
                ]),
                "silent" => app.artisan(&["horizon", "--silent"]),
                _ => app.artisan(&["horizon"]),
            };
            command
                .stdout(fs::File::create_new(app.root().join("artisan.stdout")).unwrap())
                .stderr(fs::File::create_new(app.root().join("artisan.stderr")).unwrap());
            let mut process = Process::start(command);
            app.probe(
                "HORIZON_PROBE_DISPATCH",
                json!({"probe_output":mode,"probe_format":mode,"probe_split_format":mode=="ansi"}),
            );
            let out = format!("worker-out-東京-{mode}");
            let err = format!("worker-err-{mode}");
            let styled = format!("styled-{mode}");
            let literal = format!("<info>{styled}</info>");
            let unknown = format!("<unknown>{mode}</unknown>");
            let stdout = || app.read("artisan.stdout");
            let stderr = || app.read("artisan.stderr");
            let mut wait = |condition: &dyn Fn() -> bool| {
                until(150, 15, || {
                    process.alive();
                    condition().then_some(())
                })
            };
            if public {
                let cbout = || app.read("callback.stdout");
                let cberr = || app.read("callback.stderr");
                wait(&|| {
                    cbout().contains(&out)
                        && (if mode == "supervisor" {
                            cberr()
                        } else {
                            cbout()
                        })
                        .contains(&err)
                });
                assert!(cberr().contains(&format!("direct-{mode}")));
                assert!(!stdout().contains(&err) && !stderr().contains(&err));
                assert_eq!(cberr().contains(&err), mode == "supervisor");
                wait(&|| cbout().contains(&unknown));
                assert_eq!(cbout().contains(&literal), mode == "supervisor");
            } else if mode == "silent" {
                wait(&|| app.root().join("completed.log").is_file());
            } else {
                wait(&|| stdout().contains(&out) && stdout().contains(&err));
                assert!(!stderr().contains(&err));
                wait(&|| stdout().contains(&unknown));
                assert!(stdout().contains(&styled) && !stdout().contains(&literal));
                if mode == "ansi" {
                    assert!(stdout().contains(&format!("\x1b[32m{styled}\x1b[39m")));
                    wait(&|| stdout().contains("-split"));
                    assert!(stdout().contains("\x1b[32m-split\x1b[39m"));
                }
            }
            if matches!(mode, "supervisor" | "ansi") {
                app.queue("callback", TERMINATE, json!([]), false);
            } else {
                app.run(&["horizon:terminate"]);
            }
            process.finish(15, 0);
            if mode == "silent" {
                assert!(stdout().is_empty() && stderr().is_empty());
            }
        }
    });
}

#[cfg(unix)]
#[test]
fn work() {
    isolated("work", || {
        let app = App::new();
        let db = || rusqlite::Connection::open(app.root().join("database.sqlite")).unwrap();
        db().execute_batch("CREATE TABLE failed_jobs (id INTEGER PRIMARY KEY AUTOINCREMENT, uuid TEXT UNIQUE, connection TEXT, queue TEXT, payload TEXT, exception TEXT, failed_at TEXT)").unwrap();
        let artisan = |args: &[&str]| capture(app.artisan(args), &[0], 20);
        let help = artisan(&["help", "horizon:work"]);
        for arg in [
            "--supervisor",
            "--delay",
            "--daemon",
            "--stop-when-empty-for",
            "--tries",
            "--backoff",
        ] {
            assert!(help.contains(arg), "{help}");
        }
        assert!(!artisan(&["list", "--raw"]).contains("horizon:work"));
        let err = app.root().join("invalid-backoff");
        let mut bad = app.artisan(&["horizon:work", "--backoff=bad"]);
        bad.stderr(fs::File::create_new(&err).unwrap());
        capture(bad, &[2], 20);
        let error = fs::read_to_string(err).unwrap();
        assert!(
            error.contains("--backoff") && error.contains("bad"),
            "{error}"
        );
        let first = app.dispatch(json!({}));
        artisan(&["horizon:work", "redis", "--once", "--force", "--json"]);
        assert!(app.read("completed.log").contains(&first));
        artisan(&["horizon:work", "--stop-when-empty", "--force", "--daemon"]);
        for (backoff, delay, seconds) in [("0", "2", 2), ("1,3", "2", 2), ("3,1", "2", 3)] {
            app.dispatch(json!({"fail":true}));
            let start = Instant::now();
            artisan(&[
                "horizon:work",
                "--max-jobs=2",
                "--force",
                "--sleep=0",
                &format!("--backoff={backoff}"),
                &format!("--delay={delay}"),
            ]);
            assert!(start.elapsed() >= Duration::from_secs(seconds));
            assert_eq!(
                db().query_row("SELECT COUNT(*) FROM failed_jobs", [], |r| r
                    .get::<_, i64>(0))
                    .unwrap(),
                0
            );
            artisan(&["queue:clear", "redis", "--force"]);
        }
        assert!(artisan(&["horizon:pause"]).contains("No processes to pause."));
        assert!(artisan(&["horizon:continue"]).contains("No processes to continue."));
        let mut native = Process::start(app.artisan(&["queue:work", "--sleep=1", "--force"]));
        thread::sleep(Duration::from_millis(1300));
        native.alive();
        assert!(artisan(&["horizon:terminate"]).contains("No processes to terminate."));
        native.finish(10, 0);
        let mut cmd = app.command(&[]);
        cmd.env("HORIZON_PROBE_GLOBAL_PAUSE", "1");
        capture(cmd, &[0], 10);
        let pending = app.dispatch(json!({}));
        let mut worker = Process::start(app.artisan(&[
            "horizon:work",
            "--supervisor=worker scope $(literal)",
            "--force",
            "--sleep=0",
            "--json",
        ]));
        thread::sleep(Duration::from_millis(1300));
        worker.alive();
        assert!(!app.read("completed.log").contains(&pending));
        let mut ordinary = app.artisan(&["queue:work", "--once", "--force"]);
        ordinary.env("HORIZON_SUPERVISOR", "stale-marker");
        capture(ordinary, &[0], 10);
        assert!(app.read("completed.log").contains(&pending));
        worker.signal(Signal::TERM);
        worker.finish(10, 0);
    });
}

#[cfg(unix)]
#[test]
fn purge() {
    use rustix::process::{Pid, kill_process, setsid};
    use std::{
        env,
        os::unix::process::CommandExt,
        process::{Command, Stdio},
    };
    fn ps(pid: u32, field: &str) -> String {
        let output = Command::new("ps")
            .args(["-p", &pid.to_string(), "-o", field])
            .output()
            .unwrap();
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }
    struct Orphan(u32, String);
    impl Drop for Orphan {
        fn drop(&mut self) {
            if ps(self.0, "command=").contains(&self.1) {
                let _ = kill_process(
                    Pid::from_raw(self.0.try_into().unwrap()).unwrap(),
                    Signal::TERM,
                );
                let start = Instant::now();
                while start.elapsed() < Duration::from_secs(15)
                    && ps(self.0, "command=").contains(&self.1)
                {
                    thread::sleep(Duration::from_millis(100));
                }
            }
        }
    }
    // 使用独立的启动进程。它退出后，确认由 PID 1 接管再调用清理命令。
    if let Ok(marker) = env::var("HORIZON_TEST_LAUNCH_ORPHAN") {
        let mut cmd = Command::new(app::binary());
        cmd.args(["artisan", "horizon:work", &marker])
            .env("HORIZON_PROBE_HOLD", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // SAFETY: 子进程在 exec 前只创建新会话，不分配内存或持锁。
        unsafe {
            cmd.pre_exec(|| setsid().map(|_| ()).map_err(Into::into));
        }
        let child = Process::start(cmd);
        fs::write(
            std::path::PathBuf::from(env::var_os("APP_BASE_PATH").unwrap()).join("orphan.pid"),
            child.0.id().to_string(),
        )
        .unwrap();
        // 只有将 PID 成功交给验收进程后才退出，让系统接管被测进程。
        std::process::exit(0);
    }
    isolated("purge", || {
        let mut app = App::new();
        app.var(
            "HORIZON_PROBE_MASTER_BASENAME",
            env::var("HORIZON_PROBE_MASTER_BASENAME").unwrap_or_else(|_| "North:東京  1".into()),
        );
        let mut master = Process::start(app.artisan(&["horizon"]));
        let name = until(100, 15, || {
            app.status(&[0, 2])
                .first()
                .map(|v| v["name"].as_str().unwrap().to_string())
        });
        let marker = format!("--supervisor={name}:purge-probe");
        let mut launcher = Command::new(env::current_exe().unwrap());
        launcher
            .args(["--exact", "purge"])
            .env("APP_BASE_PATH", app.root())
            .env("APP_ENV", "testing")
            .env("LOG_CHANNEL", "null")
            .envs(app.vars.iter().map(|(k, v)| (*k, v)))
            .env("HORIZON_TEST_LAUNCH_ORPHAN", &marker);
        capture(launcher, &[0], 15);
        let orphan = Orphan(app.read("orphan.pid").parse().unwrap(), marker);
        until(100, 15, || (ps(orphan.0, "ppid=") == "1").then_some(()));
        assert!(ps(orphan.0, "command=").contains(&orphan.1));
        assert!(app.run(&["horizon:purge"]).contains(&orphan.0.to_string()));
        until(100, 15, || {
            ps(orphan.0, "command=").is_empty().then_some(())
        });
        assert_eq!(app.status(&[0, 2])[0]["pid"], master.0.id());
        master.signal(Signal::TERM);
        master.finish(15, 0);
        assert!(app.status(&[0, 2]).is_empty());
    });
}
