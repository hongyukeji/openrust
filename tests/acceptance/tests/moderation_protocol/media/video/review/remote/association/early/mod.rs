//! 回调早于送审响应时，先延期，等待关联键落库再查单。复用数据库、Redis 和本地供应商协议。
use super::*;
use crate::media::video::{aliyun, tencent};
mod dispatch;
mod wire;
use dispatch::{Dispatch, recover};
use wire::Provider::{self, Aliyun, Sight, Tencent};
#[derive(Clone, Copy, Default)]
struct Mode {
    auto: bool,
    redis: bool,
    local: bool,
    fragment: bool,
}
struct Scenario<'a> {
    app: &'a App<'a>,
    remote: &'a Remote<'a>,
    ingress: &'a Ingress,
    provider: Provider,
    mode: Mode,
    dispatch: Option<&'a Dispatch>,
    references: std::cell::RefCell<std::collections::HashSet<String>>,
}
struct Deferred {
    receipt: String,
    scheduled: i64,
}
impl Scenario<'_> {
    fn post(&self, marker: &str, fault: &str, previous: bool) {
        self.provider
            .post(self.app, self.ingress, marker, fault, previous);
    }
    fn consume(&self) {
        if self.dispatch.is_some() {
            recover(self.app, false, true);
            self.app.cli(
                &mut self.app.cmd(),
                &["queue:work", "redis", &format!("--queue={JOB}"), "--once"],
            );
        } else {
            consume(self.app, JOB);
        }
    }
    fn read(&self, r: &Value) -> Value {
        self.app.process("find", r)
    }
    fn processed(&self, n: usize) {
        assert_eq!(
            self.app
                .single("SELECT COUNT(*) FROM webhook_calls WHERE processed_at IS NOT NULL"),
            n.to_string()
        );
    }
    fn fragment(&self, r: &Value) {
        let app = self.app;
        for fault in ["changed", "missing", "duplicate"] {
            self.post("tampered", fault, false);
        }
        if self.provider == Aliyun {
            for fault in [
                "wrong-uid",
                "wrong-type",
                "duplicate-content-type",
                "bad-escape",
                "bad-utf8",
            ] {
                self.post("tampered", fault, false);
            }
        }
        assert_eq!(app.single("SELECT COUNT(*) FROM webhook_calls"), "0");
        self.post("fragment", "", false);
        if self.mode.fragment {
            let receipt = receipt(app);
            let d = self.dispatch.unwrap();
            d.retained(app, &receipt);
            d.set(false);
            d.retry(app, &receipt, false, true);
            d.set(true);
            assert!(recover(app, true, true).contains("可派发 0 条"));
            d.resume(app, &receipt);
        }
        self.consume();
        self.processed(1);
        assert_eq!(self.read(r).get("callback_receipt"), Some(&Value::Null));
    }
    fn defer(&self, r: &Value) -> Deferred {
        let app = self.app;
        let cloud = self.provider != Sight;
        if cloud {
            self.fragment(r);
        }
        if let Some(d) = self.dispatch {
            d.set(false);
        }
        self.post("early", "", cloud);
        let receipt = receipt(app);
        assert_eq!(self.read(r).get("callback_receipt"), Some(&Value::Null));
        if let Some(d) = self.dispatch {
            d.retry(app, &receipt, true, false);
            d.resume(app, &receipt);
        }
        self.consume();
        assert_eq!(
            app.single("SELECT processing_deferrals FROM webhook_calls WHERE processed_at IS NULL"),
            "1"
        );
        assert_eq!(
            app.single(
                "SELECT COUNT(*) FROM webhook_calls WHERE processing_next_at = updated_at + 10"
            ),
            "1"
        );
        self.processed(usize::from(cloud));
        self.post("early", "", self.provider == Aliyun);
        assert_eq!(
            app.single("SELECT COUNT(*) FROM webhook_calls"),
            (1 + usize::from(cloud)).to_string()
        );
        let key = app.single(&format!(
            "SELECT processing_deferred_key FROM webhook_calls WHERE id='{receipt}'"
        ));
        assert!(key.len() == 64 && key.is_ascii() && !key.contains(self.provider.task()));
        let scheduled = app
            .single(&format!(
                "SELECT processing_next_at FROM webhook_calls WHERE id='{receipt}'"
            ))
            .parse()
            .unwrap();
        if let Some(d) = self.dispatch.filter(|_| self.mode.auto) {
            d.set(false);
        }
        Deferred { receipt, scheduled }
    }
    fn submit(&self, r: &Value, early: bool) -> (Value, Option<Deferred>) {
        let provider = self.provider;
        let app = self.app;
        let (tx, rx) = mpsc::channel();
        let ((accepted, pending), reqs) = self.remote.supplier.respond(
            1,
            |_, req| {
                let response = provider.submitted(req);
                let (release, wait) = mpsc::channel();
                tx.send((response.0, response.1, release)).unwrap();
                wait.recv_timeout(Duration::from_secs(20)).unwrap();
                response.2
            },
            || {
                thread::scope(|s| {
                    let worker = s.spawn(|| app.process("submit", r));
                    let (url, reference, release) =
                        rx.recv_timeout(Duration::from_secs(8)).unwrap();
                    if let Some(reference) = reference {
                        assert!(self.references.borrow_mut().insert(reference));
                    }
                    if provider != Sight {
                        self.remote
                            .media
                            .check_download(&url, &self.remote.media.versions[0]);
                    }
                    let deferred = early.then(|| self.defer(r));
                    release.send(()).unwrap();
                    (worker.join().unwrap(), deferred)
                })
            },
        );
        if provider == Sight {
            self.remote.verify(Action::Submit(0), &reqs[0]);
        }
        if let Some(d) = self.dispatch.filter(|_| self.mode.auto && early) {
            d.set(true);
        }
        assert_eq!(accepted["submission"]["task"], self.provider.task());
        assert_eq!(accepted.get("callback_receipt"), Some(&Value::Null));
        (accepted, pending)
    }
    fn throttle(&self, r: &Value) -> Option<Value> {
        if self.provider != Sight {
            return None;
        }
        let app = self.app;
        app.due(r);
        let mut result = failure(429);
        if !self.mode.local {
            result.retry_after = vec!["240".into()];
        }
        let mut held = self
            .remote
            .call(Action::Query, result, || app.process("query", r));
        assert_eq!(held["query_attempts"], 1);
        assert_eq!(held["query_failure"], "throttled");
        assert_eq!(held.get("callback_receipt"), Some(&Value::Null));
        if self.mode.local {
            assert_eq!(app.single(&format!("SELECT COUNT(*) FROM moderation_checks WHERE id='{}' AND provider_retry_at IS NULL",check_id(r))),"1");
            app.update_check(r, "available_at=available_at+120");
            held = self.read(r);
        }
        Some(held)
    }
    fn collisions(&self, accepted: &Value) -> Vec<Value> {
        assert_eq!(accepted["profile"]["account"], "original-account");
        let app = self.app;
        (0..18)
            .map(|n| {
                let other =
                    app.stage_remote(&format!("other-task-{n}"), &self.remote.media.versions[0]);
                let mut profile = other["profile"].clone();
                let mut task = self.provider.task().to_string();
                if n < 16 {
                    profile["account"] = json!("Original-account");
                } else if n == 16 {
                    profile["driver"] = json!("other-provider");
                } else {
                    task = task
                        .chars()
                        .map(|ch| {
                            if ch.is_ascii_uppercase() {
                                ch.to_ascii_lowercase()
                            } else {
                                ch.to_ascii_uppercase()
                            }
                        })
                        .collect();
                    assert_ne!(task, self.provider.task());
                }
                let encoded = profile.to_string().replace('\'', "''");
                app.db.fixture_write(&format!(
                    "UPDATE moderation_reviews SET profile_revision='{encoded}' WHERE id='{}'",
                    id(&other)
                ));
                app.update_check(
                    &other,
                    &format!(
                        "submission='Submitted', remote_task_id='{}'",
                        task.replace('\'', "''")
                    ),
                );
                other
            })
            .collect()
    }
    fn wake(&self, job: &Deferred) {
        let app = self.app;
        let receipt = &job.receipt;
        if let Some(d) = self.dispatch {
            d.set(false);
        }
        let wake = || {
            app.cli(
                &mut app.cmd(),
                &["drivers:moderation-wake-callback", receipt],
            )
        };
        if !self.mode.auto {
            assert_eq!(wake().trim(), "true");
        }
        let due = app
            .single(&format!(
                "SELECT processing_next_at FROM webhook_calls WHERE id='{receipt}'"
            ))
            .parse::<i64>()
            .unwrap();
        assert!(due < job.scheduled);
        assert_eq!(wake().trim(), "false");
    }
    fn associate(&self, r: &Value, job: &Deferred, unrelated: &[Value]) -> Value {
        let app = self.app;
        let receipt = &job.receipt;
        if let Some(d) = self.dispatch {
            d.retry(app, receipt, false, false);
            assert_eq!(self.read(r).get("callback_receipt"), Some(&Value::Null));
            d.resume(app, receipt);
        }
        self.consume();
        let associated = self.read(r);
        assert_eq!(associated["callback_receipt"], *receipt);
        let ids = |key: &str| {
            unrelated
                .iter()
                .map(|v| format!("'{}'", v[key].as_str().unwrap()))
                .collect::<Vec<_>>()
                .join(",")
        };
        let checks = ids("check_id");
        assert_eq!(app.single(&format!("SELECT COUNT(*) FROM moderation_checks WHERE id IN ({checks}) AND confirmation_callback_id IS NULL")),unrelated.len().to_string());
        app.db.fixture_write(&format!(
            "DELETE FROM moderation_checks WHERE id IN ({checks})"
        ));
        app.db.fixture_write(&format!(
            "DELETE FROM moderation_reviews WHERE id IN ({})",
            ids("id")
        ));
        associated
    }
    fn execute(&self, r: &Value) {
        let app = self.app;
        let (accepted, job) = self.submit(r, true);
        let job = job.unwrap();
        // 送审落库后立即唤醒，避免准备其他审核时耗尽真实延期窗口。
        self.wake(&job);
        let held = self.throttle(r);
        let unrelated = self.collisions(&accepted);
        let associated = self.associate(r, &job, &unrelated);
        let queue = "SELECT COUNT(*) FROM jobs WHERE queue='moderation-recovery'";
        let schedule = || app.cli(&mut app.cmd(), &["schedule:run"]);
        if let Some(h) = &held {
            assert_eq!(associated["next_query_at"], h["next_query_at"]);
            schedule();
            assert_eq!(app.single(queue), "0");
        } else {
            assert!(
                associated["next_query_at"].as_i64().unwrap()
                    < accepted["next_query_at"].as_i64().unwrap()
            );
        }
        let early = usize::from(self.provider == Sight);
        assert_eq!(associated["query_attempts"], early);
        assert_eq!(associated.get("decision"), Some(&Value::Null));
        self.processed(2 - early);
        app.db.fixture_write(&format!(
            "UPDATE jobs SET available_at=1 WHERE queue='{JOB}'"
        ));
        if app.single(&format!("SELECT COUNT(*) FROM jobs WHERE queue='{JOB}'")) != "0" {
            self.consume();
        }
        assert_eq!(self.read(r), associated);
        if self.provider == Aliyun {
            self.post("early", "", false);
            self.consume();
            assert_eq!(self.read(r), associated);
        }
        if held.is_some() {
            app.update_check(r, "available_at=1,provider_retry_at=1");
        }
        schedule();
        self.provider
            .check_query(self.remote, || consume(app, RECOVERY));
        let checked = self.read(r);
        assert_eq!(checked["query_attempts"], early + 1);
        assert_eq!(checked["query_failure"], "incomplete_coverage");
        assert_eq!(checked.get("decision"), Some(&Value::Null));
        assert_eq!(checked["callback_receipt"], job.receipt);
        for marker in ["late", "other"].into_iter().chain(
            match self.provider {
                Sight => [].as_slice(),
                Tencent => ["policy", "live"].as_slice(),
                Aliyun => ["unsupported-status"].as_slice(),
            }
            .iter()
            .copied(),
        ) {
            self.post(marker, "", false);
            self.consume();
            assert_eq!(self.read(r), checked);
        }
        let duplicate = app.stage_remote("ambiguous-task", &self.remote.media.versions[0]);
        self.submit(&duplicate, false);
        self.post("ambiguous", "", false);
        self.consume();
        assert_eq!(
            self.read(&duplicate).get("callback_receipt"),
            Some(&Value::Null)
        );
        self.remote.quiet(|| ());
        assert_eq!(
            app.single("SELECT COUNT(*) FROM failed_jobs"),
            match self.provider {
                Sight => "2",
                Tencent => "4",
                Aliyun => "3",
            }
        );
        assert_eq!(app.single("SELECT COUNT(*) FROM jobs"), "0");
    }
}

fn exercise(driver: &'static str, provider: Provider, mode: Mode) {
    objects::isolated(|bucket| {
        dispatch::isolated(mode.redis, |dispatch| {
            let tmp = Scratch::new("deferred");
            let root = tmp.path();
            let data = clips(root, ["purple", "white"]);
            let remote = Remote {
                supplier: Fixture::new(),
                media: Media::new(bucket, None, VIDEO, [&data[0], &data[1]]),
            };
            let mut app = App::new(root, driver, bucket, &remote.supplier);
            setup(&mut app);
            if mode.auto {
                app.env.insert(
                    "MODERATION_CALLBACK_FIXTURE_INBOX_SCOPE",
                    dispatch::SCOPE.into(),
                );
            }
            if let Some(d) = dispatch {
                d.configure(&mut app);
            }
            provider.configure(&mut app);
            let r = prepare(&app, &remote.media.versions[0]);
            app.serve("http.log", || {
                let ingress = Ingress::new(&app);
                Scenario {
                    app: &app,
                    remote: &remote,
                    ingress: &ingress,
                    provider,
                    mode,
                    dispatch,
                    references: Default::default(),
                }
                .execute(&r);
            });
        })
    });
}
macro_rules! cases{
 ($name:ident,$provider:ident $(,$flag:ident)*)=>{
 mod $name{
 use super::*;
 fn case(driver:&'static str){exercise(driver,$provider,Mode{$($flag:true,)*..Mode::default()});}
 #[test]fn sqlite(){case("sqlite");}
 #[test]fn mysql(){db::isolated(concat!("media::video::review::remote::association::early::",stringify!($name),"::mysql"),"mysql",||case("mysql"));}
 #[test]fn postgres(){db::isolated(concat!("media::video::review::remote::association::early::",stringify!($name),"::postgres"),"postgres",||case("pgsql"));}
 }
 }
}
cases!(sightengine, Sight);
cases!(sightengine_auto, Sight, auto);
cases!(sightengine_local, Sight, local);
cases!(sightengine_redis, Sight, redis);
cases!(sightengine_redis_local, Sight, redis, auto, local);
cases!(tencent_cloud, Tencent);
cases!(tencent_auto, Tencent, auto);
cases!(tencent_redis, Tencent, redis);
cases!(tencent_fragment, Tencent, redis, fragment);
cases!(aliyun_cloud, Aliyun);
cases!(aliyun_auto, Aliyun, auto);
cases!(aliyun_redis, Aliyun, redis);
cases!(aliyun_fragment, Aliyun, redis, fragment);
cases!(sightengine_local_auto, Sight, local, auto);
cases!(sightengine_redis_manual_local, Sight, redis, local);
cases!(sightengine_redis_auto, Sight, redis, auto);
cases!(aliyun_redis_auto, Aliyun, redis, auto);
cases!(aliyun_fragment_auto, Aliyun, redis, auto, fragment);
cases!(tencent_redis_auto, Tencent, redis, auto);
cases!(tencent_fragment_auto, Tencent, redis, auto, fragment);
