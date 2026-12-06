use std::{collections::BTreeMap, path::Path};

use openrust::{
    config::{ConfigError, Environment},
    database::{
        Connection, DatabaseResult, Db, Value,
        eloquent::{Model, ModelMetadata, ModelState, NamedRelations, relations::HasMany},
    },
    foundation::Application,
};
use serde_json::{Value as Json, json};

struct Probe(ModelState);
struct ProbeChild(ModelState);
struct ReportingProbe(ModelState);
struct RuntimeProbe(ModelState);

macro_rules! probe {
    ($model:ident, $metadata:expr $(, $hook:item)*) => {
        impl Model for $model {
            type Key = i64;
            type Create = openrust::database::eloquent::CreateBuilder<Self>;

            fn metadata() -> &'static ModelMetadata {
                static METADATA: ModelMetadata = $metadata.timestamps(None, None);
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

            $($hook)*
        }
    };
}

probe!(
    Probe,
    ModelMetadata::new("model_connection_probes"),
    fn named_relations() -> NamedRelations<Self> {
        NamedRelations::default().nested("children", || {
            HasMany::<Self, ProbeChild>::new("id", "parent_id")
        })
    }
);
probe!(ProbeChild, ModelMetadata::new("model_connection_children"));
probe!(
    ReportingProbe,
    ModelMetadata::new("model_connection_probes").connection("reporting")
);
probe!(
    RuntimeProbe,
    ModelMetadata::new("model_connection_probes"),
    fn get_connection(&self) -> DatabaseResult<Connection> {
        Db::connection(Some("reporting"))
    }
);

fn settings(_: &Path, _: &Environment) -> Result<BTreeMap<String, Json>, ConfigError> {
    let connection = |key| match std::env::var(key) {
        Ok(url) => json!({"url": url}),
        Err(std::env::VarError::NotPresent) => json!({"driver": "sqlite", "database": ":memory:"}),
        Err(error) => panic!("无法读取验收配置 {key}: {error}"),
    };
    Ok(BTreeMap::from([(
        "database".into(),
        json!({"default": "primary", "connections": {
            "primary": connection("TEST_MODEL_SCOPE_PRIMARY"),
            "reporting": connection("TEST_MODEL_SCOPE_REPORTING")
        }}),
    )]))
}

pub async fn reporting_count<M: Model>() -> DatabaseResult<u64> {
    let query = M::query()?;
    Db::using_connection("reporting", query.count_column("*")).await
}

#[tokio::test]
async fn model_query_uses_execution_scope_and_loaded_models_keep_their_connection()
-> DatabaseResult<()> {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure(root.path().to_path_buf())
        .with_config(settings)
        .create()
        .unwrap();
    app.boot().await.unwrap();

    let outside = Probe::query()?;
    let runtime = RuntimeProbe::query()?;
    app.scope(async {
        let primary = Db::connection(Some("primary"))?;
        let reporting = Db::connection(Some("reporting"))?;
        for (connection, marker) in [(&primary, 11), (&reporting, 22)] {
            connection
                .statement("CREATE TABLE model_connection_probes (id BIGINT PRIMARY KEY, marker BIGINT NOT NULL)", &[])
                .await?;
            connection.table("model_connection_probes")
                .insert(&[BTreeMap::from([("id".into(), 1.into()), ("marker".into(), marker.into())])])
                .await?;
            connection
                .statement("CREATE TABLE model_connection_children (id BIGINT PRIMARY KEY, parent_id BIGINT NOT NULL)", &[])
                .await?;
        }
        reporting.statement("INSERT INTO model_connection_children VALUES (1, 1)", &[]).await?;

        let result = async {
            let explicit = Probe::query_on(&primary);
            let named = ReportingProbe::query()?;
            let reused = Probe::query()?;
            let related = Probe::query()?.where_has_path("children")?;
            assert_eq!(outside.value("marker").await?, Value::from(11));
            assert_eq!(named.value("marker").await?, Value::from(22));
            assert_eq!(runtime.value("marker").await?, Value::from(22));
            assert!(!related.clone_query()?.exists().await?);
            assert_eq!(reporting_count::<Probe>().await?, 1);
            let transaction_model = Probe::query()?;
            Db::using_connection("reporting", async {
                let mut transaction = Db::connection(None)?.begin_transaction().await?;
                transaction
                    .table("model_connection_probes")
                    .r#where("id", "=", 1)
                    .update(BTreeMap::from([("marker".into(), 99.into())]))
                    .await?;
                let found = transaction_model.get_in_transaction(&mut transaction).await?;
                assert_eq!(found.len(), 1);
                assert_eq!(found[0].get_attribute("marker"), Some(&Value::from(99)));
                transaction.roll_back(None).await
            }).await?;
            assert_eq!(ReportingProbe::query()?.value("marker").await?, Value::from(22));
            let mut loaded = Db::using_connection("reporting", async {
                assert_eq!(explicit.value("marker").await?, Value::from(11));
                assert_eq!(reused.clone_query()?.value("marker").await?, Value::from(22));
                assert!(related.exists().await?);
                reused.first().await?.ok_or(openrust::database::DatabaseError::RecordNotFound)
            }).await?;
            assert_eq!(loaded.get_connection_name(), Some("reporting"));
            loaded.set_attribute("marker", 27);
            loaded.save().await?;
            assert_eq!(Probe::query()?.value("marker").await?, Value::from(11));
            assert_eq!(ReportingProbe::query()?.value("marker").await?, Value::from(27));
            Ok(())
        }.await;
        for connection in [&primary, &reporting] {
            connection.get_schema_builder().drop("model_connection_children").await?;
            connection.get_schema_builder().drop("model_connection_probes").await?;
        }
        result
    }).await
}
