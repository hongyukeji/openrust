//! 两家点播协议共享真实视频、私有对象、进程和数据库队列生命周期。
use super::*;
use rusqlite::Connection;
use std::{env, path::Path};
mod aliyun;
mod tencent;

const VIDEO: &str = "/versions/clip.mp4";
fn clips(root: &Path, colors: [&str; 2]) -> [Vec<u8>; 2] {
    let directory = env::var_os("TEST_MODERATION_VIDEO_DIR");
    let files = [true, false].map(|audio| {
        let name = if audio {
            "video-with-audio.mp4"
        } else {
            "video-visual-only.mp4"
        };
        if let Some(dir) = &directory {
            return fs::read(Path::new(dir).join(name)).unwrap();
        }
        let path = root.join(name);
        let color = colors[usize::from(!audio)];
        let mut cmd = Command::new("ffmpeg");
        cmd.args([
            "-nostdin",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            &format!("color={color}:s=64x64:r=8:d=2"),
        ]);
        if audio {
            cmd.args([
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=220:duration=2",
                "-c:a",
                "aac",
                "-shortest",
            ]);
        }
        assert!(run(cmd.args(["-c:v", "mpeg4"]).arg(&path), 10).success());
        let probe = root.join("probe.json");
        assert!(
            run(
                Command::new("ffprobe")
                    .args([
                        "-v",
                        "error",
                        "-show_entries",
                        "stream=codec_type",
                        "-of",
                        "json"
                    ])
                    .arg(&path)
                    .stdout(fs::File::create(&probe).unwrap()),
                10
            )
            .success()
        );
        let data: Value = serde_json::from_slice(&fs::read(probe).unwrap()).unwrap();
        let mut streams = data["streams"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["codec_type"].as_str().unwrap())
            .collect::<Vec<_>>();
        streams.sort_unstable();
        assert_eq!(
            streams,
            if audio {
                vec!["audio", "video"]
            } else {
                vec!["video"]
            }
        );
        fs::read(path).unwrap()
    });
    assert!(files.iter().all(|f| !f.is_empty()));
    assert_ne!(files[0], files[1]);
    files
}

struct Provider {
    name: &'static str,
    task: &'static str,
    private: &'static str,
    credentials: Credentials,
    colors: [&'static str; 2],
    invalid: &'static [(&'static str, &'static str)],
    override_after_cache: (&'static str, &'static str),
    submit: fn(&Request, &str) -> (String, Option<String>, Reply),
    query: fn(&str, &str, bool) -> Reply,
    check: fn(&Request, &str, bool),
}
struct Video<'a> {
    api: &'a Provider,
    storage: Media<'a>,
    service: Fixture,
    app: Option<http::Server>,
    refs: std::collections::BTreeSet<String>,
    submissions: Vec<usize>,
}
impl Video<'_> {
    fn post(&self, headers: &[(&str, &str)], status: u16) -> Value {
        let value = http::request(
            self.app.as_ref().unwrap().address,
            "POST",
            &format!("/api/drivers/moderation/{}", self.api.name),
            "application/json",
            headers.iter().copied(),
            "",
            Duration::from_secs(10),
        )
        .unwrap();
        assert_eq!(value.status(), status, "{}", value.body);
        assert!(!value.body.contains(self.api.private));
        serde_json::from_str(&value.body).unwrap()
    }
    fn submit(
        &mut self,
        index: usize,
        mode: &str,
        status: u16,
        cli: Option<&mut dyn FnMut() -> Value>,
    ) -> Value {
        let version = &self.storage.versions[index];
        let submit = self.api.submit;
        let receipt = std::sync::OnceLock::new();
        let (output, _) = self.service.respond(
            1,
            |_, req| {
                let (url, id, reply) = submit(req, mode);
                assert!(receipt.set((url, id)).is_ok());
                reply
            },
            || match cli {
                Some(run) => run(),
                None => self.post(
                    &[("X-Fixture-Version", version), ("X-Fixture-Disk", "s3")],
                    status,
                ),
            },
        );
        let (url, reference) = receipt.into_inner().unwrap();
        self.storage.check_download(&url, version);
        if let Some(id) = reference {
            assert!(self.refs.insert(id));
        }
        self.submissions.push(index);
        output
    }
    fn exchange(&self, task: &str, cancel: bool, invoke: impl FnOnce() -> Value) -> Value {
        let reply = (self.api.query)(task, &self.service.url(), cancel);
        let (result, requests) = self.service.exchange(&[reply], invoke);
        (self.api.check)(&requests[0], task, cancel);
        result
    }
    fn query(&self, task: &str, status: u16) -> Value {
        self.exchange(task, false, || {
            self.post(&[("X-Fixture-Task", task)], status)
        })
    }
    fn invalid(&self) {
        self.service.exchange(&[], || {
            for (version, disk) in [(self.storage.versions[0].as_str(), "local"), ("null", "s3")] {
                let value = self.post(
                    &[("X-Fixture-Version", version), ("X-Fixture-Disk", disk)],
                    400,
                );
                assert!(value["error"].as_str().unwrap().starts_with("InvalidInput"));
            }
        });
    }
    fn cases(&self, states: &[(&str, &str)], errors: &[(&str, u16, &str)]) {
        for &(task, state) in states {
            assert_eq!(self.query(task, 200), json!({"status":state}));
        }
        for &(task, status, error) in errors {
            assert_eq!(self.query(task, status), json!({"error":error}));
        }
    }
}
impl Provider {
    fn exercise(&self, test: impl FnOnce(&mut Video<'_>)) {
        tls::storage(self.name, |bucket, ca| {
            let tmp = Scratch::new(self.name);
            let root = tmp.path();
            let files = clips(root, self.colors);
            let storage = Media::new(bucket, ca, VIDEO, [&files[0], &files[1]]);
            let db = root.join("queue.sqlite");
            fs::File::create_new(&db).unwrap();
            let addr = TcpListener::bind(("127.0.0.1", 0))
                .unwrap()
                .local_addr()
                .unwrap();
            let service = Fixture::new();
            let endpoint = service.url();
            let configure = |cached: bool| {
                let mut c = base_command(root, addr);
                bucket.configure(&mut c);
                c.env_remove("DB_URL")
                    .env("DB_CONNECTION", "sqlite")
                    .env("DB_DATABASE", &db)
                    .env("QUEUE_CONNECTION", "database")
                    .env("AWS_TEMPORARY_URL", ORIGIN)
                    .env("MODERATION_FIXTURE_IMAGE_ORIGIN", ORIGIN)
                    .env(
                        format!(
                            "MODERATION_FIXTURE_{}",
                            self.name.replace('-', "_").to_ascii_uppercase()
                        ),
                        &endpoint,
                    )
                    .envs(self.credentials);
                if cached {
                    c.env(self.override_after_cache.0, self.override_after_cache.1);
                }
                c
            };
            let cli = |cmd: &mut Command, args: &[&str], ok: bool| {
                artisan(root, cmd, args, ok, self.private, 25)
            };
            let name = format!("drivers:moderation-{}", self.name);
            let first = storage.versions[0].clone();
            let tencent = self.name == "tencent-video";
            let mut video = Video {
                api: self,
                storage,
                service,
                app: None,
                refs: Default::default(),
                submissions: vec![],
            };
            let result = video.submit(
                0,
                "accepted",
                200,
                Some(&mut || {
                    serde_json::from_str(&cli(
                        &mut configure(false),
                        &[&name, "submit", &first],
                        true,
                    ))
                    .unwrap()
                }),
            );
            let accepted = json!({"task":self.task,"cancel":tencent});
            assert_eq!(result, accepted);
            video.service.exchange(&[], || {
                for &(key, value) in self.invalid {
                    cli(
                        configure(false).env(key, value),
                        &[&name, "submit", &first],
                        false,
                    );
                }
                let version = &video.storage.versions[usize::from(tencent)];
                cli(
                    configure(false).env("AWS_TEMPORARY_URL", "https://wrong.fixture.invalid"),
                    &[&name, "submit", version],
                    false,
                );
                for args in [
                    &["migrate", "--force"][..],
                    &["config:cache"],
                    &["route:cache"],
                ] {
                    cli(&mut configure(false), args, true);
                }
            });
            let serialized = fs::read_to_string(root.join("config.json")).unwrap();
            assert!(serialized.contains(self.credentials[1].0));
            for (_, v) in self.credentials {
                assert!(!serialized.contains(v));
            }
            let log = root.join("http.log");
            let output = fs::File::create_new(&log).unwrap();
            video.app = Some(http::Server::launch_with_output(
                configure(true).stderr(output.try_clone().unwrap()),
                output.into(),
            ));
            assert_eq!(
                video.submit(1, if tencent { "accepted" } else { "nearline" }, 200, None),
                accepted
            );
            video.invalid();
            test(&mut video);
            let complete = video.query(self.task, 200);
            let assessment = &complete["assessment"];
            assert_eq!(assessment["decision"], "Block");
            assert_eq!(
                assessment["coverage"],
                json!({"Visual":"Partial","Speech":"Partial","Ocr":"Partial"})
            );
            let evidence = assessment["labels"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| (v["provider"].as_str().unwrap(), v))
                .collect::<BTreeMap<_, _>>();
            if tencent {
                tencent::evidence(&evidence);
            } else {
                aliyun::evidence(&evidence);
            }
            drop(video.app.take());
            let trace = fs::read_to_string(log).unwrap();
            for value in [self.private, "X-Amz-Signature", "manual-work-remains"]
                .into_iter()
                .chain(self.credentials.iter().map(|v| v.1))
            {
                assert!(!trace.contains(value));
            }
            // HTTP 省略整数分值的小数点，独立进程直接序列化浮点置信度。只转换期望中的分值，整份响应仍需相等。
            let mut expected = complete.clone();
            for label in expected["assessment"]["labels"].as_array_mut().unwrap() {
                if let Some(score) = label.get_mut("confidence") {
                    for key in ["value", "maximum"] {
                        score[key] = json!(score[key].as_f64().unwrap());
                    }
                }
            }
            let invoke = |action: &str, task: &str| {
                serde_json::from_str::<Value>(&cli(
                    &mut configure(true),
                    &[&name, action, task],
                    true,
                ))
                .unwrap()
            };
            assert_eq!(
                video.exchange(self.task, false, || invoke("query", self.task)),
                expected
            );
            if tencent {
                assert_eq!(
                    video.exchange("pending", true, || invoke("cancel", "pending")),
                    json!({"cancelled":true})
                );
            }
            video.service.exchange(&[], || {
                assert_eq!(invoke("queue", self.task), json!({"queued":true}))
            });
            let conn = Connection::open(&db).unwrap();
            let mut query = conn.prepare("SELECT payload FROM jobs").unwrap();
            let rows = query
                .query_map([], |row| row.get::<_, String>(0))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            assert_eq!(rows.len(), 1);
            assert!(
                rows[0].contains(self.task)
                    && !rows[0].contains(&VIDEO[1..])
                    && !rows[0].contains(self.credentials[1].1)
            );
            let file = root.join("worker-response.json");
            assert_eq!(
                video.exchange(self.task, false, || {
                    cli(
                        configure(true).env("MODERATION_FIXTURE_RESULT", &file),
                        &["queue:work", "database", "--once"],
                        true,
                    );
                    serde_json::from_slice(&fs::read(&file).unwrap()).unwrap()
                }),
                expected
            );
            for table in ["jobs", "failed_jobs"] {
                assert_eq!(
                    conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| row
                        .get::<_, i64>(0))
                        .unwrap(),
                    0
                );
            }
            assert_eq!(
                video.submissions,
                if tencent {
                    [0, 1, 1, 1, 1]
                } else {
                    [0, 1, 0, 0, 0]
                }
            );
            assert_eq!(video.storage.verified.get(), ca.is_some());
        });
    }
}
mod review;
