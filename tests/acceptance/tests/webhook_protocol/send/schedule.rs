use super::*;
const PRETEND: &str = "--pretend";
const BACKLOG: &str = "--backlog";
const ALT: &str = "wrong-scope";
const REARM: &str = "next_wake_at=0";
fn payload(wire: &str) -> Value {
    json(text(&json(wire)["payload"]))
}
impl Site {
    fn redis_key(&self) -> String {
        format!(
            "{}:queues:webhook-outgoing",
            self.app.root.path().file_name().unwrap().to_str().unwrap()
        )
    }
    fn wires(&self, id: &str) -> Vec<String> {
        self.redis
            .as_ref()
            .unwrap()
            .cli("6379", &["LRANGE", &self.redis_key(), "0", "-1"])
            .lines()
            .filter(|wire| payload(wire)["data"] == id)
            .map(str::to_owned)
            .collect()
    }
    fn queued(&self, id: &str) -> usize {
        if self.redis.is_some() {
            return self.wires(id).len();
        }
        self.sql(&format!("SELECT COUNT(*) FROM jobs WHERE queue='webhook-outgoing' AND payload LIKE '%{id}%' AND reserved_at IS NULL")).parse().unwrap()
    }
    fn wake(&self, id: &str) -> u64 {
        self.sql(&format!(
            "SELECT coalesce(next_wake_at,0) FROM webhook_deliveries WHERE id='{id}'"
        ))
        .parse()
        .unwrap()
    }
    fn recover(&self, options: &[&str]) -> Value {
        parsed(&self.cli(&[&[RECOVER, "--scope", SCOPE][..], options].concat()))
    }
    fn recovered(&self, field: &str, count: u64) {
        assert_eq!(self.recover(&[])[field], count);
    }
    pub(super) fn schedule(&self) {
        assert!(self.cli(&["schedule:list"]).contains(RECOVER));
        let registered = self.normal("recover-unenqueued");
        assert_eq!((self.wake(&registered), self.queued(&registered)), (0, 0));
        assert_eq!(
            self.recover(&[PRETEND]),
            json!({"candidates":1,"queued":0,"retired":0,"skipped":0,"failed":0})
        );
        assert_eq!(
            parsed(&self.cli(&[RECOVER, "--scope", ALT]))["candidates"],
            0
        );
        let second = self.normal("recover-backlog-peer");
        let oldest = self.available(&registered) - 1;
        self.update(&second, &format!("available_at={oldest}"));
        for limit in [1, 2] {
            assert_eq!(
                self.recover(&[PRETEND, BACKLOG, &format!("--limit={limit}")]),
                json!({"candidates":limit,"oldest_available_at":oldest,"has_more":limit==1})
            );
        }
        let empty = json!({"candidates":0,"oldest_available_at":null,"has_more":false});
        assert_eq!(
            parsed(&self.cli(&[RECOVER, "--scope", ALT, PRETEND, BACKLOG])),
            empty
        );
        let (ok, out, err) = self.invoke(&[RECOVER, "--scope", SCOPE, BACKLOG], 20);
        assert!(!ok && (out + &err).contains(PRETEND));
        for id in [&registered, &second] {
            assert_eq!((self.wake(id), self.queued(id)), (0, 0));
        }
        let peer = self.node("scheduler-peer", false);
        parallel(2, |i| [&self.app, &peer][i].cli(&["schedule:run"]));
        for id in [&registered, &second] {
            assert_ne!(self.wake(id), 0);
            assert_eq!(self.queued(id), 1);
        }
        self.recovered("candidates", 0);
        assert_eq!(self.state(&registered), "pending\t0");
        assert_eq!(self.recover(&[PRETEND, BACKLOG]), empty);
        self.captured("recover-unenqueued", 0, &[]);
        self.work();
        self.work();
        for id in [&registered, &second] {
            assert_eq!(self.state(id), "succeeded\t1");
        }
        for key in ["recover-unenqueued", "recover-backlog-peer"] {
            self.captured(key, 1, &[]);
        }
        let lost = self.submit("recover-lost", "builder-async-if", BODY, 202);
        assert_eq!(self.queued(&lost), 1);
        assert_ne!(self.wake(&lost), 0);
        if let Some(service) = &self.redis {
            let [wire]: [String; 1] = self.wires(&lost).try_into().unwrap();
            assert_eq!(
                service
                    .cli("6379", &["LREM", &self.redis_key(), "1", &wire])
                    .trim(),
                "1"
            );
        } else {
            self.write(&format!(
                "DELETE FROM jobs WHERE queue='webhook-outgoing' AND payload LIKE '%{lost}%'"
            ));
        }
        assert_eq!(self.queued(&lost), 0);
        self.recovered("candidates", 0);
        self.update(&lost, REARM);
        self.recovered("queued", 1);
        assert_eq!(self.queued(&lost), 1);
        self.work();
        assert_eq!(self.state(&lost), "succeeded\t1");
        self.captured("recover-lost", 1, &[]);
        self.delayed();
        self.broker();
        self.worker_crashes();
    }
    fn delayed(&self) {
        let retry = self.normal("retry");
        self.recovered("queued", 1);
        let wire = |delayed: bool| {
            if let Some(service) = &self.redis {
                let values = if delayed {
                    service
                        .cli(
                            "6379",
                            &[
                                "ZRANGE",
                                &format!("{}:delayed", self.redis_key()),
                                "0",
                                "-1",
                            ],
                        )
                        .lines()
                        .map(str::to_owned)
                        .collect()
                } else {
                    self.wires(&retry)
                };
                assert_eq!(values.len(), 1);
                payload(&values[0])
            } else {
                json(&self.sql(&format!("SELECT payload FROM jobs WHERE queue='webhook-outgoing' AND payload LIKE '%{retry}%' AND reserved_at IS NULL")))
            }
        };
        let original = wire(false);
        self.work();
        assert_eq!(self.state(&retry), "pending\t1");
        assert_ne!(self.wake(&retry), 0);
        assert_eq!(text(&wire(true)["uuid"]), text(&original["uuid"]));
        self.recovered("candidates", 0);
        self.work();
        self.captured("retry", 1, &[]);
        let available = self.available(&retry);
        assert!(self.wake(&retry) >= available + 60);
        let until = UNIX_EPOCH + Duration::from_secs(available) + Duration::from_millis(1050);
        thread::sleep(until.duration_since(SystemTime::now()).unwrap_or_default());
        self.work();
        assert_eq!(
            self.attempts(&retry),
            "1\thttp_failure\t503\n2\tsucceeded\t204"
        );
        self.captured("retry", 2, &[]);
    }
    fn broker(&self) {
        let crash = self.normal("scheduler-crash");
        let status = super::super::run(
            self.app
                .cmd()
                .env("FIXTURE_CRASH_OUTBOUND_WAKE", "1")
                .args(["artisan", RECOVER, &format!("--scope={SCOPE}")]),
            20,
        );
        assert_eq!(status.code(), Some(82));
        assert_eq!(self.queued(&crash), 0);
        assert_eq!(self.state(&crash), "pending\t0");
        assert_ne!(self.wake(&crash), 0);
        self.recovered("candidates", 0);
        self.update(&crash, REARM);
        self.recovered("queued", 1);
        self.work();
        self.captured("scheduler-crash", 1, &[]);
        let failed = self.normal("dispatch-listener-error");
        let report = parsed(&self.fail(&[RECOVER, "--scope", SCOPE]));
        assert_eq!(report["failed"], 1);
        assert_eq!(report["queued"], 0);
        assert_ne!(self.wake(&failed), 0);
        assert_eq!(self.queued(&failed), 0);
        self.recovered("candidates", 0);
        assert_eq!(self.state(&failed), "pending\t0");
        self.update(&failed, "deadline=0");
        assert_eq!(self.recover(&[PRETEND, BACKLOG])["candidates"], 1);
        self.recovered("retired", 1);
        assert_eq!(self.state(&failed), "expired\t0");
        self.captured("dispatch-listener-error", 0, &[]);
        let id = self.normal("broker-unavailable");
        let down = |pretend| {
            let mut cmd = self.app.cmd();
            cmd.env("APP_CONFIG_CACHE", self.path("missing-broker-config.json"))
                .env("DB_QUEUE_TABLE", "outbound_acceptance_missing_queue");
            if self.redis.is_some() {
                cmd.env("REDIS_URL", "redis://127.0.0.1:1");
            }
            let mut args = vec![RECOVER, "--scope", SCOPE];
            if pretend {
                args.extend([PRETEND, BACKLOG]);
            }
            parsed(&self.app.run(&mut cmd, &args, pretend))
        };
        assert_eq!(down(true)["candidates"], 1);
        assert_eq!(down(false)["failed"], 1);
        assert_eq!(self.queued(&id), 0);
        assert_eq!(self.state(&id), "pending\t0");
        self.recovered("candidates", 0);
        self.update(&id, REARM);
        self.recovered("queued", 1);
        self.work();
        self.captured("broker-unavailable", 1, &[]);
    }
    fn worker_crashes(&self) {
        let crash = self.normal("crash");
        self.recovered("queued", 1);
        let mut task = self.spawn(&self.worker());
        self.receiver.wait("crash", 10);
        assert_eq!(self.wake(&crash), 0);
        self.recovered("candidates", 0);
        task.kill();
        self.update(&crash, "lease_until=0");
        self.recovered("queued", 1);
        assert_eq!(self.state(&crash), "running\t1");
        self.unknown(&crash, false);
        self.work();
        assert_eq!(self.attempts(&crash), RECOVERED);
        self.unknown(&crash, true);
        self.captured("crash", 2, &[]);
        self.receiver.release("crash");
        let expired = self.normal("crash-expired");
        self.recovered("queued", 1);
        let mut task = self.spawn(&self.worker());
        self.receiver.wait("crash-expired", 10);
        task.kill();
        self.update(&expired, "lease_until=0, deadline=0");
        assert_eq!(self.recover(&[PRETEND])["candidates"], 1);
        self.unknown(&expired, false);
        assert_eq!(
            parallel(2, |_| number(&self.recover(&[])["retired"]))
                .into_iter()
                .sum::<u64>(),
            1
        );
        assert_eq!(self.state(&expired), "expired\t1");
        assert_eq!(self.attempts(&expired), "1\tunknown\t0");
        self.recovered("candidates", 0);
        self.unknown(&expired, true);
        self.captured("crash-expired", 1, &[]);
        self.receiver.release("crash-expired");
        self.fail(&["migrate:rollback","--path=vendor/openrust-webhook-server/database/migrations/2026_11_25_000000_create_webhook_deliveries_table.rs","--force"]);
        assert_eq!(self.attempts(&crash), RECOVERED);
        self.recovered("candidates", 0);
    }
}
