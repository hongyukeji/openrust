//! 多租户、多入口共享供应商配额。每种数据库均在独占夹具中制造写入失败。
use super::*;
use sha2::{Digest, Sha256};
use std::{
    thread,
    time::{SystemTime, UNIX_EPOCH},
};
const TABLE: &str = "moderation_account_rate_buckets";
const ACCOUNT: &str = "original-account";
const TASK: &str = "med_detailed";
fn key(app: &str, operation: &str, account: &str) -> String {
    let digest = hex::encode(Sha256::digest(app));
    hex::encode(Sha256::digest(format!(
        "{digest}\nsightengine\n{account}\n{operation}"
    )))
}
impl App<'_> {
    fn stage(&self, intent: &str, app: &str, tenant: &str, profile: &str, version: &str) -> Value {
        serde_json::from_str(
            &self.cli(
                self.cmd()
                    .env("MODERATION_FIXTURE_DURABLE_VIDEO_PROFILE", profile),
                &[CMD, "stage", app, tenant, intent, version],
            ),
        )
        .unwrap()
    }
    fn meter(&self, operation: &str, app: &str, account: &str) -> [u64; 2] {
        let id = key(app, operation, account);
        ["used", "reset_at"].map(|field| {
            self.single(&format!("SELECT {field} FROM {TABLE} WHERE id = '{id}'"))
                .parse()
                .unwrap()
        })
    }
    fn restart(&self, operation: &str) {
        let id = key("app", operation, ACCOUNT);
        self.db.fixture_write(&format!(
            "UPDATE {TABLE} SET reset_at = 1 WHERE id = '{id}'"
        ));
    }
    fn fault(&self, review: &Value, setup: &str, cleanup: &str) {
        let before = self.meter("submit", "app", ACCOUNT);
        self.db.fixture_schema(setup);
        assert_eq!(self.post("Submit", review, 502)["error"], "ReviewStorage");
        assert_eq!(self.command("find", "app", "tenant", review), *review);
        self.db.fixture_schema(cleanup);
        assert_eq!(self.meter("submit", "app", ACCOUNT), before);
    }
}
fn window([used, reset]: [u64; 2], expected: u64) -> u64 {
    assert_eq!(used, expected);
    assert!(
        reset
            > SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs()
    );
    reset
}
fn exercise(driver: &'static str) {
    objects::isolated(|bucket| {
        let scratch = Scratch::new("moderation-account-rate");
        let root = scratch.path();
        let clips = clips(root, ["purple", "white"]);
        let storage = Media::new(bucket, None, VIDEO, [&clips[0], &clips[1]]);
        let version = &storage.versions[0];
        let supplier = Fixture::new();

        let mut app = App::new(root, driver, bucket, &supplier);
        app.env.insert(
            "MODERATION_FIXTURE_ACCOUNT_RATES",
            json!({"sightengine":{"original-account":{"submit":2,"query":1,"window_seconds":180}}})
                .to_string(),
        );
        app.env
            .insert("MODERATION_FIXTURE_QUERY_INTERVAL", "1".into());
        let accepted = Reply::json(
            json!({"status":"success","media":{"id":TASK,"uri":"sightengine-hidden-ocr-original"}}),
        );
        let submit = |call: &mut dyn FnMut() -> Value| {
            let (v, reqs) = supplier.exchange(std::slice::from_ref(&accepted), call);
            let req = &reqs[0];
            assert_eq!(req.method, "POST");
            assert_eq!(req.uri, "/1.0/video/check.json");
            assert_eq!(
                req.headers["content-type"],
                "application/x-www-form-urlencoded"
            );
            let mut fields = form(&req.body);
            storage.check_download(&fields.remove("stream_url").unwrap(), version);
            assert_eq!(
                fields,
                Form::from([
                    ("api_user".into(), "local-sightengine-account".into()),
                    ("api_secret".into(), SECRET.into()),
                    ("models".into(), "violence,text-content-2.0".into()),
                    ("text_categories".into(), "email".into()),
                    ("max_duration".into(), "900".into())
                ])
            );
            v
        };

        let private = "sightengine-hidden-ocr-original";
        let running = Reply::json(json!({
            "status":"success",
            "request":{"id":"se-query-reference"},
            "output":{
                "media":{"id":TASK,"uri":private},
                "data":{"status":"ongoing","progress":0.6,"frames":[{
                    "info":{"position":1.125},
                    "violence":{"prob":0.96},
                    "text":{
                        "detected_categories":["email"],
                        "detections":{"email":{"details":[{"match":private}]}}
                    }
                }]}
            }
        }));
        let query = |call: &mut dyn FnMut() -> Value| {
            let (v, reqs) = supplier.exchange(std::slice::from_ref(&running), call);
            let req = &reqs[0];
            assert_eq!(req.method, "GET");
            let (uri, params) = req.uri.split_once('?').unwrap();
            assert_eq!(uri, "/1.0/video/byid.json");
            assert_eq!(
                form(params.as_bytes()),
                Form::from([
                    ("api_user".into(), "local-sightengine-account".into()),
                    ("api_secret".into(), SECRET.into()),
                    ("id".into(), TASK.into())
                ])
            );
            v
        };
        for args in [
            &["migrate", "--force"][..],
            &["config:cache"],
            &["route:cache"],
        ] {
            app.cli(&mut app.cmd(), args);
        }
        assert!(
            !fs::read_to_string(root.join("config.json"))
                .unwrap()
                .contains(SECRET)
        );
        let stage = |intent| app.stage(intent, "app", "tenant", "sightengine-videos", version);
        let first = stage("rate-first");
        let second = app.stage(
            "rate-second",
            "app",
            "tenant-b",
            "same-account-videos",
            version,
        );
        let third = stage("rate-third");
        assert_eq!(first["profile"]["account"], second["profile"]["account"]);
        assert_ne!(
            first["profile"]["policy_revision"],
            second["profile"]["policy_revision"]
        );
        let log = root.join("http.log");
        let out = fs::File::create_new(&log).unwrap();
        let server = http::Server::launch_with_output(
            app.cmd().stderr(out.try_clone().unwrap()),
            out.into(),
        );
        let meter = |op| app.meter(op, "app", ACCOUNT);
        submit(&mut || {
            thread::scope(|scope| {
                let handles: Vec<_> = (0..8)
                    .map(|_| scope.spawn(|| app.post("Submit", &first, 200)))
                    .collect();
                for t in handles {
                    assert_eq!(t.join().unwrap()["state"], "Running");
                }
                Value::Null
            })
        });
        assert_eq!(
            app.command("find", "app", "tenant", &first)["submission"]["state"],
            "Submitted"
        );
        assert_eq!(meter("submit")[0], 1);
        assert!(
            app.db
                .column(&format!(
                    "SELECT used FROM {TABLE} WHERE id = '{}'",
                    key("app", "query", ACCOUNT)
                ))
                .is_empty()
        );
        let race = |action: &str, worker: &str, review: &Value| {
            thread::scope(|s| {
                let left = s.spawn(|| app.worker(worker, &second, "tenant-b"));
                let right = app.post(action, review, 200);
                json!([left.join().unwrap(), right])
            })
        };
        let states = submit(&mut || race("Submit", "submit", &third));
        let (sent, waiting, tenant) = if states[0]["submission"]["state"] == "Submitted" {
            (&states[0], &states[1], "tenant")
        } else {
            (&states[1], &states[0], "tenant-b")
        };
        assert_eq!(sent["submission"]["state"], "Submitted");
        assert_eq!(waiting["submission"]["state"], "Ready");
        assert_eq!(waiting["state"], "Pending");
        let reset = window(meter("submit"), 2);
        assert_eq!(
            app.single(&format!(
                "SELECT available_at FROM moderation_checks WHERE id = '{}'",
                check_id(waiting)
            )),
            reset.to_string()
        );
        supplier.exchange(&[], || {
            assert_eq!(app.worker("submit", waiting, tenant), *waiting)
        });
        let separate = app.stage(
            "independent-provider-account",
            "app",
            "tenant",
            "separate-account-videos",
            version,
        );
        assert_eq!(
            submit(&mut || app.post("Submit", &separate, 200))["submission"]["state"],
            "Submitted"
        );
        assert_eq!(app.meter("submit", "app", "separate-account")[0], 1);
        let other = app.stage(
            "independent-app",
            "another-app",
            "tenant",
            "sightengine-videos",
            version,
        );
        assert_eq!(
            submit(&mut || app.command("submit", "another-app", "tenant", &other))["submission"]["state"],
            "Submitted"
        );
        assert_eq!(app.meter("submit", "another-app", ACCOUNT)[0], 1);
        assert_eq!(meter("submit")[0], 2);
        app.restart("submit");
        app.due(waiting);
        assert_eq!(
            submit(&mut || app.worker("submit", waiting, tenant))["submission"]["state"],
            "Submitted"
        );
        assert_eq!(meter("submit")[0], 1);
        app.due(&first);
        app.due(&second);
        let states = query(&mut || race("Query", "query", &first));
        let (sent, waiting, tenant) = if states[0]["query_attempts"] == 1 {
            (&states[0], &states[1], "tenant")
        } else {
            (&states[1], &states[0], "tenant-b")
        };
        assert_eq!(sent["query_attempts"], 1);
        assert_eq!(waiting["query_attempts"], 0);
        assert_eq!(waiting["next_query_at"], window(meter("query"), 1));
        assert_eq!(waiting.get("query_failure"), Some(&Value::Null));
        supplier.exchange(&[], || {
            assert_eq!(app.worker("query", waiting, tenant), *waiting)
        });
        assert_eq!(meter("submit")[0], 1);
        app.restart("query");
        app.due(waiting);
        assert_eq!(
            query(&mut || app.worker("query", waiting, tenant))["query_attempts"],
            1
        );
        assert_eq!(meter("query")[0], 1);

        let invalid = stage("invalid-policy");
        supplier.exchange(&[], || {
            let bad = || {
                let mut c = app.cmd();
                c.env("APP_CONFIG_CACHE", root.join("invalid.json")).env(
                    "MODERATION_FIXTURE_ACCOUNT_RATES",
                    json!({"sightengine":{"original-account":{"submit":0}}}).to_string(),
                );
                c
            };
            app.cli(&mut bad(), &["config:cache"]);
            let stdout = artisan(
                root,
                &mut bad(),
                &[CMD, "submit", "app", "tenant", id(&invalid)],
                false,
                SECRET,
                35,
            );
            assert!(
                (stdout + &fs::read_to_string(root.join("stderr")).unwrap())
                    .contains("account_rate_limits")
            );
            assert_eq!(app.command("find", "app", "tenant", &invalid), invalid);
            app.fault(
                &invalid,
                &format!("ALTER TABLE {TABLE} RENAME TO moderation_rate_fixture_unavailable"),
                &format!("ALTER TABLE moderation_rate_fixture_unavailable RENAME TO {TABLE}"),
            );
            let id = check_id(&invalid);
            if driver == "sqlite" {
                let trigger = format!(
                    "CREATE TRIGGER reject_rate_reservation BEFORE UPDATE ON moderation_checks \
                     WHEN NEW.id = '{id}' AND NEW.submission = 'Submitting' \
                     BEGIN SELECT RAISE(ABORT, 'rate reservation rollback'); END"
                );
                app.fault(&invalid, &trigger, "DROP TRIGGER reject_rate_reservation");
            } else {
                let kind = if driver == "pgsql" {
                    "CONSTRAINT"
                } else {
                    "CHECK"
                };
                let constraint = format!(
                    "ALTER TABLE moderation_checks ADD CONSTRAINT reject_rate_reservation \
                     CHECK (id <> '{id}' OR submission <> 'Submitting')"
                );
                let cleanup =
                    format!("ALTER TABLE moderation_checks DROP {kind} reject_rate_reservation");
                app.fault(&invalid, &constraint, &cleanup);
            }
        });
        assert_eq!(
            submit(&mut || app.post("Submit", &invalid, 200))["submission"]["state"],
            "Submitted"
        );
        assert_eq!(meter("submit")[0], 2);
        for table in ["jobs", "failed_jobs"] {
            assert_eq!(app.single(&format!("SELECT COUNT(*) FROM {table}")), "0");
        }
        drop(server);
        assert!(!fs::read_to_string(log).unwrap().contains(SECRET));
    });
}
#[test]
fn sqlite() {
    exercise("sqlite");
}
#[test]
fn mysql() {
    db::isolated("media::video::review::rate::mysql", "mysql", || {
        exercise("mysql")
    });
}
#[test]
fn postgres() {
    db::isolated("media::video::review::rate::postgres", "postgres", || {
        exercise("pgsql")
    });
}
