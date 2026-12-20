//! 环境凭据和只读挂载两种模式，验证定位旧任务时不使用新配置。
use super::*;
const ROTATED: &str = "rotated-sightengine-video-private+/";
const COMMAND: &str = "drivers:moderation-sightengine-video";
fn safe(text: &str) {
    for marker in [SECRET, ROTATED, PRIVATE] {
        assert!(!text.contains(marker));
    }
}
fn response(task: &str, stopped: bool) -> Reply {
    if task == "med_forbidden" {
        return failure(403);
    }
    let status = match task {
        "med_running" if stopped => "stopped",
        "med_running" => "ongoing",
        "med_failed" => "failure",
        "med_other" => "unknown",
        _ => "finished",
    };
    let mut reply = lookup(status);
    let output = &mut reply.body["output"];
    if task != TASK {
        output["media"]["id"] = json!(task);
        output["data"]["frames"] = json!([]);
    }
    match task {
        "med_wrongid" => output["media"]["id"] = json!("med_foreign"),
        "med_invalidprogress" => output["data"]["progress"] = json!(1.2),
        "med_invalidtime" => {
            output["data"]["frames"] = json!([{"info":{"position":-1},"violence":{"prob":0.9}}])
        }
        _ => {}
    }
    reply
}
fn post(address: std::net::SocketAddr, headers: &[(&str, &str)], status: u16) -> Value {
    let res = http::request(
        address,
        "POST",
        "/api/drivers/moderation/sightengine-video",
        "application/json",
        headers.iter().copied(),
        "",
        Duration::from_secs(10),
    )
    .unwrap();
    safe(&res.body);
    assert_eq!(res.status(), status, "{}", res.body);
    serde_json::from_str(&res.body).unwrap()
}
fn query(
    remote: &Remote,
    addr: std::net::SocketAddr,
    task: &str,
    code: u16,
    stopped: bool,
) -> Value {
    remote.call(Action::Lookup(task), response(task, stopped), || {
        post(addr, &[("X-Fixture-Task", task)], code)
    })
}
fn page(remote: &Remote, addr: std::net::SocketAddr) -> Value {
    let [first, last] = &remote.media.versions;
    let send = |v: &str, disk: &str, code| {
        post(
            addr,
            &[("X-Fixture-Version", v), ("X-Fixture-Disk", disk)],
            code,
        )
    };
    let accepted = remote.call(Action::Submit(1), submission("accepted"), || {
        send(last, "s3", 200)
    });
    assert_eq!(accepted, json!({"task":TASK,"cancel":true}));
    remote.quiet(|| {
        for (v, disk) in [(first.as_str(), "local"), ("null", "s3")] {
            assert!(
                send(v, disk, 400)["error"]
                    .as_str()
                    .unwrap()
                    .starts_with("InvalidInput")
            );
        }
    });
    for (mode, status, error) in [
        ("quota", 429, "Throttled"),
        ("lost-id", 502, "SubmissionUnknown"),
    ] {
        let result = remote.call(Action::Submit(0), submission(mode), || {
            send(first, "s3", status)
        });
        assert_eq!(result, json!({"error":error}));
    }
    for (task, state) in [("med_running", "Running"), ("med_failed", "Failed")] {
        assert_eq!(
            query(remote, addr, task, 200, false),
            json!({"status":state})
        );
    }
    assert_eq!(
        query(remote, addr, "med_clean", 200, false)["assessment"].get("decision"),
        Some(&Value::Null)
    );
    let invalid = remote.quiet(|| post(addr, &[("X-Fixture-Task", "invalid-id")], 400));
    assert!(
        invalid["error"]
            .as_str()
            .unwrap()
            .starts_with("InvalidInput")
    );
    assert_eq!(
        query(remote, addr, "med_forbidden", 401, false),
        json!({"error":"Unauthorized"})
    );
    for task in [
        "med_other",
        "med_wrongid",
        "med_invalidprogress",
        "med_invalidtime",
    ] {
        assert_eq!(
            query(remote, addr, task, 502, false),
            json!({"error":"Protocol"})
        );
    }
    let task = "med_running";
    let cancelled = remote.call(
        Action::Cancel(task),
        Reply::json(json!({"status":"success","request":{"id":"se-stop-reference"}})),
        || {
            post(
                addr,
                &[("X-Fixture-Task", task), ("X-Fixture-Cancel", "1")],
                200,
            )
        },
    );
    assert_eq!(cancelled, json!({"cancelled":true}));
    assert_eq!(
        query(remote, addr, task, 200, true),
        json!({"status":"Cancelled"})
    );
    let result = query(remote, addr, TASK, 200, false);
    let outcome = &result["assessment"];
    assert_eq!(outcome["decision"], "Review");
    assert_eq!(
        outcome["coverage"],
        json!({"Visual":"Partial","Speech":"Unavailable","Ocr":"Partial"})
    );
    let labels: BTreeMap<_, _> = outcome["labels"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| (item["provider"].as_str().unwrap(), item))
        .collect();
    assert_eq!(labels["violence/prob"]["span_ms"], json!([1125, 1125]));
    let score = &labels["violence/prob"]["confidence"];
    assert_eq!(score.as_object().unwrap().len(), 2);
    assert_eq!(score["value"].as_f64(), Some(0.96));
    assert_eq!(score["maximum"].as_f64(), Some(1.0));
    assert_eq!(labels["text-content-2.0/email"]["modality"], "Ocr");
    result
}

struct Client<'a> {
    root: &'a Path,
    remote: Remote<'a>,
    db: db::Database,
    addr: std::net::SocketAddr,
    mounted: bool,
}
fn write(path: &Path, key: &str) {
    secret_file(path, json!({"api_user":USER,"api_secret":key}));
}
impl Client<'_> {
    fn cmd(&self, cached: bool) -> Command {
        let mut cmd = base_command(self.root, self.addr);
        self.remote.media.bucket.configure(&mut cmd);
        self.db.configure(&mut cmd);
        cmd.env(
            "MODERATION_EVENT_OBSERVATIONS",
            self.root.join("request-events.txt"),
        )
        .env(
            "MODERATION_FIXTURE_SIGHTENGINE_VIDEO",
            if cached {
                "http://127.0.0.1:1".to_string()
            } else {
                self.remote.supplier.url()
            },
        )
        .envs([
            ("QUEUE_CONNECTION", "database"),
            ("AWS_TEMPORARY_URL", ORIGIN),
            ("MODERATION_FIXTURE_IMAGE_ORIGIN", ORIGIN),
            ("FIXTURE_SIGHTENGINE_USER", USER),
            ("FIXTURE_SIGHTENGINE_SECRET", SECRET),
        ]);
        if self.mounted {
            cmd.env(
                "MODERATION_CREDENTIAL_DIRECTORY",
                self.root.join(if cached {
                    "missing-mount"
                } else {
                    "credentials"
                }),
            )
            .env(
                "FIXTURE_SIGHTENGINE_SECRET",
                "explicit-environment-must-not-be-used",
            );
            if cached {
                cmd.env("MODERATION_FIXTURE_CREDENTIAL_REVISION", "r2");
            }
        }
        cmd
    }
    fn cli(&self, c: &mut Command, args: &[&str], ok: bool) -> String {
        let result = artisan(self.root, c, args, ok, PRIVATE, 25);
        safe(&result);
        safe(&fs::read_to_string(self.root.join("stderr")).unwrap());
        result
    }
    fn invoke(&self, c: &mut Command, args: &[&str]) -> Value {
        serde_json::from_str(&self.cli(c, args, true)).unwrap()
    }
    fn serve<T>(&self, c: &mut Command, name: &str, run: impl FnOnce() -> T) -> T {
        let path = self.root.join(name);
        let out = fs::File::create_new(&path).unwrap();
        let server =
            http::Server::launch_with_output(c.stderr(out.try_clone().unwrap()), out.into());
        let result = run();
        drop(server);
        let text = fs::read_to_string(path).unwrap();
        safe(&text);
        assert!(!text.contains("X-Amz-Signature"));
        result
    }
    fn queue(&self, cmd: &mut Command, action: &str, input: &str) {
        self.remote.quiet(|| {
            assert_eq!(
                self.invoke(cmd, &[COMMAND, action, input]),
                json!({"queued":true})
            )
        });
        let payload = self.db.column("SELECT payload FROM jobs");
        assert_eq!(payload.len(), 1);
        safe(&payload[0]);
        assert!(payload[0].contains(TASK) && !payload[0].contains(&self.remote.supplier.url()));
    }
    fn worker(&self, cmd: &mut Command, expected: &Value) {
        let path = self.root.join("worker-result.json");
        self.remote.call(Action::Query, lookup("finished"), || {
            self.cli(
                cmd.env("MODERATION_FIXTURE_RESULT", &path),
                &["queue:work", "database", "--once"],
                true,
            );
        });
        assert_eq!(
            serde_json::from_slice::<Value>(&fs::read(&path).unwrap()).unwrap(),
            *expected
        );
        fs::remove_file(path).unwrap();
        for table in ["jobs", "failed_jobs"] {
            assert_eq!(
                self.db.column(&format!("SELECT COUNT(*) FROM {table}")),
                ["0"]
            );
        }
    }
    fn records(&self, n: usize) {
        let log = fs::read_to_string(self.root.join("request-events.txt")).unwrap();
        safe(&log);
        assert_eq!(log.lines().filter(|&v| v == "GET").count(), n);
        assert_eq!(log.lines().filter(|&v| v == "DELETE").count(), 1);
    }
    fn exercise(&self) {
        let mount = self.root.join("credentials");
        if self.mounted {
            secret_directory(&mount);
            write(&mount.join("sightengine.r1.json"), SECRET);
            write(&mount.join("sightengine.r2.json"), ROTATED);
        }
        let args = [COMMAND, "submit", &self.remote.media.versions[0]];
        let result = self
            .remote
            .call(Action::Submit(0), submission("accepted"), || {
                self.invoke(&mut self.cmd(false), &args)
            });
        assert_eq!(result, json!({"task":TASK,"cancel":true}));
        self.remote.quiet(|| {
            self.cli(
                self.cmd(false)
                    .env("AWS_TEMPORARY_URL", "https://disallowed.fixture.invalid"),
                &args,
                false,
            );
            for args in [
                &["migrate", "--force"][..],
                &["config:cache"],
                &["route:cache"],
            ] {
                self.cli(&mut self.cmd(false), args, true);
            }
        });
        let config = fs::read_to_string(self.root.join("config.json")).unwrap();
        safe(&config);
        assert_ne!(config.contains("FIXTURE_SIGHTENGINE_SECRET"), self.mounted);
        if self.mounted {
            assert!(config.contains("credential_revision"));
            assert!(
                self.cli(&mut self.cmd(false), &["config:show", "moderation"], true)
                    .contains("sightengine")
            );
        }
        let http = self.serve(&mut self.cmd(true), "http.log", || {
            page(&self.remote, self.addr)
        });
        let mut expected = http.clone();
        for label in expected["assessment"]["labels"].as_array_mut().unwrap() {
            if let Some(score) = label.get_mut("confidence").filter(|v| v.is_object()) {
                for key in ["value", "maximum"] {
                    score[key] = json!(score[key].as_f64().unwrap());
                }
            }
        }
        let query = self.remote.call(Action::Query, lookup("finished"), || {
            self.invoke(&mut self.cmd(true), &[COMMAND, "query", TASK])
        });
        assert_eq!(query, expected);
        self.queue(&mut self.cmd(true), "queue", TASK);
        self.worker(&mut self.cmd(true), &expected);
        self.records(12);
        if self.mounted {
            self.rotate(&mount, &http, &expected);
        }
    }
}

impl Client<'_> {
    fn rotate(&self, mount: &Path, http: &Value, expected: &Value) {
        let original = mount.join("sightengine.r1.json");
        let retired = mount.join("retired");
        let args = [COMMAND, "query", TASK];
        self.remote.quiet(|| {
            fs::rename(&original, &retired).unwrap();
            let rejected = || {
                self.cli(&mut self.cmd(true), &args, false);
            };
            rejected();
            #[cfg(unix)]
            {
                use std::os::unix::fs::{PermissionsExt, symlink};
                symlink(&retired, &original).unwrap();
                rejected();
                fs::remove_file(&original).unwrap();
                assert!(
                    run(Command::new("mkfifo").args(["-m", "600"]).arg(&original), 5).success()
                );
                rejected();
                fs::remove_file(&original).unwrap();
                fs::write(&original, vec![b'x'; 16385]).unwrap();
                fs::set_permissions(&original, fs::Permissions::from_mode(0o400)).unwrap();
                rejected();
                fs::remove_file(&original).unwrap();
                write(&original, SECRET);
                fs::set_permissions(&original, fs::Permissions::from_mode(0o644)).unwrap();
                rejected();
                fs::remove_file(&original).unwrap();
            }
            self.records(12);
            self.cli(&mut self.cmd(false), &["config:clear"], true);
            self.cli(
                self.cmd(false)
                    .env("MODERATION_FIXTURE_CREDENTIAL_REF", "../outside"),
                &args,
                false,
            );
        });
        let rotated = || {
            let mut c = self.cmd(false);
            c.env("MODERATION_FIXTURE_CREDENTIAL_REVISION", "r2");
            c
        };
        self.cli(&mut rotated(), &["config:cache"], true);
        let (result, requests) = self
            .remote
            .supplier
            .exchange(&[lookup("finished")], || self.invoke(&mut rotated(), &args));
        let req = &requests[0];
        assert_eq!(req.method, "GET");
        let (uri, fields) = req.uri.split_once('?').unwrap();
        assert_eq!(uri, "/1.0/video/byid.json");
        assert_eq!(
            form(fields.as_bytes()),
            Form::from([
                ("api_user".into(), USER.into()),
                ("api_secret".into(), ROTATED.into()),
                ("id".into(), TASK.into())
            ])
        );
        assert_eq!(result, *expected);
        fs::rename(retired, &original).unwrap();
        let endpoint = self.remote.supplier.url();
        let pinned = |changed: bool| {
            let mut c = if changed { rotated() } else { self.cmd(false) };
            if changed {
                c.env("MODERATION_FIXTURE_SIGHTENGINE_VIDEO", "http://127.0.0.1:1");
            }
            c.env("MODERATION_FIXTURE_PIN_ENDPOINT", &endpoint);
            c
        };
        self.cli(&mut pinned(false), &["config:clear"], true);
        let profile = self.invoke(&mut pinned(false), &[COMMAND, "pin", "original"]);
        assert_eq!(profile["account"], "original-account");
        assert_eq!(profile["policy_revision"], "policy-1");
        assert_eq!(
            profile["credential"],
            json!({"name":"sightengine","revision":"r1"})
        );
        let mut required = profile["required_modalities"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect::<Vec<_>>();
        required.sort_unstable();
        assert_eq!(required, ["ocr", "speech", "visual"]);
        let mut pinned_query = json!({"profile":profile,"id":TASK});
        let encoded = pinned_query.to_string();
        safe(&encoded);
        assert!(!encoded.contains(&endpoint));
        self.queue(&mut pinned(false), "queue-pinned", &encoded);
        let recache = |change: Option<&str>| {
            let command = || {
                let mut cmd = pinned(true);
                if let Some(value) = change {
                    cmd.env("MODERATION_FIXTURE_PIN_CHANGE", value);
                }
                cmd
            };
            for name in ["config:clear", "config:cache"] {
                self.cli(&mut command(), &[name], true);
            }
            command()
        };
        recache(None);
        self.worker(&mut pinned(true), expected);
        let query = [COMMAND, "query-pinned", &encoded];
        assert_eq!(
            self.remote.call(Action::Query, lookup("finished"), || self
                .invoke(&mut pinned(true), &query)),
            *expected
        );
        self.serve(&mut pinned(true), "pinned.log", || {
            let valid = self.remote.call(Action::Query, lookup("finished"), || {
                post(self.addr, &[("X-Fixture-Pinned-Query", &encoded)], 200)
            });
            assert_eq!(valid, *http);
            pinned_query["profile"]["format"] = json!(2);
            let invalid = self.remote.quiet(|| {
                post(
                    self.addr,
                    &[("X-Fixture-Pinned-Query", &pinned_query.to_string())],
                    502,
                )
            });
            assert_eq!(invalid, json!({"error":"ProfileRevisionChanged"}));
        });
        self.remote.quiet(|| {
            for change in ["account", "policy", "endpoint", "credential", "missing"] {
                self.cli(&mut recache(Some(change)), &query, false);
            }
            recache(None);
            remove_secret(&original);
            self.cli(&mut pinned(true), &query, false);
        });
    }
}
fn exercise(mounted: bool) {
    tls::storage("sightengine-video", |bucket, ca| {
        let tmp = Scratch::new("sightengine-video");
        let root = tmp.path();
        let clips = clips(root, ["purple", "white"]);
        let media = Media::new(bucket, ca, VIDEO, [&clips[0], &clips[1]]);
        let client = Client {
            root,
            remote: Remote {
                media,
                supplier: Fixture::new(),
            },
            db: db::Database::new("sqlite", root),
            addr: TcpListener::bind(("127.0.0.1", 0))
                .unwrap()
                .local_addr()
                .unwrap(),
            mounted,
        };
        client.exercise();
        assert_eq!(client.remote.media.verified.get(), ca.is_some());
    });
}
#[test]
fn environment() {
    exercise(false);
}
#[test]
fn mounted() {
    exercise(true);
}
