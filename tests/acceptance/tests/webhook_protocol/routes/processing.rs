use super::*;
const DUP: &str = "INSERT INTO jobs (queue,payload,attempts,reserved_at,available_at,created_at) SELECT queue,payload,0,NULL,available_at,created_at FROM jobs";
const RUNNING: &str = "1\trunning\t0";
const DONE: &str = "1\texpired\t1\n2\tcompleted\t1";
const ENTER: &str = "FIXTURE_LEASE_ENTERED";
const CRASH: &str = "FIXTURE_LEASE_CRASH";

impl Host {
    fn worker(&self, name: &str) -> Command {
        let mut cmd = self.app.cmd();
        cmd.env(OUTPUT, self.path(name)).env(
            "FIXTURE_WEBHOOK_FAILED_HOOK",
            self.path(&format!("{name}-failure.json")),
        );
        cmd
    }
    fn work(&self, name: &str) {
        self.exit_code(&mut self.worker(name), WORK, 20, 0)
    }
    fn gated(&self, name: &str, prefix: &str) -> Command {
        let mut cmd = self.worker(name);
        cmd.env("FIXTURE_OLD_ENTERED", self.path(&format!("{prefix}-ready")))
            .env("FIXTURE_OLD_GATE", self.path(&format!("{prefix}-gate")));
        cmd
    }
    fn pending(&self, name: &str, prefix: &str) -> Child {
        let mut child = Child::spawn(&mut self.gated(name, prefix), WORK);
        child.marker(self.path(&format!("{prefix}-ready")), 7);
        child
    }
    fn dispatch(&self, body: &[u8]) -> String {
        let sig = signature(SECRET, body);
        let reply = http::request_bytes(
            self.app.addr,
            "POST",
            "/api/package/leased",
            JSON,
            [("Signature", sig.as_str()), ("Content-Type", BINARY)],
            body,
            Duration::from_secs(10),
        )
        .unwrap();
        assert_eq!(reply.status(), 200, "{}", reply.body);
        let id = text(&self.payload()["data"]["id"]).to_owned();
        valid_id(&id);
        id
    }
    fn state(&self, id: &str) -> String {
        valid_id(id);
        self.sql(&format!("SELECT processing_generation,CASE WHEN processing_token IS NULL THEN 0 ELSE 1 END,CASE WHEN processed_at IS NULL THEN 0 ELSE 1 END FROM webhook_calls WHERE id='{id}'"))
    }
    fn attempts(&self, id: &str) -> String {
        valid_id(id);
        self.sql(&format!("SELECT generation,outcome,CASE WHEN finished_at IS NULL THEN 0 ELSE 1 END FROM webhook_processing_attempts WHERE call_id='{id}' ORDER BY generation"))
    }
    fn view(&self, id: &str) -> Value {
        self.inspect(id, SCOPE, &[])
    }
    fn updated_at(&self, id: &str, scope: &str) -> Value {
        self.app
            .json(&["webhooks:record", id, scope, "--updated-at"])
    }
    fn http_view(&self, id: &str, kind: &str, status: u16, scope: &str, authorized: bool) -> Value {
        let headers = authorized.then_some(("x-fixture-inspector", "fixture-operator"));
        let reply = http::request_bytes(
            self.app.addr,
            "GET",
            &format!("/api/inbound-inspect/{scope}/{kind}/{id}"),
            JSON,
            headers,
            b"",
            Duration::from_secs(10),
        )
        .unwrap();
        assert_eq!(reply.status(), status, "{}", reply.body);
        json(&reply.body)
    }
    fn release(&self) -> u64 {
        let id = &self.dispatch(b"leased-release");
        let fresh = self.view(id);
        assert_eq!(fresh["id"], *id);
        assert_eq!(fresh["profile"], "leased");
        assert!(!text(&fresh["revision"]).is_empty());
        assert_eq!(fresh["state"], "received");
        for k in ["generation", "replay_generation"] {
            assert_eq!(fresh[k], 0)
        }
        let received = fresh["received_at"].as_u64().unwrap();
        assert!(received > 0);
        assert_eq!(fresh["has_exception"], false);
        for k in ["processed_at", "processing_until"] {
            assert_eq!(fresh.get(k), Some(&Value::Null))
        }
        assert_eq!(
            self.inspect(id, SCOPE, &["--database=fixture-foreign"]),
            fresh
        );
        assert_eq!(self.http_view(id, "receipt", 200, SCOPE, true), fresh);
        for (receipt, scope, status, auth) in [
            (id.as_str(), SCOPE, 403, false),
            (id, "outside", 403, true),
            ("00000000-0000-0000-0000-000000000000", SCOPE, 404, true),
        ] {
            assert_eq!(
                self.http_view(receipt, "receipt", status, scope, auth),
                json!({})
            );
        }
        assert!(self.inspect(id, "outside", &[]).is_null());
        assert!(self.updated_at(id, SCOPE).as_u64().unwrap() >= received);
        assert!(self.updated_at(id, "outside").is_null());
        self.change(id, "created_at=1, updated_at=1");
        assert_eq!(self.updated_at(id, SCOPE), 1);
        self.cli(&[
            "webhooks:record",
            id,
            SCOPE,
            r#"--save-exception={"message":"timestamp-fixture"}"#,
        ]);
        assert!(self.updated_at(id, SCOPE).as_u64().unwrap() > 1);
        let future = now() + 3600;
        self.change(id, &format!("updated_at={future}"));
        self.cli(&["webhooks:record", id, SCOPE, "--clear-exception"]);
        assert_eq!(self.updated_at(id, SCOPE), future);
        self.change(id, &format!("created_at={received},updated_at={received}"));
        self.work("release");
        assert_eq!(self.state(id), "1\t0\t0");
        assert!(!self.path("release").exists());
        self.work("release");
        assert_eq!(self.state(id), "2\t0\t1");
        assert!(self.path("release").exists());
        assert_eq!(self.attempts(id), "1\treleased\t1\n2\tcompleted\t1");
        let settled = self.view(id);
        assert_eq!(settled["state"], "completed");
        assert!(settled["processed_at"].as_u64().unwrap() > 0);
        let page = self.inspect(id, SCOPE, &["--attempts", "--limit=1"]);
        assert_eq!(page["next_after"], 1);
        assert_eq!(array(&page["data"]).len(), 1);
        let first = &page["data"][0];
        assert_eq!(first["generation"], 1);
        assert_eq!(first["outcome"], "released");
        assert!(first["finished_at"].as_u64().unwrap() >= first["started_at"].as_u64().unwrap());
        assert_eq!(self.http_view(id, "attempts", 200, SCOPE, true), page);
        let last = self.inspect(id, SCOPE, &["--attempts", "--after=1", "--limit=1"]);
        assert_eq!(last.get("next_after"), Some(&Value::Null));
        assert_eq!(array(&last["data"]).len(), 1);
        assert_eq!(last["data"][0]["generation"], 2);
        assert_eq!(last["data"][0]["outcome"], "completed");
        let empty = json!({"data":[],"next_after":null});
        assert_eq!(self.inspect(id, "outside", &["--attempts"]), empty);
        assert_eq!(
            self.inspect(id, SCOPE, &["--attempts", "--after=18446744073709551615"]),
            empty
        );
        for options in [&["--attempts", "--limit=101"][..], &["--after=3"]] {
            let args = [
                &[INSPECT, id.as_str(), "--scope=webhook-acceptance"][..],
                options,
            ]
            .concat();
            assert!(
                !run(
                    self.app
                        .cmd()
                        .arg("artisan")
                        .args(args)
                        .stdout(Stdio::null())
                        .stderr(Stdio::null()),
                    20
                )
                .success()
            );
        }
        received
    }
    fn absent(&self, paths: &[&str]) {
        for path in paths {
            assert!(!self.path(path).exists(), "{path}");
        }
    }
    fn stopped(&self, received: u64) {
        let id = &self.dispatch(b"leased-stop-on-error");
        self.change(id, "created_at=1,updated_at=1");
        let failed = self.failed_jobs();
        self.write(DUP);
        self.work("halted");
        let check = || {
            assert_eq!(self.state(id), "1\t0\t0");
            assert_eq!(self.attempts(id), "1\tstopped\t1");
            assert_eq!(self.failed_jobs(), failed + 1);
        };
        check();
        self.jobs(1);
        assert_eq!(self.sql(&format!("SELECT CASE WHEN processing_stopped_at IS NULL THEN 0 ELSE 1 END FROM webhook_calls WHERE id='{id}'")),"1");
        assert!(
            !self
                .sql("SELECT exception FROM failed_jobs")
                .contains("private-terminal-sentinel")
        );
        let exception = json!({"code":0,"message":"Webhook 处理已终止"});
        assert_eq!(
            read(&self.path("halted-failure.json")),
            json!({"id":id,"scope":SCOPE,"profile":"leased","queue":"webhook-receipts","connection":"database","attempts":1,"failed_jobs":1,"exception":exception,"redacted_error":true,"expected_body":true})
        );
        self.work("halted-duplicate");
        check();
        self.jobs(0);
        self.absent(&[
            "halted",
            "halted-duplicate",
            "halted-duplicate-failure.json",
        ]);
        assert_eq!(self.record(id, SCOPE)["exception"], exception);
        let stopped = self.view(id);
        assert_eq!(stopped["state"], "stopped");
        assert_eq!(stopped["has_exception"], true);
        let stop = stopped["stopped_at"].as_u64().unwrap();
        assert!(stop > 0 && self.updated_at(id, SCOPE).as_u64().unwrap() >= stop);
        fields_clean(
            &stopped,
            &["exception", "body", "url", "headers", "payload", "scope"],
        );
        assert_eq!(self.http_view(id, "receipt", 200, SCOPE, true), stopped);
        self.change(id, &format!("created_at={received}"));
        self.write(&format!(
            "DELETE FROM failed_jobs WHERE payload LIKE '%{id}%'"
        ));
        let id = &self.dispatch(b"leased-stop-on-success");
        self.work("completed-with-control");
        assert_eq!(self.state(id), "1\t0\t1");
        assert_eq!(self.attempts(id), "1\tcompleted\t1");
        assert!(self.path("completed-with-control").exists());
        self.absent(&["completed-with-control-failure.json"]);
        assert_eq!(self.failed_jobs(), failed);
        self.cli(&[
            "webhooks:record",
            id,
            SCOPE,
            r#"--save-exception={"message":"private-receipt-diagnostic-sentinel"}"#,
        ]);
        let observed = self.view(id);
        assert_eq!(observed["state"], "completed");
        assert_eq!(observed["has_exception"], true);
        assert!(
            !observed
                .to_string()
                .contains("private-receipt-diagnostic-sentinel")
        );
        let id = &self.dispatch(b"leased-untrusted-queue-revision");
        let job = self.payload();
        let revision = text(&job["data"]["revision"]);
        let limit = job["options"]["max_tries"].as_u64().unwrap();
        assert!(
            limit > 0
                && !revision.is_empty()
                && revision
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
        );
        self.write(&format!(r#"UPDATE jobs SET payload=replace(payload, '"revision":"{revision}"', '"revision":"not-the-current-revision"'), attempts={limit}"#));
        self.work("wrong-revision");
        self.absent(&["wrong-revision-failure.json"]);
        assert_eq!(self.state(id), "0\t0\t0");
        assert!(self.attempts(id).is_empty());
        assert_eq!(self.failed_jobs(), failed + 1);
        self.write(&format!(
            "DELETE FROM failed_jobs WHERE payload LIKE '%{id}%'"
        ));
    }

    fn concurrent(&self) {
        let id = &self.dispatch(b"leased-concurrent");
        self.write(DUP);
        let ready = self.path("first-entered");
        let mut first = Child::spawn(self.worker("first").env(ENTER, &ready), WORK);
        first.marker(ready, 10);
        assert_eq!(self.state(id), "1\t1\t0");
        let marker = self.path("second-entered");
        let second = || {
            self.exit_code(self.worker("second").env(ENTER, &marker), WORK, 20, 0);
            assert!(!marker.exists());
        };
        second();
        first.wait(10, true);
        assert!(self.path("first").exists());
        assert_eq!(self.state(id), "1\t0\t1");
        self.jobs(1);
        pause(6200);
        second();
        self.jobs(0);
        assert_eq!(self.state(id), "1\t0\t1");
        let id = &self.dispatch(b"leased-crash");
        self.exit_code(self.worker("crash").env(CRASH, "1"), WORK, 20, 79);
        assert_eq!(self.state(id), "1\t1\t0");
        self.absent(&["crash"]);
        assert_eq!(self.attempts(id), RUNNING);
        assert_eq!(self.view(id)["state"], "processing");
        self.work("recovered");
        assert_eq!(self.state(id), "1\t1\t0");
        self.absent(&["recovered"]);
        pause(8200);
        assert_eq!(self.view(id)["state"], "lease_expired");
        self.work("recovered");
        assert_eq!(self.state(id), "2\t0\t1");
        assert!(self.path("recovered").exists());
        assert_eq!(self.attempts(id), DONE);
        self.jobs(0);
        assert!(
            !fs::read_to_string(self.path("processing-lease.log"))
                .unwrap()
                .contains("private-failed-hook-sentinel")
        );
    }
    fn retry(&self, job: &Value) {
        let uuid = text(&job["uuid"]);
        assert!(
            self.cli(&["queue:retry", uuid])
                .contains(&format!("Queued failed job {uuid}."))
        );
    }
    fn exhausted(&self) {
        let id = &self.dispatch(b"leased-stale");
        let job = self.payload();
        let limit = job["options"]["max_tries"].as_u64().unwrap();
        assert_eq!(limit, 4);
        self.write(DUP);
        self.pending("killed", "exhausted").kill();
        assert_eq!(self.attempts(id), RUNNING);
        self.absent(&["killed-failure.json"]);
        // 只推进旧领取的次数与期限，副本仍使用同一投递标识。
        self.write(&format!(
            "UPDATE jobs SET attempts={limit},reserved_at=0 WHERE attempts=1"
        ));
        self.expire(id);
        self.work("exhausted");
        let terminal = read(&self.path("exhausted-failure.json"));
        assert_eq!(terminal["id"], *id);
        assert_eq!(terminal["attempts"], limit + 1);
        assert_eq!(terminal["failed_jobs"], 1);
        assert_eq!(terminal.get("exception"), Some(&Value::Null));
        assert_eq!(terminal["redacted_error"], true);
        self.absent(&["exhausted"]);
        assert_eq!(self.view(id)["state"], "lease_expired");
        assert_eq!(self.attempts(id), RUNNING);
        self.jobs(1);
        self.work("exhausted-duplicate");
        self.jobs(0);
        assert_eq!(self.attempts(id), RUNNING);
        self.absent(&["exhausted-duplicate", "exhausted-duplicate-failure.json"]);
        self.retry(&job);
        let renewed = self.payload();
        assert_eq!(renewed["data"], job["data"]);
        assert_eq!(renewed["uuid"], job["uuid"]);
        valid_id(text(&renewed["delivery_id"]));
        assert_ne!(renewed["delivery_id"], job["delivery_id"]);
        assert_eq!(
            self.sql(&format!(
                "SELECT COUNT(*) FROM failed_jobs WHERE payload LIKE '%{id}%'"
            )),
            "0"
        );
        self.work("exhausted-replacement");
        assert_eq!(self.state(id), "2\t0\t1");
        assert_eq!(self.attempts(id), DONE);
        assert!(self.path("exhausted-replacement").exists());
        self.absent(&["exhausted-replacement-failure.json"]);
        self.jobs(0);
    }
    fn timeout(&self) {
        let id = &self.dispatch(b"leased-stale");
        self.write(r#"UPDATE jobs SET payload=replace(replace(payload,'"hard_timeout":false','"hard_timeout":true'),'"fail_on_timeout":false','"fail_on_timeout":true')"#);
        let job = self.payload();
        assert_eq!(job["options"]["hard_timeout"], true);
        assert_eq!(job["options"]["fail_on_timeout"], true);
        let mut cmd = self.gated("hard-timeout", "hard-timeout");
        let mut args = WORK.to_vec();
        args[3] = "--stop-when-empty";
        self.exit_code(
            cmd.env("QUEUE_WORKER_TIMED_OUT_EXIT_CODE", "77")
                .env("FIXTURE_OLD_ENTERED", self.path("hard-timeout-entered")),
            &args,
            20,
            77,
        );
        assert!(self.path("hard-timeout-entered").exists());
        self.absent(&["hard-timeout"]);
        let terminal = read(&self.path("hard-timeout-failure.json"));
        assert_eq!(terminal["id"], *id);
        assert_eq!(terminal["attempts"], 1);
        assert_eq!(terminal["failed_jobs"], 1);
        assert_eq!(terminal.get("exception"), Some(&Value::Null));
        let error = self.sql(&format!(
            "SELECT exception FROM failed_jobs WHERE payload LIKE '%{id}%'"
        ));
        assert!(error.contains("queued job timed out"), "{error}");
        assert_eq!(self.attempts(id), RUNNING);
        self.jobs(0);
        self.expire(id);
        self.retry(&job);
        self.work("hard-timeout-replacement");
        assert!(self.path("hard-timeout-replacement").exists());
        assert_eq!(self.attempts(id), DONE);
        self.absent(&["hard-timeout-replacement-failure.json"]);
        self.jobs(0);
    }
    fn stale(&self) {
        let id = &self.dispatch(b"leased-stale");
        let mut old = self.pending("case-old", "case");
        assert_eq!(self.attempts(id), RUNNING);
        self.change(id, "processing_token=upper(processing_token)");
        fs::write(self.path("case-gate"), "").unwrap();
        old.wait(10, true);
        assert_eq!(self.state(id), "1\t1\t0");
        assert_eq!(self.attempts(id), RUNNING);
        self.expire(id);
        self.jobs(1);
        self.write("UPDATE jobs SET available_at=0");
        self.work("case-replacement");
        assert_eq!(self.attempts(id), DONE);
        self.jobs(0);
        let id = &self.dispatch(b"leased-stale");
        self.write(DUP);
        let mut old = self.pending("old", "stale");
        assert_eq!(self.attempts(id), RUNNING);
        self.expire(id);
        self.work("replacement");
        assert!(self.path("replacement").exists());
        let check = || {
            assert_eq!(self.state(id), "2\t0\t1");
            assert_eq!(self.attempts(id), DONE);
        };
        check();
        assert!(old.running());
        fs::write(self.path("stale-gate"), "ready").unwrap();
        old.wait(10, true);
        check();
        assert_eq!(self.record(id, SCOPE).get("exception"), Some(&Value::Null));
        self.absent(&["old"]);
        self.work("stale-ack");
        self.jobs(0);
    }
    pub(super) fn processing(&mut self) {
        self.app.vars.push(("DB_QUEUE_RETRY_AFTER", "8".into()));
        self.cli(&["route:clear"]);
        let server = self.launch("processing-lease", &mut self.app.cmd());
        let received = self.release();
        self.stopped(received);
        self.concurrent();
        self.exhausted();
        self.timeout();
        self.stale();
        drop(server);
        self.app.vars.pop();
    }
}
