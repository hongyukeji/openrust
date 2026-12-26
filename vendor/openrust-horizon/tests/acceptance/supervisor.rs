use super::app::{App, Process, isolated, redis, until};
use serde_json::{Value, json};
use std::{collections::BTreeSet, thread, time::Duration};

#[test]
fn commands() {
    isolated("supervisor::commands", exercise);
}

#[test]
fn independent_termination_pruning() {
    isolated("supervisor::independent_termination_pruning", || {
        let mut app = App::new();
        app.var("HORIZON_PREFIX", "independent-pruning:");
        let name = "probe:pruning";
        let root = app.root().file_name().unwrap().to_str().unwrap();
        let suffix = name.bytes().map(|b| format!("{b:02x}")).collect::<String>();
        let key = format!("{root}:independent-pruning:{{horizon}}:supervisor:{suffix}");
        let state = || serde_json::from_str::<Value>(&redis(&["GET", &key])).unwrap_or_default();
        let mut command = app.artisan(&[
            "horizon:supervisor",
            name,
            "redis",
            "--queue=first,second",
            "--balance=simple",
            "--max-processes=2",
            "--balance-cooldown=120",
            "--sleep=1",
            "--timeout=12",
            "--force",
        ]);
        command.env("HORIZON_PROBE_INDEPENDENT_PRUNING", "1");
        app.prepare();
        let mut supervisor = Process::start(command);
        let survivor = until(150, 18, || {
            let state = state();
            let workers = state["workers"].as_array()?;
            assert!(workers.len() <= 2);
            (workers.len() == 2).then(|| {
                workers
                    .iter()
                    .find(|worker| worker["queue"] == "second")
                    .unwrap()["pid"]
                    .clone()
            })
        });
        let job = app.dispatch_to("first", json!({"record_start":true,"wait_for_prune":true}));
        until(100, 18, || {
            app.read("started.log")
                .lines()
                .any(|id| id == job)
                .then_some(())
        });
        app.queue(
            name,
            r"Horizon\SupervisorCommands\Balance",
            json!({"first":0,"second":1}),
            false,
        );
        until(100, 18, || {
            app.root().join("prune-complete").is_file().then_some(())
        });
        assert_eq!(app.read("prune-complete"), "1");
        assert_eq!(
            app.read("completed.log")
                .lines()
                .filter(|id| *id == job)
                .count(),
            1
        );
        until(150, 18, || {
            let state = state();
            let workers = state["workers"].as_array()?;
            (workers.len() == 1).then(|| {
                assert_eq!(workers[0]["queue"], "second");
                assert_eq!(workers[0]["pid"], survivor);
                assert_eq!(workers[0]["terminating"], false);
                assert_eq!(state["unexpected_exits"], 0);
            })
        });
        app.queue(
            name,
            r"Horizon\SupervisorCommands\Terminate",
            json!([]),
            false,
        );
        supervisor.finish(15, 0);
        assert!(state().is_null());
    });
}

fn exercise() {
    let mut app = App::new();
    app.var("HORIZON_PREFIX", "structured-supervisor:");
    let name = "probe:東京 commands";
    let root = app.root().file_name().unwrap().to_str().unwrap();
    let suffix: String = name.bytes().map(|b| format!("{b:02x}")).collect();
    let key = format!("{root}:structured-supervisor:{{horizon}}:supervisor:{suffix}");
    let state = || {
        let raw = redis(&["GET", &key]);
        if raw.is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&raw).unwrap()
        }
    };
    let push = |command: &str, options: Value| {
        app.queue(
            name,
            &format!(r"Horizon\SupervisorCommands\{command}"),
            options,
            false,
        )
    };
    let dispatch = |ms: u64| app.dispatch_to("first", json!({"record_start":true,"sleep_ms":ms}));
    let recorded = |path: &str, id: &str| app.read(path).lines().any(|line| line == id);
    let started = |id: &str| recorded("started.log", id);
    let completed = |id: &str| recorded("completed.log", id);
    let pids = |s: &Value| {
        s["workers"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|w| !w["terminating"].as_bool().unwrap())
            .map(|w| w["pid"].as_u64().unwrap())
            .collect::<BTreeSet<_>>()
    };
    let wait = |f: &dyn Fn() -> bool| until(150, 18, || f().then_some(()));
    let counts =
        |a: u8, b: u8| wait(&|| state()["processes"] == json!({"redis:first":a,"redis:second":b}));
    let args = [
        "horizon:supervisor",
        name,
        "redis",
        "--queue=first,second",
        "--balance=simple",
        "--max-processes=2",
        "--balance-cooldown=120",
        "--sleep=1",
        "--timeout=10",
        "--force",
    ];
    app.prepare();
    push("Terminate", json!({"status":99}));
    for code in [23, 0] {
        let mut process = Process::start(app.artisan(&args));
        counts(1, 1);
        if code == 0 {
            push("Terminate", json!([]));
            process.finish(15, 0);
        } else {
            push("Scale", json!({"invalid":4}));
            push("Pause", json!([]));
            wait(&|| state()["status"] == "paused");
            let job = dispatch(20);
            thread::sleep(Duration::from_millis(1250));
            assert!(!started(&job));
            push("ContinueWorking", json!([]));
            wait(&|| completed(&job));
            push("Pause", json!([]));
            wait(&|| state()["status"] == "paused");
            let before = pids(&state());
            push("Restart", json!([]));
            wait(&|| {
                let s = state();
                let after = pids(&s);
                s["status"] == "running" && after.len() == 2 && before.is_disjoint(&after)
            });
            push("Scale", json!({"scale":5}));
            counts(2, 2);
            assert_eq!(state()["options"]["maxProcesses"], 5);
            push("Balance", json!({"first":"1","second":-1,"unknown":4}));
            counts(1, 0);
            let job = dispatch(2400);
            wait(&|| started(&job));
            app.probe(
                "HORIZON_PROBE_WRAPPER_TERMINATE",
                json!({"name":name,"status":code}),
            );
            process.finish(15, code);
            assert!(completed(&job));
        }
        assert!(state().is_null());
    }
    let events = || app.read("restart-events.jsonl");
    let reports = || app.read("process-reports.log");
    let offset = events().lines().count();
    let mut cmd = app.artisan(&args);
    cmd.arg("--min-processes=2")
        .arg(format!(
            "--directory={}",
            app.root().join("missing-worker-directory").display()
        ))
        .env("HORIZON_PROBE_FAIL_LOOP_DISPATCH", "1")
        .env("HORIZON_PROBE_RECORD_PROCESS_REPORTS", "1");
    let mut process = Process::start(cmd);
    let initial = until(150, 18, || {
        let s = state();
        (!s.is_null()).then_some(s)
    });
    assert_eq!(initial["status"], "running");
    assert_eq!(initial["workers"], json!([]));
    wait(&|| recorded("loop-errors.log", "SupervisorLooped"));
    assert!(reports().lines().count() >= 2);
    wait(&|| events().lines().count() >= offset + 2 && reports().lines().count() >= 4);
    let failures = events()
        .lines()
        .skip(offset)
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(failures.len(), 2);
    for (event, q) in failures.iter().zip(["first", "second"]) {
        assert_eq!(event["name"], "UnableToLaunchProcess");
        assert_eq!(event["queue"], q);
        for k in ["pid", "exit_code"] {
            assert_eq!(event.get(k), Some(&Value::Null));
        }
    }
    // Windows 的 CreateProcess 将缺失的工作目录报告为 ERROR_DIRECTORY。
    let directory_error = if cfg!(windows) {
        "NotADirectory"
    } else {
        "NotFound"
    };
    assert_eq!(reports().lines().collect::<Vec<_>>(), [directory_error; 4]);
    push("Terminate", json!([]));
    process.finish(15, 0);
    assert!(state().is_null());

    // 负载下降后又上升，在途 Worker 仍须占用原来的进程名额。
    let mut jobs = (0..3).map(|_| dispatch(9000)).collect::<Vec<_>>();
    let mut auto = Process::start(app.artisan(&[
        "horizon:supervisor",
        name,
        "redis",
        "--queue=first",
        "--balance=auto",
        "--max-processes=3",
        "--balance-cooldown=1",
        "--balance-max-shift=1",
        "--sleep=1",
        "--timeout=15",
        "--force",
    ]));
    wait(&|| jobs.iter().all(|j| started(j)));
    wait(&|| {
        state()["workers"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|w| w["terminating"] == true)
    });
    jobs.extend((0..4).map(|_| dispatch(100)));
    wait(&|| {
        assert!(state()["workers"].as_array().unwrap().len() <= 3);
        jobs.iter().all(|j| completed(j))
    });
    push("Terminate", json!([]));
    auto.finish(15, 0);
}
