//! 用 ffprobe 读取实际音轨和时长。私有存储只公开带版本、短时签名的下载。
use super::*;
use std::{cell::Cell, sync::mpsc, thread};
mod segments;
const PRIVATE: &str = "fixture-only-transcribed-private-match";
const PRIMARY: &str = "sightengine-speech";
const VISUAL: &str = "sightengine-speech-visual";
struct Clip {
    bytes: Vec<u8>,
    version: String,
    ms: u64,
    tracks: u64,
}
fn ffmpeg(path: &Path, args: &[&str], seconds: u64) {
    assert!(
        run(
            Command::new("ffmpeg")
                .args(["-nostdin", "-hide_banner", "-loglevel", "error"])
                .args(args)
                .arg(path),
            seconds
        )
        .success()
    );
}
fn upload(bucket: &Bucket, path: &Path) -> Clip {
    let out = path.with_extension("json");
    assert!(
        run(
            Command::new("ffprobe")
                .args([
                    "-v",
                    "error",
                    "-select_streams",
                    "a",
                    "-show_entries",
                    "stream=index:format=duration",
                    "-of",
                    "json"
                ])
                .arg(path)
                .stdout(fs::File::create_new(&out).unwrap()),
            10
        )
        .success()
    );
    let probe: Value = serde_json::from_slice(&fs::read(out).unwrap()).unwrap();
    let ms = (probe["format"]["duration"]
        .as_str()
        .unwrap()
        .parse::<f64>()
        .unwrap()
        * 1000.)
        .round() as u64;
    let tracks = probe["streams"].as_array().unwrap().len() as u64;
    let bytes = fs::read(path).unwrap();
    bucket.put(VIDEO, &bytes);
    let xml = bucket.request("?versions=", None, true, 200);
    let versions: Versions = quick_xml::de::from_reader(&xml[..]).unwrap();
    let ids: Vec<_> = versions
        .items
        .into_iter()
        .filter(|v| v.key == VIDEO[1..] && v.is_latest)
        .map(|v| v.version_id)
        .collect();
    let [version]: [String; 1] = ids.try_into().unwrap();
    assert!(!version.is_empty() && version != "null");
    Clip {
        bytes,
        version,
        ms,
        tracks,
    }
}
fn short(root: &Path, bucket: &Bucket) -> [Clip; 3] {
    let [audio, silent] = clips(root, ["purple", "white"]);
    let original = root.join("original.mp4");
    let mute = root.join("silent.mp4");
    let multi = root.join("multi.mp4");
    fs::write(&original, audio).unwrap();
    fs::write(&mute, silent).unwrap();
    ffmpeg(
        &multi,
        &[
            "-i",
            original.to_str().unwrap(),
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=660:duration=2",
            "-map",
            "0:v",
            "-map",
            "0:a",
            "-map",
            "1:a",
            "-c:v",
            "copy",
            "-c:a",
            "aac",
        ],
        10,
    );
    let result = [original, mute, multi].map(|p| upload(bucket, &p));
    assert_eq!(result.each_ref().map(|c| c.tracks), [1, 0, 2]);
    assert!((980..60_000).contains(&result[0].ms) && (1..60_000).contains(&result[1].ms));
    result
}
fn reply(index: usize, mode: &str) -> Reply {
    let data = match mode {
        "missing-track" => json!({}),
        "clean" => json!({"audio":{"detected_categories":[],"detections":{}}}),
        "findings" | "bad-time" | "duplicate" => {
            let mut found = vec!["insult", "phone_number"];
            if mode == "duplicate" {
                found.push("insult");
            }
            let end = if mode == "bad-time" { 9000 } else { 980 };
            json!({"audio":{"detected_categories":found,"detections":{
              "insult":{"severity":"high","details":[{"severity":"high","start_ms":150,"end_ms":400,"match":PRIVATE}]},
              "phone_number":{"details":[{"start_ms":650,"end_ms":end,"match":PRIVATE,"country":"us"}]}
            }}})
        }
        _ => panic!("未知响应类型"),
    };
    Reply::json(
        json!({"status":"success","request":{"id":format!("req_speech_{index}")},"media":{"id":format!("med_speech{index}"),"uri":PRIVATE},"data":data}),
    )
}
struct Speech<'a> {
    app: App<'a>,
    supplier: Fixture,
    files: &'a [Clip; 3],
    calls: Cell<usize>,
}
impl Speech<'_> {
    fn verify(&self, i: usize, req: &Request) {
        assert_eq!(req.method, "POST");
        assert_eq!(req.uri, "/1.0/video/check-sync.json");
        let mut fields = text_form(req, "api_user", "local-sightengine-account");
        let url = fields.remove("stream_url").unwrap();
        assert_eq!(
            fields,
            Form::from([
                ("api_secret".into(), SECRET.into()),
                ("models".into(), "audio-moderation".into()),
                ("audio_categories".into(), "insult,phone_number".into())
            ])
        );
        let clip = &self.files[i];
        // 同一对象的相邻版本必须返回各自的原始字节。
        let next = &self.files[(i + 1) % self.files.len()];
        let media = Media {
            bucket: self.app.bucket,
            key: VIDEO,
            ca: None,
            verified: Cell::new(false),
            versions: [clip.version.clone(), next.version.clone()],
            files: [&clip.bytes, &next.bytes],
        };
        media.check_download(&url, &clip.version);
    }
    fn send(&self, i: usize, mode: &str, worker: bool, review: &Value) -> Value {
        let index = self.calls.get() + 1;
        let (result, requests) = self.supplier.exchange(&[reply(index, mode)], || {
            if worker {
                self.app.worker("submit", review, "tenant")
            } else {
                self.app.post("Submit", review, 200)
            }
        });
        self.verify(i, &requests[0]);
        self.calls.set(index);
        result
    }
    fn command(&self, action: &str, review: &Value) -> Value {
        self.app.command(action, "app", "tenant", review)
    }
    fn count(&self, n: usize) {
        assert_eq!(self.calls.get(), n);
        assert_eq!(
            fs::read_to_string(self.app.root.join("request-events.txt"))
                .unwrap()
                .lines()
                .collect::<Vec<_>>(),
            vec!["POST"; n]
        );
    }
    fn stage(
        &self,
        intent: &str,
        i: usize,
        ms: Option<u64>,
        tracks: Option<u64>,
        profile: &str,
        ok: bool,
    ) -> Value {
        let mut cmd = self.app.cmd();
        cmd.env("MODERATION_FIXTURE_DURABLE_VIDEO_PROFILE", profile);
        if let Some(ms) = ms {
            cmd.env("MODERATION_FIXTURE_VIDEO_DURATION_MS", ms.to_string());
        }
        if let Some(n) = tracks {
            cmd.env("MODERATION_FIXTURE_VIDEO_AUDIO_TRACK_COUNT", n.to_string());
        }
        let text = self.app.run(
            &mut cmd,
            &[
                CMD,
                "stage",
                "app",
                "tenant",
                intent,
                &self.files[i].version,
            ],
            ok,
        );
        if ok {
            serde_json::from_str(&text).unwrap()
        } else {
            Value::Null
        }
    }

    fn cancel_in_flight(&self, late: &Value) {
        let index = self.calls.get() + 1;
        let (tx, rx) = mpsc::sync_channel(0);
        let app = &self.app;
        let (cancelled, reqs) = self.supplier.respond(
            1,
            |_, _| {
                let (release, wait) = mpsc::sync_channel(0);
                tx.send(release).unwrap();
                wait.recv_timeout(Duration::from_secs(12)).unwrap();
                reply(index, "clean")
            },
            || {
                thread::scope(|s| {
                    let handle = s.spawn(|| app.post("Submit", late, 200));
                    let release = rx.recv_timeout(Duration::from_secs(8)).unwrap();
                    let result = self.command("cancel", late);
                    assert_eq!(result["state"], "Cancelled");
                    assert_eq!(result["provider_cancellation"], "task_unknown");
                    release.send(()).unwrap();
                    assert_eq!(handle.join().unwrap(), result);
                    result
                })
            },
        );
        self.verify(0, &reqs[0]);
        self.calls.set(index);
        null(&cancelled, "decision");
        null(&cancelled, "assessment");
    }
    fn short(&self) {
        let [audio, mute, multi] = self.files;
        let ms = Some(audio.ms);
        let one = Some(1);
        let stage = |name: &str| self.stage(name, 0, ms, one, PRIMARY, true);
        let post = |r: &Value| self.app.post("Submit", r, 200);
        let db = &self.app.db;
        self.supplier.exchange(&[], || {
            for (intent, duration) in [("missing-duration", None), ("at-limit", Some(60_000))] {
                let failed = post(&self.stage(intent, 0, duration, one, PRIMARY, true));
                assert_eq!(failed["state"], "Failed");
                assert_eq!(
                    failed["submission"],
                    json!({"state":"Failed","reason":"input"})
                );
                null(&failed, "decision");
            }
            self.stage("zero-duration", 0, Some(0), one, PRIMARY, false);
        });
        let clean = stage("short-clean");
        assert_eq!(stage("short-clean"), clean);
        self.stage("short-clean", 0, Some(audio.ms + 1), one, PRIMARY, false);
        assert_eq!(
            self.app.single(&format!(
                "SELECT video_duration_ms FROM moderation_reviews WHERE id = '{}'",
                id(&clean)
            )),
            audio.ms.to_string()
        );
        let inspected = self.send(0, "clean", false, &clean);
        assert_eq!(inspected["state"], "Succeeded");
        assert_eq!(inspected["decision"], "allow");
        assert_eq!(inspected["query_attempts"], 0);
        null(&inspected, "next_query_at");
        assert_eq!(
            inspected["assessment"]["coverage"],
            json!({"Speech":"Complete","Visual":"Unavailable","Ocr":"Unavailable"})
        );
        self.supplier.exchange(&[], || {
            for action in ["find", "query"] {
                assert_eq!(self.command(action, &clean), inspected);
            }
            assert_eq!(post(&clean), inspected);
        });
        let flagged = self.send(0, "findings", true, &stage("short-findings"));
        assert_eq!(flagged["state"], "Succeeded");
        assert_eq!(flagged["decision"], "review");
        labels(&flagged);
        assert_eq!(flagged["assessment"]["labels"][0]["modality"], "Speech");
        incomplete(
            &self.send(
                1,
                "missing-track",
                true,
                &self.stage("silent-video", 1, Some(mute.ms), Some(0), PRIMARY, true),
            ),
            "Unavailable",
        );
        for mode in ["duplicate", "bad-time"] {
            let v = self.send(0, mode, false, &stage(&format!("short-{mode}")));
            assert_eq!(v["state"], "Running");
            assert_eq!(v["submission"], json!({"state":"Unknown"}));
            null(&v, "decision");
            null(&v, "assessment");
        }
        incomplete(
            &self.send(
                0,
                "clean",
                true,
                &self.stage("short-also-visual", 0, ms, one, VISUAL, true),
            ),
            "Complete",
        );
        let group: Value = serde_json::from_str(
            &self.app.cli(
                self.app
                    .cmd()
                    .env("MODERATION_FIXTURE_VIDEO_DURATION_MS", audio.ms.to_string())
                    .env("MODERATION_FIXTURE_VIDEO_AUDIO_TRACK_COUNT", "1"),
                &[
                    CMD,
                    "stage-group",
                    "app",
                    "tenant",
                    "with-speech",
                    &audio.version,
                    &format!("group-visual,{PRIMARY}"),
                ],
            ),
        )
        .unwrap();
        let checks = group["checks"].as_array().unwrap();
        assert_eq!(checks.len(), 2);
        assert_eq!(
            self.send(0, "clean", true, &checks[1])["state"],
            "Succeeded"
        );
        null(&self.command("find-group", &group), "decision");
        self.supplier.exchange(&[], || {
            assert_eq!(
                self.app.worker("submit", &checks[0], "tenant")["state"],
                "Running"
            );
            self.app.due(&checks[0]);
            assert_eq!(
                self.app.worker("query", &checks[0], "tenant")["state"],
                "Succeeded"
            );
            assert_eq!(self.command("find-group", &group)["decision"], "allow");
        });
        self.cancel_in_flight(&stage("short-late"));
        self.count(8);
        assert_eq!(
            self.app
                .single("SELECT COUNT(*) FROM moderation_remote_leases"),
            "3"
        );
        assert!(
            !db.column("SELECT assessment FROM moderation_checks WHERE assessment IS NOT NULL")
                .join("\n")
                .contains(PRIVATE)
        );
        for table in ["jobs", "failed_jobs"] {
            assert_eq!(
                self.app.single(&format!("SELECT COUNT(*) FROM {table}")),
                "0"
            );
        }
        let multiple = self.stage(
            "short-two-tracks",
            2,
            Some(multi.ms),
            Some(2),
            PRIMARY,
            true,
        );
        self.stage("short-two-tracks", 2, Some(multi.ms), one, PRIMARY, false);
        assert_eq!(
            self.app.single(&format!(
                "SELECT video_audio_track_count FROM moderation_reviews WHERE id = '{}'",
                id(&multiple)
            )),
            "2"
        );
        incomplete(&self.send(2, "clean", false, &multiple), "Partial");
        incomplete(
            &self.send(
                0,
                "clean",
                true,
                &self.stage("short-unknown-tracks", 0, ms, None, PRIMARY, true),
            ),
            "Partial",
        );
        let partial = self.send(
            2,
            "findings",
            true,
            &self.stage(
                "short-two-tracks-findings",
                2,
                Some(multi.ms),
                Some(2),
                PRIMARY,
                true,
            ),
        );
        null(&partial, "decision");
        assert_eq!(partial["assessment"]["coverage"]["Speech"], "Partial");
        labels(&partial);
        db.fixture_write(&format!(
            "UPDATE moderation_reviews SET video_audio_track_count = NULL WHERE id = '{}'",
            id(&clean)
        ));
        let old = self.command("find", &clean);
        assert_eq!(old["state"], "Succeeded");
        null(&old, "decision");
        assert_eq!(old["assessment"]["coverage"]["Speech"], "Partial");
        self.count(11);
    }
}
fn null(v: &Value, key: &str) {
    assert_eq!(v.get(key), Some(&Value::Null), "{key}");
}
fn labels(v: &Value) {
    let items = v["assessment"]["labels"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    let spans: Value = items
        .iter()
        .map(|i| {
            (
                i["provider"].as_str().unwrap().to_owned(),
                i["span_ms"].clone(),
            )
        })
        .collect::<serde_json::Map<_, _>>()
        .into();
    assert_eq!(
        spans,
        json!({"insult/high":[150,400],"phone_number":[650,980]})
    );
}
fn incomplete(result: &Value, speech: &str) {
    assert_eq!(result["state"], "Failed");
    assert_eq!(result["query_failure"], "incomplete_coverage");
    null(result, "decision");
    assert_eq!(result["assessment"]["coverage"]["Speech"], speech);
}

fn exercise(driver: &'static str, long: bool) {
    objects::isolated(|bucket| {
        let scratch = Scratch::new("speech");
        let root = scratch.path();
        bucket.put("?versioning=",br#"<VersioningConfiguration xmlns="http://s3.amazonaws.com/doc/2006-03-01/"><Status>Enabled</Status></VersioningConfiguration>"#);
        let files = if long {
            segments::clips(root, bucket)
        } else {
            short(root, bucket)
        };
        let versions: std::collections::BTreeSet<_> = files.iter().map(|f| &f.version).collect();
        assert_eq!(versions.len(), 3);
        bucket.request(VIDEO, None, false, 403);
        let supplier = Fixture::new();
        let mut app = App::new(root, driver, bucket, &supplier);
        app.env.extend([
            ("MODERATION_FIXTURE_SPEECH", "1".into()),
            ("MODERATION_FIXTURE_GROUP", "1".into()),
            ("MODERATION_FIXTURE_DURABLE_VIDEO_PROFILE", PRIMARY.into()),
            (
                "MODERATION_EVENT_OBSERVATIONS",
                root.join("request-events.txt").to_str().unwrap().to_owned(),
            ),
        ]);
        app.private.push(PRIVATE);
        app.private_version = Some(&files[0].version);
        if long {
            app.env.extend([
                (
                    "MODERATION_FIXTURE_VIDEO_DURATION_MS",
                    files[0].ms.to_string(),
                ),
                (
                    "MODERATION_FIXTURE_VIDEO_AUDIO_TRACK_COUNT",
                    files[0].tracks.to_string(),
                ),
                (
                    "MODERATION_FIXTURE_SEGMENT_PLAN",
                    segments::timeline(&files).to_string(),
                ),
            ]);
        }
        for args in [
            &["migrate", "--force"][..],
            &["config:cache"],
            &["route:cache"],
        ] {
            app.cli(&mut app.cmd(), args);
        }
        let log = root.join("http.log");
        let out = fs::File::create_new(&log).unwrap();
        let server = http::Server::launch_with_output(
            app.cmd().stderr(out.try_clone().unwrap()),
            out.into(),
        );
        let speech = Speech {
            app,
            supplier,
            files: &files,
            calls: Cell::new(0),
        };
        if long {
            speech.segments();
        } else {
            speech.short();
        }
        drop(server);
        speech.app.safe(&fs::read_to_string(log).unwrap());
        let reviews = "000001_create_moderation_reviews_table";
        let groups = "000008_create_moderation_review_groups_table";
        for file in [if long { groups } else { reviews }, reviews] {
            let base = "vendor/openrust-content-moderation/database/migrations";
            let path = format!("--path={base}/2026_11_26_{file}.rs");
            speech.app.run(
                &mut speech.app.cmd(),
                &["migrate:rollback", "--force", &path],
                false,
            );
        }
    });
}
#[test]
fn sqlite() {
    exercise("sqlite", false);
}
#[test]
fn mysql() {
    db::isolated("media::video::review::speech::mysql", "mysql", || {
        exercise("mysql", false)
    });
}
#[test]
fn postgres() {
    db::isolated("media::video::review::speech::postgres", "postgres", || {
        exercise("pgsql", false)
    });
}
