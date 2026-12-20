use super::app::{App, Process, isolated, ps, redis, until, wait_status};
use rustix::process::{Pid, Signal, kill_process};
use serde_json::{Value, json};

#[test]
fn blocking() {
    isolated("ownership::blocking", || takeover(true))
}
#[test]
fn polling() {
    isolated("ownership::polling", || takeover(false))
}

// 在任何断言失败时也先恢复暂停的父进程，供进程守卫正常关停。
pub(super) struct Stopped(Pid);
impl Stopped {
    pub(super) fn stop(id: u32) -> Self {
        let pid = Pid::from_raw(id.try_into().unwrap()).unwrap();
        kill_process(pid, Signal::STOP).unwrap();
        let guard = Self(pid);
        until(200, 12, || ps(id, "stat=").starts_with('T').then_some(()));
        guard
    }
}
impl Drop for Stopped {
    fn drop(&mut self) {
        let _ = kill_process(self.0, Signal::CONT);
    }
}

fn takeover(blocking: bool) {
    let mut app = App::new();
    rusqlite::Connection::open(app.root().join("database.sqlite")).unwrap().execute_batch(
 "CREATE TABLE failed_jobs (id INTEGER PRIMARY KEY, uuid TEXT UNIQUE, connection TEXT, queue TEXT, payload TEXT, exception TEXT, failed_at TEXT)").unwrap();
    app.var("HORIZON_PREFIX", "child-ownership:");
    if blocking {
        app.var("HORIZON_PROBE_BLOCK_FOR", "20")
    }
    let mut master = Process::start(app.artisan(&["horizon"]));
    let done = |id: &str| app.read("completed.log").contains(id);
    let dispatch = |q: &str| app.dispatch_to(q, json!({}));
    let id = dispatch("default");
    until(200, 12, || done(&id).then_some(()));
    let mut active = until(200, 12, || {
        app.status(&[0, 1, 2])
            .into_iter()
            .next()
            .filter(|r| !r["workers"].as_array().unwrap().is_empty())
    });
    assert_eq!(active["pid"], master.0.id());
    let name = active["name"].as_str().unwrap().to_owned();
    let supervisor = active["supervisors"][0].as_str().unwrap().to_owned();
    let root = app.root().file_name().unwrap().to_str().unwrap();
    let prefix = format!("{root}:child-ownership:{{horizon}}:");
    let suffix: String = supervisor.bytes().map(|b| format!("{b:02x}")).collect();
    let owner = format!("{prefix}master-owner:{name}");
    let master_key = format!("{prefix}master:{name}");
    let child_key = format!("{prefix}supervisor:{suffix}");
    let commands = format!("{prefix}commands:{suffix}");
    let master_commands = format!("{prefix}commands:queued:master:{name}");
    let structured = format!("{prefix}commands:queued:{supervisor}");
    let successor = json!({"command":"SuccessorProbe","options":[]}).to_string();
    let stale = redis(&["GET", &owner]);
    let new = uuid::Uuid::new_v4().to_string();
    assert!(!stale.is_empty());
    assert_ne!(stale, new);
    let get = |key: &str| serde_json::from_str::<Value>(&redis(&["GET", key])).unwrap();
    let mut child = get(&child_key);
    let child_pid = u32::try_from(child["pid"].as_u64().unwrap()).unwrap();
    assert_eq!(ps(child_pid, "ppid="), master.0.id().to_string());
    let old_master = Stopped::stop(master.0.id());
    let old_supervisor = Stopped::stop(child_pid);
    child["probe"] = json!("replacement");
    active["environment"] = json!("replacement");
    let ready = format!("{root}:queues:default");
    let notify = format!("{ready}:notify");
    let reserved = format!("{ready}:reserved");
    let staging = format!("{root}:queues:takeover-staging");
    let mut keys = vec![
        owner.as_str(),
        &master_key,
        &child_key,
        &commands,
        &master_commands,
        &structured,
    ];
    let staged = blocking.then(|| {
        keys.extend([staging.as_str(), ready.as_str(), notify.as_str()]);
        let job = dispatch("takeover-staging");
        until(200, 12, || {
            redis(&["CLIENT", "LIST"])
                .lines()
                .any(|line| line.contains("flags=b") && line.contains("cmd=blpop"))
                .then_some(())
        });
        job
    });
    let count = keys.len().to_string();
    let mut args = vec!["EVAL", TAKEOVER, &count];
    args.extend(keys);
    let a = active.to_string();
    let c = child.to_string();
    args.extend([new.as_str(), &a, &c, &successor]);
    assert_eq!(redis(&args), "1");
    let job = staged.unwrap_or_else(|| dispatch("default"));
    let exited = |pid| {
        let state = ps(pid, "stat=");
        state.is_empty() || state.starts_with('Z')
    };
    let workers = child["workers"].as_array().unwrap();
    assert!(!workers.is_empty());
    until(200, 12, || {
        workers
            .iter()
            .all(|w| exited(w["pid"].as_u64().unwrap().try_into().unwrap()))
            .then_some(())
    });
    assert!(!done(&job));
    assert_eq!(
        serde_json::from_str::<Value>(&redis(&["LINDEX", &ready, "0"])).unwrap()["attempts"],
        0
    );
    assert_eq!(redis(&["ZCARD", &reserved]), "0");
    assert_eq!(redis(&["LLEN", &notify]), "1");
    let run = |args: &[&str], token: &str| {
        let mut cmd = app.artisan(args);
        cmd.env("HORIZON_MASTER_NAME", &name)
            .env("HORIZON_MASTER_OWNER", token);
        wait_status(&mut cmd.spawn().unwrap(), 15).code().unwrap()
    };
    let args = [
        "horizon:work",
        "redis",
        "--once",
        "--force",
        &format!("--supervisor={supervisor}"),
    ];
    assert_ne!(run(&args, &stale), 0);
    assert!(!done(&job));
    assert_eq!(run(&args, &new), 0);
    assert!(done(&job));
    assert_eq!(redis(&["LLEN", &ready]), "0");
    assert_eq!(redis(&["LLEN", &notify]), "0");
    assert_eq!(redis(&["ZCARD", &reserved]), "0");
    let ordinary = dispatch("default");
    assert_eq!(
        run(&["queue:work", "redis", "--once", "--force"], &stale),
        0
    );
    assert!(done(&ordinary));
    drop(old_supervisor);
    until(200, 12, || exited(child_pid).then_some(()));
    drop(old_master);
    assert_ne!(wait_status(&mut master.0, 12).code(), Some(0));
    assert_eq!(get(&master_key)["environment"], "replacement");
    assert_eq!(get(&child_key), child);
    assert_eq!(redis(&["LRANGE", &commands, "0", "-1"]), "continue");
    for key in [master_commands, structured] {
        assert_eq!(redis(&["LRANGE", &key, "0", "-1"]), successor);
    }
}

const TAKEOVER: &str = r#"
redis.call('SET', KEYS[1], ARGV[1], 'EX', 60)
redis.call('SET', KEYS[2], ARGV[2], 'EX', 60)
redis.call('SET', KEYS[3], ARGV[3], 'EX', 60)
redis.call('RPUSH', KEYS[4], 'continue')
redis.call('RPUSH', KEYS[5], ARGV[4])
redis.call('RPUSH', KEYS[6], ARGV[4])
if #KEYS == 9 then
    redis.call('RPUSH', KEYS[8], redis.call('LPOP', KEYS[7]))
    redis.call('RPUSH', KEYS[9], 1)
end
return 1
"#;
