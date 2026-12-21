//! 从真实模块站点恢复隔离数据库、私有文件及宿主模板。
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "admin/media.rs"]
mod media;
#[path = "admin/modes.rs"]
pub mod modes;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/session.rs"]
mod session;
#[path = "admin/site.rs"]
pub mod site;
#[path = "../../support/database_snapshot.rs"]
mod snapshot;

use acceptance::{Scratch, build, run, source};
use serde_json::{Value, Value::Null, json};
use session::Session;
use std::{
    fs,
    path::{Component, Path},
    process::Command,
};

const FEATURES: &[&str] = &["admin", "cms"];
const FIXTURE_ENV: &str =
    "CMS_WEB=true\nCMS_PUBLIC_API=true\nAPP_SUPPORTED_LOCALES=en,zh-Hans,zh-Hant\n";
const PRIVATE_NOTE: &str = "fixture-private-field";

#[test]
fn cms_restore_preserves_publications_and_private_data() {
    let src = source();
    let binary = build(&src, FEATURES);
    let scratch = Scratch::new("cms-native-restore");
    let driver = match (
        std::env::var_os("REQUIRE_MYSQL"),
        std::env::var_os("REQUIRE_POSTGRES"),
    ) {
        (None, None) => "sqlite",
        (Some(_), None) => "mysql",
        (None, Some(_)) => "pgsql",
        _ => panic!("一次只用一个隔离数据库"),
    };
    let mut host = modes::Host::new(scratch.path().join("original"), driver);
    host.check(&binary, FEATURES, &json!({}));
    host.db.fixture_write("INSERT INTO users(name,email,password) SELECT 'Reviewer','reviewer@example.test',password FROM users WHERE id=1");
    host.artisan(&binary, &["admin:user", "2"]);
    fs::write(host.root.join(".env"), FIXTURE_ENV).unwrap();
    let original_view = theme(&host.root);
    fs::create_dir_all(original_view.parent().unwrap()).unwrap();
    fs::write(&original_view, "@include('cms::themes.missing')").unwrap();

    let original = http::Server::launch(configure(&mut host.command(&binary)));
    let mut writer = Session::login(&original, "admin");
    let mut reviewer = Session::login(&original, "reviewer");
    let png = media::png();
    let media = media::upload(&writer, &png, "file.png");
    let local = writer.call(
        "POST",
        "cms-models",
        json!({"title":"Restore checks","handle":"restore_checks",
        "attributes":[{"handle":"note","label":"Note","kind":"text"}]}),
        201,
    );
    let model = local["id"].as_i64().unwrap();
    let form = |locale: &str, name: &str| {
        json!({"model_id":model,"content_locale":locale,
        "url_slug":format!("restore-{}",locale.to_ascii_lowercase()),"title":name,"content":format!("{name} approved content"),
        "attributes":[{"handle":"note","field_value":PRIVATE_NOTE}]})
    };
    let mut english = form("en", "Restore Guide");
    english["page_layout"] = json!("download");
    english["download_ids"] = json!([media]);
    let original_id = publish(&mut writer, &mut reviewer, english);
    let mut translated_ids = Vec::new();
    for (locale, title) in [("zh-Hans", "恢复指南"), ("zh-Hant", "復原指南")] {
        let mut translated = form(locale, title);
        translated["translation_of"] = json!(original_id);
        translated_ids.push((locale, publish(&mut writer, &mut reviewer, translated)));
    }
    let public_path = format!("/api/v1/cms/entries/{original_id}");
    let approved = detail(&original, &public_path);
    assert_eq!(approved["translations"].as_array().unwrap().len(), 3);
    for (locale, heading) in [("zh-Hans", "恢复指南"), ("zh-Hant", "復原指南")] {
        let path = format!("/cms/restore-{}", locale.to_ascii_lowercase());
        let page = original.send("GET", &path, "text/html", None);
        assert_eq!(page.status(), 200);
        assert!(page.body.contains(heading));
    }
    let asset_path = format!("/cms/entries/{original_id}/revisions/2/downloads/{media}");
    let original_bytes = bytes(&original, &asset_path, 200);
    assert_eq!(original_bytes, png);
    let site_root = scratch.path().join("restore_cms");
    fs::create_dir(&site_root).unwrap();
    fs::copy(host.root.join(".env"), site_root.join(".env")).unwrap();
    assert_eq!(
        fs::read_to_string(site_root.join(".env")).unwrap(),
        FIXTURE_ENV
    );
    let restored_view = theme(&site_root);
    fs::create_dir_all(restored_view.parent().unwrap()).unwrap();
    fs::copy(&original_view, &restored_view).unwrap();

    let mut db_command = site::command(&binary, &site_root);
    host.db.configure(&mut db_command);
    let tables = [
        "migrations",
        "cms_entries",
        "cms_entry_revisions",
        "cms_entry_values",
        "cms_site",
        "admin_media",
        "admin_media_references",
    ];
    let backup = snapshot::Snapshot::capture(
        &host.db,
        &host.root.join("db.sqlite"),
        scratch.path().join("database-backup"),
    );
    let digital_copy = scratch.path().join("damaged-snapshot");
    let mut corrupted = fs::read(&backup.path).unwrap();
    let offset = corrupted.len() / 2;
    corrupted[offset] ^= 1;
    fs::write(&digital_copy, corrupted).unwrap();
    let rejected_root = scratch.path().join("restore_rejected");
    fs::create_dir(&rejected_root).unwrap();
    let mut rejected = site::command(&binary, &rejected_root);
    let before = rejected
        .get_envs()
        .map(|(key, value)| (key.to_owned(), value.map(ToOwned::to_owned)))
        .collect::<Vec<_>>();
    assert_eq!(
        backup
            .restore(&digital_copy, &rejected_root, &mut rejected, &tables)
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::InvalidData
    );
    assert!(fs::read_dir(&rejected_root).unwrap().next().is_none());
    assert_eq!(
        rejected.get_envs().collect::<Vec<_>>(),
        before
            .iter()
            .map(|(key, value)| (key.as_os_str(), value.as_deref()))
            .collect::<Vec<_>>()
    );
    backup
        .restore(&backup.path, &site_root, &mut db_command, &tables)
        .unwrap();
    assert_eq!(detail(&original, &public_path), approved);
    let media_rows = host.db.column("SELECT path FROM admin_media");
    let [stored]: [String; 1] = media_rows.try_into().unwrap();
    assert!(
        Path::new(&stored)
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
    );
    let archive = site_root.join("media-backup").join(&stored);
    fs::create_dir_all(archive.parent().unwrap()).unwrap();
    let original_file = host.root.join("storage/app/private").join(&stored);
    fs::copy(&original_file, &archive).unwrap();
    assert_eq!(fs::read(&archive).unwrap(), original_bytes);

    let hydrated = site_root.join("storage/app/private").join(&stored);
    let restored = http::Server::launch(configure(&mut db_command));
    assert_eq!(detail(&restored, &public_path), approved);
    bytes(&restored, &asset_path, 404);
    assert_eq!(bytes(&original, &asset_path, 200), original_bytes);
    fs::create_dir_all(hydrated.parent().unwrap()).unwrap();
    fs::copy(&archive, &hydrated).unwrap();
    assert_eq!(bytes(&restored, &asset_path, 200), original_bytes);
    assert_eq!(fs::read(&hydrated).unwrap(), fs::read(&archive).unwrap());

    let mut restored_owner = Session::login(&restored, "admin");
    let mut restored_reviewer = Session::login(&restored, "reviewer");
    for (locale, id) in translated_ids {
        let path = format!("cms-entries/{id}");
        assert_eq!(
            restored_owner.call("GET", &path, Null, 200)["content_locale"],
            locale
        );
        restored_reviewer.call("GET", &path, Null, 404);
        assert_eq!(
            detail(&restored, &format!("/api/v1/cms/entries/{id}"))["locale"],
            locale
        );
    }
    assert_eq!(
        media::image(&restored_owner, &format!("media/{media}"), false),
        original_bytes
    );
    assert_eq!(
        restored
            .send(
                "GET",
                &format!("/api/admin/v1/media/{media}"),
                "application/json",
                None
            )
            .status(),
        401
    );
    let model_path = format!("cms-models/{model}");
    let model_data = restored_owner.call("GET", &model_path, Null, 200);
    let version = model_data["revision"].as_i64().unwrap();
    let field_id = model_data["attributes"][0]["id"].as_i64().unwrap();
    let versions = json!({model.to_string():version});
    restored_owner.call(
        "PATCH",
        &model_path,
        json!({"versions":versions,
        "attributes":[{"id":field_id,"handle":"note","label":"Note","kind":"integer"}]}),
        422,
    );
    restored_owner.call(
        "PATCH",
        &model_path,
        json!({"versions":versions,"attributes":[]}),
        422,
    );
    assert_eq!(
        restored_owner.call("GET", &model_path, Null, 200),
        model_data
    );
    let resource = format!("cms-entries/{original_id}");
    let old = restored_owner.call("GET", &resource, Null, 200);
    assert_eq!(old["attributes"][0]["field_value"], PRIVATE_NOTE);
    restored_reviewer.call(
        "PATCH",
        &resource,
        json!({"versions":{original_id.to_string():2},"title":"unauthorized version"}),
        404,
    );
    restored_owner.call(
        "PATCH",
        &resource,
        json!({"versions":{original_id.to_string():1},"title":"stale version"}),
        409,
    );
    restored_owner.call(
        "POST",
        "cms-themes/1/actions/activate",
        json!({"versions":{"1":1},"theme":"studio"}),
        422,
    );
    assert_eq!(
        restored_owner.call("GET", "cms-themes/1", Null, 200)["theme"],
        "journal"
    );
    assert_eq!(
        fs::read(&restored_view).unwrap(),
        fs::read(&original_view).unwrap()
    );
    restored_owner.call(
        "PATCH",
        &resource,
        json!({"versions":{original_id.to_string():2},"title":"Temporary draft"}),
        200,
    );
    restored_owner.call(
        "POST",
        &format!("{resource}/actions/restore"),
        json!({"versions":{original_id.to_string():3},"source_revision":2}),
        200,
    );
    assert_eq!(
        restored_owner.call("GET", &resource, Null, 200)["revision"],
        4
    );
    assert_eq!(detail(&restored, &public_path), approved);
    assert_eq!(detail(&original, &public_path), approved);
    assert_eq!(writer.call("GET", &resource, Null, 200)["revision"], 2);
    let publish_id = restored_owner.call(
        "POST",
        "cms-entries",
        json!({"title":"Recovery-only publication","model_id":model,"content":"Isolated revision"}),
        201,
    )["id"]
        .as_i64()
        .unwrap();
    restored_owner.call(
        "POST",
        &format!("cms-entries/{publish_id}/actions/submit"),
        json!({"versions":{publish_id.to_string():1}}),
        200,
    );
    let query =
        restored_reviewer.call("GET", "cms-reviews?filter[review_state]=pending", Null, 200);
    let [pending] = query.as_array().unwrap().as_slice() else {
        panic!("只应存在恢复后新增的送审记录: {query}");
    };
    assert_eq!(pending["entry_id"], publish_id);
    let review = pending["id"].as_i64().unwrap();
    let endpoint = format!("cms-reviews/{review}/actions/publish");
    db_command.env_remove("APP_PORT");
    let peer = http::Server::launch(configure(&mut db_command));
    let peer_reviewer = Session::login(&peer, "reviewer");
    let gate = std::sync::Barrier::new(2);
    let release = |account: &Session<'_>| {
        gate.wait();
        account
            .request(
                "POST",
                &endpoint,
                json!({"versions":{review.to_string():1}}),
            )
            .status()
    };
    let mut outcomes = std::thread::scope(|threads| {
        let first = threads.spawn(|| release(&restored_reviewer));
        let second = threads.spawn(|| release(&peer_reviewer));
        [first.join().unwrap(), second.join().unwrap()]
    });
    outcomes.sort_unstable();
    assert_eq!(outcomes, [200, 409]);
    let new_public = format!("/api/v1/cms/entries/{publish_id}");
    assert_eq!(detail(&peer, &new_public), detail(&restored, &new_public));
    assert_eq!(detail(&peer, &new_public)["revision"], 2);
    assert_eq!(
        original
            .send("GET", &new_public, "application/json", None)
            .status(),
        404
    );
    drop(peer);

    let repeat_root = scratch.path().join("restore_repeat");
    fs::create_dir(&repeat_root).unwrap();
    fs::copy(host.root.join(".env"), repeat_root.join(".env")).unwrap();
    let mut repeat = site::command(&binary, &repeat_root);
    host.db.configure(&mut repeat);
    backup
        .restore(&backup.path, &repeat_root, &mut repeat, &tables)
        .unwrap();
    let repeat = http::Server::launch(configure(&mut repeat));
    assert_eq!(detail(&repeat, &public_path), approved);
    assert_eq!(
        repeat
            .send("GET", &new_public, "application/json", None)
            .status(),
        404
    );
    drop(repeat);

    let Session {
        cookies,
        token,
        prefix,
        ..
    } = restored_owner;
    drop(restored);

    db_command
        .env_remove("APP_PORT")
        .env("APP_KEY", "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
    let wrong_key = http::Server::launch(configure(&mut db_command));
    let mut stale = Session {
        server: &wrong_key,
        cookies,
        token,
        prefix,
    };
    stale.call("GET", &resource, Null, 401);
    assert_eq!(detail(&wrong_key, &public_path), approved);
    drop(wrong_key);

    db_command
        .env_remove("APP_PORT")
        .env("APP_KEY", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    assert!(
        run(
            db_command.args(["artisan", "module:migrate", "Cms", "--force"]),
            60
        )
        .success()
    );
    println!(
        "{driver} native restore, file recovery, permissions, theme rejection, and history PASS"
    );
}

fn theme(root: &Path) -> std::path::PathBuf {
    root.join("resources/views/vendor/cms/themes/studio.blade.html")
}

fn configure(command: &mut Command) -> &mut Command {
    command
        .env("APP_URL", "http://localhost")
        .env_remove("CMS_WEB")
        .env_remove("CMS_PUBLIC_API")
        .env_remove("APP_SUPPORTED_LOCALES")
        .env("SESSION_ENCRYPT", "true")
        .env("APP_DISABLED_RUNNERS", "queue,schedule")
}

fn publish(writer: &mut Session<'_>, reviewer: &mut Session<'_>, input: Value) -> i64 {
    let id = writer.call("POST", "cms-entries", input, 201)["id"]
        .as_i64()
        .unwrap();
    writer.call(
        "POST",
        &format!("cms-entries/{id}/actions/submit"),
        json!({"versions":{id.to_string():1}}),
        200,
    );
    let pending = reviewer.call("GET", "cms-reviews?filter[review_state]=pending", Null, 200);
    let [review] = pending.as_array().unwrap().as_slice() else {
        panic!("只应存在刚送审的修订: {pending}");
    };
    assert_eq!(review["entry_id"], id);
    let id_review = review["id"].as_i64().unwrap();
    reviewer.call(
        "POST",
        &format!("cms-reviews/{id_review}/actions/publish"),
        json!({"versions":{id_review.to_string():1}}),
        200,
    );
    id
}

fn detail(server: &http::Server, path: &str) -> Value {
    let result = server.send("GET", path, "application/json", None);
    assert_eq!(result.status(), 200);
    assert!(!result.body.contains(PRIVATE_NOTE));
    serde_json::from_str::<Value>(&result.body).unwrap()["data"].clone()
}

fn bytes(server: &http::Server, path: &str, status: u16) -> Vec<u8> {
    let result = Command::new("curl")
        .args(["-qsS", "--noproxy", "*", "--max-time", "8"])
        .args([
            "--write-out",
            "%{http_code}",
            &format!("http://{}{path}", server.address),
        ])
        .output()
        .unwrap();
    assert!(result.status.success());
    let split = result.stdout.len() - 3;
    assert_eq!(
        std::str::from_utf8(&result.stdout[split..]).unwrap(),
        status.to_string()
    );
    result.stdout[..split].to_vec()
}
