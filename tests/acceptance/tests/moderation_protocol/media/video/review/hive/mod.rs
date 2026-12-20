//! 真实应用校验 V2 异步点播提交、V1 分页和 Worker 持久化的多模态证据。
use super::*;
mod protocol;
use protocol::{CALLBACK, Hive, Model, OCR, PRIVATE, SPEECH, TASK, TOKEN};
const COMMAND: &str = "drivers:moderation-hive-video";
const ENDPOINT: &str = "MODERATION_FIXTURE_HIVE_VIDEO";
const CALLBACK_KEY: &str = "MODERATION_FIXTURE_HIVE_CALLBACK";

fn application<'a>(driver: &'static str, root: &'a Path, hive: &Hive<'a>) -> App<'a> {
    let mut app = App::new(root, driver, hive.media.bucket, &hive.supplier);
    app.private
        .extend([TOKEN, OCR, SPEECH, PRIVATE, "X-Amz-Signature"]);
    for (name, token) in [
        ("hive-video", TOKEN),
        ("hive-video-ocr", OCR),
        ("hive-video-speech", SPEECH),
    ] {
        secret_file(
            &root.join(format!("credentials/{name}.r1.json")),
            json!({"video_token":token}),
        );
    }
    app.env.extend([
        (ENDPOINT, hive.supplier.url()),
        (CALLBACK_KEY, hive.callback.clone()),
        (
            "MODERATION_FIXTURE_DURABLE_VIDEO_PROFILE",
            "hive-videos".into(),
        ),
    ]);
    app
}
fn post(app: &App<'_>, code: u16, version: &str, disk: &str, task: Option<&str>) -> Value {
    let mut headers = vec![("X-Fixture-Version", version), ("X-Fixture-Disk", disk)];
    if let Some(id) = task {
        headers.push(("X-Fixture-Task", id));
    }
    let r = http::request(
        app.addr,
        "POST",
        "/api/drivers/moderation/hive-video",
        "application/json",
        headers,
        "",
        Duration::from_secs(15),
    )
    .unwrap();
    app.safe(&r.body);
    assert_eq!(r.status(), code, "{}", r.body);
    serde_json::from_str(&r.body).unwrap()
}
fn ready() -> Value {
    json!({"task":TASK,"cancel":false})
}
fn run_json(app: &App<'_>, args: &[&str]) -> Value {
    serde_json::from_str(&app.cli(&mut app.cmd(), args)).unwrap()
}
fn serve(app: &App<'_>, name: &str, check: impl FnOnce()) {
    let path = app.root.join(format!("{name}.log"));
    let out = fs::File::create_new(&path).unwrap();
    let process =
        http::Server::launch_with_output(app.cmd().stderr(out.try_clone().unwrap()), out.into());
    check();
    drop(process);
    app.safe(&fs::read_to_string(path).unwrap());
}
fn recache(app: &App<'_>) {
    for op in ["config:clear", "config:cache"] {
        app.cli(&mut app.cmd(), &[op]);
    }
    app.safe(&fs::read_to_string(app.root.join("config.json")).unwrap());
}
fn submit_cli(app: &App<'_>, hive: &Hive<'_>) {
    let first = &hive.media.versions[0];
    assert_eq!(
        hive.submit(0, "accepted", || run_json(app, &[COMMAND, "submit", first])),
        ready()
    );
}
fn initial(app: &mut App<'_>, hive: &Hive<'_>) -> Value {
    let [first, last] = &hive.media.versions;
    submit_cli(app, hive);
    for bad in [
        "http://unsafe.fixture.invalid/hive",
        &format!("{CALLBACK}?secret=x"),
    ] {
        hive.quiet(|| {
            app.run(
                app.cmd().env(CALLBACK_KEY, bad),
                &[COMMAND, "submit", first],
                false,
            )
        });
    }
    app.cli(&mut app.cmd(), &["migrate", "--force"]);
    app.cli(&mut app.cmd(), &["config:cache"]);
    app.cli(&mut app.cmd(), &["route:cache"]);
    app.safe(&fs::read_to_string(app.root.join("config.json")).unwrap());
    app.env.insert(ENDPOINT, "http://127.0.0.1:1".into());
    serve(app, "cached", || {
        assert_eq!(
            hive.submit(1, "accepted", || post(app, 200, last, "s3", None)),
            ready()
        );
        hive.quiet(|| {
            for (version, disk) in [("null", "s3"), (first.as_str(), "local")] {
                assert!(
                    post(app, 400, version, disk, None)["error"]
                        .as_str()
                        .unwrap()
                        .starts_with("InvalidInput")
                );
            }
            assert_eq!(
                post(app, 502, first, "s3", Some(TASK)),
                json!({"error":"Unsupported(QueryVideo)"})
            );
        });
        for (mode, code, error) in [
            ("wrong-project", 502, "SubmissionUnknown"),
            ("wrong-callback", 502, "SubmissionUnknown"),
            ("missing-id", 502, "SubmissionUnknown"),
            ("nil-id", 502, "SubmissionUnknown"),
            ("auth", 401, "Unauthorized"),
            ("rate", 429, "Throttled"),
            ("server", 502, "SubmissionUnknown"),
            ("malformed", 502, "SubmissionUnknown"),
            ("timeout", 502, "SubmissionUnknown"),
        ] {
            assert_eq!(
                hive.submit(0, mode, || post(app, code, first, "s3", None)),
                json!({"error":error}),
                "{mode}"
            );
        }
    });
    let review = run_json(
        app,
        &[CMD, "stage", "app", "tenant", "hive-video-intent", first],
    );
    let submitted = hive.submit(0, "accepted", || app.worker("submit", &review, "tenant"));
    assert_eq!(
        submitted["submission"],
        json!({"state":"Submitted","task":TASK})
    );
    assert_eq!(submitted["profile"]["name"], "hive-videos");
    assert_eq!(submitted["object_version"], first.as_str());
    assert_eq!(submitted["state"], "Running");
    assert_eq!(submitted["decision"], Value::Null);
    app.env.insert(ENDPOINT, hive.supplier.url());
    submitted
}
fn query_http(app: &App<'_>, hive: &Hive<'_>, mode: &str, status: u16) -> Value {
    hive.query(mode, || {
        post(app, status, &hive.media.versions[0], "s3", Some(TASK))
    })
}
fn summary(app: &App<'_>, hive: &Hive<'_>) -> Value {
    assert_eq!(hive.pages.get(), 0);
    let mut checked = Value::Null;
    serve(app, "summary", || {
        let invalid = hive.quiet(|| {
            post(
                app,
                400,
                &hive.media.versions[0],
                "s3",
                Some("invalid-summary-id"),
            )
        });
        assert!(
            invalid["error"]
                .as_str()
                .unwrap()
                .starts_with("InvalidInput")
        );
        for mode in ["pending", "accepted"] {
            assert_eq!(
                query_http(app, hive, mode, 200),
                json!({"status":"Running"})
            );
        }
        checked = query_http(app, hive, "paged", 200);
        normalize_scores(&mut checked);
        assert_eq!(checked["status"], "Succeeded");
        let a = &checked["assessment"];
        assert_eq!(a["decision"], "Review");
        assert_eq!(
            a["coverage"],
            json!({"Ocr":"Unavailable","Speech":"Unavailable","Visual":"Partial"})
        );
        let [label] = a["labels"].as_array().unwrap().as_slice() else {
            panic!("应只有一个命中")
        };
        assert_eq!(label["span_ms"], json!([64500, 64500]));
        assert_eq!(label["confidence"], json!({"value":0.97,"maximum":1.0}));
        assert_eq!(hive.pages.get(), 4);
        assert_eq!(
            query_http(app, hive, "pending-later", 502),
            json!({"error":"Protocol"})
        );
        assert_eq!(
            query_http(app, hive, "capped", 200)["assessment"]["decision"],
            Value::Null
        );
        assert_eq!(
            query_http(app, hive, "empty", 200)["assessment"]["coverage"]["Visual"],
            "Unavailable"
        );
        assert_eq!(
            query_http(app, hive, "cached", 200)["assessment"]["labels"][0]["span_ms"],
            json!([2250, 2250])
        );
        for mode in [
            "wrong-task",
            "wrong-project",
            "wrong-model",
            "wrong-input",
            "bad-time",
            "bad-score",
            "too-many",
            "duplicate-class",
        ] {
            assert_eq!(
                query_http(app, hive, mode, 502),
                json!({"error":"Protocol"}),
                "{mode}"
            );
        }
        assert_eq!(
            query_http(app, hive, "rate", 429),
            json!({"error":"Throttled"})
        );
    });
    assert_eq!(
        hive.query("paged", || run_json(app, &[COMMAND, "query", TASK])),
        checked
    );
    checked
}
fn queued(app: &App<'_>, hive: &Hive<'_>, intent: &str, mode: &str) -> Value {
    let review = run_json(
        app,
        &[
            CMD,
            "stage",
            "app",
            "tenant",
            intent,
            &hive.media.versions[0],
        ],
    );
    hive.submit(0, "accepted", || {
        app.cli(
            &mut app.cmd(),
            &[CMD, "submit", "app", "tenant", id(&review)],
        )
    });
    app.due(&review);
    hive.query(mode, || app.worker("query", &review, "tenant"))
}
fn verify_incomplete(result: &Value, direct: &Value) {
    assert_eq!(result["query_failure"], "incomplete_coverage");
    assert_eq!(result["decision"], Value::Null);
    assert_eq!(
        result["assessment"]["labels"],
        direct["assessment"]["labels"]
    );
}
fn modality(app: &mut App<'_>, hive: &mut Hive<'_>, model: Model) {
    hive.model = model;
    let (name, key, provider, score, span) = match model {
        Model::Ocr => ("ocr", "Ocr", "hate", 2.0, json!([1440, 1440])),
        Model::Speech => ("speech", "Speech", "violence", 3.0, Value::Null),
        Model::Visual => unreachable!(),
    };
    app.env
        .insert("MODERATION_FIXTURE_HIVE_VIDEO_MODEL", name.into());
    recache(app);
    submit_cli(app, hive);
    let mut direct = Value::Null;
    serve(app, name, || {
        direct = query_http(app, hive, "result", 200);
        normalize_scores(&mut direct);
        assert_eq!(direct["status"], "Succeeded");
        let a = &direct["assessment"];
        let mut coverage =
            json!({"Ocr":"Unavailable","Speech":"Unavailable","Visual":"Unavailable"});
        coverage[key] = json!("Partial");
        assert_eq!(a["coverage"], coverage);
        let labels = a["labels"].as_array().unwrap();
        let finding = labels.iter().find(|l| l["provider"] == provider).unwrap();
        assert_eq!(finding["confidence"], json!({"value":score,"maximum":3.0}));
        assert_eq!(finding["span_ms"], span);
        assert_eq!(a["decision"], "Review");
        if model == Model::Ocr {
            assert!(labels.iter().any(|l| l["provider"] == "pii_entities"));
        }
        for mode in ["bad-score", "wrong-model"] {
            assert_eq!(
                query_http(app, hive, mode, 502),
                json!({"error":"Protocol"})
            );
        }
        let empty = query_http(app, hive, "empty", 200);
        assert!(
            empty["assessment"]["decision"].is_null()
                && empty["assessment"]["labels"].as_array().unwrap().is_empty()
        );
        if model == Model::Ocr {
            assert_eq!(
                query_http(app, hive, "bad-time", 502),
                json!({"error":"Protocol"})
            );
        }
    });
    let result = queued(app, hive, &format!("hive-{name}-intent"), "result");
    assert_eq!(result["profile"]["required_modalities"], json!([name]));
    verify_incomplete(&result, &direct);
}
fn exercise(driver: &'static str) {
    tls::storage("hive-video", |bucket, ca| {
        let scratch = Scratch::new("hive-video");
        let root = scratch.path();
        let data = clips(root, ["purple", "white"]);
        let mut hive = Hive {
            supplier: Fixture::new(),
            media: Media::new(bucket, ca, VIDEO, [&data[0], &data[1]]),
            model: Model::Visual,
            callback: CALLBACK.into(),
            pages: Default::default(),
        };
        let mut app = application(driver, root, &hive);
        let prior = initial(&mut app, &hive);
        app.env.insert(
            "MODERATION_FIXTURE_HIVE_VIDEO_QUERY",
            "v1-task-summary".into(),
        );
        recache(&app);
        let checked = summary(&app, &hive);
        assert_eq!(
            app.command("find", "app", "tenant", &prior)["profile"],
            prior["profile"]
        );
        let confirmed = queued(&app, &hive, "hive-summary-intent", "paged");
        assert_eq!(confirmed["state"], "Failed");
        assert_eq!(confirmed["query_attempts"], 1);
        verify_incomplete(&confirmed, &checked);
        assert_eq!(hive.pages.get(), 25);
        let failed = queued(&app, &hive, "hive-inconsistent-summary", "pending-later");
        assert_eq!(failed["state"], "Failed");
        assert_eq!(failed["query_failure"], "protocol");
        assert_eq!(failed["query_attempts"], 1);
        for key in ["next_query_at", "decision", "assessment"] {
            assert_eq!(failed.get(key), Some(&Value::Null));
        }
        assert_eq!(app.command("find", "app", "tenant", &failed), failed);
        for model in [Model::Ocr, Model::Speech] {
            modality(&mut app, &mut hive, model);
        }
        assert_eq!(hive.pages.get(), 38);
        assert_eq!(hive.media.verified.get(), ca.is_some());
    });
}
#[test]
fn sqlite() {
    exercise("sqlite");
}
#[test]
fn mysql() {
    db::isolated("media::video::review::hive::mysql", "mysql", || {
        exercise("mysql")
    });
}
#[test]
fn postgres() {
    db::isolated("media::video::review::hive::postgres", "postgres", || {
        exercise("pgsql")
    });
}
mod hint;
