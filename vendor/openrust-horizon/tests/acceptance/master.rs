use super::app::{App, Process, isolated, until};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::PathBuf, thread};

#[test]
fn drain() {
    isolated("master::drain", || exercise(false));
}
#[test]
fn fast() {
    isolated("master::fast", || exercise(true));
}

fn tree(row: &Value) -> BTreeMap<String, (u64, u64)> {
    row["workers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| {
            let pid = w["pid"].as_u64().unwrap();
            #[cfg(target_os = "linux")]
            let ppid = fs::read_to_string(format!("/proc/{pid}/status"))
                .unwrap()
                .lines()
                .find_map(|s| s.strip_prefix("PPid:"))
                .unwrap()
                .trim()
                .parse()
                .unwrap();
            #[cfg(not(target_os = "linux"))]
            let ppid = {
                let out = std::process::Command::new("ps")
                    .args(["-p", &pid.to_string(), "-o", "ppid="])
                    .output()
                    .unwrap();
                assert!(out.status.success());
                String::from_utf8(out.stdout)
                    .unwrap()
                    .trim()
                    .parse()
                    .unwrap()
            };
            (w["supervisor"].as_str().unwrap().to_owned(), (pid, ppid))
        })
        .collect()
}
fn exercise(fast: bool) {
    let mut app = App::new();
    for (k, v) in [
        ("HORIZON_PREFIX", "master-command:"),
        ("HORIZON_PROBE_MASTER_BASENAME", "North:東京 1"),
        ("HORIZON_PROBE_EMPTY_DEFAULTS", "1"),
        ("HORIZON_PROBE_PRELOAD_MASTER_COMMAND", "1"),
        ("HORIZON_PROBE_RECORD_SUPERVISOR_CWD", "1"),
        (
            "HORIZON_PROBE_FAST_TERMINATION",
            if fast { "1" } else { "0" },
        ),
    ] {
        app.var(k, v)
    }
    app.prepare();
    let queue = |v: Value| app.probe("HORIZON_PROBE_COMMAND_QUEUE", v);
    let pending = |name: &str, master: bool| {
        serde_json::from_str::<Vec<Value>>(&queue(
            json!({"name":name,"action":"pending","master":master}),
        ))
        .unwrap()
    };
    let read = || pending("public-probe", false);
    app.queue("public-probe", "One", json!([]), false);
    app.queue(
        "public-probe",
        "Two",
        json!({"nested":[false,"東京"]}),
        false,
    );
    app.queue("other-probe", "Other", json!({}), false);
    let mut batches = thread::scope(|scope| {
        let first = scope.spawn(read);
        let second = scope.spawn(read);
        [first.join().unwrap(), second.join().unwrap()]
    });
    batches.sort_by_key(Vec::len);
    assert_eq!(
        json!(batches),
        json!([[],[{"command":"One","options":[]},{"command":"Two","options":{"nested":[false,"東京"]}}]])
    );
    assert!(read().is_empty());
    queue(json!({"action":"flush","name":"other-probe"}));
    assert!(pending("other-probe", false).is_empty());
    let mut cmd = app.artisan(&["horizon"]);
    cmd.stdout(fs::File::create_new(app.root().join("master.out")).unwrap())
        .stderr(fs::File::create_new(app.root().join("master.err")).unwrap());
    let mut master = Process::start(cmd);
    let pid = master.0.id();
    let rows = || app.status(&[0, 1, 2]);
    let wait =
        |predicate: &dyn Fn(&Value) -> bool| until(150, 15, || rows().into_iter().find(predicate));
    let row = wait(&|r| r["pid"] == pid);
    let name = row["name"].as_str().unwrap();
    let child = format!("{name}:部署 queue");
    let directory = app.root().join("child cwd");
    assert_eq!(row["supervisors"], json!([]));
    app.run(&["horizon:pause"]);
    wait(&|r| r["status"] == "paused");
    app.queue(name, "Unknown", json!({}), true);
    for options in [
        json!({"name":"another-master:foreign"}),
        json!({"name":child,"queue":["added"],"maxProcesses":1,"directory":"child cwd"}),
        json!({"name":child,"queue":["wrong"],"maxProcesses":1}),
    ] {
        queue(json!({"action":"push","name":name,"master":true,"options":options}));
    }
    let paused = wait(&|r| r["supervisors"].as_array().unwrap().contains(&json!(child)));
    assert_eq!(paused["supervisors"], json!([child]));
    assert_eq!(paused["workers"], json!([]));
    app.run(&["horizon:continue"]);
    let failed = wait(&|r| r["unexpected_exits"].as_u64().unwrap() > 0);
    assert_eq!(failed["workers"], json!([]));
    fs::create_dir(&directory).unwrap();
    let live = wait(&|r| !r["workers"].as_array().unwrap().is_empty());
    assert_eq!(live["supervisors"], json!([child]));
    assert_eq!(live["workers"][0]["supervisor"], child);
    assert_eq!(live["workers"][0]["queue"], "added");
    assert_eq!(
        serde_json::from_str::<PathBuf>(&app.read("supervisor-cwd.json"))
            .unwrap()
            .canonicalize()
            .unwrap(),
        directory.canonicalize().unwrap()
    );
    assert!(pending(name, true).is_empty());
    let dispatch = |q: &str, payload: Value| app.dispatch_to(q, payload);
    let completed = |id: &str| {
        until(150, 15, || {
            app.read("completed.log").contains(id).then_some(())
        })
    };
    completed(&dispatch("added", json!({"probe_output":"master-native"})));
    app.probe(
        "HORIZON_PROBE_DEPLOY_PLAN",
        json!({"master":name,"environment":"public-plan"}),
    );
    let planned = format!("{name}:planned");
    let live = wait(&|r| {
        r["workers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["supervisor"] == planned)
    });
    assert_eq!(live["supervisors"], json!([child, planned]));
    let event: Value =
        serde_json::from_str(app.read("deployment-events.jsonl").lines().last().unwrap()).unwrap();
    assert_eq!(event["environment"], "public-plan");
    assert_eq!(event["supervisors"], json!([planned]));
    completed(&dispatch("planned", json!({})));
    let before = tree(&live);
    assert_eq!(before.len(), 2);
    assert!(before.contains_key(&child) && before.contains_key(&planned));
    let active = dispatch(
        "added",
        json!({"record_start":true,"sleep_ms":if fast{10000}else{6000}}),
    );
    until(150, 15, || {
        app.read("started.log").contains(&active).then_some(())
    });
    app.run(&["horizon:pause"]);
    wait(&|r| r["status"] == "paused");
    let queued = dispatch(
        "added",
        json!({"record_start":true,"probe_output":"master-replacement"}),
    );
    app.queue(name, r"Horizon\SupervisorCommands\Restart", json!([]), true);
    let resumed = wait(&|r| r["status"] == "running");
    assert_eq!(resumed["pid"], pid);
    assert_eq!(resumed["name"], name);
    assert!(!app.read("completed.log").contains(&active));
    assert!(!app.read("started.log").contains(&queued));
    let next = wait(&|r| {
        let workers = r["workers"].as_array().unwrap();
        workers.len() == before.len()
            && before.iter().all(|(s, old)| {
                workers
                    .iter()
                    .any(|w| w["supervisor"] == *s && w["pid"] != old.0)
            })
    });
    let after = tree(&next);
    for (s, old) in before {
        assert_ne!(after[&s].1, old.1);
    }
    assert_eq!(next["unexpected_exits"], live["unexpected_exits"]);
    completed(&queued);
    if fast {
        assert!(!app.read("completed.log").contains(&active))
    }
    completed(&active);
    let log = app.read("completed.log");
    let pos = |id: &str| {
        let found = log
            .lines()
            .enumerate()
            .filter_map(|(n, line)| (line == id).then_some(n))
            .collect::<Vec<_>>();
        assert_eq!(found.len(), 1);
        found[0]
    };
    assert_eq!(pos(&queued) < pos(&active), fast);
    app.probe("HORIZON_PROBE_SUPERVISOR_MONITOR", name);
    let mut expected = vec![child, planned];
    for (s, q) in [
        ("reprovision", "wrapper-monitor"),
        ("terminal-override", "wrapper-monitor-custom"),
    ] {
        let sup = format!("{name}:monitor-{s}");
        wait(&|r| {
            r["workers"]
                .as_array()
                .unwrap()
                .iter()
                .any(|w| w["supervisor"] == sup && w["queue"] == q)
        });
        completed(&dispatch(q, json!({})));
        expected.push(sup);
    }
    assert_eq!(rows()[0]["supervisors"], json!(expected));
    app.run(&["horizon:terminate"]);
    master.finish(15, 0);
    let stdout = app.read("master.out");
    for probe in ["master-native", "master-replacement"] {
        for prefix in ["worker-out-東京-", "worker-err-"] {
            assert_eq!(stdout.matches(&format!("{prefix}{probe}")).count(), 1);
        }
    }
    assert!(!app.read("master.err").contains("worker-err-master-native"));
    assert!(rows().is_empty());
}
