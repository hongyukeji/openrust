use std::{collections::BTreeMap, sync::Arc};

use openrust::{
    config::Repository,
    database::{
        DatabaseManager, Value,
        eloquent::{
            Attributes, Model, ModelMetadata, ModelState,
            casts::{AsFluent, AttributeCast},
        },
    },
    support::Fluent,
};
use serde_json::{Value as Json, json};

struct Record(ModelState);

impl Model for Record {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static METADATA: ModelMetadata = ModelMetadata::new("fluent_records")
            .timestamps(None, None)
            .fillable(&["options"]);
        &METADATA
    }

    fn from_state(state: ModelState) -> Self {
        Self(state)
    }

    fn state(&self) -> &ModelState {
        &self.0
    }

    fn state_mut(&mut self) -> &mut ModelState {
        &mut self.0
    }

    fn casts() -> &'static [(&'static str, AttributeCast)] {
        static CASTS: &[(&str, AttributeCast)] = &[("options", AsFluent::cast())];
        CASTS
    }
}

async fn verify(config: Json, id: &str) {
    let settings = Repository::new(BTreeMap::from([(
        "database".into(),
        json!({"default":"models","connections":{"models":config}}),
    )]));
    let manager = DatabaseManager::new(Arc::new(settings), ".");
    let db = manager.connection(None).unwrap();
    db.statement("DROP TABLE IF EXISTS fluent_records", &[])
        .await
        .unwrap();
    db.statement(
        &format!("CREATE TABLE fluent_records (id {id}, options TEXT)"),
        &[],
    )
    .await
    .unwrap();
    let query = || Record::query_on(&db);
    let payload = json!({
        "z": {"enabled": null},
        "z.enabled": "literal",
        "items": [{"name":"first"},{"name":"last"}],
        "indexed": {"0": "item"},
        "empty": {}
    });
    let record = query()
        .create(Attributes::from([("options".into(), Value::Json(payload))]))
        .await
        .unwrap();
    let key = record.get_key().unwrap().clone();
    let mut record = query().find_value_or_fail(&key).await.unwrap();
    let options = record
        .get_value_object::<Fluent>("options")
        .unwrap()
        .unwrap();
    assert!(
        options
            .to_json()
            .unwrap()
            .starts_with(r#"{"z":{"enabled":null},"z.enabled":"literal","#)
    );
    assert_eq!(options.get("z.enabled"), Some(Json::Null));
    assert_eq!(options.value("z.enabled"), Some(&json!("literal")));
    assert!(options.has("z.enabled"));
    assert!(!options.has("z.missing"));
    assert_eq!(options.get("items.*.name"), Some(json!(["first", "last"])));
    assert_eq!(options.get("items.{last}.name"), Some(json!("last")));
    assert_eq!(options.scope("indexed").to_array(), json!(["item"]));
    assert_eq!(options.value("empty"), Some(&json!([])));
    assert!(!record.is_dirty().unwrap());

    record
        .edit_value_object::<Fluent>("options", |options| {
            options.set("items.*.enabled", json!(true)).unwrap();
            let before = options.to_array();
            assert!(options.set(&"path.".repeat(128), json!(true)).is_err());
            assert_eq!(options.to_array(), before);
            Ok(())
        })
        .unwrap();
    assert!(record.is_dirty().unwrap());
    record
        .set_attribute_value("options->z->enabled", true)
        .unwrap();
    assert_eq!(
        record
            .get_value_object::<Fluent>("options")
            .unwrap()
            .unwrap()
            .get("z.enabled"),
        Some(json!(true))
    );
    assert!(record.save().await.unwrap());
    let mut record = query().find_value_or_fail(&key).await.unwrap();
    assert_eq!(
        record.to_array().unwrap()["options"]["items"][1]["enabled"],
        true
    );
    assert_eq!(record.to_array().unwrap()["options"]["z"]["enabled"], true);

    record.set_attribute_value("options", "scalar").unwrap();
    assert!(record.save().await.unwrap());
    let mut record = query().find_value_or_fail(&key).await.unwrap();
    assert!(record.get_value_object::<Fluent>("options").is_err());
    assert!(
        record
            .set_attribute_value("options", Value::Real(f64::NAN))
            .is_err()
    );
    assert!(record.get_value_object::<Fluent>("options").is_err());
    record
        .set_value_object("options", Some(Fluent::default()))
        .unwrap();
    assert!(record.save().await.unwrap());
    let mut record = query().find_value_or_fail(&key).await.unwrap();
    assert_eq!(record.to_array().unwrap()["options"], json!([]));
    record.set_attribute_value("options", Value::Null).unwrap();
    assert!(record.save().await.unwrap());
    let mut record = query().find_value_or_fail(key).await.unwrap();
    assert!(
        record
            .get_value_object::<Fluent>("options")
            .unwrap()
            .is_none()
    );
    assert_eq!(record.get_attribute("options"), Some(&Value::Null));
    db.statement("DROP TABLE fluent_records", &[])
        .await
        .unwrap();
}

#[tokio::test]
async fn fluent_model_cast_on_sqlite() {
    verify(
        json!({"driver":"sqlite","database":":memory:"}),
        "INTEGER PRIMARY KEY",
    )
    .await;
}

#[tokio::test]
async fn fluent_model_cast_on_mysql_8_4() {
    let url = std::env::var("TEST_ELOQUENT_MYSQL_URL").ok();
    assert!(url.is_some() || std::env::var_os("REQUIRE_ELOQUENT_MYSQL").is_none());
    if let Some(url) = url {
        verify(json!({"url":url}), "BIGINT AUTO_INCREMENT PRIMARY KEY").await;
    }
}
