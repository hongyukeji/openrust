use super::*;
const HINT: &str = "/api/package/hint";
const HINT_STD: &str = "/api/package/hint-standard";
const QUEUE: &str = "webhook-hints";
const OTHER: &str = "other-hints";
const TRANSITION: &str = "FIXTURE_HINT_TRANSITION";
const REVOKED: &str = "FIXTURE_HINT_REVOKED";
const ERROR: &str = "FIXTURE_HINT_CHECK_ERROR";
const COUNT: &str = "SELECT COUNT(*) FROM webhook_hints";
const CALLS: &str = "SELECT COUNT(*) FROM webhook_calls";
const DUP: &str = "INSERT INTO jobs (queue,payload,attempts,reserved_at,available_at,created_at) SELECT queue,payload,0,NULL,available_at,created_at FROM jobs";

impl Host {
    fn hint_send(&self, path: &str, status: u16, body: &[u8], header: Option<(&str, &str)>) {
        let headers = std::iter::once(("Content-Type", BINARY)).chain(header);
        let reply = http::request_bytes(
            self.app.addr,
            "POST",
            path,
            JSON,
            headers,
            body,
            Duration::from_secs(10),
        )
        .unwrap();
        assert_eq!(reply.status(), status, "{path} {}", reply.body);
        if status == 202 {
            assert_eq!(json(&reply.body), json!({"message":"accepted"}));
        }
        assert!(!reply.body.contains("local-task"));
    }
    fn hint_worker(&self, name: &str, queue: &str, env: &[(&str, &str)]) {
        let path = self.path(name);
        self.app.run(
            self.app
                .cmd()
                .env("FIXTURE_HINT_MARKER", &path)
                .envs(env.iter().copied()),
            &[
                "queue:work",
                "database",
                &format!("--queue={queue}"),
                "--once",
            ],
            true,
        );
        if name != "hint-handled" {
            assert!(!path.exists());
        }
    }
    fn hint_key(&self, queue: &str) -> String {
        let job = self.sql(&format!("SELECT id FROM jobs WHERE queue='{queue}'"));
        sha(json!(["database", queue, job, 1]).to_string().as_bytes())
    }
    fn hint_again(&self, id: &str, payload: &Value) -> String {
        self.write(&format!("UPDATE webhook_hints SET status='pending',task_id='local-task',expires_at={} WHERE id='{id}'",now()+300));
        let payload = payload.to_string().replace('\'', "''");
        self.write(&format!("INSERT INTO jobs (queue,payload,attempts,reserved_at,available_at,created_at) VALUES ('other-hints','{payload}',0,NULL,0,0)"));
        self.hint_key(OTHER)
    }
    fn hint_actions(&self) {
        self.hint_send(HINT, 202, b"known", None);
        let id = self.sql("SELECT id FROM webhook_hints");
        valid_id(&id);
        let wire = self.payload();
        assert_eq!(wire["name"], "openrust_webhook_client::hints::hint");
        assert_eq!(wire["data"], json!({"id":id,"revision":"hint-one"}));
        assert_eq!(wire["options"]["max_tries"], 1);
        assert_eq!(wire["options"]["fail_on_timeout"], true);
        let uuid = text(&wire["uuid"]);
        valid_id(uuid);
        let claim = self.hint_key(QUEUE);
        self.write("INSERT INTO jobs (queue,payload,attempts,reserved_at,available_at,created_at) SELECT 'duplicate-hints',payload,1,NULL,available_at,created_at FROM jobs WHERE queue='webhook-hints'");
        self.hint_worker("hint-failed-duplicate", "duplicate-hints", &[]);
        assert_eq!(
            self.sql(&format!(
                "SELECT COUNT(*) FROM failed_jobs WHERE uuid='{uuid}'"
            )),
            "1"
        );
        self.write(&format!("DELETE FROM failed_jobs WHERE uuid='{uuid}'"));
        let field = |k: &str| self.sql(&format!("SELECT {k} FROM webhook_hints WHERE id='{id}'"));
        assert_eq!(field("status"), "pending");
        assert_eq!(
            self.sql("SELECT COUNT(*) FROM jobs WHERE queue='webhook-hints'"),
            "1"
        );
        self.write(DUP);
        self.hint_worker("hint-handled", QUEUE, &[]);
        let completed = "SELECT claim_key FROM webhook_hints WHERE status='completed'";
        assert_eq!(self.sql(completed), claim);
        self.write("UPDATE jobs SET queue='other-hints'");
        self.hint_worker("hint-duplicate", OTHER, &[]);
        assert_eq!(self.sql(completed), claim);
        assert_eq!(
            fs::read_to_string(self.path("hint-handled")).unwrap(),
            "local-task"
        );
        self.hint_send(HINT, 202, b"known", None);
        self.write(DUP);
        self.hint_worker("hint-expired-on-check", QUEUE, &[(TRANSITION, "expire")]);
        assert_eq!(
            self.sql("SELECT COUNT(*) FROM webhook_hints WHERE status='expired'"),
            "1"
        );
        self.write("UPDATE webhook_hints SET status='pending' WHERE status='expired'");
        self.write("UPDATE webhook_hints SET expires_at=0 WHERE status='pending'");
        self.hint_worker("hint-expired", QUEUE, &[]);
        self.hint_send(HINT, 202, b"known", None);
        self.hint_worker("hint-revoked", QUEUE, &[(REVOKED, "1")]);
        for (name, transition, flag, status) in [
            ("expired-revoked", "expire", Some(REVOKED), "expired"),
            ("expired-error", "expire", Some(ERROR), "expired"),
            ("replaced", "replace", None, "running"),
            ("settled", "settle", Some(ERROR), "completed"),
        ] {
            let key = self.hint_again(&id, &wire);
            let mut flags = vec![(TRANSITION, transition)];
            if let Some(flag) = flag {
                flags.push((flag, "1"))
            }
            self.hint_worker(name, OTHER, &flags);
            assert_eq!(field("claim_key"), key);
            assert_eq!(field("status"), status);
        }
        for (transition, status) in [
            ("keep", "failed"),
            ("transfer", "running"),
            ("settle", "completed"),
        ] {
            let uuid = uuid::Uuid::new_v4().to_string();
            let mut timed = wire.clone();
            timed["uuid"] = json!(uuid);
            timed["options"]["timeout"] = json!({"secs":1,"nanos":0});
            let mut key = self.hint_again(&id, &timed);
            self.hint_worker(
                "hint-timeout",
                OTHER,
                &[(TRANSITION, transition), ("FIXTURE_HINT_TIMEOUT", "1")],
            );
            if transition == "transfer" {
                key = "a".repeat(64)
            }
            assert_eq!(field("claim_key"), key);
            assert_eq!(field("status"), status);
            let failure = self.sql(&format!(
                "SELECT exception FROM failed_jobs WHERE uuid='{uuid}'"
            ));
            assert!(failure.contains("queued job timed out"), "{failure}");
            self.write(&format!("DELETE FROM failed_jobs WHERE uuid='{uuid}'"));
        }
        assert_eq!(
            self.sql("SELECT status FROM webhook_hints ORDER BY status"),
            "completed\nexpired\nignored"
        );
    }
    pub(super) fn hints(&mut self) {
        let before = self.sql(CALLS);
        let log = self.path("hint-observation.jsonl");
        self.app
            .vars
            .push(("FIXTURE_RECEIPT_OBSERVATION", log.display().to_string()));
        let broken = self.launch(
            "hint-missing-queue",
            self.app.cmd().env("DB_QUEUE_TABLE", "missing_hint_jobs"),
        );
        self.hint_send(HINT_STD, 500, b"known", None);
        drop(broken);
        assert_eq!(self.sql(COUNT), "0");
        let server = self.launch("hints", &mut self.app.cmd());
        self.hint_send(POST, 500, b"known", None);
        for value in ["", &"0".repeat(64)] {
            self.hint_send(HINT, 500, b"known", Some(("Signature", value)));
        }
        self.hint_send(HINT_STD, 500, b"known", Some(("Webhook-Id", "partial")));
        self.hint_send("/api/package/hint-wrong-scope", 500, b"known", None);
        self.hint_send(HINT, 202, b"foreign-task", None);
        assert_eq!(self.sql(COUNT), "0");
        self.jobs(0);
        self.hint_actions();
        assert_eq!(self.sql(CALLS), before);
        self.jobs(0);
        drop(server);
        let server = self.launch("hints-restart", &mut self.app.cmd());
        self.hint_send(HINT, 429, b"known", None);
        self.hint_send(
            HINT,
            200,
            b"known",
            Some(("Signature", &signature(SECRET, b"known"))),
        );
        assert_eq!(
            self.sql(CALLS).parse::<usize>().unwrap(),
            before.parse::<usize>().unwrap() + 1
        );
        assert_eq!(self.sql(COUNT), "3");
        let marker = self.path("hint-signed-receipt.json");
        self.app
            .run(self.app.cmd().env(OUTPUT, &marker), &WORK[..4], true);
        assert_eq!(read(&marker)["name"], "hint");
        drop(server);
        self.app.vars.pop();
        totals(
            &lines(&log),
            "outcome",
            &[
                ("invalid_signature", 4),
                ("failed", 2),
                ("unverified_hint", 4),
                ("rate_limited", 1),
                ("accepted", 1),
            ],
        );
    }
}
const PRUNE: &str = "webhook-client:prune";
const RECOVER: &str = "webhook-client:recover";
const LOOKUP: &str = "--lookup-hints";
const ARG: &str = "--scope=webhook-acceptance";
impl Host {
    pub(super) fn hint_retention(&self) {
        let before = self.sql(CALLS);
        let time = now();
        self.write("UPDATE webhook_hints SET expires_at=1 WHERE status='completed'");
        let id = |i: usize| format!("11111111-1111-4111-8111-{i:012}");
        let insert = |i, status: &str, expires: u64, scope: &str| {
            let key = sha(scope.as_bytes());
            let id = id(i);
            self.write(&format!("INSERT INTO webhook_hints (id,scope_key,scope,profile,revision,task_id,status,expires_at) VALUES ('{id}', '{key}', '{scope}', 'hint', 'hint-one', 'local-task', '{status}', {expires})"));
        };
        insert(1, "running", time - 10, SCOPE);
        insert(2, "running", time - 180, SCOPE);
        insert(3, "pending", time + 300, SCOPE);
        insert(4, "failed", 1, "unrelated-scope");
        insert(5, "pending", 1, SCOPE);
        insert(6, "running", 1, "unrelated-scope");
        let inspect = |i| self.app.json(&[INSPECT, &id(i), "--lookup-hint", ARG]);
        let status = |i| {
            self.sql(&format!(
                "SELECT status FROM webhook_hints WHERE id='{}'",
                id(i)
            ))
        };
        assert!(inspect(6).is_null());
        assert_eq!(inspect(1)["recoverable"], false);
        assert_eq!(
            inspect(2),
            json!({"id":id(2),"profile":"hint","revision":"hint-one","status":"running","expires_at":time-180,"recoverable":true})
        );
        let recover = [RECOVER, LOOKUP, ARG];
        let prune = [PRUNE, LOOKUP, ARG];
        assert!(
            self.cli(&[RECOVER, LOOKUP, ARG, "--pretend"])
                .contains("可收尾 2 条")
        );
        assert_eq!([5, 2].map(status), ["pending", "running"]);
        assert!(
            self.cli(&[RECOVER, LOOKUP, ARG, "--limit=1"])
                .contains("已收尾 1 条")
        );
        assert_eq!([5, 2].map(status), ["expired", "running"]);
        assert!(self.cli(&recover).contains("已收尾 1 条"));
        assert!(self.cli(&recover).contains("已收尾 0 条"));
        assert_eq!(inspect(2)["recoverable"], false);
        assert_eq!(inspect(5)["status"], "expired");
        assert_eq!(
            [1, 2, 3, 4, 5, 6].map(status),
            [
                "running", "failed", "pending", "failed", "expired", "running"
            ]
        );
        assert!(
            self.cli(&[PRUNE, LOOKUP, ARG, "--pretend", "--limit=2"])
                .contains("可清理 2 条")
        );
        assert_eq!(self.sql(COUNT), "9");
        assert!(
            self.cli(&[PRUNE, LOOKUP, ARG, "--limit=1"])
                .contains("已清理 1 条")
        );
        assert_eq!(self.sql(COUNT), "8");
        assert!(self.cli(&prune).contains("已清理 3 条"));
        assert_eq!(
            self.sql("SELECT status FROM webhook_hints ORDER BY status"),
            "failed\nignored\npending\nrunning\nrunning"
        );
        self.jobs(0);
        assert_eq!(self.sql(CALLS), before);
        assert!(self.cli(&prune).contains("已清理 0 条"));
        for i in 7..15 {
            insert(i, if i % 2 == 1 { "pending" } else { "running" }, 1, SCOPE);
        }
        // 四个独立进程同时竞争。收尾和清理可以交错，各自只能计数一次。
        let barrier = std::sync::Barrier::new(4);
        let counts = thread::scope(|s| {
            [recover, recover, prune, prune]
                .map(|args| {
                    let mut cmd = self.app.cmd();
                    let barrier = &barrier;
                    s.spawn(move || {
                        barrier.wait();
                        let out = Child::spawn(&mut cmd, &args).wait(45, true);
                        let prefix = if args == recover {
                            "已收尾 "
                        } else {
                            "已清理 "
                        };
                        out.split_once(prefix)
                            .unwrap()
                            .1
                            .split_once(" 条")
                            .unwrap()
                            .0
                            .parse::<usize>()
                            .unwrap()
                    })
                })
                .map(|h| h.join().unwrap())
        });
        assert!(counts[0] + counts[1] <= 8, "{counts:?}");
        assert_eq!(counts[2] + counts[3], 8);
        assert_eq!(self.sql(COUNT), "5");
        assert_eq!(
            [1, 3, 4, 6].map(status),
            ["running", "pending", "failed", "running"]
        );
        assert!(self.cli(&recover).contains("已收尾 0 条"));
        assert!(self.cli(&prune).contains("已清理 0 条"));
        self.reject(
            &mut self.app.cmd(),
            &[PRUNE, LOOKUP, ARG, "--verification-audit"],
            15,
        );
    }
    pub(super) fn audit(&mut self) {
        let body = b"private-body-for-audit";
        let listener = self.path("audit-listener-ran");
        let before = self.sql(CALLS).parse::<usize>().unwrap();
        let base = self.app.vars.len();
        self.app.vars.extend([
            ("FIXTURE_EMPTY_SECRET", String::new()),
            (
                "FIXTURE_AUDIT_LISTENER_FAIL",
                listener.display().to_string(),
            ),
        ]);
        self.cli(&["config:cache"]);
        let server = self.launch("verification-audit", &mut self.app.cmd());
        let send = |profile: &str, status: u16, signed: Option<&str>| {
            let path = format!("/api/package/{profile}?query=private-query");
            let mut headers = vec![
                ("Content-Type", BINARY),
                ("X-Private", "private-header-for-audit"),
            ];
            if let Some(sig) = signed {
                headers.push(("Signature", sig));
            }
            let reply = http::request_bytes(
                self.app.addr,
                "POST",
                &path,
                JSON,
                headers,
                body,
                Duration::from_secs(10),
            )
            .unwrap();
            assert_eq!(reply.status(), status, "{profile} {}", reply.body);
        };
        send("audit-required", 500, None);
        let bad = "0".repeat(64);
        for _ in 0..3 {
            send("audit-required", 500, Some(&bad));
        }
        assert_eq!(fs::read(listener).unwrap(), b"ran");
        send("audit-error", 500, Some(&bad));
        send("audit-required", 200, Some(&signature(SECRET, body)));
        assert_eq!(self.sql(CALLS), (before + 1).to_string());
        self.jobs(1);
        let marker = self.path("audited-worker.json");
        self.app
            .run(self.app.cmd().env(OUTPUT, &marker), &WORK[..4], true);
        assert_eq!(read(&marker)["body"], json!(body));
        self.jobs(0);
        let entries=self.app.db().text_rows("SELECT profile,revision,validator,policy,classification,evidence FROM webhook_verification_audits");
        for value in [
            "audit-required\taudit-v1\tdefault\tsignature_required\trejected\tmissing_signature",
            "audit-required\taudit-v1\tdefault\tsignature_required\trejected\tinvalid_signature",
            "audit-required\taudit-v1\tdefault\tsignature_required\tverified\tsignature_accepted",
            "audit-error\taudit-error-v1\tdefault\tsignature_required\trejected\tvalidator_error",
            "hint\thint-one\tdefault\tfixture-hint\tunverified_hint\tmissing_signature",
            "hint-standard\t1\tstandard\tsignature_required\trejected\tinvalid_signature",
        ] {
            assert!(entries.iter().any(|x| x == value), "{value}");
        }
        assert!(
            entries
                .iter()
                .all(|x| !x.contains("private-") && !x.contains(SECRET))
        );
        assert_eq!(
            self.sql("SELECT COUNT(*) FROM webhook_verification_audits WHERE profile='post'"),
            "0"
        );
        assert!(matches!(self.sql("SELECT COUNT(*) FROM webhook_verification_audits WHERE profile='audit-required' AND evidence='invalid_signature'").as_str(),"1"|"2"));
        let query = if self.driver == "sqlite" {
            "SELECT name FROM pragma_table_info('webhook_verification_audits')"
        } else {
            "SELECT column_name FROM information_schema.columns WHERE table_name='webhook_verification_audits'"
        };
        assert_eq!(
            self.sql(query).lines().collect::<BTreeSet<_>>(),
            BTreeSet::from([
                "audit_key",
                "scope_key",
                "scope",
                "profile",
                "revision",
                "validator",
                "policy",
                "classification",
                "evidence",
                "observed_minute"
            ])
        );
        self.write(
            "UPDATE webhook_verification_audits SET observed_minute=0 WHERE profile='audit-error'",
        );
        let audit = "--verification-audit";
        let limit = "--limit=1";
        assert!(
            self.cli(&[PRUNE, audit, limit, "--scope=another-account"])
                .contains("已清理 0 条")
        );
        assert!(
            self.cli(&[PRUNE, audit, limit, ARG, "--pretend"])
                .contains("可清理 1 条")
        );
        assert!(
            self.cli(&[PRUNE, audit, limit, ARG])
                .contains("已清理 1 条")
        );
        assert_eq!(
            self.sql(
                "SELECT COUNT(*) FROM webhook_verification_audits WHERE profile='audit-error'"
            ),
            "0"
        );
        assert_eq!(
            self.sql("SELECT COUNT(*) FROM webhook_verification_audits"),
            (entries.len() - 1).to_string()
        );
        assert_eq!(self.sql(CALLS), (before + 1).to_string());
        drop(server);
        self.cli(&["config:clear"]);
        self.app.vars.truncate(base);
    }
}
