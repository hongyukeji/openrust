use super::{Node, Scratch, binary, db, http};
use serde_json::{Value, json};
use std::{fs, io::Write, time::Duration};
fn exercise(driver: &'static str) {
    let binary = binary();
    let tmp = Scratch::new("moderation-driver");
    let database = db::Database::new(driver, tmp.path());
    let mut node = Node::new(&binary, &database, tmp.path().join("app"));
    node.artisan(&["migrate", "--force"]);
    let publish = ["vendor:publish", "--tag=moderation-config"];
    node.artisan(&publish);
    let template = node.dir.join("config/moderation.rs");
    assert!(
        fs::read_to_string(&template)
            .unwrap()
            .contains("MODERATION_DRIVER")
    );
    writeln!(
        fs::OpenOptions::new().append(true).open(&template).unwrap(),
        "\n// 本机定制"
    )
    .unwrap();
    let expected = fs::read(&template).unwrap();
    node.artisan(&publish);
    assert_eq!(fs::read(template).unwrap(), expected);
    let response =
        json!({"text_review":true,"image_allow":true,"ocr_missing":true,"no_video_on_text":true});
    for cached in [false, true] {
        if cached {
            node.freeze();
        }
        let probe = serde_json::from_str::<Value>(&node.artisan(&["drivers:moderation"])).unwrap();
        assert_eq!(probe, response);
        {
            let _server = node.serve();
            let r = http::request(
                node.addr,
                "GET",
                "/api/drivers/moderation",
                "application/json",
                [],
                "",
                Duration::from_secs(10),
            )
            .unwrap();
            assert_eq!(r.status(), 200, "{}", r.body);
            assert_eq!(serde_json::from_str::<Value>(&r.body).unwrap(), response);
        }
        let task: Value =
            serde_json::from_str(&node.artisan(&["drivers:moderation", "--queue"])).unwrap();
        assert_eq!(task, "original:revision-2");
        let payloads = database.column("SELECT payload FROM jobs");
        assert_eq!(payloads.len(), 1);
        let payload = &payloads[0];
        assert!(
            payload.contains("original:revision-2")
                && !payload.contains("videos/post.mp4")
                && !payload.contains("unavailable-from-cache")
        );
        let output = node.dir.join(format!("worker-{cached}.json"));
        let mut worker = node.command();
        worker.env("MODERATION_FIXTURE_RESULT", &output);
        node.run_cli(worker, &["queue:work", "database", "--once"]);
        assert_eq!(
            serde_json::from_slice::<Value>(&fs::read(output).unwrap()).unwrap(),
            json!({"id":task,"speech_partial":true,"allow":false})
        );
        for table in ["jobs", "failed_jobs"] {
            assert_eq!(
                database.column(&format!("SELECT COUNT(*) FROM {table}")),
                ["0"]
            );
        }
    }
}
#[test]
fn sqlite() {
    exercise("sqlite")
}
#[test]
fn mysql() {
    db::isolated("moderation::mysql", "mysql", || exercise("mysql"))
}
#[test]
fn postgres() {
    db::isolated("moderation::postgres", "postgres", || exercise("pgsql"))
}
