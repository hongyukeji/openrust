//! Webhook 真实入口的签名轮换、原始正文、账户范围和队列投递。
use super::*;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use std::{
    collections::BTreeSet,
    time::{SystemTime, UNIX_EPOCH},
};
pub(super) const OLD: &str = "casec_fixture_previous_key_V1";
pub(super) const CURRENT: &str = "casec_fixture_active_key_V2";
pub(super) const OTHER: &str = "casec_fixture_other_account";
pub(super) const JOB: &str = "moderation-callback-fixture";
fn safe(data: &str) {
    for secret in [OLD, CURRENT, OTHER] {
        assert!(!data.contains(secret));
    }
}
pub(super) fn sign(body: &str, key: &str, offset: i64) -> String {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
        + offset;
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).unwrap();
    mac.update(format!("{ts}.").as_bytes());
    mac.update(body.as_bytes());
    format!("t={ts},v1={}", hex::encode(mac.finalize().into_bytes()))
}
fn post(server: &http::Server, body: &str, signatures: &[&str], status: u16, other: bool) {
    let path = if other {
        "/api/drivers/moderation/callback-other"
    } else {
        "/api/drivers/moderation/callback"
    };
    let headers = std::iter::once(("Content-Type", "application/json")).chain(
        signatures
            .iter()
            .map(|&value| ("Sightengine-Signature", value)),
    );
    let reply = http::request(
        server.address,
        "POST",
        path,
        "application/json",
        headers,
        body,
        Duration::from_secs(10),
    )
    .unwrap();
    safe(&reply.body);
    assert_eq!(reply.status(), status, "{}", reply.body);
}
fn exercise(driver: &'static str) {
    let scratch = Scratch::new("moderation-callback");
    let root = scratch.path();
    let db = db::Database::new(driver, root);
    let addr = TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap();
    let mount = root.join("credentials");
    secret_directory(&mount);
    let [retired_permissions, _, _] = [
        ("sight-callback.r1.json", OLD),
        ("sight-callback.r2.json", CURRENT),
        ("other-callback.r1.json", OTHER),
    ]
    .map(|(file, key)| secret_file(&mount.join(file), json!({"signing_secret":key})));
    let configure = |retired: bool| {
        let mut cmd = base_command(root, addr);
        db.configure(&mut cmd);
        cmd.env("QUEUE_CONNECTION", "database")
            .env("MODERATION_CREDENTIAL_DIRECTORY", &mount)
            .env("MODERATION_FIXTURE_SIGHTENGINE_VIDEO", "http://127.0.0.1:1");
        if retired {
            cmd.env("MODERATION_CALLBACK_FIXTURE_RETIRED", "1");
        }
        cmd
    };
    let cli = |cmd: &mut Command, args: &[&str]| {
        let out = artisan(root, cmd, args, true, CURRENT, 35);
        safe(&out);
        safe(&fs::read_to_string(root.join("stderr")).unwrap());
        out
    };
    let serve = |cmd: &mut Command, name: &str| {
        let out = fs::File::create_new(root.join(name)).unwrap();
        http::Server::launch_with_output(cmd.stderr(out.try_clone().unwrap()), out.into())
    };
    let count = |table: &str, n: usize| {
        assert_eq!(
            db.column(&format!("SELECT COUNT(*) FROM {table}")),
            [n.to_string()]
        )
    };
    let raw = "{\n \"media\": {\"id\": \"med_first\"}, \"data\": {\"status\": \"finished\"}\n}";
    let another = raw.replace("med_first", "med_second");
    let rotated = raw.replace("med_first", "med_rotation");
    for args in [
        &["migrate", "--force"][..],
        &["config:cache"],
        &["route:cache"],
    ] {
        cli(&mut configure(false), args);
    }
    let config = fs::read_to_string(root.join("config.json")).unwrap();
    safe(&config);
    assert!(config.contains("sight-callback"));
    for (name, expected) in [("webhook-client", true), ("moderation", false)] {
        assert_eq!(
            cli(&mut configure(false), &["config:show", name]).contains("moderation-sightengine"),
            expected
        );
    }
    let app = serve(
        configure(false).env(
            "MODERATION_CALLBACK_FIXTURE_REVISION",
            "cannot-be-loaded-from-cache",
        ),
        "http.log",
    );
    let previous = sign(raw, OLD, 0);
    post(&app, raw, &[&previous], 200, false);
    post(&app, raw, &[&sign(raw, CURRENT, 0)], 200, false);
    count("webhook_calls", 1);
    let current = sign(&another, CURRENT, 0);
    let (stamp, sig) = current.split_once(',').unwrap();
    post(
        &app,
        &another,
        &[&format!("{stamp},v0=ignored,v1={},{sig}", "0".repeat(64))],
        200,
        false,
    );
    post(&app, raw, &[&sign(raw, OTHER, 0)], 200, true);
    post(&app, raw, &[], 500, false);
    for invalid in [
        sign(raw, OTHER, 0),
        sign(raw, CURRENT, -601),
        sign(raw, CURRENT, 601),
        format!("{previous},t=12345678"),
        previous.replace(",v1=", ",v2="),
        format!("{previous},v1=malformed"),
    ] {
        post(&app, raw, &[&invalid], 500, false);
    }
    post(&app, raw, &[&previous, &previous], 500, false);
    post(&app, &raw.replace("\n ", ""), &[&previous], 500, false);
    post(&app, raw, &[&previous], 500, true);
    post(&app, &"x".repeat(2049), &[], 413, false);
    count("webhook_calls", 3);
    count("jobs", 3);
    drop(app);
    safe(&fs::read_to_string(root.join("http.log")).unwrap());
    cli(&mut configure(true), &["config:clear"]);
    let retired = mount.join("sight-callback.r1.json");
    remove_secret(&retired, retired_permissions);
    cli(&mut configure(true), &["config:cache"]);
    let app = serve(&mut configure(true), "rotated.log");
    post(&app, &rotated, &[&sign(&rotated, OLD, 0)], 500, false);
    post(&app, &rotated, &[&sign(&rotated, CURRENT, 0)], 200, false);
    drop(app);
    safe(&fs::read_to_string(root.join("rotated.log")).unwrap());
    let payload = db.column("SELECT payload FROM jobs ORDER BY id").join("\n");
    safe(&payload);
    for marker in ["med_first", "med_second", "Sightengine-Signature"] {
        assert!(!payload.contains(marker));
    }
    let file = root.join("worker.json");
    let mut ids = BTreeSet::new();
    for media in ["med_first", "med_second", "med_first", "med_rotation"] {
        cli(
            configure(true).env("MODERATION_CALLBACK_FIXTURE_RESULT", &file),
            &[
                "queue:work",
                "database",
                &format!("--queue={JOB}"),
                "--once",
            ],
        );
        let data: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        fs::remove_file(&file).unwrap();
        assert_eq!(data["media"], media);
        assert!(ids.insert(data.get("id").unwrap().to_string()));
    }
    count("jobs", 0);
    count("failed_jobs", 0);
    count("webhook_calls", 4);
    safe(&db.column("SELECT headers FROM webhook_calls").join("\n"));
}
#[test]
fn sqlite() {
    exercise("sqlite");
}
#[test]
fn mysql() {
    db::isolated("callback::mysql", "mysql", || exercise("mysql"));
}
#[test]
fn postgres() {
    db::isolated("callback::postgres", "postgres", || exercise("pgsql"));
}
