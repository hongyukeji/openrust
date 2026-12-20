use super::{
    app::{App, Process, isolated, redis, until, wait_status},
    ownership::Stopped,
};
use serde_json::{Value, json};
use std::{fs, path::PathBuf};
use uuid::Uuid;

#[test]
fn transports() {
    isolated("custom::transports", || {
        exercise(false);
        exercise(true)
    });
}

struct Hold(PathBuf);
impl Drop for Hold {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn exercise(file: bool) {
    let mut app = App::new();
    app.var("HORIZON_PREFIX", "custom-metadata:");
    app.var(
        "HORIZON_PROBE_CUSTOM_COMMAND_QUEUE",
        if file { "file" } else { "1" },
    );
    app.var(
        "HORIZON_PROBE_COMMAND_HANDLERS",
        if file { "1" } else { "0" },
    );
    app.var("HORIZON_PROBE_PRELOAD_MASTER_COMMAND", "1");
    app.prepare();
    let queue = |name: &str, action: &str, mut data: Value| {
        data["name"] = json!(name);
        data["action"] = json!(action);
        data["bound"] = json!(true);
        app.probe("HORIZON_PROBE_COMMAND_QUEUE", data)
    };
    let read = |name: &str, action: &str| {
        serde_json::from_str::<Value>(&queue(name, action, json!({}))).unwrap()
    };
    let push = |name: &str, command: &str, options: Value| {
        queue(name, "push", json!({"command":command,"options":options}));
    };
    for cmd in ["first", "second"] {
        push("public-api", cmd, json!({"identifier":cmd}));
    }
    assert_eq!(
        read("public-api", "pending"),
        json!([{"command":"first","options":{"identifier":"first"}},{"command":"second","options":{"identifier":"second"}}])
    );
    push("public-api", "discard", json!([]));
    queue("public-api", "flush", json!({}));
    assert_eq!(read("public-api", "pending"), json!([]));
    push("standalone", super::TERMINATE, json!({"status":17}));
    let mut standalone =
        Process::start(app.artisan(&["horizon:supervisor", "standalone", "redis", "--timeout=5"]));
    until(150, 16, || {
        app.supervisor_status("standalone")
            .contains("is running")
            .then_some(())
    });
    standalone.alive();
    let target = read("standalone", "target");
    assert_eq!(target.get("scope"), Some(&Value::Null));
    app.probe(
        "HORIZON_PROBE_WRAPPER_TERMINATE",
        json!({"name":"standalone","status":23}),
    );
    standalone.finish(15, 23);
    let mut master = Process::start(app.artisan(&["horizon"]));
    let rows = || app.status(&[0, 1, 2]);
    let wait =
        |predicate: &dyn Fn(&Value) -> bool| until(150, 16, || rows().into_iter().find(predicate));
    let ready = wait(&|r| !r["workers"].as_array().unwrap().is_empty());
    let name = ready["name"].as_str().unwrap();
    let child = format!("{name}:supervisor-1");
    assert_eq!(ready["supervisors"], json!([child]));
    let mq = format!("master:{name}");
    let scope = read(&mq, "target")["scope"].as_str().unwrap().to_owned();
    Uuid::parse_str(&scope).unwrap();
    assert_eq!(read(&child, "target")["scope"], scope);
    app.probe(
        "HORIZON_PROBE_DEPLOY_PLAN",
        json!({"master":name,"environment":"public-plan"}),
    );
    let ready = wait(&|r| {
        r["workers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["queue"] == "planned")
    });
    assert_eq!(
        ready["supervisors"],
        json!([child, format!("{name}:planned")])
    );
    app.run(&["horizon:pause"]);
    wait(&|r| r["status"] == "paused");
    push(
        &mq,
        if file {
            r"Probe\Restart"
        } else {
            r"Horizon\SupervisorCommands\Restart"
        },
        json!([]),
    );
    let old = ready["workers"].as_array().unwrap();
    wait(&|r| {
        let workers = r["workers"].as_array().unwrap();
        r["status"] == "running"
            && workers.len() == 2
            && workers
                .iter()
                .all(|w| old.iter().all(|o| w["pid"] != o["pid"]))
    });
    let job = app.dispatch(json!({}));
    until(150, 16, || {
        app.read("completed.log").contains(&job).then_some(())
    });
    app.probe("HORIZON_PROBE_SUPERVISOR_MONITOR", name);
    until(150, 16, || {
        let statuses = rows();
        [
            ("reprovision", "wrapper-monitor"),
            ("terminal-override", "wrapper-monitor-custom"),
        ]
        .iter()
        .all(|(s, q)| {
            statuses.iter().any(|r| {
                r["workers"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|w| w["supervisor"] == format!("{name}:monitor-{s}") && w["queue"] == *q)
            })
        })
        .then_some(())
    });
    let hold = Hold(app.root().join("hold-command-read"));
    let stopped = if file {
        fs::File::create_new(&hold.0).unwrap();
        until(150, 16, || {
            (app.read("command-read-scope") == scope).then_some(())
        });
        push(
            &mq,
            r"Probe\Deploy",
            json!({"name":format!("{name}:must-not-run"),"queue":["default"]}),
        );
        None
    } else {
        Some(Stopped::stop(master.0.id()))
    };
    let root = app.root().file_name().unwrap().to_str().unwrap();
    let meta = format!("{root}:custom-metadata:{{horizon}}:");
    let owner = format!("{meta}master-owner:{name}");
    let route = format!("{meta}command-route:{mq}");
    let replacement = Uuid::new_v4().to_string();
    assert_eq!(
        redis(&[
            "EVAL",
            "redis.call('SET',KEYS[1],ARGV[1],'EX',30); redis.call('HSET',KEYS[2],'owner',KEYS[1],'token',ARGV[1]); return 1",
            "2",
            &owner,
            &route,
            &replacement
        ]),
        "1"
    );
    assert_eq!(read(&mq, "target")["scope"], replacement);
    let successor = json!({"command":"Successor","options":["retained"]});
    queue(&mq, "push", successor.clone());
    let key =
        format!("{root}:probe-command-transport:{{horizon}}:commands:scoped:{replacement}:{mq}");
    assert_eq!(redis(&["LLEN", &key]), if file { "0" } else { "1" });
    if file {
        fs::remove_file(&hold.0).unwrap();
    }
    drop(stopped);
    assert_ne!(wait_status(&mut master.0, 15).code(), Some(0));
    assert_eq!(redis(&["GET", &owner]), replacement);
    assert_eq!(read(&mq, "pending"), json!([successor]));
    assert!(
        !app.root()
            .join("command-handlers.jsonl")
            .try_exists()
            .unwrap()
    );
}
