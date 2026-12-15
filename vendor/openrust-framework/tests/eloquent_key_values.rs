use openrust::{
    config::Repository,
    database::{
        Connection, DatabaseError, DatabaseManager, DatabaseResult, Value,
        eloquent::{
            Builder, Model, ModelKeyType, ModelMetadata, ModelState, Scope, casts::Attribute,
        },
        query::FindOr,
    },
};
use serde_json::json;
use std::{collections::BTreeMap, sync::Arc};

struct Item(ModelState);
struct TextItem(ModelState);
struct Visible;
impl Scope<Item> for Visible {
    fn apply(&self, builder: &mut Builder<'_, Item>) -> DatabaseResult<()> {
        builder.r#where("visible", "=", 1);
        Ok(())
    }
}
impl Model for Item {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata = ModelMetadata::new("parity_model_keys").timestamps(None, None);
        &META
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
    fn global_scopes() -> &'static [(&'static str, &'static dyn Scope<Self>)] {
        &[("visible", &Visible)]
    }
    fn attribute(name: &str) -> Option<Attribute> {
        (name == "label").then(|| {
            Attribute::get(|value, _| match value {
                Some(Value::Text(text)) => Ok(text.to_uppercase().into()),
                _ => Ok(Value::Null),
            })
        })
    }
}
struct ValueItem(ModelState);
struct ValueVisible;
impl Scope<ValueItem> for ValueVisible {
    fn apply(&self, builder: &mut Builder<'_, ValueItem>) -> DatabaseResult<()> {
        builder.r#where("visible", "=", 1);
        Ok(())
    }
}
impl Model for ValueItem {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata =
            ModelMetadata::new("parity_model_values").timestamps(None, None);
        &META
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
    fn global_scopes() -> &'static [(&'static str, &'static dyn Scope<Self>)] {
        &[("visible", &ValueVisible)]
    }
    fn attribute(name: &str) -> Option<Attribute> {
        (name == "label").then(|| {
            Attribute::get(|value, _| match value {
                Some(Value::Text(text)) => Ok(text.to_uppercase().into()),
                _ => Ok(Value::Null),
            })
        })
    }
}
impl Model for TextItem {
    type Key = String;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata = ModelMetadata::new("parity_model_text_keys")
            .incrementing(false)
            .timestamps(None, None);
        &META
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
    fn get_key_type(&self) -> ModelKeyType {
        ModelKeyType::String
    }
}
fn connection() -> Connection {
    let config = match std::env::var("TEST_ELOQUENT_PARITY_URL") {
        Ok(url) => json!({"url":url}),
        Err(_) => {
            assert!(std::env::var_os("REQUIRE_ELOQUENT_PARITY").is_none());
            json!({"driver":"sqlite","database":":memory:"})
        }
    };
    DatabaseManager::new(
        Arc::new(Repository::new(BTreeMap::from([(
            "database".into(),
            json!({"default":"test","connections":{"test":config}}),
        )]))),
        ".",
    )
    .connection(None)
    .unwrap()
}
async fn setup() -> Connection {
    setup_table("parity_model_keys").await
}
async fn setup_table(table: &str) -> Connection {
    let db = connection();
    db.statement(&format!("create table {table} (id integer primary key, label varchar(64), visible integer, nullable_value varchar(64))"), &[]).await.unwrap();
    for (id, text, visible) in [(1, "ada", 1), (2, "grace", 1), (3, "hidden", 0)] {
        db.statement(
            &format!("insert into {table} (id,label,visible) values (?,?,?)"),
            &[id.into(), text.into(), visible.into()],
        )
        .await
        .unwrap();
    }
    db
}
async fn ids(query: Builder<'static, Item>) -> Vec<i64> {
    let mut ids: Vec<_> = query
        .get_collection()
        .await
        .unwrap()
        .into_iter()
        .map(|model| match model.get_key().unwrap() {
            Value::Integer(id) => *id,
            other => panic!("整数主键类型错误：{other:?}"),
        })
        .collect();
    ids.sort();
    ids
}

#[tokio::test]
async fn invalid_json_keys_are_not_coerced_or_logged() {
    struct Rejected;
    impl serde::Serialize for Rejected {
        fn serialize<S: serde::Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
            Err(serde::ser::Error::custom("private-field-fixture"))
        }
    }

    let db = setup().await;
    let key = Value::json(Rejected);
    assert!(!format!("{key:?}").contains("private-field-fixture"));
    let mut integers = Item::query_on(&db);
    integers.where_key_not(vec![Value::Integer(1), key.clone()]);
    assert!(integers.get_collection().await.is_err());
    let mut strings = TextItem::query_on(&db);
    strings.where_key(key);
    assert!(strings.get_collection().await.is_err());
}

#[tokio::test]
async fn key_filters_preserve_scalar_list_null_or_groups_and_global_scopes() {
    let db = setup().await;
    let mut query = Item::query_on(&db);
    query.where_key(1);
    assert_eq!(ids(query).await, [1]);
    let mut query = Item::query_on(&db);
    query.where_key([1, 2, 3]);
    assert_eq!(ids(query).await, [1, 2]);
    let mut query = Item::query_on(&db);
    query.where_key(vec![Value::Text("2suffix".into()), Value::Null]);
    assert_eq!(ids(query).await, [2]);
    let mut query = Item::query_on(&db);
    query.where_key_not(vec![1, 3]);
    assert_eq!(ids(query).await, [2]);
    let mut query = Item::query_on(&db);
    query.where_key_not(1);
    assert_eq!(ids(query).await, [2]);
    let mut query = Item::query_on(&db);
    query.where_key(Vec::<Value>::new());
    assert!(ids(query).await.is_empty());
    let mut query = Item::query_on(&db);
    query.where_key_not(Vec::<Value>::new());
    assert_eq!(ids(query).await, [1, 2]);
    let mut query = Item::query_on(&db);
    query.where_key(Value::Null);
    assert!(ids(query).await.is_empty());
    let mut query = Item::query_on(&db);
    query.where_key_not(Value::Null);
    assert_eq!(ids(query).await, [1, 2]);
    let mut query = Item::query_on(&db);
    query.where_key(1).or_where_key([2, 3]);
    assert_eq!(ids(query).await, [1, 2]);
    let mut query = Item::query_on(&db);
    query.where_key(1).or_where_key_not([1, 3]);
    assert_eq!(ids(query).await, [1, 2]);
    let mut query = Item::query_on(&db);
    query.where_key(3).or_where_key(3);
    assert!(ids(query).await.is_empty(), "OR 主键不能绕过全局作用域");
    let mut query = Item::query_on(&db);
    query.where_key(3).or_where_key_not(3);
    assert_eq!(ids(query).await, [1, 2]);
    assert!(Item::query_on(&db).find(1).await.unwrap().is_some());
}

#[tokio::test]
async fn text_keys_cast_scalars_but_preserve_list_strings_and_empty_sets() {
    let db = connection();
    db.statement(
        "create table parity_model_text_keys (id varchar(64) primary key)",
        &[],
    )
    .await
    .unwrap();
    for key in ["", "1", "7", "007", "x' OR 1=1 --"] {
        db.statement(
            "insert into parity_model_text_keys (id) values (?)",
            &[key.into()],
        )
        .await
        .unwrap();
    }
    for (key, expected) in [
        (Value::Integer(7), "7"),
        (Value::Bool(true), "1"),
        (Value::Bool(false), ""),
    ] {
        let mut query = TextItem::query_on(&db);
        query.where_key(key);
        assert_eq!(
            query.first().await.unwrap().unwrap().get_key(),
            Some(&expected.into())
        );
    }
    let mut query = TextItem::query_on(&db);
    query.where_key(["007", "x' OR 1=1 --"]);
    assert_eq!(query.get_collection().await.unwrap().len(), 2);
    let mut query = TextItem::query_on(&db);
    query.where_key_not(["007", "x' OR 1=1 --"]);
    assert_eq!(query.get_collection().await.unwrap().len(), 3);
    let mut query = TextItem::query_on(&db);
    query.where_key(Vec::<Value>::new());
    assert!(query.get_collection().await.unwrap().is_empty());
    let mut query = TextItem::query_on(&db);
    query.where_key_not(Vec::<Value>::new());
    assert_eq!(query.get_collection().await.unwrap().len(), 5);
}

#[tokio::test]
async fn model_fallback_lookup_preserves_hydration_and_global_scopes() {
    let db = setup_table("parity_model_values").await;
    let found = ValueItem::query_on(&db)
        .find_or(1, || async { panic!("查询命中时不执行回调") })
        .await
        .unwrap();
    match found {
        FindOr::<(), _>::Found(model) => {
            assert_eq!(
                model.get_attribute_value("label").unwrap(),
                Some("ADA".into())
            );
        }
        FindOr::Callback(()) => panic!("查询命中却返回回调结果"),
    }
    let hidden = ValueItem::query_on(&db)
        .find_or(3, || async { Ok("hidden") })
        .await
        .unwrap();
    assert!(matches!(hidden, FindOr::Callback("hidden")));
    let mut missing = ValueItem::query_on(&db);
    missing.where_key(99);
    let error = missing
        .first_or(|| async { Err::<(), _>(DatabaseError::RecordNotFound) })
        .await;
    assert!(matches!(error, Err(DatabaseError::RecordNotFound)));
}

#[tokio::test]
async fn single_value_queries_hydrate_accessors_preserve_projection_and_report_cardinality() {
    let db = setup_table("parity_model_values").await;
    let mut query = ValueItem::query_on(&db);
    query.where_key(1);
    assert_eq!(
        query.value("parity_model_values.label").await.unwrap(),
        "ADA".into()
    );
    let mut query = ValueItem::query_on(&db);
    query.where_key(1);
    assert_eq!(query.sole_value("label").await.unwrap(), "ADA".into());
    let mut query = ValueItem::query_on(&db);
    query.where_key(2);
    assert_eq!(query.value_or_fail("label").await.unwrap(), "GRACE".into());
    let mut query = ValueItem::query_on(&db);
    query.where_key(1);
    assert_eq!(
        query.value_or_fail("nullable_value").await.unwrap(),
        Value::Null
    );
    let mut query = ValueItem::query_on(&db);
    query.where_key(99);
    assert_eq!(query.value("label").await.unwrap(), Value::Null);
    for sole in [false, true] {
        let mut query = ValueItem::query_on(&db);
        query.where_key(99);
        let result = if sole {
            query.sole_value("label").await
        } else {
            query.value_or_fail("label").await
        };
        assert!(matches!(
            result,
            Err(DatabaseError::ModelNotFound("parity_model_values"))
        ));
    }
    assert!(matches!(
        ValueItem::query_on(&db).limit(1).sole_value("label").await,
        Err(DatabaseError::MultipleModelsFound {
            table: "parity_model_values",
            count: 2
        })
    ));
    let mut query = ValueItem::query_on(&db).select(["id"]);
    query.where_key(1);
    assert_eq!(
        query.value_or_fail("label").await.unwrap(),
        Value::Null,
        "既有投影不能被单值接口覆盖"
    );
    assert_eq!(
        ValueItem::query_on(&db)
            .order_by_column("id", "desc")
            .value_or_fail("label")
            .await
            .unwrap(),
        "GRACE".into()
    );
    db.statement("drop table parity_model_values", &[])
        .await
        .unwrap();
    assert!(
        ValueItem::query_on(&db)
            .value_or_fail("label")
            .await
            .is_err()
    );
}

fn fixture_value(value: &serde_json::Value) -> Value {
    match value {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(value) => Value::Bool(*value),
        serde_json::Value::Number(value) => Value::Integer(value.as_i64().unwrap()),
        serde_json::Value::String(value) => Value::Text(value.clone()),
        _ => panic!("主键参考只接收标量或列表"),
    }
}
async fn fixture_ids<M: Model>(db: &Connection, case: &serde_json::Value) -> serde_json::Value {
    let mut query = M::query_on(db);
    let method = case["method"].as_str().unwrap();
    if method.starts_with("or") {
        query.r#where(
            "id",
            "=",
            if case["kind"] == "integer" {
                Value::Integer(1)
            } else {
                Value::Text("1".into())
            },
        );
    }
    let input = match &case["input"] {
        serde_json::Value::Array(values) => {
            openrust::database::eloquent::Key::Many(values.iter().map(fixture_value).collect())
        }
        value => openrust::database::eloquent::Key::Scalar(fixture_value(value)),
    };
    match method {
        "whereKey" => query.where_key(input),
        "whereKeyNot" => query.where_key_not(input),
        "orWhereKey" => query.or_where_key(input),
        "orWhereKeyNot" => query.or_where_key_not(input),
        _ => panic!("未知主键方法"),
    };
    serde_json::Value::Array(
        query
            .order_by_column("id", "asc")
            .get_collection()
            .await
            .unwrap()
            .into_iter()
            .map(|model| match model.get_key().unwrap() {
                Value::Integer(value) => json!(value),
                Value::Text(value) => json!(value),
                value => panic!("参考主键类型错误：{value:?}"),
            })
            .collect(),
    )
}

#[tokio::test]
async fn sqlite_key_and_model_value_results_match_181_fixed_php_cases() {
    // 固定上游参考使用真实 PDO SQLite；本用例不冒充外部驱动验收。
    let db=DatabaseManager::new(Arc::new(Repository::new(BTreeMap::from([("database".into(),json!({"default":"reference","connections":{"reference":{"driver":"sqlite","database":":memory:"}}}))]))),".").connection(None).unwrap();
    db.statement("create table parity_model_keys (id integer primary key, label varchar(64), visible integer, nullable_value varchar(64))", &[]).await.unwrap();
    for (id, label, visible) in [(1, "ada", 1), (2, "grace", 1), (3, "hidden", 0)] {
        db.statement(
            "insert into parity_model_keys (id,label,visible) values (?,?,?)",
            &[id.into(), label.into(), visible.into()],
        )
        .await
        .unwrap();
    }
    db.statement(
        "create table parity_model_text_keys (id varchar(64) primary key)",
        &[],
    )
    .await
    .unwrap();
    for key in ["", "1", "7", "007", "x' OR 1=1 --"] {
        db.statement(
            "insert into parity_model_text_keys (id) values (?)",
            &[key.into()],
        )
        .await
        .unwrap();
    }
    let reference: serde_json::Value =
        serde_json::from_str(include_str!("reference/eloquent-key-values.json")).unwrap();
    assert_eq!(reference["keys"].as_array().unwrap().len(), 136);
    for case in reference["keys"].as_array().unwrap() {
        let result = if case["kind"] == "integer" {
            fixture_ids::<Item>(&db, case).await
        } else {
            fixture_ids::<TextItem>(&db, case).await
        };
        assert_eq!(result, case["ids"], "{case}");
    }
    assert_eq!(reference["values"].as_array().unwrap().len(), 45);
    for case in reference["values"].as_array().unwrap() {
        let mut query = Item::query_on(&db).order_by_column("id", "asc");
        if !case["id"].is_null() {
            query.where_key(fixture_value(&case["id"]));
        }
        let column = case["column"].as_str().unwrap();
        let result = match case["method"].as_str().unwrap() {
            "value" => query.value(column).await,
            "soleValue" => query.sole_value(column).await,
            "valueOrFail" => query.value_or_fail(column).await,
            _ => panic!("未知单值方法"),
        };
        let result = match result {
            Ok(Value::Null) => json!({"ok":null}),
            Ok(Value::Text(value)) => json!({"ok":value}),
            Err(DatabaseError::ModelNotFound(_)) => json!({"error":"ModelNotFound"}),
            Err(DatabaseError::MultipleModelsFound { count, .. }) => {
                json!({"error":"MultipleModelsFound","count":count})
            }
            other => panic!("参考返回未覆盖：{other:?}"),
        };
        assert_eq!(result, case["result"], "{case}");
    }
}
