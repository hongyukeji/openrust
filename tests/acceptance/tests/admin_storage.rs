//! 用同一个 SQLite 站点、两个可访问私有桶的节点和一个缺少桶配置的节点检验媒体归属。
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/session.rs"]
mod session;
#[path = "admin/site.rs"]
pub mod site;
#[path = "../../support/object_storage.rs"]
pub mod storage;
use acceptance::{Scratch, build, run, source};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use session::Session;
use std::{fs, process::Command, time::Duration};

const SETTINGS: &str = "settings/ui_uploads";
const MIGRATION: &str = "2026_12_19_000025_add_admin_media_disk";
fn cookies(user: &Session<'_>) -> String {
    user.cookies
        .values()
        .cloned()
        .collect::<Vec<_>>()
        .join("; ")
}
fn upload(user: &Session<'_>, png: &[u8]) -> i64 {
    let data=[b"--test\r\nContent-Disposition: form-data; name=\"file\"; filename=\"avatar.png\"\r\nContent-Type: image/png\r\n\r\n".as_slice(),png,b"\r\n--test--\r\n"].concat();
    let response = http::request_bytes(
        user.server.address,
        "POST",
        "/api/admin/v1/media",
        "application/json",
        [
            ("Cookie", cookies(user).as_str()),
            ("Content-Type", "multipart/form-data; boundary=test"),
            ("X-CSRF-TOKEN", user.token.as_str()),
        ],
        &data,
        Duration::from_secs(10),
    )
    .unwrap();
    assert_eq!(response.status(), 201);
    serde_json::from_str::<Value>(&response.body).unwrap()["data"]["id"]
        .as_i64()
        .unwrap()
}

fn image(user: &Session<'_>, path: &str, public: bool) -> Vec<u8> {
    let tmp = Scratch::new("image");
    let mut curl = Command::new("curl");
    curl.args([
        "-qsS",
        "--noproxy",
        "*",
        "--max-time",
        if public { "5" } else { "10" },
        "--dump-header",
        "-",
        "-o",
        "image",
    ])
    .current_dir(tmp.path());
    if !public {
        fs::write(
            tmp.path().join("headers"),
            format!("Cookie: {}\n", cookies(user)),
        )
        .unwrap();
        curl.args(["-H", "@headers"]);
    }
    let result = curl
        .arg(format!(
            "http://{}/api/admin/v1/{path}",
            user.server.address
        ))
        .output()
        .unwrap();
    assert!(result.status.success());
    let headers = String::from_utf8(result.stdout).unwrap();
    assert_eq!(headers.split_whitespace().nth(1), Some("200"));
    let cache = headers
        .lines()
        .find_map(|line| {
            line.split_once(':')
                .filter(|(key, _)| key.eq_ignore_ascii_case("cache-control"))
                .map(|(_, s)| s.trim())
        })
        .unwrap();
    if public {
        assert_eq!(cache, "no-store");
    } else {
        assert!(cache.contains("no-store"));
    }
    fs::read(tmp.path().join("image")).unwrap()
}

#[test]
fn media() {
    let binary = build(&source(), &["admin-api"]);
    let png=STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=").unwrap();
    storage::isolated(|bucket| {
        let temp = Scratch::new("admin-media");
        let root = temp.path();
        let db = db::Database::new("sqlite", root);
        let command = || {
            let mut c = site::command(&binary, root);
            db.configure(&mut c);
            bucket.configure(&mut c);
            c.env("CACHE_STORE", "array");
            c
        };
        let artisan = |args: &[&str]| run(command().arg("artisan").args(args), 45).success();
        let migrate = || assert!(artisan(&["migrate", "--force"]));
        let rollback = |success: bool| {
            let steps=db.column(&format!("SELECT COUNT(*) FROM migrations WHERE id >= (SELECT id FROM migrations WHERE migration='{MIGRATION}')"));
            assert_eq!(steps.len(), 1);
            assert_eq!(
                artisan(&[
                    "migrate:rollback",
                    "--force",
                    &format!("--step={}", steps[0]),
                    &format!("--path=vendor/openrust-admin/database/migrations/{MIGRATION}.rs")
                ]),
                success
            );
            if !success {
                assert_eq!(
                    db.column(&format!(
                        "SELECT migration FROM migrations WHERE migration='{MIGRATION}'"
                    )),
                    [MIGRATION]
                );
            }
        };
        migrate();
        db.fixture_write(site::ACCOUNT);
        assert!(artisan(&["admin:user", "1"]));
        let first = http::Server::launch(&mut command());
        let second = http::Server::launch(&mut command());
        let third = http::Server::launch(command().env("AWS_BUCKET", ""));
        let mut admin = Session::login(&first, "admin");
        let mut peer = Session::login(&second, "admin");
        let mut offline = Session::login(&third, "admin");
        let baseline = admin.call("GET", SETTINGS, Value::Null, 200)["values"].take();
        assert_eq!(baseline["disk"], "local");
        let original = upload(&peer, &png);
        rollback(true);
        assert!(
            !db.column("SELECT name FROM pragma_table_info('admin_media')")
                .iter()
                .any(|s| s == "disk")
        );
        migrate();
        assert_eq!(db.column("SELECT disk FROM admin_media"), ["local"]);
        let draft = json!({"original":baseline,"values":{"disk":"s3","directory":"private_news"}});
        offline.call("PATCH", SETTINGS, draft.clone(), 503);
        admin.call("POST", &format!("{SETTINGS}/test"), draft.clone(), 204);
        assert!(
            !bucket
                .request("", None, true, 200)
                .windows(6)
                .any(|v| v == b".probe")
        );
        assert_eq!(
            peer.call("GET", SETTINGS, Value::Null, 200)["values"],
            baseline
        );
        admin.call("PATCH", SETTINGS, draft, 204);
        let remote = upload(&peer, &png);
        let link = format!("media/{remote}");
        let keys = db.column(&format!(
            "SELECT path FROM admin_media WHERE id={remote} AND disk='s3'"
        ));
        let [key] = keys.as_slice() else {
            panic!("应持久化唯一 S3 对象路径")
        };
        assert!(key.starts_with("admin/private_news/1/"));
        let object = format!("/{key}");
        assert_eq!(bucket.request(&object, None, true, 200), png);
        let only = |items: Value, id| {
            let [row] = items.as_array().unwrap().as_slice() else {
                panic!("应仅返回一个媒体文件")
            };
            assert_eq!(row["id"], id);
        };
        only(
            admin.call("GET", "media?disk=s3&type=image", Value::Null, 200),
            remote,
        );
        only(
            peer.call("GET", "media?disk=local", Value::Null, 200),
            original,
        );
        bucket.request(&object, None, false, 403);
        let original = format!("media/{original}");
        assert_eq!(image(&peer, &original, false), png);
        offline.call("GET", &link, Value::Null, 503);
        rollback(false);
        let saved = peer.call("GET", SETTINGS, Value::Null, 200);
        assert_eq!(saved["values"]["disk"], "s3");
        peer.call(
            "POST",
            &format!("{SETTINGS}/reset"),
            json!({"original":saved["values"]}),
            204,
        );
        assert_eq!(image(&admin, &link, false), png);
        assert!(image(&admin, &format!("{link}/thumbnail"), false).starts_with(b"\x89PNG"));
        admin.call(
            "PUT",
            "me/avatar",
            json!({"original":null,"media_id":remote}),
            204,
        );
        assert!(image(&peer, &format!("avatars/1/{remote}"), false).starts_with(b"\x89PNG"));
        admin.call("DELETE", &link, Value::Null, 409);
        let brand = "settings/ui_brand";
        let previous = admin.call("GET", brand, Value::Null, 200)["values"].take();
        let public = format!("branding/{remote}");
        peer.call("GET", &public, Value::Null, 404);
        admin.call(
            "PATCH",
            brand,
            json!({"original":previous,"values":{"logo":format!("media:{remote}")}}),
            204,
        );
        assert_eq!(image(&peer, &public, true), png);
        let current = peer.call("GET", brand, Value::Null, 200)["values"].take();
        peer.call(
            "PATCH",
            brand,
            json!({"original":current,"values":{"logo":previous["logo"]}}),
            204,
        );
        admin.call("GET", &public, Value::Null, 404);
        peer.call(
            "PUT",
            "me/avatar",
            json!({"original":remote,"media_id":null}),
            204,
        );
        let crop = peer.call(
            "POST",
            &format!("{link}/crop"),
            json!({"x":0,"y":0,"width":1,"height":1}),
            201,
        )["id"]
            .as_i64()
            .unwrap();
        assert_eq!(
            db.column(&format!("SELECT disk FROM admin_media WHERE id={crop}")),
            ["local"]
        );
        let result = offline.call("DELETE", "media", json!({"ids":[crop,remote]}), 202);
        assert_eq!(result["pending"], json!([remote]));
        assert_eq!(db.column("SELECT disk FROM admin_media_cleanup"), ["s3"]);
        rollback(false);
        assert_eq!(bucket.request(&object, None, true, 200), png);
        admin.call("POST", "media/cleanup", json!({"ids":[remote]}), 204);
        bucket.request(&object, None, true, 404);
        assert!(
            db.column("SELECT media_id FROM admin_media_cleanup")
                .is_empty()
        );
        assert_eq!(image(&admin, &original, false), png);
        for item in [
            SETTINGS,
            "media",
            "media/policy",
            "audit?event=admin.api.settings.ui_uploads.update",
        ] {
            let response = admin.envelope("GET", item, Value::Null, 200).to_string();
            for private in [
                &bucket.access,
                &bucket.secret,
                &bucket.endpoint,
                &bucket.name,
            ] {
                assert!(!response.contains(private), "响应泄露存储配置");
            }
        }
    });
}
