//! 不经过宿主的真实模块发现、迁移、权限及导出验证。
use openrust::{
    database::DatabaseManager,
    http::Body,
    testing::{TestApp, TestResponse},
};
use serde_json::{Value, json};

async fn site() -> TestApp {
    configured_site::<false>().await
}

async fn configured_site<const WEB: bool>() -> TestApp {
    test_site::<WEB>(Vec::new()).await
}

#[path = "sections/composition.rs"]
mod composition;
#[path = "sections/extensions.rs"]
mod extensions;
#[path = "sections/fixture.rs"]
mod fixture;
#[path = "sections/headless.rs"]
mod headless;
#[path = "sections/hooks.rs"]
mod hooks;
#[path = "sections/locales.rs"]
mod locales;
#[path = "sections/themes.rs"]
mod themes;
#[path = "sections/urls.rs"]
mod urls;

async fn test_site<const WEB: bool>(
    additional: Vec<Box<dyn openrust::support::ServiceProvider>>,
) -> TestApp {
    site_on::<WEB, false, false>(additional).await
}

async fn site_on<const WEB: bool, const EXTERNAL: bool, const API: bool>(
    additional: Vec<Box<dyn openrust::support::ServiceProvider>>,
) -> TestApp {
    let mut app=TestApp::create(move |builder|{
        let mut providers = openrust_admin::package_providers();
        providers.extend(module_cms::package_providers());
        providers.extend(additional);
        builder
            .with_config(move |root, _| {
                let db = root.join("cms.sqlite");
                std::fs::write(&db, []).expect("创建隔离栏目数据库");
                let app = json!({
                    "url": "http://localhost", "locale": "en", "fallback_locale": "en",
                    "key": "01234567890123456789012345678901", "cipher": "AES-256-CBC"
                });
                let database = json!({
                    "default": "test",
                    "connections": {"test": {"driver": "sqlite", "database": db, "max_connections": 1}}
                });
                let cache = json!({
                    "default": "file",
                    "stores": {"file": {
                        "driver": "file", "path": root.join("cache"), "lock_path": root.join("locks")
                    }}
                });
                let auth = json!({
                    "defaults": {"guard": "web"},
                    "guards": {"web": {"driver": "session", "provider": "users"}},
                    "providers": {"users": {"driver": "database", "table": "users"}}
                });
                let session = json!({"driver": "array", "cookie": "cms_session"});
                Ok([
                    ("app".into(), app),
                    ("queue".into(),json!({"default":"sync","connections":{"sync":{"driver":"sync"}}})),
                    ("cors".into(),json!({"paths":["api/v1/cms/*"],"allowed_origins":["*"],"allowed_methods":["GET"],"allowed_headers":["*"],"supports_credentials":false})),
                    ("cms".into(),json!({"web":WEB,"public_api":API})),
                    ("database".into(), if EXTERNAL { fixture::connection().unwrap_or(database) } else {database}),
                    ("filesystems".into(),json!({"default":"local","disks":{"local":{"driver":"local","root":root.join("private"),"visibility":"private"}}})),
                    ("cache".into(), cache),
                    ("session".into(), session),
                    ("auth".into(), auth),
                    ("hashing".into(),json!({"driver":"bcrypt","bcrypt":{"rounds":4}})),
                ]
                .into())
            })
            .with_providers(providers)
    })
    .unwrap();
    for _ in 0..2 {
        app.artisan(["migrate", "--force"])
            .await
            .assert_successful();
    }
    app
}

#[tokio::test]
async fn resources_are_installed_once_and_private() {
    let mut app = Box::pin(site()).await;
    app.get("/cms").await.unwrap().assert_status(404);
    app.get("/api/v1/cms/entries")
        .await
        .unwrap()
        .assert_status(404);
    let result = app.artisan(["admin:openapi"]).await;
    result.assert_successful();
    let doc: Value = serde_json::from_str(result.output()).unwrap();
    let paths = doc["paths"].as_object().unwrap();
    assert_eq!(
        paths["/cms-sections"]["get"]["x-ability"],
        "cms.section.view_any"
    );
    assert!(paths["/cms-sections/reorder"]["post"].is_object());
    assert!(
        !paths
            .keys()
            .any(|p| p.starts_with("/blog-") || p.starts_with("/forum-"))
    );
    assert_eq!(
        paths["/cms-models"]["post"]["x-ability"],
        "cms.model.create"
    );
    assert!(paths["/cms-models/{record}"]["patch"].is_object());
    assert!(paths["/cms-models/{record}"].get("delete").is_none());
    assert_eq!(
        paths["/cms-entries"]["post"]["x-ability"],
        "cms.entry.create"
    );
    assert!(paths["/cms-entries/{record}"].get("delete").is_none());
    for area in ["header", "footer"] {
        assert_eq!(
            paths[&format!("/cms-{area}")]["post"]["x-ability"],
            format!("cms.{area}.create")
        );
        assert!(paths[&format!("/cms-{area}/reorder")]["post"].is_object());
    }
    for resource in [
        "cms-forms",
        "cms-submissions",
        "cms-placements",
        "cms-header",
        "cms-footer",
        "cms-sections",
        "cms-models",
        "cms-entries",
        "cms-reviews",
    ] {
        let request = http::Request::get(format!("/api/admin/v1/{resource}"))
            .header("accept", "application/json")
            .body(Body::empty())
            .unwrap();
        app.call(request).await.unwrap().assert_status(401);
    }
}

fn cookie(response: &TestResponse) -> String {
    response
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .filter_map(|v| v.split(';').next())
        .find(|v| v.starts_with("cms_session="))
        .unwrap()
        .to_owned()
}
struct Client {
    cookie: String,
    token: String,
}
impl Client {
    fn request(&self, method: &str, path: &str, data: serde_json::Value) -> http::Request<Body> {
        http::Request::builder()
            .method(method)
            .uri(format!("/api/admin/v1/{path}"))
            .header("accept", "application/json")
            .header("content-type", "application/json")
            .header("cookie", &self.cookie)
            .header("x-csrf-token", &self.token)
            .body(Body::from(data.to_string()))
            .unwrap()
    }
    fn from(response: &TestResponse) -> Self {
        response.assert_ok();
        Self {
            cookie: cookie(response),
            token: response.json()["data"]["csrf_token"]
                .as_str()
                .unwrap()
                .to_owned(),
        }
    }
    async fn login(app: &mut TestApp, email: &str) -> Self {
        let guest = Self::from(&app.get("/api/admin/v1/session").await.unwrap());
        Self::from(
            &app.call(guest.request(
                "POST",
                "login",
                json!({"email":email,"password":"admin-session-fixture"}),
            ))
            .await
            .unwrap(),
        )
    }
}

async fn editor(app: &mut TestApp) -> Client {
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("CREATE TABLE users(id INTEGER PRIMARY KEY,name TEXT,email TEXT,password TEXT,remember_token TEXT)",&[]).await.unwrap();
    db.statement("INSERT INTO users(id,name,email,password) VALUES (1,'Editor','admin@example.test','$2y$04$NiFeH4RpBAK.Tren4LgyiuuCBTXFHvWablgIKzxOLkEgC11QG0rO2')",&[]).await.unwrap();
    app.artisan(["admin:user", "1"]).await.assert_successful();
    Client::login(app, "admin@example.test").await
}

#[tokio::test]
async fn model_edits_preserve_saved_field_identity_and_rollback_invalid_changes() {
    let mut app = Box::pin(site()).await;
    let session = editor(&mut app).await;
    let news = json!({"handle":"news","title":"News","attributes":[
        {"handle":"title","label":"Title","kind":"text"},
        {"handle":"weight","label":"Order","kind":"integer"}
    ]});
    let created = app
        .call(session.request("POST", "cms-models", news.clone()))
        .await
        .unwrap();
    created.assert_status(201);
    let id = created.json()["data"]["id"].as_i64().unwrap();
    let path = format!("cms-models/{id}");
    app.call(session.request("POST", "cms-models", news))
        .await
        .unwrap()
        .assert_status(422);
    let get = || session.request("GET", &path, json!({}));
    let initial = app.call(get()).await.unwrap().json()["data"].clone();
    let title = &initial["attributes"][0];
    let weight = &initial["attributes"][1];
    let patch = |fields: Value| {
        session.request(
            "PATCH",
            &path,
            json!({"title":"Updated","attributes":fields,"versions":{id.to_string():1}}),
        )
    };
    let mut changed = title.clone();
    changed["kind"] = json!("integer");
    for invalid in [
        json!([weight]),
        json!([changed, weight]),
        json!([title,weight,{"handle":"title","label":"Duplicate","kind":"text"}]),
        json!([title,weight,{"handle":"id","label":"Reserved","kind":"text"}]),
        json!([title,weight,{"handle":"price","label":"Price","kind":"script"}]),
    ] {
        app.call(patch(invalid)).await.unwrap().assert_status(422);
        assert_eq!(app.call(get()).await.unwrap().json()["data"], initial);
    }
    let ordered = json!([weight,title,{"handle":"starts","label":"Starts","kind":"datetime"}]);
    app.call(patch(ordered.clone())).await.unwrap().assert_ok();
    app.call(patch(ordered)).await.unwrap().assert_status(409);
    let updated = app.call(get()).await.unwrap().json()["data"].clone();
    assert_eq!(updated["revision"], 2);
    assert_eq!(updated["attributes"][0], *weight);
    assert_eq!(updated["attributes"][1], *title);
    assert_eq!(updated["attributes"][2]["kind"], "datetime");
}

#[tokio::test]
async fn draft_revisions_are_atomic_and_preserve_the_original_field_definition() {
    let mut app = Box::pin(site()).await;
    let editor = editor(&mut app).await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    let spec = json!({"title":"News","handle":"news","attributes":[
        {"handle":"rank","label":"Rank","kind":"integer"}
    ]});
    let response = app
        .call(editor.request("POST", "cms-models", spec))
        .await
        .unwrap();
    response.assert_status(201);
    let model = response.json()["data"]["id"].as_i64().unwrap();
    let draft = json!({"model_id":model,"title":"Draft","content":"Body","attributes":[
        {"handle":"rank","field_value":"42"}
    ]});
    let mut bad = draft.clone();
    bad["attributes"][0]["handle"] = json!("other");
    app.call(editor.request("POST", "cms-entries", bad))
        .await
        .unwrap()
        .assert_status(422);
    assert_eq!(db.table("cms_entries").count().await.unwrap(), 0);
    let response = app
        .call(editor.request("POST", "cms-entries", draft))
        .await
        .unwrap();
    response.assert_status(201);
    let entry = response.json()["data"]["id"].as_i64().unwrap();
    let path = format!("cms-entries/{entry}");
    let get = || editor.request("GET", &path, json!({}));
    let first = app.call(get()).await.unwrap().json()["data"].clone();
    let patch = |attributes: Value| {
        editor.request(
            "PATCH",
            &path,
            json!({"title":"Updated","versions":{entry.to_string():1},"attributes":attributes}),
        )
    };
    let value = &first["attributes"][0];
    let bad = app
        .call(patch(json!([{"handle":"rank","field_value":"2.5"}])))
        .await
        .unwrap();
    bad.assert_status(422);
    assert!(bad.json()["errors"]["attributes.0.field_value"].is_array());
    app.call(patch(json!([value,{"handle":"rank","field_value":"3"}])))
        .await
        .unwrap()
        .assert_status(422);
    assert_eq!(app.call(get()).await.unwrap().json()["data"], first);
    assert_eq!(db.table("cms_entry_revisions").count().await.unwrap(), 1);
    let m = format!("cms-models/{model}");
    let mut fields = app
        .call(editor.request("GET", &m, json!({})))
        .await
        .unwrap()
        .json()["data"]["attributes"]
        .clone();
    fields[0]["label"] = json!("Order");
    app.call(editor.request(
        "PATCH",
        &m,
        json!({"attributes":fields,"versions":{model.to_string():1}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    app.call(patch(json!([value]))).await.unwrap().assert_ok();
    app.call(patch(json!([value])))
        .await
        .unwrap()
        .assert_status(409);
    let revisions = db
        .table("cms_entry_revisions")
        .order_by("revision")
        .get_rows()
        .await
        .unwrap();
    assert_eq!(revisions.len(), 2);
    for (row, (revision, label)) in revisions.iter().zip([(1, "Rank"), (2, "Order")]) {
        assert_eq!(row.try_get::<i64>("revision").unwrap(), revision);
        assert_eq!(row.try_get::<i64>("model_revision").unwrap(), revision);
        let body: Value =
            serde_json::from_str(&row.try_get::<String>("snapshot").unwrap()).unwrap();
        assert_eq!(body["model"]["fields"][0]["label"], label);
        assert_eq!(body["attributes"][0]["field_value"], "42");
    }
}

#[tokio::test]
async fn draft_rules_use_the_current_model_without_rewriting_old_snapshots() {
    let mut app = Box::pin(site()).await;
    let session = editor(&mut app).await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    let spec = json!({"title":"News","handle":"news","attributes":[
        {"handle":"headline","label":"Headline","kind":"text","is_required":true,"max_length":2},
        {"handle":"source","label":"Source","kind":"text","required_with":"rank"},
        {"handle":"rank","label":"Rank","kind":"integer"}
    ]});
    for bad in [
        json!({"required_with":"source"}),
        json!({"required_with":"unknown"}),
        json!({"required_with":"rank","is_required":true}),
        json!({"max_length":0}),
        json!({"max_length":4001}),
    ] {
        let mut model = spec.clone();
        model["attributes"][1]
            .as_object_mut()
            .unwrap()
            .extend(bad.as_object().unwrap().clone());
        app.call(session.request("POST", "cms-models", model))
            .await
            .unwrap()
            .assert_status(422);
    }
    let model = app
        .call(session.request("POST", "cms-models", spec))
        .await
        .unwrap();
    model.assert_status(201);
    let mid = model.json()["data"]["id"].as_i64().unwrap();
    let headline = json!({"handle":"headline","field_value":"中文"});
    let rank = json!({"handle":"rank","field_value":"0"});
    let post = |attributes: Value| {
        session.request(
            "POST",
            "cms-entries",
            json!({"model_id":mid,"title":"Draft","content":"Body","attributes":attributes}),
        )
    };
    for (fields, field, reason) in [
        (json!([]), "attributes", "headline"),
        (json!([headline, rank]), "attributes", "source"),
        (
            json!([{"handle":"headline","field_value":"中文字"}]),
            "attributes.0.field_value",
            "headline",
        ),
    ] {
        let rejected = app.call(post(fields)).await.unwrap();
        rejected.assert_status(422);
        assert!(
            rejected.json()["errors"][field][0]
                .as_str()
                .unwrap()
                .contains(reason),
            "{:?}",
            rejected.json()
        );
    }
    assert_eq!(db.table("cms_entries").count().await.unwrap(), 0);
    app.call(post(
        json!([headline,rank,{"handle":"source","field_value":"Desk"}]),
    ))
    .await
    .unwrap()
    .assert_status(201);
    let valid = app.call(post(json!([headline]))).await.unwrap();
    valid.assert_status(201);
    let id = valid.json()["data"]["id"].as_i64().unwrap();
    let m = format!("cms-models/{mid}");
    let mut fields = app
        .call(session.request("GET", &m, json!({})))
        .await
        .unwrap()
        .json()["data"]["attributes"]
        .clone();
    fields[0]["max_length"] = json!(1);
    app.call(session.request(
        "PATCH",
        &m,
        json!({"versions":{mid.to_string():1},"attributes":fields}),
    ))
    .await
    .unwrap()
    .assert_ok();
    let path = format!("cms-entries/{id}");
    app.call(session.request(
        "PATCH",
        &path,
        json!({"versions":{id.to_string():1},"title":"Blocked"}),
    ))
    .await
    .unwrap()
    .assert_status(422);
    let existing = app
        .call(session.request("GET", &path, json!({})))
        .await
        .unwrap();
    assert_eq!(existing.json()["data"]["revision"], 1);
    assert_eq!(existing.json()["data"]["title"], "Draft");
    let snapshot = db
        .table("cms_entry_revisions")
        .r#where("entry_id", "=", id)
        .get_rows()
        .await
        .unwrap();
    assert_eq!(snapshot.len(), 1);
    let body: Value =
        serde_json::from_str(&snapshot[0].try_get::<String>("snapshot").unwrap()).unwrap();
    assert_eq!(body["model"]["fields"][0]["max_length"], 2);
    assert_eq!(body["model"]["fields"][1]["required_with"], "rank");
}

async fn create(app: &mut TestApp, session: &Client, resource: &str, values: Value) -> i64 {
    let response = app
        .call(session.request("POST", resource, values))
        .await
        .unwrap();
    response.assert_status(201);
    response.json()["data"]["id"].as_i64().unwrap()
}

#[tokio::test]
async fn entry_associations_are_queryable_and_cannot_form_cycles_or_dangling_references() {
    let mut app = Box::pin(site()).await;
    let session = editor(&mut app).await;
    let model = create(
        &mut app,
        &session,
        "cms-models",
        json!({"title":"Stories","handle":"case"}),
    )
    .await;
    let folder = create(
        &mut app,
        &session,
        "cms-sections",
        json!({"title":"Cases","parent_id":0}),
    )
    .await;
    let first = create(
        &mut app,
        &session,
        "cms-entries",
        json!({"model_id":model,"title":"First","content":"Draft"}),
    )
    .await;
    let second=create(&mut app,&session,"cms-entries",json!({"model_id":model,"title":"Second","content":"Draft","section_id":folder,"related_id":first})).await;
    let third = create(
        &mut app,
        &session,
        "cms-entries",
        json!({"model_id":model,"title":"Third","content":"Draft","related_id":second}),
    )
    .await;
    for (source, target) in [("section_id", folder), ("related_id", first)] {
        let path = format!("cms-entries?related%5B{source}%5D={target}");
        let matched = app
            .call(session.request("GET", &path, json!({})))
            .await
            .unwrap();
        matched.assert_ok();
        let response = matched.json();
        let list = response["data"].as_array().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0]["id"], second);
    }
    let link = |target| {
        session.request(
            "PATCH",
            &format!("cms-entries/{first}"),
            json!({"related_id":target,"versions":{first.to_string():1}}),
        )
    };
    for invalid in [first, second, third, 99999] {
        let rejection = app.call(link(invalid)).await.unwrap();
        rejection.assert_status(422);
        assert!(rejection.json()["errors"]["related_id"].is_array());
    }
    let remove = || {
        session.request(
            "DELETE",
            &format!("cms-sections/{folder}"),
            json!({"versions":{folder.to_string():1}}),
        )
    };
    app.call(remove()).await.unwrap().assert_status(409);
    let path = format!("cms-entries/{second}");
    app.call(session.request(
        "PATCH",
        &path,
        json!({"section_id":null,"related_id":null,"versions":{second.to_string():1}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    app.call(remove()).await.unwrap().assert_ok();
    app.call(link(third)).await.unwrap().assert_ok();
    let record = app
        .call(session.request("GET", &format!("cms-entries/{first}"), json!({})))
        .await
        .unwrap();
    assert_eq!(record.json()["data"]["related_id"], third);
    assert_eq!(record.json()["data"]["revision"], 2);
}

#[tokio::test]
async fn restore_revalidates_references_and_appends_a_new_revision_atomically() {
    let mut app = Box::pin(site()).await;
    let session = editor(&mut app).await;
    let model = create(&mut app, &session,"cms-models",json!({
        "title":"Stories","handle":"story","attributes":[{"handle":"rank","label":"Rank","kind":"integer"}]
    })).await;
    let folder = create(
        &mut app,
        &session,
        "cms-sections",
        json!({"title":"Stories","parent_id":0}),
    )
    .await;
    let id = create(
        &mut app,
        &session,
        "cms-entries",
        json!({
            "model_id":model,"title":"A","content":"First","section_id":folder,
            "attributes":[{"handle":"rank","field_value":"42"}]
        }),
    )
    .await;
    let path = format!("cms-entries/{id}");
    let restore = |source: i64, current: i64| {
        session.request(
            "POST",
            &format!("{path}/actions/restore"),
            json!({"source_revision":source,"versions":{id.to_string():current}}),
        )
    };
    let detach = |version: i64| {
        session.request("PATCH",&path,json!({"title":"B","section_id":null,"attributes":[],"versions":{id.to_string():version}}))
    };
    app.call(detach(1)).await.unwrap().assert_ok();
    app.call(restore(2, 2)).await.unwrap().assert_status(404);
    app.call(restore(1, 1)).await.unwrap().assert_status(409);
    app.call(restore(1, 2)).await.unwrap().assert_ok();
    let read = || session.request("GET", &path, json!({}));
    let restored = app.call(read()).await.unwrap().json()["data"].clone();
    assert_eq!(restored["revision"], 3);
    assert_eq!(restored["title"], "A");
    assert_eq!(restored["section_id"], folder);
    assert_eq!(restored["attributes"][0]["field_value"], "42");
    app.call(detach(3)).await.unwrap().assert_ok();
    app.call(session.request(
        "DELETE",
        &format!("cms-sections/{folder}"),
        json!({"versions":{folder.to_string():1}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    app.call(restore(1, 4)).await.unwrap().assert_status(422);
    let current = app.call(read()).await.unwrap().json()["data"].clone();
    assert_eq!(current["revision"], 4);
    assert_eq!(current["title"], "B");
    assert_eq!(current["attributes"], json!([]));
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    let revisions = db
        .table("cms_entry_revisions")
        .r#where("entry_id", "=", id)
        .order_by("revision")
        .get_rows()
        .await
        .unwrap();
    assert_eq!(revisions.len(), 4);
    assert_eq!(revisions[2].try_get::<i64>("restored_from").unwrap(), 1);
    assert_eq!(
        revisions[0].try_get::<String>("snapshot").unwrap(),
        revisions[2].try_get::<String>("snapshot").unwrap()
    );
}

#[tokio::test]
async fn review_is_bound_to_the_submitted_snapshot_and_cannot_be_self_approved() {
    let mut app = Box::pin(site()).await;
    let author = editor(&mut app).await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("INSERT INTO users(id,name,email,password) SELECT 2,'Reviewer','review@example.test',password FROM users WHERE id=1",&[]).await.unwrap();
    app.artisan(["admin:user", "2"]).await.assert_successful();
    let reviewer = Client::login(&mut app, "review@example.test").await;
    let model = create(
        &mut app,
        &author,
        "cms-models",
        json!({"title":"Stories","handle":"story"}),
    )
    .await;
    let id = create(
        &mut app,
        &author,
        "cms-entries",
        json!({"model_id":model,"title":"Story","content":"Review me"}),
    )
    .await;
    let submit = |v: i64| {
        author.request(
            "POST",
            &format!("cms-entries/{id}/actions/submit"),
            json!({"versions":{id.to_string():v}}),
        )
    };
    app.call(submit(1)).await.unwrap().assert_ok();
    app.call(submit(2)).await.unwrap().assert_status(409);
    let list = || reviewer.request("GET", "cms-reviews", json!({}));
    let first = app.call(list()).await.unwrap().json()["data"][0]["id"]
        .as_i64()
        .unwrap();
    let approve = |who: &Client, key: i64| {
        who.request(
            "POST",
            &format!("cms-reviews/{key}/actions/publish"),
            json!({"versions":{key.to_string():1}}),
        )
    };
    app.call(approve(&author, first))
        .await
        .unwrap()
        .assert_status(404);
    let reject = |reason: &str| {
        reviewer.request(
            "POST",
            &format!("cms-reviews/{first}/actions/reject"),
            json!({"versions":{first.to_string():1},"reason":reason}),
        )
    };
    app.call(reject(" ")).await.unwrap().assert_status(422);
    app.call(reject("Needs edits")).await.unwrap().assert_ok();
    let status = app
        .call(author.request("GET", &format!("cms-entries/{id}?blocks=1"), json!({})))
        .await
        .unwrap();
    assert!(status.json()["blocks"].to_string().contains("Needs edits"));
    let edit = |version: i64, body: &str| {
        author.request(
            "PATCH",
            &format!("cms-entries/{id}"),
            json!({"content":body,"versions":{id.to_string():version}}),
        )
    };
    app.call(edit(2, "Reviewed")).await.unwrap().assert_ok();
    app.call(submit(3)).await.unwrap().assert_ok();
    app.call(edit(4, "Private")).await.unwrap().assert_ok();
    let pending = app.call(list()).await.unwrap().json()["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["review_state"] == "pending")
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    let detail = app
        .call(reviewer.request("GET", &format!("cms-reviews/{pending}?blocks=1"), json!({})))
        .await
        .unwrap()
        .json();
    assert!(detail["blocks"].to_string().contains("Reviewed"));
    assert!(!detail.to_string().contains("Private"));
    app.call(approve(&reviewer, pending))
        .await
        .unwrap()
        .assert_ok();
    app.call(approve(&reviewer, pending))
        .await
        .unwrap()
        .assert_status(409);
    let row = db
        .table("cms_entry_revisions")
        .r#where("review_state", "=", "published")
        .first_row()
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.try_get::<i64>("revision").unwrap(), 4);
    assert_eq!(row.try_get::<i64>("reviewer_id").unwrap(), 2);
    assert_eq!(
        serde_json::from_str::<Value>(&row.try_get::<String>("snapshot").unwrap()).unwrap()["content"],
        "Reviewed"
    );
    app.get(&format!("/api/v1/cms/entries/{id}"))
        .await
        .unwrap()
        .assert_status(404);
}

#[tokio::test]
async fn schedule_rejects_early_publication_and_clears_authorization_on_cancel() {
    let mut app = Box::pin(site()).await;
    let author = editor(&mut app).await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("INSERT INTO users(id,name,email,password) SELECT 2,'Reviewer','review@example.test',password FROM users WHERE id=1",&[]).await.unwrap();
    app.artisan(["admin:user", "2"]).await.assert_successful();
    let reviewer = Client::login(&mut app, "review@example.test").await;
    let model = create(
        &mut app,
        &author,
        "cms-models",
        json!({"title":"Stories","handle":"story"}),
    )
    .await;
    let id = create(
        &mut app,
        &author,
        "cms-entries",
        json!({"model_id":model,"title":"Story","content":"Original"}),
    )
    .await;
    let submit = |version: i64| {
        author.request(
            "POST",
            &format!("cms-entries/{id}/actions/submit"),
            json!({"versions":{id.to_string():version}}),
        )
    };
    app.call(submit(1)).await.unwrap().assert_ok();
    let key = app
        .call(reviewer.request("GET", "cms-reviews", json!({})))
        .await
        .unwrap()
        .json()["data"][0]["id"]
        .as_i64()
        .unwrap();
    let action = |name: &str, v: i64, mut body: Value| {
        body["versions"] = json!({key.to_string():v});
        reviewer.request("POST", &format!("cms-reviews/{key}/actions/{name}"), body)
    };
    let later = json!({"publish_at":"2099-01-01T00:00:00Z"});
    app.call(action(
        "schedule",
        1,
        json!({"publish_at":"2000-01-01T00:00:00Z"}),
    ))
    .await
    .unwrap()
    .assert_status(422);
    app.call(action("schedule", 1, later.clone()))
        .await
        .unwrap()
        .assert_ok();
    app.call(submit(2)).await.unwrap().assert_status(409);
    app.call(action("publish", 2, json!({})))
        .await
        .unwrap()
        .assert_status(409);
    app.call(action(
        "schedule",
        2,
        json!({"publish_at":"2099-03-01T00:00:00Z"}),
    ))
    .await
    .unwrap()
    .assert_ok();
    app.call(action("cancel", 2, json!({})))
        .await
        .unwrap()
        .assert_status(409);
    app.call(action("cancel", 3, json!({})))
        .await
        .unwrap()
        .assert_ok();
    let row = db
        .table("cms_entry_revisions")
        .r#where("id", "=", key)
        .first_row()
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.try_get::<String>("review_state").unwrap(), "pending");
    assert!(
        row.try_get::<Option<String>>("publication_context")
            .unwrap()
            .is_none()
    );
    assert!(
        row.try_get::<Option<String>>("publish_at")
            .unwrap()
            .is_none()
    );
    app.call(action("publish", 3, json!({})))
        .await
        .unwrap()
        .assert_status(409);
    app.call(action("schedule", 4, later))
        .await
        .unwrap()
        .assert_ok();
    app.call(action("publish", 5, json!({})))
        .await
        .unwrap()
        .assert_status(409);
}

#[tokio::test]
async fn web_pages_and_news_use_approved_plain_text_and_registered_layouts_only() {
    let mut app = Box::pin(configured_site::<true>()).await;
    let author = editor(&mut app).await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("INSERT INTO users(id,name,email,password) SELECT 2,'Reviewer','review@example.test',password FROM users WHERE id=1",&[]).await.unwrap();
    app.artisan(["admin:user", "2"]).await.assert_successful();
    let reviewer = Client::login(&mut app, "review@example.test").await;
    let model = create(
        &mut app,
        &author,
        "cms-models",
        json!({"title":"News","handle":"news"}),
    )
    .await;
    let section = create(
        &mut app,
        &author,
        "cms-sections",
        json!({"title":"Stories","parent_id":0,"layout":"cards"}),
    )
    .await;
    app.call(author.request(
        "PATCH",
        &format!("cms-sections/{section}"),
        json!({"layout":"../secret","versions":{section.to_string():1}}),
    ))
    .await
    .unwrap()
    .assert_status(422);
    for slug in [Some("about-us"), None] {
        let draft = json!({"model_id":model,"title":"News <script>","content":"{{ 6 * 7 }} <script>","page_slug":slug,"section_id":section});
        let entry = create(&mut app, &author, "cms-entries", draft.clone()).await;
        let path = if let Some(slug) = slug {
            app.call(author.request("POST", "cms-entries", draft))
                .await
                .unwrap()
                .assert_status(422);
            format!("/cms/pages/{slug}")
        } else {
            format!("/cms/entries/{entry}")
        };
        app.get(&path).await.unwrap().assert_status(404);
        app.call(author.request(
            "POST",
            &format!("cms-entries/{entry}/actions/submit"),
            json!({"versions":{entry.to_string():1}}),
        ))
        .await
        .unwrap()
        .assert_ok();
        let key = db
            .table("cms_entry_revisions")
            .r#where("entry_id", "=", entry)
            .r#where("review_state", "=", "pending")
            .first_row()
            .await
            .unwrap()
            .unwrap()
            .try_get::<i64>("id")
            .unwrap();
        app.call(reviewer.request(
            "POST",
            &format!("cms-reviews/{key}/actions/publish"),
            json!({"versions":{key.to_string():1}}),
        ))
        .await
        .unwrap()
        .assert_ok();
        app.get(&path)
            .await
            .unwrap()
            .assert_ok()
            .assert_see_html("{{ 6 * 7 }} &lt;script&gt;")
            .assert_dont_see_html("<script>");
        let feed = format!("/cms/sections/{section}");
        if slug.is_none() {
            app.get(&feed)
                .await
                .unwrap()
                .assert_ok()
                .assert_see_html("class=\"cards\"")
                .assert_see_html("News &lt;script&gt;");
        } else {
            app.get(&feed).await.unwrap().assert_status(404);
        }
        app.call(reviewer.request(
            "POST",
            &format!("cms-reviews/{key}/actions/withdraw"),
            json!({"versions":{key.to_string():2}}),
        ))
        .await
        .unwrap()
        .assert_ok();
        app.get(&path).await.unwrap().assert_status(404);
    }
}

#[tokio::test]
async fn contact_pages_only_publish_reviewed_safe_links_and_keep_other_fields_private() {
    let mut app = Box::pin(configured_site::<true>()).await;
    let author = editor(&mut app).await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("INSERT INTO users(id,name,email,password) SELECT 2,'Reviewer','contact@example.test',password FROM users WHERE id=1",&[]).await.unwrap();
    app.artisan(["admin:user", "2"]).await.assert_successful();
    let reviewer = Client::login(&mut app, "contact@example.test").await;
    let fields: Vec<_> = ["email", "phone", "address", "note"]
        .iter()
        .map(|key| json!({"handle":key,"kind":"text","label":key}))
        .collect();
    let model = create(
        &mut app,
        &author,
        "cms-models",
        json!({"title":"Office","handle":"office","attributes":fields}),
    )
    .await;
    let draft = |email: &str| {
        json!({
            "model_id":model,"page_layout":"contact","page_slug":"contact","title":"Contact","content":"Visit",
            "attributes":[{"handle":"email","field_value":email},{"handle":"phone","field_value":"+12025550123"},{"handle":"address","field_value":"<b>Street</b>"},{"handle":"note","field_value":"Private note"}]
        })
    };
    for email in [
        "javascript:alert(1)",
        "x@example.test?cc=b@example.test",
        "a%0Ab@example.test",
    ] {
        app.call(author.request("POST", "cms-entries", draft(email)))
            .await
            .unwrap()
            .assert_status(422);
    }
    let mut valid = draft("help+web@example.test");
    valid["page_slug"] = Value::Null;
    app.call(author.request("POST", "cms-entries", valid))
        .await
        .unwrap()
        .assert_status(422);
    let key = create(
        &mut app,
        &author,
        "cms-entries",
        draft("help+web@example.test"),
    )
    .await;
    let entry = format!("cms-entries/{key}");
    let preview = app
        .call(author.request("GET", &format!("{entry}?blocks=1"), json!({})))
        .await
        .unwrap();
    let blocks = preview.json()["blocks"].to_string();
    assert!(blocks.contains("mailto:help+web@example.test"));
    assert!(!blocks.contains("Private note"));
    let url = "/cms/pages/contact";
    app.get(url).await.unwrap().assert_status(404);
    let versions = json!({"versions":{key.to_string():1}});
    app.call(author.request("POST", &format!("{entry}/actions/submit"), versions))
        .await
        .unwrap()
        .assert_ok();
    let list = app
        .call(reviewer.request("GET", "cms-reviews", json!({})))
        .await
        .unwrap();
    let review = list.json()["data"][0]["id"].as_i64().unwrap();
    let preview = app
        .call(reviewer.request("GET", &format!("cms-reviews/{review}?blocks=1"), json!({})))
        .await
        .unwrap();
    assert!(
        preview.json()["blocks"]
            .to_string()
            .contains("tel:+12025550123")
    );
    assert!(!preview.json().to_string().contains("Private note"));
    app.call(author.request("PATCH",&entry,json!({"versions":{key.to_string():2},"attributes":[{"handle":"phone","field_value":"javascript:alert(1)"}]}))).await.unwrap().assert_status(422);
    app.call(author.request("PATCH",&entry,json!({"versions":{key.to_string():2},"attributes":[{"handle":"phone","field_value":"+12025550999"}]}))).await.unwrap().assert_ok();
    app.call(reviewer.request(
        "POST",
        &format!("cms-reviews/{review}/actions/publish"),
        json!({"versions":{review.to_string():1}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    app.get(url)
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("href=\"mailto:help+web@example.test\"")
        .assert_see_html("href=\"tel:+12025550123\"")
        .assert_see_html("&lt;b&gt;Street&lt;/b&gt;")
        .assert_dont_see_html("12025550999")
        .assert_dont_see_html("Private note");

    // 联系方式允许只填一项，模板不能读取不存在的键。
    app.call(author.request(
        "POST",
        &format!("{entry}/actions/submit"),
        json!({"versions":{key.to_string():3}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    let next = db
        .table("cms_entry_revisions")
        .r#where("entry_id", "=", key)
        .r#where("review_state", "=", "pending")
        .first_row()
        .await
        .unwrap()
        .unwrap()
        .try_get::<i64>("id")
        .unwrap();
    app.call(reviewer.request(
        "POST",
        &format!("cms-reviews/{next}/actions/publish"),
        json!({"versions":{next.to_string():1}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    app.get(url)
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("tel:+12025550999")
        .assert_dont_see_html("mailto:")
        .assert_dont_see_html("Street");
}

#[tokio::test]
async fn jobs_filter_the_approved_window_before_listing_and_keep_notes_private() {
    let mut app = Box::pin(configured_site::<true>()).await;
    let author = editor(&mut app).await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("INSERT INTO users(id,name,email,password) SELECT 2,'Reviewer','jobs@example.test',password FROM users WHERE id=1",&[]).await.unwrap();
    app.artisan(["admin:user", "2"]).await.assert_successful();
    let reviewer = Client::login(&mut app, "jobs@example.test").await;
    let model = create(
        &mut app,
        &author,
        "cms-models",
        json!({
            "title":"Careers","handle":"careers","attributes":[
                {"handle":"location","label":"Office","kind":"text"},
                {"handle":"opens_at","label":"From","kind":"datetime"},
                {"handle":"closes_at","label":"Until","kind":"datetime"},
                {"handle":"notes","label":"Notes","kind":"text"}
            ]
        }),
    )
    .await;
    let job = |opens: &str, closes: &str| {
        json!({
            "model_id":model,"page_layout":"job","title":"Developer","content":"Join us",
            "attributes":[{"handle":"location","field_value":"West <Team>"},
                          {"handle":"opens_at","field_value":opens},{"handle":"closes_at","field_value":closes},
                          {"handle":"notes","field_value":"HR ONLY"}]
        })
    };
    let past = "2000-01-01T00:00:00Z";
    let future = "2099-12-31T23:59:59Z";
    let mut page = job(past, future);
    page["page_slug"] = json!("careers");
    let mut missing = job(past, future);
    missing["attributes"].as_array_mut().unwrap().remove(0);
    for invalid in [
        job(future, past),
        job(past, past),
        job("2000-02-30T00:00:00Z", future),
        page,
        missing,
    ] {
        app.call(author.request("POST", "cms-entries", invalid))
            .await
            .unwrap()
            .assert_status(422);
    }
    for (from, until, visible) in [
        (past, future, true),
        (past, "2001-01-01T00:00:00Z", false),
        ("2090-01-01T00:00:00Z", future, false),
    ] {
        let key = create(&mut app, &author, "cms-entries", job(from, until)).await;
        let url = format!("/cms/entries/{key}");
        app.get(&url).await.unwrap().assert_status(404);
        app.call(author.request(
            "POST",
            &format!("cms-entries/{key}/actions/submit"),
            json!({"versions":{key.to_string():1}}),
        ))
        .await
        .unwrap()
        .assert_ok();
        let rows = app
            .call(reviewer.request("GET", "cms-reviews?filter[review_state]=pending", json!({})))
            .await
            .unwrap()
            .json();
        let id = rows["data"][0]["id"].as_i64().unwrap();
        let preview = app
            .call(reviewer.request("GET", &format!("cms-reviews/{id}?blocks=1"), json!({})))
            .await
            .unwrap()
            .json();
        assert!(preview["blocks"].to_string().contains(until));
        assert!(!preview.to_string().contains("HR ONLY"));
        app.call(reviewer.request(
            "POST",
            &format!("cms-reviews/{id}/actions/publish"),
            json!({"versions":{id.to_string():1}}),
        ))
        .await
        .unwrap()
        .assert_ok();
        let response = app.get(&url).await.unwrap();
        if visible {
            response
                .assert_ok()
                .assert_see_html("West &lt;Team&gt;")
                .assert_see_html(until)
                .assert_dont_see_html("HR ONLY");
        } else {
            response.assert_status(404);
            app.get("/cms")
                .await
                .unwrap()
                .assert_ok()
                .assert_dont_see_html(&url);
        }
    }
    app.get("/cms")
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("Developer");
}

async fn media_site() -> (TestApp, Client, Client) {
    let (app, author, reviewer) = Box::pin(review_site::<false>()).await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("INSERT INTO admin_media(id,user_id,name,path,mime,bytes) VALUES (1,1,'guide.png','one.png','image/png',20),(2,1,'note.pdf','two.pdf','application/pdf',10),(3,2,'other.png','three.png','image/png',30)",&[]).await.unwrap();

    (app, author, reviewer)
}

async fn review_site<const EXTERNAL: bool>() -> (TestApp, Client, Client) {
    translation_site::<EXTERNAL, false>().await
}

async fn translation_site<const EXTERNAL: bool, const API: bool>() -> (TestApp, Client, Client) {
    section_site::<EXTERNAL, API>(Vec::new()).await
}

async fn section_site<const EXTERNAL: bool, const API: bool>(
    providers: Vec<Box<dyn openrust::support::ServiceProvider>>,
) -> (TestApp, Client, Client) {
    let mut app = Box::pin(site_on::<true, EXTERNAL, API>(providers)).await;
    let author = editor(&mut app).await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("INSERT INTO users(id,name,email,password) SELECT 2,'Reviewer','contact@example.test',password FROM users WHERE id=1",&[]).await.unwrap();
    app.artisan(["admin:user", "2"]).await.assert_successful();
    let reviewer = Client::login(&mut app, "contact@example.test").await;

    (app, author, reviewer)
}

#[tokio::test]
async fn downloads_require_a_live_approved_revision_and_exclude_private_files() {
    let (mut app, author, reviewer) = media_site().await;
    let model = create(&mut app,&author,"cms-models",json!({"title":"Documents","handle":"documents","attributes":[{"handle":"note","label":"Note","kind":"text"}]})).await;
    let draft = |id: i64| json!({"title":"Guide","model_id":model,"page_layout":"download","content":"Files","attachment_ids":[2],"download_ids":[id]});
    for invalid in [2, 3] {
        app.call(author.request("POST", "cms-entries", draft(invalid)))
            .await
            .unwrap()
            .assert_status(422);
    }
    let key = create(&mut app, &author, "cms-entries", draft(1)).await;
    let entry = format!("cms-entries/{key}");
    let url = format!("/cms/entries/{key}");
    let link = format!("{url}/revisions/2/downloads/1");
    app.call(author.request(
        "POST",
        &format!("{entry}/actions/submit"),
        json!({"versions":{key.to_string():1}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    app.get(&link).await.unwrap().assert_status(404);
    let list = app
        .call(reviewer.request("GET", "cms-reviews", json!({})))
        .await
        .unwrap();
    let review = list.json()["data"][0]["id"].as_i64().unwrap();
    let action = |name: &str, version: i64| {
        reviewer.request(
            "POST",
            &format!("cms-reviews/{review}/actions/{name}"),
            json!({"versions":{review.to_string():version}}),
        )
    };
    app.call(action("publish", 1)).await.unwrap().assert_ok();
    app.call(author.request(
        "PATCH",
        &entry,
        json!({"versions":{key.to_string():2},"page_layout":"standard","download_ids":[]}),
    ))
    .await
    .unwrap()
    .assert_ok();
    app.get(&url)
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html(&link)
        .assert_see_html("guide.png")
        .assert_dont_see_html("note.pdf");
    for denied in [
        "2/downloads/2",
        "2/downloads/3",
        "1/downloads/1",
        "2/downloads/01",
    ] {
        app.get(&format!("{url}/revisions/{denied}"))
            .await
            .unwrap()
            .assert_status(404);
    }
    app.call(author.request("DELETE", "media/1", json!({})))
        .await
        .unwrap()
        .assert_status(409);
    app.call(action("withdraw", 2)).await.unwrap().assert_ok();
    app.get(&link).await.unwrap().assert_status(404);
    app.get(&url).await.unwrap().assert_status(404);
}

async fn publish(app: &mut TestApp, author: &Client, reviewer: &Client, key: i64) -> i64 {
    publish_revision(app, author, reviewer, key, 1).await
}

async fn publish_revision(
    app: &mut TestApp,
    author: &Client,
    reviewer: &Client,
    key: i64,
    version: i64,
) -> i64 {
    app.call(author.request(
        "POST",
        &format!("cms-entries/{key}/actions/submit"),
        json!({"versions":{key.to_string():version}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    let list = app
        .call(reviewer.request("GET", "cms-reviews?filter[review_state]=pending", json!({})))
        .await
        .unwrap();
    let review = list.json()["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["review_state"] == "pending")
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    app.call(reviewer.request(
        "POST",
        &format!("cms-reviews/{review}/actions/publish"),
        json!({"versions":{review.to_string():1}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    review
}

#[tokio::test]
async fn public_cases_resolve_only_live_products_and_never_show_private_specs() {
    let (mut app, author, reviewer) = media_site().await;
    let model = create(
        &mut app,
        &author,
        "cms-models",
        json!({"title":"Catalog","handle":"catalog","attributes":[
            {"handle":"public_spec_size","label":"Size","kind":"text"},
            {"handle":"note","label":"Note","kind":"text"}
        ]}),
    )
    .await;
    let draft = |id: i64| json!({"title":"North","model_id":model,"page_layout":"product","content":"Chair","gallery_ids":[id],"attributes":[{"handle":"public_spec_size","field_value":"<small>"},{"handle":"note","field_value":"Wholesale"}]});
    for invalid in [2, 3] {
        app.call(author.request("POST", "cms-entries", draft(invalid)))
            .await
            .unwrap()
            .assert_status(422);
    }
    let mut empty = draft(1);
    empty["attributes"] = json!([]);
    app.call(author.request("POST", "cms-entries", empty))
        .await
        .unwrap()
        .assert_status(422);
    let id = create(&mut app, &author, "cms-entries", draft(1)).await;
    let url = format!("/cms/entries/{id}");
    let img = format!("{url}/revisions/2/gallery/1");
    let case = json!({"title":"Example","model_id":model,"page_layout":"case","content":"Details","related_id":id});
    app.call(author.request("POST", "cms-entries", case.clone()))
        .await
        .unwrap()
        .assert_status(422);
    let review = publish(&mut app, &author, &reviewer, id).await;
    app.get(&url)
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html(&img)
        .assert_see_html("&lt;small&gt;")
        .assert_dont_see_html("Wholesale")
        .assert_dont_see_html("guide.png");
    app.get(&format!("{url}/revisions/2/downloads/1"))
        .await
        .unwrap()
        .assert_status(404);
    let key = create(&mut app, &author, "cms-entries", case).await;
    publish(&mut app, &author, &reviewer, key).await;
    let example = format!("/cms/entries/{key}");
    app.get(&example)
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html(&url)
        .assert_see_html("North");
    app.call(reviewer.request(
        "POST",
        &format!("cms-reviews/{review}/actions/withdraw"),
        json!({"versions":{review.to_string():2}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    app.get(&img).await.unwrap().assert_status(404);
    app.get(&example)
        .await
        .unwrap()
        .assert_ok()
        .assert_dont_see_html(&url)
        .assert_dont_see_html("North");
}

#[tokio::test]
async fn navigation_is_area_scoped_and_prunes_branches_when_publication_ends() {
    let (mut app, author, reviewer) = media_site().await;
    let model = create(
        &mut app,
        &author,
        "cms-models",
        json!({"title":"About","handle":"about"}),
    )
    .await;
    let entry = create(
        &mut app,
        &author,
        "cms-entries",
        json!({"model_id":model,"title":"Information","page_slug":"about","content":"New site"}),
    )
    .await;
    let item = json!({"title":"Meet <team>","entry_id":entry,"visible":true});
    app.call(author.request("POST", "cms-header", item.clone()))
        .await
        .unwrap()
        .assert_status(422);
    let review = publish(&mut app, &author, &reviewer, entry).await;
    app.call(reviewer.request("POST", "cms-header", item.clone()))
        .await
        .unwrap()
        .assert_status(422);
    let root = create(
        &mut app,
        &author,
        "cms-header",
        json!({"title":"Company","visible":true}),
    )
    .await;
    let group = create(
        &mut app,
        &author,
        "cms-header",
        json!({"title":"Profiles","visible":true,"parent_id":root}),
    )
    .await;
    let mut link = item;
    link["parent_id"] = json!(group);
    app.call(author.request("POST", "cms-footer", link.clone()))
        .await
        .unwrap()
        .assert_status(422);
    let leaf = create(&mut app, &author, "cms-header", link).await;
    let footer = create(
        &mut app,
        &author,
        "cms-footer",
        json!({"title":"Contact link","entry_id":entry,"visible":true}),
    )
    .await;
    app.call(author.request(
        "PATCH",
        &format!("cms-header/{root}"),
        json!({"parent_id":leaf,"versions":{root.to_string():1}}),
    ))
    .await
    .unwrap()
    .assert_status(422);
    app.call(author.request(
        "PATCH",
        &format!("cms-footer/{leaf}"),
        json!({"visible":false,"versions":{leaf.to_string():1}}),
    ))
    .await
    .unwrap()
    .assert_status(404);
    app.call(author.request(
        "POST",
        "cms-footer",
        json!({"title":"Wrong","visible":true,"url":"javascript:void(0)"}),
    ))
    .await
    .unwrap()
    .assert_status(422);
    app.get("/cms")
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("Meet &lt;team&gt;")
        .assert_see_html("Contact link")
        .assert_see_html("/cms/pages/about")
        .assert_see_html("<summary>Profiles</summary>");
    app.call(author.request(
        "PATCH",
        &format!("cms-footer/{footer}"),
        json!({"visible":false,"versions":{footer.to_string():1}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    app.get("/cms/pages/about")
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("Company")
        .assert_dont_see_html("Contact link");
    app.call(reviewer.request(
        "POST",
        &format!("cms-reviews/{review}/actions/withdraw"),
        json!({"versions":{review.to_string():2}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    app.get("/cms")
        .await
        .unwrap()
        .assert_ok()
        .assert_dont_see_html("Company")
        .assert_dont_see_html("/cms/pages/about");
}

#[path = "sections/delivery.rs"]
mod delivery;

#[path = "sections/forms.rs"]
mod forms;
