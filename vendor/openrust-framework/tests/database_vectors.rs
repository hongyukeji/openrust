use std::{collections::BTreeMap, sync::Arc, time::Duration};

use openrust::{
    config::Repository,
    contracts::http::Kernel as _,
    database::{
        self, Connection, DatabaseError, DatabaseManager, DatabaseResult, Db, QueryDecode, Row,
        Value, Values, Vector,
        eloquent::{Builder, Model, ModelMetadata, ModelState, Scope},
        query::col,
        vector,
    },
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{HttpError, Json},
    model::model,
    routing::Router,
};
use serde_json::json;

fn connection(driver: &str, url: Option<&str>) -> Connection {
    let settings = Repository::new(BTreeMap::from([(
        "database".into(),
        json!({"default": "test", "connections": {"test": {"driver": driver, "url": url}}}),
    )]));
    DatabaseManager::new(Arc::new(settings), ".")
        .connection(None)
        .unwrap()
}

struct Document(ModelState);

impl Model for Document {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static METADATA: ModelMetadata = ModelMetadata::new("documents").timestamps(None, None);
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

    fn global_scopes() -> &'static [(&'static str, &'static dyn Scope<Self>)] {
        &[("visible", &VisibleDocuments)]
    }
}

struct VisibleDocuments;

impl Scope<Document> for VisibleDocuments {
    fn apply(&self, builder: &mut Builder<'_, Document>) -> DatabaseResult<()> {
        builder.r#where("id", "<", 3);
        Ok(())
    }
}

#[model(table = "query_vector_items")]
struct VectorDocument {
    id: i64,
    embedding: Option<Vector>,
}

#[tokio::test]
async fn public_vector_expressions_compile_native_literals_and_sort_nulls_last() {
    for (driver, literal, projected, filtered, sorted, order_bindings) in [
        (
            "pgsql",
            "cast(cast($2 as text) as vector)",
            "(\"d\".\"embedding\" <=> cast(cast($1 as text) as vector))",
            "(\"d\".\"embedding\" <=> cast(cast($3 as text) as vector)) <= $4",
            "(\"d\".\"embedding\" <=> cast(cast($5 as text) as vector)) desc nulls last",
            1,
        ),
        (
            "mariadb",
            "vec_fromtext(?)",
            "vec_distance_cosine(`d`.`embedding`, vec_fromtext(?))",
            "vec_distance_cosine(`d`.`embedding`, vec_fromtext(?)) <= ?",
            "vec_distance_cosine(`d`.`embedding`, vec_fromtext(?)) is null, vec_distance_cosine(`d`.`embedding`, vec_fromtext(?)) desc",
            2,
        ),
    ] {
        let db = connection(driver, None);
        let components = [1.0_f32, 0.25];
        let order = col("d.embedding").cosine_distance(&components);
        let query = db
            .table("documents as d")
            .select([order.clone().alias("distance")])
            .filter(col("d.embedding").eq(vector(&components)) & order.clone().le(0.4))
            .order_by(order.desc());
        let sql = query.to_sql().unwrap();
        assert!(sql.text().contains(&format!("select {projected} as")));
        assert!(sql.text().contains(&format!(" = {literal}")));
        assert!(sql.text().contains(filtered));
        assert!(sql.text().ends_with(sorted));
        let mut expected = vec!["[1,0.25]".into(); 3];
        expected.push(Value::Real(0.4));
        expected.extend(vec!["[1,0.25]".into(); order_bindings]);
        assert_eq!(sql.bindings(), expected);
    }
    for driver in ["mysql", "sqlite", "sqlsrv"] {
        let db = connection(driver, None);
        for query in [
            db.table("documents")
                .filter(col("embedding").eq(vector(&[1.0]))),
            db.table("documents").similar_to("embedding", &[1.0], 0.5),
        ] {
            assert!(matches!(
                query.to_sql(),
                Err(DatabaseError::UnsupportedOperation(
                    "vector distance queries"
                ))
            ));
        }
    }
    let db = connection("pgsql", None);
    assert!(matches!(
        db.table("documents")
            .order_by(col("embedding").cosine_distance(&[f32::NAN]))
            .to_sql(),
        Err(DatabaseError::InvalidQuery(_))
    ));
    assert!(Vector::decode_query_value(Value::Bytes(vec![0, 1, 2])).is_err());
}

#[tokio::test]
async fn vector_queries_compile_native_expressions_and_keep_binding_order() {
    for (driver, projected, filtered, ordered) in [
        (
            "pgsql",
            "(\"d\".\"embedding\" <=> cast(cast($1 as text) as vector))",
            "(\"d\".\"embedding\" <=> cast(cast($3 as text) as vector)) <= $4",
            "(\"d\".\"embedding\" <=> cast(cast($5 as text) as vector))",
        ),
        (
            "mariadb",
            "vec_distance_cosine(`d`.`embedding`, vec_fromtext(?))",
            "vec_distance_cosine(`d`.`embedding`, vec_fromtext(?)) <= ?",
            "vec_distance_cosine(`d`.`embedding`, vec_fromtext(?))",
        ),
    ] {
        let connection = connection(driver, None);
        let query = connection
            .table("documents as d")
            .order_by_vector_distance("d.embedding", &[0.0, 1.0])
            .unwrap()
            .r#where("d.id", ">", 4)
            .or_where_vector_distance_less_than("d.embedding", &[1.0, 0.0], 0.5)
            .unwrap()
            .select_vector_distance("d.embedding", &[0.5, 0.5], None)
            .unwrap();
        let sql = query.to_sql().unwrap();
        assert!(sql.text().contains(&format!("select {projected} as")));
        assert!(sql.text().contains("embedding_distance"));
        assert!(sql.text().contains(&format!("or {filtered}")));
        assert!(sql.text().ends_with(&format!("order by {ordered} asc")));
        assert_eq!(
            sql.bindings(),
            [
                "[0.5,0.5]".into(),
                4.into(),
                "[1.0,0.0]".into(),
                Value::Real(0.5),
                "[0.0,1.0]".into(),
            ]
        );
        let mut other = connection.table("documents").select(["embedding"]);
        let union = connection
            .table("documents")
            .select(["embedding"])
            .r#where("id", ">", 3)
            .union_all(&mut other)
            .unwrap()
            .order_by_vector_distance("embedding", &[1.0, 0.0])
            .unwrap();
        assert!(union.to_sql().unwrap().text().contains("union all"));
        assert_eq!(
            union.get_bindings().unwrap(),
            [3.into(), "[1.0,0.0]".into()]
        );
    }
}

#[tokio::test]
async fn vector_queries_reject_unsupported_drivers_and_invalid_inputs() {
    for driver in ["mysql", "sqlite", "sqlsrv"] {
        assert!(matches!(
            connection(driver, None)
                .table("documents")
                .order_by_vector_distance("embedding", &[1.0, 0.0]),
            Err(DatabaseError::UnsupportedOperation(
                "vector distance queries"
            ))
        ));
    }
    let db = connection("pgsql", None);
    for invalid in [&[][..], &[f64::NAN], &[f64::INFINITY]] {
        assert!(matches!(
            db.table("documents")
                .select_vector_distance("embedding", invalid, None),
            Err(DatabaseError::InvalidQuery(_))
        ));
    }
    assert!(matches!(
        db.table("documents")
            .where_vector_similar_to("embedding", &[1.0], 1.5, true),
        Err(DatabaseError::InvalidQuery(_))
    ));
    assert!(matches!(
        db.table("documents")
            .where_vector_distance_less_than("embedding", &[1.0], f64::NAN),
        Err(DatabaseError::InvalidQuery(_))
    ));
}

#[tokio::test]
async fn nested_vector_predicates_compile_with_the_outer_query_grammar() {
    for (driver, first, second, third) in [
        ("pgsql", "< $1 and (", " <= $3 or ", " <= $5)"),
        ("mariadb", "< ? and (", " <= ? or ", " <= ?)"),
    ] {
        let db = connection(driver, None);
        let query = db
            .table("documents")
            .r#where("id", "<", 3)
            .where_nested(|group| {
                group
                    .where_vector_distance_less_than("embedding", &[1.0, 0.0], 0.3)
                    .or_where_vector_distance_less_than("embedding", &[0.0, 1.0], 0.0)
            });
        let sql = query.to_sql().unwrap();
        assert!(sql.text().contains(first));
        assert!(sql.text().contains(second));
        assert!(sql.text().ends_with(third));
        assert_eq!(
            sql.bindings(),
            [
                3.into(),
                "[1.0,0.0]".into(),
                Value::Real(0.3),
                "[0.0,1.0]".into(),
                Value::Real(0.0),
            ],
        );
    }
    let sqlite = connection("sqlite", None);
    assert!(matches!(
        sqlite
            .table("documents")
            .where_nested(|group| group.where_vector_distance_less_than("embedding", &[1.0], 0.3))
            .to_sql(),
        Err(DatabaseError::UnsupportedOperation(
            "vector distance queries"
        ))
    ));
}

fn fixture(driver: &str, setting: &str) -> Option<Connection> {
    match std::env::var(setting) {
        Ok(url) => Some(connection(driver, Some(&url))),
        Err(error) if std::env::var_os("REQUIRE_VECTOR_TEST").is_some() => {
            panic!("{setting}: {error}")
        }
        Err(_) => None,
    }
}

fn ids(rows: &[Row]) -> Vec<i64> {
    rows.iter()
        .map(|row| match row.get("id").unwrap() {
            Value::Integer(id) => *id,
            value => panic!("unexpected ID: {value:?}"),
        })
        .collect()
}

async fn verify_distances(db: &Connection) {
    let vector = [1.0, 0.0];
    let rows = db
        .table("documents")
        .select(["id"])
        .select_vector_distance("embedding", &vector, Some("distance"))
        .unwrap()
        .where_vector_distance_less_than("embedding", &vector, 0.3)
        .unwrap()
        .order_by_vector_distance("embedding", &vector)
        .unwrap()
        .get_rows()
        .await
        .unwrap();
    assert_eq!(ids(&rows), [2, 1]);
    let distances: Vec<_> = rows
        .iter()
        .map(|row| match row.get("distance").unwrap() {
            Value::Real(value) => *value,
            value => panic!("unexpected distance: {value:?}"),
        })
        .collect();
    assert!(distances[0].abs() < 1e-6);
    assert!((distances[1] - 0.2).abs() < 1e-6);
    let matches = db
        .table("documents")
        .select(["id"])
        .where_vector_similar_to("embedding", &vector, 0.7, false)
        .unwrap()
        .order_by_column("id", "asc")
        .get_rows()
        .await
        .unwrap();
    assert_eq!(ids(&matches), [1, 2]);
    let exact = db
        .table("documents")
        .select(["id"])
        .where_vector_similar_to("embedding", &vector, 1.0, true)
        .unwrap()
        .get_rows()
        .await
        .unwrap();
    assert_eq!(ids(&exact), [2]);
    let either = db
        .table("documents")
        .select(["id"])
        .r#where("id", "=", 3)
        .or_where_vector_distance_less_than("embedding", &vector, 0.0)
        .unwrap()
        .order_by_column("id", "asc")
        .get_rows()
        .await
        .unwrap();
    assert_eq!(ids(&either), [2, 3]);
}

async fn verify_model_queries(db: &Connection) {
    let vector = [1.0, 0.0];
    let orthogonal = [0.0, 1.0];
    let rows = db
        .table("documents")
        .select(["id"])
        .r#where("id", "<", 3)
        .where_nested(|group| {
            group
                .where_vector_distance_less_than("embedding", &vector, 0.3)
                .or_where_vector_distance_less_than("embedding", &orthogonal, 0.0)
        })
        .order_by_column("id", "asc")
        .get_rows()
        .await
        .unwrap();
    assert_eq!(ids(&rows), [1, 2]);

    let mut query = Document::query_on(db)
        .select(["id"])
        .select_vector_distance("embedding", &vector, Some("distance"))
        .unwrap()
        .where_vector_similar_to("embedding", &vector, 0.7, true)
        .unwrap();
    // The orthogonal document satisfies the OR arm but is outside the global scope.
    query.or_where_vector_distance_less_than("embedding", &orthogonal, 0.0);
    let rows = query.get_collection().await.unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].get_attribute("id"), Some(&2.into()));
    assert_eq!(rows[1].get_attribute("id"), Some(&1.into()));
    assert!(
        matches!(rows[1].get_attribute("distance"), Some(Value::Real(distance)) if (*distance - 0.2).abs() < 1e-6)
    );

    let mut query = Document::query_on(db)
        .select(["id"])
        .order_by_column("id", "asc");
    query
        .where_vector_distance_less_than("embedding", &vector, 0.3)
        .where_nested(|group| group.or_where_vector_distance_less_than("embedding", &vector, 0.3));
    let rows = query.get_collection().await.unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].get_attribute("id"), Some(&1.into()));
}

async fn verify_public_vectors(db: &Connection, driver: &str, url: String) -> DatabaseResult<()> {
    db.statement(
        "create table query_vector_items (id bigint primary key, embedding vector(2) null)",
        &[],
    )
    .await?;
    let table = || db.table("query_vector_items");
    table()
        .insert_values(&[
            Values::new()
                .set("id", 1)
                .set("embedding", Db::vector(&[1.0, 0.0])),
            Values::new()
                .set("id", 2)
                .set("embedding", Vector::from(vec![0.8, 0.6])),
            Values::new()
                .set("id", 3)
                .set("embedding", vector(&[-1.0, 0.0])),
            Values::new().set("id", 4).set("embedding", None::<Vector>),
        ])
        .await?;
    let perpendicular = Vector::from(vec![0.0, 1.0]);
    database::query!(
        db,
        "INSERT INTO query_vector_items (id, embedding) VALUES (5, {perpendicular})"
    )
    .insert()
    .await?;
    let missing: Option<Vector> = None;
    database::query!(
        db,
        "UPDATE query_vector_items SET embedding = {missing} WHERE id = 4"
    )
    .update()
    .await?;
    let read = table()
        .filter(col("id").eq(2))
        .value_untyped("embedding")
        .await?;
    let read = Vector::decode_query_value(read)?;
    assert_eq!(*read, [0.8, 0.6]);
    let marker = 2_i64;
    assert_eq!(
        table()
            .filter(database::raw!(
                "/* 向量 */ embedding = {read} and id = {marker}"
            ))
            .value_untyped("id")
            .await?,
        2.into()
    );
    let read_raw = database::query!(db, "SELECT embedding FROM query_vector_items WHERE id = 5")
        .scalar::<Vector>()
        .await?;
    assert_eq!(read_raw, Some(perpendicular));
    table()
        .filter(col("id").eq(2))
        .update_values(Values::new().set("embedding", &read))
        .await?;
    let vector = [1.0_f32, 0.0];
    let distance = || col("embedding").cosine_distance(&vector);
    let near_ids = table().order_by(distance()).pluck_values("id").await?;
    assert_eq!(near_ids, [1.into(), 2.into(), 5.into(), 3.into(), 4.into()]);
    let farthest = table()
        .order_by(distance().desc())
        .pluck_values("id")
        .await?;
    assert_eq!(farthest, [3.into(), 5.into(), 2.into(), 1.into(), 4.into()]);
    assert_eq!(
        table()
            .similar_to("embedding", &vector, -0.25)
            .pluck_values("id")
            .await?,
        [1.into(), 2.into(), 5.into()]
    );
    assert_eq!(
        table()
            .filter(col("embedding").eq(&read))
            .value_untyped("id")
            .await?,
        2.into()
    );

    async fn nearest() -> Result<Json<Vec<i64>>, HttpError> {
        let distance = VectorDocument::embedding.cosine_distance(&[1.0, 0.0]);
        let ids = VectorDocument::query()
            .order_by(distance)
            .pluck(VectorDocument::id)
            .await
            .inspect_err(|error| eprintln!("向量路由查询失败：{error:?}"))?;
        Ok(Json(ids))
    }

    async fn invalid() -> Result<Json<Vec<i64>>, HttpError> {
        let distance = VectorDocument::embedding.cosine_distance(&[]);
        let ids = VectorDocument::query()
            .order_by(distance)
            .pluck(VectorDocument::id)
            .await?;
        Ok(Json(ids))
    }

    let root = tempfile::tempdir().unwrap();
    let configuration = json!({
        "app": {"env": "testing", "locale": "en", "debug": true},
        "database": {"default": "vector", "connections": {"vector": {"driver": driver, "url": url}}},
    });
    std::fs::write(
        root.path().join("vector-database.json"),
        serde_json::to_vec(&configuration).unwrap(),
    )
    .unwrap();
    let mut app = Application::configure_at(root.path().into())
        .with_config(|root, _| {
            let bytes = std::fs::read(root.join("vector-database.json")).unwrap();
            Ok(serde_json::from_slice(&bytes).unwrap())
        })
        .with_route_files(Routing::default().api(|router: &mut Router| {
            router.get("/documents/near", nearest);
            router.get("/documents/invalid-vector", invalid);
            Ok(())
        }))
        .create();
    app.boot().await.unwrap();
    assert!(app.scope(nearest()).await.is_ok());
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let kernel = Arc::new(kernel);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/api/documents", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let router = axum::Router::new().fallback(move |request: axum::extract::Request| {
            kernel.clone().handle_transport(request)
        });
        axum::serve(listener, router).await.unwrap();
    });
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let response = client.get(format!("{base}/near")).send().await.unwrap();
    let status = response.status();
    let response: serde_json::Value = response.json().await.unwrap();
    assert_eq!(status, 200, "{response}");
    assert_eq!(response, json!([1, 2, 5, 3, 4]));
    assert_eq!(
        client
            .get(format!("{base}/invalid-vector"))
            .send()
            .await
            .unwrap()
            .status(),
        500
    );
    server.abort();
    let result = server.await;
    assert!(result.unwrap_err().is_cancelled());
    db.statement("drop table query_vector_items", &[]).await?;
    Ok(())
}

#[tokio::test]
async fn vector_queries_run_on_pgvector() {
    let Some(db) = fixture("pgsql", "TEST_PGVECTOR_URL") else {
        return;
    };
    verify_distances(&db).await;
    verify_model_queries(&db).await;
    verify_public_vectors(&db, "pgsql", std::env::var("TEST_PGVECTOR_URL").unwrap())
        .await
        .unwrap();
    db.transaction_boxed(
        |transaction| {
            Box::pin(async move {
                let mut schema = transaction.get_schema_builder();
                let error = schema
                    .table("documents", |table| {
                        table.integer("online_probe");
                        table
                            .vector_index("embedding", Some("online_probe_idx"))
                            .online();
                    })
                    .await
                    .unwrap_err();
                assert!(matches!(
                    error,
                    DatabaseError::UnsupportedSchema(
                        "PostgreSQL online indexes require autocommit"
                    )
                ));
                assert!(!schema.has_column("documents", "online_probe").await?);
                Ok(())
            })
        },
        1,
    )
    .await
    .unwrap();

    let mut session = db.get_schema_builder().session().await.unwrap();
    let mut schema = session.get_schema_builder();
    schema
        .table("documents", |table| {
            table
                .vector_index("embedding", Some("session_online_probe"))
                .online();
        })
        .await
        .unwrap();
    assert!(
        schema
            .has_index("documents", "session_online_probe")
            .await
            .unwrap()
    );
    schema
        .table("documents", |table| {
            table.drop_vector_index("session_online_probe")
        })
        .await
        .unwrap();
    session.close().await.unwrap();
    let rows = db
        .table("documents")
        .where_vector_similar_to("embedding", &[1.0, 0.0], 0.7, true)
        .unwrap()
        .get_rows()
        .await
        .unwrap();
    assert_eq!(ids(&rows), [2, 1]);
    let Some(Value::Text(text)) = rows[0].get("embedding") else {
        panic!("PostgreSQL vector column did not decode as text");
    };
    assert_eq!(serde_json::from_str::<Vec<f32>>(text).unwrap(), [1.0, 0.0]);
}

#[tokio::test]
async fn vector_queries_run_on_mariadb() {
    let Some(db) = fixture("mariadb", "TEST_MARIADB_VECTOR_URL") else {
        return;
    };
    verify_distances(&db).await;
    verify_model_queries(&db).await;
    verify_public_vectors(
        &db,
        "mariadb",
        std::env::var("TEST_MARIADB_VECTOR_URL").unwrap(),
    )
    .await
    .unwrap();
    let rows = db
        .table("documents")
        .where_vector_similar_to("embedding", &[1.0, 0.0], 0.7, true)
        .unwrap()
        .get_rows()
        .await
        .unwrap();
    assert_eq!(ids(&rows), [2, 1]);
    assert!(
        matches!(rows[0].get("embedding"), Some(Value::Bytes(bytes)) if
            bytes == &[0, 0, 128, 63, 0, 0, 0, 0]
        )
    );
}
