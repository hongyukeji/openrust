use super::*;
const WAITING: &str = "1\t1\t1\t0\t0";
const DONE: &str = "2\t1\t0\t1\t0";
const WAKE: &str = "webhooks:wake-fixture";
impl Host {
    fn defer_work(&self, name: &str, ready: bool) {
        let mut cmd = self.app.cmd();
        cmd.env(OUTPUT, self.path(name));
        if ready {
            cmd.env("FIXTURE_DEFERRED_READY", "1");
        }
        self.app.run(&mut cmd, &WORK[..4], true);
    }
    fn defer(&self, body: &[u8]) -> String {
        let sig = signature(SECRET, body);
        let response = http::request_bytes(
            self.app.addr,
            "POST",
            "/api/package/deferred",
            JSON,
            [("Signature", sig.as_str()), ("Content-Type", BINARY)],
            body,
            Duration::from_secs(10),
        )
        .unwrap();
        assert_eq!(response.status(), 200, "{}", response.body);
        let task = self.payload();
        assert_eq!(task["options"]["max_tries"], 1);
        let id = text(&task["data"]["id"]);
        valid_id(id);
        id.to_owned()
    }
    fn deferrals(&self, id: &str, expected: &str) {
        let state=self.sql(&format!("SELECT processing_generation,processing_deferrals,CASE WHEN processing_next_at IS NULL THEN 0 ELSE 1 END,CASE WHEN processed_at IS NULL THEN 0 ELSE 1 END,CASE WHEN processing_stopped_at IS NULL THEN 0 ELSE 1 END FROM webhook_calls WHERE id='{id}'"));
        assert_eq!(state, expected);
    }
    fn wait_pending(&self) -> String {
        let id = self.defer(b"deferred-wait");
        let first = self.payload();
        self.defer_work("wait", false);
        self.deferrals(&id, WAITING);
        assert!(!self.path("wait").exists());
        let inspection = self.app.json(&[INSPECT, &id, "--scope=webhook-acceptance"]);
        assert_eq!(inspection["state"], "deferred");
        assert!(inspection["next_processing_at"].as_u64().unwrap() > 0);
        let task = self.payload();
        assert_ne!(task["uuid"], first["uuid"]);
        assert_eq!(task["data"]["id"], id);
        assert_eq!(self.sql("SELECT attempts FROM jobs"), "0");
        // 固定尚未到期的窗口，独立 Worker 启动耗时不影响判定。
        self.change(&id, "processing_next_at=processing_next_at+300");
        self.write("UPDATE jobs SET available_at=available_at+300");
        self.write("INSERT INTO jobs (queue,payload,attempts,reserved_at,available_at,created_at) SELECT queue,payload,0,NULL,0,created_at FROM jobs");
        self.defer_work("early", true);
        assert!(!self.path("early").exists());
        self.deferrals(&id, WAITING);
        self.jobs(1);
        self.change(&id, "processing_next_at=0");
        self.write("UPDATE jobs SET available_at=0");
        self.defer_work("ready", true);
        assert!(self.path("ready").exists());
        self.deferrals(&id, DONE);
        self.jobs(0);
        id
    }
    fn wake(&self) -> String {
        let id = self.defer(b"deferred-wake");
        self.defer_work("wake-pending", false);
        self.deferrals(&id, WAITING);
        let args = [WAKE, &id, SCOPE];
        let sql = format!("SELECT processing_next_at FROM webhook_calls WHERE id='{id}'");
        let deadline = self.sql(&sql);
        assert!(
            !run(
                self.app
                    .cmd()
                    .env("DB_QUEUE_TABLE", "missing_wake_queue")
                    .arg("artisan")
                    .args(args)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null()),
                15
            )
            .success()
        );
        assert_eq!(self.sql(&sql), deadline);
        self.jobs(1);
        assert_eq!(self.cli(&[WAKE, &id, "webhook-custom"]).trim(), "false");
        let mut results = [(); 2]
            .map(|_| Child::spawn(&mut self.app.cmd(), &args))
            .map(|mut c| c.wait(45, true).trim().to_owned());
        results.sort();
        assert_eq!(results, ["false", "true"]);
        self.jobs(2);
        self.defer_work("woken", true);
        self.deferrals(&id, DONE);
        assert!(self.path("woken").exists());
        assert_eq!(
            self.sql(&format!(
                "SELECT COUNT(processing_deferred_route) FROM webhook_calls WHERE id='{id}'"
            )),
            "0"
        );
        assert_eq!(self.cli(&args).trim(), "false");
        pause(6200);
        self.defer_work("wake-duplicate", true);
        self.deferrals(&id, DONE);
        assert!(!self.path("wake-duplicate").exists());
        self.jobs(0);
        id
    }
    pub(super) fn deferred(&mut self) {
        self.app.vars.push(("DB_QUEUE_RETRY_AFTER", "8".into()));
        let before = self.failed_jobs();
        let server = self.launch("deferred-http", &mut self.app.cmd());
        let waiting = self.wait_pending();
        let waking = self.wake();
        let exhausted = self.defer(b"deferred-exhaust");
        self.defer_work("exhaust", false);
        self.deferrals(&exhausted, WAITING);
        pause(2200);
        self.defer_work("exhaust", false);
        self.deferrals(&exhausted, "2\t1\t0\t0\t1");
        assert!(!self.path("exhaust").exists());
        assert_eq!(self.failed_jobs(), before + 1);
        self.jobs(0);
        let permanent = self.defer(b"deferred-permanent");
        self.defer_work("permanent", false);
        self.deferrals(&permanent, "1\t0\t0\t0\t1");
        assert_eq!(self.failed_jobs(), before + 2);
        let retryable = self.defer(b"deferred-retryable");
        self.defer_work("retryable", false);
        self.deferrals(&retryable, "1\t0\t0\t0\t0");
        assert_eq!(self.failed_jobs(), before + 3);
        let expired = self.defer(b"deferred-expire");
        self.defer_work("expired", false);
        self.deferrals(&expired, WAITING);
        pause(8200);
        self.defer_work("expired", false);
        self.deferrals(&expired, "1\t1\t0\t0\t1");
        assert!(!self.path("expired").exists());
        self.jobs(0);
        for (id, outcome) in [
            (waiting, "deferred\ncompleted"),
            (waking, "deferred\ncompleted"),
            (exhausted, "deferred\nstopped"),
            (permanent, "stopped"),
            (retryable, "failed"),
            (expired, "deferred"),
        ] {
            assert_eq!(self.sql(&format!("SELECT outcome FROM webhook_processing_attempts WHERE call_id='{id}' ORDER BY generation")),outcome);
        }
        drop(server);
        self.app.vars.pop();
    }
}
