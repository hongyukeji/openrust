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
#[path = "admin/media.rs"]
mod media;
use media::{image, upload};
use serde_json::{Value, json};
use session::Session;

const SETTINGS: &str = "settings/ui_uploads";
const MIGRATION: &str = "2026_12_19_000025_add_admin_media_disk";
#[test]
fn media() {
    let binary = build(&source(), &["admin-api"]);
    let png = media::png();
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
        // 仅测试草稿，不能改变生效配置。用常规文件占住候选目录，模拟写入失败。
        let local = root.join("storage/app/private/admin/checks");
        let test_path = format!("{SETTINGS}/test");
        let probe = json!({"original":baseline,"values":{"directory":"checks"}});
        admin.call("POST", &test_path, probe.clone(), 204);
        assert!(std::fs::read_dir(&local).unwrap().next().is_none());
        std::fs::remove_dir(&local).unwrap();
        std::fs::write(&local, "existing").unwrap();
        admin.call("POST", &test_path, probe.clone(), 503);
        admin.call("PATCH", SETTINGS, probe, 503);
        assert_eq!(std::fs::read_to_string(&local).unwrap(), "existing");
        assert_eq!(
            peer.call("GET", SETTINGS, Value::Null, 200)["values"],
            baseline
        );
        let original = upload(&peer, &png, "avatar.png");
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
        let remote = upload(&peer, &png, "avatar.png");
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
        for path in [&original, &link] {
            let avif = image(&peer, &format!("{path}/convert/avif"), false);
            assert_eq!(&avif[4..12], b"ftypavif");
            let webp = image(&admin, &format!("{path}/convert/webp"), false);
            assert_eq!(&webp[8..12], b"WEBP");
            assert_eq!(image(&peer, path, false), png);
        }
        assert_eq!(db.column("SELECT COUNT(*) FROM admin_media"), ["2"]);
        assert_eq!(bucket.request(&object, None, true, 200), png);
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
