//! 父审核与子检查共享事务。仅在独占库中用触发器、约束和外键验证回滚。
use super::{Node, binary, db, http};
use acceptance::{Scratch, run};
use serde_json::{Value, json};
use std::{fs, thread, time::Duration};
#[path = "reviews/group.rs"]
mod group;
const CMD: &str = "drivers:moderation-review";
const MIGRATIONS: &str = "vendor/openrust-content-moderation/database/migrations";
struct Reviews<'a> {
    node: Node<'a>,
    group: bool,
}
fn id(value: &Value) -> &str {
    let key = value["id"].as_str().unwrap();
    assert!(
        !key.is_empty()
            && key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    );
    key
}
fn concurrent(f: impl Fn(usize) -> Value + Sync) -> Vec<Value> {
    thread::scope(|s| {
        let work = (0..8)
            .map(|i| {
                s.spawn({
                    let f = &f;
                    move || f(i)
                })
            })
            .collect::<Vec<_>>();
        work.into_iter().map(|w| w.join().unwrap()).collect()
    })
}
impl Reviews<'_> {
    fn command(&self) -> std::process::Command {
        let mut cmd = self.node.command();
        if self.group {
            cmd.env("MODERATION_FIXTURE_GROUP", "1");
        } else {
            cmd.env(
                "MODERATION_CREDENTIAL_DIRECTORY",
                self.node.dir.join("missing-credentials"),
            )
            .env("MODERATION_FIXTURE_SIGHTENGINE_VIDEO", "http://127.0.0.1:1")
            .env("MODERATION_FIXTURE_PIN_ENDPOINT", "http://127.0.0.1:1")
            .env(
                "MODERATION_FIXTURE_IMAGE_ORIGIN",
                "https://media.fixture.invalid",
            );
        }

        if self.group {
            cmd.env(
                "MODERATION_FIXTURE_RESULT",
                self.node.dir.join("worker.json"),
            );
        }
        cmd
    }
    fn cli(&self, words: &[&str], fail: bool, later: bool) -> String {
        let mut cmd = self.command();
        let tmp = Scratch::new("reviews-out");
        let out = tmp.path().join("out");
        let err = tmp.path().join("err");
        if later {
            cmd.env(
                "MODERATION_FIXTURE_RESULT",
                self.node.dir.join("worker.json"),
            );
            cmd.env("MODERATION_FIXTURE_PIN_CHANGE", "missing");
        }
        let exit = run(
            cmd.arg("artisan")
                .args(words)
                .stdout(fs::File::create(&out).unwrap())
                .stderr(fs::File::create(&err).unwrap()),
            if self.group { 30 } else { 50 },
        );
        let text = fs::read_to_string(out).unwrap();
        assert_eq!(
            exit.success(),
            !fail,
            "{words:?}: {text} {}",
            fs::read_to_string(err).unwrap()
        );
        text
    }
    fn artisan(&self, args: &[&str]) -> String {
        self.cli(args, false, false)
    }
    fn json(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.artisan(args)).unwrap()
    }
    fn fail(&self, args: &[&str]) {
        self.cli(args, true, false);
    }
    fn count(&self, table: &str) -> u64 {
        let rows = self
            .node
            .db
            .column(&format!("SELECT COUNT(*) FROM {table}"));
        assert_eq!(rows.len(), 1);
        rows[0].parse().unwrap()
    }
    fn worker(&self) -> Value {
        let file = self.node.dir.join("worker.json");
        if file.exists() {
            fs::remove_file(&file).unwrap();
        }
        self.cli(&["queue:work", "database", "--once"], false, !self.group);
        serde_json::from_slice(&fs::read(file).unwrap()).unwrap()
    }
    fn queue(&self, key: &str) {
        let payloads = self.node.db.column("SELECT payload FROM jobs");
        assert_eq!(payloads.len(), 1);
        let raw = &payloads[0];
        assert!(
            raw.contains(key)
                && !raw.contains("profile")
                && !raw.contains(if self.group {
                    "revision-2"
                } else {
                    "versions/clip.mp4"
                })
        );
    }
    fn gate(&self, name: &str, table: &str, trigger: &str, check: &str) -> String {
        let db = self.node.db;
        if db.driver == "sqlite" {
            db.fixture_schema(&format!("CREATE TRIGGER {name} {trigger} BEGIN SELECT RAISE(ABORT, 'acceptance rollback'); END"));
            format!("DROP TRIGGER {name}")
        } else {
            db.fixture_schema(&format!(
                "ALTER TABLE {table} ADD CONSTRAINT {name} CHECK ({check})"
            ));
            let drop = if db.driver == "pgsql" {
                "CONSTRAINT"
            } else {
                "CHECK"
            };
            format!("ALTER TABLE {table} DROP {drop} {name}")
        }
    }
    fn post(&self, headers: &[(&str, &str)], statuses: &[u16]) -> Value {
        let endpoint = if self.group {
            "group"
        } else {
            "sightengine-video"
        };
        let result = http::request(
            self.node.addr,
            "POST",
            &format!("/api/drivers/moderation/{endpoint}"),
            "application/json",
            headers.iter().copied(),
            "",
            Duration::from_secs(12),
        )
        .unwrap();
        assert!(
            statuses.contains(&result.status()),
            "{statuses:?}: {} {}",
            result.status(),
            result.body
        );
        serde_json::from_str(&result.body).unwrap()
    }
    fn serve(&self) -> http::Server {
        self.artisan(&["config:cache"]);
        self.artisan(&["route:cache"]);
        let mut cmd = self.command();
        if self.group {
            cmd.env("MODERATION_FIXTURE_GROUP", "");
        }
        http::Server::launch(cmd.env("WEBHOOK_HTTP", "1"))
    }
    fn storage(&self) {
        self.artisan(&["migrate:rollback", "--step=2", "--force"]);
        self.artisan(&["migrate", "--force"]);
        let publish = ["vendor:publish", "--tag=moderation-migrations"];
        self.artisan(&publish);
        let mut files = fs::read_dir(self.node.dir.join("database/migrations"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| {
                p.file_name()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .contains("moderation")
            })
            .collect::<Vec<_>>();
        files.sort();
        assert_eq!(files.len(), 9);
        let expected = fs::read_to_string(&files[0]).unwrap() + "\n// 自定义迁移保留\n";
        fs::write(&files[0], &expected).unwrap();
        self.artisan(&publish);
        assert_eq!(fs::read_to_string(&files[0]).unwrap(), expected);
        assert!(!self.artisan(&["migrate:status"]).contains("Pending"));
        let remove = self.gate(
            "reject_check",
            "moderation_checks",
            "BEFORE INSERT ON moderation_checks",
            "kind <> 'video'",
        );
        self.fail(&[CMD, "stage", "app", "tenant", "rollback-intent", "original"]);
        for table in ["moderation_reviews", "moderation_checks"] {
            assert_eq!(self.count(table), 0);
        }
        self.node.db.fixture_schema(&remove);
        let first = {
            let _server = self.serve();
            let post = |intent: &str, version: &str, status| {
                self.post(
                    &[
                        ("X-Fixture-Review-Intent", intent),
                        ("X-Fixture-Version", version),
                    ],
                    &[status],
                )
            };
            let results = concurrent(|_| post("stable-intent", "original", 200));
            assert!(results.iter().all(|v| v == &results[0]));
            assert_eq!(
                post("stable-intent", "different", 409),
                json!({"error":"ReviewConflict"})
            );
            assert_ne!(id(&post("rollback-intent", "new", 200)), id(&results[0]));
            results.into_iter().next().unwrap()
        };
        assert_eq!(first["content_id"], "影片/1");
        assert_eq!(first["object_version"], "original");
        assert_eq!(first["version"], 1);
        assert_eq!(
            first["deadline_at"].as_i64().unwrap() - first["created_at"].as_i64().unwrap(),
            300
        );
        assert_eq!(first["profile"]["name"], "sightengine-videos");
        assert_eq!(first["profile"]["credential"]["revision"], "r1");
        assert_eq!(
            self.json(&[CMD, "stage", "app", "tenant", "stable-intent", "original"]),
            first
        );
        for (app, tenant) in [("App", "tenant"), ("app", "Tenant")] {
            assert_eq!(
                self.json(&[CMD, "find", app, tenant, id(&first)]),
                Value::Null
            );
        }
        let other = self.json(&[CMD, "stage", "app", "Tenant", "stable-intent", "different"]);
        assert_ne!(id(&other), id(&first));
        assert_ne!(
            other["check_id"].as_str().unwrap(),
            first["check_id"].as_str().unwrap()
        );
        assert_eq!(
            self.json(&[CMD, "queue", "app", "tenant", id(&first)]),
            json!({"queued":true})
        );
        self.queue(id(&first));
        for op in ["config:clear", "config:cache"] {
            self.cli(&[op], false, true);
        }
        assert_eq!(self.worker(), first);
        for table in ["jobs", "failed_jobs"] {
            assert_eq!(self.count(table), 0);
        }
        assert_eq!(
            self.count("moderation_reviews WHERE state = 'Pending' AND version = 1"),
            3
        );
        assert_eq!(
            self.count("moderation_checks WHERE kind = 'video' AND submission = 'Ready'"),
            3
        );
        self.fail(&[
            "migrate:reset",
            "--force",
            &format!("--path={MIGRATIONS}/2026_11_26_000002_create_moderation_checks_table.rs"),
        ]);
        for table in ["moderation_reviews", "moderation_checks"] {
            assert_eq!(self.count(table), 3);
        }
    }
}
fn exercise(driver: &'static str, group: bool) {
    let binary = binary();
    let scratch = Scratch::new("moderation-reviews");
    let db = db::Database::new(driver, scratch.path());
    let node = Node::new(&binary, &db, scratch.path().join("app"));
    let reviews = Reviews { node, group };
    reviews.artisan(&["migrate", "--force"]);
    if group {
        reviews.groups()
    } else {
        reviews.storage()
    }
}
#[test]
fn sqlite() {
    exercise("sqlite", false)
}
#[test]
fn mysql() {
    db::isolated("reviews::mysql", "mysql", || exercise("mysql", false))
}
#[test]
fn postgres() {
    db::isolated("reviews::postgres", "postgres", || exercise("pgsql", false))
}
