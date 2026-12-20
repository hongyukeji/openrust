//! 原生 Master 进程树、控制命令和仪表盘共用一个一次性实例。
use super::app::{App, Process, capture, isolated, ps, redis, until, wait_status};
#[path = "../../../../tests/support/live_http.rs"]
mod live_http;
use live_http::Server;
use rustix::process::{Pid, Signal, kill_process, test_kill_process};
use serde_json::{Value, json};
use std::{
    env, fs,
    net::TcpListener,
    process::Command,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[test]
fn lifecycle() {
    isolated("process::lifecycle", exercise);
}

fn id(value: &Value) -> u32 {
    value.as_u64().unwrap().try_into().unwrap()
}
fn pids(row: &Value) -> Vec<u32> {
    row["workers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| id(&w["pid"]))
        .collect()
}
fn pid(n: u32) -> Pid {
    Pid::from_raw(n.try_into().unwrap()).unwrap()
}
fn gone(n: u32) -> bool {
    test_kill_process(pid(n)) == Err(rustix::io::Errno::SRCH)
}
fn kill(n: u32) {
    kill_process(pid(n), Signal::KILL).unwrap();
}
fn wait(mut test: impl FnMut() -> bool) {
    until(200, 25, || test().then_some(()))
}
fn sleep(ms: u64) {
    thread::sleep(Duration::from_millis(ms))
}
fn wait_master(app: &App, test: impl Fn(&Value) -> bool) -> Value {
    until(200, 25, || {
        app.status(&[0, 1, 2]).into_iter().next().filter(&test)
    })
}
fn has_workers(row: &Value) -> bool {
    !pids(row).is_empty()
}
fn dispatch(app: &App, data: Value, queue: Option<&str>) -> String {
    let mut cmd = app.command(&[]);
    cmd.env("HORIZON_PROBE_DISPATCH", data.to_string())
        .env("HORIZON_PROBE_DISPATCH_UUID", "0");
    if let Some(q) = queue {
        cmd.env("HORIZON_PROBE_DISPATCH_QUEUE", q);
    }
    capture(cmd, &[0], 15).trim().to_owned()
}
fn lines(app: &App, path: &str) -> Vec<Value> {
    app.read(path)
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}
fn deployments(app: &App, name: &str) -> Vec<Value> {
    lines(app, "deployment-events.jsonl")
        .into_iter()
        .filter(|e| e["master"] == name)
        .collect()
}
fn history(app: &App, name: &str, n: Option<u32>) -> Vec<Value> {
    lines(app, "restart-events.jsonl")
        .into_iter()
        .filter(|e| e["supervisor"] == name && e.get("pid") == Some(&json!(n)))
        .collect()
}
fn restarted(app: &App, s: &str, n: u32, code: i32, expired: bool) {
    let entry =
        |kind: &str| json!({"name":kind,"supervisor":s,"queue":"default","pid":n,"exit_code":code});
    let mut expected = vec![entry("WorkerProcessRestarting")];
    if expired {
        expected.push(entry("UnableToLaunchProcess"))
    }
    assert_eq!(history(app, s, Some(n)), expected);
}
fn matching(row: &Value) {
    let suffix = row["name"]
        .as_str()
        .unwrap()
        .strip_prefix(row["basename"].as_str().unwrap())
        .unwrap()
        .strip_prefix('-')
        .unwrap();
    assert!(suffix.len() == 4 && suffix.bytes().all(|b| b.is_ascii_alphanumeric()));
}
fn stop(app: &App, master: &mut Process) {
    master.signal(Signal::TERM);
    master.finish(15, 0);
    assert!(app.status(&[0, 1, 2]).is_empty());
}
fn logged(app: &App, args: &[&str], path: &str) -> Process {
    let mut cmd = app.artisan(args);
    cmd.stdout(fs::File::create_new(app.root().join(path)).unwrap());
    Process::start(cmd)
}
struct Dashboard {
    server: Server,
    path: String,
}
impl Dashboard {
    fn start(app: &App) -> Self {
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
            .to_string();
        let mut cmd = app.artisan(&[
            "serve",
            "--host=127.0.0.1",
            &format!("--port={port}"),
            "--tries=0",
        ]);
        cmd.env("APP_PORT", &port);
        let server = Server::launch(&mut cmd);
        let path = format!(
            "/{}",
            env::var("HORIZON_PATH")
                .unwrap_or_else(|_| "horizon".into())
                .trim_matches('/')
        );
        let site = Self { server, path };
        wait(|| site.request("", true).status() == 200);
        for path in ["", "/api/stats"] {
            assert_eq!(site.request(path, false).status(), 403);
        }
        let response = site.request("", true);
        assert_eq!(response.header("cache-control"), Some("no-store"));
        assert!(
            response
                .header("content-security-policy")
                .unwrap()
                .contains("frame-ancestors 'none'")
        );
        site
    }
    fn request(&self, path: &str, access: bool) -> live_http::Reply {
        self.server.send(
            "GET",
            &format!("{}{path}", self.path),
            "*/*",
            access.then_some(("x-test-operator", "operator")),
        )
    }
    fn api(&self, path: &str) -> Value {
        let response = self.request(path, true);
        assert_eq!(response.status(), 200);
        serde_json::from_str(&response.body).unwrap()
    }
    fn stats(&self) -> Value {
        self.api("/api/stats")
    }
    fn metric(&self, name: &str) -> u64 {
        self.stats()["queues"][0]["metrics"][name].as_u64().unwrap()
    }
    fn recent(&self, test: impl Fn(&Value) -> bool) -> bool {
        self.stats()["recent"].as_array().unwrap().iter().any(test)
    }
    fn browser(&self, app: &App) {
        if env::var("HORIZON_TEST_BROWSER").as_deref() == Ok("1") {
            let mut cmd = Command::new("node");
            cmd.arg(
                acceptance::source().join("vendor/openrust-horizon/tests/dashboard_browser.mjs"),
            )
            .arg(format!("http://{}{}", self.server.address, self.path))
            .envs(app.vars.iter().map(|(k, v)| (*k, v)))
            .env("APP_BASE_PATH", app.root());
            assert!(acceptance::run(&mut cmd, 35).success());
        }
    }
}
fn exercise() {
    let mut app = App::new();
    rusqlite::Connection::open(app.root().join("database.sqlite")).unwrap().execute_batch(
 "CREATE TABLE failed_jobs (id INTEGER PRIMARY KEY AUTOINCREMENT, uuid TEXT UNIQUE, connection TEXT, queue TEXT, payload TEXT, exception TEXT, failed_at TEXT)").unwrap();
    app.var("HORIZON_PREFIX", "horizon-probe:");
    app.var("HORIZON_PROBE_ASSERT_QUEUED_STARTUP", "1");
    let prefix = format!(
        "{}:horizon-probe:{{horizon}}:",
        app.root().file_name().unwrap().to_str().unwrap()
    );
    let site = Dashboard::start(&app);
    assert_eq!(site.stats()["masters"], json!([]));
    capture(app.artisan(&["horizon:status"]), &[2], 30);
    for environment in ["unmatched", "empty", "disabled"] {
        let mut cmd = app.artisan(&["horizon", &format!("--environment={environment}")]);
        if environment == "empty" {
            cmd.env("HORIZON_PROBE_EMPTY_DEFAULTS", "1");
        }
        let mut master = Process::start(cmd);
        let state = wait_master(&app, |s| s["environment"] == environment);
        assert_eq!(state["supervisors"], json!([]));
        matching(&state);
        let name = state["name"].as_str().unwrap();
        let expected = if environment == "unmatched" {
            vec![]
        } else {
            vec![
                json!({"name":"MasterSupervisorDeployed","master":name,"environment":environment,"supervisors":[]}),
            ]
        };
        if !expected.is_empty() {
            wait(|| deployments(&app, name) == expected);
        }
        stop(&app, &mut master);
        assert_eq!(deployments(&app, name), expected);
    }
    let basename =
        env::var("HORIZON_TEST_MASTER_BASENAME").unwrap_or_else(|_| "-probe.cluster_one".into());
    app.var("HORIZON_PROBE_MASTER_BASENAME", &basename);
    worker_lifecycle(&app, &site, &prefix, &basename);
    fast_termination(&mut app, &site, &prefix);
    memory_and_watch(&mut app, &site);
    recovery(&app, &site);
}

fn worker_lifecycle(app: &App, site: &Dashboard, prefix: &str, basename: &str) {
    let wait_lock = format!("{prefix}wait_time_monitor");
    let send = |data| dispatch(app, data, None);
    let rows = || app.status(&[0, 1, 2]);
    let completed = || site.metric("completed");
    assert!(
        app.run(&["horizon:pause"])
            .contains("No processes to pause.")
    );
    assert_eq!(redis(&["SET", &wait_lock, "contender", "EX", "30"]), "OK");
    let mut master = logged(app, &["horizon"], "recovery.log");
    wait_master(app, |r| r["pid"] == master.0.id() && has_workers(r));
    assert!(
        app.run(&["horizon:pause"])
            .contains("Sending USR2 signal to processes.")
    );
    wait_master(app, |r| r["status"] == "paused");
    send(json!({"password":"secret-never-exported"}));
    sleep(1200);
    assert_eq!(redis(&["GET", &wait_lock]), "contender");
    assert_eq!(redis(&["DEL", &wait_lock]), "1");
    until(200, 8, || {
        (redis(&["GET", &wait_lock]) == "1").then_some(())
    });
    assert_eq!(redis(&["DEL", &wait_lock]), "1");
    sleep(2200);
    assert_eq!(redis(&["EXISTS", &wait_lock]), "0");
    assert_eq!(site.stats()["queues"][0]["backlog"]["pending"], 1);
    app.run(&["horizon:continue"]);
    wait(|| completed() == 1);
    site.browser(app);
    let initial = wait_master(app, has_workers);
    assert_eq!(initial["basename"], basename);
    matching(&initial);
    let name = initial["name"].as_str().unwrap();
    let mut children = pids(&initial);
    let worker = children[0];
    let command = ps(worker, "command=");
    let sup = format!("{name}:supervisor-1");
    for arg in [
        "artisan horizon:work",
        &format!("--supervisor={sup}"),
        "--name=horizon-probe",
        "--tries=2",
        "--backoff=1,2",
        "--rest=1",
        "--force",
        "--json",
    ] {
        assert!(command.contains(arg), "{arg}: {command}");
    }
    assert!(ps(worker, "ni=").parse::<i32>().unwrap() >= 1);
    let suffix: String = sup.bytes().map(|b| format!("{b:02x}")).collect();
    let child: Value =
        serde_json::from_str(&redis(&["GET", &format!("{prefix}supervisor:{suffix}")])).unwrap();
    assert_eq!(child["master"], name);
    assert_eq!(child["basename"], basename);
    assert_eq!(initial["targets"]["supervisor-1"], json!([1]));
    assert_eq!(site.stats()["masters"][0]["name"], name);
    assert_eq!(site.api("/api/masters")[0]["name"], name);
    assert!(app.run(&["horizon:list"]).contains(&format!(
        "{name}\t{}\t{}\t",
        master.0.id(),
        sup.split_once(':').unwrap().1
    )));
    assert!(
        app.run(&["horizon:supervisor-status", &sup])
            .contains("is running")
    );
    app.run(&["horizon:purge"]);
    assert_eq!(
        deployments(app, name),
        vec![
            json!({"name":"MasterSupervisorDeployed","master":name,"environment":"testing","supervisors":[sup]})
        ]
    );
    let parent = ps(worker, "ppid=").parse().unwrap();
    assert_eq!(ps(parent, "ppid="), master.0.id().to_string());
    assert!(ps(parent, "command=").contains(&format!("artisan horizon:supervisor {sup}")));
    for (action, expected) in [("pause", "paused"), ("continue", "running")] {
        app.run(&[&format!("horizon:{action}-supervisor"), &sup]);
        wait(|| {
            app.run(&["horizon:supervisor-status", &sup])
                .contains(expected)
        });
    }
    assert!(app.run(&["horizon:list"]).contains(name));
    assert!(app.run(&["horizon:supervisors"]).contains(&sup));
    assert!(
        !app.root()
            .join("restart-events.jsonl")
            .try_exists()
            .unwrap()
    );
    kill(worker);
    let recovered = wait_master(app, |s| {
        id(&s["unexpected_exits"]) >= 1 && has_workers(s) && !pids(s).contains(&worker)
    });
    children.extend(pids(&recovered));
    restarted(app, &sup, worker, 137, true);
    send(json!({"sleep_ms":1500,"probe_output":"recovered-worker"}));
    for _ in 0..3 {
        send(json!({"sleep_ms":1500}));
    }
    children.extend(pids(&wait_master(app, |r| pids(r).len() == 2)));
    wait(|| completed() == 5);
    assert!(rows().iter().all(|r| pids(r).len() <= 2));
    let old = pids(&rows()[0]);
    kill(parent);
    let rebuilt = wait_master(app, |r| {
        id(&r["unexpected_exits"]) >= 2
            && has_workers(r)
            && pids(r).iter().all(|n| !old.contains(n))
    });
    children.extend(pids(&rebuilt));
    wait(|| old.iter().copied().all(gone));
    let failed = send(json!({"fail":true,"token":"private-token"}));
    wait(|| site.metric("failed") == 1);
    assert_eq!(
        site.stats()["recent"]
            .as_array()
            .unwrap()
            .iter()
            .find(|j| j["id"] == failed)
            .unwrap()["attempts"],
        2
    );
    assert!(app.run(&["horizon:failed"]).contains(&failed));
    app.run(&["horizon:retry", &failed]);
    wait(|| site.metric("failed") == 2);
    let stats = site.stats();
    let retried = stats["recent"]
        .as_array()
        .unwrap()
        .iter()
        .find(|j| j["status"] == "failed" && j["id"] != failed)
        .unwrap()["id"]
        .as_str()
        .unwrap();
    app.run(&["horizon:forget", retried]);
    capture(app.artisan(&["horizon:forget", retried]), &[1], 30);
    let text = site.stats().to_string();
    assert!(!text.contains("secret-never-exported") && !text.contains("private-token"));
    app.run(&["horizon:pause"]);
    wait_master(app, |r| r["status"] == "paused");
    sleep(1200);
    send(json!({}));
    let before = completed();
    sleep(1500);
    assert_eq!(completed(), before);
    app.run(&["horizon:continue"]);
    wait(|| completed() == before + 1);
    send(json!({"sleep_ms":2000}));
    wait(|| site.recent(|j| j["status"] == "processing"));
    children.extend(pids(&rows()[0]));
    stop(app, &mut master);
    for text in [
        "worker-out-東京-recovered-worker",
        "worker-err-recovered-worker",
    ] {
        assert_eq!(app.read("recovery.log").matches(text).count(), 1);
    }
    wait(|| completed() == before + 2);
    assert!(children.into_iter().all(gone));
    app.run(&["down"]);
    let forced = app.dispatch(json!({}));
    let mut master = Process::start(app.artisan(&["horizon"]));
    wait_master(app, has_workers);
    wait(|| app.read("completed.log").contains(&forced));
    app.run(&["up"]);
    wait(|| completed() == before + 3);
    peers(app, &mut master, prefix, basename);
}

fn peers(app: &App, master: &mut Process, prefix: &str, basename: &str) {
    let host = capture(Command::new("hostname"), &[0], 5).trim().to_owned();
    let mut sleep = Command::new("sleep");
    sleep.arg("60");
    let mut peer = Process::start(sleep);
    let peers = [
        (
            "remote-master-probe",
            format!("other-{host}"),
            basename.to_owned(),
        ),
        ("another-local-group", host, format!("{basename}_other")),
    ];
    let masters = format!("{prefix}masters");
    for (name, host, base) in &peers {
        let body =
            json!({"name":name,"pid":peer.0.id(),"host":host,"basename":base,"status":"running"});
        assert_eq!(
            redis(&[
                "SET",
                &format!("{prefix}master:{name}"),
                &body.to_string(),
                "EX",
                "15"
            ]),
            "OK"
        );
        redis(&[
            "ZADD",
            &masters,
            &SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_millis()
                .to_string(),
            name,
        ]);
    }
    for (action, expected) in [
        ("pause", "paused"),
        ("continue", "running"),
        ("terminate", ""),
    ] {
        let text = app.run(&[&format!("horizon:{action}")]);
        assert!(
            text.contains(&format!("Process: {}", master.0.id()))
                && !text.contains(&format!("Process: {}", peer.0.id()))
        );
        if action == "terminate" {
            master.finish(15, 0)
        } else {
            wait(|| {
                app.status(&[0, 1, 2])
                    .iter()
                    .any(|s| s["pid"] == master.0.id() && s["status"] == expected)
            });
        }
        peer.alive();
        let key = if action == "terminate" {
            "terminate"
        } else {
            "paused"
        };
        assert_eq!(redis(&["EXISTS", &format!("{prefix}{key}")]), "0");
    }
    for (name, _, _) in peers {
        redis(&["ZREM", &masters, name]);
        redis(&["DEL", &format!("{prefix}master:{name}")]);
    }
    peer.signal(Signal::TERM);
    wait_status(&mut peer.0, 5);
    assert!(app.status(&[0, 1, 2]).is_empty());
}

fn fast_termination(app: &mut App, site: &Dashboard, prefix: &str) {
    let checkpoint = app.vars.len();
    app.var("HORIZON_PROBE_FAST_TERMINATION", "1");
    app.var("HORIZON_PROBE_WORKER_TIMEOUT", "22");
    for drain in [false, true] {
        let job = dispatch(app, json!({"sleep_ms":if drain{12000}else{3000}}), None);
        let mut master = Process::start(app.artisan(&["horizon"]));
        let has = |status: &str| site.recent(|j| j["id"] == job && j["status"] == status);
        wait(|| has("processing"));
        let current = &app.status(&[0, 1, 2])[0];
        let workers = pids(current);
        let key = format!("{prefix}master-owner:{}", current["name"].as_str().unwrap());
        let owner = redis(&["GET", &key]);
        assert!(!owner.is_empty());
        let started = Instant::now();
        if drain {
            app.run(&["horizon:terminate", "--wait"]);
            assert_eq!(redis(&["PEXPIRE", &key, "5000"]), "1");
            until(200, 7, || {
                (redis(&["PTTL", &key]).parse::<i64>().unwrap() > 7500).then_some(())
            });
            assert_eq!(redis(&["GET", &key]), owner);
            master.alive();
        } else {
            app.run(&["horizon:terminate"]);
        }
        master.finish(18, 0);
        let elapsed = started.elapsed();
        assert_eq!(redis(&["EXISTS", &key]), "0");
        if drain {
            assert!(has("completed"));
        } else {
            assert!(elapsed < Duration::from_millis(2500), "{elapsed:?}");
            wait(|| has("completed"));
        }
        wait(|| workers.iter().copied().all(gone));
        assert!(app.status(&[0, 1, 2]).is_empty());
    }
    app.vars.truncate(checkpoint);
}

fn memory_and_watch(app: &mut App, site: &Dashboard) {
    let checkpoint = app.vars.len();
    for fail in [false, true] {
        if fail {
            app.var("HORIZON_PROBE_FAIL_LOOP_DISPATCH", "1");
        }
        capture(
            app.artisan(&["horizon:supervisor", "memory-probe", "redis", "--memory=1"]),
            &[12],
            30,
        );
        app.var("HORIZON_PROBE_MEMORY_LIMIT", "1");
        capture(app.artisan(&["horizon"]), &[12], 30);
        app.vars.truncate(checkpoint);
    }
    assert!(app.status(&[0, 1, 2]).is_empty());
    let events = lines(app, "memory-events.jsonl");
    assert_eq!(events.len(), 4);
    for (n, event) in events.iter().enumerate() {
        if n % 2 == 0 {
            assert_eq!(event["event"], "SupervisorOutOfMemory");
            assert_eq!(event["name"], "memory-probe");
        } else {
            assert_eq!(event["event"], "MasterSupervisorOutOfMemory");
        }
        assert!(
            !event["name"].as_str().unwrap().is_empty()
                && event["usage"].as_f64().unwrap() > 1.0
                && event["limit"] == 1
        );
    }
    for kind in ["SupervisorLooped", "MasterSupervisorLooped"] {
        assert!(app.read("loop-errors.log").lines().any(|s| s == kind));
    }
    let watched = app.root().join("routes/web.rs");
    fs::create_dir(watched.parent().unwrap()).unwrap();
    fs::write(&watched, "// first version\n").unwrap();
    let mut master = logged(app, &["horizon:listen", "--poll"], "listen.log");
    let old = wait_master(app, has_workers);
    dispatch(app, json!({"probe_output":"listen-before"}), None);
    wait(|| app.read("listen.log").contains("worker-err-listen-before"));
    fs::write(&watched, "// changed version\n").unwrap();
    wait_master(app, |s| s["name"] != old["name"] && has_workers(s));
    dispatch(app, json!({"probe_output":"listen-after"}), None);
    wait(|| app.read("listen.log").contains("worker-err-listen-after"));
    master.signal(Signal::TERM);
    master.finish(20, 0);
    assert!(app.status(&[0, 1, 2]).is_empty());
    assert!(
        app.run(&["horizon:timeout", "testing"])
            .contains("5 seconds")
    );
    app.run(&["horizon:snapshot"]);
    app.run(&["horizon:snapshot"]);
    app.run(&["horizon:forget", "--all"]);
    assert_eq!(app.run(&["horizon:failed"]).trim(), "[]");
    app.run(&["horizon:clear-metrics"]);
    assert_eq!(site.metric("attempts"), 0);
    dispatch(app, json!({}), None);
    assert!(
        app.run(&["horizon:clear", "redis", "--queue=default", "--force"])
            .contains("Cleared 1 jobs")
    );
    assert_eq!(site.stats()["queues"][0]["backlog"]["pending"], 0);
    app.run(&["horizon:purge"]);
    capture(
        app.artisan(&["horizon:purge", "--signal=invalid"]),
        &[1],
        30,
    );
}

fn recovery(app: &App, site: &Dashboard) {
    let launch = |s: &str| Process::start(app.artisan(&["horizon", &format!("--environment={s}")]));
    let mut master = launch("cooldown");
    let first = wait_master(app, has_workers);
    let sup = first["workers"][0]["supervisor"].as_str().unwrap();
    let one = pids(&first)[0];
    sleep(1200);
    let start = Instant::now();
    kill(one);
    let replacement = |n: u32, seconds: u64| {
        until(200, seconds, || {
            app.status(&[0, 1, 2])
                .into_iter()
                .next()
                .and_then(|r| pids(&r).into_iter().next())
                .filter(|next| *next != n)
        })
    };
    let two = replacement(one, 25);
    restarted(app, sup, one, 137, true);
    for _ in 0..3 {
        dispatch(app, json!({}), None);
    }
    let three = replacement(two, 25);
    restarted(app, sup, two, 0, false);
    kill(three);
    wait_master(app, |r| r["unexpected_exits"] == 2 && !has_workers(r));
    sleep(2200);
    assert!(!has_workers(&app.status(&[0, 1, 2])[0]));
    assert!(history(app, sup, Some(three)).is_empty());
    assert!([one, two, three].into_iter().all(gone));
    let four = replacement(0, 65);
    assert!(start.elapsed() >= Duration::from_secs(60));
    assert_ne!(three, four);
    restarted(app, sup, three, 137, true);
    stop(app, &mut master);
    assert!(gone(four));

    let mut master = launch("spawn");
    let state = wait_master(app, |r| !r["supervisors"].as_array().unwrap().is_empty());
    let sup = state["supervisors"][0].as_str().unwrap();
    let failed = wait_master(app, |r| id(&r["unexpected_exits"]) > 0);
    assert!(!has_workers(&failed));
    assert!(history(app, sup, None).is_empty());
    fs::create_dir(app.root().join("worker-cwd")).unwrap();
    let restored = replacement(0, 25);
    assert!(
        app.run(&["horizon:supervisor-status", sup])
            .contains("is running")
    );
    assert_eq!(app.status(&[0, 1, 2])[0]["supervisors"], json!([sup]));
    stop(app, &mut master);
    assert!(gone(restored));

    let names = ["出库 汇总:报表", "  打包复核"];
    let jobs = names.map(|q| dispatch(app, json!({}), Some(q)));
    let mut master = launch("queue-names");
    let row = wait_master(app, has_workers);
    assert_eq!(row["workers"][0]["queue"], names.join(","));
    wait(|| {
        let stats = site.stats();
        jobs.iter().all(|id| {
            stats["recent"]
                .as_array()
                .unwrap()
                .iter()
                .any(|j| j["id"] == *id && j["status"] == "completed")
        })
    });
    let groups = site.api("/api/workload");
    assert_eq!(groups[0]["name"], names.join(","));
    let split = groups[0]["split_queues"].as_object().unwrap();
    assert!(split.keys().map(String::as_str).eq(names));
    for name in names {
        assert_eq!(split[name]["name"], name);
    }
    stop(app, &mut master);
    assert!(gone(pids(&row)[0]));
    let mut master = Process::start(app.artisan(&["horizon"]));
    let last = wait_master(app, has_workers);
    if let Ok(container) = env::var("HORIZON_ACCEPTANCE_REDIS_CONTAINER") {
        let mut inspect = Command::new("docker");
        let id = env::var("HORIZON_ACCEPTANCE_REDIS_ID").unwrap();
        inspect.args([
            "inspect",
            "--format",
            r#"{{.Id}} {{index .Config.Labels "org.openrust.horizon.acceptance.run"}}"#,
            &container,
        ]);
        let label = container.strip_prefix("openrust-horizon-").unwrap();
        assert_eq!(capture(inspect, &[0], 5).trim(), format!("{id} {label}"));
        let mut cmd = Command::new("docker");
        cmd.args(["stop", "--time", "3", &id]);
        capture(cmd, &[0], 25);
    } else {
        assert_eq!(
            env::var("HORIZON_ACCEPTANCE_REDIS_DIRECT").as_deref(),
            Ok("1")
        );
        let url = env::var("HORIZON_TEST_REDIS_URL").unwrap();
        let mut c = redis::Client::open(url)
            .unwrap()
            .get_connection_with_timeout(Duration::from_secs(5))
            .unwrap();
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        for option in ["save", "appendonly"] {
            let config = redis::cmd("CONFIG")
                .arg("GET")
                .arg(option)
                .query::<Vec<String>>(&mut c)
                .unwrap();
            assert_eq!(
                config,
                [option, if option == "save" { "" } else { "no" }],
                "直连模式只允许一次性、禁用持久化的 Redis"
            );
        }
        let err = redis::cmd("SHUTDOWN")
            .arg("NOSAVE")
            .query::<()>(&mut c)
            .unwrap_err();
        assert!(err.is_connection_dropped());
    }
    assert_ne!(wait_status(&mut master.0, 25).code(), Some(0));
    assert!(pids(&last).into_iter().all(gone));
}
