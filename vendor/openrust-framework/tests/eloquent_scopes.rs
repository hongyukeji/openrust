use futures_util::TryStreamExt as _;
use openrust::{
    config::Repository,
    database::{
        Bindings, Connection, DatabaseError, DatabaseManager, DatabaseResult, Value,
        eloquent::{
            Builder, Collection, EagerLoads, Model, ModelMetadata, ModelState, NamedScope,
            RelatedCollection, Scope, SoftDeletingScope, casts::Attribute, relations::HasMany,
        },
        query,
    },
};
use serde_json::{Value as Json, json};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

struct Item(ModelState);
struct Child(ModelState);
struct Custom(ModelState);
struct TableKey(ModelState);
struct Timed(ModelState);
struct Visible;
struct Tenant;
impl Scope<Item> for Visible {
    fn apply(&self, builder: &mut Builder<'_, Item>) -> DatabaseResult<()> {
        builder.r#where("visible", "=", 1);
        Ok(())
    }
}
impl Scope<Child> for Visible {
    fn apply(&self, builder: &mut Builder<'_, Child>) -> DatabaseResult<()> {
        builder.r#where("visible", "=", 1);
        Ok(())
    }
}
impl Scope<Item> for Tenant {
    fn apply(&self, builder: &mut Builder<'_, Item>) -> DatabaseResult<()> {
        builder.r#where("tenant", "=", 1);
        Ok(())
    }
}
macro_rules! state {
    () => {
        fn from_state(state: ModelState) -> Self {
            Self(state)
        }
        fn state(&self) -> &ModelState {
            &self.0
        }
        fn state_mut(&mut self) -> &mut ModelState {
            &mut self.0
        }
    };
}
impl Model for Item {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata = ModelMetadata::new("parity_scope_items")
            .timestamps(None, None)
            .fillable(&["id", "visible", "tenant"])
            .soft_deletes("deleted_at");
        &META
    }
    state!();
    fn global_scopes() -> &'static [(&'static str, &'static dyn Scope<Self>)] {
        &[("visible", &Visible), ("tenant", &Tenant)]
    }

    fn named_scopes() -> &'static [(&'static str, NamedScope<Self>)] {
        &[
            ("candidate", |query, _| {
                query.r#where("id", "=", 2).or_where("id", "=", 3);
                Ok(())
            }),
            ("tenant_is", |query, values| {
                let [tenant] = values else {
                    return Err(DatabaseError::InvalidQuery("需要一个租户参数"));
                };
                query.r#where("tenant", "=", tenant.clone());
                Ok(())
            }),
            ("alternative", |query, _| {
                query.or_where("id", "=", 3).r#where("tenant", "=", 1);
                Ok(())
            }),
        ]
    }
}
impl Model for Child {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata =
            ModelMetadata::new("parity_scope_children").timestamps(None, None);
        &META
    }
    state!();
    fn global_scopes() -> &'static [(&'static str, &'static dyn Scope<Self>)] {
        &[("visible", &Visible)]
    }
}
impl Model for Custom {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        Item::metadata()
    }
    state!();
    fn new_eloquent_builder(mut query: Builder<'static, Self>) -> Builder<'static, Self> {
        query.r#where("tenant", "=", 2);
        query
    }
}
impl Model for TableKey {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata =
            ModelMetadata::new("parity_default_keys").timestamps(None, None);
        &META
    }
    state!();

    fn new_unique_id(&self) -> DatabaseResult<Option<String>> {
        Ok(Some(self.get_table().to_owned()))
    }

    fn uses_unique_ids_for_instance(&self) -> bool {
        !self.unique_ids_for_instance().is_empty()
    }

    fn unique_ids_for_instance(&self) -> &'static [&'static str] {
        if self.get_table() == "parity_custom_keys" {
            &["table_key"]
        } else {
            &[]
        }
    }
}
impl Model for Timed {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata = ModelMetadata::new("parity_time_items")
            .timestamps(Some("created_on"), Some("updated_on"))
            .soft_deletes("deleted_on");
        &META
    }
    state!();

    fn attribute(name: &str) -> Option<Attribute> {
        (name == "updated_on")
            .then(|| Attribute::set(|_, _| Ok([("updated_on".into(), "normalized".into())].into())))
    }
}
struct Extended(Arc<AtomicUsize>, Arc<AtomicUsize>);
impl Scope<Item> for Extended {
    fn extend(&self, builder: &mut Builder<'_, Item>) -> DatabaseResult<()> {
        self.0.fetch_add(1, Ordering::SeqCst);
        builder.r#where("id", "=", 1);
        Ok(())
    }
    fn apply(&self, _builder: &mut Builder<'_, Item>) -> DatabaseResult<()> {
        self.1.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}
fn connect() -> Connection {
    let config = match std::env::var("TEST_SCOPE_URL") {
        Ok(url) => json!({"url":url}),
        Err(_) => {
            assert!(std::env::var_os("REQUIRE_SCOPE").is_none());
            json!({"driver":"sqlite","database":":memory:"})
        }
    };
    DatabaseManager::new(
        Arc::new(Repository::new(std::collections::BTreeMap::from([(
            "database".into(),
            json!({"default":"scopes","connections":{"scopes":config}}),
        )]))),
        ".",
    )
    .connection(None)
    .unwrap()
}
fn ids<M: Model>(models: impl IntoIterator<Item = M>) -> Vec<i64> {
    models
        .into_iter()
        .map(|m| match m.get_key().unwrap() {
            Value::Integer(v) => *v,
            other => panic!("主键类型错误：{other:?}"),
        })
        .collect()
}
async fn run(name: &str, query: Builder<'static, Item>, reference: &Json) {
    let removed: Vec<_> = query
        .removed_scopes()
        .iter()
        .map(|n| {
            if n == std::any::type_name::<SoftDeletingScope>() {
                "soft"
            } else {
                n.as_str()
            }
        })
        .collect();
    assert_eq!(
        json!(removed),
        reference[name]["removed"],
        "{name} 移除顺序"
    );
    let got = ids(query
        .order_by_column("id", "asc")
        .get_collection()
        .await
        .unwrap());
    assert_eq!(json!(got), reference[name]["ids"], "{name}");
}
#[tokio::test]
async fn model_query_forwards_insert_operations() {
    let db = connect();
    let id = match db.get_driver_name() {
        "sqlite" => "integer primary key",
        "pgsql" => "integer generated by default as identity primary key",
        "mysql" | "mariadb" => "integer auto_increment primary key",
        driver => panic!("未知验收驱动 {driver}"),
    };
    db.statement(
        &format!("create table parity_scope_items (id {id}, visible integer, tenant integer unique, deleted_at varchar(64))"),
        &[],
    )
    .await
    .unwrap();
    let record = |tenant| {
        query::Record::from([
            ("tenant".into(), Value::from(tenant)),
            ("visible".into(), Value::from(1)),
        ])
    };
    let q = || Item::query_on(&db);
    assert_eq!(q().insert_get_id(record(1)).await.unwrap(), Value::from(1));
    assert!(q().insert(&[record(2)]).await.unwrap());
    assert_eq!(
        q().insert_or_ignore(&[record(1), record(3)]).await.unwrap(),
        1
    );

    db.forget_record_modification_state();
    assert!(
        q().insert_or_ignore_returning(&[], &[], Some(&[]))
            .await
            .unwrap()
            .is_empty()
    );
    assert!(!db.has_modified_records());
    assert!(matches!(
        q().insert_or_ignore_returning(&[record(4)], &[], None)
            .await,
        Err(DatabaseError::InvalidQuery(_))
    ));
    assert!(matches!(
        q().insert_or_ignore_returning(&[record(4)], &["tenant"], Some(&[]))
            .await,
        Err(DatabaseError::InvalidQuery(_))
    ));
    let returning = q()
        .insert_or_ignore_returning(&[record(1), record(4)], &["tenant"], Some(&["tenant"]))
        .await;
    if matches!(db.get_driver_name(), "mysql" | "mariadb") {
        assert!(matches!(
            returning,
            Err(DatabaseError::UnsupportedOperation(_))
        ));
        assert!(!db.has_modified_records());
    } else {
        let rows = returning.unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].get("tenant"), Some(&Value::from(4)));
        assert!(db.has_modified_records());

        db.forget_record_modification_state();
        let ignored = q()
            .insert_or_ignore_returning(&[record(1), record(4)], &["*"], None)
            .await
            .unwrap();
        assert!(ignored.is_empty());
        assert!(!db.has_modified_records());

        let mut transaction = db.begin_transaction().await.unwrap();
        let rows = transaction
            .table("parity_scope_items")
            .insert_or_ignore_returning(&[record(1), record(5)], &["*"], None)
            .await
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].get("tenant"), Some(&Value::from(5)));
        transaction.roll_back(None).await.unwrap();
        let mut rolled_back = q().without_global_scopes();
        rolled_back.r#where("tenant", "=", 5);
        assert!(rolled_back.doesnt_exist().await.unwrap());
    }

    let mut source = db
        .table("parity_scope_items")
        .select_raw("tenant + ?, visible", vec![10.into()])
        .r#where("tenant", "=", 1);
    assert_eq!(
        q().insert_using(&["tenant", "visible"], &mut source)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        q().insert_or_ignore_using(&["tenant", "visible"], &mut source)
            .await
            .unwrap(),
        0
    );
    assert_eq!(q().count_column("*").await.unwrap(), 1);
    let mut inserted = q().without_global_scopes();
    inserted.r#where("tenant", "=", 11);
    assert!(inserted.exists().await.unwrap());

    db.statement(
        "create table parity_scope_archive (tenant integer primary key, visible integer)",
        &[],
    )
    .await
    .unwrap();
    let archive = || db.table("parity_scope_archive");
    assert_eq!(
        archive()
            .insert_using(
                ["tenant", "visible"],
                q().select_raw("tenant + ?, visible", vec![20.into()]),
            )
            .await
            .unwrap(),
        1,
    );
    assert_eq!(archive().pluck::<i64>("tenant").await.unwrap(), [21]);
}

#[tokio::test]
async fn custom_model_upsert_rows_default_timestamps_and_keep_explicit_values() {
    struct TimedRows(Vec<query::Values>);

    impl openrust::database::IntoRows for TimedRows {
        fn into_rows(self) -> Vec<query::Values> {
            self.0
        }
    }

    let db = connect();
    db.statement(
        "create table parity_time_items (id integer primary key, created_on varchar(64) not null, updated_on varchar(64) not null, deleted_on varchar(64))",
        &[],
    )
    .await
    .unwrap();
    let model = Timed::query_on(&db);
    assert_eq!(
        model
            .upsert_values(TimedRows(Vec::new()), ["id"], query::Values::new())
            .await
            .unwrap(),
        0,
    );
    model
        .upsert_values(
            TimedRows(vec![
                query::Values::new().set("id", 1),
                query::Values::new()
                    .set("updated_on", "manual")
                    .set("id", 2)
                    .set("created_on", "original"),
            ]),
            ["id"],
            query::Values::new(),
        )
        .await
        .unwrap();
    let row = |id| db.table("parity_time_items").r#where("id", "=", id);
    let created = row(1).value::<String>("created_on").await.unwrap().unwrap();
    assert!(!created.is_empty());
    assert_eq!(
        row(1).value::<String>("updated_on").await.unwrap(),
        Some(created)
    );
    assert_eq!(
        row(2).value_untyped("updated_on").await.unwrap(),
        "manual".into()
    );

    model
        .upsert_values(
            TimedRows(vec![query::Values::new().set("id", 2)]),
            ["id"],
            query::Values::new().set("updated_on", "explicit"),
        )
        .await
        .unwrap();
    assert_eq!(
        row(2).value_untyped("created_on").await.unwrap(),
        "original".into()
    );
    assert_eq!(
        row(2).value_untyped("updated_on").await.unwrap(),
        "explicit".into()
    );
    db.unprepared("drop table parity_time_items").await.unwrap();
}

#[tokio::test]
async fn typed_model_aggregates_use_scopes_and_count_grouped_rows() {
    let db = connect();
    db.unprepared(
        "create table parity_scope_items (id integer primary key, tenant integer not null, visible integer not null, deleted_at varchar(40));
         create table parity_aggregate_members (id integer primary key, item_id integer not null);
         insert into parity_scope_items values (1,1,1,null),(2,1,1,null),(3,2,1,null),(4,3,0,null),(5,1,1,'deleted');
         insert into parity_aggregate_members values (10,1),(11,1),(12,2),(13,3),(14,5);",
    )
    .await
    .unwrap();
    let models = || Item::query_on(&db).without_global_scope("tenant");
    let scoped = models();
    assert_eq!(scoped.min::<i64>("id").await.unwrap(), Some(1));
    assert_eq!(scoped.max::<i64>("id").await.unwrap(), Some(3));
    assert_eq!(scoped.sum::<i64>("id").await.unwrap(), Some(6));
    assert_eq!(scoped.avg("id").await.unwrap(), Some(2.0));

    let grouped = || models().group_by(["tenant"]);
    let scopes = grouped();
    assert!(scopes.min::<i64>("tenant").await.is_err());
    assert!(scopes.max::<i64>("tenant").await.is_err());
    assert!(scopes.sum::<i64>("tenant").await.is_err());
    assert!(scopes.avg("tenant").await.is_err());
    assert_eq!(scopes.count_rows().await.unwrap(), 2);

    let results = grouped()
        .select([
            query::col("tenant"),
            query::col("id").max().alias("last_id"),
        ])
        .order_by_column("tenant", "asc")
        .to_base()
        .unwrap()
        .get_rows()
        .await
        .unwrap();
    let pairs: Vec<_> = results
        .iter()
        .map(|row| {
            (
                row.try_get::<i64>("tenant").unwrap(),
                row.try_get::<i64>("last_id").unwrap(),
            )
        })
        .collect();
    assert_eq!(pairs, [(1, 2), (2, 3)]);
    let having = grouped().having_raw("count(*) > ?", vec![1.into()]);
    assert_eq!(having.count_rows().await.unwrap(), 1);
    assert_eq!(grouped().distinct().count_rows().await.unwrap(), 2);
    let paged = grouped().order_by_column("tenant", "desc").limit(1);
    assert_eq!(paged.count_rows().await.unwrap(), 1);
    let mut empty = models();
    empty.r#where("tenant", "=", -1);
    assert_eq!(empty.sum::<i64>("tenant").await.unwrap(), None);
    assert_eq!(empty.count_rows().await.unwrap(), 0);

    let joined = models()
        .join_columns(
            "parity_aggregate_members",
            "parity_scope_items.id",
            "=",
            "parity_aggregate_members.item_id",
        )
        .select([query::col("parity_scope_items.tenant").alias("id")]);
    assert_eq!(joined.count_rows().await.unwrap(), 4);
    let distinct = joined.distinct();
    assert_eq!(distinct.count_rows().await.unwrap(), 3);
    assert_eq!(
        distinct.sum::<i64>("parity_scope_items.id").await.unwrap(),
        Some(6)
    );

    db.unprepared("drop table parity_aggregate_members; drop table parity_scope_items")
        .await
        .unwrap();
}

#[tokio::test]
async fn model_dialect_join_variants() {
    let db = connect();
    for sql in [
        "create table parity_scope_items (id integer primary key)",
        "create table parity_scope_children (id integer primary key, parent_id integer, visible integer)",
        "insert into parity_scope_items values (1), (2)",
        "insert into parity_scope_children values (10,1,1), (11,2,0)",
    ] {
        db.statement(sql, &[]).await.unwrap();
    }
    let q = || Item::query_on(&db);
    let unscoped = || {
        q().without_global_scopes()
            .select(["parity_scope_items.id"])
    };
    let lateral_child = || {
        db.table("parity_scope_children")
            .select(["id as child_id"])
            .where_column("parent_id", "=", "parity_scope_items.id")
            .r#where("visible", "=", 1)
            .limit(1)
    };
    if matches!(db.get_driver_name(), "sqlite" | "mariadb") {
        assert!(matches!(
            unscoped().join_lateral(&mut lateral_child(), "c"),
            Err(DatabaseError::InvalidQuery("lateral join dialect"))
        ));
    } else {
        let inner = unscoped().join_lateral(&mut lateral_child(), "c").unwrap();
        assert_eq!(ids(inner.get_collection().await.unwrap()), [1]);

        let left = unscoped()
            .left_join_lateral(&mut lateral_child(), "c")
            .unwrap()
            .add_select(["c.child_id"])
            .order_by_column("parity_scope_items.id", "asc")
            .get_collection()
            .await
            .unwrap();
        assert_eq!(left.len(), 2);
        assert_eq!(left[0].get_attribute("child_id"), Some(&10.into()));
        assert_eq!(left[1].get_attribute("child_id"), Some(&Value::Null));
    }

    let straight = unscoped().straight_join(
        "parity_scope_children as c",
        "parity_scope_items.id",
        "=",
        "c.parent_id",
    );
    if matches!(db.get_driver_name(), "mysql" | "mariadb") {
        assert_eq!(straight.count_column("*").await.unwrap(), 2);
        let joined = unscoped().straight_join_with("parity_scope_children as c", |join| {
            join.on("parity_scope_items.id", "=", "c.parent_id")
                .r#where("c.visible", "=", 1)
        });
        assert_eq!(ids(joined.get_collection().await.unwrap()), [1]);

        let mut children = db
            .table("parity_scope_children")
            .select(["parent_id"])
            .r#where("visible", "=", 1);
        let joined = unscoped()
            .straight_join_sub(&mut children, "c", |join| {
                join.on("parity_scope_items.id", "=", "c.parent_id")
            })
            .unwrap();
        assert_eq!(ids(joined.get_collection().await.unwrap()), [1]);
        let joined =
            unscoped().straight_join_where("parity_scope_children as c", "c.visible", "=", 1);
        assert_eq!(joined.count_column("*").await.unwrap(), 2);
    } else {
        assert!(matches!(
            straight.to_sql(),
            Err(DatabaseError::UnsupportedOperation("straight joins"))
        ));
    }
}

#[tokio::test]
async fn model_predicates_respect_global_scopes() {
    let db = connect();
    for sql in [
        "create table parity_scope_items (id integer primary key, visible integer, tenant integer, deleted_at varchar(64), occurred_at timestamp, preferences json, label varchar(24))",
        "create table parity_scope_children (id integer primary key, parent_id integer, visible integer)",
        "insert into parity_scope_items (id,visible,tenant,deleted_at) values (1,1,1,null),(2,1,2,null)",
        "insert into parity_scope_children values (10,1,1),(11,2,0)",
        "update parity_scope_items set occurred_at = '2026-03-09 12:34:56'",
        r#"update parity_scope_items set preferences = '{"tags":["blue"],"active":true}'"#,
        "update parity_scope_items set label = 'Blue' where id = 1",
        "update parity_scope_items set label = 'blue' where id = 2",
    ] {
        db.statement(sql, &[]).await.unwrap();
    }
    let q = || Item::query_on(&db);
    let mut dynamic = q();
    assert!(
        dynamic
            .dynamic_where("whereIdOrTenant", vec![2.into()])
            .is_err()
    );
    dynamic
        .dynamic_where(
            "whereIdOrTenantAndDeletedAt",
            vec![2.into(), 1.into(), Value::Null],
        )
        .unwrap();
    assert_eq!(ids(dynamic.get_collection().await.unwrap()), [1]);
    if matches!(db.get_driver_name(), "mysql" | "mariadb") {
        let mut exact = q().without_global_scopes();
        exact.where_binary("label", "Blue");
        assert_eq!(ids(exact.get_collection().await.unwrap()), [1]);

        let mut different = q().without_global_scopes();
        different.where_not_binary("label", "Blue");
        assert_eq!(ids(different.get_collection().await.unwrap()), [2]);

        let mut alternatives = q();
        alternatives
            .r#where("id", "=", 0)
            .or_where_binary("label", "blue")
            .or_where_not_binary("label", "blue");
        assert_eq!(ids(alternatives.get_collection().await.unwrap()), [1]);
    } else {
        let mut exact = q();
        exact.where_binary("label", "Blue");
        assert!(matches!(
            exact.get_collection().await,
            Err(DatabaseError::UnsupportedOperation("binary comparison"))
        ));
    }

    let mut from_table = q().from("parity_scope_items AS selected");
    assert_eq!(from_table.qualify_column("id"), "selected.id");
    assert_eq!(
        from_table.qualify_column("parity_scope_items.id"),
        "selected.id"
    );
    assert_eq!(
        from_table.qualify_column("another_table.id"),
        "another_table.id"
    );
    assert_eq!(
        from_table.qualify_column("parity_scope_items_history.id"),
        "parity_scope_items_history.id"
    );
    let columns = from_table.qualify_columns(["parity_scope_items.id", "tenant"]);
    from_table.where_key(1);
    assert_eq!(
        ids(from_table.select(columns).get_collection().await.unwrap()),
        [1]
    );

    let mut replaced = q()
        .from("parity_scope_items as old_source")
        .set_query(db.table("parity_scope_items AS replacement"))
        .unwrap();
    assert_eq!(
        replaced.qualify_column("parity_scope_items.id"),
        "replacement.id"
    );
    replaced.where_key(vec![1, 2]);
    assert_eq!(ids(replaced.get_collection().await.unwrap()), [1]);

    let constructed =
        Builder::<Item>::from_query(db.table("parity_scope_items as initial")).unwrap();
    assert_eq!(constructed.qualify_column("id"), "initial.id");
    assert_eq!(ids(constructed.get_collection().await.unwrap()), [1]);

    let mut source = db.table("parity_scope_items").r#where("visible", "=", 1);
    let mut from_sub = q().from_sub(&mut source, "selected").unwrap();
    assert_eq!(from_sub.qualify_column("id"), "selected.id");
    from_sub.where_key(1);
    assert_eq!(ids(from_sub.get_collection().await.unwrap()), [1]);

    let mut from_raw = q().from("parity_scope_items as old_source").from_raw(
        "(select * from parity_scope_items where visible = ?) as parity_scope_items",
        vec![1.into()],
    );
    from_raw.where_key(1);
    assert_eq!(ids(from_raw.get_collection().await.unwrap()), [1]);

    let from_table = q()
        .from_sub(&mut source, "selected")
        .unwrap()
        .from("parity_scope_items");
    assert_eq!(from_table.qualify_column("id"), "parity_scope_items.id");
    assert_eq!(
        from_table.get_bindings().unwrap(),
        [1.into(), 1.into(), 1.into()]
    );

    let step = Arc::new(AtomicUsize::new(0));
    let before = step.clone();
    let after = step.clone();
    let mut tx = db.begin_transaction().await.unwrap();
    let models = q()
        .before_query(move |query| {
            assert_eq!(before.fetch_add(1, Ordering::SeqCst), 0);
            Ok(query.select(["id"]).r#where("id", ">", 0))
        })
        .before_query(|query| {
            assert_eq!(query.get_columns(), ["id"]);
            Ok(query.order_by_desc("id"))
        })
        .after_query(move |models| {
            assert_eq!(after.fetch_add(1, Ordering::SeqCst), 1);
            Ok(models)
        })
        .get_in_transaction(&mut tx)
        .await
        .unwrap();
    assert_eq!(ids(models), [1]);
    assert_eq!(step.load(Ordering::SeqCst), 2);
    assert!(matches!(
        q().before_query(|_| Err(DatabaseError::InvalidQuery("验收回调")))
            .after_query(|_| panic!("查询失败后执行了模型回调"))
            .get_in_transaction(&mut tx)
            .await,
        Err(DatabaseError::InvalidQuery("验收回调"))
    ));
    assert_eq!(ids(q().get_in_transaction(&mut tx).await.unwrap()), [1]);
    tx.roll_back(None).await.unwrap();

    let locked = || q().select(["id"]);
    let shared = locked().shared_lock().to_sql().unwrap().text().to_owned();
    let raw_clause = match db.get_driver_name() {
        "pgsql" => {
            assert!(shared.ends_with(" for share"));
            "for no key update"
        }
        "mysql" | "mariadb" => {
            assert!(shared.ends_with(" lock in share mode"));
            "for update"
        }
        _ => "for update",
    };
    let mut tx = db.begin_transaction().await.unwrap();
    let rows = locked()
        .shared_lock()
        .get_in_transaction(&mut tx)
        .await
        .unwrap();
    assert_eq!(ids(rows), [1]);
    let rows = locked()
        .lock(raw_clause)
        .get_in_transaction(&mut tx)
        .await
        .unwrap();
    assert_eq!(ids(rows), [1]);
    tx.roll_back(None).await.unwrap();

    let ordered = || {
        q().without_global_scopes()
            .select(["id"])
            .order_by_column("id", "asc")
    };
    assert_eq!(
        ids(ordered().skip(1).take(1).get_collection().await.unwrap()),
        [2]
    );
    assert_eq!(
        ids(ordered().for_page(2, 1).get_collection().await.unwrap()),
        [2]
    );
    assert_eq!(
        ids(ordered()
            .for_page_before_id(2, Some(3.into()), "id")
            .get_collection()
            .await
            .unwrap()),
        [2, 1]
    );
    assert_eq!(
        ids(ordered()
            .reorder_desc("id")
            .for_page_after_id(2, None, "id")
            .get_collection()
            .await
            .unwrap()),
        [1, 2]
    );
    let page = q()
        .select(["id"])
        .for_page_after_id(1, Some(1.into()), "id");
    assert!(page.get_collection().await.unwrap().is_empty());
    let mut page = q().select(["id"]);
    page.r#where("id", "=", 2).or_where("id", "=", 1);
    assert_eq!(
        ids(page
            .for_page_before_id(2, Some(2.into()), "id")
            .get_collection()
            .await
            .unwrap()),
        [1]
    );
    let per_group = ordered().group_limit(1, "visible");
    assert_eq!(ids(per_group.get_collection().await.unwrap()), [1]);

    let mut branch = q().select(["id"]);
    branch.r#where("id", ">", 0);
    let mut branch = branch.to_base().unwrap();
    let mut union = q().select(["id"]).union(&mut branch).unwrap();
    union.r#where("id", ">", 0);
    assert_eq!(ids(union.get_collection().await.unwrap()), [1]);

    let mut branch = q().select(["id"]).to_base().unwrap();
    let union = q()
        .select(["id"])
        .union_all(&mut branch)
        .unwrap()
        .order_by_column("id", "asc");
    assert_eq!(ids(union.get_collection().await.unwrap()), [1, 1]);

    let union = q()
        .select(["id"])
        .union_with(
            |query| {
                query
                    .from("parity_scope_items")
                    .select(["id"])
                    .r#where("id", "=", 2)
            },
            true,
        )
        .unwrap()
        .order_by_column("id", "asc")
        .for_page(2, 1);
    assert_eq!(ids(union.get_collection().await.unwrap()), [2]);

    let joined = q()
        .without_global_scopes()
        .select(["parity_scope_items.id", "c.id as child_id"])
        .left_join_with("parity_scope_children as c", |join| {
            join.on("parity_scope_items.id", "=", "c.parent_id")
                .r#where("c.visible", "=", 1)
        })
        .order_by_column("parity_scope_items.id", "asc")
        .get_collection()
        .await
        .unwrap();
    assert_eq!(joined.len(), 2);
    assert_eq!(joined[0].get_attribute("child_id"), Some(&10.into()));
    assert_eq!(joined[1].get_attribute("child_id"), Some(&Value::Null));

    let mut child_keys = db
        .table("parity_scope_children")
        .select(["parent_id", "id as child_id"])
        .r#where("visible", "=", 1);
    let mut joined = q()
        .select(["parity_scope_items.id", "c.child_id"])
        .join_sub(&mut child_keys, "c", |join| {
            join.on("parity_scope_items.id", "=", "c.parent_id")
                .r#where("c.child_id", ">", 9)
        })
        .unwrap();
    joined.r#where("parity_scope_items.id", "=", 1);
    let joined = joined.get_collection().await.unwrap();
    assert_eq!(joined.len(), 1);
    assert_eq!(joined[0].get_attribute("child_id"), Some(&10.into()));

    let joined = q()
        .without_global_scopes()
        .select(["c.id as child_id"])
        .right_join_with("parity_scope_children as c", |join| {
            join.on("parity_scope_items.id", "=", "c.parent_id")
                .r#where("c.visible", "=", 1)
        })
        .order_by_column("c.id", "asc")
        .get_collection()
        .await
        .unwrap();
    assert_eq!(joined.len(), 2);
    assert_eq!(joined[1].get_attribute("child_id"), Some(&11.into()));

    let mut grouped = q()
        .select(["id", "tenant"])
        .group_by(["id", "tenant"])
        .having_not_null(&["tenant"])
        .having_nested(|query| {
            query
                .having_between("tenant", [1.into(), 1.into()])
                .or_having("id", "=", 2)
        });
    grouped.r#where("visible", "=", 1);
    assert_eq!(ids(grouped.get_collection().await.unwrap()), [1]);

    let mut grouped = q()
        .select_raw("count(*) as row_count", Vec::new())
        .group_by_raw("tenant + ?", vec![3.into()])
        .having_raw("count(*) > ?", vec![2.into()])
        .or_having_raw("count(*) = ?", vec![1.into()]);
    grouped.r#where("id", ">", 0);
    let rows = grouped.get_collection().await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].get_attribute("row_count"), Some(&1.into()));

    let mut grouped = q().select(["id"]);
    grouped
        .r#where("id", "=", 0)
        .or_where_nested(|group| group.r#where("id", "=", 2).r#where("tenant", "=", 2))
        .or_where_not(|group| group.r#where("id", "=", 2).r#where("tenant", "=", 2));
    assert_eq!(ids(grouped.get_collection().await.unwrap()), [1]);

    let mut excluded = q().select(["id"]);
    excluded
        .r#where("id", "=", 0)
        .or_where_nested(|group| group.r#where("id", "=", 1).r#where("tenant", "=", 2));
    assert!(excluded.get_collection().await.unwrap().is_empty());

    let mut raw = q().select(["id"]);
    raw.r#where("visible", "=", 1)
        .where_raw("id = ? and tenant <> ?", vec![1.into(), 2.into()])
        .or_where_raw("id = ?", vec![2.into()]);
    assert_eq!(ids(raw.get_collection().await.unwrap()), [1]);

    let visible_children = |query: query::Builder<'static>| {
        query
            .from("parity_scope_children")
            .where_column("parent_id", "=", "parity_scope_items.id")
            .r#where("visible", "=", 1)
    };
    let children = || visible_children(db.table("parity_scope_children"));
    let mut child_id = children().select(["parity_scope_children.id"]);
    let mut projected = q()
        .select(["id"])
        .select_raw("id + ? as offset_id", vec![9.into()])
        .select_sub(&mut child_id, "child_id")
        .unwrap();
    projected.r#where("tenant", "=", 1);
    let rows = projected.get_collection().await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].get_attribute("id"), Some(&1.into()));
    assert_eq!(rows[0].get_attribute("offset_id"), Some(&10.into()));
    assert_eq!(rows[0].get_attribute("child_id"), Some(&10.into()));

    let mut child_id = children().select(["parity_scope_children.id"]);
    let rows = q()
        .select_raw("id + ? as offset_id", vec![9.into()])
        .select_sub(&mut child_id, "child_id")
        .unwrap()
        .select(["id"])
        .get_collection()
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].get_attribute("id"), Some(&1.into()));
    assert!(rows[0].get_attribute("offset_id").is_none());
    assert!(rows[0].get_attribute("child_id").is_none());

    let mut child_id = children().select(["parity_scope_children.id"]);
    let rows = q()
        .add_select_sub(&mut child_id, "child_id")
        .unwrap()
        .get_collection()
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].get_attribute("id"), Some(&1.into()));
    assert_eq!(rows[0].get_attribute("tenant"), Some(&1.into()));
    assert_eq!(rows[0].get_attribute("child_id"), Some(&10.into()));

    let mut child_id = children().select(["parity_scope_children.id"]);
    let projected = || q().select(["id"]).add_select(["id", "visible", "visible"]);
    assert_eq!(projected().get_query().get_columns(), ["id", "visible"]);
    let rows = projected()
        .add_select_sub(&mut child_id, "child_id")
        .unwrap()
        .get_collection()
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].get_attribute("visible"), Some(&1.into()));
    assert_eq!(rows[0].get_attribute("child_id"), Some(&10.into()));
    assert!(rows[0].get_attribute("tenant").is_none());

    let mut matched = q().select(["id"]);
    matched
        .where_exists(&mut children())
        .unwrap()
        .where_exists_with(visible_children, false, false)
        .unwrap();
    assert_eq!(ids(matched.get_collection().await.unwrap()), [1]);

    let mut excluded = q().select(["id"]);
    excluded.where_not_exists(&mut children()).unwrap();
    assert!(excluded.get_collection().await.unwrap().is_empty());

    let mut alternatives = q().select(["id"]);
    alternatives
        .r#where("id", "=", 0)
        .or_where_exists(&mut children())
        .unwrap()
        .or_where_not_exists(&mut children())
        .unwrap();
    assert_eq!(ids(alternatives.get_collection().await.unwrap()), [1]);

    let mut negated = q().select(["id"]).without_global_scopes();
    negated
        .r#where("id", "=", 0)
        .add_where_exists_query(&mut children(), true, true)
        .unwrap();
    assert_eq!(ids(negated.get_collection().await.unwrap()), [2]);

    let parent_ids = |query: query::Builder<'static>| {
        query
            .from("parity_scope_children")
            .select(["parent_id"])
            .r#where("visible", "=", 1)
    };
    let parents = || parent_ids(db.table("parity_scope_children"));
    let unscoped = || q().select(["id"]).without_global_scopes();
    let child_order = || {
        db.table("parity_scope_children")
            .select(["parity_scope_children.id"])
            .where_column("parent_id", "=", "parity_scope_items.id")
            .r#where("visible", ">=", 0)
    };
    let mut ordered = unscoped().order_by_sub(&mut child_order(), "DESC").unwrap();
    ordered.r#where("id", ">", 0);
    assert_eq!(ids(ordered.get_collection().await.unwrap()), [2, 1]);

    assert!(matches!(
        unscoped().order_by_sub(&mut child_order(), "unknown"),
        Err(DatabaseError::InvalidQuery("order direction"))
    ));
    let reset_order = || {
        let mut scoped = unscoped()
            .order_by_raw("id + ?", vec![10.into()])
            .order_by_sub(&mut child_order(), "asc")
            .unwrap()
            .reorder_desc("id");
        scoped.r#where("id", ">", 0);
        scoped
    };
    assert_eq!(reset_order().get_bindings().unwrap(), [0.into()]);
    assert_eq!(ids(reset_order().get_collection().await.unwrap()), [2, 1]);
    assert_eq!(
        ids(unscoped()
            .order_by_desc("id")
            .get_collection()
            .await
            .unwrap()),
        [2, 1]
    );
    let mut random_ids = ids(unscoped()
        .in_random_order(Some(42))
        .get_collection()
        .await
        .unwrap());
    random_ids.sort_unstable();
    assert_eq!(random_ids, [1, 2]);

    let mut included = unscoped();
    included.where_in_sub("id", &mut parents()).unwrap();
    assert_eq!(ids(included.get_collection().await.unwrap()), [1]);

    let mut excluded = unscoped();
    excluded.where_not_in_sub("id", &mut parents()).unwrap();
    assert_eq!(ids(excluded.get_collection().await.unwrap()), [2]);

    let mut from_closure = unscoped();
    from_closure
        .r#where("id", "=", 0)
        .where_in_sub_with("id", parent_ids, true, true)
        .unwrap();
    assert_eq!(ids(from_closure.get_collection().await.unwrap()), [2]);

    let mut scalar = unscoped();
    scalar
        .r#where("visible", "=", 1)
        .where_sub("id", "=", &mut parents())
        .unwrap();
    assert_eq!(ids(scalar.get_collection().await.unwrap()), [1]);

    let mut scalar = q().select(["id"]);
    scalar
        .r#where("id", "=", 0)
        .or_where_sub("id", "=", &mut parents())
        .unwrap()
        .where_sub_with("id", ">", parent_ids, true)
        .unwrap();
    assert_eq!(ids(scalar.get_collection().await.unwrap()), [1]);

    let mut scalar = unscoped();
    scalar.r#where("id", "=", 2);
    assert!(matches!(
        scalar.where_sub_value(&mut parents(), ">", Value::Null, false),
        Err(DatabaseError::InvalidQuery("operator for null value"))
    ));
    scalar
        .where_sub_value(
            &mut parents(),
            "<",
            query::Expression::new("?").with_bindings(vec![2.into()]),
            false,
        )
        .unwrap();
    assert_eq!(ids(scalar.get_collection().await.unwrap()), [2]);

    let mut scalar = unscoped();
    scalar
        .where_sub_value_with(
            |query| parent_ids(query).r#where("id", "=", 0),
            "=",
            Value::Null,
            false,
        )
        .unwrap();
    assert_eq!(scalar.count_column("*").await.unwrap(), 2);

    let mut alternatives = q().select(["id"]);
    alternatives
        .r#where("id", "=", 0)
        .or_where_in_sub("id", &mut parents())
        .unwrap()
        .or_where_not_in_sub("id", &mut parents())
        .unwrap();
    assert_eq!(ids(alternatives.get_collection().await.unwrap()), [1]);

    let mut raw = q().select(["id"]);
    raw.where_raw("id = ? and tenant <> ?", vec![1.into(), 1.into()]);
    assert!(raw.get_collection().await.unwrap().is_empty());

    let mut raw = q().select(["id"]);
    raw.r#where("id", "=", 0)
        .or_where_raw("id = ? and tenant = ?", vec![1.into(), 1.into()]);
    assert_eq!(ids(raw.get_collection().await.unwrap()), [1]);

    let mut equal = q().select(["id"]);
    equal
        .where_null_safe_equals("deleted_at", Value::Null)
        .where_null_safe_equals_operands("id", query::Expression::new("tenant"), false);
    assert_eq!(ids(equal.get_collection().await.unwrap()), [1]);

    let mut different = q().select(["id"]);
    different.where_null_safe_equals("deleted_at", "2026-03-09");
    assert!(different.get_collection().await.unwrap().is_empty());

    let mut alternatives = q().select(["id"]);
    alternatives
        .r#where("id", "=", 0)
        .or_where_null_safe_equals("deleted_at", Value::Null);
    assert_eq!(ids(alternatives.get_collection().await.unwrap()), [1]);

    let date = jiff::civil::Date::new(2026, 3, 9).unwrap();
    let time = jiff::civil::Time::new(12, 34, 56, 0).unwrap();
    let mut dated = q();
    dated
        .where_date("occurred_at", "=", date)
        .where_time("occurred_at", "=", time)
        .where_day("occurred_at", "=", 9)
        .where_month("occurred_at", "=", 3)
        .where_year("occurred_at", "=", 2026);
    assert_eq!(ids(dated.get_collection().await.unwrap()), [1]);
    let mut alternatives = q();
    alternatives
        .r#where("id", "=", 0)
        .or_where_date("occurred_at", "=", date)
        .or_where_time("occurred_at", "=", time)
        .or_where_day("occurred_at", "=", 9)
        .or_where_month("occurred_at", "=", 3)
        .or_where_year("occurred_at", "=", 2026);
    assert_eq!(ids(alternatives.get_collection().await.unwrap()), [1]);

    let mut ranges = q().select(["id"]);
    let mut value_ranges = q().select(["id"]);
    value_ranges
        .where_value_between(1, ["tenant", "id"])
        .where_value_not_between(3, ["tenant", "id"]);
    assert_eq!(ids(value_ranges.get_collection().await.unwrap()), [1]);

    let mut alternative_ranges = q().select(["id"]);
    alternative_ranges
        .r#where("id", "=", 0)
        .or_where_value_between(2, ["tenant", "id"])
        .or_where_value_not_between(
            query::Expression::new("id + ?").with_bindings(vec![1.into()]),
            ["tenant", "id"],
        );
    assert_eq!(ids(alternative_ranges.get_collection().await.unwrap()), [1]);

    let mut matching = q().select(["id"]);
    matching
        .where_any(&["id", "tenant"], "=", 1)
        .where_all(&["id", "tenant"], "=", 1)
        .where_none(&["id", "tenant"], "=", 2);
    assert_eq!(ids(matching.get_collection().await.unwrap()), [1]);

    let mut combined = q().select(["id"]);
    combined
        .r#where("id", "=", 0)
        .or_where_any(&["id", "tenant"], "=", 2)
        .or_where_all(&["id", "tenant"], "=", 1)
        .or_where_none(&["id", "tenant"], "=", 3);
    assert_eq!(ids(combined.get_collection().await.unwrap()), [1]);

    let mut excluded = q().select(["id"]);
    excluded.where_none(&["id", "tenant"], "=", 1);
    assert!(excluded.get_collection().await.unwrap().is_empty());
    ranges
        .where_between_columns("id", ["tenant", "id"])
        .where_integer_in_raw("id", vec![1, 2])
        .where_integer_not_in_raw("id", vec![])
        .or_where_between_columns("id", ["tenant", "id"])
        .or_where_not_between_columns("id", ["tenant", "id"])
        .or_where_integer_in_raw("id", vec![2])
        .or_where_integer_not_in_raw("id", vec![3]);
    assert_eq!(ids(ranges.get_collection().await.unwrap()), [1]);
    let mut excluded = q().select(["id"]);
    excluded.where_not_between_columns("id", ["id", "id"]);
    assert!(excluded.get_collection().await.unwrap().is_empty());

    let mut tuples = q().select(["id"]);
    tuples.r#where("id", "=", 0);
    assert!(matches!(
        tuples.where_row_values(&["id", "tenant"], "=", vec![1.into()]),
        Err(DatabaseError::InvalidQuery("row value count"))
    ));
    assert!(matches!(
        tuples.or_where_row_values(&["id", "tenant"], "invalid", vec![1.into(), 1.into()]),
        Err(DatabaseError::InvalidQuery("comparison operator"))
    ));
    tuples
        .where_row_values(&["id", "tenant"], "=", vec![1.into(), 1.into()])
        .unwrap();
    assert!(tuples.get_collection().await.unwrap().is_empty());

    let mut alternatives = q().select(["id"]);
    alternatives.r#where("id", "=", 0);
    alternatives
        .or_where_row_values(&["id", "tenant"], "<=", vec![2.into(), 2.into()])
        .unwrap();
    assert_eq!(ids(alternatives.get_collection().await.unwrap()), [1]);

    let mut json_predicates = q().select(["id"]);
    json_predicates
        .where_json_contains("preferences->tags", json!("blue"))
        .where_json_doesnt_contain("preferences->tags", json!("green"))
        .where_json_contains_key("preferences->active")
        .where_json_doesnt_contain_key("preferences->missing")
        .where_json_length("preferences->tags", "=", 1)
        .or_where_json_contains("preferences->tags", json!("blue"))
        .or_where_json_doesnt_contain("preferences->tags", json!("green"))
        .or_where_json_contains_key("preferences->active")
        .or_where_json_doesnt_contain_key("preferences->missing")
        .or_where_json_length("preferences->tags", "=", 1);
    assert_eq!(ids(json_predicates.get_collection().await.unwrap()), [1]);

    let mut insensitive = q().select(["id"]);
    insensitive
        .where_like("label", "b%", false)
        .where_not_like("label", "b%", true);
    assert_eq!(ids(insensitive.get_collection().await.unwrap()), [1]);

    let mut alternatives = q().select(["id"]);
    alternatives
        .where_like("label", "b%", true)
        .or_where_like("label", "b%", false)
        .or_where_not_like("label", "z%", true);
    assert_eq!(ids(alternatives.get_collection().await.unwrap()), [1]);

    let mut overlaps = q().select(["id"]);
    overlaps
        .where_json_overlaps("preferences->tags", json!(["blue", "green"]))
        .where_json_doesnt_overlap("preferences->tags", json!(["green"]))
        .or_where_json_overlaps("preferences->tags", json!(["blue"]))
        .or_where_json_doesnt_overlap("preferences->tags", json!(["green"]));
    let result = overlaps.get_collection().await;
    if matches!(db.get_driver_name(), "mysql" | "mariadb") {
        assert_eq!(ids(result.unwrap()), [1]);
    } else {
        assert!(matches!(
            result,
            Err(DatabaseError::UnsupportedOperation("JSON overlaps"))
        ));
    }

    let mut predicates = q();
    predicates
        .where_column("id", "=", "tenant")
        .where_null("deleted_at")
        .where_in("id", vec![1.into(), 2.into()])
        .where_between("id", [1.into(), 2.into()])
        .where_not_in("id", vec![])
        .where_not_between("id", [3.into(), 4.into()]);
    assert_eq!(ids(predicates.get_collection().await.unwrap()), [1]);

    let mut alternatives = q();
    alternatives
        .where_not_null("deleted_at")
        .or_where_not_null("deleted_at")
        .or_where_column("id", "=", "tenant")
        .or_where_null("deleted_at")
        .or_where_in("id", vec![2.into()])
        .or_where_not_in("id", vec![3.into()])
        .or_where_between("id", [1.into(), 2.into()])
        .or_where_not_between("id", [3.into(), 4.into()]);
    assert_eq!(ids(alternatives.get_collection().await.unwrap()), [1]);
}

#[tokio::test]
async fn model_scopes_query_replacement_and_eager_loads_follow_fixed_reference() {
    let db = connect();
    for sql in [
        "create table parity_scope_items (id integer primary key, visible integer, tenant integer, deleted_at varchar(64))",
        "create table parity_scope_children (id integer primary key, parent_id integer, visible integer)",
        "insert into parity_scope_items values (1,1,1,null),(2,1,2,null),(3,0,1,null),(4,1,1,'2026-11-23 00:00:00')",
        "insert into parity_scope_children values (10,1,1),(11,1,0),(12,2,1)",
    ] {
        db.statement(sql, &[]).await.unwrap();
    }
    let reference: Json =
        serde_json::from_str(include_str!("reference/eloquent-scopes.json")).unwrap();
    assert_eq!(reference.as_object().unwrap().len(), 23);
    let q = || Item::query_on(&db);
    let hidden = || {
        let mut query = q();
        query.where_key(2);
        query
    };
    let scoped = hidden();
    let preview = scoped.to_sql().unwrap();
    let sql = preview.text();
    assert_eq!(hidden().get_connection().unwrap().get_name(), db.get_name());
    let grammar = hidden().get_grammar().unwrap();
    assert!(sql.contains(&grammar.table("parity_scope_items").unwrap()));
    assert!(sql.contains(&grammar.column("tenant").unwrap()));
    let expression = hidden()
        .raw("id + ?")
        .unwrap()
        .with_bindings(vec![9.into()]);
    assert_eq!(
        q().numeric_aggregate("min", expression).await.unwrap(),
        Value::from(10)
    );
    assert!(sql.contains("tenant"));
    assert!(sql.contains("deleted_at"));
    assert_eq!(
        preview.bindings(),
        [Value::from(2), Value::from(1), Value::from(1)]
    );
    let bindings = hidden().get_raw_bindings().unwrap();
    assert_eq!(
        bindings["where"],
        [Value::from(2), Value::from(1), Value::from(1)]
    );
    let raw_sql = hidden().to_raw_sql().unwrap();
    let plan = hidden().explain().await.unwrap();
    let plan_column = match db.get_driver_name() {
        "sqlite" => "opcode",
        "pgsql" => "QUERY PLAN",
        "mysql" | "mariadb" => "select_type",
        driver => panic!("未知验收驱动 {driver}"),
    };
    assert!(!plan.is_empty());
    assert!(plan[0].get(plan_column).is_some());
    assert!(raw_sql.contains("= 2"));
    assert!(!raw_sql.contains('?'));
    let unnumbered = if db.get_driver_name() == "pgsql" {
        sql.replace("$1", "?").replace("$2", "?").replace("$3", "?")
    } else {
        sql.to_owned()
    };
    let mut dump = Vec::new();
    let base = hidden().dump_to(&mut dump, &[&"scope probe"]).unwrap();
    let dump = String::from_utf8(dump).unwrap();
    assert!(dump.contains(&unnumbered));
    assert!(dump.contains("scope probe"));
    assert!(!base.exists().await.unwrap());
    let mut raw_dump = Vec::new();
    hidden().dump_raw_sql_to(&mut raw_dump).unwrap();
    assert_eq!(String::from_utf8(raw_dump).unwrap().trim_end(), raw_sql);
    assert!(matches!(
        hidden().dd(),
        Err(DatabaseError::DumpAndDie(message)) if message.contains(&unnumbered)
    ));
    assert!(matches!(
        hidden().dd_raw_sql(),
        Err(DatabaseError::DumpAndDie(message)) if message == raw_sql
    ));
    assert!(
        !hidden()
            .without_global_scopes()
            .to_sql()
            .unwrap()
            .text()
            .contains("tenant")
    );
    assert!(q().exists().await.unwrap());
    assert!(scoped.doesnt_exist().await.unwrap());
    assert!(hidden().without_global_scopes().exists().await.unwrap());
    assert!(matches!(
        hidden().exists_or(|| async { Ok(42) }).await.unwrap(),
        query::ExistsOr::Callback(42)
    ));
    assert!(matches!(
        hidden()
            .doesnt_exist_or(|| async { Err::<(), _>(DatabaseError::RecordNotFound) })
            .await
            .unwrap(),
        query::ExistsOr::Satisfied
    ));
    assert!(matches!(
        q().doesnt_exist_or(|| async { Err::<(), _>(DatabaseError::RecordNotFound) })
            .await,
        Err(DatabaseError::RecordNotFound)
    ));
    assert_eq!(q().count_column("*").await.unwrap(), 1);
    let scoped = q();
    assert_eq!(scoped.min::<i64>("id").await.unwrap(), Some(1));
    assert_eq!(scoped.max::<i64>("id").await.unwrap(), Some(1));
    assert_eq!(scoped.sum::<i64>(query::col("id")).await.unwrap(), Some(1));
    assert_eq!(scoped.avg("id").await.unwrap(), Some(1.0));
    assert_eq!(scoped.min_untyped("id").await.unwrap(), Value::from(1));
    let unscoped = || q().without_global_scopes();
    assert_eq!(
        q().raw_value("id + ?", vec![9.into()]).await.unwrap(),
        Value::from(10)
    );
    assert_eq!(hidden().raw_value("id", vec![]).await.unwrap(), Value::Null);
    let projected = q()
        .select(["id"])
        .timeout(Some(1))
        .unwrap()
        .select_expression(
            query::Expression::new("id + ?").with_bindings(vec![9.into()]),
            "offset_id",
        )
        .unwrap()
        .get_collection()
        .await
        .unwrap();
    assert_eq!(projected.len(), 1);
    assert_eq!(projected[0].get_attribute("offset_id"), Some(&10.into()));
    let aggregate = q();
    let columns = aggregate.qualify_columns([
        query::col("id").count_distinct().alias("entries"),
        query::col("*").count().alias("rows"),
    ]);
    let result = aggregate.select(columns).first().await.unwrap().unwrap();
    assert_eq!(result.get_attribute("entries"), Some(&1.into()));
    assert_eq!(result.get_attribute("rows"), Some(&1.into()));
    assert_eq!(
        q().order_by_column("id", "asc")
            .implode("id", "|")
            .await
            .unwrap(),
        "1"
    );
    assert_eq!(
        unscoped()
            .order_by_column("id", "asc")
            .implode("id", "|")
            .await
            .unwrap(),
        "1|2|3|4"
    );
    assert_eq!(q().get_count_for_pagination("id AS item").await.unwrap(), 1);
    assert_eq!(
        unscoped()
            .get_count_for_pagination_columns([
                query::Expression::new("nullif(id, ?)").with_bindings(vec![2.into()])
            ])
            .await
            .unwrap(),
        3
    );
    assert_eq!(unscoped().max_untyped("id").await.unwrap(), Value::from(4));
    let distinct = unscoped().select(["tenant"]).distinct();
    assert_eq!(distinct.count_rows().await.unwrap(), 4);
    assert_eq!(distinct.sum::<i64>("id").await.unwrap(), Some(10));
    assert_eq!(distinct.avg("id").await.unwrap(), Some(2.5));
    assert_eq!(
        unscoped()
            .distinct_columns(["tenant"])
            .count_column("*")
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        unscoped().average("id").await.unwrap(),
        unscoped().avg_untyped("id").await.unwrap()
    );
    assert_eq!(
        q().numeric_aggregate(
            "min",
            query::Expression::new("id + ?").with_bindings(vec![9.into()]),
        )
        .await
        .unwrap(),
        Value::from(10)
    );
    let mut empty = q();
    empty.r#where("id", "=", -1);
    assert_eq!(empty.sum::<i64>("id").await.unwrap(), None);
    assert_eq!(empty.sum_untyped("id").await.unwrap(), Value::from(0));
    let tenants = q()
        .without_global_scopes()
        .select(["tenant"])
        .distinct()
        .get_collection()
        .await
        .unwrap();
    assert_eq!(tenants.len(), 2);
    let page = q()
        .without_global_scopes()
        .select(["id", "tenant"])
        .distinct_columns(["tenant"])
        .order_by_column("tenant", "asc")
        .order_by_column("id", "asc")
        .paginate(2)
        .await
        .unwrap();
    assert_eq!(page.total(), 2);
    let direct = q()
        .with_savepoint_if_needed(None, |transaction| {
            Box::pin(async move {
                assert!(transaction.is_none());
                Ok(42)
            })
        })
        .await
        .unwrap();
    assert_eq!(direct, 42);
    let mut transaction = db.begin_transaction().await.unwrap();
    let query = q();
    let failed = query
        .with_savepoint_if_needed(Some(&mut transaction), |transaction| {
            Box::pin(async move {
                let transaction = transaction.unwrap();
                assert_eq!(transaction.transaction_level(), 2);
                transaction
                    .statement("insert into parity_scope_items values (9,1,1,null)", &[])
                    .await?;
                Err::<(), _>(DatabaseError::RecordNotFound)
            })
        })
        .await;
    assert!(matches!(failed, Err(DatabaseError::RecordNotFound)));
    assert_eq!(transaction.transaction_level(), 1);
    let rows = transaction
        .select("select id from parity_scope_items where id = 9", &[])
        .await
        .unwrap();
    assert!(rows.is_empty());
    query
        .with_savepoint_if_needed(Some(&mut transaction), |transaction| {
            Box::pin(async move {
                let transaction = transaction.unwrap();
                transaction
                    .statement("insert into parity_scope_items values (9,1,1,null)", &[])
                    .await?;
                Ok(())
            })
        })
        .await
        .unwrap();
    let rows = transaction
        .select("select id from parity_scope_items where id = 9", &[])
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    let existing = q()
        .create_or_first_in_transaction(
            &mut transaction,
            [("id".into(), 9.into())].into_iter().collect(),
            openrust::database::eloquent::Attributes::from([
                ("visible".into(), 1.into()),
                ("tenant".into(), 1.into()),
            ]),
        )
        .await
        .unwrap();
    assert_eq!(existing.get_key(), Some(&9.into()));
    assert!(!existing.state().was_recently_created());
    let inserted = q()
        .create_or_first_in_transaction(
            &mut transaction,
            [("id".into(), 10.into())].into_iter().collect(),
            openrust::database::eloquent::Attributes::from([
                ("visible".into(), 1.into()),
                ("tenant".into(), 1.into()),
            ]),
        )
        .await
        .unwrap();
    assert!(inserted.state().was_recently_created());
    let existing = q()
        .first_or_create_in_transaction(
            &mut transaction,
            [("id".into(), 10.into())].into_iter().collect(),
            openrust::database::eloquent::relations::RelatedValues::deferred(|| {
                panic!("命中时无需计算创建属性")
            }),
        )
        .await
        .unwrap();
    assert_eq!(existing.get_key(), Some(&10.into()));
    let updated = q()
        .update_or_create_in_transaction(
            &mut transaction,
            [("id".into(), 10.into())].into_iter().collect(),
            openrust::database::eloquent::Attributes::from([("tenant".into(), 2.into())]),
        )
        .await
        .unwrap();
    assert_eq!(updated.get_attribute("tenant"), Some(&2.into()));
    assert!(!updated.state().was_recently_created());
    let created = q()
        .update_or_create_in_transaction(
            &mut transaction,
            [("id".into(), 11.into())].into_iter().collect(),
            openrust::database::eloquent::Attributes::from([
                ("tenant".into(), 1.into()),
                ("visible".into(), 1.into()),
            ]),
        )
        .await
        .unwrap();
    assert!(created.state().was_recently_created());
    for expected in [5, 7] {
        let counted = q()
            .without_global_scopes()
            .increment_or_create_in_transaction(
                &mut transaction,
                [("id".into(), 12.into())].into_iter().collect(),
                "visible",
                5,
                2,
                openrust::database::eloquent::Attributes::from([("tenant".into(), 1.into())]),
            )
            .await
            .unwrap();
        assert_eq!(counted.get_attribute("visible"), Some(&expected.into()));
        assert_eq!(counted.state().was_recently_created(), expected == 5);
    }
    let restored = q()
        .create_or_restore_in_transaction(
            &mut transaction,
            [("id".into(), 4.into())].into_iter().collect(),
            openrust::database::eloquent::Attributes::from([
                ("tenant".into(), 1.into()),
                ("visible".into(), 1.into()),
            ]),
        )
        .await
        .unwrap();
    assert_eq!(restored.get_attribute("deleted_at"), Some(&Value::Null));
    transaction
        .statement(
            "update parity_scope_items set deleted_at = '2026-11-23 00:00:00' where id = 4",
            &[],
        )
        .await
        .unwrap();
    let restored = q()
        .restore_or_create_in_transaction(
            &mut transaction,
            [("id".into(), 4.into())].into_iter().collect(),
            openrust::database::eloquent::relations::RelatedValues::deferred(|| {
                panic!("恢复现有记录时无需计算创建属性")
            }),
        )
        .await
        .unwrap();
    assert_eq!(restored.get_attribute("deleted_at"), Some(&Value::Null));
    transaction.roll_back(None).await.unwrap();
    assert!(q().find(4).await.unwrap().is_none());
    assert!(q().find(10).await.unwrap().is_none());
    assert!(q().find(11).await.unwrap().is_none());
    assert!(
        q().without_global_scopes()
            .find(12)
            .await
            .unwrap()
            .is_none()
    );
    if matches!(db.get_driver_name(), "mysql" | "mariadb") {
        let mut snapshot = db.begin_transaction().await.unwrap();
        assert!(
            snapshot
                .select("select id from parity_scope_items where id = 99", &[])
                .await
                .unwrap()
                .is_empty()
        );
        db.statement("insert into parity_scope_items values (99,1,1,null)", &[])
            .await
            .unwrap();
        let existing = q()
            .create_or_first_in_transaction(
                &mut snapshot,
                [("id".into(), 99.into())].into_iter().collect(),
                openrust::database::eloquent::Attributes::from([
                    ("visible".into(), 1.into()),
                    ("tenant".into(), 1.into()),
                ]),
            )
            .await
            .unwrap();
        assert_eq!(existing.get_key(), Some(&99.into()));
        assert!(!existing.state().was_recently_created());
        snapshot.roll_back(None).await.unwrap();
        db.statement("delete from parity_scope_items where id = 99", &[])
            .await
            .unwrap();
    }
    let mut grouped_not = q().without_global_scopes().order_by_column("id", "asc");
    grouped_not.where_not(|conditions| {
        conditions
            .r#where("tenant", "=", 2)
            .or_where("visible", "=", 0)
    });
    assert_eq!(ids(grouped_not.get_collection().await.unwrap()), [1, 4]);
    let mut scoped_or_not = q().order_by_column("id", "asc");
    scoped_or_not
        .r#where("id", "=", 99)
        .or_where_not(|conditions| conditions.r#where("id", "=", 99));
    assert_eq!(ids(scoped_or_not.get_collection().await.unwrap()), [1]);
    assert_eq!(q().get_limit(), None);
    assert_eq!(q().get_offset(), None);
    let limited = q()
        .without_global_scopes()
        .order_by_column("id", "asc")
        .limit(1)
        .offset(2);
    assert_eq!(limited.get_limit(), Some(1));
    assert_eq!(limited.get_offset(), Some(2));
    assert_eq!(ids(limited.get_collection().await.unwrap()), [3]);
    let query = q();
    let columns = query.qualify_columns([
        query::Column::from("id"),
        "parity_scope_items.tenant".into(),
        query::Expression::new("id + ? as offset_id")
            .with_bindings(vec![10.into()])
            .into(),
    ]);
    assert!(
        matches!(&columns[0], query::Column::Identifier(name) if name == "parity_scope_items.id")
    );
    assert!(
        matches!(&columns[1], query::Column::Identifier(name) if name == "parity_scope_items.tenant")
    );
    let models = query.select(columns).get_collection().await.unwrap();
    assert_eq!(models[0].get_attribute("offset_id"), Some(&11.into()));
    let base = q()
        .without_global_scopes()
        .order_by_column("id", "asc")
        .on_clone(|query| {
            query.r#where("id", ">=", 2);
            Ok(())
        })
        .on_clone(|query| {
            query.r#where("id", "<=", 3);
            Ok(())
        })
        .after_query(|models| Ok(Collection::new(models.into_iter().rev().collect())));
    let mut branch = base.clone_query().unwrap();
    branch.where_key_not(3);
    assert_eq!(ids(branch.get_collection().await.unwrap()), [2]);
    assert_eq!(
        ids(base.clone_query().unwrap().get_collection().await.unwrap()),
        [3, 2]
    );
    assert_eq!(ids(base.get_collection().await.unwrap()), [4, 3, 2, 1]);
    assert!(
        q().on_clone(|query| {
            query.where_key_not(1);
            Ok(())
        })
        .get_collection()
        .await
        .unwrap()
        .is_empty()
    );
    assert!(matches!(
        q().on_clone(|_| Err(DatabaseError::RecordNotFound))
            .clone_query(),
        Err(DatabaseError::RecordNotFound)
    ));
    let model = q().find_or_fail(1).await.unwrap();
    let values = q()
        .without_global_scopes()
        .order_by_column("id", "asc")
        .with_casts([(
            "visible",
            openrust::database::eloquent::casts::AttributeCast::Boolean,
        )])
        .after_pluck(|values| {
            assert_eq!(
                values,
                [true.into(), true.into(), false.into(), true.into()]
            );
            Ok(values.into_iter().skip(2).collect())
        })
        .pluck("parity_scope_items.visible")
        .await
        .unwrap();
    assert_eq!(values, [false.into(), true.into()]);
    assert_eq!(q().pluck("id").await.unwrap(), [1.into()]);
    let base = q().get_query().after_pluck(|values| {
        assert_eq!(values, [Value::Integer(1)]);
        Ok(vec![0.into(), 1.into()])
    });
    let values = q()
        .set_query(base)
        .unwrap()
        .with_casts([(
            "visible",
            openrust::database::eloquent::casts::AttributeCast::Boolean,
        )])
        .after_pluck(|mut values| {
            assert_eq!(values, [false.into(), true.into()]);
            values.reverse();
            Ok(values)
        })
        .pluck("parity_scope_items.visible")
        .await
        .unwrap();
    assert_eq!(values, [true.into(), false.into()]);

    let base = q().get_query().after_keyed_pluck(|mut values| {
        assert_eq!(values.get(1), Some(&Value::Integer(1)));
        values.put(1, 0.into());
        Ok(values)
    });
    let values = q()
        .set_query(base)
        .unwrap()
        .with_casts([(
            "visible",
            openrust::database::eloquent::casts::AttributeCast::Boolean,
        )])
        .after_keyed_pluck(|values| {
            assert_eq!(values.get(1), Some(&false.into()));
            Ok(values)
        })
        .pluck_keyed("visible", "tenant")
        .await
        .unwrap();
    assert_eq!(values.get(1), Some(&false.into()));

    let base = q()
        .get_query()
        .after_pluck(|_| Err(DatabaseError::RecordNotFound));
    assert!(matches!(
        q().set_query(base)
            .unwrap()
            .after_pluck(|_| panic!("查询层回调失败后不能执行模型层回调"))
            .pluck("id")
            .await,
        Err(DatabaseError::RecordNotFound)
    ));
    let projected = || {
        q().without_global_scopes()
            .select(["tenant", "id", "visible"])
            .order_by_column("id", "asc")
            .with_casts([(
                "visible",
                openrust::database::eloquent::casts::AttributeCast::Boolean,
            )])
    };
    assert_eq!(
        projected()
            .pluck("parity_scope_items.visible")
            .await
            .unwrap(),
        [true.into(), true.into(), false.into(), true.into()]
    );
    let projected_keys = projected().pluck_keyed("visible", "tenant").await.unwrap();
    assert_eq!(projected_keys.get(1), Some(&true.into()));
    assert_eq!(projected_keys.get(2), Some(&true.into()));
    let aliases = q()
        .select(["tenant", "id AS selected_id"])
        .pluck_keyed("selected_id", "tenant")
        .await
        .unwrap();
    assert_eq!(aliases.get(1), Some(&1.into()));
    assert_eq!(
        q().value("parity_scope_items.id AS computed_id")
            .await
            .unwrap(),
        Value::Integer(1)
    );
    let expression =
        || query::Expression::new("id + ? AS computed_id").with_bindings(vec![41.into()]);
    assert_eq!(
        q().sole_value(expression()).await.unwrap(),
        Value::Integer(42)
    );
    assert_eq!(
        q().value_or_fail(expression()).await.unwrap(),
        Value::Integer(42)
    );
    assert_eq!(
        q().select(["id AS computed_id"])
            .value("parity_scope_items.id AS computed_id")
            .await
            .unwrap(),
        Value::Integer(1)
    );
    assert!(matches!(
        q().without_global_scopes().sole_value(expression()).await,
        Err(DatabaseError::MultipleModelsFound { count: 2, .. })
    ));
    let with_scope_projection = || {
        let connection = db.clone();
        q().without_global_scopes()
            .with_global_scope(
                "computed_projection",
                move |builder: &mut Builder<'_, Item>| {
                    let replacement = Item::query_on(&connection)
                        .without_global_scopes()
                        .set_query(
                            connection
                                .table("parity_scope_items")
                                .select_raw("id + ? AS computed_id", vec![70.into()])
                                .r#where("id", "=", 1),
                        )
                        .unwrap();
                    let previous = std::mem::replace(builder, replacement);
                    assert!(previous.get_query().get_columns().is_empty());
                    Ok(())
                },
            )
            .unwrap()
    };
    assert_eq!(
        with_scope_projection().value(expression()).await.unwrap(),
        71.into()
    );
    assert_eq!(
        with_scope_projection()
            .sole_value(expression())
            .await
            .unwrap(),
        71.into()
    );
    assert_eq!(
        with_scope_projection()
            .value_or_fail(expression())
            .await
            .unwrap(),
        71.into()
    );
    let keyed = q()
        .without_global_scopes()
        .order_by_column("id", "asc")
        .with_casts([(
            "visible",
            openrust::database::eloquent::casts::AttributeCast::Boolean,
        )])
        .after_keyed_pluck(|mut values| {
            assert_eq!(values.get(1), Some(&true.into()));
            assert_eq!(values.get(2), Some(&true.into()));
            values.put(1, false.into());
            Ok(values)
        })
        .pluck_keyed("visible", "tenant")
        .await
        .unwrap();
    assert_eq!(keyed.all().len(), 2);
    assert_eq!(keyed.get(1), Some(&false.into()));
    assert_eq!(
        q().pluck_keyed("id", "id").await.unwrap().get(1),
        Some(&1.into())
    );
    assert!(q().first_where("id", "=", 2).await.unwrap().is_none());
    let grouped = |where_: query::Conditions| where_.r#where("id", "=", 1).or_where("id", "=", 2);
    assert_eq!(
        q().order_by_column("id", "desc")
            .first_where_nested(grouped)
            .await
            .unwrap()
            .unwrap()
            .get_key(),
        Some(&1.into())
    );
    let mut constrained = q().without_global_scopes();
    constrained.r#where("tenant", "=", 1);
    assert_eq!(
        constrained
            .order_by_column("id", "desc")
            .first_where_nested(grouped)
            .await
            .unwrap()
            .unwrap()
            .get_key(),
        Some(&1.into())
    );
    let unscoped = || q().without_global_scopes().order_by_column("id", "desc");
    assert_eq!(
        unscoped()
            .first_where("id", "<", 4)
            .await
            .unwrap()
            .unwrap()
            .get_key(),
        Some(&3.into())
    );
    let excluded = unscoped().find_many([1, 3]).await.unwrap();
    assert_eq!(
        ids(unscoped()
            .except(excluded.iter())
            .get_collection()
            .await
            .unwrap()),
        [4, 2]
    );
    assert_eq!(
        ids(unscoped()
            .except_model(&model)
            .get_collection()
            .await
            .unwrap()),
        [4, 3, 2]
    );
    assert_eq!(
        ids(unscoped().except([]).get_collection().await.unwrap()),
        [4, 3, 2, 1]
    );
    for sql in [
        "create table parity_time_items (id integer primary key, created_on integer, created_at integer, updated_on varchar(32), touched_on varchar(32), checked_on varchar(32), deleted_on varchar(32))",
        "insert into parity_time_items (id,created_on,created_at) values (1,10,30),(2,20,20),(3,30,10)",
    ] {
        db.statement(sql, &[]).await.unwrap();
    }
    let timed = || Timed::query_on(&db);
    let batch = timed();
    let row = query::Values::new()
        .set("id", 4_i64)
        .set("created_on", 40_i64)
        .set("updated_on", "incoming");
    batch
        .upsert_values(row.clone(), ["id"], ["updated_on"])
        .await
        .unwrap();
    batch
        .upsert_values(
            row.clone()
                .set("created_on", 50_i64)
                .set("updated_on", "copied"),
            ["id"],
            query::Values::new(),
        )
        .await
        .unwrap();
    assert_eq!(
        db.scalar("select count(*) from parity_time_items where id = 4 and created_on = 40 and updated_on = 'copied'", &[]).await.unwrap(),
        1.into()
    );
    batch
        .upsert_values(
            row,
            ["id"],
            query::Values::new().set("updated_on", "explicit"),
        )
        .await
        .unwrap();
    assert_eq!(
        db.scalar("select updated_on from parity_time_items where id = 4", &[])
            .await
            .unwrap(),
        "explicit".into()
    );
    db.statement("delete from parity_time_items where id = 4", &[])
        .await
        .unwrap();
    assert_eq!(q().touch(&[]).await.unwrap(), None);
    let mut default_touch = timed();
    default_touch.where_key(1);
    assert_eq!(default_touch.touch(&[]).await.unwrap(), Some(1));
    let mut explicit_touch = timed();
    explicit_touch.where_key(2);
    assert_eq!(
        explicit_touch
            .touch(&["touched_on", "checked_on"])
            .await
            .unwrap(),
        Some(1)
    );
    let changed_rows = db
        .scalar(
            "select count(*) from parity_time_items where (id = 1 and updated_on is not null and touched_on is null and checked_on is null) or (id = 2 and updated_on is null and touched_on = checked_on)",
            &[],
        )
        .await
        .unwrap();
    assert_eq!(changed_rows, 2.into());
    let mut missing = timed();
    missing.where_key(99);
    assert_eq!(missing.touch(&[]).await.unwrap(), Some(0));
    let mut update = timed();
    update.where_key(1);
    assert_eq!(
        update
            .update([("created_at".into(), 31.into())].into())
            .await
            .unwrap(),
        1
    );
    let mut increment = timed();
    increment.where_key(2);
    assert_eq!(
        increment
            .increment(
                "created_at",
                1,
                [("parity_time_items.created_at".into(), 99.into())].into(),
            )
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        db.table("parity_time_items")
            .r#where("id", "=", 2)
            .pluck_values("created_at")
            .await
            .unwrap(),
        [21.into()]
    );
    let mut decrement = timed();
    decrement.where_key(3);
    assert_eq!(
        decrement
            .decrement(
                "created_at",
                1,
                [("updated_on".into(), "explicit".into())].into()
            )
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        db.table("parity_time_items")
            .order_by_column("id", "asc")
            .pluck_values("updated_on")
            .await
            .unwrap(),
        ["normalized".into(), "normalized".into(), "explicit".into()]
    );
    let joined_update = || {
        timed()
            .set_query(
                db.table("parity_time_items as target")
                    .join_columns("parity_time_items as peer", "peer.id", "=", "target.id")
                    .r#where("target.id", "=", 2),
            )
            .unwrap()
    };
    assert_eq!(
        joined_update().model_keys().await.unwrap(),
        [Value::Integer(2)]
    );
    assert_eq!(
        joined_update()
            .select(["target.id"])
            .find_sole([1, 2, 3])
            .await
            .unwrap()
            .get_key(),
        Some(&Value::Integer(2))
    );
    assert_eq!(
        joined_update()
            .update(
                [
                    ("target.updated_on".into(), "qualified".into()),
                    ("updated_on".into(), "unqualified".into())
                ]
                .into()
            )
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        db.table("parity_time_items")
            .r#where("id", "=", 2)
            .pluck_values("updated_on")
            .await
            .unwrap(),
        ["qualified".into()]
    );
    assert_eq!(
        joined_update()
            .update([("target.touched_on".into(), "joined".into())].into())
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        db.table("parity_time_items")
            .r#where("id", "=", 2)
            .pluck_values("updated_on")
            .await
            .unwrap(),
        ["normalized".into()]
    );
    assert_eq!(
        ids(timed().latest(None).get_collection().await.unwrap()),
        [3, 2, 1]
    );
    assert_eq!(
        ids(timed()
            .oldest(Some("created_at".into()))
            .get_collection()
            .await
            .unwrap()),
        [3, 2, 1]
    );
    let joined = db
        .table("parity_time_items")
        .join_columns(
            "parity_time_items as related",
            "related.id",
            "=",
            "parity_time_items.id",
        )
        .select(["parity_time_items.id"]);
    assert_eq!(
        ids(timed()
            .set_query(joined)
            .unwrap()
            .oldest(None)
            .get_collection()
            .await
            .unwrap()),
        [1, 2, 3]
    );
    let expression =
        query::Expression::new("case when id = ? then 0 else id end").with_bindings(vec![3.into()]);
    assert_eq!(
        ids(timed()
            .oldest(Some(expression.into()))
            .get_collection()
            .await
            .unwrap()),
        [3, 1, 2]
    );
    assert_eq!(
        ids(TableKey::query_on(&db)
            .set_query(db.table("parity_time_items"))
            .unwrap()
            .latest(None)
            .get_collection()
            .await
            .unwrap()),
        [1, 2, 3]
    );
    db.table("parity_time_items")
        .r#where("id", "=", 2)
        .update(openrust::database::query::Record::from([(
            "updated_on".into(),
            "before deletion".into(),
        )]))
        .await
        .unwrap();
    assert_eq!(joined_update().delete().await.unwrap(), 1);
    assert_eq!(joined_update().delete().await.unwrap(), 0);
    assert_eq!(
        db.scalar(
            "select count(*) from parity_time_items where id = 2 and deleted_on is not null and updated_on = ?",
            &["normalized".into()],
        )
        .await
        .unwrap(),
        1.into()
    );
    assert_eq!(joined_update().only_trashed().restore().await.unwrap(), 1);
    assert_eq!(
        ids(timed()
            .order_by_column("id", "asc")
            .get_collection()
            .await
            .unwrap()),
        [1, 2, 3]
    );
    db.statement(
        "create table parity_custom_keys (table_key varchar(64) primary key, label varchar(64))",
        &[],
    )
    .await
    .unwrap();
    let mut prototype = TableKey::new_instance_on(&db, Default::default()).unwrap();
    prototype.set_table("parity_custom_keys");
    let query = prototype.new_query().unwrap();
    let rows = query
        .fill_for_insert(vec![Default::default()])
        .await
        .unwrap();
    assert_eq!(rows[0]["table_key"], "parity_custom_keys".into());
    assert!(query.fill_and_insert(rows).await.unwrap());
    prototype
        .new_query()
        .unwrap()
        .upsert(
            vec![[("label".into(), "upserted".into())].into()],
            &["table_key"],
            Some(&["label"]),
        )
        .await
        .unwrap();
    assert_eq!(
        db.table("parity_custom_keys")
            .pluck_values("table_key")
            .await
            .unwrap(),
        ["parity_custom_keys".into()]
    );
    assert_eq!(
        db.table("parity_custom_keys")
            .pluck_values("label")
            .await
            .unwrap(),
        ["upserted".into()]
    );
    assert_eq!(
        ids(q()
            .order_by_column("id", "asc")
            .find_many([1, 2, 3])
            .await
            .unwrap()),
        [1]
    );
    assert!(q().find_many_values(&[]).await.unwrap().is_empty());
    assert!(matches!(
        q().find_many_or_fail([1, 2]).await,
        Err(DatabaseError::ModelNotFound("parity_scope_items"))
    ));
    let projected = q()
        .select(["tenant"])
        .find_many_or_fail([1, 1])
        .await
        .unwrap();
    assert_eq!(projected.len(), 1);
    assert_eq!(projected[0].get_key(), None);
    db.statement("insert into parity_scope_items values (0,1,1,null)", &[])
        .await
        .unwrap();
    for empty_key in [Value::Bool(false), Value::Null] {
        let models = q()
            .find_many_values_or_fail(&[1.into(), empty_key, "".into()])
            .await
            .unwrap();
        assert_eq!(models.len(), 2);
    }
    assert!(matches!(
        q().find_many_values_or_fail(&[false.into(), 0.into()])
            .await,
        Err(DatabaseError::ModelNotFound("parity_scope_items"))
    ));
    db.statement("delete from parity_scope_items where id = 0", &[])
        .await
        .unwrap();
    assert_eq!(q().find_sole(1).await.unwrap().get_key(), Some(&1.into()));
    assert_eq!(
        q().select(["tenant"])
            .find_sole([1, 1, 2])
            .await
            .unwrap()
            .get_key(),
        None
    );
    assert!(matches!(
        q().find_sole(Vec::<i64>::new()).await,
        Err(DatabaseError::ModelNotFound("parity_scope_items"))
    ));
    assert!(matches!(
        q().without_global_scope("tenant").find_sole([1, 2]).await,
        Err(DatabaseError::MultipleModelsFound { count: 2, .. })
    ));
    assert!(matches!(
        q().find_sole(2).await,
        Err(DatabaseError::ModelNotFound("parity_scope_items"))
    ));
    assert!(matches!(
        q().without_global_scope("visible")
            .set_query(
                db.table("parity_scope_items")
                    .join_columns(
                        "parity_scope_children",
                        "parity_scope_items.id",
                        "=",
                        "parity_scope_children.parent_id",
                    )
                    .select(["parity_scope_items.id"])
            )
            .unwrap()
            .find_sole(1)
            .await,
        Err(DatabaseError::MultipleModelsFound { count: 2, .. })
    ));
    assert_eq!(q().get_models().await.unwrap().len(), 4);
    let scoped = q().apply_scopes().unwrap().get_models().await.unwrap();
    assert_eq!(scoped.len(), 1);
    assert_eq!(scoped[0].get_key(), Some(&1.into()));
    let raw = q()
        .r#where("id", "=", 99)
        .hydrate_from_sql(
            "select id, visible, tenant, deleted_at from parity_scope_items where id >= :first_id order by id",
            Bindings::Named(&[("first_id", 2.into())]),
        )
        .await
        .unwrap();
    assert!(
        raw.iter()
            .all(|model| model.state().exists() && !model.is_dirty().unwrap())
    );
    assert_eq!(ids(raw), [2, 3, 4]);
    assert!(
        q().hydrate_from_sql(
            "select id from parity_scope_items where id = ?",
            &[99.into()]
        )
        .await
        .unwrap()
        .is_empty()
    );
    assert!(
        q().hydrate_from_sql("select missing_column from parity_scope_items", &[])
            .await
            .is_err()
    );
    let mut matching = q().order_by_column("id", "asc");
    matching.r#where("id", "=", 99).or_where("id", ">=", 1);
    assert_eq!(
        matching
            .to_base()
            .unwrap()
            .pluck_values("id")
            .await
            .unwrap(),
        [1.into()]
    );
    assert_eq!(
        model
            .new_query_without_scope("tenant")
            .unwrap()
            .to_base()
            .unwrap()
            .order_by_column("id", "asc")
            .pluck_values("id")
            .await
            .unwrap(),
        [1.into(), 2.into()]
    );
    assert_eq!(
        ids(model.new_query().unwrap().get_collection().await.unwrap()),
        [1]
    );
    assert_eq!(
        ids(model
            .new_query_without_relationships()
            .unwrap()
            .get_collection()
            .await
            .unwrap()),
        [1]
    );
    assert_eq!(
        ids(model
            .new_query_without_scope("tenant")
            .unwrap()
            .order_by_column("id", "asc")
            .get_collection()
            .await
            .unwrap()),
        [1, 2]
    );
    for query in [
        model.new_query_without_scopes().unwrap(),
        model.new_model_query().unwrap(),
    ] {
        assert_eq!(
            ids(query
                .order_by_column("id", "asc")
                .get_collection()
                .await
                .unwrap()),
            [1, 2, 3, 4]
        );
    }
    {
        use openrust::support::{Date as DateValue, DateTimezone, facades::Date};
        let now = DateValue::from_utc("2026-11-23T00:00:00Z".parse().unwrap(), DateTimezone::UTC);
        Date::with_test_now(Some(now), async {
            let mut scoped = q();
            scoped.or_where_today(["deleted_at"]).unwrap();
            assert!(ids(scoped.get_collection().await.unwrap()).is_empty());
            let mut unscoped = q().without_global_scopes();
            unscoped
                .where_today(["deleted_at"])
                .unwrap()
                .where_now_or_past(["deleted_at"])
                .unwrap();
            assert_eq!(ids(unscoped.get_collection().await.unwrap()), [4]);
        })
        .await
        .unwrap();
    }
    run("default", q(), &reference).await;
    run(
        "override",
        q().with_global_scope("visible", |q: &mut Builder<'_, Item>| {
            q.r#where("visible", "=", 0);
            Ok(())
        })
        .unwrap(),
        &reference,
    )
    .await;
    run(
        "except_tenant",
        q().without_global_scopes_except(&["tenant"]),
        &reference,
    )
    .await;
    run(
        "except_empty",
        q().without_global_scopes_except(&[]),
        &reference,
    )
    .await;
    run(
        "except_all",
        q().without_global_scopes_except(&[
            "visible",
            "tenant",
            std::any::type_name::<SoftDeletingScope>(),
        ]),
        &reference,
    )
    .await;
    run(
        "remove_repeat",
        q().without_global_scope("visible")
            .without_global_scope("visible")
            .without_global_scope("missing"),
        &reference,
    )
    .await;
    run(
        "remove_reregister",
        q().without_global_scope("visible")
            .with_global_scope("visible", |q: &mut Builder<'_, Item>| {
                q.r#where("visible", "=", 0);
                Ok(())
            })
            .unwrap(),
        &reference,
    )
    .await;
    run(
        "clear_add",
        q().without_global_scopes()
            .with_global_scope("single", |q: &mut Builder<'_, Item>| {
                q.r#where("id", "=", 2);
                Ok(())
            })
            .unwrap(),
        &reference,
    )
    .await;
    let mut query = q();
    query.r#where("id", "=", 2).or_where("id", "=", 1);
    run("or_safe", query, &reference).await;
    run(
        "scope_or_safe",
        q().with_global_scope("visible", |q: &mut Builder<'_, Item>| {
            q.r#where("id", "=", 1).or_where("id", "=", 2);
            Ok(())
        })
        .unwrap(),
        &reference,
    )
    .await;
    run("with_trashed", q().with_trashed(), &reference).await;
    run("without_trashed", q().without_trashed(), &reference).await;
    run("only_trashed", q().only_trashed(), &reference).await;
    run(
        "only_except_empty",
        q().only_trashed().without_global_scopes_except(&[]),
        &reference,
    )
    .await;
    let mut query = q();
    query.r#where("id", "=", 999);
    run(
        "replace_query",
        query
            .set_query(db.table("parity_scope_items").r#where("id", "=", 1))
            .unwrap(),
        &reference,
    )
    .await;
    let base = q()
        .get_query()
        .order_by_column("id", "asc")
        .pluck_values("id")
        .await
        .unwrap();
    assert_eq!(
        json!(
            base.iter()
                .map(|v| match v {
                    Value::Integer(v) => *v,
                    _ => panic!(),
                })
                .collect::<Vec<_>>()
        ),
        reference["base_unscoped"]
    );
    let mut query = q();
    query.r#where("id", "=", 2);
    assert_eq!(
        query.get_query().pluck_values("id").await.unwrap(),
        vec![2.into()]
    );
    let got = q()
        .apply_scopes()
        .unwrap()
        .get_query()
        .order_by_column("id", "asc")
        .pluck_values("id")
        .await
        .unwrap();
    assert_eq!(got, vec![1.into()]);
    let got = q()
        .apply_scopes()
        .unwrap()
        .apply_scopes()
        .unwrap()
        .get_query()
        .order_by_column("id", "asc")
        .pluck_values("id")
        .await
        .unwrap();
    assert_eq!(got, vec![1.into()]);
    let eager =
        EagerLoads::default().with("children", HasMany::<Item, Child>::new("id", "parent_id"));
    let query = q().set_eager_loads(eager);
    assert_eq!(
        json!(query.get_eager_loads().names().collect::<Vec<_>>()),
        reference["eager_names"]
    );
    let saved = query.get_eager_loads().clone();
    let with_scope_hydration = || {
        let (connection, eager) = (db.clone(), saved.clone());
        q().without_global_scopes()
            .with_global_scope(
                "hydrate_children",
                move |builder: &mut Builder<'_, Item>| {
                    *builder = Item::query_on(&connection)
                        .without_global_scopes()
                        .set_query(connection.table("parity_scope_items").r#where("id", "=", 1))
                        .unwrap()
                        .set_eager_loads(eager.clone())
                        .with_casts([(
                            "visible",
                            openrust::database::eloquent::casts::AttributeCast::Boolean,
                        )]);
                    Ok(())
                },
            )
            .unwrap()
    };
    let model = with_scope_hydration().first_or_fail().await.unwrap();
    assert!(model.relation_loaded("children"));
    assert_eq!(
        model.get_attribute_value("visible").unwrap(),
        Some(true.into())
    );
    let page = with_scope_hydration().paginate(2).await.unwrap();
    assert_eq!(page.total(), 1);
    assert!(page.items()[0].relation_loaded("children"));
    assert_eq!(
        page.items()[0].get_attribute_value("visible").unwrap(),
        Some(true.into())
    );
    let mut cursor = with_scope_hydration()
        .after_query(|models| {
            assert_eq!(models[0].get_attribute_value("visible")?, Some(true.into()));
            Ok(models)
        })
        .cursor();
    let model = cursor.try_next().await.unwrap().unwrap();
    assert!(!model.relation_loaded("children"));
    assert!(cursor.try_next().await.unwrap().is_none());
    assert_eq!(
        with_scope_hydration().pluck("visible").await.unwrap(),
        [true.into()]
    );
    let with_scope_callbacks = || {
        let connection = db.clone();
        q().with_global_scope("pluck_callbacks", move |builder: &mut Builder<'_, Item>| {
            *builder = Item::query_on(&connection)
                .without_global_scopes()
                .set_query(connection.table("parity_scope_items").r#where("id", "=", 1))
                .unwrap()
                .with_casts([(
                    "visible",
                    openrust::database::eloquent::casts::AttributeCast::Boolean,
                )])
                .after_pluck(|mut values| {
                    assert_eq!(values, [true.into()]);
                    values.push(false.into());
                    Ok(values)
                })
                .after_pluck(|values| {
                    assert_eq!(values, [true.into(), false.into()]);
                    Ok(vec![false.into()])
                })
                .after_keyed_pluck(|mut values| {
                    assert_eq!(values.get(1), Some(&true.into()));
                    values.put(1, false.into());
                    Ok(values)
                });
            Ok(())
        })
        .unwrap()
    };
    assert_eq!(
        with_scope_callbacks().pluck("visible").await.unwrap(),
        [false.into()]
    );
    let keyed = with_scope_callbacks()
        .pluck_keyed("visible", "tenant")
        .await
        .unwrap();
    assert_eq!(keyed.get(1), Some(&false.into()));
    let observed = q()
        .set_eager_loads(saved.clone())
        .after_query(|models| {
            assert!(models[0].relation_loaded("children"));
            Ok(Collection::new(Vec::new()))
        })
        .after_query(|models| {
            assert!(models.is_empty());
            Ok(models)
        })
        .get_collection()
        .await
        .unwrap();
    assert!(observed.is_empty());
    let with_scope_collection_callback = || {
        let connection = db.clone();
        let eager = saved.clone();
        q().with_global_scope(
            "filter_collection",
            move |builder: &mut Builder<'_, Item>| {
                *builder = Item::query_on(&connection)
                    .without_global_scopes()
                    .set_query(connection.table("parity_scope_items").r#where("id", "=", 1))
                    .unwrap()
                    .set_eager_loads(eager.clone())
                    .after_query(|models| {
                        assert_eq!(models.len(), 1);
                        assert!(models[0].relation_loaded("children"));
                        Ok(Collection::new(Vec::new()))
                    });
                Ok(())
            },
        )
        .unwrap()
    };
    assert!(
        with_scope_collection_callback()
            .get_collection()
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        with_scope_collection_callback()
            .first()
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        with_scope_collection_callback().value("id").await.unwrap(),
        Value::Null
    );
    let mut scoped_transaction = db.begin_transaction().await.unwrap();
    assert!(
        with_scope_collection_callback()
            .get_in_transaction(&mut scoped_transaction)
            .await
            .unwrap()
            .is_empty()
    );
    scoped_transaction.roll_back(None).await.unwrap();
    let aliased_pages = || {
        let connection = db.clone();
        q().without_global_scopes()
            .with_global_scope("aliased_source", move |builder: &mut Builder<'_, Item>| {
                *builder = Item::query_on(&connection)
                    .without_global_scopes()
                    .set_query(connection.table("parity_scope_items AS scoped_items"))
                    .unwrap();
                Ok(())
            })
            .unwrap()
    };
    let page = aliased_pages().paginate(2).await.unwrap();
    assert_eq!(page.total(), 4);
    assert_eq!(page.items()[0].get_key(), Some(&1.into()));
    let page = aliased_pages().simple_paginate(2).await.unwrap();
    assert_eq!(page.items()[1].get_key(), Some(&2.into()));
    assert!(page.has_more_pages());
    let page = aliased_pages().cursor_paginate(2).await.unwrap();
    assert_eq!(
        page.next_cursor_value()
            .unwrap()
            .parameter("scoped_items.id")
            .unwrap(),
        2.into()
    );
    let next = aliased_pages()
        .cursor_paginate(2)
        .cursor(page.next_cursor().unwrap())
        .await
        .unwrap();
    assert_eq!(ids(next.into_items()), [3, 4]);
    let batched = aliased_pages().lazy(2).try_collect().await.unwrap();
    assert_eq!(ids(Collection::new(batched)), [1, 2, 3, 4]);
    let descending = aliased_pages()
        .lazy_by_id_desc(2, None, None)
        .try_collect()
        .await
        .unwrap();
    assert_eq!(ids(Collection::new(descending)), [4, 3, 2, 1]);
    let mut visited = Vec::new();
    assert!(
        aliased_pages()
            .each_by_id(
                |model, index| {
                    visited.push((index, model.get_key().unwrap().clone()));
                    std::future::ready(Ok(true))
                },
                2,
                Some("scoped_items.id"),
                Some("id"),
            )
            .await
            .unwrap()
    );
    assert_eq!(
        visited,
        [(0, 1.into()), (1, 2.into()), (2, 3.into()), (3, 4.into())]
    );
    let scoped_pages = || {
        let connection = db.clone();
        q().without_global_scopes()
            .with_global_scope("page_callback", move |builder: &mut Builder<'_, Item>| {
                *builder = Item::query_on(&connection)
                    .without_global_scopes()
                    .order_by_column("id", "asc")
                    .after_query(|models| {
                        let skip = usize::from(
                            models.len() == 3
                                || (models.len() == 1 && models[0].get_key() == Some(&1.into())),
                        );
                        Ok(Collection::new(
                            models.into_iter().skip(skip).rev().collect(),
                        ))
                    });
                Ok(())
            })
            .unwrap()
    };
    let page = scoped_pages().paginate(2).await.unwrap();
    assert_eq!(page.total(), 4);
    assert_eq!(page.items()[0].get_key(), Some(&2.into()));
    let page = scoped_pages().simple_paginate(2).await.unwrap();
    assert_eq!(page.items()[0].get_key(), Some(&3.into()));
    assert!(!page.has_more_pages());
    let page = scoped_pages().cursor_paginate(1).await.unwrap();
    assert_eq!(page.items()[0].get_key(), Some(&2.into()));
    assert_eq!(
        page.next_cursor_value().unwrap().parameter("id").unwrap(),
        2.into()
    );
    let streamed = scoped_pages().cursor().try_collect().await.unwrap();
    assert_eq!(ids(Collection::new(streamed)), [2, 3, 4]);
    let batched = scoped_pages().lazy(2).try_collect().await.unwrap();
    assert_eq!(ids(Collection::new(batched)), [2, 1, 4, 3]);
    let shortened_pages = || {
        q().without_global_scopes()
            .after_query(|models| Ok(Collection::new(models.into_iter().take(1).collect())))
    };
    let mut short_chunks = Vec::new();
    assert!(
        shortened_pages()
            .chunk_with(2, |models, page| {
                short_chunks.push((page, ids(models)));
                std::future::ready(Ok(true))
            })
            .await
            .unwrap()
    );
    assert_eq!(short_chunks, [(1, vec![1])]);
    let streamed = shortened_pages().lazy(2).try_collect().await.unwrap();
    assert_eq!(ids(Collection::new(streamed)), [1]);
    let mapped = shortened_pages()
        .chunk_map(
            |model| std::future::ready(Ok(model.get_key().unwrap().clone())),
            2,
        )
        .await
        .unwrap();
    assert_eq!(
        mapped
            .into_iter()
            .map(|(_, value)| value)
            .collect::<Vec<_>>(),
        [1.into()]
    );
    let by_id = || q().without_global_scopes();
    let mut id_chunks = Vec::new();
    assert!(
        !by_id()
            .after_query(|models| Ok(Collection::new(models.into_iter().rev().collect())))
            .chunk_by_id_with(
                2,
                |models, _| {
                    id_chunks.push(ids(models));
                    std::future::ready(Ok(id_chunks.len() < 4))
                },
                None,
                None,
            )
            .await
            .unwrap()
    );
    assert_eq!(id_chunks, [vec![2, 1], vec![3, 2], vec![4, 3], vec![4]]);
    let filtered = by_id()
        .after_query(|models| Ok(Collection::new(models.into_iter().skip(1).collect())))
        .lazy_by_id_column(2, None, None)
        .try_collect::<Vec<_>>()
        .await
        .unwrap();
    assert_eq!(ids(Collection::new(filtered)), [2]);
    let mutated_key = || {
        by_id().after_query(|models| {
            Ok(Collection::new(
                models
                    .into_iter()
                    .map(|mut model| {
                        model.set_attribute("id", Value::Null);
                        model
                    })
                    .collect(),
            ))
        })
    };
    let models = mutated_key()
        .lazy_by_id_column(2, None, None)
        .try_collect::<Vec<_>>()
        .await
        .unwrap();
    assert!(
        models
            .iter()
            .all(|model| model.get_key() == Some(&Value::Null))
    );
    assert_eq!(
        models
            .iter()
            .map(|model| model.get_raw_original("id").cloned().unwrap())
            .collect::<Vec<_>>(),
        [1.into(), 2.into(), 3.into(), 4.into()]
    );
    let missing_key = || {
        by_id().after_query(|models| {
            let mut models = models.into_iter().collect::<Vec<_>>();
            if let Some(last) = models.last_mut() {
                *last = Item::new_instance(Default::default())?;
            }
            Ok(Collection::new(models))
        })
    };
    assert!(
        !missing_key()
            .chunk_by_id_with(2, |_, _| std::future::ready(Ok(false)), None, None)
            .await
            .unwrap()
    );
    assert!(matches!(
        missing_key()
            .chunk_by_id_with(2, |_, _| std::future::ready(Ok(true)), None, None)
            .await,
        Err(DatabaseError::InvalidQuery(
            "chunkById key is missing from the result"
        ))
    ));
    let mut chunks = Vec::new();
    assert!(
        !scoped_pages()
            .chunk_with(2, |models, page| {
                chunks.push((page, ids(models)));
                std::future::ready(Ok(false))
            })
            .await
            .unwrap()
    );
    assert_eq!(chunks, [(1, vec![2, 1])]);
    let mut visits = Vec::new();
    assert!(
        scoped_pages()
            .each(
                |model, key| {
                    visits.push((key, model.get_key().unwrap().clone()));
                    std::future::ready(Ok(true))
                },
                2,
            )
            .await
            .unwrap()
    );
    assert_eq!(
        visits,
        [
            (0_i64.into(), 2.into()),
            (1_i64.into(), 1.into()),
            (0_i64.into(), 4.into()),
            (1_i64.into(), 3.into()),
        ]
    );
    let mapped = scoped_pages()
        .chunk_map(
            |model| std::future::ready(Ok(model.get_key().unwrap().clone())),
            2,
        )
        .await
        .unwrap();
    assert_eq!(
        mapped
            .into_iter()
            .map(|(_, value)| value)
            .collect::<Vec<_>>(),
        [2.into(), 1.into(), 4.into(), 3.into()]
    );
    let expanded_batches = || {
        by_id()
            .order_by_column("id", "asc")
            .limit(6)
            .after_query(|models| {
                let mut models = models.into_iter().collect::<Vec<_>>();
                if let Some(key) = models.first().and_then(|model| model.get_key()).cloned() {
                    let mut extra = Item::new_instance(Default::default())?;
                    extra.set_attribute("id", key);
                    models.insert(0, extra);
                }
                Ok(Collection::new(models))
            })
    };
    let lazy = expanded_batches()
        .lazy(2)
        .try_collect::<Vec<_>>()
        .await
        .unwrap();
    assert_eq!(ids(Collection::new(lazy)), [1, 1, 2, 3, 3, 4]);
    let mapped = expanded_batches()
        .chunk_map(
            |model| std::future::ready(Ok(model.get_key().unwrap().clone())),
            2,
        )
        .await
        .unwrap();
    assert_eq!(
        mapped
            .into_iter()
            .map(|(_, value)| value)
            .collect::<Vec<_>>(),
        [1.into(), 1.into(), 2.into()]
    );
    let parent = by_id().find_or_fail(1).await.unwrap();
    let related = HasMany::<Item, Child>::new("id", "parent_id").constrain(|query| {
        query
            .without_global_scopes()
            .order_by_column("id", "asc")
            .limit(4)
            .after_query(|models| {
                let mut models = models.into_iter().collect::<Vec<_>>();
                if let Some(key) = models.first().and_then(|model| model.get_key()).cloned() {
                    let mut extra = Child::new_instance(Default::default())?;
                    extra.set_attribute("id", key);
                    models.insert(0, extra);
                }
                Ok(Collection::new(models))
            })
    });
    let lazy = related
        .lazy(&parent, 1)
        .try_collect::<Vec<_>>()
        .await
        .unwrap();
    assert_eq!(
        lazy.iter()
            .map(|model| model.get_key().cloned().unwrap())
            .collect::<Vec<_>>(),
        [10.into(), 10.into(), 11.into(), 11.into()]
    );
    let mapped = related
        .chunk_map(
            &parent,
            |model| std::future::ready(Ok(model.get_key().cloned().unwrap())),
            1,
        )
        .await
        .unwrap();
    assert_eq!(
        mapped
            .into_iter()
            .map(|(_, value)| value)
            .collect::<Vec<_>>(),
        [10.into(), 10.into()]
    );
    let page = q()
        .without_global_scopes()
        .order_by_column("id", "asc")
        .after_query(|models| Ok(Collection::new(models.into_iter().skip(1).collect())))
        .paginate(2)
        .await
        .unwrap();
    assert_eq!(page.total(), 4);
    assert_eq!(page.items().len(), 1);
    assert_eq!(page.items()[0].get_key(), Some(&2.into()));
    let mut empty = q();
    empty.where_key(99);
    let page = empty
        .after_query(|_| panic!("无记录时不执行分页查询回调"))
        .paginate(2)
        .await
        .unwrap();
    assert_eq!(page.total(), 0);
    let page = q()
        .without_global_scopes()
        .order_by_column("id", "asc")
        .after_query(|models| {
            assert_eq!(models.len(), 3);
            Ok(Collection::new(models.into_iter().skip(1).collect()))
        })
        .simple_paginate(2)
        .await
        .unwrap();
    assert_eq!(page.items().len(), 2);
    assert_eq!(page.items()[1].get_key(), Some(&3.into()));
    assert!(!page.has_more_pages());
    let cursor_query = || {
        q().without_global_scopes()
            .order_by_column("id", "asc")
            .after_query(|models| {
                if models[0].get_key() == Some(&1.into()) {
                    return Ok(Collection::new(models.into_iter().rev().collect()));
                }
                Ok(models)
            })
    };
    let page = cursor_query().cursor_paginate(1).await.unwrap();
    let cursor = page.next_cursor_value().unwrap();
    assert_eq!(page.items()[0].get_key(), Some(&2.into()));
    assert_eq!(cursor.parameter("id").unwrap(), 2.into());
    let next = cursor_query()
        .cursor_paginate_with(openrust::pagination::CursorOptions {
            per_page: Some(1),
            cursor: Some(cursor),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(next.items()[0].get_key(), Some(&3.into()));
    let filtered: Vec<_> = q()
        .without_global_scopes()
        .order_by_column("id", "asc")
        .after_query(|models| {
            Ok(Collection::new(
                models
                    .into_iter()
                    .filter(|model| model.get_key() != Some(&2.into()))
                    .collect(),
            ))
        })
        .cursor()
        .try_collect()
        .await
        .unwrap();
    assert_eq!(ids(Collection::new(filtered)), [1, 3, 4]);
    let batches: Vec<_> = q()
        .without_global_scopes()
        .order_by_column("id", "asc")
        .after_query(|models| Ok(Collection::new(models.into_iter().rev().collect())))
        .lazy(2)
        .try_collect()
        .await
        .unwrap();
    assert_eq!(ids(Collection::new(batches)), [2, 1, 4, 3]);
    let mut transaction = db.begin_transaction().await.unwrap();
    let in_transaction = q()
        .after_query(|models| {
            assert_eq!(models[0].get_key(), Some(&1.into()));
            Ok(Collection::new(Vec::new()))
        })
        .get_in_transaction(&mut transaction)
        .await
        .unwrap();
    assert!(in_transaction.is_empty());
    transaction.roll_back(None).await.unwrap();
    let raw = q().after_query(|_| Err(DatabaseError::RecordNotFound));
    assert!(matches!(
        raw.apply_after_query_callbacks(Collection::new(Vec::new())),
        Err(DatabaseError::RecordNotFound)
    ));
    assert_eq!(raw.get_models().await.unwrap().len(), 4);
    assert!(matches!(
        q().after_query(|_| Err(DatabaseError::RecordNotFound))
            .first()
            .await,
        Err(DatabaseError::RecordNotFound)
    ));
    let model = query.first_or_fail().await.unwrap();
    assert_eq!(
        model
            .get_relation::<RelatedCollection<Child>>("children")
            .unwrap()
            .iter()
            .map(|c| {
                match c.get_key().unwrap() {
                    Value::Integer(v) => *v,
                    other => panic!("主键类型错误：{other:?}"),
                }
            })
            .collect::<Vec<_>>(),
        vec![10]
    );
    let query = q().set_eager_loads(saved).without_eager_loads();
    assert_eq!(
        json!(query.get_eager_loads().names().collect::<Vec<_>>()),
        reference["eager_reset"]
    );
    assert!(
        !query
            .first_or_fail()
            .await
            .unwrap()
            .relation_loaded("children")
    );
    assert_eq!(
        json!(ids(Child::query_on(&db)
            .order_by_column("id", "asc")
            .get_collection()
            .await
            .unwrap())),
        reference["model_isolation"]
    );
    // 查询工厂通过公开模型入口生效，且不会泄漏到另一模型类型。
    assert_eq!(
        ids(Custom::query_on(&db).get_collection().await.unwrap()),
        vec![2]
    );
    assert!(q().has_named_scope("candidate"));
    assert!(!q().has_named_scope("visible"));
    assert!(!Custom::has_named_scope("candidate"));
    let local = || {
        let mut query = q().without_global_scopes();
        query.r#where("visible", "=", 1);
        query
    };
    assert_eq!(
        ids(local()
            .scopes(&[("candidate", &[])])
            .unwrap()
            .get_collection()
            .await
            .unwrap()),
        [2]
    );
    let result = local()
        .scopes(&[("candidate", &[]), ("tenant_is", &[2.into()])])
        .unwrap()
        .get_collection()
        .await
        .unwrap();
    assert_eq!(ids(result), [2]);
    let mut alternative = q().without_global_scopes();
    alternative.r#where("id", "=", 2);
    assert_eq!(
        ids(alternative
            .scopes(&[("alternative", &[])])
            .unwrap()
            .order_by_column("id", "asc")
            .get_collection()
            .await
            .unwrap()),
        [2, 3]
    );
    let explicit_query = db
        .table("parity_scope_items")
        .r#where("id", "=", 99)
        .set_bindings(vec![2.into()], Some("where"))
        .unwrap();
    assert_eq!(
        ids(q()
            .without_global_scopes()
            .set_query(explicit_query)
            .unwrap()
            .scopes(&[("alternative", &[])])
            .unwrap()
            .order_by_column("id", "asc")
            .get_collection()
            .await
            .unwrap()),
        [2, 3]
    );
    let mut prior_or = q().without_global_scopes();
    prior_or.r#where("id", "=", 1).or_where("id", "=", 2);
    assert_eq!(
        ids(prior_or
            .scopes(&[("tenant_is", &[2.into()])])
            .unwrap()
            .get_collection()
            .await
            .unwrap()),
        [2]
    );
    assert!(matches!(
        local().scopes(&[("tenant_is", &[])]),
        Err(DatabaseError::InvalidQuery("需要一个租户参数"))
    ));
    assert!(matches!(
        local().scopes(&[("absent", &[])]),
        Err(DatabaseError::InvalidQuery("未注册的模型局部作用域"))
    ));
    let extends = Arc::new(AtomicUsize::new(0));
    let applies = Arc::new(AtomicUsize::new(0));
    let query = q()
        .with_global_scope("extended", Extended(extends.clone(), applies.clone()))
        .unwrap();
    assert_eq!(extends.load(Ordering::SeqCst), 1);
    assert_eq!(applies.load(Ordering::SeqCst), 0);
    assert_eq!(ids(query.get_collection().await.unwrap()), vec![1]);
    assert_eq!(applies.load(Ordering::SeqCst), 1);
    let error = q()
        .with_global_scope("failed", |_: &mut Builder<'_, Item>| {
            Err(DatabaseError::InvalidQuery("作用域失败"))
        })
        .unwrap()
        .get_collection()
        .await;
    assert!(matches!(
        error,
        Err(DatabaseError::InvalidQuery("作用域失败"))
    ));
    assert_eq!(ids(q().get_collection().await.unwrap()), vec![1]);
    // 同时运行两个查询，各自的作用域注册表与移除记录保持隔离。
    let (a, b) = tokio::join!(
        q().without_global_scopes().get_collection(),
        q().get_collection()
    );
    assert_eq!(ids(a.unwrap()).len(), 4);
    assert_eq!(ids(b.unwrap()), vec![1]);
    db.statement("drop table parity_scope_children", &[])
        .await
        .unwrap();
    db.statement("drop table parity_scope_items", &[])
        .await
        .unwrap();
}
