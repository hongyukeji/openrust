use super::*;
use std::ops::Deref;
const OWNER: &str = "webhook-recovery-scope";
const ARG: &str = "--scope=webhook-recovery-scope";
const FIXTURE: &str = "FIXTURE_RECOVERY_QUEUE";
const ALLOW: &str = "FIXTURE_REPLAY_ALLOW";
const CRASH: &str = "FIXTURE_CRASH_AFTER_REDIS_ENQUEUE";
const INTENTS: &str = "SELECT COUNT(*) FROM webhook_dispatch_intents";
const CLAIMS: &str = "SELECT COUNT(claim_token) FROM webhook_dispatch_intents";
const REPLAYS: &str = "SELECT COUNT(*) FROM webhook_replays";
const OTHERS: &str = "SELECT queue,COUNT(*) FROM jobs WHERE queue <> 'webhook-recovery' GROUP BY queue ORDER BY queue";
const RECOVER: &str = "webhook-client:recover";
const SWEEP: &[&str] = &[RECOVER, ARG, "--limit=1"];
const PREVIEW: &[&str] = &[RECOVER, ARG, "--limit=1", "--pretend"];
const BACKLOG: &[&str] = &[RECOVER, ARG, "--limit=1", "--pretend", "--backlog"];
const EXHAUSTED: &[&str] = &["webhook-client:exhausted", ARG];
const JOBS: &str = "--queue=webhook-recovery";
const PROCESS: &str = "processing-recovery";
const DISPATCH_MIGRATION: &str = "2026_11_25_000013_create_webhook_dispatch_intents_table.rs";
const BODY: &[u8] = b"durable exact bytes\x00\xff";
fn replay(id: &str) -> [&str; 5] {
    [
        "webhook-client:replay",
        id,
        ARG,
        "--actor=fixture-operator",
        "--reason=checked original receipt",
    ]
}
struct Recovery<'a> {
    host: &'a Host,
    connection: &'static str,
    redis: Option<Service>,
    prefix: String,
}
impl Deref for Recovery<'_> {
    type Target = Host;
    fn deref(&self) -> &Host {
        self.host
    }
}
impl Host {
    pub(super) fn recovery_budget(&mut self) {
        self.with_recovery_queue(true, |recovery| recovery.dispatch_budget());
    }

    pub(super) fn terminal_replay(&mut self) {
        let connection = "foreign-database";
        self.app.vars.push((FIXTURE, connection.into()));
        let recovery = Recovery {
            host: self,
            connection,
            redis: None,
            prefix: String::new(),
        };
        recovery.replay_terminal_failure(b"terminal-replay", 1);
        recovery.replay_terminal_failure(b"terminal-retryable", 2);
        self.app.vars.pop();
    }

    pub(super) fn recovery(&mut self, use_redis: bool) {
        self.with_recovery_queue(use_redis, |r| {
            let unrelated = r.sql(OTHERS);
            let id = r.commit();
            r.outage(&id);
            r.deliver(&id);
            let receipt = r.budget();
            r.replay(&receipt);
            r.deferrals();
            assert_eq!(r.sql(OTHERS), unrelated);
            r.change(&receipt, "created_at=1,processed_at=1");
            assert!(
                r.cli(&["webhook-client:prune", ARG])
                    .contains("已清理 1 条")
            );
            r.reject(r.app.cmd().env(ALLOW, "1"), &replay(&receipt), 20);
            assert_eq!(r.sql(REPLAYS), "0");
            r.late_ack();
        });
    }

    fn with_recovery_queue(&mut self, use_redis: bool, exercise: impl FnOnce(&Recovery<'_>)) {
        let count = self.app.vars.len();
        let connection = if use_redis {
            "redis"
        } else {
            "foreign-database"
        };
        self.app.vars.push((FIXTURE, connection.to_owned()));
        let prefix = format!(
            "{}:",
            self.app.root.path().file_name().unwrap().to_str().unwrap()
        );
        let redis = use_redis.then(|| redis_service::redis8(15));
        if let Some(service) = &redis {
            self.app.vars.extend([
                ("REDIS_URL", format!("redis://{}", service.address(6379))),
                ("REDIS_PREFIX", prefix.clone()),
                ("REDIS_QUEUE_RETRY_AFTER", "8".into()),
            ]);
        }
        exercise(&Recovery {
            host: self,
            connection,
            redis,
            prefix,
        });
        self.app.vars.truncate(count);
    }
}
impl Recovery<'_> {
    fn dispatch_budget(&self) {
        let server = self.launch("dispatch-budget-http", &mut self.app.cmd());
        let bodies: [&[u8]; 3] = [b"slow-first", b"slow-second", b"next-scan"];
        let ids = bodies.map(|body| {
            assert_eq!(self.post("recovery", body).unwrap(), 200);
            self.find("recovery", body)
        });
        drop(server);
        for (index, id) in ids.iter().enumerate() {
            self.write(&format!(
                "UPDATE webhook_dispatch_intents SET available_at={} WHERE call_id='{id}'",
                index + 1
            ));
        }

        let gate = self.path("dispatch-budget-ack");
        fs::create_dir(&gate).unwrap();
        let (code, output, errors) = self.invoke(
            self.app
                .cmd()
                .env("FIXTURE_HOLD_AFTER_REDIS_ENQUEUE", &gate),
            &[RECOVER, ARG, "--limit=3"],
            65,
            false,
        );
        assert_eq!(code, Some(1), "{output}{errors}");
        assert!(gate.join("entered").exists());
        assert!(
            output.contains("已派发 0 条 Webhook 接收记录，2 条待重试"),
            "{output}"
        );
        self.pending(2);
        assert_eq!(self.sql(CLAIMS), "2");
        assert_eq!(self.intent(&ids[2], "COUNT(claim_token)"), "0");

        self.dispatch_one();
        self.pending(3);
        let mut processed = BTreeSet::new();
        for index in 0..ids.len() {
            let output = self.path(&format!("dispatch-budget-worker-{index}.json"));
            self.app.run(
                self.independent().env(OUTPUT, &output),
                &self.worker(),
                true,
            );
            let body: Vec<u8> = serde_json::from_value(read(&output)["body"].clone()).unwrap();
            assert!(processed.insert(body));
        }
        assert_eq!(processed, BTreeSet::from(bodies.map(<[u8]>::to_vec)));
        self.pending(0);
        for id in ids {
            assert_eq!(self.call(&id, "COUNT(processed_at)"), "1");
        }
        assert!(self.cli(PREVIEW).contains("可派发 0 条"));
        assert!(
            self.cli(&[RECOVER, ARG, "--limit=3"])
                .contains("已派发 0 条")
        );
        assert_eq!(self.sql(INTENTS), "0");
    }

    fn replay_terminal_failure(&self, body: &[u8], attempts: usize) {
        let id = self.accept(PROCESS, body);
        self.dispatch_one();
        for _ in 1..attempts {
            self.app.run(&mut self.independent(), &self.worker(), true);
            assert_eq!(self.intent(&id, "COUNT(terminal_generation)"), "0");
            assert_eq!(self.call(&id, "COUNT(processing_stopped_at)"), "0");
            self.write("UPDATE jobs SET available_at=0 WHERE queue='webhook-recovery'");
        }
        self.app.run(&mut self.independent(), &self.worker(), true);
        self.no_dispatch();
        assert_eq!(
            self.intent(&id, "terminal_generation"),
            attempts.to_string()
        );
        assert_eq!(self.call(&id, "COUNT(processing_stopped_at)"), "1");
        assert_eq!(self.app.json(EXHAUSTED), json!([]));
        self.reject(self.app.cmd().env(ALLOW, "1"), &replay(&id), 20);
        assert_eq!(self.sql(&format!("{REPLAYS} WHERE call_id='{id}'")), "0");

        let authorized = || {
            let mut cmd = self.rotated("retained");
            cmd.env("FIXTURE_TERMINAL_REPLAY_ALLOW", "1");
            cmd
        };
        assert!(
            self.app
                .run(&mut authorized(), &replay(&id), true)
                .contains("重放代次 1")
        );
        assert_eq!(self.call(&id, "COUNT(processing_stopped_at)"), "0");
        assert_eq!(
            self.sql(&format!("SELECT CASE WHEN terminal_source THEN 1 ELSE 0 END FROM webhook_replays WHERE call_id='{id}'")),
            "1"
        );
        self.blocked(
            "2026_12_26_000001_add_webhook_terminal_replay_source.rs",
            "Webhook 仍有业务终态失败的重放待处理",
        );
        self.reject(&mut authorized(), &replay(&id), 20);
        self.reject(&mut self.rotated("retained"), SWEEP, 20);
        self.pending(0);
        self.ready(&id);
        assert!(
            self.app
                .run(&mut authorized(), SWEEP, true)
                .contains("已派发 1 条")
        );
        self.pending(1);
        let output = self.path(&format!("terminal-replay-worker-{attempts}.json"));
        self.app.run(
            authorized()
                .env("FIXTURE_TERMINAL_READY", "1")
                .env(OUTPUT, &output),
            &self.worker(),
            true,
        );
        assert_eq!(read(&output)["body"], json!(body));
        assert_eq!(self.call(&id, "COUNT(processed_at)"), "1");
        assert_eq!(
            self.call(&id, "processing_generation"),
            (attempts + 1).to_string()
        );
        self.no_dispatch();
        assert_eq!(self.intent(&id, "COUNT(*)"), "0");
        self.reject(&mut authorized(), &replay(&id), 20);
    }

    fn pending(&self, n: usize) {
        let result = if let Some(service) = &self.redis {
            service.cli(
                "6379",
                &["LLEN", &format!("{}queues:webhook-recovery", self.prefix)],
            )
        } else {
            self.sql("SELECT COUNT(*) FROM jobs WHERE queue='webhook-recovery'")
        };
        assert_eq!(result.trim(), n.to_string());
    }
    fn worker(&self) -> [&str; 4] {
        ["queue:work", self.connection, JOBS, "--once"]
    }
    fn independent(&self) -> Command {
        let mut cmd = self.app.cmd();
        cmd.env("FIXTURE_SPATIE_SECRET", "independent-worker-key");
        cmd
    }
    fn rotated(&self, mode: &'static str) -> Command {
        let mut cmd = self.independent();
        cmd.env(ALLOW, "1").env("FIXTURE_REPLAY_REVISION", mode);
        if mode != "missing-secret" {
            cmd.env("FIXTURE_RETAINED_WEBHOOK_SECRET", "retained-fixture-key");
        } else {
            cmd.env_remove("FIXTURE_RETAINED_WEBHOOK_SECRET");
        }
        cmd
    }
    fn clear(&self) {
        self.cli(&["queue:clear", self.connection, JOBS, "--force"]);
    }
    fn call(&self, id: &str, field: &str) -> String {
        valid_id(id);
        self.sql(&format!(
            "SELECT {field} FROM webhook_calls WHERE id='{id}'"
        ))
    }
    fn intent(&self, id: &str, field: &str) -> String {
        valid_id(id);
        self.sql(&format!(
            "SELECT {field} FROM webhook_dispatch_intents WHERE call_id='{id}'"
        ))
    }
    fn ready(&self, id: &str) {
        valid_id(id);
        self.write(&format!(
            "UPDATE webhook_dispatch_intents SET available_at=0 WHERE call_id='{id}'"
        ));
    }
    fn no_dispatch(&self) {
        assert!(self.cli(PREVIEW).contains("可派发 0 条"));
        assert!(self.cli(SWEEP).contains("已派发 0 条"));
    }
    fn dispatch_one(&self) {
        assert!(self.cli(SWEEP).contains("已派发 1 条"));
    }
    fn both(&self, allow: bool) {
        let mut counts = [(); 2]
            .map(|_| {
                let mut cmd = self.app.cmd();
                if allow {
                    cmd.env(ALLOW, "1");
                } else {
                    cmd.env(FIXTURE, "null");
                }
                Child::spawn(&mut cmd, SWEEP)
            })
            .map(|mut child| {
                child
                    .wait(45, true)
                    .split_once("已派发 ")
                    .unwrap()
                    .1
                    .split_once(" 条")
                    .unwrap()
                    .0
                    .parse::<usize>()
                    .unwrap()
            });
        counts.sort();
        assert_eq!(counts, [0, 1]);
    }
    fn post(&self, profile: &str, body: &[u8]) -> std::io::Result<u16> {
        let sig = signature(SECRET, body);
        Ok(http::request_bytes(
            self.app.addr,
            "POST",
            &format!("/api/package/{profile}"),
            JSON,
            [("Content-Type", BINARY), ("Signature", sig.as_str())],
            body,
            Duration::from_secs(10),
        )?
        .status())
    }
    fn find(&self, profile: &str, body: &[u8]) -> String {
        let encoded = B64.encode(body);
        let id=self.sql(&format!("SELECT id FROM webhook_calls WHERE scope='{OWNER}' AND name='{profile}' AND raw_body='{encoded}'"));
        valid_id(&id);
        id
    }
    fn accept(&self, profile: &str, body: &[u8]) -> String {
        let server = self.launch(profile, &mut self.app.cmd());
        assert_eq!(self.post(profile, body).unwrap(), 200);
        drop(server);
        self.find(profile, body)
    }
    fn blocked(&self, file: &str, reason: &str) {
        let path = format!("--path=vendor/openrust-webhook-client/database/migrations/{file}");
        let (_, stdout, stderr) = self.invoke(
            &mut self.app.cmd(),
            &["migrate:rollback", &path, "--force"],
            20,
            false,
        );
        assert!((stdout + &stderr).contains(reason));
    }
    fn invoke(
        &self,
        cmd: &mut Command,
        args: &[&str],
        seconds: u64,
        ok: bool,
    ) -> (Option<i32>, String, String) {
        let out = self.path("recovery.out");
        let err = self.path("recovery.err");
        let status = run(
            cmd.arg("artisan")
                .args(args)
                .stdout(fs::File::create(&out).unwrap())
                .stderr(fs::File::create(&err).unwrap()),
            seconds,
        );
        let stdout = fs::read_to_string(out).unwrap();
        let stderr = fs::read_to_string(err).unwrap();
        assert_eq!(status.success(), ok, "{stdout}{stderr}");
        (status.code(), stdout, stderr)
    }
    fn commit(&self) -> String {
        let calls = format!("SELECT COUNT(*) FROM webhook_calls WHERE scope='{OWNER}'");
        let n = self.sql(&calls).parse::<usize>().unwrap();
        let mut server = self.launch(
            "dispatch-recovery-crash",
            self.app
                .cmd()
                .env("FIXTURE_CRASH_AFTER_DURABLE_COMMIT", "1"),
        );
        assert!(matches!(
            self.post("recovery", BODY).unwrap_err().kind(),
            std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::UnexpectedEof
        ));
        exited(&mut server, 80);
        drop(server);
        assert_eq!(self.sql(INTENTS), "1");
        self.pending(0);
        let server = self.launch("dispatch-recovery-http", &mut self.app.cmd());
        for profile in ["recovery-null", "recovery-failover"] {
            assert_eq!(self.post(profile, BODY).unwrap(), 500);
        }
        assert_eq!(self.sql(&calls), (n + 1).to_string());
        assert_eq!(self.sql(INTENTS), "1");
        for body in [BODY, BODY, b"second-ready-receipt"] {
            assert_eq!(self.post("recovery", body).unwrap(), 200);
        }
        drop(server);
        let id = self.find("recovery", BODY);
        let other = self.sql(&format!(
            "SELECT id FROM webhook_calls WHERE scope='{OWNER}' AND name='recovery' AND id<>'{id}'"
        ));
        valid_id(&other);
        let oldest = self.intent(&id, "available_at").parse::<u64>().unwrap() - 1;
        self.write(&format!(
            "UPDATE webhook_dispatch_intents SET available_at={oldest} WHERE call_id='{other}'"
        ));
        assert_eq!(
            self.app.json(BACKLOG),
            json!({"ready":1,"oldest_ready_at":oldest,"has_more":true})
        );
        assert_eq!(
            self.app.json(&[
                RECOVER,
                "--scope",
                OWNER,
                "--pretend",
                "--backlog",
                "--limit=2"
            ]),
            json!({"ready":2,"oldest_ready_at":oldest,"has_more":false})
        );
        assert_eq!(
            self.app
                .json(&[RECOVER, "--scope=wrong-scope", "--pretend", "--backlog"]),
            json!({"ready":0,"oldest_ready_at":null,"has_more":false})
        );
        let (_, out, err) = self.invoke(
            &mut self.app.cmd(),
            &[RECOVER, ARG, "--limit=1", "--backlog"],
            20,
            false,
        );
        assert!((out + &err).contains("--pretend"));
        assert_eq!(self.sql(CLAIMS), "0");
        self.pending(0);
        self.write(&format!(
            "DELETE FROM webhook_dispatch_intents WHERE call_id='{other}'"
        ));
        self.write(&format!("DELETE FROM webhook_calls WHERE id='{other}'"));
        let route = json(&self.intent(&id, "route"));
        assert_eq!(
            route
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect::<BTreeSet<_>>(),
            BTreeSet::from(["connection", "queue", "job", "options"])
        );
        assert_eq!(route["connection"], self.connection);
        assert_eq!(route["queue"], "webhook-recovery");
        assert_eq!(route["job"], "accepted");
        assert_eq!(route["options"]["timeout"]["secs"], 4);
        assert!(!route.to_string().contains(SECRET));
        self.pending(0);
        assert!(
            self.cli(&[RECOVER, "--scope=wrong-scope", "--pretend"])
                .contains("可派发 0 条")
        );
        assert!(self.cli(PREVIEW).contains("可派发 1 条"));
        assert_eq!(self.sql(CLAIMS), "0");
        self.blocked(DISPATCH_MIGRATION, "仍有待派发");
        id
    }
    fn offline(&self) -> (Command, Option<socket2::Socket>) {
        let mut cmd = self.app.cmd();
        if self.redis.is_some() {
            let socket =
                socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None).unwrap();
            socket
                .bind(&SocketAddr::from(([127, 0, 0, 1], 0)).into())
                .unwrap();
            cmd.env(
                "REDIS_URL",
                format!(
                    "redis://{}",
                    socket.local_addr().unwrap().as_socket().unwrap()
                ),
            );
            (cmd, Some(socket))
        } else {
            cmd.env(
                "FIXTURE_FOREIGN_QUEUE_TABLE",
                "missing_webhook_recovery_jobs",
            );
            (cmd, None)
        }
    }
    fn offline_sweep(&self, ok: bool) -> String {
        let (mut cmd, _socket) = self.offline();
        self.invoke(&mut cmd, SWEEP, 25, ok).1
    }
    fn outage(&self, id: &str) {
        let output = self.offline_sweep(false);
        assert!(
            output.contains("1 条待重试") && output.contains("重放授权 0，路由解码 0，队列派发 1")
        );
        assert_eq!(self.sql(CLAIMS), "1");
        assert!(self.cli(PREVIEW).contains("可派发 0 条"));
        assert_eq!(
            self.app.json(BACKLOG),
            json!({"ready":0,"oldest_ready_at":null,"has_more":false})
        );
        self.ready(id);
        let route = self.intent(id, "route").replace('\'', "''");
        self.write(&format!(r#"UPDATE webhook_dispatch_intents SET route='{{"private":"fixture-canary"}}' WHERE call_id='{id}'"#));
        let (code, out, err) = self.invoke(&mut self.app.cmd(), SWEEP, 25, false);
        assert_eq!(code, Some(1));
        assert!(out.contains("重放授权 0，路由解码 1，队列派发 0"));
        let message = out + &err;
        assert!(!message.contains("fixture-canary") && !message.contains(id));
        self.write(&format!(
            "UPDATE webhook_dispatch_intents SET route='{route}' WHERE call_id='{id}'"
        ));
        self.ready(id);
        if self.redis.is_some() {
            self.exit_code(self.app.cmd().env(CRASH, "1"), SWEEP, 25, 79);
            self.pending(1);
            assert_eq!(self.sql(CLAIMS), "1");
            assert!(self.cli(PREVIEW).contains("可派发 0 条"));
            self.ready(id);
        }
    }
    fn deliver(&self, id: &str) {
        self.both(false);
        self.pending(if self.redis.is_some() { 2 } else { 1 });
        assert_eq!(self.sql(INTENTS), "0");
        let marker = self.path("dispatch-recovered-worker.json");
        self.app.run(
            self.independent().env(OUTPUT, &marker),
            &self.worker(),
            true,
        );
        let record = read(&marker);
        assert_eq!(record["body"], json!(BODY));
        assert_eq!(record["revision"], "recover-v1");
        assert!(self.call(id, "processed_at").parse::<u64>().unwrap() > 0);
        if self.redis.is_some() {
            let duplicate = self.path("dispatch-duplicate-worker.json");
            self.app.run(
                self.independent().env(OUTPUT, &duplicate),
                &self.worker(),
                true,
            );
            assert!(!duplicate.exists());
        }
        self.pending(0);
    }

    fn budget(&self) -> String {
        let id = self.accept(PROCESS, b"leased-crash");
        self.blocked(DISPATCH_MIGRATION, "仍有待派发接收记录");
        self.dispatch_one();
        assert!(self.cli(PREVIEW).contains("可派发 0 条"));
        assert!(self.intent(&id, "enqueued_at").parse::<u64>().unwrap() > 0);
        let left = || self.intent(&id, "processing_requeues_left");
        assert_eq!(left(), "2");
        self.pending(1);
        self.clear();
        self.pending(0);
        self.ready(&id);
        if self.redis.is_some() {
            self.exit_code(self.app.cmd().env(CRASH, "1"), SWEEP, 25, 79);
            self.pending(1);
        } else {
            self.dispatch_one();
        }
        assert_eq!(left(), "1");
        self.exit_code(
            self.independent().env("FIXTURE_LEASE_CRASH", "1"),
            &self.worker(),
            20,
            79,
        );
        valid_id(&self.call(&id, "processing_token"));
        self.change(&id, &format!("processing_until={}", now() + 120));
        self.ready(&id);
        self.no_dispatch();
        self.clear();
        self.expire(&id);
        self.both(false);
        self.pending(1);
        assert_eq!(left(), "0");
        self.ready(&id);
        self.no_dispatch();
        id
    }
    fn history(&self, id: &str) {
        assert_eq!(
            self.app.json(EXHAUSTED),
            json!([{"id":id,"scope":OWNER,"profile":PROCESS,"revision":"1","replay_generation":0}])
        );
        assert_eq!(
            self.app
                .json(&["webhook-client:exhausted", "--scope=outside"]),
            json!([])
        );
        let args = replay(id);
        self.reject(&mut self.app.cmd(), &args, 20);
        for (i, flag) in [(3, "--actor=unknown"), (2, "--scope=outside")] {
            let mut invalid = args;
            invalid[i] = flag;
            self.reject(self.app.cmd().env(ALLOW, "1"), &invalid, 20);
        }
        for mode in ["removed", "expired", "other-scope", "missing-secret"] {
            self.reject(&mut self.rotated(mode), &args, 20);
        }
        assert_eq!(self.sql(REPLAYS), "0");
        let mut results = [(); 2]
            .map(|_| Child::spawn(&mut self.rotated("retained"), &args))
            .map(|mut c| {
                let start = Instant::now();
                while c.running() {
                    assert!(start.elapsed() < Duration::from_secs(20));
                    pause(10);
                }
                let ok = c.succeeded();
                (ok, c.wait(20, ok))
            });
        results.sort();
        assert!(!results[0].0 && results[1].0);
        assert!(results[1].1.contains("重放代次 1"));
        for (field, value) in [
            ("actor", "fixture-operator"),
            ("reason", "checked original receipt"),
        ] {
            assert_eq!(
                self.sql(&format!(
                    "SELECT {field} FROM webhook_replays WHERE call_id='{id}' AND generation=1"
                )),
                value
            );
        }
        assert_eq!(
            self.sql(&format!(
                "SELECT expires_at - created_at FROM webhook_replays WHERE call_id='{id}'"
            )),
            "120"
        );
        assert_eq!(self.app.json(EXHAUSTED), json!([]));
        self.blocked(
            "2026_11_25_000015_create_webhook_replays_table.rs",
            "重放审计仍在保留期",
        );
    }
    fn terminal(&self, id: &str) {
        let row =
            self.sql("SELECT id,available_at,payload FROM jobs WHERE queue='webhook-recovery'");
        let mut parts = row.splitn(3, '\t');
        let job = parts.next().unwrap().parse::<u64>().unwrap();
        let at = parts.next().unwrap().parse::<u64>().unwrap();
        let mut clone = json(parts.next().unwrap());
        assert!(
            !clone["options"]
                .as_object_mut()
                .unwrap()
                .remove("retry_until")
                .unwrap()
                .is_null()
        );
        self.write(&format!(
            "UPDATE jobs SET available_at={} WHERE id={job}",
            now() + 300
        ));
        for allowed in [false, true] {
            clone["uuid"] = json!(uuid::Uuid::new_v4().to_string());
            let wire = clone.to_string().replace('\'', "''");
            self.write(&format!("INSERT INTO jobs (queue,payload,attempts,reserved_at,available_at,created_at) SELECT queue,'{wire}',2,NULL,0,created_at FROM jobs WHERE id={job}"));
            let failure = self.path(&format!("replay-terminal-{allowed}.json"));
            let mut cmd = self.independent();
            cmd.env("FIXTURE_WEBHOOK_FAILED_HOOK", &failure);
            if allowed {
                cmd.env(ALLOW, "1");
            }
            self.app.run(&mut cmd, &self.worker(), true);
            assert_eq!(failure.exists(), allowed);
            if allowed {
                assert_eq!(read(&failure)["id"], id);
            }
            self.pending(1);
        }
        self.write(&format!("UPDATE jobs SET available_at={at} WHERE id={job}"));
    }
    fn replay(&self, id: &str) {
        self.history(id);
        let prior = self.path("prior-generation-worker.json");
        let hook = self.path("prior-generation-failure.json");
        if self.redis.is_none() {
            self.write("UPDATE jobs SET attempts=2 WHERE queue='webhook-recovery'");
        }
        self.app.run(
            self.independent()
                .env(OUTPUT, &prior)
                .env("FIXTURE_WEBHOOK_FAILED_HOOK", &hook),
            &self.worker(),
            true,
        );
        assert!(!prior.exists() && !hook.exists());
        self.pending(0);
        let denied = self.invoke(&mut self.app.cmd(), SWEEP, 20, false).1;
        assert!(
            denied.contains("1 条待重试") && denied.contains("重放授权 1，路由解码 0，队列派发 0")
        );
        self.pending(0);
        self.ready(id);
        let deadline = self
            .sql(&format!(
                "SELECT expires_at FROM webhook_replays WHERE call_id='{id}'"
            ))
            .parse::<u64>()
            .unwrap();
        self.write(&format!(
            "UPDATE webhook_replays SET expires_at=0 WHERE call_id='{id}'"
        ));
        self.reject(self.app.cmd().env(ALLOW, "1"), SWEEP, 20);
        self.pending(0);
        self.write(&format!(
            "UPDATE webhook_replays SET expires_at={deadline} WHERE call_id='{id}'"
        ));
        self.ready(id);
        self.reject(&mut self.rotated("removed"), SWEEP, 20);
        self.pending(0);
        self.ready(id);
        let (_, timed_out, errors) = self.invoke(
            self.rotated("retained")
                .env("FIXTURE_HOLD_REPLAY_AUTHORIZATION", "1"),
            SWEEP,
            25,
            false,
        );
        assert!(
            timed_out.contains("重放授权 1，路由解码 0，队列派发 0"),
            "{timed_out}{errors}"
        );
        self.pending(0);
        self.ready(id);
        assert!(
            self.app
                .run(&mut self.rotated("retained"), SWEEP, true)
                .contains("已派发 1 条")
        );
        self.pending(1);
        self.ready(id);
        self.reject(self.app.cmd().env(ALLOW, "1"), &replay(id), 20);
        assert_eq!(self.sql(REPLAYS), "1");
        if self.redis.is_none() {
            self.terminal(id);
        }
        let denied = self.path("denied-replay-worker.json");
        self.app.run(
            self.independent().env(OUTPUT, &denied),
            &self.worker(),
            true,
        );
        assert!(!denied.exists());
        assert_eq!(self.call(id, "COUNT(processed_at)"), "0");
        let marker = self.path("processing-recovered-worker.json");
        self.app.run(
            self.rotated("retained").env(OUTPUT, &marker),
            &self.worker(),
            true,
        );
        let record = read(&marker);
        assert_eq!(record["body"], json!(b"leased-crash"));
        assert_eq!(record["name"], PROCESS);
        assert!(self.call(id, "processed_at").parse::<u64>().unwrap() > 0);
        assert_eq!(self.intent(id, "COUNT(*)"), "1");
        self.no_dispatch();
        assert_eq!(self.intent(id, "COUNT(*)"), "0");
        self.pending(0);
        if self.redis.is_none() {
            self.write(&format!(
                "DELETE FROM failed_jobs WHERE payload LIKE '%{id}%'"
            ));
        }
    }
    // 队列已写入，原扫描进程仍在等待确认。此时执行新的领取或重放。
    fn hold(&self, name: &str, action: impl FnOnce()) {
        let barrier = self.path(name);
        fs::create_dir(&barrier).unwrap();
        let mut child = Child::spawn(
            self.app
                .cmd()
                .env("FIXTURE_HOLD_AFTER_REDIS_ENQUEUE", &barrier),
            SWEEP,
        );
        child.marker(barrier.join("entered"), 10);
        self.pending(1);
        action();
        fs::write(barrier.join("release"), "").unwrap();
        assert!(child.wait(20, true).contains("已派发 1 条"));
    }
    fn delayed(&self, profile: &str, body: &[u8], tracked: bool) -> String {
        let id = self.accept(profile, body);
        let work = || {
            self.app.run(&mut self.independent(), &self.worker(), true);
        };
        if self.redis.is_some() && !tracked && body == b"recovery-deferred-wake" {
            self.hold("defer-before-old-dispatch-ack", work);
        } else {
            self.dispatch_one();
            assert_eq!(
                self.intent(&id, "COUNT(*)"),
                if tracked { "1" } else { "0" }
            );
            work();
        }
        self.pending(0);
        assert_eq!(self.call(&id, "processing_deferrals"), "1");
        assert_eq!(self.call(&id, "COUNT(processed_at)"), "0");
        let next = self.call(&id, "processing_next_at");
        assert!(next.parse::<u64>().unwrap() > 0);
        assert_eq!(self.intent(&id, "available_at"), next);
        let route = json(&self.intent(&id, "route"));
        let mut deferred = json(&self.call(&id, "processing_deferred_route"));
        assert_eq!(
            deferred.as_object_mut().unwrap().remove("recover_deferred"),
            Some(Value::Bool(true))
        );
        assert_eq!(route, deferred);
        assert_eq!(route["options"]["max_tries"], 1);
        assert!(self.cli(PREVIEW).contains("可派发 0 条"));
        id
    }
    fn resume(&self, id: &str, expected: &[u8]) {
        let marker = self.path(&format!("worker-resume-{id}.json"));
        self.app.run(
            self.independent()
                .env("FIXTURE_DEFERRED_READY", "1")
                .env(OUTPUT, &marker),
            &self.worker(),
            true,
        );
        assert_eq!(read(&marker)["body"], json!(expected));
        assert_eq!(self.call(id, "COUNT(processed_at)"), "1");
        assert_eq!(self.call(id, "processing_deferrals"), "1");
    }
    fn deferrals(&self) {
        let body = b"recovery-deferred-wake";
        let id = self.delayed("deferred-recovery", body, false);
        let mut wakes = [(); 2]
            .map(|_| {
                let (mut cmd, socket) = self.offline();
                (
                    Child::spawn(&mut cmd, &["webhooks:wake-fixture", &id, OWNER]),
                    socket,
                )
            })
            .map(|(mut child, _socket)| child.wait(25, true).trim().to_owned());
        wakes.sort();
        assert_eq!(wakes, ["false", "true"]);
        self.pending(0);
        assert!(self.offline_sweep(false).contains("1 条待重试"));
        assert_eq!(self.call(&id, "COUNT(processed_at)"), "0");
        self.ready(&id);
        self.dispatch_one();
        self.resume(&id, body);
        let body = b"recovery-deferred-scheduled";
        let scheduled = self.delayed("deferred-recovery-tracked", body, true);
        self.change(&scheduled, "processing_next_at=0");
        self.ready(&scheduled);
        self.dispatch_one();
        assert_eq!(self.intent(&scheduled, "processing_requeues_left"), "2");
        self.resume(&scheduled, body);
        self.cli(SWEEP);
        let expired = self.delayed("deferred-recovery", b"recovery-deferred-expire", false);
        self.change(&expired, "processing_next_at=0");
        self.ready(&expired);
        self.dispatch_one();
        self.pending(1);
        self.clear();
        self.pending(0);
        assert_eq!(self.intent(&expired, "COUNT(enqueued_at)"), "1");
        self.change(&expired, "processing_deadline=0");
        assert!(self.cli(PREVIEW).contains("可派发 0 条"));
        assert_eq!(self.call(&expired, "COUNT(processing_stopped_at)"), "0");
        assert!(self.offline_sweep(true).contains("已派发 0 条"));
        assert_eq!(self.call(&expired, "COUNT(processing_stopped_at)"), "1");
        assert_eq!(self.call(&expired, "COUNT(processed_at)"), "0");
        assert_eq!(self.sql(INTENTS), "0");
        self.pending(0);
    }
    fn late_ack(&self) {
        let body = b"manual-replay-before-old-dispatch-ack";
        let id = self.accept(PROCESS, body);
        for left in ["2", "1"] {
            self.dispatch_one();
            self.pending(1);
            assert_eq!(self.intent(&id, "processing_requeues_left"), left);
            self.clear();
            self.ready(&id);
        }
        let args = replay(&id);
        self.hold("replay-before-old-dispatch-ack",||{
   self.reject(self.app.cmd().env(ALLOW,"1"),&args,20);
   assert_eq!(self.sql(&format!("SELECT COUNT(*) FROM webhook_replays WHERE call_id='{id}'")),"0");
   self.ready(&id);let ready=self.app.json(EXHAUSTED);
   assert_eq!(array(&ready).len(),1);assert_eq!(ready[0]["id"],id);assert_eq!(ready[0]["replay_generation"],0);
   assert!(self.app.run(self.app.cmd().env(ALLOW,"1"),&args,true).contains("重放代次 1"));
   assert_eq!(self.sql(&format!("SELECT COUNT(*) FROM webhook_dispatch_intents WHERE call_id='{id}' AND enqueued_at IS NULL AND claim_token IS NULL AND processing_requeues_left=0")),"1");
  });
        assert!(
            self.app
                .run(self.app.cmd().env(ALLOW, "1"), PREVIEW, true)
                .contains("可派发 1 条")
        );
        assert_eq!(
            self.sql(&format!(
                "SELECT generation FROM webhook_replays WHERE call_id='{id}'"
            )),
            "1"
        );
        self.both(true);
        self.pending(2);
        let inspect = || self.app.json(&[INSPECT, &id, ARG]);
        let waiting = inspect();
        assert_eq!(waiting["replay_generation"], 1);
        assert_eq!(waiting["state"], "received");
        let stale = self.path("stale-replay.json");
        self.app.run(
            self.independent().env(ALLOW, "1").env(OUTPUT, &stale),
            &self.worker(),
            true,
        );
        assert!(!stale.exists());
        self.pending(1);
        assert_eq!(inspect(), waiting);
        assert_eq!(self.call(&id, "COUNT(processed_at)"), "0");
        let delivered = self.path("current-replay.json");
        self.app.run(
            self.independent().env(ALLOW, "1").env(OUTPUT, &delivered),
            &self.worker(),
            true,
        );
        let record = read(&delivered);
        assert_eq!(record["id"], id);
        assert_eq!(record["body"], json!(body.as_slice()));
        self.pending(0);
        let settled = inspect();
        assert_eq!(settled["replay_generation"], 1);
        assert_eq!(settled["state"], "completed");
        assert_eq!(
            settled["generation"],
            waiting["generation"].as_u64().unwrap() + 1
        );
        assert_eq!(self.sql(&format!("SELECT COUNT(processed_at) FROM webhook_calls WHERE id='{id}' AND replay_generation=1")),"1");
        assert!(
            self.app
                .run(self.app.cmd().env(ALLOW, "1"), SWEEP, true)
                .contains("已派发 0 条")
        );
        assert_eq!(self.intent(&id, "COUNT(*)"), "0");
        assert_eq!(
            self.sql(&format!(
                "SELECT COUNT(*) FROM failed_jobs WHERE payload LIKE '%{id}%'"
            )),
            "0"
        );
    }
}

fn admin_review(driver: &'static str) {
    use crate::{session::Session, site};

    let mut host = Host::make(driver, true);
    host.app.vars.push((FIXTURE, "foreign-database".into()));
    host.app.vars.push((ALLOW, "1".into()));
    host.app.db().fixture_write(site::ACCOUNT);
    host.cli(&["admin:user", "1"]);
    let recovery = Recovery {
        host: &host,
        connection: "foreign-database",
        redis: None,
        prefix: String::new(),
    };
    let id = recovery.budget();
    recovery.clear();
    recovery.pending(0);
    let a = recovery.launch("admin-inbound-a", &mut recovery.app.cmd());
    let b = recovery.launch("admin-inbound-b", recovery.app.cmd().env_remove("APP_PORT"));
    let mut actor = Session::login(&a, "admin");
    let mut peer = Session::login(&b, "admin");
    let page = "schemas/webhook-receipts";
    let submit = "pages/webhook-receipts/submit";
    let candidates = actor
        .call("GET", page, serde_json::Value::Null, 200)
        .to_string();
    assert!(candidates.contains(&id));
    assert!(!candidates.contains(SECRET));
    crate::browser(&a, "receipts", &id);
    let inspected = peer
        .call(
            "POST",
            submit,
            json!({"operation":"inspect","record":id}),
            200,
        )
        .to_string();
    assert!(inspected.contains(&id));
    assert!(!inspected.contains("leased-crash") && !inspected.contains(SECRET));

    let request = json!({"operation":"replay","record":id,"reason":"核对了已验证的接收记录"});
    actor.call("POST", submit, request.clone(), 200);
    peer.call("POST", submit, request, 409);
    assert_eq!(
        recovery.sql(&format!(
            "SELECT actor FROM webhook_replays WHERE call_id='{id}'"
        )),
        "admin:1"
    );

    recovery.ready(&id);
    recovery.dispatch_one();
    let marker = recovery.path("admin-replay-processed.json");
    recovery.app.run(
        recovery.independent().env(OUTPUT, &marker),
        &recovery.worker(),
        true,
    );
    assert_eq!(read(&marker)["body"], json!(b"leased-crash"));
    assert_eq!(recovery.call(&id, "COUNT(processed_at)"), "1");
    recovery.pending(0);
    recovery.no_dispatch();
    let [role]: [String; 1] = recovery
        .app
        .db()
        .column("SELECT id FROM admin_roles WHERE name='administrator'")
        .try_into()
        .unwrap();
    recovery.write(&format!("DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='admin.pages.webhook-receipts.submit'"));
    for who in [&mut actor, &mut peer] {
        who.call(
            "POST",
            submit,
            json!({"operation":"inspect","record":id}),
            403,
        );
        who.call("GET", page, serde_json::Value::Null, 200);
    }
}

#[test]
fn admin_sqlite() {
    admin_review("sqlite");
}
#[test]
fn admin_mysql() {
    db::isolated("routes::recovery::admin_mysql", "mysql", || {
        admin_review("mysql")
    });
}
#[test]
fn admin_postgres() {
    db::isolated("routes::recovery::admin_postgres", "postgres", || {
        admin_review("pgsql")
    });
}
