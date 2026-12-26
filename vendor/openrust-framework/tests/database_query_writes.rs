use std::{collections::BTreeMap, sync::Arc};

use openrust::{
    config::Repository,
    database::{
        Connection, DatabaseError, DatabaseManager, Db, QueryDecode, Value, Values,
        events::{QueryBindings, QueryRole},
        query::{Expression, Record, UpdateValue, UpsertUpdate, ValueOperand, col, excluded},
        values,
    },
};
use serde_json::{Value as Json, json};

fn connection(config: Json) -> Connection {
    let settings = Repository::new(BTreeMap::from([(
        "database".into(),
        json!({"default":"test","connections":{"test":config}}),
    )]));
    DatabaseManager::new(Arc::new(settings), ".")
        .connection(None)
        .unwrap()
}

fn record<const N: usize>(values: [(&str, Value); N]) -> Record {
    values
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect()
}

fn mysql_url() -> Option<String> {
    let url = std::env::var("TEST_MYSQL_URL").ok();
    assert!(url.is_some() || std::env::var_os("REQUIRE_MYSQL").is_none());
    url
}

#[tokio::test]
async fn json_paths_initialize_null_documents_and_preserve_existing_values() {
    let mut databases = vec![(
        connection(json!({"driver":"sqlite","database":":memory:"})),
        "text",
    )];
    for (url, kind) in [
        (mysql_url(), "json"),
        (std::env::var("TEST_POSTGRES_URL").ok(), "jsonb"),
        (std::env::var("TEST_MARIADB_UPDATE_VALUES_URL").ok(), "json"),
    ] {
        if let Some(url) = url {
            databases.push((connection(json!({"url":url})), kind));
        }
    }
    for (db, kind) in databases {
        db.unprepared(&format!(
            "create table path_documents (options {kind}, tags {kind})"
        ))
        .await
        .unwrap();
        db.unprepared("insert into path_documents values (null, null)")
            .await
            .unwrap();
        let table = || db.table("path_documents");
        table()
            .update(values! { "options->theme": "dark", "options->size": 5, "tags->[0]": "a" })
            .await
            .unwrap();
        table()
            .update(values! { "options->size": 6, "tags->[1]": "b" })
            .await
            .unwrap();
        for (column, expected) in [
            ("options", json!({"theme":"dark","size":6})),
            ("tags", json!(["a", "b"])),
        ] {
            let value = match table().value_untyped(column).await.unwrap() {
                Value::Json(value) => value,
                Value::Text(value) => serde_json::from_str(&value).unwrap(),
                other => panic!("{column} 返回意外值 {other:?}"),
            };
            assert_eq!(value, expected);
        }
        db.unprepared("drop table path_documents").await.unwrap();
    }
}

#[tokio::test]
async fn typed_upsert_applies_json_paths_in_declared_order() {
    let mut databases = vec![(json!({"driver":"sqlite","database":":memory:"}), "text")];
    if let Some(url) = mysql_url() {
        for alias in [false, true] {
            databases.push((json!({"url":url,"use_upsert_alias":alias}), "json"));
        }
    }
    match std::env::var("TEST_POSTGRES_URL") {
        Ok(url) => databases.push((json!({"url":url}), "jsonb")),
        Err(_) => assert!(std::env::var_os("REQUIRE_POSTGRES").is_none()),
    }
    for (mut config, kind) in databases {
        config["prefix"] = json!("verify_");
        let db = connection(config);
        db.unprepared(&format!(
            "create table verify_upsert_paths (id integer primary key, stock integer not null, document {kind})"
        ))
        .await
        .unwrap();
        let table = || db.table("upsert_paths as item");
        table()
            .insert(values! { id: 1, stock: 3, document: Value::Json(json!({"stable":true})) })
            .await
            .unwrap();
        for id in [1, 2] {
            table()
                .upsert(
                    values! { id: id, stock: 4, document: Value::Json(json!({"incoming":true})) },
                    ["id"],
                    values! {
                        "item.document->flags": Value::Json(json!({"enabled":true})),
                        "item.stock": col("item.stock") + excluded("stock"),
                        "item.document->flags->score": excluded("stock"),
                    },
                )
                .await
                .unwrap();
        }
        for (id, stock, expected) in [
            (
                1,
                7,
                json!({"stable":true,"flags":{"enabled":true,"score":4}}),
            ),
            (2, 4, json!({"incoming":true})),
        ] {
            let select = || table().filter(col("item.id").eq(id));
            assert_eq!(select().value::<i64>("stock").await.unwrap(), Some(stock));
            let value = match select().value_untyped("document").await.unwrap() {
                Value::Json(value) => value,
                Value::Text(value) => serde_json::from_str(&value).unwrap(),
                other => panic!("document 返回意外值 {other:?}"),
            };
            assert_eq!(value, expected);
        }
        let row = table().filter(col("item.id").eq(2));
        assert_eq!(row.increment("stock", col("item.stock")).await.unwrap(), 1);
        assert_eq!(row.decrement("stock", 3_i64).await.unwrap(), 1);
        assert_eq!(
            row.update(values! { "item.stock": col("item.stock") + 2_i64 })
                .await
                .unwrap(),
            1,
        );
        assert_eq!(row.value::<i64>("stock").await.unwrap(), Some(7));
        db.unprepared("drop table verify_upsert_paths")
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn truncate_rejects_queries_that_choose_rows_without_changing_data() {
    let mut databases = vec![connection(json!({"driver":"sqlite","database":":memory:"}))];
    if let Some(url) = mysql_url() {
        databases.push(connection(json!({"url":url})));
    }
    match std::env::var("TEST_POSTGRES_URL") {
        Ok(url) => databases.push(connection(json!({"url":url}))),
        Err(_) => assert!(std::env::var_os("REQUIRE_POSTGRES").is_none()),
    }
    for db in databases {
        let table = || db.table("truncate_rows");
        let mut schema = db.get_schema_builder();
        schema
            .create("truncate_rows", |table| {
                table.id();
                table.string("label", None);
            })
            .await
            .unwrap();
        table()
            .insert(&[
                record([("label", "first".into())]),
                record([("label", "second".into())]),
            ])
            .await
            .unwrap();
        db.enable_query_log();
        for query in [
            table().r#where("label", "=", "first"),
            table().join_columns("related", "truncate_rows.id", "=", "related.id"),
            table().group_by(["label"]),
            table().having_raw("count(*) > ?", vec![1_i64.into()]),
            table().order_by_column("id", "desc"),
            table().limit(1),
            table().offset(1),
        ] {
            assert!(matches!(
                query.truncate().await,
                Err(DatabaseError::InvalidQuery(
                    "truncate 只能清空整张表，请用 delete 删除查询匹配的行"
                ))
            ));
        }
        assert!(db.get_query_log().is_empty());
        assert_eq!(table().count_column("*").await.unwrap(), 2);
        table().truncate().await.unwrap();
        assert_eq!(table().count_column("*").await.unwrap(), 0);
        assert_eq!(
            table()
                .insert_get_id_untyped(record([("label", "reset".into())]))
                .await
                .unwrap(),
            1.into()
        );
        schema.drop("truncate_rows").await.unwrap();
    }
}

#[tokio::test]
async fn aliased_queries_write_and_truncate_the_prefixed_target() {
    let mut databases = vec![json!({"driver":"sqlite","database":":memory:"})];
    if let Some(url) = mysql_url() {
        databases.push(json!({"url": url}));
    }
    match std::env::var("TEST_POSTGRES_URL") {
        Ok(url) => databases.push(json!({"url": url})),
        Err(_) => assert!(std::env::var_os("REQUIRE_POSTGRES").is_none()),
    }
    for mut config in databases {
        config["prefix"] = json!("verify_");
        let db = connection(config);
        db.unprepared(
            "create table verify_alias_target (id integer primary key, stock integer not null)",
        )
        .await
        .unwrap();
        db.unprepared(
            "create table verify_alias_shadow (id integer primary key, stock integer not null)",
        )
        .await
        .unwrap();
        db.table("alias_shadow")
            .insert(values! { id: 1, stock: 77 })
            .await
            .unwrap();

        let aliased = || db.table("alias_target as alias_shadow");
        assert_eq!(
            aliased().insert(values! { id: 1, stock: 5 }).await.unwrap(),
            1
        );
        aliased()
            .upsert(
                values! { id: 1, stock: 8 },
                ["id"],
                values! { stock: col("alias_shadow.stock") + excluded("stock") },
            )
            .await
            .unwrap();
        let maximum = aliased()
            .aggregate("max", col("alias_shadow.stock") + 2_i64)
            .await
            .unwrap();
        assert_eq!(i64::decode_query_value(maximum).unwrap(), 15);
        assert!(
            aliased()
                .filter(col("alias_shadow.id").eq(1))
                .truncate()
                .await
                .is_err()
        );
        assert_eq!(db.table("alias_target").count_column("*").await.unwrap(), 1);

        aliased().truncate().await.unwrap();
        assert_eq!(db.table("alias_target").count_column("*").await.unwrap(), 0);
        assert_eq!(
            db.table("alias_shadow")
                .value_untyped("stock")
                .await
                .unwrap(),
            77.into()
        );
        for table in ["verify_alias_target", "verify_alias_shadow"] {
            db.unprepared(&format!("drop table {table}")).await.unwrap();
        }
    }
}

#[tokio::test]
async fn sqlite_truncate_resets_the_resolved_table_sequence_after_delete_triggers() {
    let db = connection(json!({
        "driver": "sqlite", "database": ":memory:", "prefix": "app_", "max_connections": 1,
    }));
    db.unprepared(
        "attach database ':memory:' as archive;
         create table app_truncate_events (id integer primary key autoincrement, label text);
         create temp table app_truncate_events (id integer primary key autoincrement, label text);
         create table archive.app_truncate_events (id integer primary key autoincrement, label text);
         create temp table truncate_observations (seq integer not null);
         create temp trigger observe_truncate after delete on temp.app_truncate_events begin
             insert into truncate_observations values ((
                 select seq from temp.sqlite_sequence where name = 'app_truncate_events'
             ));
         end;
         insert into main.app_truncate_events values (71, 'main');
         insert into temp.app_truncate_events values (41, 'temp');
         insert into archive.app_truncate_events values (21, 'archive');",
    )
    .await
    .unwrap();
    let temporary = || db.table("truncate_events");
    let main = || db.table("main.truncate_events");
    let archive = || db.table("archive.truncate_events");
    let observation = || db.scalar("select seq from temp.truncate_observations", &[]);

    let mut transaction = db.begin_transaction().await.unwrap();
    transaction
        .table("truncate_events")
        .truncate()
        .await
        .unwrap();
    assert_eq!(
        transaction
            .table("truncate_events")
            .count_column("*")
            .await
            .unwrap(),
        0
    );
    transaction.roll_back(None).await.unwrap();
    assert_eq!(temporary().value_untyped("id").await.unwrap(), 41.into());
    assert_eq!(observation().await.unwrap(), Value::Null);

    temporary().truncate().await.unwrap();
    assert_eq!(observation().await.unwrap(), 41.into());
    assert_eq!(main().value_untyped("id").await.unwrap(), 71.into());
    assert_eq!(archive().value_untyped("id").await.unwrap(), 21.into());
    let data = || record([("label", "after truncate".into())]);
    assert_eq!(
        temporary().insert_get_id_untyped(data()).await.unwrap(),
        1.into()
    );
    assert_eq!(
        main().insert_get_id_untyped(data()).await.unwrap(),
        72.into()
    );

    archive().truncate().await.unwrap();
    assert_eq!(
        archive().insert_get_id_untyped(data()).await.unwrap(),
        1.into()
    );
    assert_eq!(temporary().value_untyped("id").await.unwrap(), 1.into());
    assert_eq!(main().count_column("*").await.unwrap(), 2);
}

#[tokio::test]
async fn conditional_insert_reads_the_writer_and_preserves_transaction_scope() {
    let root = tempfile::tempdir().unwrap();
    let writer = root.path().join("writer.sqlite");
    let reader = root.path().join("reader.sqlite");
    for path in [&writer, &reader] {
        std::fs::File::create(path).unwrap();
    }
    let split = connection(json!({
        "driver": "sqlite", "database": writer, "read": {"database": reader}, "sticky": false
    }));
    let replica = connection(json!({"driver":"sqlite", "database":reader}));
    let create = "create table conditional_writes (id integer primary key, code varchar(32), note varchar(32) not null default 'new')";
    replica.unprepared(create).await.unwrap();
    replica
        .table("conditional_writes")
        .insert(values! { id: 3, code: "replica-only" })
        .await
        .unwrap();

    let mut databases = vec![(split, 1)];
    if let Some(url) = mysql_url() {
        databases.push((connection(json!({"url": url})), 2));
    }
    match std::env::var("TEST_POSTGRES_URL") {
        Ok(url) => databases.push((connection(json!({"url": url})), 2)),
        Err(_) => assert!(std::env::var_os("REQUIRE_POSTGRES").is_none()),
    }

    for (db, visible_count) in databases {
        db.unprepared(create).await.unwrap();
        let table = || db.table("conditional_writes");
        let writer = || table().use_write_connection();
        writer()
            .insert([
                values! { id: 1, code: "shared", note: "one" },
                values! { id: 2, code: "shared", note: "two" },
            ])
            .await
            .unwrap();
        assert_eq!(table().count_column("*").await.unwrap(), visible_count);
        table()
            .update_or_insert(values! { code: "shared" }, Values::new())
            .await
            .unwrap();
        assert_eq!(
            writer()
                .order_by_column("id", "asc")
                .pluck::<String>("note")
                .await
                .unwrap(),
            ["one", "two"],
        );
        table()
            .update_or_insert(values! { code: "shared" }, values! { note: "both" })
            .await
            .unwrap();
        table()
            .update_or_insert(values! { id: 3, code: "replica-only" }, Values::new())
            .await
            .unwrap();
        let notes = || {
            writer()
                .order_by_column("id", "asc")
                .pluck::<String>("note")
        };
        assert_eq!(notes().await.unwrap(), ["both", "both", "new"]);

        let mut tx = db.begin_transaction().await.unwrap();
        let scoped = tx.table("conditional_writes");
        scoped
            .update_or_insert(
                values! { id: 4, code: None::<String> },
                values! { note: "first" },
            )
            .await
            .unwrap();
        scoped
            .update_or_insert(
                values! { id: 4, code: None::<String> },
                values! { note: "second" },
            )
            .await
            .unwrap();
        assert_eq!(
            scoped
                .r#where("id", "=", 4)
                .value::<String>("note")
                .await
                .unwrap()
                .as_deref(),
            Some("second"),
        );
        tx.roll_back(None).await.unwrap();
        assert_eq!(notes().await.unwrap(), ["both", "both", "new"]);
        db.unprepared("drop table conditional_writes")
            .await
            .unwrap();
    }
    assert_eq!(
        replica
            .table("conditional_writes")
            .count_column("*")
            .await
            .unwrap(),
        1
    );
}

#[tokio::test]
async fn insert_using_preserves_source_bindings_and_target_transaction() {
    let mut databases = vec![connection(json!({"driver":"sqlite","database":":memory:"}))];
    if let Some(url) = mysql_url() {
        databases.push(connection(json!({"url": url})));
    }
    match std::env::var("TEST_POSTGRES_URL") {
        Ok(url) => databases.push(connection(json!({"url": url}))),
        Err(_) => assert!(std::env::var_os("REQUIRE_POSTGRES").is_none()),
    }
    for db in databases {
        db.unprepared(
            "create table q_select_source (id integer primary key, label varchar(40) not null);
             create table q_select_destination (id integer primary key, label varchar(40) not null);
             insert into q_select_source values (10, 'send'), (30, 'skip');
             insert into q_select_destination values (1, 'keep');",
        )
        .await
        .unwrap();
        let source = || {
            db.table("q_select_source")
                .select_raw("id + ?, label", vec![5.into()])
                .before_query(|query| Ok(query.r#where("label", "=", "send")))
        };
        let destination = || db.table("q_select_destination");
        for invalid in [
            col("*"),
            col("q_select_destination.*"),
            col("label->text"),
            col("label").alias("name"),
            col("id") + 1_i64,
        ] {
            assert!(matches!(
                destination().insert_using([invalid], source()).await,
                Err(DatabaseError::InvalidQuery(_))
            ));
        }
        assert_eq!(destination().count_column("*").await.unwrap(), 1);

        let mut transaction = db.begin_transaction().await.unwrap();
        let rows = transaction.table("q_select_destination");
        assert_eq!(
            rows.insert_using(["q_select_destination.id", "label"], source())
                .await
                .unwrap(),
            1,
        );
        rows.upsert(values! { id: 15, label: "updated" }, ["id"], ["label"])
            .await
            .unwrap();
        assert_eq!(
            rows.order_by_column("id", "asc")
                .pluck::<String>("label")
                .await
                .unwrap(),
            ["keep", "updated"],
        );
        transaction.roll_back(None).await.unwrap();
        assert_eq!(
            destination().pluck::<String>("label").await.unwrap(),
            ["keep"]
        );

        assert_eq!(
            destination()
                .insert_using(std::iter::empty::<&str>(), source())
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            destination()
                .order_by_column("id", "asc")
                .pluck::<i64>("id")
                .await
                .unwrap(),
            [1, 15]
        );
        db.unprepared("drop table q_select_destination; drop table q_select_source")
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn custom_insert_rows_use_physical_columns_and_keep_values_aligned() {
    struct ImportRows(Vec<Values>);

    impl openrust::database::IntoRows for ImportRows {
        fn into_rows(self) -> Vec<Values> {
            self.0
        }
    }

    let mut databases = vec![connection(json!({"driver":"sqlite","database":":memory:"}))];
    if let Some(url) = mysql_url() {
        databases.push(connection(json!({"url": url})));
    }
    match std::env::var("TEST_POSTGRES_URL") {
        Ok(url) => databases.push(connection(json!({"url": url}))),
        Err(_) => assert!(std::env::var_os("REQUIRE_POSTGRES").is_none()),
    }
    for db in databases {
        db.unprepared(
            "create table q_import_rows (id integer primary key, stock integer not null)",
        )
        .await
        .unwrap();
        let table = || db.table("q_import_rows as imported");
        let row = |id, stock| values! { "imported.id": id, "imported.stock": stock };
        let reversed = |id, stock| values! { "imported.stock": stock, "imported.id": id };

        db.enable_query_log();
        assert_eq!(table().insert(ImportRows(Vec::new())).await.unwrap(), 0);
        assert_eq!(
            table()
                .insert_or_ignore(ImportRows(Vec::new()))
                .await
                .unwrap(),
            0
        );
        assert_eq!(
            table()
                .upsert(ImportRows(Vec::new()), ["id"], ["stock"])
                .await
                .unwrap(),
            0
        );
        assert!(db.get_query_log().is_empty());

        assert_eq!(
            table()
                .insert(ImportRows(vec![row(1, 11), reversed(2, 22)]))
                .await
                .unwrap(),
            2
        );
        assert_eq!(
            table()
                .insert_or_ignore(ImportRows(vec![row(1, 99), reversed(3, 33)]))
                .await
                .unwrap(),
            1
        );
        assert!(
            table()
                .insert_values(&[row(4, 44), reversed(5, 55)])
                .await
                .unwrap()
        );
        assert!(matches!(
            table()
                .insert(ImportRows(vec![row(7, 77), values! { "imported.id": 8 }]))
                .await,
            Err(DatabaseError::InvalidQuery(_))
        ));
        for column in ["imported.*", "imported.stock->value"] {
            assert!(matches!(
                table().insert(Values::new().set(column, 9)).await,
                Err(DatabaseError::InvalidQuery(_))
            ));
        }
        assert_eq!(
            table()
                .order_by_column("id", "asc")
                .pluck::<i64>("stock")
                .await
                .unwrap(),
            [11, 22, 33, 44, 55],
        );
        table()
            .upsert(
                ImportRows(vec![row(1, 111), reversed(6, 66)]),
                ["id"],
                ["stock"],
            )
            .await
            .unwrap();
        let legacy = [record([("id", 2.into()), ("stock", 222.into())])];
        table()
            .upsert(&legacy, &["id"], Some(&["stock"]))
            .await
            .unwrap();
        assert_eq!(
            table()
                .order_by_column("id", "asc")
                .pluck::<i64>("stock")
                .await
                .unwrap(),
            [111, 222, 33, 44, 55, 66],
        );
        db.unprepared("drop table q_import_rows").await.unwrap();
    }
}

#[tokio::test]
async fn typed_insert_id_uses_the_driver_result_inside_and_outside_transactions() {
    let sqlite = connection(json!({"driver":"sqlite","database":":memory:"}));
    let mut databases = vec![(sqlite, "integer primary key autoincrement", false)];
    if let Some(url) = mysql_url() {
        databases.push((
            connection(json!({"url": url})),
            "bigint auto_increment primary key",
            true,
        ));
    }
    match std::env::var("TEST_POSTGRES_URL") {
        Ok(url) => databases.push((
            connection(json!({"url": url})),
            "bigint generated always as identity primary key",
            false,
        )),
        Err(_) => assert!(std::env::var_os("REQUIRE_POSTGRES").is_none()),
    }
    for (db, key, generated_only) in databases {
        db.unprepared(&format!(
            "create table q_named_insert_ids (item_key {key}, reported_key bigint not null)"
        ))
        .await
        .unwrap();
        let rows = db.table("q_named_insert_ids");
        let row = |key| values! { reported_key: key };
        let returned = rows
            .insert_get_id(row(81_i64), "reported_key")
            .await
            .unwrap();
        assert_eq!(returned, if generated_only { 1 } else { 81 });

        let mut transaction = db.begin_transaction().await.unwrap();
        let inside = transaction.table("q_named_insert_ids");
        let returned = inside
            .insert_get_id(row(82_i64), "reported_key")
            .await
            .unwrap();
        assert_eq!(returned, if generated_only { 2 } else { 82 });
        assert_eq!(inside.count_column("*").await.unwrap(), 2);
        transaction.roll_back(None).await.unwrap();

        assert_eq!(rows.value::<i64>("reported_key").await.unwrap(), Some(81));
        assert_eq!(rows.count_column("*").await.unwrap(), 1);
        db.unprepared("drop table q_named_insert_ids")
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn inserted_ids_and_conflict_returning_follow_driver_contracts() {
    let postgres = std::env::var("TEST_POSTGRES_INSERT_RESULTS_URL").ok();
    assert!(postgres.is_some() || std::env::var_os("REQUIRE_POSTGRES_INSERT_RESULTS").is_none());
    let sqlite = connection(json!({"driver":"sqlite","database":":memory:","prefix":"app_"}));
    let mut databases = vec![(sqlite, "integer primary key autoincrement")];
    if let Some(url) = postgres {
        databases.push((
            connection(json!({"url":url,"prefix":"app_"})),
            "bigint generated always as identity primary key",
        ));
    }
    for (db, key_type) in databases {
        db.unprepared(&format!(
            "create table app_result_items (
            item_key {key_type}, code varchar(40) unique not null, label varchar(40) unique not null
        )"
        ))
        .await
        .unwrap();
        db.unprepared("create table app_result_archive (code varchar(40) primary key)")
            .await
            .unwrap();
        let table = || db.table("result_items");
        let item =
            |code: &str, label: &str| record([("code", code.into()), ("label", label.into())]);
        db.enable_query_log();
        assert_eq!(
            table()
                .insert_get_id_for(item("a", "one"), "item_key")
                .await
                .unwrap(),
            1.into()
        );
        if key_type.starts_with("bigint") {
            assert!(
                db.get_query_log()[0]
                    .query
                    .ends_with(r#" returning "item_key""#)
            );
        }
        assert_eq!(
            table().insert_or_ignore(&[item("a", "q")]).await.unwrap(),
            0
        );
        assert_eq!(
            table().insert_or_ignore(&[item("b", "two")]).await.unwrap(),
            1
        );

        let archive = db.table("result_archive");
        let mut source = archive
            .subquery("result_items")
            .select(["code"])
            .r#where("code", "=", "a");
        assert_eq!(
            archive
                .insert_or_ignore_using(&["code"], &mut source)
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            db.table("result_archive")
                .insert_or_ignore_using(&["code"], &mut source)
                .await
                .unwrap(),
            0
        );

        db.forget_record_modification_state();
        assert!(
            table()
                .insert_or_ignore_returning(&[item("a", "unused")], &["item_key"], None)
                .await
                .unwrap()
                .is_empty()
        );
        assert!(!db.has_modified_records());
        db.flush_query_log();
        let rows = table()
            .insert_or_ignore_returning(
                &[item("a", "ignored"), item("c", "three")],
                &["item_key as key", "code"],
                Some(&["code"]),
            )
            .await
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert!(matches!(rows[0].get("key"), Some(Value::Integer(_))));
        assert_eq!(rows[0].get("code"), Some(&"c".into()));
        assert!(db.has_modified_records());
        assert_eq!(db.get_query_log()[0].read_write_type, QueryRole::Write);
        assert!(
            table()
                .insert_or_ignore_returning(&[item("d", "three")], &["item_key"], Some(&["code"]))
                .await
                .is_err()
        );
        assert_eq!(
            table()
                .r#where("code", "=", "d")
                .count_column("*")
                .await
                .unwrap(),
            0
        );

        db.forget_record_modification_state();
        let mut transaction = db.begin_transaction().await.unwrap();
        let rows = transaction
            .table("result_items")
            .insert_or_ignore_returning(&[item("e", "rollback")], &["code"], None)
            .await
            .unwrap();
        assert_eq!(rows[0].get("code"), Some(&"e".into()));
        assert!(db.has_modified_records());
        transaction.roll_back(None).await.unwrap();
        assert_eq!(
            table()
                .r#where("code", "=", "e")
                .count_column("*")
                .await
                .unwrap(),
            0
        );
        assert!(matches!(
            table()
                .insert_or_ignore_returning(&[item("x", "invalid")], &[], None)
                .await,
            Err(DatabaseError::InvalidQuery("insert returning columns"))
        ));
        db.unprepared("drop table app_result_archive")
            .await
            .unwrap();
        db.unprepared("drop table app_result_items").await.unwrap();
    }
    let sql_server = connection(json!({"url":"sqlsrv://sa:fixture@localhost/unused"}));
    let rows = &[record([("code", "untouched".into())])];
    let mut source = sql_server.table("source");
    assert!(matches!(
        sql_server.table("dest").insert_or_ignore(rows).await,
        Err(DatabaseError::UnsupportedOperation("insert or ignore"))
    ));
    assert!(matches!(
        sql_server
            .table("dest")
            .insert_or_ignore_using(&["code"], &mut source)
            .await,
        Err(DatabaseError::UnsupportedOperation("insert or ignore"))
    ));
    if let Some(url) = mysql_url() {
        let mysql = connection(json!({"url":url}));
        assert!(matches!(
            mysql
                .table("unused")
                .insert_or_ignore_returning(rows, &["code"], None)
                .await,
            Err(DatabaseError::UnsupportedOperation(
                "insert or ignore returning"
            ))
        ));
    }
}

#[tokio::test]
async fn update_assignments_accept_values_expressions_and_scalar_queries() {
    let sqlite = connection(json!({"driver":"sqlite","database":":memory:","prefix":"app_"}));
    let postgres = std::env::var("TEST_POSTGRES_UPDATE_VALUES_URL").ok();
    assert!(postgres.is_some() || std::env::var_os("REQUIRE_POSTGRES_UPDATE_VALUES").is_none());
    let sql_server = std::env::var("TEST_SQL_SERVER_URL").ok();
    assert!(sql_server.is_some() || std::env::var_os("REQUIRE_SQL_SERVER").is_none());
    let mut databases = vec![(sqlite, "sqlite", "text")];
    for (url, driver, json_type) in [
        (mysql_url(), "mysql", "json"),
        (
            std::env::var("TEST_MARIADB_UPDATE_VALUES_URL").ok(),
            "mariadb",
            "json",
        ),
        (postgres, "pgsql", "jsonb"),
        (sql_server, "sqlsrv", "nvarchar(max)"),
    ] {
        if let Some(url) = url {
            databases.push((
                connection(json!({"url":url,"prefix":"app_"})),
                driver,
                json_type,
            ));
        }
    }

    for (db, driver, json_type) in databases {
        for sql in [
            format!("create table app_credit_accounts (id int primary key, credits int, enabled int, note varchar(40), options {json_type})"),
            "create table app_credit_events (account_id int, amount int, state varchar(40))".into(),
            "insert into app_credit_accounts values (1,0,0,'original','{}'), (2,0,0,'original','{}'), (3,0,0,'original','{}')".into(),
            "insert into app_credit_events values (1,5,'posted'), (2,4,'posted'), (2,5,'posted'), (2,99,'draft')".into(),
        ] {
            db.unprepared(&sql).await.unwrap();
        }
        let mut transaction = db.begin_transaction().await.unwrap();
        let accounts = transaction.table("credit_accounts as a");
        let mut credits = accounts
            .subquery("credit_events as e")
            .select_raw("sum(amount)", vec![])
            .where_column("e.account_id", "=", "a.id")
            .r#where("e.state", "=", "posted");
        db.enable_query_log();
        assert_eq!(
            accounts
                .r#where("a.id", ">", 1)
                .order_by_column("a.id", "asc")
                .limit(1)
                .update_with(BTreeMap::from([
                    ("credits".into(), UpdateValue::Subquery(&mut credits)),
                    ("enabled".into(), 1.into()),
                    (
                        "note".into(),
                        Expression::new("coalesce(?, 'unset')")
                            .with_bindings(vec!["posted total".into()])
                            .into()
                    ),
                ]))
                .await
                .unwrap(),
            1,
            "{driver}"
        );
        let log = &db.get_query_log()[0];
        assert!(log.query.contains(" = (select sum(amount)"), "{driver}");
        assert!(matches!(&log.bindings, QueryBindings::Positional(values)
            if values == &["posted".into(), 1.into(), "posted total".into(), 1.into()]));
        let row = transaction
            .table("credit_accounts")
            .r#where("id", "=", 2)
            .first_row()
            .await
            .unwrap()
            .unwrap();
        assert_eq!(row.get("credits"), Some(&9.into()));
        assert_eq!(row.get("enabled"), Some(&1.into()));
        assert_eq!(row.get("note"), Some(&"posted total".into()));
        assert_eq!(
            transaction
                .table("credit_accounts")
                .r#where("id", "=", 3)
                .value_untyped("credits")
                .await
                .unwrap(),
            0.into()
        );
        transaction.roll_back(None).await.unwrap();
        assert_eq!(
            db.table("credit_accounts")
                .r#where("id", "=", 2)
                .value_untyped("credits")
                .await
                .unwrap(),
            0.into()
        );

        let account = db.table("credit_accounts as a").r#where("a.id", "=", 3);
        let mut empty = account
            .subquery("credit_events as e")
            .select(["e.amount"])
            .where_column("e.account_id", "=", "a.id");
        account
            .update_with(BTreeMap::from([(
                "credits".into(),
                UpdateValue::Subquery(&mut empty),
            )]))
            .await
            .unwrap();
        assert_eq!(
            db.table("credit_accounts")
                .r#where("id", "=", 3)
                .value_untyped("credits")
                .await
                .unwrap(),
            Value::Null
        );

        let foreign = connection(json!({"driver":"sqlite","database":":memory:"}));
        assert!(matches!(
            db.table("credit_accounts")
                .update_with(BTreeMap::from([(
                    "credits".into(),
                    UpdateValue::Subquery(&mut foreign.table("outside"))
                ),]))
                .await,
            Err(DatabaseError::InvalidQuery("subquery connection"))
        ));

        if matches!(driver, "mysql" | "mariadb" | "pgsql") {
            let expression = if driver == "pgsql" {
                "to_jsonb(cast(? as text))"
            } else {
                "concat(?, '')"
            };
            assert_eq!(
                db.table("credit_accounts")
                    .r#where("id", "=", 2)
                    .update_with(BTreeMap::from([
                        (
                            "options->label".into(),
                            Expression::new(expression)
                                .with_bindings(vec!["posted".into()])
                                .into()
                        ),
                        ("options->rank".into(), 2.into()),
                    ]))
                    .await
                    .unwrap(),
                1
            );
            assert_eq!(
                db.table("credit_accounts")
                    .where_json_contains("options->label", json!("posted"))
                    .value_untyped("id")
                    .await
                    .unwrap(),
                2.into()
            );
        }
        db.unprepared("drop table app_credit_events").await.unwrap();
        db.unprepared("drop table app_credit_accounts")
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn locked_aggregates_preserve_the_lock_and_their_source_rows() {
    let mut databases = vec![connection(json!({"driver":"sqlite","database":":memory:"}))];
    if let Some(url) = mysql_url() {
        databases.push(connection(json!({"url":url,"max_connections":3})));
    }
    match std::env::var("TEST_POSTGRES_URL") {
        Ok(url) => databases.push(connection(json!({"url":url,"max_connections":3}))),
        Err(_) => assert!(std::env::var_os("REQUIRE_POSTGRES").is_none()),
    }
    for db in databases {
        let driver = db.get_driver_name();
        db.unprepared(
            "create table aggregate_lock_rows (id int primary key, category int, amount int)",
        )
        .await
        .unwrap();
        db.unprepared("insert into aggregate_lock_rows values (1, 1, 10), (2, 1, 20), (3, 2, 30)")
            .await
            .unwrap();
        let mut holder = db.begin_transaction().await.unwrap();
        let limited = holder
            .table("aggregate_lock_rows")
            .order_by_column("id", "desc")
            .limit(1)
            .lock_for_update()
            .count()
            .await
            .unwrap();
        assert_eq!(limited, 1);
        if driver != "sqlite" {
            let mut reader = db.begin_transaction().await.unwrap();
            assert_aggregate_lock_conflict(&mut reader, driver, 3).await;
            reader.roll_back(None).await.unwrap();
            let mut reader = db.begin_transaction().await.unwrap();
            assert_eq!(
                reader
                    .table("aggregate_lock_rows")
                    .r#where("id", "=", 1)
                    .lock("for update nowait")
                    .count()
                    .await
                    .unwrap(),
                1
            );
            reader.roll_back(None).await.unwrap();
        }
        holder.roll_back(None).await.unwrap();

        let mut holder = db.begin_transaction().await.unwrap();
        assert_eq!(
            holder
                .table("aggregate_lock_rows")
                .order_by_column("id", "desc")
                .limit(1)
                .lock_for_update()
                .sum::<i64>("amount")
                .await
                .unwrap(),
            Some(30),
        );
        if driver != "sqlite" {
            let mut reader = db.begin_transaction().await.unwrap();
            let skipped = reader
                .table("aggregate_lock_rows")
                .r#where("id", "=", 3)
                .skip_locked()
                .max::<i64>("amount")
                .await
                .unwrap();
            assert_eq!(skipped, None);
            assert_eq!(
                reader
                    .table("aggregate_lock_rows")
                    .r#where("id", "=", 1)
                    .no_wait()
                    .max::<i64>("amount")
                    .await
                    .unwrap(),
                Some(10),
            );
            let error = reader
                .table("aggregate_lock_rows")
                .r#where("id", "=", 3)
                .no_wait()
                .max::<i64>("amount")
                .await
                .unwrap_err();
            if driver == "pgsql" {
                assert_postgres_error_code(&error, "55P03");
            } else {
                assert_eq!(error.as_server_error().unwrap().mysql_errno, Some(3572));
            }
            reader.roll_back(None).await.unwrap();
        }
        holder.roll_back(None).await.unwrap();

        let mut holder = db.begin_transaction().await.unwrap();
        let max = holder
            .table("aggregate_lock_rows")
            .r#where("id", "=", 1)
            .select_raw("? as amount", vec![99.into()])
            .lock_for_update()
            .max_untyped("aggregate_lock_rows.amount")
            .await
            .unwrap();
        assert_eq!(max, 10.into());
        let max = holder
            .table("aggregate_lock_rows")
            .r#where("id", "=", 1)
            .select_raw("? as amount", vec![99.into()])
            .lock_for_update()
            .max::<i64>("aggregate_lock_rows.amount")
            .await
            .unwrap();
        assert_eq!(max, Some(10));
        if driver != "sqlite" {
            let mut reader = db.begin_transaction().await.unwrap();
            assert_aggregate_lock_conflict(&mut reader, driver, 1).await;
            reader.roll_back(None).await.unwrap();
        }
        holder.roll_back(None).await.unwrap();

        let mut holder = db.begin_transaction().await.unwrap();
        let sum = holder
            .table("aggregate_lock_rows")
            .r#where("id", "=", 2)
            .shared_lock()
            .numeric_aggregate(
                "sum",
                Expression::new("amount + ?").with_bindings(vec![1.into()]),
            )
            .await
            .unwrap();
        assert!(
            matches!(
                sum,
                Value::Integer(21) | Value::Unsigned(21) | Value::Real(21.0)
            ),
            "{sum:?}"
        );
        if driver != "sqlite" {
            let mut reader = db.begin_transaction().await.unwrap();
            assert_eq!(
                reader
                    .table("aggregate_lock_rows")
                    .r#where("id", "=", 2)
                    .shared_lock()
                    .count()
                    .await
                    .unwrap(),
                1
            );
            assert_aggregate_lock_conflict(&mut reader, driver, 2).await;
            reader.roll_back(None).await.unwrap();
        }
        holder.roll_back(None).await.unwrap();

        for shape in ["group", "distinct", "having"] {
            let mut holder = db.begin_transaction().await.unwrap();
            let base = holder.table("aggregate_lock_rows").lock_for_update();
            let query = match shape {
                "group" => base.group_by(["category"]),
                "distinct" => base.select(["category"]).distinct(),
                _ => base
                    .select([col("amount").sum().alias("total")])
                    .having(col("amount").sum().gt(0)),
            };
            let result = query.count().await;
            if driver == "pgsql" {
                let error = result.unwrap_err();
                assert_postgres_error_code(&error, "0A000");
            } else {
                assert_eq!(result.unwrap(), if shape == "having" { 1 } else { 2 });
                if driver == "mysql" {
                    let mut reader = db.begin_transaction().await.unwrap();
                    assert_aggregate_lock_conflict(&mut reader, driver, 1).await;
                    reader.roll_back(None).await.unwrap();
                }
            }
            holder.roll_back(None).await.unwrap();
        }

        let mut other = db.table("aggregate_lock_rows").r#where("id", "=", 2);
        let union = db
            .table("aggregate_lock_rows")
            .r#where("id", "=", 1)
            .union_all(&mut other)
            .unwrap()
            .lock_for_update();
        assert!(matches!(
            union.count().await,
            Err(DatabaseError::InvalidQuery("联合聚合查询不支持行锁"))
        ));
        assert!(matches!(
            union.sum::<i64>("amount").await.unwrap_err().original(),
            DatabaseError::InvalidQuery("联合聚合查询不支持行锁")
        ));
        let rows = || db.table("aggregate_lock_rows").select(["amount"]);
        let compound = Db::union_all([rows(), rows()]).unwrap().skip_locked();
        assert!(matches!(
            compound.count().await.unwrap_err().original(),
            DatabaseError::InvalidQuery("联合查询不能锁定行")
        ));
        assert!(matches!(
            compound.sum::<i64>("amount").await.unwrap_err().original(),
            DatabaseError::InvalidQuery("联合查询不能锁定行")
        ));
        db.unprepared("drop table aggregate_lock_rows")
            .await
            .unwrap();
    }
}

async fn assert_aggregate_lock_conflict(
    reader: &mut openrust::database::Transaction,
    driver: &str,
    id: i32,
) {
    let error = reader
        .table("aggregate_lock_rows")
        .r#where("id", "=", id)
        .lock("for update nowait")
        .count()
        .await
        .unwrap_err();
    if driver == "pgsql" {
        assert_postgres_error_code(&error, "55P03");
    } else {
        assert_eq!(
            error.as_server_error().unwrap().mysql_errno,
            Some(3572),
            "{error}"
        );
    }
}

fn assert_postgres_error_code(error: &DatabaseError, expected: &str) {
    let code = &error.as_server_error().unwrap().code;
    assert_eq!(code.as_deref(), Some(expected), "{error}");
}

#[tokio::test]
async fn native_query_locks_skip_and_revisit_rows() {
    let sqlite = connection(json!({"driver":"sqlite","database":":memory:"}));
    assert_eq!(
        sqlite
            .table("lock_rows")
            .lock("for update skip locked")
            .to_sql()
            .unwrap()
            .text(),
        sqlite.table("lock_rows").to_sql().unwrap().text()
    );
    let postgres = std::env::var("TEST_POSTGRES_LOCK_URL").ok();
    assert!(postgres.is_some() || std::env::var_os("REQUIRE_POSTGRES_LOCK").is_none());
    let sql_server = std::env::var("TEST_SQL_SERVER_URL").ok();
    assert!(sql_server.is_some() || std::env::var_os("REQUIRE_SQL_SERVER").is_none());
    for (url, native, before_where) in [
        (mysql_url(), "for update skip locked", false),
        (postgres, "for update skip locked", false),
        (sql_server, "WITH (updlock, rowlock, readpast)", true),
    ] {
        let Some(url) = url else { continue };
        let db = connection(json!({"url":url, "max_connections":3, "acquire_timeout":5}));
        db.unprepared("create table lock_rows (id int primary key)")
            .await
            .unwrap();
        db.unprepared("insert into lock_rows values (1), (2)")
            .await
            .unwrap();
        if before_where {
            db.unprepared("create index idx_lock_id on lock_rows (id)")
                .await
                .unwrap();
            let combination = db
                .table("lock_rows")
                .force_index("idx_lock_id")
                .lock(native);
            assert!(
                combination
                    .to_sql()
                    .unwrap()
                    .text()
                    .contains("with (updlock, rowlock, readpast, index([idx_lock_id]))")
            );
            assert_eq!(
                combination
                    .r#where("id", "=", 1)
                    .value_untyped("id")
                    .await
                    .unwrap(),
                1.into()
            );
            assert!(matches!(
                db.table("lock_rows")
                    .force_index("idx_lock_id")
                    .lock("not a hint list")
                    .to_sql(),
                Err(DatabaseError::InvalidQuery(
                    "SQL Server combined table hints"
                ))
            ));
            db.unprepared("drop index idx_lock_id on lock_rows")
                .await
                .unwrap();
        }
        let default = db
            .table("lock_rows")
            .lock_for_update()
            .to_sql()
            .unwrap()
            .text()
            .to_owned();
        assert_eq!(
            db.table("lock_rows")
                .lock(native)
                .lock(true)
                .to_sql()
                .unwrap()
                .text(),
            default
        );
        assert_eq!(
            db.table("lock_rows").lock(false).to_sql().unwrap().text(),
            db.table("lock_rows").shared_lock().to_sql().unwrap().text()
        );
        let mut holder = db.begin_transaction().await.unwrap();
        assert_eq!(
            holder
                .table("lock_rows")
                .lock(true)
                .r#where("id", "=", 1)
                .value_untyped("id")
                .await
                .unwrap(),
            1.into()
        );
        let mut reader = db.begin_transaction().await.unwrap();
        let skipped = reader
            .table("lock_rows")
            .skip_locked()
            .order_by_column("id", "asc")
            .value_untyped("id");
        assert_eq!(
            tokio::time::timeout(std::time::Duration::from_secs(5), skipped)
                .await
                .unwrap()
                .unwrap(),
            2.into()
        );
        let conflict = reader
            .table("lock_rows")
            .shared_lock()
            .no_wait()
            .r#where("id", "=", 1)
            .value_untyped("id");
        assert!(
            tokio::time::timeout(std::time::Duration::from_secs(5), conflict)
                .await
                .unwrap()
                .is_err()
        );
        reader.roll_back(None).await.unwrap();
        let mut reader = db.begin_transaction().await.unwrap();
        let query = reader
            .table("lock_rows")
            .lock(native)
            .r#where("id", ">", 0)
            .order_by_column("id", "asc");
        let sql = query.to_sql().unwrap().text().to_owned();
        assert_eq!(
            sql.find(native).unwrap() < sql.find(" where ").unwrap(),
            before_where
        );
        assert_eq!(query.get_bindings().unwrap(), [0.into()]);
        assert_eq!(
            tokio::time::timeout(std::time::Duration::from_secs(5), query.value_untyped("id"))
                .await
                .unwrap()
                .unwrap(),
            2.into()
        );
        reader.roll_back(None).await.unwrap();
        holder.roll_back(None).await.unwrap();
        let mut reader = db.begin_transaction().await.unwrap();
        assert_eq!(
            reader
                .table("lock_rows")
                .lock(native.to_owned())
                .order_by_column("id", "asc")
                .value_untyped("id")
                .await
                .unwrap(),
            1.into()
        );
        reader.commit().await.unwrap();
        db.unprepared("drop table lock_rows").await.unwrap();
    }
}

#[tokio::test]
async fn query_index_hints_follow_driver_rules() {
    let sqlite = connection(json!({"driver":"sqlite","database":":memory:"}));
    sqlite
        .unprepared(
            "create table index_items (id integer primary key, score int);
        create index idx_score on index_items (score);
        insert into index_items values (1, 7), (2, 8);",
        )
        .await
        .unwrap();
    let table = || sqlite.table("index_items as i");
    let query = table()
        .use_index("unused")
        .force_index(" idx_score ")
        .r#where("i.score", "=", 7);
    assert!(
        query
            .to_sql()
            .unwrap()
            .text()
            .contains(r#"as "i" indexed by idx_score where"#)
    );
    assert_eq!(query.get_bindings().unwrap(), [7.into()]);
    assert_eq!(query.value_untyped("i.id").await.unwrap(), 1.into());
    for query in [
        table().use_index("ignored"),
        table().force_index("idx_score").ignore_index("ignored"),
        table().force_index("PRIMARY"),
        table().force_index("idx_score, other"),
    ] {
        assert_eq!(
            query.to_sql().unwrap().text(),
            table().to_sql().unwrap().text()
        );
    }
    assert!(matches!(
        table().force_index("idx_score, invalid-name").to_sql(),
        Err(DatabaseError::InvalidQuery("index name"))
    ));
    sqlite.enable_query_log();
    assert_eq!(
        sqlite
            .table("index_items")
            .force_index("idx_score")
            .r#where("score", "=", 8)
            .limit(1)
            .update(record([("score", 9.into())]))
            .await
            .unwrap(),
        1
    );
    assert!(
        sqlite.get_query_log()[0]
            .query
            .contains(r#"from "index_items" indexed by idx_score"#)
    );

    let postgres = connection(json!({"url":"postgres://localhost/index_hints"}));
    assert_eq!(
        postgres
            .table("index_items")
            .force_index("idx_score")
            .to_sql()
            .unwrap()
            .text(),
        postgres.table("index_items").to_sql().unwrap().text()
    );

    for url in [mysql_url(), std::env::var("TEST_MARIADB_INDEX_URL").ok()]
        .into_iter()
        .flatten()
    {
        let db = connection(json!({"url":url, "prefix":"app_"}));
        db.unprepared(
            "create table app_index_items (id int primary key, score int, index idx_score (score))",
        )
        .await
        .unwrap();
        db.unprepared("insert into app_index_items values (1, 7), (2, 8)")
            .await
            .unwrap();
        let table = || db.table("index_items as i").r#where("i.score", "=", 7);
        for (query, expected) in [
            (
                table().use_index("PRIMARY,idx_score"),
                "use index (PRIMARY,idx_score)",
            ),
            (
                table().use_index("PRIMARY").force_index("idx_score"),
                "force index (idx_score)",
            ),
            (
                table().ignore_index("idx_score"),
                "ignore index (idx_score)",
            ),
        ] {
            assert!(query.to_sql().unwrap().text().contains(expected));
            assert_eq!(query.get_bindings().unwrap(), [7.into()]);
            assert_eq!(query.value_untyped("i.id").await.unwrap(), 1.into());
        }
        for invalid in ["", "idx_score,", "idx.score", "idx_score --"] {
            assert!(matches!(
                table().force_index(invalid).to_sql(),
                Err(DatabaseError::InvalidQuery("index name"))
            ));
        }
        db.unprepared("drop table app_index_items").await.unwrap();
    }
}

#[tokio::test]
async fn sql_server_combines_index_and_lock_hints() {
    let Ok(url) = std::env::var("TEST_SQL_SERVER_URL") else {
        assert!(std::env::var_os("REQUIRE_SQL_SERVER").is_none());
        return;
    };
    let db = connection(json!({"url":url, "prefix":"app_"}));
    db.unprepared(
        "create table dbo.app_index_items (id int primary key, score int);
        create index idx_score on dbo.app_index_items (score);
        insert into dbo.app_index_items values (1, 7), (2, 8);",
    )
    .await
    .unwrap();
    let table = || db.table("dbo.index_items as i").r#where("i.score", "=", 7);
    assert_eq!(
        table().use_index("ignored").to_sql().unwrap().text(),
        table().to_sql().unwrap().text()
    );
    assert_eq!(
        table().ignore_index("ignored").to_sql().unwrap().text(),
        table().to_sql().unwrap().text()
    );
    assert!(matches!(
        table().force_index("idx_score, another").to_sql(),
        Err(DatabaseError::InvalidQuery("index name"))
    ));
    let query = table().force_index("idx_score");
    assert!(
        query
            .to_sql()
            .unwrap()
            .text()
            .contains("as [app_i] with (index([idx_score])) where")
    );
    assert_eq!(query.value_untyped("i.id").await.unwrap(), 1.into());
    let mut transaction = db.begin_transaction().await.unwrap();
    let query = transaction
        .table("dbo.index_items as i")
        .force_index("idx_score")
        .lock_for_update()
        .r#where("i.score", "=", 7);
    assert!(
        query
            .to_sql()
            .unwrap()
            .text()
            .contains("with (rowlock, updlock, holdlock, index([idx_score]))")
    );
    assert_eq!(query.value_untyped("i.id").await.unwrap(), 1.into());
    transaction.roll_back(None).await.unwrap();
    db.unprepared("drop table dbo.app_index_items")
        .await
        .unwrap();
}

#[tokio::test]
async fn cross_and_straight_join_variants() {
    let mut connections = vec![(
        connection(json!({"driver":"sqlite","database":":memory:","prefix":"app_"})),
        false,
    )];
    if let Some(url) = mysql_url() {
        connections.push((connection(json!({"url":url, "prefix":"app_"})), true));
    }
    if let Ok(url) = std::env::var("TEST_MARIADB_JOIN_URL") {
        connections.push((connection(json!({"url":url, "prefix":"app_"})), true));
    }
    for (db, mysql_family) in connections {
        for sql in [
            "CREATE TABLE app_join_orders (id int PRIMARY KEY)",
            "CREATE TABLE app_join_labels (order_id int, code varchar(20))",
            "INSERT INTO app_join_orders VALUES (1), (2), (3)",
            "INSERT INTO app_join_labels VALUES (1, 'blue'), (2, 'blue'), (3, 'red')",
        ] {
            db.unprepared(sql).await.unwrap();
        }
        let orders = || db.table("join_orders as o");
        let mut labels = orders()
            .subquery("join_labels")
            .r#where("code", "=", "blue");
        let cross = orders()
            .cross_join_sub(&mut labels, "b")
            .unwrap()
            .r#where("o.id", ">", 1)
            .order_by_column("o.id", "asc");
        assert!(
            cross
                .to_sql()
                .unwrap()
                .text()
                .contains(" cross join (select")
        );
        assert_eq!(cross.get_bindings().unwrap(), ["blue".into(), 1.into()]);
        assert_eq!(
            cross.pluck_values("o.id").await.unwrap(),
            [2.into(), 2.into(), 3.into(), 3.into()]
        );

        let straight = orders().straight_join("join_labels as b", "o.id", "=", "b.order_id");
        let straight_sub = orders()
            .straight_join_sub(&mut labels, "b", |join| {
                join.on("o.id", "=", "b.order_id")
                    .r#where("b.order_id", ">", 1)
            })
            .unwrap()
            .r#where("o.id", "<", 4);
        if mysql_family {
            assert!(
                straight
                    .to_sql()
                    .unwrap()
                    .text()
                    .contains(" straight_join `app_join_labels` as `app_b` on ")
            );
            assert_eq!(straight.count_column("*").await.unwrap(), 3);
            assert_eq!(
                straight_sub.get_bindings().unwrap(),
                ["blue".into(), 1.into(), 4.into()]
            );
            assert_eq!(straight_sub.pluck_values("o.id").await.unwrap(), [2.into()]);
            assert_eq!(
                orders()
                    .straight_join_where("join_labels as b", "b.code", "=", "red")
                    .r#where("o.id", "=", 1)
                    .count_column("*")
                    .await
                    .unwrap(),
                1
            );
            assert_eq!(
                orders()
                    .straight_join_with("join_labels as b", |join| {
                        join.on("o.id", "=", "b.order_id")
                            .r#where("b.code", "=", "red")
                    })
                    .value_untyped("o.id")
                    .await
                    .unwrap(),
                3.into()
            );
        } else {
            assert!(matches!(
                straight.to_sql(),
                Err(DatabaseError::UnsupportedOperation("straight joins"))
            ));
            assert!(matches!(
                straight_sub.get_rows().await,
                Err(DatabaseError::UnsupportedOperation("straight joins"))
            ));
        }
        db.unprepared("DROP TABLE app_join_labels").await.unwrap();
        db.unprepared("DROP TABLE app_join_orders").await.unwrap();
    }
}

#[tokio::test]
async fn postgres_bounded_update_preserves_other_partitions() {
    let Ok(url) = std::env::var("TEST_POSTGRES_BOUNDED_WRITES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES_BOUNDED_WRITES").is_none());
        return;
    };
    let db = connection(json!({"url":url, "prefix":"app_"}));
    db.unprepared(
        "CREATE TABLE app_bounded_writes (id int primary key, score int) PARTITION BY RANGE (id);
         CREATE TABLE app_bounded_low PARTITION OF app_bounded_writes FOR VALUES FROM (0) TO (10);
         CREATE TABLE app_bounded_high PARTITION OF app_bounded_writes FOR VALUES FROM (10) TO (20);
         INSERT INTO app_bounded_writes VALUES (1, 0), (11, 0);",
    )
    .await
    .unwrap();
    let updated = db
        .table("bounded_writes as b")
        .r#where("b.id", "=", 1)
        .limit(1)
        .update(record([("score", 7.into())]))
        .await
        .unwrap();
    assert_eq!(updated, 1);
    assert_eq!(
        db.table("bounded_writes")
            .r#where("id", "=", 1)
            .value_untyped("score")
            .await
            .unwrap(),
        7.into()
    );
    assert_eq!(
        db.table("bounded_writes")
            .r#where("id", "=", 11)
            .value_untyped("score")
            .await
            .unwrap(),
        0.into()
    );
    db.unprepared("DROP TABLE app_bounded_writes")
        .await
        .unwrap();
}

#[tokio::test]
async fn postgres_update_from_sources_conditions_and_rollback() {
    let sqlite = connection(json!({"driver":"sqlite","database":":memory:"}));
    assert!(matches!(
        sqlite
            .table("unused")
            .update_from(record([("score", 1.into())]))
            .await,
        Err(DatabaseError::UnsupportedOperation("updateFrom"))
    ));
    let Ok(url) = std::env::var("TEST_POSTGRES_UPDATE_FROM_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES_UPDATE_FROM").is_none());
        return;
    };
    let db = connection(json!({"url":url, "prefix":"app_"}));
    db.unprepared(
        "CREATE SCHEMA update_probe;
         CREATE TABLE update_probe.app_orders (id int PRIMARY KEY, region int, score int, options jsonb);
         CREATE TABLE update_probe.app_prices (order_id int, amount int, currency text, options jsonb);
         CREATE TABLE update_probe.app_regions (id int PRIMARY KEY, name text);
         INSERT INTO update_probe.app_orders VALUES (1, 1, 0, '{}'), (2, 1, 0, '{}'), (3, 2, 0, '{}');
         INSERT INTO update_probe.app_prices VALUES (1, 10, 'USD', '{}'), (2, 8, 'USD', '{}'), (3, 15, 'USD', '{}'), (1, 40, 'EUR', '{}');
         INSERT INTO update_probe.app_regions VALUES (1, 'west'), (2, 'east');",
    ).await.unwrap();

    let mut transaction = db.begin_transaction().await.unwrap();
    let orders = transaction.table("update_probe.orders as o");
    let mut prices = orders
        .subquery("update_probe.prices")
        .r#where("currency", "=", "USD");
    db.enable_query_log();
    assert_eq!(
        orders
            .select_raw("?", vec![999.into()])
            .join_sub(&mut prices, "p", |join| join
                .on("o.id", "=", "p.order_id")
                .r#where("p.amount", ">", 9))
            .unwrap()
            .join_with("update_probe.regions as r", |join| join
                .on("o.region", "=", "r.id")
                .r#where("r.name", "=", "west"))
            .r#where("o.id", ">", 0)
            .limit(0)
            .update_from(BTreeMap::from([
                (
                    "o.score".into(),
                    ValueOperand::from(
                        Expression::new(r#""app_p"."amount" + ?"#).with_bindings(vec![2.into()])
                    )
                ),
                ("o.options->active".into(), true.into()),
                (
                    "o.options->note".into(),
                    Expression::new("to_jsonb(cast(? as text))")
                        .with_bindings(vec!["checked".into()])
                        .into()
                ),
            ]))
            .await
            .unwrap(),
        1
    );
    let logged = &db.get_query_log()[0];
    assert!(logged.query.contains(r#"update "update_probe"."app_orders" as "app_o" set "score" = "app_p"."amount" + ?, "options" = jsonb_set(jsonb_set(coalesce("app_o"."options"::jsonb, '{}'::jsonb)"#));
    assert!(logged.query.contains(r#"from (select * from "update_probe"."app_prices" where "currency" = ?) as "app_p", "update_probe"."app_regions" as "app_r" where "app_o"."id" > ? and "app_o"."id" = "app_p"."order_id""#));
    assert!(
        matches!(&logged.bindings, QueryBindings::Positional(values) if values == &[
            2.into(), "active".into(), Value::Json(json!(true)), "note".into(), "checked".into(),
            "USD".into(), 0.into(), 9.into(), "west".into()
        ])
    );
    let updated = transaction
        .table("update_probe.orders")
        .r#where("id", "=", 1)
        .get_rows()
        .await
        .unwrap();
    assert_eq!(updated[0].get("score"), Some(&12.into()));
    assert_eq!(
        updated[0].get("options"),
        Some(&Value::Json(json!({"active": true, "note": "checked"})))
    );
    transaction.roll_back(None).await.unwrap();
    assert_eq!(
        db.table("update_probe.orders")
            .r#where("score", "=", 0)
            .count_column("*")
            .await
            .unwrap(),
        3
    );

    assert_eq!(
        db.table("update_probe.orders as o")
            .join_with("update_probe.regions as r", |join| join
                .on("o.region", "=", "r.id")
                .r#where("r.name", "=", "east"))
            .update_from(record([("score", 5.into())]))
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        db.table("update_probe.orders")
            .r#where("score", "=", 5)
            .value_untyped("id")
            .await
            .unwrap(),
        3.into()
    );
    assert_eq!(
        db.table("update_probe.orders as o")
            .join_with("update_probe.regions as r", |join| join
                .or_on("o.region", "=", "r.id")
                .r#where("r.name", "=", "east"))
            .r#where("o.id", "=", 999)
            .update_from(record([("score", 7.into())]))
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        db.table("update_probe.orders")
            .r#where("score", "=", 7)
            .value_untyped("id")
            .await
            .unwrap(),
        3.into()
    );
    assert_eq!(
        db.table("update_probe.orders")
            .r#where("id", "=", 2)
            .update_from(record([("score", 6.into())]))
            .await
            .unwrap(),
        1
    );
    assert!(matches!(
        db.table("update_probe.orders")
            .update_from(Record::new())
            .await,
        Err(DatabaseError::InvalidQuery("update assignments"))
    ));
    db.unprepared("DROP SCHEMA update_probe CASCADE")
        .await
        .unwrap();
}

#[tokio::test]
async fn correlated_lateral_joins_on_postgres_and_sql_server() {
    for (url_var, required_var, inner_operator, left_operator) in [
        (
            "TEST_POSTGRES_LATERAL_URL",
            "REQUIRE_POSTGRES_LATERAL",
            "inner join lateral",
            "left join lateral",
        ),
        (
            "TEST_SQL_SERVER_URL",
            "REQUIRE_SQL_SERVER",
            "cross apply",
            "outer apply",
        ),
    ] {
        let Ok(url) = std::env::var(url_var) else {
            assert!(std::env::var_os(required_var).is_none());
            continue;
        };
        let db = connection(json!({"url":url, "prefix":"app_"}));
        db.unprepared(
            "CREATE TABLE app_lateral_groups (id int PRIMARY KEY);
             CREATE TABLE app_lateral_items (id int PRIMARY KEY, group_id int, score int);
             INSERT INTO app_lateral_groups VALUES (1), (2), (3);
             INSERT INTO app_lateral_items VALUES (11, 1, 7), (12, 1, 8), (21, 2, 9), (31, 3, 3);",
        )
        .await
        .unwrap();

        let groups = || {
            db.table("lateral_groups as g")
                .select(["g.id", "best.item_id"])
                .select_raw("cast(? as int) as marker", vec![123.into()])
                .r#where("g.id", ">", 0)
                .order_by_column("g.id", "asc")
        };
        let mut items = groups()
            .subquery("lateral_items as i")
            .select(["i.id as item_id"])
            .where_column("i.group_id", "=", "g.id")
            .r#where("i.score", ">", 5)
            .order_by_desc("i.score")
            .limit(1);

        let inner = groups().join_lateral(&mut items, "best").unwrap();
        let sql = inner.to_sql().unwrap().text().to_owned();
        assert!(sql.contains(inner_operator));
        assert_eq!(
            sql.contains(" on true"),
            inner_operator == "inner join lateral"
        );
        assert_eq!(
            inner.get_bindings().unwrap(),
            [123.into(), 5.into(), 0.into()]
        );
        assert_eq!(
            inner.pluck_values("best.item_id").await.unwrap(),
            [12.into(), 21.into()]
        );

        let left = groups().left_join_lateral(&mut items, "best").unwrap();
        assert!(left.to_sql().unwrap().text().contains(left_operator));
        let rows = left.get_rows().await.unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[2].get("id"), Some(&3.into()));
        assert_eq!(rows[2].get("item_id"), Some(&Value::Null));
        assert_eq!(rows[2].get("marker"), Some(&123.into()));

        let other = connection(json!({"url":url, "prefix":"app_"}));
        assert!(matches!(
            groups().join_lateral(&mut other.table("lateral_items"), "best"),
            Err(DatabaseError::InvalidQuery("subquery connection"))
        ));

        let mut transaction = db.begin_transaction().await.unwrap();
        transaction
            .insert("INSERT INTO app_lateral_items VALUES (32, 3, 12)", &[])
            .await
            .unwrap();
        let group = transaction
            .table("lateral_groups as g")
            .r#where("g.id", "=", 3);
        let mut item = group
            .subquery("lateral_items as i")
            .select(["i.id as item_id"])
            .where_column("i.group_id", "=", "g.id")
            .order_by_desc("i.score")
            .limit(1);
        assert_eq!(
            group
                .join_lateral(&mut item, "best")
                .unwrap()
                .value_untyped("best.item_id")
                .await
                .unwrap(),
            32.into()
        );
        transaction.roll_back(None).await.unwrap();
        assert_eq!(
            db.table("lateral_items")
                .r#where("id", "=", 32)
                .count_column("*")
                .await
                .unwrap(),
            0
        );
        db.unprepared("DROP TABLE app_lateral_items; DROP TABLE app_lateral_groups")
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn sql_server_joined_and_bounded_writes() {
    let Ok(url) = std::env::var("TEST_SQL_SERVER_URL") else {
        assert!(std::env::var_os("REQUIRE_SQL_SERVER").is_none());
        return;
    };
    let db = connection(json!({"url":url, "prefix":"app_"}));
    db.unprepared(
        "CREATE TABLE dbo.app_write_probe (id int PRIMARY KEY, group_id int, score int);
         CREATE TABLE dbo.app_write_groups (id int PRIMARY KEY, active int);
         INSERT INTO dbo.app_write_groups VALUES (1, 1), (2, 0);
         INSERT INTO dbo.app_write_probe VALUES (1, 1, 0), (2, 2, 0), (3, 1, 0), (4, 2, 0), (5, 1, 0);",
    ).await.unwrap();

    let table = || db.table("dbo.write_probe");
    let joined = || {
        db.table("dbo.write_probe AS p")
            .join_with("dbo.write_groups as g", |join| {
                join.on("p.group_id", "=", "g.id")
                    .r#where("g.active", "=", 1)
            })
            .r#where("p.id", ">", 1)
    };

    db.enable_query_log();
    assert_eq!(
        joined()
            .select_raw("?", vec![99.into()])
            .limit(1)
            .increment_with("p.score", 7, record([("p.group_id", 1.into())]))
            .await
            .unwrap(),
        2
    );
    let logged = &db.get_query_log()[0];
    assert!(logged.query.starts_with("update [app_p] set [score] = [app_p].[score] + ?, [group_id] = ? from [dbo].[app_write_probe] as [app_p] inner join "));
    assert!(!logged.query.contains("top ("));
    assert!(matches!(&logged.bindings, QueryBindings::Positional(values)
        if values == &[7.into(), 1.into(), 1.into(), 1.into()]));

    db.flush_query_log();
    assert_eq!(
        table()
            .join_columns(
                "dbo.write_groups",
                "write_probe.group_id",
                "=",
                "write_groups.id"
            )
            .r#where("write_probe.id", "=", 3)
            .update(record([("score", 8.into())]))
            .await
            .unwrap(),
        1
    );
    assert!(
        db.get_query_log()[0]
            .query
            .starts_with("update [dbo].[app_write_probe] set ")
    );

    db.flush_query_log();
    assert_eq!(
        table()
            .r#where("id", ">", 2)
            .order_by_raw(
                "case when [id] = ? then 0 else 1 end, [id] desc",
                vec![3.into()]
            )
            .limit(1)
            .update(record([("score", 9.into())]))
            .await
            .unwrap(),
        1
    );
    let logged = &db.get_query_log()[0];
    assert_eq!(
        logged.query,
        "update [app_write_probe] set [score] = ? from (select top (1) * from [dbo].[app_write_probe] where [id] > ? order by case when [id] = ? then 0 else 1 end, [id] desc) as [app_write_probe]"
    );
    assert!(matches!(&logged.bindings, QueryBindings::Positional(values)
        if values == &[9.into(), 2.into(), 3.into()]));
    assert_eq!(
        table()
            .r#where("score", "=", 9)
            .value_untyped("id")
            .await
            .unwrap(),
        3.into()
    );

    assert_eq!(
        table()
            .r#where("group_id", "=", 2)
            .limit(2)
            .update(record([("score", 6.into())]))
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        table()
            .r#where("score", "=", 6)
            .limit(1)
            .offset(3)
            .update(record([("score", 8.into())]))
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        table()
            .r#where("score", "=", 8)
            .limit(0)
            .update(record([("score", 4.into())]))
            .await
            .unwrap(),
        2
    );

    let mut transaction = db.begin_transaction().await.unwrap();
    assert_eq!(
        transaction
            .table("dbo.write_probe as p")
            .r#where("p.id", ">", 1)
            .order_by_column("p.id", "desc")
            .limit(1)
            .delete()
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        transaction
            .table("dbo.write_probe")
            .r#where("id", "=", 5)
            .count_column("*")
            .await
            .unwrap(),
        0
    );
    transaction.roll_back(None).await.unwrap();
    assert_eq!(table().count_column("*").await.unwrap(), 5);

    assert_eq!(joined().delete().await.unwrap(), 2);
    assert_eq!(
        db.table("dbo.write_probe as p")
            .r#where("p.score", "=", 4)
            .limit(1)
            .delete()
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        table()
            .r#where("score", "=", 4)
            .limit(1)
            .delete()
            .await
            .unwrap(),
        1
    );
    assert_eq!(table().value_untyped("id").await.unwrap(), 1.into());
    db.unprepared("DROP TABLE dbo.app_write_probe; DROP TABLE dbo.app_write_groups")
        .await
        .unwrap();
}

#[tokio::test]
async fn sql_server_truncate_and_json_write_boundary() {
    let Ok(url) = std::env::var("TEST_SQL_SERVER_URL") else {
        assert!(std::env::var_os("REQUIRE_SQL_SERVER").is_none());
        return;
    };
    let db = connection(json!({"url":url, "prefix":"app_"}));
    db.unprepared("CREATE SCHEMA truncate_probe").await.unwrap();
    db.statement(
        "CREATE TABLE truncate_probe.app_events (id int IDENTITY(51, 1) PRIMARY KEY, label nvarchar(40), options nvarchar(max))",
        &[],
    ).await.unwrap();
    db.statement("CREATE TABLE dbo.app_events (id int PRIMARY KEY)", &[])
        .await
        .unwrap();
    db.insert("INSERT INTO dbo.app_events VALUES (71)", &[])
        .await
        .unwrap();

    let events = "truncate_probe.events";
    let insert = || {
        record([
            ("label", "seed".into()),
            ("options", Value::Json(json!({"enabled":false}))),
        ])
    };
    assert_eq!(
        db.table(events)
            .insert_get_id_untyped(insert())
            .await
            .unwrap(),
        51.into()
    );
    assert_eq!(
        db.table(events)
            .insert_get_id_untyped(insert())
            .await
            .unwrap(),
        52.into()
    );

    db.enable_query_log();
    assert!(matches!(
        db.table(events)
            .r#where("id", "=", 51)
            .update(record([("options->enabled", true.into())]))
            .await,
        Err(DatabaseError::UnsupportedOperation(
            "SQL Server JSON path update"
        ))
    ));
    assert!(db.get_query_log().is_empty());
    assert_eq!(
        db.table(events)
            .r#where("id", "=", 51)
            .update(record([("options", Value::Json(json!({"enabled":true})))]))
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        db.table(events)
            .where_json_contains("options", json!(true))
            .value_untyped("id")
            .await
            .unwrap(),
        51.into()
    );

    db.statement(
        "CREATE TABLE truncate_probe.app_children (event_id int REFERENCES truncate_probe.app_events (id))",
        &[],
    ).await.unwrap();
    let blocked = db.table(events).truncate().await.unwrap_err();
    assert!(matches!(
        blocked, DatabaseError::SqlServer { source: tiberius::error::Error::Server(error), .. }
            if error.code() == 4712
    ));
    assert_eq!(db.table(events).count_column("*").await.unwrap(), 2);
    db.statement("DROP TABLE truncate_probe.app_children", &[])
        .await
        .unwrap();

    let mut transaction = db.begin_transaction().await.unwrap();
    transaction.table(events).truncate().await.unwrap();
    assert_eq!(
        transaction.table(events).count_column("*").await.unwrap(),
        0
    );
    transaction.roll_back(None).await.unwrap();
    assert_eq!(db.table(events).count_column("*").await.unwrap(), 2);
    assert_eq!(
        db.table(events)
            .insert_get_id_untyped(insert())
            .await
            .unwrap(),
        53.into()
    );

    db.flush_query_log();
    db.table(events)
        .r#where("id", "=", 51)
        .truncate()
        .await
        .unwrap();
    assert_eq!(
        db.get_query_log()[0].query,
        "truncate table [truncate_probe].[app_events]"
    );
    assert_eq!(db.table(events).count_column("*").await.unwrap(), 0);
    assert_eq!(
        db.table("dbo.events").value_untyped("id").await.unwrap(),
        71.into()
    );
    assert_eq!(
        db.table(events)
            .insert_get_id_untyped(insert())
            .await
            .unwrap(),
        51.into()
    );
    assert!(matches!(
        db.table("truncate_probe.events as e").truncate().await,
        Err(DatabaseError::InvalidQuery("truncate table alias"))
    ));
    db.unprepared("DROP TABLE truncate_probe.app_events; DROP TABLE dbo.app_events; DROP SCHEMA truncate_probe")
        .await.unwrap();
}

#[tokio::test]
async fn postgres_truncate_restarts_identities_with_configured_cascade_and_rollback() {
    let Ok(url) = std::env::var("TEST_POSTGRES_TRUNCATE_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES_TRUNCATE").is_none());
        return;
    };
    let db = connection(json!({"url":url, "prefix":"app_"}));
    let restrict = connection(json!({"url":url, "prefix":"app_", "cascade_on_truncate":false}));
    db.statement("CREATE SCHEMA truncate_probe", &[])
        .await
        .unwrap();
    db.statement(
        "CREATE TABLE truncate_probe.app_parents (id integer GENERATED ALWAYS AS IDENTITY (START WITH 11) PRIMARY KEY, label text NOT NULL)",
        &[],
    ).await.unwrap();
    db.statement(
        "CREATE TABLE truncate_probe.app_children (id integer GENERATED ALWAYS AS IDENTITY (START WITH 101) PRIMARY KEY, parent_id integer NOT NULL REFERENCES truncate_probe.app_parents (id))",
        &[],
    ).await.unwrap();
    db.statement("CREATE TABLE public.app_parents (id integer)", &[])
        .await
        .unwrap();
    db.insert("INSERT INTO public.app_parents VALUES (71)", &[])
        .await
        .unwrap();
    db.insert(
        "INSERT INTO truncate_probe.app_parents (label) VALUES ('one'), ('two')",
        &[],
    )
    .await
    .unwrap();
    db.insert(
        "INSERT INTO truncate_probe.app_children (parent_id) VALUES (11), (12)",
        &[],
    )
    .await
    .unwrap();

    let parents = "truncate_probe.parents";
    let children = "truncate_probe.children";
    let error = restrict.table(parents).truncate().await.unwrap_err();
    assert_postgres_error_code(&error, "0A000");
    assert_eq!(db.table(parents).count_column("*").await.unwrap(), 2);
    assert_eq!(db.table(children).count_column("*").await.unwrap(), 2);

    let mut transaction = db.begin_transaction().await.unwrap();
    transaction.table(parents).truncate().await.unwrap();
    assert_eq!(
        transaction.table(parents).count_column("*").await.unwrap(),
        0
    );
    assert_eq!(
        transaction.table(children).count_column("*").await.unwrap(),
        0
    );
    assert_eq!(
        transaction
            .table(parents)
            .insert_get_id_untyped(record([("label", "rolled back".into())]))
            .await
            .unwrap(),
        11.into(),
    );
    transaction.roll_back(None).await.unwrap();
    assert_eq!(db.table(parents).count_column("*").await.unwrap(), 2);
    assert_eq!(db.table(children).count_column("*").await.unwrap(), 2);
    assert_eq!(
        db.table(parents)
            .insert_get_id_untyped(record([("label", "next".into())]))
            .await
            .unwrap(),
        13.into(),
    );

    db.enable_query_log();
    db.table(parents).truncate().await.unwrap();
    assert_eq!(
        db.get_query_log()[0].query,
        r#"truncate table "truncate_probe"."app_parents" restart identity cascade"#,
    );
    assert_eq!(db.table(parents).count_column("*").await.unwrap(), 0);
    assert_eq!(db.table(children).count_column("*").await.unwrap(), 0);
    assert_eq!(
        db.table("public.parents")
            .value_untyped("id")
            .await
            .unwrap(),
        71.into()
    );
    assert_eq!(
        db.table(parents)
            .insert_get_id_untyped(record([("label", "restart".into())]))
            .await
            .unwrap(),
        11.into(),
    );
    assert_eq!(
        db.table(children)
            .insert_get_id_untyped(record([("parent_id", 11.into())]))
            .await
            .unwrap(),
        101.into(),
    );
    let mut transaction = db.begin_transaction().await.unwrap();
    transaction
        .table("truncate_probe.parents as p")
        .truncate()
        .await
        .unwrap();
    assert_eq!(
        transaction.table(parents).count_column("*").await.unwrap(),
        0
    );
    assert_eq!(
        transaction.table(children).count_column("*").await.unwrap(),
        0
    );
    transaction.roll_back(None).await.unwrap();
    assert_eq!(db.table(parents).count_column("*").await.unwrap(), 1);
    assert_eq!(db.table(children).count_column("*").await.unwrap(), 1);
    db.statement("DROP SCHEMA truncate_probe CASCADE", &[])
        .await
        .unwrap();
    db.statement("DROP TABLE public.app_parents", &[])
        .await
        .unwrap();
}

async fn verify(db: Connection, mysql: bool) {
    db.unprepared("DROP TABLE IF EXISTS app_q_items; DROP TABLE IF EXISTS app_q_groups; DROP TABLE IF EXISTS app_q_archive").await.unwrap();
    let id = if mysql {
        "BIGINT AUTO_INCREMENT PRIMARY KEY"
    } else {
        "INTEGER PRIMARY KEY AUTOINCREMENT"
    };
    db.statement(&format!("CREATE TABLE app_q_items (id {id}, code VARCHAR(20) UNIQUE, group_id BIGINT, stock BIGINT DEFAULT 0)"), &[]).await.unwrap();
    db.unprepared("CREATE TABLE app_q_groups (id BIGINT PRIMARY KEY, region VARCHAR(20)); CREATE TABLE app_q_archive (code VARCHAR(20) PRIMARY KEY); INSERT INTO app_q_groups VALUES (1, 'east'), (2, 'west')").await.unwrap();
    let items = || db.table("q_items");

    let id = items()
        .insert_get_id_untyped(record([
            ("code", "a".into()),
            ("group_id", 1.into()),
            ("stock", 4.into()),
        ]))
        .await
        .unwrap();
    assert_eq!(id, 1.into());
    assert_eq!(
        items()
            .insert_or_ignore(&[record([("code", "a".into())])])
            .await
            .unwrap(),
        0
    );
    assert!(
        items()
            .insert(&[
                record([
                    ("code", "b".into()),
                    ("group_id", 2.into()),
                    ("stock", 8.into())
                ]),
                record([
                    ("stock", 12.into()),
                    ("group_id", 1.into()),
                    ("code", "c".into())
                ]),
            ])
            .await
            .unwrap()
    );
    assert!(matches!(
        items()
            .insert(&[
                record([("code", "bad".into())]),
                record([("stock", 3.into())])
            ])
            .await,
        Err(DatabaseError::InvalidQuery("insert row columns"))
    ));
    assert!(
        items()
            .upsert(
                &[record([("code", "a".into()), ("stock", 6.into())])],
                &["code"],
                Some(&["stock"])
            )
            .await
            .unwrap()
            >= 1
    );
    assert_eq!(
        items()
            .r#where("code", "=", "a")
            .value_untyped("stock")
            .await
            .unwrap(),
        6.into()
    );
    assert_eq!(
        items()
            .r#where("code", "=", "a")
            .increment("stock", 3)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        items()
            .r#where("code", "=", "a")
            .decrement("stock", 1)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        items()
            .r#where("code", "=", "a")
            .value_untyped("stock")
            .await
            .unwrap(),
        8.into()
    );

    assert!(
        items()
            .update_or_insert_untyped(
                record([("code", "extra".into())]),
                record([("stock", 1.into())])
            )
            .await
            .unwrap()
    );
    assert!(
        items()
            .update_or_insert_with(record([("code", "extra".into())]), |exists| {
                assert!(exists);
                record([("stock", 2.into())])
            })
            .await
            .unwrap()
    );
    assert_eq!(
        items()
            .r#where("code", "=", "extra")
            .value_untyped("stock")
            .await
            .unwrap(),
        2.into()
    );
    assert_eq!(
        items()
            .r#where("code", "=", "extra")
            .delete()
            .await
            .unwrap(),
        1
    );

    let json_type = if mysql { "JSON" } else { "TEXT" };
    db.statement(
        &format!("ALTER TABLE app_q_items ADD COLUMN options {json_type}"),
        &[],
    )
    .await
    .unwrap();
    items()
        .r#where("code", "=", "a")
        .update(record([(
            "options",
            Value::Json(json!({"prefs":{"existing":true}, "items":[0,1]})),
        )]))
        .await
        .unwrap();
    let mut changes = record([
        ("options->prefs->label", "O'Reilly".into()),
        ("options->prefs->enabled", true.into()),
    ]);
    if mysql {
        changes.insert("options->items[0]".to_owned(), 9.into());
    }
    assert_eq!(
        items()
            .r#where("code", "=", "a")
            .update(changes)
            .await
            .unwrap(),
        1
    );
    let options = match items()
        .r#where("code", "=", "a")
        .value_untyped("options")
        .await
        .unwrap()
    {
        Value::Json(value) => value,
        Value::Text(value) => serde_json::from_str(&value).unwrap(),
        value => panic!("unexpected JSON result {value:?}"),
    };
    assert_eq!(
        options["prefs"],
        json!({"existing":true, "enabled":true, "label":"O'Reilly"})
    );
    assert_eq!(options["items"][0], json!(if mysql { 9 } else { 0 }));

    let joined = db
        .table("q_items as i")
        .join_with("q_groups as g", |join| {
            join.on("i.group_id", "=", "g.id")
                .r#where("g.region", "=", "east")
        })
        .r#where("i.stock", ">", 6)
        .order_by_column("i.code", "asc");
    assert_eq!(joined.get_bindings().unwrap(), ["east".into(), 6.into()]);
    assert_eq!(
        joined.pluck_values("i.code").await.unwrap(),
        ["a".into(), "c".into()]
    );

    let base = db.table("q_items as i");
    let mut sub = base
        .subquery("q_groups as g")
        .select(["g.id"])
        .r#where("g.region", "=", "east");
    assert_eq!(
        base.join_sub(&mut sub, "s", |join| join.on("i.group_id", "=", "s.id"))
            .unwrap()
            .order_by_column("i.code", "asc")
            .pluck_values("i.code")
            .await
            .unwrap(),
        ["a".into(), "c".into()]
    );

    let base = db.table("q_items as i");
    let mut exists = base
        .subquery("q_groups as g")
        .where_column("g.id", "=", "i.group_id")
        .r#where("g.region", "=", "west");
    assert_eq!(
        base.where_exists(&mut exists)
            .unwrap()
            .pluck_values("i.code")
            .await
            .unwrap(),
        ["b".into()]
    );

    let base = items().select(["code"]).r#where("stock", "=", 8).limit(1);
    let mut other = base
        .subquery("q_items")
        .select(["code"])
        .r#where("code", "=", "c");
    let union = base
        .order_by_column("code", "asc")
        .union_all(&mut other)
        .unwrap()
        .order_by_column("code", "desc");
    assert_eq!(union.get_bindings().unwrap(), [8.into(), "c".into()]);
    assert_eq!(
        union.limit(2).pluck_values("code").await.unwrap(),
        ["c".into(), "a".into()]
    );

    let base = items();
    let mut inner = base
        .subquery("q_items")
        .select(["code"])
        .r#where("stock", ">", 8);
    let outer = base
        .from_sub(&mut inner, "high")
        .unwrap()
        .select(["high.code"]);
    assert_eq!(outer.get_bindings().unwrap(), [8.into()]);
    assert_eq!(
        outer.get_rows().await.unwrap()[0].get("code"),
        Some(&"c".into())
    );

    let base = db.table("q_groups as g");
    let mut inner = base
        .subquery("q_items as i")
        .select(["i.code"])
        .where_column("i.group_id", "=", "g.id")
        .order_by_desc("i.stock")
        .limit(1);
    if mysql {
        assert_eq!(
            base.join_lateral(&mut inner, "top_item")
                .unwrap()
                .order_by_column("g.id", "asc")
                .pluck_values("top_item.code")
                .await
                .unwrap(),
            ["c".into(), "b".into()]
        );
    } else {
        assert!(matches!(
            base.join_lateral(&mut inner, "top_item"),
            Err(DatabaseError::InvalidQuery("lateral join dialect"))
        ));
    }

    let mut foreign = connection(json!({"driver":"sqlite","database":":memory:"})).table("q_items");
    assert!(matches!(
        items().where_exists(&mut foreign),
        Err(DatabaseError::InvalidQuery("subquery connection"))
    ));

    let archive = db.table("q_archive");
    let mut source = archive
        .subquery("q_items")
        .select(["code"])
        .r#where("code", "=", "a");
    assert_eq!(
        archive
            .insert_using_mut(&["code"], &mut source)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        db.table("q_archive")
            .insert_or_ignore_using(&["code"], &mut source)
            .await
            .unwrap(),
        0
    );

    let mut tx = db.begin_transaction().await.unwrap();
    let inserted = tx
        .table("q_items")
        .insert_get_id_untyped(record([("code", "tx".into()), ("group_id", 2.into())]))
        .await
        .unwrap();
    assert_ne!(inserted, 0.into());
    let lock_sql = tx
        .table("q_items")
        .lock_for_update()
        .to_sql()
        .unwrap()
        .text()
        .to_owned();
    assert_eq!(lock_sql.ends_with(" for update"), mysql);
    assert!(
        tx.table("q_items")
            .r#where("id", "=", inserted)
            .lock_for_update()
            .exists()
            .await
            .unwrap()
    );
    assert_eq!(
        tx.table("q_items as i")
            .join_columns("q_groups as g", "i.group_id", "=", "g.id")
            .r#where("g.region", "=", "west")
            .update(record([("i.stock", 10.into())]))
            .await
            .unwrap(),
        2
    );
    tx.roll_back(None).await.unwrap();
    assert!(
        items()
            .r#where("code", "=", "tx")
            .doesnt_exist()
            .await
            .unwrap()
    );
    assert_eq!(
        items()
            .r#where("code", "=", "b")
            .value_untyped("stock")
            .await
            .unwrap(),
        8.into()
    );
    assert_eq!(
        db.table("q_items as i")
            .join_columns("q_groups as g", "i.group_id", "=", "g.id")
            .r#where("g.region", "=", "west")
            .delete()
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        items()
            .order_by_column("code", "desc")
            .limit(1)
            .delete()
            .await
            .unwrap(),
        1
    );
    assert_eq!(items().pluck_values("code").await.unwrap(), ["a".into()]);
    let mut tx = db.begin_transaction().await.unwrap();
    if mysql {
        assert!(matches!(
            tx.table("q_items").truncate().await,
            Err(DatabaseError::InvalidQuery(
                "MySQL truncate implicitly commits"
            ))
        ));
    } else {
        tx.table("q_items").truncate().await.unwrap();
        assert_eq!(tx.table("q_items").count_column("*").await.unwrap(), 0);
    }
    tx.roll_back(None).await.unwrap();
    assert_eq!(items().count_column("*").await.unwrap(), 1);
    if !mysql {
        let mut tx = db.begin_transaction().await.unwrap();
        tx.unprepared("CREATE TEMP TABLE app_q_items (id INTEGER PRIMARY KEY AUTOINCREMENT, code TEXT); INSERT INTO app_q_items VALUES (10, 'temporary')").await.unwrap();
        tx.table("q_items").truncate().await.unwrap();
        assert_eq!(
            tx.table("q_items")
                .insert_get_id_untyped(record([("code", "temp reset".into())]))
                .await
                .unwrap(),
            1.into()
        );
        assert_eq!(
            tx.table("main.q_items")
                .value_untyped("code")
                .await
                .unwrap(),
            "a".into()
        );
        tx.roll_back(None).await.unwrap();
    }
    items().truncate().await.unwrap();
    assert_eq!(
        items()
            .insert_get_id_untyped(record([("code", "reset".into())]))
            .await
            .unwrap(),
        1.into()
    );
}

#[tokio::test]
async fn advanced_queries_and_writes_on_sqlite() {
    verify(
        connection(json!({"driver":"sqlite","database":":memory:","prefix":"app_"})),
        false,
    )
    .await;
}

#[tokio::test]
async fn advanced_queries_and_writes_on_mysql_8_4() {
    if let Some(url) = mysql_url() {
        verify(
            connection(json!({"url":url,"prefix":"app_","use_upsert_alias":true})),
            true,
        )
        .await;
    }
}

#[tokio::test]
async fn mysql_pessimistic_locks_block_a_competing_writer_until_commit() {
    let Some(url) = mysql_url() else {
        return;
    };
    let db = connection(json!({"url":url,"max_connections":3,"acquire_timeout":5}));
    db.unprepared("DROP TABLE IF EXISTS query_lock_probe; CREATE TABLE query_lock_probe (id BIGINT PRIMARY KEY, n BIGINT); INSERT INTO query_lock_probe VALUES (1, 0)").await.unwrap();
    for shared in [false, true] {
        let mut holder = db.begin_transaction().await.unwrap();
        let mut waiter = db.begin_transaction().await.unwrap();
        waiter
            .unprepared("SET SESSION innodb_lock_wait_timeout = 1")
            .await
            .unwrap();
        let query = holder.table("query_lock_probe").r#where("id", "=", 1);
        let query = if shared {
            query.shared_lock()
        } else {
            query.lock_for_update()
        };
        assert!(query.first_row().await.unwrap().is_some());
        let result = waiter
            .table("query_lock_probe")
            .r#where("id", "=", 1)
            .increment("n", 1)
            .await;
        let error = result.unwrap_err();
        assert_eq!(error.as_server_error().unwrap().mysql_errno, Some(1205));
        holder.commit().await.unwrap();
        assert_eq!(
            waiter
                .table("query_lock_probe")
                .r#where("id", "=", 1)
                .increment("n", 1)
                .await
                .unwrap(),
            1
        );
        waiter.commit().await.unwrap();
    }
    assert_eq!(
        db.table("query_lock_probe")
            .value_untyped("n")
            .await
            .unwrap(),
        2.into()
    );
}

async fn verify_upsert_assignments(db: Connection) {
    db.unprepared("CREATE TABLE q_upsert_assignments (code VARCHAR(20) PRIMARY KEY, stock INTEGER, note VARCHAR(40) DEFAULT 'new', history INTEGER DEFAULT 4)")
        .await
        .unwrap();
    let table = || db.table("q_upsert_assignments");
    table()
        .insert(&[record([("code", "a".into()), ("stock", 1.into())])])
        .await
        .unwrap();
    db.enable_query_log();
    let assignments = [
        UpsertUpdate::FromInsert("stock"),
        UpsertUpdate::Value("note", "customer's stock".into()),
        UpsertUpdate::Expression(
            "history",
            Expression::new("history + ?").with_bindings(vec![3.into()]),
        ),
    ];
    table()
        .upsert_with(
            &[
                record([("stock", 9.into()), ("code", "a".into())]),
                record([("code", "b".into()), ("stock", 5.into())]),
            ],
            &["code"],
            &assignments,
        )
        .await
        .unwrap();
    let entries = db.get_query_log();
    assert!(matches!(
        &entries[0].bindings,
        QueryBindings::Positional(values) if values == &[
            "a".into(), 9.into(), "b".into(), 5.into(), "customer's stock".into(), 3.into()
        ]
    ));
    let rows = table()
        .order_by_column("code", "asc")
        .get_rows()
        .await
        .unwrap();
    assert_eq!(rows[0].get("stock"), Some(&9.into()));
    assert_eq!(rows[0].get("note"), Some(&"customer's stock".into()));
    assert_eq!(rows[0].get("history"), Some(&7.into()));
    assert_eq!(rows[1].get("stock"), Some(&5.into()));
    assert_eq!(rows[1].get("note"), Some(&"new".into()));
    assert_eq!(rows[1].get("history"), Some(&4.into()));

    let a = record([("code", "a".into()), ("stock", 13.into())]);
    let mut tx = db.begin_transaction().await.unwrap();
    tx.table("q_upsert_assignments")
        .upsert_with(
            std::slice::from_ref(&a),
            &["code"],
            &[UpsertUpdate::Value("note", Value::Null)],
        )
        .await
        .unwrap();
    let row = tx
        .table("q_upsert_assignments")
        .r#where("code", "=", "a")
        .first_row()
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.get("stock"), Some(&9.into()));
    assert_eq!(row.get("note"), Some(&Value::Null));
    tx.roll_back(None).await.unwrap();
    assert_eq!(
        table()
            .r#where("code", "=", "a")
            .value_untyped("note")
            .await
            .unwrap(),
        "customer's stock".into()
    );

    assert!(matches!(
        table()
            .upsert_with(
                std::slice::from_ref(&a),
                &["code"],
                &[UpsertUpdate::FromInsert("note")]
            )
            .await,
        Err(DatabaseError::InvalidQuery("upsert update columns"))
    ));
    assert!(matches!(
        table().upsert_with(&[], &[], &[]).await,
        Err(DatabaseError::InvalidQuery("upsert conflict columns"))
    ));
    assert_eq!(
        table()
            .upsert_with(&[], &["code"], &assignments)
            .await
            .unwrap(),
        0
    );
    assert!(table().upsert_with(&[a], &["code"], &[]).await.is_err());
    db.unprepared("DROP TABLE q_upsert_assignments")
        .await
        .unwrap();
}

#[tokio::test]
async fn sqlite_upsert_applies_mixed_assignments_only_on_conflict() {
    verify_upsert_assignments(connection(json!({"driver":"sqlite","database":":memory:"}))).await;
}

#[tokio::test]
async fn upsert_values_preserves_native_conflict_semantics_through_http() {
    let driver = std::env::var("TEST_UPSERT_VALUES_DRIVER").unwrap_or_else(|_| "sqlite".into());
    let root = tempfile::tempdir().unwrap();
    let config = if driver == "sqlite" {
        let database = root.path().join("stock.sqlite");
        std::fs::File::create(&database).unwrap();
        json!({"driver":"sqlite", "database": database, "prefix":"verify_"})
    } else {
        let url = std::env::var("TEST_UPSERT_VALUES_URL").unwrap();
        let alias =
            driver == "mysql" && std::env::var_os("TEST_UPSERT_WITH_VALUES_FUNCTION").is_none();
        json!({"driver": driver, "url":url, "prefix":"verify_", "use_upsert_alias": alias})
    };
    let db = connection(config.clone());
    db.unprepared("create table verify_q_stock_receipts (sku varchar(40) primary key, quantity integer not null, note varchar(40) not null default 'pending')")
        .await
        .unwrap();
    let table = || db.table("q_stock_receipts");
    assert_eq!(
        table()
            .upsert(Vec::<Values>::new(), ["sku"], ["quantity"])
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        table()
            .upsert(
                values! { sku: "a", quantity: Expression::new("2 + 3"), note: "first" },
                [col("sku")],
                values! { quantity: excluded("quantity") },
            )
            .await
            .unwrap(),
        1
    );
    db.enable_query_log();
    let changed = table()
        .upsert(
            [
                values! { sku: "a", quantity: 4, note: "restock" },
                values! { note: "new", quantity: 7, sku: "b" },
            ],
            ["sku"],
            values! {
                quantity: col("q_stock_receipts.quantity") + excluded("quantity") + 2,
                note: "adjusted",
            },
        )
        .await
        .unwrap();
    assert_eq!(
        changed,
        if matches!(driver.as_str(), "mysql" | "mariadb") {
            3
        } else {
            2
        }
    );
    let log = db.get_query_log();
    assert!(
        matches!(&log[0].bindings, QueryBindings::Positional(values) if values == &[
            "a".into(), 4.into(), "restock".into(), "b".into(), 7.into(), "new".into(), 2.into(), "adjusted".into(),
        ])
    );
    assert_eq!(
        table()
            .r#where("sku", "=", "a")
            .value_untyped("quantity")
            .await
            .unwrap(),
        11.into()
    );
    assert_eq!(
        table()
            .r#where("sku", "=", "b")
            .value_untyped("note")
            .await
            .unwrap(),
        "new".into()
    );
    table()
        .upsert(
            vec![values! { sku: "b", quantity: 9, note: "copy" }],
            ["sku"],
            ["quantity", "note"],
        )
        .await
        .unwrap();
    assert_eq!(
        table()
            .r#where("sku", "=", "b")
            .value_untyped("quantity")
            .await
            .unwrap(),
        9.into()
    );
    let incoming = values! { sku: "a", quantity: 20 };
    assert!(matches!(
        table()
            .upsert(incoming.clone(), ["sku"], Values::new())
            .await,
        Err(DatabaseError::InvalidQuery("upsert update columns"))
    ));
    assert!(matches!(
        table()
            .upsert(incoming.clone(), [] as [&str; 0], ["quantity"])
            .await,
        Err(DatabaseError::InvalidQuery("upsert conflict columns"))
    ));
    assert!(matches!(
        table()
            .upsert(
                [incoming.clone(), values! { sku: "c", another: 5 }],
                ["sku"],
                ["quantity"]
            )
            .await,
        Err(DatabaseError::InvalidQuery("批量插入的列不一致"))
    ));
    assert_eq!(table().count().await.unwrap(), 2);

    let mut tx = db.begin_transaction().await.unwrap();
    tx.table("q_stock_receipts")
        .upsert(
            incoming,
            ["sku"],
            values! {
                quantity: Db::excluded("quantity"),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        tx.table("q_stock_receipts")
            .r#where("sku", "=", "a")
            .value_untyped("quantity")
            .await
            .unwrap(),
        20.into()
    );
    tx.roll_back(None).await.unwrap();

    let response = receive_stock_over_http(root.path(), config).await;
    assert_eq!(response, 14);
    assert_eq!(
        table()
            .r#where("sku", "=", "a")
            .value_untyped("quantity")
            .await
            .unwrap(),
        14.into()
    );
    db.unprepared("drop table verify_q_stock_receipts")
        .await
        .unwrap();
}

async fn receive_stock_over_http(root: &std::path::Path, connection: Json) -> i64 {
    use openrust::{
        contracts::http::Kernel as _,
        foundation::{Application, configuration::Routing, http::Kernel},
        http::{HttpError, Json as ResponseJson},
        routing::Router,
    };

    async fn receive() -> Result<ResponseJson<i64>, HttpError> {
        Db::table("q_stock_receipts")?
            .upsert(
                values! { sku: "a", quantity: 3 },
                ["sku"],
                values! { quantity: col("q_stock_receipts.quantity") + Db::excluded("quantity") },
            )
            .await?;
        let quantity = Db::table("q_stock_receipts")?
            .r#where("sku", "=", "a")
            .value_untyped("quantity")
            .await?;
        Ok(ResponseJson(i64::decode_query_value(quantity)?))
    }

    let settings = json!({
        "app": {"env":"testing", "locale":"en", "debug":true},
        "database":{"default":"inventory", "connections":{"inventory": connection}},
    });
    std::fs::write(root.join("inventory.json"), settings.to_string()).unwrap();
    let mut app = Application::configure_at(root.into())
        .with_config(|root, _| {
            let settings = std::fs::read(root.join("inventory.json")).unwrap();
            Ok(serde_json::from_slice(&settings).unwrap())
        })
        .with_route_files(Routing::default().api(|router: &mut Router| {
            router.post("/stock-receipts", receive);
            Ok(())
        }))
        .create();
    app.boot().await.unwrap();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let kernel = Arc::new(kernel);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!(
        "http://{}/api/stock-receipts",
        listener.local_addr().unwrap()
    );
    let server = tokio::spawn(async move {
        let router = axum::Router::new().fallback(move |request: axum::extract::Request| {
            kernel.clone().handle_transport(request)
        });
        axum::serve(listener, router).await.unwrap();
    });
    let response = reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .unwrap()
        .post(url)
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body = response.text().await.unwrap();
    server.abort();
    assert!(status.is_success(), "{status}: {body}");
    serde_json::from_str(&body).unwrap()
}

#[tokio::test]
async fn sql_server_upsert_values_uses_target_and_source_in_merge() {
    let db = connection(json!({"url":"sqlsrv://sa:fixture@localhost/unused", "prefix":"verify_"}));
    let statements = db
        .pretend(|connection| {
            Box::pin(async move {
                connection
                    .table("stock")
                    .upsert(
                        values! { sku: "a", quantity: 7 },
                        ["sku"],
                        values! { quantity: col("stock.quantity") + excluded("quantity") + 1 },
                    )
                    .await?;
                Ok(())
            })
        })
        .await
        .unwrap();
    assert_eq!(statements.len(), 1);
    let statement = &statements[0];
    assert!(
        statement
            .query
            .contains("merge into [verify_stock] with (holdlock) as [verify_target]")
    );
    assert!(
        statement
            .query
            .contains("[verify_target].[sku] = [source].[sku]")
    );
    assert!(
        statement
            .query
            .contains("[verify_target].[quantity] + [source].[quantity]")
    );
    assert!(
        matches!(&statement.bindings, QueryBindings::Positional(values) if values == &["a".into(), 7.into(), 1.into()])
    );
}

#[tokio::test]
async fn mysql_family_reports_changed_rows_by_default() {
    let mysql = mysql_url();
    let mariadb = std::env::var("TEST_MARIADB_AFFECTED_ROWS_URL").ok();
    assert!(mariadb.is_some() || std::env::var_os("REQUIRE_MARIADB_AFFECTED_ROWS").is_none());

    for url in mysql.iter().chain(&mariadb) {
        let db = connection(json!({"url": url}));
        let matched = connection(json!({"url": url, "found_rows": true}));
        db.unprepared(
            "create table q_affected_rows (id integer primary key, stock integer not null)",
        )
        .await
        .unwrap();
        let item = |stock| record([("id", 1.into()), ("stock", Value::Integer(stock))]);
        let table = || db.table("q_affected_rows");
        let stock = |value| record([("stock", Value::Integer(value))]);
        let upsert = |row| async { table().upsert(&[row], &["id"], Some(&["stock"])).await };
        assert_eq!(upsert(item(10)).await.unwrap(), 1);
        assert_eq!(upsert(item(10)).await.unwrap(), 0);
        assert_eq!(upsert(item(11)).await.unwrap(), 2);
        assert_eq!(
            table()
                .r#where("id", "=", 2)
                .update(stock(11))
                .await
                .unwrap(),
            0
        );
        assert_eq!(
            table()
                .r#where("id", "=", 1)
                .update(stock(11))
                .await
                .unwrap(),
            0
        );
        assert_eq!(
            table()
                .r#where("id", "=", 1)
                .update(stock(12))
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            matched
                .table("q_affected_rows")
                .r#where("id", "=", 1)
                .update(stock(12))
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            matched
                .table("q_affected_rows")
                .upsert(&[item(12)], &["id"], Some(&["stock"]))
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            db.affecting_statement(
                "update q_affected_rows set stock = ? where id = ?",
                &[12.into(), 1.into()]
            )
            .await
            .unwrap(),
            0
        );
        let mut tx = db.begin_transaction().await.unwrap();
        assert_eq!(
            tx.table("q_affected_rows")
                .r#where("id", "=", 1)
                .update(stock(12))
                .await
                .unwrap(),
            0
        );
        assert_eq!(
            tx.table("q_affected_rows")
                .r#where("id", "=", 1)
                .update(stock(13))
                .await
                .unwrap(),
            1
        );
        tx.roll_back(None).await.unwrap();
        assert_eq!(
            table()
                .r#where("id", "=", 1)
                .value_untyped("stock")
                .await
                .unwrap(),
            12.into()
        );
        db.unprepared("drop table q_affected_rows").await.unwrap();
    }
}

#[tokio::test]
async fn mysql_upsert_applies_mixed_assignments_with_either_insert_reference() {
    let Some(url) = mysql_url() else {
        return;
    };
    for alias in [false, true] {
        verify_upsert_assignments(connection(json!({"url":url,"use_upsert_alias":alias}))).await;
    }
}

#[tokio::test]
async fn mysql_qualifies_subqueries_from_another_schema_without_executing_the_inner_connection() {
    let Some(url) = mysql_url() else {
        return;
    };
    let db = connection(json!({"url":url}));
    let mut catalog_url = url::Url::parse(&url).unwrap();
    catalog_url.set_path("/information_schema");
    catalog_url
        .set_password(Some("unused-inner-password"))
        .unwrap();
    let catalog = connection(json!({"url":catalog_url.as_str()}));
    db.unprepared("CREATE TABLE q_cross_catalog (column_name VARCHAR(40) PRIMARY KEY); INSERT INTO q_cross_catalog VALUES ('column_name'), ('unlisted'); CREATE TABLE q_cross_catalog_archive (name VARCHAR(40))").await.unwrap();

    let catalog_source = || {
        catalog
            .table("COLUMNS as c")
            .select(["c.COLUMN_NAME"])
            .r#where("c.TABLE_SCHEMA", "=", db.get_database_name())
            .r#where("c.TABLE_NAME", "=", "q_cross_catalog")
    };
    let mut source = catalog_source();
    let outer = db
        .table("q_cross_catalog")
        .where_in_sub("column_name", &mut source)
        .unwrap();
    assert!(
        outer
            .to_sql()
            .unwrap()
            .text()
            .contains("`information_schema`.`COLUMNS` as `c`")
    );
    assert_eq!(
        outer.get_bindings().unwrap(),
        vec![db.get_database_name().into(), "q_cross_catalog".into()]
    );
    assert_eq!(
        outer.pluck_values("column_name").await.unwrap(),
        vec!["column_name".into()]
    );
    assert_eq!(
        source
            .to_sql()
            .unwrap()
            .text()
            .matches("`information_schema`")
            .count(),
        0
    );

    let mut tx = db.begin_transaction().await.unwrap();
    assert_eq!(
        tx.table("q_cross_catalog_archive")
            .insert_using_mut(&["name"], &mut source)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        tx.table("q_cross_catalog_archive")
            .value_untyped("name")
            .await
            .unwrap(),
        "column_name".into()
    );
    tx.roll_back(None).await.unwrap();
    assert_eq!(
        db.table("q_cross_catalog_archive")
            .count_column("*")
            .await
            .unwrap(),
        0
    );

    assert_eq!(
        db.table("q_cross_catalog_archive")
            .insert_using(["name"], catalog_source())
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        db.table("q_cross_catalog_archive")
            .pluck::<String>("name")
            .await
            .unwrap(),
        ["column_name"],
    );

    let mut qualified = catalog
        .table("information_schema.COLUMNS as c")
        .select(["c.COLUMN_NAME"]);
    let sql = db
        .table("q_cross_catalog")
        .where_in_sub("column_name", &mut qualified)
        .unwrap()
        .to_sql()
        .unwrap();
    assert_eq!(sql.text().matches("`information_schema`").count(), 1);

    let prefixed = connection(json!({"url":catalog_url.as_str(),"prefix":"p_"}));
    let mut query = prefixed.table("COLUMNS AS c").select(["c.COLUMN_NAME"]);
    let sql = db
        .table("q_cross_catalog")
        .select_sub(&mut query, "matched")
        .unwrap()
        .to_sql()
        .unwrap();
    assert!(
        sql.text()
            .contains("`information_schema`.`p_COLUMNS` as `p_c`")
    );

    let same_database = connection(json!({"url":url}));
    let mut source = same_database
        .table("q_cross_catalog")
        .select(["column_name"]);
    assert_eq!(
        db.table("q_cross_catalog")
            .where_in_sub("column_name", &mut source)
            .unwrap()
            .count_column("*")
            .await
            .unwrap(),
        2
    );

    let port = catalog_url.port_or_known_default().unwrap();
    catalog_url
        .set_port(Some(if port == 1 { 2 } else { 1 }))
        .unwrap();
    let foreign = connection(json!({"url":catalog_url.as_str(),"acquire_timeout":1}));
    assert!(matches!(
        db.table("q_cross_catalog")
            .where_exists(&mut foreign.table("COLUMNS")),
        Err(DatabaseError::InvalidQuery("subquery connection"))
    ));
    db.unprepared("DROP TABLE q_cross_catalog_archive; DROP TABLE q_cross_catalog")
        .await
        .unwrap();
}
