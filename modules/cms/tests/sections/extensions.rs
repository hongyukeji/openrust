//! 独立消费者只使用公开入口，两个应用读取同一临时库，不共享注册表。
use super::*;
use module_cms::extensions::{FieldType, RegistrationError, Registry};
use openrust::{
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};

struct Code(bool);
impl FieldType for Code {
    fn validate(&self, text: &str) -> bool {
        text.len() == 6 && text.bytes().all(|c| c.is_ascii_digit())
    }
    fn public_value(&self, text: &str) -> Option<String> {
        self.0.then(|| format!("****{}", &text[4..]))
    }
}
pub(super) struct PublicApi(pub(super) Option<std::path::PathBuf>);
impl ServiceProvider for PublicApi {
    fn config(
        &self,
        config: &dyn openrust::contracts::config::Repository,
        _: &openrust::config::Environment,
    ) -> ProviderResult {
        config.set("cms.public_api", json!(true))?;
        if let Some(path) = &self.0 {
            config.set("database.connections.test.database", json!(path))?;
        }
        Ok(())
    }
}

struct Editorial;
impl ServiceProvider for Editorial {
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            let registry = app.make::<Registry>().await?;
            registry.register_field("code", Code(false))?;
            registry.register_field("private_code", Code(false))?;
            registry.replace_field("code", Code(true))?;
            Ok(())
        })
    }
}

#[tokio::test]
async fn custom_fields_are_scoped_and_preserve_only_reviewed_public_projections() {
    let mut app = Box::pin(test_site::<false>(vec![
        Box::new(PublicApi(None)),
        Box::new(Editorial),
    ]))
    .await;
    let author = editor(&mut app).await;
    let registry = app.app().make::<Registry>().await.unwrap();
    assert!(matches!(
        registry.register_field("code", Code(false)),
        Err(RegistrationError::Duplicate(_))
    ));
    assert!(matches!(
        registry.replace_field("missing", Code(false)),
        Err(RegistrationError::Missing(_))
    ));
    for invalid in ["", "text", "bad.key", "bad/key", "CUSTOM"] {
        assert!(matches!(
            registry.register_field(invalid, Code(true)),
            Err(RegistrationError::Invalid(_))
        ));
    }
    let definition = |handle: &str, key: &str| {
        json!({"title":"Codes","handle":"codes","attributes":[
            {"handle":handle,"label":"Code","kind":"custom","extension":key,"is_required":true},
            {"handle":"other","label":"Internal","kind":"custom","extension":"private_code"}
        ]})
    };
    for (name, key) in [
        ("email", "code"),
        ("public_spec_secret", "code"),
        ("code", "missing"),
    ] {
        app.call(author.request("POST", "cms-models", definition(name, key)))
            .await
            .unwrap()
            .assert_status(422);
    }
    let model = create(
        &mut app,
        &author,
        "cms-models",
        definition("serial", "code"),
    )
    .await;
    let get_model = || author.request("GET", &format!("cms-models/{model}"), json!({}));
    let saved = app.call(get_model()).await.unwrap().json()["data"].clone();
    assert_eq!(saved["attributes"][0]["extension"], "code");
    let mut change = saved["attributes"].clone();
    change[0]["extension"] = json!("private_code");
    app.call(author.request(
        "PATCH",
        &format!("cms-models/{model}"),
        json!({"versions":{model.to_string():1},"attributes":change}),
    ))
    .await
    .unwrap()
    .assert_status(422);
    assert_eq!(app.call(get_model()).await.unwrap().json()["data"], saved);
    let article = |code: &str| {
        json!({"model_id":model,"title":"Codes","content":"Visible","attributes":[
            {"handle":"serial","field_value":code},{"handle":"other","field_value":"987654"}
        ]})
    };
    let invalid = app
        .call(author.request("POST", "cms-entries", article("invalid")))
        .await
        .unwrap();
    invalid.assert_status(422);
    assert!(invalid.json()["errors"]["attributes.0.field_value"].is_array());
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    assert_eq!(db.table("cms_entries").count().await.unwrap(), 0);
    let id = create(&mut app, &author, "cms-entries", article("123456")).await;
    let public = format!("/api/v1/cms/entries/{id}");
    app.get(&public).await.unwrap().assert_status(404);
    db.statement("INSERT INTO users(id,name,email,password) SELECT 2,'Reviewer','review@example.test',password FROM users WHERE id=1",&[]).await.unwrap();
    app.artisan(["admin:user", "2"]).await.assert_successful();
    let reviewer = Client::login(&mut app, "review@example.test").await;
    app.call(author.request(
        "POST",
        &format!("cms-entries/{id}/actions/submit"),
        json!({"versions":{id.to_string():1}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    let review = app
        .call(reviewer.request("GET", "cms-reviews", json!({})))
        .await
        .unwrap()
        .json()["data"][0]["id"]
        .as_i64()
        .unwrap();
    let preview = app
        .call(reviewer.request("GET", &format!("cms-reviews/{review}?blocks=1"), json!({})))
        .await
        .unwrap()
        .json()["blocks"]
        .to_string();
    assert!(
        preview.contains("****56") && !preview.contains("123456") && !preview.contains("987654")
    );
    let approve = |actor: &Client| {
        actor.request(
            "POST",
            &format!("cms-reviews/{review}/actions/publish"),
            json!({"versions":{review.to_string():1}}),
        )
    };
    app.call(approve(&author)).await.unwrap().assert_status(404);
    app.call(approve(&reviewer)).await.unwrap().assert_ok();
    let published = app.get(&public).await.unwrap().json()["data"].clone();
    assert_eq!(published["fields"], json!({"serial":"****56"}));
    assert!(!published.to_string().contains("123456") && !published.to_string().contains("987654"));
    let path = Some(app.root().join("cms.sqlite"));
    let mut disabled = Box::pin(test_site::<false>(vec![Box::new(PublicApi(path.clone()))])).await;
    assert!(
        disabled
            .app()
            .make::<Registry>()
            .await
            .unwrap()
            .field("code")
            .is_none()
    );
    let hidden = disabled.get(&public).await.unwrap();
    hidden.assert_ok();
    assert!(hidden.json()["data"].get("fields").is_none());
    let user = Client::login(&mut disabled, "admin@example.test").await;
    disabled
        .call(user.request("POST", "cms-entries", article("555555")))
        .await
        .unwrap()
        .assert_status(422);
    let record = disabled
        .call(user.request("GET", &format!("cms-entries/{id}"), json!({})))
        .await
        .unwrap();
    assert_eq!(
        record.json()["data"]["attributes"][0]["field_value"],
        "123456"
    );
    let mut enabled = Box::pin(test_site::<false>(vec![
        Box::new(PublicApi(path)),
        Box::new(Editorial),
    ]))
    .await;
    assert_eq!(
        enabled.get(&public).await.unwrap().json()["data"],
        published
    );
}
