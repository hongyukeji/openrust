use openrust::{
    contracts::events::Event,
    foundation::configuration::Routing,
    http::{HttpError, HttpFuture, Request, Response},
    support::facades::{Db, Event as Events, Route},
    testing::TestApp,
};
use openrust_telescope::{
    EntryType, Telescope, TelescopeServiceProvider,
    storage::{DatabaseEntriesRepository, EntryQueryOptions},
    watchers::{EventWatcher, GateWatcher, QueryWatcher, Watcher},
};
use serde_json::json;

#[path = "support/gate_caller.rs"]
mod gate_caller;
#[path = "support/query_caller.rs"]
mod query_caller;

struct Probe(&'static str);
impl Event for Probe {
    fn name(&self) -> &str {
        self.0
    }
    fn properties(&self) -> Option<serde_json::Value> {
        Some(json!({"actual":true}))
    }
}
fn routes() -> Result<(), openrust::routing::RoutingError> {
    Route::get("/watchers", handler)?;
    Route::get("/client-error", client_error_handler)?;
    Route::get("/gate-callers", gate_callers)?;
    Route::get("/gate-outer-callers", gate_outer_callers)?;
    Route::get("/query-callers", query_callers)?;
    Route::get("/query-alias-callers", query_alias_callers)?;
    Route::get("/compound-query-callers", compound_query_callers)?;
    Route::get("/direct-query-write-callers", direct_query_write_callers)?;
    Route::get(
        "/connection-diagnostic-callers",
        connection_diagnostic_callers,
    )?;
    Route::get("/scoped-callers", scoped_callers)?;
    Route::get("/transaction-callers", transaction_callers)?;
    Route::get("/page-callers", page_callers)?;
    Route::get("/model-value-callers", model_value_callers)?;
    Route::get("/model-write-callers", model_write_callers)?;
    Route::get("/factory-insert-callers", factory_insert_callers)?;
    Route::get("/factory-create-callers", factory_create_callers)?;
    Route::get("/factory-state-callers", factory_state_callers)?;
    Route::get("/factory-lazy-callers", factory_lazy_callers)?;
    Route::get("/relationship-callers", relationship_callers)?;
    Route::get(
        "/relationship-identity-callers",
        relationship_identity_callers,
    )?;
    Route::get("/chunk-callers", chunk_callers)?;
    Route::get("/relationship-write-callers", relationship_write_callers)?;
    Route::get("/reverse-touch-callers", reverse_touch_callers)?;
    Route::get("/relationship-load-callers", relationship_load_callers)?;
    Route::get(
        "/collection-navigation-callers",
        collection_navigation_callers,
    )?;
    Route::get("/morph-callers", morph_callers)?;
    Route::get("/morph-discovery-callers", morph_discovery_callers)?;
    Route::get("/pivot-callers", pivot_callers)?;
    Route::get("/schema-callers", schema_callers)?;
    Route::get("/pgsql-constraint-callers", pgsql_constraint_callers)?;
    Route::get("/pgsql-extension-caller", pgsql_extension_caller)?;
    Route::get("/mysql-schema-cleanup", mysql_schema_cleanup)?;
    for path in ["/json", "/plain", "/boundary", "/large", "/opaque"] {
        Route::get(path, response_handler)?;
    }
    Ok(())
}

struct RelatedWriteProbe(openrust::database::eloquent::ModelState);

impl RelatedWriteProbe {
    fn subject_relation() -> openrust::database::eloquent::relations::MorphTo<Self> {
        openrust::database::eloquent::relations::MorphTo::new("subject_type", "subject_id")
            .target::<PageProbe>("article", "id")
            .target::<PageProbe>("comment", "id")
    }
}

impl openrust::database::eloquent::Model for RelatedWriteProbe {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn named_relations() -> openrust::database::eloquent::NamedRelations<Self> {
        openrust::database::eloquent::NamedRelations::default()
            .morph_to("subject", Self::subject_relation)
    }

    fn metadata() -> &'static openrust::database::eloquent::ModelMetadata {
        use openrust::database::eloquent::ModelMetadata;
        static META: ModelMetadata = ModelMetadata::new("query_related_write_probe")
            .timestamps(None, None)
            .fillable(&["label", "owner_id", "subject_id", "subject_type"]);
        &META
    }

    fn from_state(state: openrust::database::eloquent::ModelState) -> Self {
        Self(state)
    }

    fn state(&self) -> &openrust::database::eloquent::ModelState {
        &self.0
    }

    fn state_mut(&mut self) -> &mut openrust::database::eloquent::ModelState {
        &mut self.0
    }
}

struct TouchOwnerProbe(openrust::database::eloquent::ModelState);

impl openrust::database::eloquent::Model for TouchOwnerProbe {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static openrust::database::eloquent::ModelMetadata {
        use openrust::database::eloquent::ModelMetadata;
        static META: ModelMetadata = ModelMetadata::new("query_touch_owner_probe")
            .timestamps(None, Some("updated_at"))
            .soft_deletes("deleted_at");
        &META
    }

    fn from_state(state: openrust::database::eloquent::ModelState) -> Self {
        Self(state)
    }

    fn state(&self) -> &openrust::database::eloquent::ModelState {
        &self.0
    }

    fn state_mut(&mut self) -> &mut openrust::database::eloquent::ModelState {
        &mut self.0
    }
}

struct PageProbe(openrust::database::eloquent::ModelState);

impl openrust::database::eloquent::Model for PageProbe {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn named_relations() -> openrust::database::eloquent::NamedRelations<Self> {
        use openrust::database::eloquent::{
            NamedRelations,
            relations::{BelongsTo, HasMany},
        };
        NamedRelations::default()
            .nested("children", || HasMany::<Self, Self>::new("id", "owner_id"))
            .nested("owner", || BelongsTo::<Self, Self>::new("owner_id", "id"))
    }

    fn metadata() -> &'static openrust::database::eloquent::ModelMetadata {
        use openrust::database::eloquent::ModelMetadata;
        static META: ModelMetadata = ModelMetadata::new("query_page_probe")
            .timestamps(None, None)
            .fillable(&["owner_id"]);
        &META
    }

    fn from_state(state: openrust::database::eloquent::ModelState) -> Self {
        Self(state)
    }

    fn state(&self) -> &openrust::database::eloquent::ModelState {
        &self.0
    }

    fn state_mut(&mut self) -> &mut openrust::database::eloquent::ModelState {
        &mut self.0
    }
}

fn page_callers(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::{
        database::eloquent::{
            Model as _,
            relations::{HasMany, HasOne},
        },
        pagination::{CursorOptions, PageOptions},
    };

    Box::pin(async {
        let connection = seed_relationship_source().await;
        let query = connection
            .table("query_page_probe")
            .order_by_column("id", "asc");
        let builder = line!() + 1;
        let direct_page = query.paginate_rows(2).await.unwrap();
        assert_eq!(direct_page.total(), 3);
        let query = PageProbe::query().unwrap().with_named(
            "children",
            HasMany::<PageProbe, PageProbe>::new("id", "owner_id"),
        );
        let options = CursorOptions::default();
        let model = line!() + 1;
        let model_page = query.cursor_paginate_with(options).await.unwrap();
        assert_eq!(model_page.items().len(), 3);
        let parent = &model_page.items()[0];
        assert!(parent.relation_loaded("children"));
        let relation = HasMany::<PageProbe, PageProbe>::new("id", "owner_id");
        let options = PageOptions {
            per_page: Some(1),
            ..PageOptions::default()
        };
        let related = line!() + 1;
        let related_page = relation.paginate_with(parent, options).await.unwrap();
        assert_eq!(related_page.total(), 2);
        assert_eq!(related_page.items().len(), 1);
        let relation = HasOne::<PageProbe, PageProbe>::new("id", "owner_id");
        let single = line!() + 1;
        let single_page = relation.simple_paginate(parent, 1).await.unwrap();
        assert_eq!(single_page.items().len(), 1);
        let fresh = line!() + 1;
        assert!(parent.fresh().await?.is_some());
        let preload = line!() + 1;
        let mut loaded = parent.fresh_with_paths(&["children"]).await?.unwrap();
        let refresh = line!() + 1;
        loaded.refresh().await?;
        assert!(loaded.relation_loaded("children"));
        let mut tx = Db::begin_transaction().await?;
        let locked = line!() + 1;
        loaded.refresh_for_update(&mut tx).await?;
        tx.commit().await?;
        let collection = openrust::database::eloquent::Collection::new(vec![loaded]);
        let bulk = line!() + 1;
        assert_eq!(collection.fresh().await?.len(), 1);
        let bulk_paths = line!() + 1;
        let reloaded = collection.fresh_with_paths(&["children"]).await?;
        assert!(reloaded[0].relation_loaded("children"));
        Response::json(
            http::StatusCode::OK,
            json!([
                [builder, 2],
                [model, 2],
                [related, 2],
                [single, 1],
                [fresh, 1],
                [preload, 2],
                [refresh, 2],
                [locked, 2],
                [bulk, 1],
                [bulk_paths, 2]
            ]),
        )
    })
}

async fn seed_relationship_source() -> openrust::database::Connection {
    let connection = Db::connection(None).unwrap();
    let table = format!("{}query_page_probe", connection.get_table_prefix());
    connection
        .statement(
            &format!("CREATE TABLE {table} (id BIGINT PRIMARY KEY, owner_id BIGINT)"),
            &[],
        )
        .await
        .unwrap();
    connection
        .statement(
            &format!("INSERT INTO {table} VALUES (1, 0), (2, 1), (3, 1)"),
            &[],
        )
        .await
        .unwrap();
    connection
}

#[openrust::model::model(table = "query_page_probe")]
struct DeclaredValueProbe {
    id: i64,
    owner_id: Option<i64>,
}

fn compound_query_callers(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::database::{
        DatabaseError, Value,
        query::{ExistsOr, Record},
    };

    Box::pin(async {
        let connection = seed_relationship_source().await;
        let table = || connection.table("query_page_probe");
        let by_id = |id: i64| table().r#where("id", "=", id);
        let unexpected =
            || async { Err::<u64, _>(DatabaseError::InvalidQuery("不应执行回调")) };
        let exists = line!() + 1;
        let pending = by_id(1).exists_or(unexpected);
        assert_eq!(pending.await?, ExistsOr::Satisfied);
        let absent = line!() + 1;
        let pending = by_id(99).doesnt_exist_or(unexpected);
        assert_eq!(pending.await?, ExistsOr::Satisfied);
        let missing = line!() + 1;
        let pending = by_id(99).exists_or(|| async {
            let callback_query = table();
            let callback = line!() + 1;
            let count = callback_query.count();
            Ok((count.await?, callback))
        });
        let ExistsOr::Callback((3, callback)) = pending.await? else {
            panic!("查找无记录时应执行回调中的查询");
        };
        let present = line!() + 1;
        let pending = by_id(1).doesnt_exist_or(|| async { Ok(31) });
        assert_eq!(pending.await?, ExistsOr::Callback(31));
        let id = |value: i64| Record::from([("id".into(), Value::from(value))]);
        let owner = |value: i64| Record::from([("owner_id".into(), Value::from(value))]);
        let update = line!() + 1;
        let pending = table().update_or_insert_with(id(2), |exists| {
            assert!(exists);
            owner(7)
        });
        assert!(pending.await?);
        let insert = line!() + 1;
        let pending = table().update_or_insert_untyped(id(4), owner(8));
        assert!(pending.await?);
        let query = table()
            .where_in("id", vec![2_i64.into(), 4_i64.into()])
            .order_by_column("id", "asc");
        let verify = line!() + 1;
        let pending = query.get_rows();
        let rows = pending.await?;
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].try_get::<i64>("owner_id")?, 7);
        assert_eq!(rows[1].try_get::<i64>("owner_id")?, 8);
        Response::json(
            http::StatusCode::OK,
            [
                (exists, 1),
                (absent, 1),
                (missing, 1),
                (callback, 1),
                (present, 1),
                (update, 2),
                (insert, 2),
                (verify, 1),
            ],
        )
    })
}

fn direct_query_write_callers(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::database::{
        DatabaseError, Value,
        query::{Record, UpsertUpdate},
        schema::Schema,
    };

    Box::pin(async {
        const TABLE: &str = "query_direct_write_probe";
        let connection = seed_relationship_source().await;
        Schema::create(TABLE, |table| {
            table.id();
            table.string("label", None).unique();
            table.big_integer("units");
        })
        .await?;
        let table = || connection.table(TABLE);
        let named = |label: &str| table().r#where("label", "=", label);
        let units = |count: i64| Record::from([("units".into(), Value::from(count))]);
        let row = |label: &str, count: i64| {
            Record::from([
                ("label".into(), Value::from(label)),
                ("units".into(), Value::from(count)),
            ])
        };
        let generated = line!() + 1;
        let pending = table().insert_get_id_for(row("base", 1), "id");
        let generated_id = pending.await?;
        let source = || {
            connection
                .table("query_page_probe")
                .select_raw("'source' as label, owner_id as units", vec![])
                .r#where("id", "=", 2_i64)
        };
        let mut selection = source();
        let insert_select = line!() + 1;
        let pending = table().insert_using_mut(&["label", "units"], &mut selection);
        assert_eq!(pending.await?, 1);
        let mut selection = source();
        let ignore_select = line!() + 1;
        let pending = table().insert_or_ignore_using(&["label", "units"], &mut selection);
        assert_eq!(pending.await?, 0);
        let update = line!() + 1;
        let pending = named("base").update_with([("units".into(), 4_i64.into())].into());
        assert_eq!(pending.await?, 1);
        let increment = line!() + 1;
        let pending = named("base").increment_each(units(3), Record::new());
        assert_eq!(pending.await?, 1);
        let decrement = line!() + 1;
        let pending = named("base").decrement_each(units(2), Record::new());
        assert_eq!(pending.await?, 1);
        let rows = [row("source", 6)];
        let assignments = [UpsertUpdate::Value("units", 13_i64.into())];
        let upsert = line!() + 1;
        let pending = table().upsert_with(&rows, &["label"], &assignments);
        assert!(pending.await? > 0);

        let postgres = connection.get_driver_name() == "pgsql";
        let returning_supported = postgres || connection.get_driver_name() == "sqlite";
        let returned_rows = [row("returned", 2)];
        let returning = line!() + 2;
        let pending =
            table().insert_or_ignore_returning(&returned_rows, &["label"], Some(&["label"]));
        if returning_supported {
            let result = pending.await?;
            assert_eq!(result.len(), 1);
            assert_eq!(result[0].try_get::<String>("label")?, "returned");
        } else {
            assert!(matches!(
                pending.await,
                Err(DatabaseError::UnsupportedOperation(
                    "insert or ignore returning"
                ))
            ));
        }
        let update_source = table()
            .join_with("query_page_probe as source", |join| {
                join.on("source.id", "=", "query_direct_write_probe.id")
            })
            .r#where("query_direct_write_probe.label", "=", "base")
            .r#where("source.id", "=", 1_i64);
        let update_from = line!() + 1;
        let pending = update_source.update_from(units(9));
        if postgres {
            assert_eq!(pending.await?, 1);
        } else {
            assert!(matches!(
                pending.await,
                Err(DatabaseError::UnsupportedOperation("updateFrom"))
            ));
        }
        let query = table().order_by_column("label", "asc");
        let verify = line!() + 1;
        let pending = query.get_rows();
        let stored = pending.await?;
        let base = &stored[0];
        assert_eq!(base.try_get::<String>("label")?, "base");
        assert_eq!(Value::from(base.try_get::<i64>("id")?), generated_id);
        assert_eq!(base.try_get::<i64>("units")?, if postgres { 9 } else { 5 });
        let imported = stored.last().unwrap();
        assert_eq!(imported.try_get::<String>("label")?, "source");
        assert_eq!(imported.try_get::<i64>("units")?, 13);
        assert_eq!(stored.len(), if returning_supported { 3 } else { 2 });

        let mut expected = vec![
            (generated, 1),
            (insert_select, 1),
            (ignore_select, 1),
            (update, 1),
            (increment, 1),
            (decrement, 1),
            (upsert, 1),
            (verify, 1),
        ];
        if returning_supported {
            expected.push((returning, 1));
        }
        if postgres {
            expected.push((update_from, 1));
        }
        Response::json(http::StatusCode::OK, expected)
    })
}

fn model_value_callers(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::database::{DatabaseError, Value, eloquent::Model as _};

    Box::pin(async {
        let connection = seed_relationship_source().await;
        let table = format!("{}query_page_probe", connection.get_table_prefix());
        connection
            .statement(&format!("INSERT INTO {table} VALUES (4, NULL)"), &[])
            .await?;
        let query = |id: i64| {
            let mut query = PageProbe::query().unwrap();
            query.where_key(id);
            query
        };
        let value = line!() + 1;
        let pending_value = query(1).value("owner_id");
        let sole = line!() + 1;
        let pending_sole = query(2).sole_value("owner_id");
        assert_eq!(pending_sole.await?, Value::from(1_i64));
        assert_eq!(pending_value.await?, Value::from(0_i64));
        let required = line!() + 1;
        let pending_required = query(4).value_or_fail("owner_id");
        assert_eq!(pending_required.await?, Value::Null);
        let missing = line!() + 1;
        let pending_missing = query(42).value_or_fail("owner_id");
        assert!(matches!(
            pending_missing.await,
            Err(DatabaseError::ModelNotFound("query_page_probe"))
        ));
        let all = PageProbe::query().unwrap();
        let multiple = line!() + 1;
        let pending_multiple = all.sole_value("owner_id");
        assert!(matches!(
            pending_multiple.await,
            Err(DatabaseError::MultipleModelsFound { count: 2, .. })
        ));
        let declared = DeclaredValueProbe::query().filter(DeclaredValueProbe::id.eq(3_i64));
        let column = line!() + 1;
        let pending_column = declared.value_column(DeclaredValueProbe::owner_id);
        assert_eq!(pending_column.await?, Value::from(1_i64));
        Response::json(
            http::StatusCode::OK,
            json!([
                [value, 1],
                [sole, 1],
                [required, 1],
                [missing, 1],
                [multiple, 1],
                [column, 1]
            ]),
        )
    })
}

fn chunk_callers(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use futures_util::TryStreamExt as _;
    use openrust::database::{
        DatabaseCursorExt as _,
        eloquent::{Model as _, relations::HasMany},
    };

    Box::pin(async {
        let connection = seed_relationship_source().await;
        let parent_line = line!() + 1;
        let parent = PageProbe::query_on(&connection).find_or_fail(1).await?;
        let query = connection
            .table("query_page_probe")
            .r#where("owner_id", "=", 1)
            .order_by_column("id", "asc");
        let mut callback_line = 0;
        let builder_line = line!() + 2;
        let completed = query
            .chunk_with(1, |_, page| {
                callback_line = line!() + 4;
                async move {
                    Db::table("query_page_probe")?
                        .r#where("id", "=", 1)
                        .get_rows()
                        .await?;
                    Ok(page < 2)
                }
            })
            .await?;
        assert!(!completed);

        let mut eloquent = PageProbe::query_on(&connection);
        eloquent.r#where("owner_id", "=", 1);
        let each_line = line!() + 1;
        let each = eloquent.each_by_id(|_, _| async { Ok(true) }, 1, None, None);
        assert!(each.await?);

        let mut mapped_query = PageProbe::query_on(&connection);
        mapped_query.r#where("owner_id", "=", 1);
        let mut map_query_line = 0;
        let map_line = line!() + 1;
        let mapped = mapped_query.chunk_map(
            |model| {
                map_query_line = line!() + 4;
                async move {
                    Db::table("query_page_probe")?
                        .r#where("id", "=", 1)
                        .get_rows()
                        .await?;
                    Ok(model.get_key().unwrap().clone())
                }
            },
            1,
        );
        assert_eq!(
            mapped
                .await?
                .into_iter()
                .map(|(_, value)| value)
                .collect::<Vec<_>>(),
            [2.into(), 3.into()]
        );

        let children = HasMany::<PageProbe, PageProbe>::new("id", "owner_id");
        let relation_line = line!() + 1;
        let batches = children.chunk_by_id(&parent, 1, |_, _| async { Ok(true) }, None, None);
        assert!(batches.await?);
        let lazy_line = line!() + 1;
        let mut stream = children.lazy(&parent, 1);
        assert!(stream.try_next().await?.is_some());
        let outside = line!() + 1;
        let unrelated = PageProbe::query_on(&connection).find_or_fail(2);
        unrelated.await?;
        assert_eq!(stream.try_collect::<Vec<_>>().await?.len(), 1);

        let mut descending = PageProbe::query_on(&connection);
        descending.r#where("owner_id", "=", 1);
        let descending_line = line!() + 1;
        let mut stream = descending.lazy_by_id_desc(1, None, None);
        assert_eq!(stream.try_next().await?.unwrap().get_key(), Some(&3.into()));
        let during_descending = line!() + 1;
        PageProbe::query_on(&connection).find_or_fail(2).await?;
        assert_eq!(stream.try_next().await?.unwrap().get_key(), Some(&2.into()));
        assert!(stream.try_next().await?.is_none());

        let mut stream = children.lazy(&parent, 1);
        let first_poll = line!() + 1;
        assert!(stream.try_next_with_source().await?.is_some());
        let between_polls = line!() + 1;
        PageProbe::query_on(&connection).find_or_fail(2).await?;
        let second_poll = line!() + 1;
        assert!(stream.try_next_with_source().await?.is_some());
        let end_poll = line!() + 1;
        assert!(stream.try_next_with_source().await?.is_none());

        Response::json(
            http::StatusCode::OK,
            json!([
                [parent_line, 1],
                [builder_line, 2],
                [callback_line, 2],
                [each_line, 3],
                [map_line, 3],
                [map_query_line, 2],
                [relation_line, 3],
                [lazy_line, 3],
                [outside, 1],
                [descending_line, 3],
                [during_descending, 1],
                [first_poll, 1],
                [between_polls, 1],
                [second_poll, 1],
                [end_poll, 1]
            ]),
        )
    })
}

fn relationship_callers(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use futures_util::TryStreamExt as _;
    use openrust::database::eloquent::{
        Model as _,
        relations::{BelongsTo, HasMany, Relation},
    };

    Box::pin(async {
        let connection = seed_relationship_source().await;
        let query = PageProbe::query_on(&connection);
        let parent_read = line!() + 1;
        let parent = query.find_or_fail(1).await.unwrap();
        let children = HasMany::<PageProbe, PageProbe>::new("id", "owner_id");
        let look_up = line!() + 1;
        let child = children.find_or_fail(&parent, 2).await.unwrap();
        let get_many = line!() + 1;
        let related = children.get_results(&parent).await.unwrap();
        assert_eq!(related.len(), 2);

        let inverse = BelongsTo::<PageProbe, PageProbe>::new("owner_id", "id");
        let get_owner = line!() + 1;
        let owner = inverse.get_results(&child).await.unwrap().unwrap();
        assert_eq!(owner.get_key(), parent.get_key());

        let mut tx = Db::begin_transaction().await.unwrap();
        let parents = [&parent];
        let batch = line!() + 2;
        let groups = children
            .match_results_in_transaction(&parents, &mut tx)
            .await
            .unwrap();
        assert_eq!(groups[0].len(), 2);
        tx.commit().await.unwrap();
        let cursor = line!() + 1;
        let results = children.cursor(&parent);
        assert_eq!(results.try_collect::<Vec<_>>().await.unwrap().len(), 2);

        Response::json(
            http::StatusCode::OK,
            json!([
                [parent_read, 1],
                [look_up, 1],
                [get_many, 1],
                [get_owner, 1],
                [batch, 1],
                [cursor, 1]
            ]),
        )
    })
}

fn relationship_binding_routes(
    router: &mut openrust::routing::Router,
) -> Result<(), openrust::routing::RoutingError> {
    use openrust::database::eloquent::{Model as _, relations::HasMany};

    router.bind("diagnostic_child", |binding| {
        Box::pin(async move {
            let connection = seed_relationship_source().await;
            let query = PageProbe::query_on(&connection);
            let parent_line = line!() + 1;
            let parent = query.find_or_fail(1).await?;
            let children = HasMany::<PageProbe, PageProbe>::new("id", "owner_id");
            let binding_line = line!() + 1;
            let child = children.resolve_route_binding(&parent, binding).await?;
            Ok(child.map(|child| (child, parent_line, binding_line)))
        })
    });
    fn report(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async move {
            let (child, parent_line, binding_line) = request
                .route_model::<(PageProbe, u32, u32)>("diagnostic_child")
                .unwrap();
            use openrust::database::{Value, eloquent::Model as _};
            assert_eq!(child.get_key(), Some(&Value::Integer(2)));
            Response::json(
                http::StatusCode::OK,
                json!([[parent_line, 1], [binding_line, 1]]),
            )
        })
    }
    router.get("/relationship-binding-callers/{diagnostic_child}", report);
    Ok(())
}

fn relationship_identity_callers(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::database::eloquent::{
        Model as _,
        relations::{HasOne, HasOneThrough, MorphOne},
    };

    Box::pin(async {
        let connection = seed_relationship_source().await;
        let table = format!("{}query_related_write_probe", connection.get_table_prefix());
        connection
            .statement(
                &format!("CREATE TABLE {table} (id BIGINT PRIMARY KEY, owner_id BIGINT, subject_id BIGINT, subject_type VARCHAR(64))"),
                &[],
            )
            .await?;
        connection
            .statement(
                &format!("INSERT INTO {table} VALUES (11, 3, 1, 'page'), (12, 1, 1, 'other')"),
                &[],
            )
            .await?;
        let pages = PageProbe::query_on(&connection);
        let related = RelatedWriteProbe::query_on(&connection);
        let parent_line = line!() + 1;
        let parent = pages.find_or_fail(1).await?;
        let old_line = line!() + 1;
        let old = pages.find_or_fail(2).await?;
        let latest_line = line!() + 1;
        let latest = pages.find_or_fail(3).await?;
        let member_line = line!() + 1;
        let member = related.find_or_fail(11).await?;
        let outside_line = line!() + 1;
        let outside = related.find_or_fail(12).await?;

        let direct = HasOne::<PageProbe, PageProbe>::new("id", "owner_id").latest_of_many("id");
        let direct_match = line!() + 1;
        assert!(direct.is(&parent, Some(&latest)).await?);
        let direct_miss = line!() + 1;
        assert!(direct.is_not(&parent, Some(&old)).await?);
        assert!(direct.is_not(&parent, None).await?);

        let morph = MorphOne::<PageProbe, RelatedWriteProbe>::new(
            "id",
            "subject_id",
            "subject_type",
            "page",
        )
        .latest_of_many("id");
        let morph_match = line!() + 1;
        assert!(morph.is(&parent, Some(&member)).await?);
        let morph_other = line!() + 1;
        assert!(morph.is_not(&parent, Some(&outside)).await?);
        let morph_negated = line!() + 1;
        assert!(!morph.is_not(&parent, Some(&member)).await?);

        let through = HasOneThrough::<PageProbe, PageProbe, RelatedWriteProbe>::new(
            "owner_id", "owner_id", "id", "id",
        );
        let through_match = line!() + 1;
        assert!(through.is(&parent, Some(&member)).await?);
        let through_miss = line!() + 1;
        assert!(through.is_not(&parent, Some(&outside)).await?);

        Response::json(
            http::StatusCode::OK,
            json!([
                [parent_line, 1],
                [old_line, 1],
                [latest_line, 1],
                [member_line, 1],
                [outside_line, 1],
                [direct_match, 1],
                [direct_miss, 1],
                [morph_match, 1],
                [morph_other, 1],
                [morph_negated, 1],
                [through_match, 1],
                [through_miss, 1]
            ]),
        )
    })
}

fn model_write_callers(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::database::eloquent::{Attributes, Model as _};

    Box::pin(async {
        let connection = Db::connection(None).unwrap();
        connection
            .get_schema_builder()
            .create("query_page_probe", |table| {
                table.id();
                table.string("owner_id", None);
            })
            .await
            .unwrap();
        let attributes = |owner: &str| Attributes::from([("owner_id".into(), owner.into())]);
        let first = attributes("first");
        let create = line!() + 1;
        let mut model = PageProbe::create(first).await.unwrap();
        let second = attributes("second");
        let quiet = line!() + 1;
        assert!(model.update_quietly(second).await.unwrap());
        let third = attributes("third");
        let mut tx = Db::begin_transaction().await.unwrap();
        let transaction = line!() + 1;
        assert!(model.update_in_transaction(third, &mut tx).await.unwrap());
        tx.commit().await.unwrap();
        let query = PageProbe::query().unwrap();
        let fourth = attributes("fourth");
        let builder = line!() + 1;
        let builder_record = query.create(fourth).await.unwrap();
        assert!(builder_record.get_key().is_some());
        let deleted = line!() + 1;
        assert!(model.delete().await.unwrap());
        Response::json(
            http::StatusCode::OK,
            json!([
                [create, 1],
                [quiet, 1],
                [transaction, 1],
                [builder, 1],
                [deleted, 1]
            ]),
        )
    })
}

fn factory_insert_callers(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::database::eloquent::{Attributes, Model as _, ModelState, factories::Factory};

    Box::pin(async {
        let connection = Db::connection(None).unwrap();
        connection
            .get_schema_builder()
            .create("query_page_probe", |table| {
                table.id();
                table.string("owner_id", None);
            })
            .await
            .unwrap();
        let factory = || {
            Factory::<PageProbe>::new(|| Attributes::from([("owner_id".into(), "plain".into())]))
        };
        let with_parent = || {
            factory().state_with_parent::<PageProbe>(|_, parent| {
                assert!(parent.is_some());
                Attributes::from([("owner_id".into(), "parent".into())])
            })
        };
        let plain = factory();
        let parent_aware = with_parent();
        let batch = factory().count(2);
        let parent_batch = with_parent().count(2);
        let attrs = Attributes::new;
        let parent = PageProbe::from_state(ModelState::default());

        let single = line!() + 1;
        plain.insert(attrs()).await.unwrap();
        let single_on = line!() + 1;
        plain.insert_on(&connection, attrs()).await.unwrap();
        let owned = line!() + 1;
        let inserted = parent_aware.insert_with_parent(&parent, attrs());
        inserted.await.unwrap();
        let owned_on = line!() + 1;
        let inserted = parent_aware.insert_with_parent_on(&connection, &parent, attrs());
        inserted.await.unwrap();
        let bulk = line!() + 1;
        assert_eq!(factory().count(2).insert().await.unwrap(), 2);
        let bulk_on = line!() + 1;
        assert_eq!(batch.insert_on(&connection, attrs()).await.unwrap(), 2);
        let bulk_owned = line!() + 1;
        let inserted = parent_batch.insert_with_parent(&parent, attrs());
        assert_eq!(inserted.await.unwrap(), 2);
        let bulk_owned_on = line!() + 1;
        let inserted = parent_batch.insert_with_parent_on(&connection, &parent, attrs());
        assert_eq!(inserted.await.unwrap(), 2);
        assert_eq!(
            factory()
                .count(0)
                .insert_on(&connection, attrs())
                .await
                .unwrap(),
            0
        );

        let records = PageProbe::query_on(&connection).get().await.unwrap();
        assert_eq!(records.len(), 12);
        assert_eq!(
            records
                .iter()
                .filter(|entry| entry.get_attribute("owner_id") == Some(&"parent".into()))
                .count(),
            6
        );
        Response::json(
            http::StatusCode::OK,
            [
                single,
                single_on,
                owned,
                owned_on,
                bulk,
                bulk_on,
                bulk_owned,
                bulk_owned_on,
            ]
            .map(|line| (line, 1)),
        )
    })
}

fn factory_create_callers(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::database::eloquent::{
        Attributes, Model as _,
        factories::{Factory, FactoryRecords},
    };

    Box::pin(async {
        let connection = Db::connection(None).unwrap();
        connection
            .get_schema_builder()
            .create("query_page_probe", |table| {
                table.id();
                table.string("owner_id", None);
            })
            .await
            .unwrap();
        let attrs = |label: &str| Attributes::from([("owner_id".into(), label.into())]);
        let factory = || Factory::<PageProbe>::new(move || attrs("plain"));
        let single = factory();

        let explicit = line!() + 1;
        let pending = single.create_on(&connection);
        assert!(pending.await.unwrap().get_key().is_some());
        let default = line!() + 1;
        let model = single.create_one(attrs("override")).await.unwrap();
        assert_eq!(model.get_attribute("owner_id"), Some(&"override".into()));
        let state = line!() + 1;
        let pending = single.create_with_state_on(&connection, |_| attrs("state"));
        let model = pending.await.unwrap();
        assert_eq!(model.get_attribute("owner_id"), Some(&"state".into()));
        let quiet = line!() + 1;
        let pending = single.create_one_quietly_on(&connection, attrs("quiet"));
        assert!(pending.await.unwrap().get_key().is_some());
        let many = line!() + 1;
        let pending = single.create_many(FactoryRecords::Count(2));
        assert_eq!(pending.await.unwrap().len(), 2);
        let many_quiet = line!() + 1;
        let pending = single.create_many_quietly_on(&connection, FactoryRecords::Count(2));
        assert_eq!(pending.await.unwrap().len(), 2);

        let batch = factory().count(2);
        let deferred = line!() + 1;
        let pending = batch.create_many_quietly_on(&connection, FactoryRecords::Default);
        let first_polled = line!() + 1;
        let created = batch.create_many(FactoryRecords::Default);
        assert_eq!(created.await.unwrap().len(), 2);
        assert_eq!(pending.await.unwrap().len(), 1);
        assert_eq!(
            PageProbe::query_on(&connection).count("*").await.unwrap(),
            11
        );

        Response::json(
            http::StatusCode::OK,
            [
                (explicit, 1),
                (default, 1),
                (state, 1),
                (quiet, 1),
                (many, 2),
                (many_quiet, 2),
                (deferred, 1),
                (first_polled, 2),
            ],
        )
    })
}

fn factory_state_callers(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::database::eloquent::{Attributes, Model as _, ModelState, factories::Factory};

    Box::pin(async {
        let connection = Db::connection(None).unwrap();
        connection
            .get_schema_builder()
            .create("query_page_probe", |table| {
                table.id();
                table.string("owner_id", None);
            })
            .await
            .unwrap();
        let attrs = |label: &str| Attributes::from([("owner_id".into(), label.into())]);
        let factory = || Factory::<PageProbe>::new(move || attrs("plain"));
        let mut parent = PageProbe::from_state(ModelState::default());
        parent.set_attribute("id", 41_i64);
        let with_parent = || {
            factory().state_with_parent::<PageProbe>(move |_, available| {
                assert_eq!(available.unwrap().get_key(), Some(&41_i64.into()));
                attrs("parent")
            })
        };
        let single = with_parent();
        let count = with_parent().count(2);
        let plain = factory();
        let plain_count = factory().count(2);

        let owned = line!() + 1;
        let result = single.create_with_parent(&parent, Attributes::new());
        let model = result.await.unwrap();
        assert_eq!(model.get_attribute("owner_id"), Some(&"parent".into()));
        let state = |_: &Attributes, owner: &PageProbe| {
            assert_eq!(owner.get_key(), Some(&41_i64.into()));
            attrs("quiet-parent")
        };
        let owned_quiet = line!() + 1;
        let result = single.create_quietly_with_parent_state_on(&connection, &parent, state);
        let model = result.await.unwrap();
        assert_eq!(
            model.get_attribute("owner_id"),
            Some(&"quiet-parent".into())
        );
        let many_owned = line!() + 1;
        let result = count.create_with_parent_state(&parent, |_, _| attrs("many-parent"));
        assert_eq!(result.await.unwrap().len(), 2);
        let many_owned_quiet = line!() + 1;
        let result = count.create_quietly_with_parent_on(&connection, &parent, Attributes::new());
        assert_eq!(result.await.unwrap().len(), 2);

        let quiet = line!() + 1;
        assert!(plain.create_quietly().await.unwrap().get_key().is_some());
        let many_state = line!() + 1;
        let result = plain_count.create_with_state_on(&connection, |_| attrs("many-state"));
        assert_eq!(result.await.unwrap().len(), 2);
        let many_quiet = line!() + 1;
        assert_eq!(plain_count.create_quietly().await.unwrap().len(), 2);
        let single_from_batch = line!() + 1;
        let result = plain_count.create_one_quietly_on(&connection, attrs("one"));
        assert!(result.await.unwrap().get_key().is_some());
        assert_eq!(
            PageProbe::query_on(&connection).count("*").await.unwrap(),
            12
        );

        Response::json(
            http::StatusCode::OK,
            [
                (owned, 1),
                (owned_quiet, 1),
                (many_owned, 2),
                (many_owned_quiet, 2),
                (quiet, 1),
                (many_state, 2),
                (many_quiet, 2),
                (single_from_batch, 1),
            ],
        )
    })
}

fn factory_lazy_callers(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::database::eloquent::{Attributes, Model as _, ModelState, factories::Factory};

    Box::pin(async {
        let connection = Db::connection(None).unwrap();
        connection
            .get_schema_builder()
            .create("query_page_probe", |table| {
                table.id();
                table.string("owner_id", None);
            })
            .await
            .unwrap();
        let factory = || {
            Factory::<PageProbe>::new(|| Attributes::from([("owner_id".into(), "plain".into())]))
        };
        let with_parent = || {
            factory().state_with_parent::<PageProbe>(|_, parent| {
                assert_eq!(parent.unwrap().get_key(), Some(&41_i64.into()));
                Attributes::from([("owner_id".into(), "parent".into())])
            })
        };
        let mut parent = PageProbe::from_state(ModelState::default());
        parent.set_attribute("id", 41_i64);
        let single = factory();
        let single_with_parent = with_parent();
        let batch = factory().count(2);
        let batch_with_parent = with_parent().count(2);
        let empty = Attributes::new;

        let single_line = line!() + 1;
        let create_one = single.lazy(empty());
        let single_parent_line = line!() + 1;
        let create_one_with_parent = single_with_parent.lazy_with_parent(&parent, empty());
        let batch_line = line!() + 1;
        let create_batch = batch.lazy(empty());
        let batch_parent_line = line!() + 1;
        let create_batch_with_parent = batch_with_parent.lazy_with_parent(&parent, empty());

        let pending = create_one();
        drop(create_batch_with_parent());
        let query = || PageProbe::query_on(&connection);
        assert_eq!(query().count("*").await.unwrap(), 0);
        assert!(pending.await.unwrap().get_key().is_some());
        assert!(create_one().await.unwrap().get_key().is_some());
        let model = create_one_with_parent().await.unwrap();
        assert_eq!(model.get_attribute("owner_id"), Some(&"parent".into()));
        assert_eq!(create_batch().await.unwrap().len(), 2);
        assert_eq!(create_batch_with_parent().await.unwrap().len(), 2);
        assert_eq!(query().count("*").await.unwrap(), 7);

        Response::json(
            http::StatusCode::OK,
            [
                (single_line, 2),
                (single_parent_line, 1),
                (batch_line, 2),
                (batch_parent_line, 2),
            ],
        )
    })
}

fn morph_callers(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use futures_util::TryStreamExt as _;
    use openrust::database::{
        Value,
        eloquent::{
            Collection, Model as _, ModelState,
            relations::{HasMany, MorphTo, Relation as _},
        },
    };

    Box::pin(async {
        seed_relationship_source().await;
        let subject = |kind: &str, id: i64| {
            let mut item = RelatedWriteProbe::from_state(ModelState::default());
            item.set_attribute("subject_type", kind);
            item.set_attribute("subject_id", id);
            item
        };
        let primary = subject("article", 1);
        let secondary = subject("comment", 2);
        let relation = MorphTo::<RelatedWriteProbe>::new("subject_type", "subject_id")
            .target::<PageProbe>("article", "id")
            .target::<PageProbe>("comment", "id");

        let direct = line!() + 1;
        let target = relation.get_results(&primary).await.unwrap().unwrap();
        assert_eq!(target.alias(), "article");

        let relation = relation.morph_with_count::<PageProbe>(
            "article",
            "id",
            "children",
            HasMany::<PageProbe, PageProbe>::new("id", "owner_id"),
        );
        let parents = [&primary, &secondary];
        let matched = line!() + 1;
        let models = relation.match_results(&parents).await.unwrap();
        let first = models[0].as_ref().unwrap();
        assert_eq!(first.alias(), "article");
        assert_eq!(models[1].as_ref().unwrap().alias(), "comment");
        assert!(matches!(
            first
                .downcast_ref::<PageProbe>()
                .unwrap()
                .get_attribute("children_count"),
            Some(Value::Integer(2) | Value::Unsigned(2))
        ));
        let mut tx = Db::begin_transaction().await.unwrap();
        let transaction = line!() + 2;
        let models = relation
            .match_results_in_transaction(&parents, &mut tx)
            .await
            .unwrap();
        assert_eq!(models.into_iter().flatten().count(), 2);
        tx.commit().await.unwrap();

        let cursor = line!() + 1;
        let stream = relation.cursor(&primary);
        assert_eq!(stream.try_collect::<Vec<_>>().await.unwrap().len(), 1);

        let mut collection = Collection::new(vec![primary, secondary]);
        let batch = line!() + 2;
        let articles = collection
            .morph_models::<PageProbe>("subject", &relation, "article")
            .await
            .unwrap();
        assert_eq!(articles.all().len(), 1);
        assert!(matches!(
            articles.all()[0].get_key(),
            Some(Value::Integer(1) | Value::Unsigned(1))
        ));
        let comments = collection
            .morph_models::<PageProbe>("subject", &relation, "comment")
            .await
            .unwrap();
        assert_eq!(comments.all().len(), 1);
        assert!(matches!(
            comments.all()[0].get_key(),
            Some(Value::Integer(2) | Value::Unsigned(2))
        ));
        Response::json(
            http::StatusCode::OK,
            json!([
                [direct, 1],
                [matched, 2],
                [transaction, 2],
                [cursor, 1],
                [batch, 2]
            ]),
        )
    })
}

fn morph_discovery_callers(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::database::{DatabaseError, eloquent::Model as _};

    Box::pin(async {
        let db = seed_relationship_source().await;
        let table = format!("{}query_related_write_probe", db.get_table_prefix());
        db.statement(
            &format!("CREATE TABLE {table} (id BIGINT PRIMARY KEY, subject_id BIGINT, subject_type VARCHAR(20))"),
            &[],
        )
        .await?;
        db.statement(
            &format!(
                "INSERT INTO {table} VALUES (1, 1, 'article'), (2, 2, 'comment'), (3, NULL, NULL)"
            ),
            &[],
        )
        .await?;
        let query = || RelatedWriteProbe::query_on(&db);
        let subject = RelatedWriteProbe::subject_relation();
        let path = "subject.children";

        let any = line!() + 1;
        let any_query = query().where_has_morph_all(&subject);
        let missing = line!() + 1;
        let missing_query = query().where_doesnt_have_morph_all(&subject);
        assert_eq!(missing_query.await?.get().await?.len(), 1);
        assert_eq!(any_query.await?.get().await?.len(), 2);
        let count = line!() + 1;
        let counted = query().has_morph_count_all(&subject, ">=", 1).await?;
        assert_eq!(counted.get().await?.len(), 2);

        let path_any = line!() + 1;
        let found = query().where_has_path_all(path).await?;
        assert_eq!(found.get().await?.len(), 1);
        let path_missing = line!() + 1;
        let absent = query().where_doesnt_have_path_all(path).await?;
        assert_eq!(absent.get().await?.len(), 2);
        let path_count = line!() + 1;
        let counted = query().has_path_count_all(path, "=", 2).await?;
        assert_eq!(counted.get().await?.len(), 1);

        let path_filter = line!() + 1;
        let filtered = query().where_relation_path_all(path, "id", "=", 2).await?;
        assert_eq!(filtered.get().await?.len(), 1);
        let path_exclude = line!() + 1;
        let excluded = query().where_doesnt_have_relation_path_all(path, "id", "=", 2);
        assert_eq!(excluded.await?.get().await?.len(), 2);
        let path_load = line!() + 1;
        let loaded = query().with_where_relation_path_all(path, "id", "=", 2);
        let loaded = loaded.await?.get().await?;
        assert_eq!(loaded.len(), 1);
        assert!(loaded[0].relation_loaded("subject"));
        let path_group = line!() + 1;
        let grouped = query().with_where_relation_path_all_with(path, |conditions, qualifier| {
            conditions.r#where(&format!("{qualifier}.id"), "=", 3)
        });
        let grouped = grouped.await?.get().await?;
        assert_eq!(grouped.len(), 1);
        assert!(grouped[0].relation_loaded("subject"));

        db.statement(
            &format!("INSERT INTO {table} VALUES (4, 1, 'unknown')"),
            &[],
        )
        .await?;
        let unknown = line!() + 1;
        let failure = query().where_has_path_all(path);
        assert!(matches!(
            failure.await,
            Err(DatabaseError::InvalidQuery("unknown morph type"))
        ));
        Response::json(
            http::StatusCode::OK,
            [
                any,
                missing,
                count,
                path_any,
                path_missing,
                path_count,
                path_filter,
                path_exclude,
                path_load,
                path_group,
                unknown,
            ]
            .map(|line| (line, 1)),
        )
    })
}

fn relationship_load_callers(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::database::{
        Value,
        eloquent::{Model as _, relations::HasMany},
    };

    Box::pin(async {
        let connection = seed_relationship_source().await;
        let one = line!() + 1;
        let parent = PageProbe::query_on(&connection).find_or_fail(1);
        let mut parent = parent.await.unwrap();
        let two = line!() + 1;
        let missing = PageProbe::query_on(&connection).find_or_fail(1);
        let mut missing = missing.await.unwrap();
        let mut list = PageProbe::query_on(&connection).order_by_column("id", "asc");
        list.where_in("id", vec![Value::Integer(1), Value::Integer(2)]);
        let three = line!() + 1;
        let collection = list.get_collection();
        let mut list = collection.await.unwrap().with_relationship_autoloading();

        let children = HasMany::<PageProbe, PageProbe>::new("id", "owner_id");
        let lazy = line!() + 1;
        let output = parent.get_relation_or_load("children", &children);
        assert_eq!(output.await.unwrap().len(), 2);
        let cached = parent.get_relation_or_load("children", &children);
        assert_eq!(cached.await.unwrap().len(), 2);
        let load = line!() + 1;
        parent.load_named("children", &children).await.unwrap();
        let load_missing = line!() + 1;
        missing.load_missing_paths(&["children"]).await.unwrap();
        missing.load_missing_paths(&["children"]).await.unwrap();
        assert!(missing.relation_loaded("children"));

        let collection_missing = line!() + 1;
        list.load_missing_named("children", &children)
            .await
            .unwrap();
        list.load_missing_named("children", &children)
            .await
            .unwrap();
        let collection_load = line!() + 1;
        list.load_paths(&["owner"]).await.unwrap();
        let owner = list[1]
            .get_relation::<Option<std::sync::Arc<PageProbe>>>("owner")
            .unwrap()
            .as_ref()
            .unwrap();
        assert_eq!(owner.get_key(), parent.get_key());

        let related_batch = line!() + 2;
        let batch = list
            .related_models("batch_children", &children)
            .await
            .unwrap();
        assert_eq!(batch.all().len(), 2);
        assert!(
            batch
                .all()
                .iter()
                .all(|child| child.get_attribute("owner_id") == parent.get_key())
        );
        let cached = list
            .related_models("batch_children", &children)
            .await
            .unwrap();
        assert_eq!(cached.all().len(), 2);

        let mut first = list.model_at(0).unwrap();
        let autoload = line!() + 1;
        let output = first.get_relation_or_load("autoloaded", &children);
        assert_eq!(output.await.unwrap().len(), 2);
        assert!(list.iter().all(|model| model.relation_loaded("autoloaded")));
        let count = line!() + 1;
        let counted = parent.load_count_named("children", &children);
        counted.await.unwrap();
        assert!(matches!(
            parent.get_attribute("children_count"),
            Some(Value::Integer(2) | Value::Unsigned(2))
        ));
        Response::json(
            http::StatusCode::OK,
            [
                (one, 1),
                (two, 1),
                (three, 1),
                (lazy, 1),
                (load, 1),
                (load_missing, 1),
                (collection_missing, 1),
                (collection_load, 1),
                (related_batch, 1),
                (autoload, 1),
                (count, 1),
            ],
        )
    })
}

fn collection_navigation_callers(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::database::{
        DatabaseError, Value,
        eloquent::{
            Model as _,
            relations::{BelongsTo, HasMany, MorphTo},
        },
    };

    Box::pin(async {
        let connection = seed_relationship_source().await;
        let table = format!("{}query_page_probe", connection.get_table_prefix());
        connection
            .statement(
                &format!("ALTER TABLE {table} ADD COLUMN owner_type VARCHAR(20)"),
                &[],
            )
            .await?;
        connection
            .statement(
                &format!("UPDATE {table} SET owner_type = 'page' WHERE owner_id > 0"),
                &[],
            )
            .await?;
        let query = PageProbe::query_on(&connection).order_by_column("id", "asc");
        let records = line!() + 1;
        let pending = query.get_collection();
        let mut rows = pending.await?.with_relationship_autoloading();
        let children = HasMany::<PageProbe, PageProbe>::new("id", "owner_id");
        let owner = BelongsTo::<PageProbe, PageProbe>::new("owner_id", "id");
        let morph =
            MorphTo::<PageProbe>::new("owner_type", "owner_id").target::<PageProbe>("page", "id");
        let parent_key = rows[0].get_key().unwrap().clone();
        let ordinary = {
            let mut root = rows.model_at(0).unwrap();
            let ordinary = line!() + 1;
            let pending = root.related_model_at("children", &children, 0);
            assert_eq!(
                pending.await?.unwrap().get_attribute("owner_id"),
                Some(&parent_key)
            );
            assert!(
                root.related_model_at("children", &children, 8)
                    .await?
                    .is_none()
            );
            ordinary
        };
        let (nested, nested_morph) = {
            let mut root = rows.model_at(0).unwrap();
            let mut child = root
                .related_model_at("children", &children, 0)
                .await?
                .unwrap();
            let nested = line!() + 1;
            let pending = child.related_model_at("owner", &owner, 0);
            assert_eq!(pending.await?.unwrap().get_key(), Some(&parent_key));
            let nested_morph = line!() + 1;
            let pending = child.morph_model::<PageProbe>("polymorphic_owner", &morph, "page");
            assert_eq!(pending.await?.unwrap().get_key(), Some(&parent_key));
            (nested, nested_morph)
        };
        let root_morph = {
            let mut root = rows.model_at(1).unwrap();
            assert!(matches!(
                root.morph_model::<PageProbe>("alternate_owner", &morph, "missing")
                    .await,
                Err(DatabaseError::InvalidQuery("unknown morph type"))
            ));
            let root_morph = line!() + 1;
            let pending = root.morph_model::<PageProbe>("alternate_owner", &morph, "page");
            assert_eq!(pending.await?.unwrap().get_key(), Some(&parent_key));
            root_morph
        };
        let batch = line!() + 1;
        let mut related = rows.related_models("batch_children", &children).await?;
        assert_eq!(related.all().len(), 2);
        let batch_owner = line!() + 1;
        let pending = related.related_models("batch_owner", &owner);
        let owners = pending.await?;
        assert_eq!(owners.all().len(), 1);
        assert_eq!(owners.all()[0].get_key(), Some(&parent_key));
        assert_eq!(
            related
                .related_models("batch_owner", &owner)
                .await?
                .all()
                .len(),
            1
        );
        assert!(matches!(
            related
                .morph_models::<PageProbe>("batch_subject", &morph, "missing")
                .await,
            Err(DatabaseError::InvalidQuery("unknown morph type"))
        ));
        let batch_morph = line!() + 1;
        let pending = related.morph_models::<PageProbe>("batch_subject", &morph, "page");
        let subjects = pending.await?;
        assert_eq!(subjects.all().len(), 1);
        assert_eq!(subjects.all()[0].get_key(), Some(&parent_key));
        assert_eq!(
            related
                .morph_models::<PageProbe>("batch_subject", &morph, "page")
                .await?
                .all()
                .len(),
            1
        );
        let fresh = line!() + 1;
        let pending = rows.fresh_with("fresh_children", &children);
        let refreshed = pending.await?;
        assert_eq!(refreshed.len(), 3);
        assert!(
            refreshed
                .iter()
                .all(|row| row.relation_loaded("fresh_children"))
        );
        assert!(matches!(
            refreshed[1].get_attribute("owner_id"),
            Some(Value::Integer(1) | Value::Unsigned(1))
        ));
        let mut prepared = refreshed.into_iter().collect::<Vec<_>>();
        let eager_query =
            PageProbe::query_on(&connection).with_named("explicit_children", children);
        let eager = line!() + 1;
        let pending = eager_query.eager_load_relations(&mut prepared);
        pending.await?;
        assert!(
            prepared
                .iter()
                .all(|row| row.relation_loaded("explicit_children"))
        );
        Response::json(
            http::StatusCode::OK,
            [
                (records, 1),
                (ordinary, 1),
                (nested, 1),
                (nested_morph, 1),
                (root_morph, 1),
                (batch, 1),
                (batch_owner, 1),
                (batch_morph, 1),
                (fresh, 2),
                (eager, 1),
            ],
        )
    })
}

fn relationship_write_callers(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::database::{
        Value,
        eloquent::{
            Attributes, Model as _,
            relations::{BelongsToMany, HasMany, HasManyThrough, HasOne, MorphMany},
        },
        schema::Schema,
    };
    type Record = RelatedWriteProbe;

    Box::pin(async {
        Schema::create("query_related_write_probe", |table| {
            table.id();
            table.string("label", None).unique();
            table.big_integer("owner_id").nullable();
            table.big_integer("subject_id").nullable();
            table.string("subject_type", None).nullable();
        })
        .await
        .unwrap();
        Schema::create("query_related_write_probe_pivot", |table| {
            table.big_integer("owner_id");
            table.big_integer("related_id");
        })
        .await
        .unwrap();
        let label = |value: &str| Attributes::from([("label".into(), value.into())]);
        let seed = line!() + 1;
        let parent = Record::create(label("parent")).await.unwrap();
        let children = HasMany::<Record, Record>::new("id", "owner_id");
        let create = line!() + 1;
        let child = children.create(&parent, label("child")).await.unwrap();
        assert_eq!(child.get_attribute("owner_id"), parent.get_key());

        let first = line!() + 2;
        let created = children
            .first_or_create(&parent, label("first"), Attributes::new())
            .await
            .unwrap();
        let update = line!() + 2;
        let updated = children
            .update_or_create(&parent, label("first"), label("updated"))
            .await
            .unwrap();
        let numeric_key = |model: &Record| match model.get_key() {
            Some(Value::Integer(value)) => i128::from(*value),
            Some(Value::Unsigned(value)) => i128::from(*value),
            value => panic!("关联主键应为整数，实际为 {value:?}"),
        };
        assert_eq!(numeric_key(&updated), numeric_key(&created));
        assert_eq!(
            updated.get_attribute("label"),
            Some(&Value::from("updated"))
        );

        let mut quiet_record = Record::new_instance(label("quiet")).unwrap();
        let quiet = line!() + 1;
        let saved = children.save_quietly(&parent, &mut quiet_record);
        assert!(saved.await.unwrap());
        let batch = line!() + 2;
        let many = children
            .create_many(&parent, [label("batch one"), label("batch two")])
            .await
            .unwrap();
        assert_eq!(many.len(), 2);
        assert!(
            many.iter()
                .all(|child| child.get_attribute("owner_id") == parent.get_key())
        );

        let only = HasOne::<Record, Record>::new("id", "owner_id");
        let one = line!() + 1;
        let mut single = only.create(&parent, label("single")).await.unwrap();
        assert_eq!(single.get_attribute("owner_id"), parent.get_key());
        single.set_attribute("label", "saved single");
        let one_save = line!() + 1;
        let pending = only.save(&parent, &mut single);
        assert!(pending.await.unwrap());
        let one_update = line!() + 2;
        let changed = only
            .update_or_create(&parent, label("saved single"), label("changed single"))
            .await
            .unwrap();
        assert_eq!(numeric_key(&changed), numeric_key(&single));
        assert_eq!(
            changed.get_attribute("label"),
            Some(&Value::from("changed single"))
        );

        let morph = MorphMany::<Record, Record>::new("id", "subject_id", "subject_type", "probe");
        let morph_many = line!() + 1;
        let morphed = morph.create(&parent, label("morph many")).await.unwrap();
        assert_eq!(morphed.get_attribute("subject_id"), parent.get_key());
        assert_eq!(
            morphed.get_attribute("subject_type"),
            Some(&Value::from("probe"))
        );
        let morph = morph.one();
        let morph_one = line!() + 1;
        let morphed = morph.create(&parent, label("morph one")).await.unwrap();
        assert_eq!(morphed.get_attribute("subject_id"), parent.get_key());

        let peers = BelongsToMany::<Record, Record>::new(
            "query_related_write_probe_pivot",
            "owner_id",
            "related_id",
            "id",
            "id",
        );
        let pivot = line!() + 2;
        let peer = peers
            .create(&parent, label("peer"), Attributes::new())
            .await
            .unwrap();
        assert!(peer.get_key().is_some());

        let stranger_line = line!() + 1;
        let stranger = Record::create(label("stranger")).await.unwrap();
        let middle_line = line!() + 1;
        let middle = children.create(&parent, label("middle")).await.unwrap();
        let through =
            HasManyThrough::<Record, Record, Record>::new("owner_id", "subject_id", "id", "id");
        let through_values =
            Attributes::from([("subject_id".into(), middle.get_key().unwrap().clone())]);
        let mut through_seed = label("through");
        through_seed.extend(through_values.clone());
        let through_seed_line = line!() + 1;
        let expected_through = Record::create(through_seed).await.unwrap();

        let mut proposed = label("child");
        proposed.insert("owner_id".into(), stranger.get_key().unwrap().clone());
        proposed.insert("subject_type".into(), "upserted".into());
        let upsert_line = line!() + 2;
        let affected = children
            .upsert(&parent, vec![proposed], &["label"], Some(&["subject_type"]))
            .await
            .unwrap();
        assert!(affected > 0);
        assert_eq!(
            children
                .upsert(&parent, vec![], &["label"], None)
                .await
                .unwrap(),
            0
        );

        let direct_recovery_line = line!() + 2;
        let direct = children
            .create_or_first(&parent, label("child"), Attributes::new())
            .await
            .unwrap();
        assert_eq!(numeric_key(&direct), numeric_key(&child));
        assert_eq!(direct.get_attribute("owner_id"), parent.get_key());
        assert_eq!(
            direct.get_attribute("subject_type"),
            Some(&Value::from("upserted"))
        );
        let through_recovery_line = line!() + 2;
        let recovered = through
            .create_or_first(&parent, label("through"), through_values.clone())
            .await
            .unwrap();
        assert_eq!(numeric_key(&recovered), numeric_key(&expected_through));
        assert_eq!(recovered.get_attribute("subject_id"), middle.get_key());
        let outside_line = line!() + 2;
        let outside = through
            .create_or_first(&stranger, label("through"), through_values)
            .await;
        assert!(matches!(outside, Err(error) if error.is_unique_violation()));

        Response::json(
            http::StatusCode::OK,
            [
                (seed, 1),
                (create, 1),
                (first, 2),
                (update, 2),
                (quiet, 1),
                (batch, 2),
                (one, 1),
                (one_save, 1),
                (one_update, 2),
                (morph_many, 1),
                (morph_one, 1),
                (pivot, 2),
                (stranger_line, 1),
                (middle_line, 1),
                (through_seed_line, 1),
                (upsert_line, 1),
                (direct_recovery_line, 1),
                (through_recovery_line, 1),
                (outside_line, 1),
            ],
        )
    })
}

fn reverse_touch_callers(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::database::{
        Value,
        eloquent::{Attributes, Model as _, relations::BelongsTo},
        schema::Schema,
    };

    Box::pin(async {
        let table = "query_touch_owner_probe";
        Schema::create(table, |blueprint| {
            blueprint.id();
            blueprint.string("updated_at", None);
            blueprint.string("deleted_at", None);
        })
        .await
        .unwrap();
        let connection = Db::connection(None).unwrap();
        let original = "2000-01-01 00:00:00";
        let deleted = "2000-01-02 00:00:00";
        connection
            .table(table)
            .insert(&[Attributes::from([
                ("updated_at".into(), original.into()),
                ("deleted_at".into(), deleted.into()),
            ])])
            .await
            .unwrap();
        let mut child =
            RelatedWriteProbe::new_instance(Attributes::from([("owner_id".into(), 1i64.into())]))
                .unwrap();
        let owner = BelongsTo::<RelatedWriteProbe, TouchOwnerProbe>::new("owner_id", "id");
        let touch = line!() + 1;
        owner.touch(&child).await.unwrap();
        TouchOwnerProbe::without_touching(owner.touch(&child))
            .await
            .unwrap();
        child.set_attribute("owner_id", Value::Null);
        owner.touch(&child).await.unwrap();
        child.set_attribute("owner_id", 99i64);
        let missing = line!() + 1;
        owner.touch(&child).await.unwrap();
        let inspect = line!() + 1;
        let row = connection.table(table).first_row().await.unwrap().unwrap();
        assert!(matches!(row.get("updated_at"), Some(Value::Text(value)) if value != original));
        assert_eq!(row.get("deleted_at"), Some(&Value::from(deleted)));
        Response::json(
            http::StatusCode::OK,
            [(touch, 1), (missing, 1), (inspect, 1)],
        )
    })
}

fn pivot_callers(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::{
        database::{
            Value,
            eloquent::{Attributes, Model as _, relations::BelongsToMany},
        },
        model::{join_row, joined},
    };

    #[join_row(table = "query_pivot_probe")]
    struct ProbeJoin {
        label: Option<String>,
    }

    Box::pin(async {
        let connection = seed_relationship_source().await;
        connection
            .get_schema_builder()
            .create("query_pivot_probe", |table| {
                table.big_integer("owner_id");
                table.big_integer("related_id");
                table.string("label", None).nullable();
            })
            .await
            .unwrap();
        let relation = BelongsToMany::<PageProbe, PageProbe>::new(
            "query_pivot_probe",
            "owner_id",
            "related_id",
            "id",
            "id",
        );
        let parent = PageProbe::query_on(&connection)
            .find_or_fail(1)
            .await
            .unwrap();
        let first = [Value::Integer(2)];
        let second = [Value::Integer(3)];
        let attach = line!() + 1;
        relation.attach(&parent, &first).await.unwrap();
        let attrs = Attributes::from([("label".into(), "updated".into())]);
        let update = line!() + 2;
        let updated = relation
            .update_existing_pivot_or_fail(&parent, &first[0], attrs)
            .await
            .unwrap();
        assert_eq!(updated, 1);
        let sync = line!() + 1;
        let changes = relation.sync(&parent, &second).await.unwrap();
        assert_eq!(changes.attached, second);
        assert_eq!(changes.detached, first);
        let both = [Value::Integer(2), Value::Integer(3)];
        let toggle = line!() + 1;
        let changes = relation.toggle_or_fail(&parent, &both).await.unwrap();
        assert_eq!(changes.attached, first);
        assert_eq!(changes.detached, second);
        let detach = line!() + 2;
        let detached = relation
            .detach_or_fail(&parent, Some(&first))
            .await
            .unwrap();
        assert_eq!(detached, 1);

        let relation = relation.with_join_row::<ProbeJoin>().unwrap();
        let linked = joined!(ProbeJoin {
            label: "typed sync"
        });
        let desired = [(first[0].clone(), linked)];
        let typed_sync = line!() + 1;
        let changes = relation.sync(&parent, desired, true).await.unwrap();
        assert_eq!(changes.attached, first);

        let removed = joined!(ProbeJoin { label: "removed" });
        let added = joined!(ProbeJoin {
            label: "typed toggle"
        });
        let desired = [(first[0].clone(), removed), (second[0].clone(), added)];
        let typed_toggle = line!() + 1;
        let changes = relation.toggle(&parent, desired).await.unwrap();
        assert_eq!(changes.attached, second);
        assert_eq!(changes.detached, first);
        let typed_read = line!() + 1;
        let rows = relation.get(&parent).await.unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].join.label.as_deref(), Some("typed toggle"));
        Response::json(
            http::StatusCode::OK,
            json!([
                [attach, 1],
                [update, 1],
                [sync, 3],
                [toggle, 3],
                [detach, 1],
                [typed_sync, 2],
                [typed_toggle, 3],
                [typed_read, 1]
            ]),
        )
    })
}

fn query_callers(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use futures_util::TryStreamExt as _;
    Box::pin(async {
        let connection = Db::connection(None).unwrap();
        query_caller::register_nested_query(&connection);
        let facade = line!() + 1;
        let facade_query = Db::select("SELECT 71 AS facade_caller", &[]);
        let direct = line!() + 1;
        let direct_query = connection.select("SELECT 72 AS direct_caller", &[]);
        let (facade_rows, direct_rows) = tokio::join!(facade_query, direct_query);
        facade_rows.unwrap();
        direct_rows.unwrap();
        let builder = connection
            .table("telescope_entries")
            .select_raw("73 AS builder_caller", vec![]);
        let builder_line = line!() + 1;
        builder.get_rows().await.unwrap();
        let cursor = line!() + 1;
        let rows = connection.cursor("SELECT 74 AS cursor_caller", &[]);
        rows.try_collect::<Vec<_>>().await.unwrap();
        let mut transaction = Db::begin_transaction().await.unwrap();
        let transactional = line!() + 1;
        let rows = transaction.select("SELECT 75 AS transaction_caller", &[]);
        rows.await.unwrap();
        transaction.commit().await.unwrap();
        let outer = line!() + 1;
        let rows = connection.select("SELECT 77 AS outer_caller", &[]);
        rows.await.unwrap();
        Response::json(
            http::StatusCode::OK,
            json!({
                "facade_caller":facade, "direct_caller":direct, "builder_caller":builder_line,
                "cursor_caller":cursor, "transaction_caller":transactional, "outer_caller":outer,
            }),
        )
    })
}

fn query_alias_callers(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let db = Db::connection(None)?;
        let table = format!("{}alias_http_probe", db.get_table_prefix());
        db.unprepared(&format!("create table {table} (id bigint not null)"))
            .await?;
        let insert = format!("insert into {table} (id) values (4)");
        let update = format!("update {table} set id = 8");
        let select = format!("select id from {table}");
        let delete = format!("delete from {table}");

        let connection_insert = line!() + 1;
        db.insert(&insert, &[]).await?;
        let connection_update = line!() + 1;
        db.update(&update, &[]).await?;
        let connection_select = line!() + 1;
        db.scalar(&select, &[]).await?;
        let connection_delete = line!() + 1;
        db.delete(&delete, &[]).await?;

        let mut tx = db.begin().await?;
        let transaction_insert = line!() + 1;
        tx.insert(&insert, &[]).await?;
        let transaction_update = line!() + 1;
        tx.update(&update, &[]).await?;
        let transaction_select = line!() + 1;
        tx.scalar(&select, &[]).await?;
        let transaction_delete = line!() + 1;
        tx.delete(&delete, &[]).await?;
        tx.commit().await?;
        let expected = [
            connection_insert,
            connection_update,
            connection_select,
            connection_delete,
            transaction_insert,
            transaction_update,
            transaction_select,
            transaction_delete,
        ]
        .map(|line| (line, 1));
        Response::json(http::StatusCode::OK, json!(expected))
    })
}

#[tokio::test]
async fn query_watcher_attributes_connection_and_transaction_aliases_to_the_route() {
    assert_query_source_lines(
        "/api/query-alias-callers",
        "alias_http_probe",
        &["insert ", "update ", "select ", "delete "],
    )
    .await;
}

fn connection_diagnostic_callers(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let connection = Db::connection(None).unwrap();
        let version_line = line!() + 1;
        let version = connection.server_version();
        let count_line = line!() + 1;
        let count = connection.thread_count();
        let (version, count) = tokio::join!(version, count);
        assert!(!version.unwrap().is_empty());
        let mut expected = vec![(version_line, 1)];
        if connection.driver() == openrust::database::Driver::Sqlite {
            assert_eq!(count.unwrap(), None);
        } else {
            assert!(count.unwrap().unwrap() > 0);
            expected.push((count_line, 1));
        }
        Response::json(http::StatusCode::OK, expected)
    })
}

#[tokio::test]
async fn query_watcher_attributes_connection_diagnostics_to_the_public_entry() {
    assert_query_source_lines_matching("/api/connection-diagnostic-callers", |sql| {
        [
            "SELECT sqlite_version()",
            "SELECT version()",
            "SHOW GLOBAL STATUS LIKE 'Threads_connected'",
            "SELECT count(*) FROM pg_catalog.pg_stat_activity",
            "SELECT CAST(SERVERPROPERTY('ProductVersion')",
            "SELECT COUNT_BIG(*) FROM sys.dm_exec_sessions",
        ]
        .iter()
        .any(|prefix| sql.starts_with(prefix))
    })
    .await;
}

#[tokio::test]
async fn query_watcher_attributes_pagination_queries_to_the_public_entry() {
    assert_query_source_lines("/api/page-callers", "query_page_probe", &["select "]).await;
}

#[tokio::test]
async fn query_watcher_attributes_model_value_reads_to_the_public_entry() {
    assert_query_source_lines("/api/model-value-callers", "query_page_probe", &["select "]).await;
}

#[tokio::test]
async fn query_watcher_attributes_compound_query_branches_to_the_public_entry() {
    assert_query_source_lines(
        "/api/compound-query-callers",
        "query_page_probe",
        &["select ", "update ", "insert "],
    )
    .await;
}

#[tokio::test]
async fn query_watcher_attributes_direct_query_writes_to_the_public_entry() {
    assert_query_source_lines(
        "/api/direct-query-write-callers",
        "query_direct_write_probe",
        &["select ", "update ", "insert "],
    )
    .await;
}

#[tokio::test]
async fn query_watcher_attributes_collection_navigation_to_the_public_entry() {
    assert_query_source_lines(
        "/api/collection-navigation-callers",
        "query_page_probe",
        &["select "],
    )
    .await;
}

#[tokio::test]
async fn query_watcher_attributes_model_writes_to_the_public_entry() {
    assert_query_source_lines(
        "/api/model-write-callers",
        "query_page_probe",
        &["insert ", "update ", "delete "],
    )
    .await;
}

#[tokio::test]
async fn query_watcher_attributes_factory_inserts_to_the_public_entry() {
    assert_query_source_lines(
        "/api/factory-insert-callers",
        "query_page_probe",
        &["insert "],
    )
    .await;
}

#[tokio::test]
async fn query_watcher_attributes_factory_creates_to_the_public_entry() {
    assert_query_source_lines(
        "/api/factory-create-callers",
        "query_page_probe",
        &["insert "],
    )
    .await;
}

#[tokio::test]
async fn query_watcher_attributes_factory_states_to_the_public_entry() {
    assert_query_source_lines(
        "/api/factory-state-callers",
        "query_page_probe",
        &["insert "],
    )
    .await;
}

#[tokio::test]
async fn query_watcher_attributes_factory_lazy_writes_to_the_callback_definition() {
    assert_query_source_lines(
        "/api/factory-lazy-callers",
        "query_page_probe",
        &["insert "],
    )
    .await;
}

#[tokio::test]
async fn query_watcher_attributes_relationship_reads_to_the_public_entry() {
    assert_query_source_lines(
        "/api/relationship-callers",
        "query_page_probe",
        &["select "],
    )
    .await;
}

#[tokio::test]
async fn query_watcher_attributes_relationship_binding_to_the_public_entry() {
    assert_query_source_lines(
        "/api/relationship-binding-callers/2",
        "query_page_probe",
        &["select "],
    )
    .await;
}

#[tokio::test]
async fn query_watcher_attributes_relationship_identity_to_the_public_entry() {
    assert_query_source_lines("/api/relationship-identity-callers", "query_", &["select "]).await;
}

#[tokio::test]
async fn query_watcher_attributes_chunk_and_lazy_reads_across_polls() {
    assert_query_source_lines("/api/chunk-callers", "query_page_probe", &["select "]).await;
}

#[tokio::test]
async fn query_watcher_attributes_relationship_loading_to_the_public_entry() {
    assert_query_source_lines(
        "/api/relationship-load-callers",
        "query_page_probe",
        &["select "],
    )
    .await;
}

#[tokio::test]
async fn query_watcher_attributes_polymorphic_relationship_reads_to_the_public_entry() {
    assert_query_source_lines("/api/morph-callers", "query_page_probe", &["select "]).await;
}

#[tokio::test]
async fn query_watcher_attributes_polymorphic_type_discovery_to_the_public_entry() {
    assert_query_source_lines_matching("/api/morph-discovery-callers", |sql| {
        sql.starts_with("select distinct ")
            && sql.contains("subject_type")
            && sql.contains("query_related_write_probe")
    })
    .await;
}

#[tokio::test]
async fn query_watcher_attributes_relationship_writes_to_the_public_entry() {
    assert_query_source_lines(
        "/api/relationship-write-callers",
        "query_related_write_probe",
        &["select ", "insert ", "update "],
    )
    .await;
}

#[tokio::test]
async fn query_watcher_attributes_reverse_touch_to_the_public_entry() {
    assert_query_source_lines(
        "/api/reverse-touch-callers",
        "query_touch_owner_probe",
        &["select ", "update "],
    )
    .await;
}

#[tokio::test]
async fn query_watcher_attributes_pivot_writes_to_the_public_entry() {
    assert_query_source_lines(
        "/api/pivot-callers",
        "query_pivot_probe",
        &["select ", "insert ", "update ", "delete "],
    )
    .await;
}

fn schema_callers(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::database::schema::Schema;
    Box::pin(async {
        let table = "query_schema_probe";
        let create = line!() + 1;
        Schema::create(table, |blueprint| {
            blueprint.id();
            blueprint.string("label", None);
        })
        .await
        .unwrap();
        let mut schema = Schema::connection("test").unwrap();
        let exists = line!() + 1;
        assert!(schema.has_table(table).await.unwrap());
        let alter = line!() + 1;
        let altered = schema.table(table, |blueprint| {
            blueprint.string("direct", None).nullable();
        });
        altered.await.unwrap();
        let condition = line!() + 1;
        Schema::when_table_has_column(table, "label", |blueprint| {
            blueprint.string("added", None).nullable();
        })
        .await
        .unwrap();
        let absent = line!() + 1;
        Schema::when_table_doesnt_have_column(table, "added", |_| {
            panic!("added column should exist")
        })
        .await
        .unwrap();
        let foreign = line!() + 1;
        assert!(Schema::get_foreign_keys(table).await.unwrap().is_empty());
        let column = line!() + 1;
        assert!(schema.has_column(table, "direct").await.unwrap());
        let mut calls = vec![create, exists, alter, condition, absent, foreign, column];
        let connection = Db::connection(None).unwrap();
        let mut foreign_toggle = None;
        let mut type_cleanup = None;
        if connection.get_driver_name() == "pgsql" {
            let extension = line!() + 1;
            let ensured = schema.ensure_extension_exists("plpgsql", None);
            ensured.await.unwrap();
            calls.push(extension);

            connection
                .statement("create schema watcher_type_probe", &[])
                .await
                .unwrap();
            connection
                .statement(
                    "create type watcher_type_probe.sample as enum ('ready')",
                    &[],
                )
                .await
                .unwrap();
            let mut types = Schema::connection("type_probe").unwrap();
            let removed_types = line!() + 1;
            types.drop_all_types().await.unwrap();
            calls.push(removed_types);
            type_cleanup = Some(removed_types);
            let inspect_types = line!() + 1;
            let remaining = types.get_types(Some("watcher_type_probe"));
            assert!(remaining.await.unwrap().is_empty());
            calls.push(inspect_types);
            connection
                .statement("drop schema watcher_type_probe", &[])
                .await
                .unwrap();
        }
        if connection.get_driver_name() == "sqlite" {
            let rebuild = line!() + 1;
            Schema::table(table, |blueprint| {
                blueprint.text("direct").nullable().change();
            })
            .await
            .unwrap();
            calls.push(rebuild);
        }
        if matches!(connection.get_driver_name(), "sqlite" | "mysql" | "pgsql") {
            let outer = line!() + 1;
            let inner = Schema::without_foreign_key_constraints(|session| {
                Box::pin(async move {
                    let inner = line!() + 1;
                    let selected = session.select("select 42 as schema_callback_probe", &[]);
                    selected.await?;
                    Ok(inner)
                })
            })
            .await
            .unwrap();
            calls.extend([outer, inner]);
            foreign_toggle = Some(outer);
        }

        if matches!(connection.get_driver_name(), "sqlite" | "mysql") {
            let mut session = schema.session().await.unwrap();
            let mut temporary = session.get_schema_builder();
            let create = line!() + 1;
            let created = temporary.create("query_schema_probe_temporary", |blueprint| {
                blueprint.temporary();
                blueprint.id();
            });
            created.await.unwrap();
            let close = line!() + 1;
            session.close().await.unwrap();
            calls.extend([create, close]);
        }
        let drop = line!() + 1;
        Schema::drop_if_exists(table).await.unwrap();
        let removed = line!() + 1;
        assert!(!schema.has_table(table).await.unwrap());
        calls.extend([drop, removed]);
        Response::json(
            http::StatusCode::OK,
            json!((calls, foreign_toggle, type_cleanup)),
        )
    })
}

#[tokio::test]
async fn query_watcher_attributes_schema_queries_to_the_public_entry() {
    use openrust::contracts::foundation::Application as _;

    let mut app = application();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    if std::env::var("TELESCOPE_TEST_DRIVER").as_deref() == Ok("pgsql") {
        app.app()
            .config()
            .unwrap()
            .set(
                "database.connections.type_probe",
                json!({"driver":"pgsql","url":std::env::var("TEST_POSTGRES_URL").unwrap(),
                   "search_path":["watcher_type_probe"]}),
            )
            .unwrap();
    }
    QueryWatcher::new(
        json!({"ignore_packages":false})
            .as_object()
            .unwrap()
            .clone(),
    )
    .register(app.app())
    .await
    .unwrap();
    let response = app.get("/api/schema-callers").await.unwrap();
    response.assert_ok();
    let (expected, foreign_toggle, type_cleanup) = response
        .try_json::<(Vec<u64>, Option<u64>, Option<u64>)>()
        .unwrap();
    let repository = app.app().make::<DatabaseEntriesRepository>().await.unwrap();
    let entries = repository
        .get(Some(EntryType::Query), EntryQueryOptions::default())
        .await
        .unwrap();
    let mut actual = std::collections::BTreeMap::new();
    for entry in entries {
        let sql = entry.content["sql"].as_str().unwrap();
        if sql.contains("query_schema_probe")
            || sql.contains("schema_callback_probe")
            || sql.starts_with("create extension if not exists ")
            || sql.contains("as type_catalog")
            || sql.starts_with("drop type ")
            || sql.starts_with("pragma foreign_keys =")
            || sql.starts_with("set session foreign_key_checks =")
            || sql.starts_with("set constraints all ")
        {
            assert_eq!(entry.content["file"], file!(), "{sql}");
            *actual
                .entry(entry.content["line"].as_u64().unwrap())
                .or_insert(0) += 1;
        }
    }
    if let Some(line) = foreign_toggle {
        assert_eq!(actual.get(&line), Some(&2));
    }
    if let Some(line) = type_cleanup {
        assert_eq!(actual.get(&line), Some(&2));
    }
    assert_eq!(actual.keys().copied().collect::<Vec<_>>(), expected);
}

fn pgsql_constraint_callers(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let connection = Db::connection(None).unwrap();
        assert_eq!(connection.get_driver_name(), "pgsql");
        let fixture = &uuid::Uuid::now_v7().simple().to_string()[24..];
        let parents = format!("pg_parents_{fixture}");
        let children = format!("pg_children_{fixture}");
        let immediate = format!("pg_immediate_{fixture}");
        connection
            .statement(&format!("create table {parents} (id int primary key)"), &[])
            .await
            .unwrap();
        for (name, mode) in [
            (&children, "deferrable initially immediate"),
            (&immediate, "not deferrable"),
        ] {
            connection
                .statement(
                    &format!("create table {name} (id int primary key, parent int references {parents}(id) {mode})"),
                    &[],
                )
                .await
                .unwrap();
        }
        let outside = {
            let sql = format!("insert into {children} values (3, 44)");
            openrust::database::schema::Schema::without_foreign_key_constraints(|session| {
                Box::pin(async move { session.statement(&sql, &[]).await })
            })
            .await
        };
        assert!(
            matches!(outside, Err(error) if error.as_server_error().and_then(|e| e.code.as_deref()) == Some("23503"))
        );
        let success_parents = parents.clone();
        let success_children = children.clone();
        let (scope, insert) = connection
            .transaction_boxed(
                move |transaction| {
                    let (parents, children) = (success_parents.clone(), success_children.clone());
                    Box::pin(async move {
                        let scope = line!() + 2;
                        let insert = transaction
                            .without_foreign_key_constraints(|transaction| {
                                Box::pin(async move {
                                    let sql = format!(
                                        "insert into {children} values (1, 42) /* deferred */"
                                    );
                                    let insert = line!() + 1;
                                    let saved = transaction.statement(&sql, &[]);
                                    saved.await?;
                                    transaction
                                        .statement(
                                            &format!("insert into {parents} values (42)"),
                                            &[],
                                        )
                                        .await?;
                                    Ok(insert)
                                })
                            })
                            .await?;
                        Ok((scope, insert))
                    })
                },
                1,
            )
            .await
            .unwrap();
        for table in [&children, &immediate] {
            let expected = format!("insert into {table} values (2, 43)");
            let result = connection
                .transaction_boxed(
                    move |transaction| {
                        let sql = expected.clone();
                        Box::pin(async move {
                            transaction
                                .without_foreign_key_constraints(|transaction| {
                                    Box::pin(async move {
                                        transaction.statement(&sql, &[]).await?;
                                        Ok(())
                                    })
                                })
                                .await
                        })
                    },
                    1,
                )
                .await;
            assert!(
                matches!(result, Err(error) if error.as_server_error().and_then(|e| e.code.as_deref()) == Some("23503"))
            );
        }
        for (table, count) in [(&children, 1), (&immediate, 0)] {
            assert_eq!(
                connection
                    .scalar(&format!("select count(*) from {table}"), &[])
                    .await
                    .unwrap(),
                openrust::database::Value::Integer(count)
            );
        }
        Response::json(http::StatusCode::OK, json!([scope, insert]))
    })
}

#[tokio::test]
async fn query_watcher_attributes_postgres_constraint_timing_in_transaction() {
    if std::env::var("TELESCOPE_TEST_DRIVER").as_deref() != Ok("pgsql") {
        return;
    }
    let mut app = application();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    QueryWatcher::new(
        json!({"ignore_packages":false})
            .as_object()
            .unwrap()
            .clone(),
    )
    .register(app.app())
    .await
    .unwrap();
    let response = app.get("/api/pgsql-constraint-callers").await.unwrap();
    response.assert_ok();
    let [scope, insert] = response.try_json::<[u64; 2]>().unwrap();
    let repository = app.app().make::<DatabaseEntriesRepository>().await.unwrap();
    let entries = repository
        .get(Some(EntryType::Query), EntryQueryOptions::default())
        .await
        .unwrap();
    let timing: std::collections::BTreeSet<_> = entries
        .iter()
        .filter_map(|entry| {
            let content = &entry.content;
            (content["line"] == scope).then(|| {
                assert_eq!(content["file"], file!());
                content["sql"].as_str().unwrap()
            })
        })
        .collect();
    assert_eq!(
        timing,
        [
            "set constraints all deferred",
            "set constraints all immediate"
        ]
        .into()
    );
    let query = entries
        .iter()
        .find(|entry| {
            entry.content["sql"]
                .as_str()
                .unwrap()
                .contains("/* deferred */")
        })
        .unwrap();
    assert_eq!(query.content["file"], file!());
    assert_eq!(query.content["line"], insert);
}

fn pgsql_extension_caller(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let mut schema = openrust::database::schema::Schema::connection("test").unwrap();
        let registration = schema.ensure_extension_exists("plpgsql", None);
        let line = line!() - 1;
        registration.await.unwrap();
        Response::json(http::StatusCode::OK, json!(line))
    })
}

#[tokio::test]
async fn query_watcher_attributes_postgres_extension_ddl_to_the_public_entry() {
    if std::env::var("TELESCOPE_TEST_DRIVER").as_deref() != Ok("pgsql") {
        return;
    }
    let mut app = application();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    QueryWatcher::new(
        json!({"ignore_packages":false})
            .as_object()
            .unwrap()
            .clone(),
    )
    .register(app.app())
    .await
    .unwrap();
    let response = app.get("/api/pgsql-extension-caller").await.unwrap();
    response.assert_ok();
    let line = response.try_json::<u32>().unwrap();
    let repository = app.app().make::<DatabaseEntriesRepository>().await.unwrap();
    let entries = repository
        .get(Some(EntryType::Query), EntryQueryOptions::default())
        .await
        .unwrap();
    let entry = entries
        .iter()
        .find(|entry| entry.content["sql"] == "create extension if not exists \"plpgsql\"")
        .expect("应记录 PostgreSQL 扩展 DDL");
    assert_eq!(entry.content["file"], file!());
    assert_eq!(entry.content["line"], line);
}

fn mysql_schema_cleanup(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::database::schema::Schema;
    Box::pin(async {
        let mut schema = Schema::connection("cleanup").unwrap();
        let database = schema.get_current_schema_name().to_owned();
        assert!(database.starts_with("query_cleanup_"));
        Schema::create_database(&database).await.unwrap();
        let connection = Db::connection(Some("cleanup")).unwrap();
        connection
            .statement("create table parent (id int primary key)", &[])
            .await
            .unwrap();
        connection
            .statement(
                "create table child (owner int, foreign key (owner) references parent(id))",
                &[],
            )
            .await
            .unwrap();
        connection
            .statement("create view active_parents as select id from parent", &[])
            .await
            .unwrap();
        let views = line!() + 1;
        schema.drop_all_views().await.unwrap();
        let empty_views = line!() + 1;
        schema.drop_all_views().await.unwrap();
        let tables = line!() + 1;
        schema.drop_all_tables().await.unwrap();
        let empty_tables = line!() + 1;
        schema.drop_all_tables().await.unwrap();
        assert!(schema.get_tables(Some(&database)).await.unwrap().is_empty());
        assert!(schema.get_views(Some(&database)).await.unwrap().is_empty());
        let checks = connection
            .scalar("select @@foreign_key_checks", &[])
            .await
            .unwrap();
        assert!(matches!(
            checks,
            openrust::database::Value::Integer(1) | openrust::database::Value::Unsigned(1)
        ));
        Schema::drop_database_if_exists(&database).await.unwrap();
        Response::json(
            http::StatusCode::OK,
            json!([views, empty_views, tables, empty_tables]),
        )
    })
}

#[tokio::test]
async fn query_watcher_observes_mysql_bulk_schema_cleanup() {
    use openrust::contracts::foundation::Application as _;
    if std::env::var("TELESCOPE_TEST_DRIVER").as_deref() != Ok("mysql") {
        return;
    }
    assert_eq!(std::env::var("REQUIRE_MYSQL").as_deref(), Ok("1"));
    let url = std::env::var("TEST_MYSQL_URL").unwrap();
    let server = url.strip_suffix("/acceptance_fixture").unwrap();
    let database = format!("query_cleanup_{}", uuid::Uuid::now_v7().simple());
    let mut app = application();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.app()
        .config()
        .unwrap()
        .set(
            "database.connections.cleanup",
            json!({"driver":"mysql","url":format!("{server}/{database}")}),
        )
        .unwrap();
    QueryWatcher::new(
        json!({"ignore_packages":false})
            .as_object()
            .unwrap()
            .clone(),
    )
    .register(app.app())
    .await
    .unwrap();
    let response = app.get("/api/mysql-schema-cleanup").await.unwrap();
    response.assert_ok();
    let [views, empty_views, tables, empty_tables] = response.try_json::<[u64; 4]>().unwrap();
    let repository = app.app().make::<DatabaseEntriesRepository>().await.unwrap();
    let entries = repository
        .get(Some(EntryType::Query), EntryQueryOptions::default())
        .await
        .unwrap();
    let mut actual = std::collections::BTreeMap::new();
    for entry in &entries {
        let content = &entry.content;
        let line = content["line"].as_u64().unwrap_or_default();
        if [views, empty_views, tables, empty_tables].contains(&line) {
            assert_eq!(content["file"], file!());
            actual
                .entry(line)
                .or_insert_with(Vec::new)
                .push(content["sql"].as_str().unwrap());
        }
    }
    for (line, expected) in [
        (views, &["information_schema.views", "drop view"][..]),
        (empty_views, &["information_schema.views"][..]),
        (
            tables,
            &[
                "information_schema.tables",
                "foreign_key_checks = 0",
                "drop table",
                "foreign_key_checks = 1",
            ][..],
        ),
        (empty_tables, &["information_schema.tables"][..]),
    ] {
        let statements = actual
            .get(&line)
            .unwrap_or_else(|| panic!("缺少 {line} 的 SQL 采集结果"));
        assert_eq!(statements.len(), expected.len(), "{statements:?}");
        for pattern in expected {
            assert!(
                statements.iter().any(|sql| sql.contains(pattern)),
                "{statements:?}"
            );
        }
    }
}

async fn assert_query_source_lines(path: &str, table: &str, statements: &[&str]) {
    assert_query_source_lines_matching(path, |sql| {
        statements.iter().any(|verb| sql.starts_with(verb)) && sql.contains(table)
    })
    .await;
}

async fn assert_query_source_lines_matching(path: &str, matches_sql: impl Fn(&str) -> bool) {
    let mut app = application();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    QueryWatcher::new(
        json!({"ignore_packages":false})
            .as_object()
            .unwrap()
            .clone(),
    )
    .register(app.app())
    .await
    .unwrap();

    let response = app.get(path).await.unwrap();
    response.assert_ok();
    let expected = response.try_json::<Vec<(u64, usize)>>().unwrap();
    let repository = app.app().make::<DatabaseEntriesRepository>().await.unwrap();
    let entries = repository
        .get(Some(EntryType::Query), EntryQueryOptions::default())
        .await
        .unwrap();
    let mut actual = std::collections::BTreeMap::new();
    for entry in entries
        .iter()
        .filter(|entry| matches_sql(entry.content["sql"].as_str().unwrap()))
    {
        assert_eq!(entry.content["file"], file!());
        *actual
            .entry(entry.content["line"].as_u64().unwrap())
            .or_insert(0) += 1;
    }
    assert_eq!(actual, expected.into_iter().collect());
}

fn gate_callers(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::{
        auth::access::Response as Decision, contracts::auth::access::Gate as GateContract,
        support::facades::Gate,
    };

    Box::pin(async move {
        for ability in ["facade", "direct", "contract", "batch", "hidden"] {
            Gate::define_guest(ability, |_, _| Box::pin(async { Ok(Decision::from(true)) }))?;
        }
        let facade = line!() + 1;
        assert!(Gate::allows(request, "facade", &[]).await?);
        let gate = Gate::for_user(None)?;
        let direct = line!() + 1;
        assert!(gate.allows("direct", &[]).await?);
        let contract: &dyn GateContract = &gate;
        let dynamic = line!() + 1;
        assert!(contract.allows("contract", &[]).await?);
        let batch = line!() + 1;
        assert!(gate.check(&["batch", "hidden"], &[]).await?);
        Response::json(
            http::StatusCode::OK,
            json!({"facade":facade,"direct":direct,"contract":dynamic,"batch":batch}),
        )
    })
}

fn gate_outer_callers(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::{auth::access::Response as Decision, support::facades::Gate};

    Box::pin(async {
        for ability in ["inner", "sibling"] {
            Gate::define_guest(ability, |_, _| Box::pin(async { Ok(Decision::from(true)) }))?;
        }
        Gate::define_guest("outer", |_, _| {
            Box::pin(async {
                tokio::task::yield_now().await;
                gate_caller::allows("inner").await.map(Decision::from)
            })
        })?;
        let gate = Gate::for_user(None)?;
        let caller = line!() + 1;
        let outer = gate.allows("outer", &[]);
        let (outer, sibling) = tokio::join!(outer, gate_caller::allows("sibling"));
        assert!(outer? && sibling?);
        Response::json(http::StatusCode::OK, caller)
    })
}

fn scoped_callers(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::{auth::access::Response as Decision, support::facades::Gate};

    Box::pin(async {
        for ability in ["scoped", "sibling"] {
            Gate::define_guest(ability, |_, _| {
                Box::pin(async {
                    tokio::task::yield_now().await;
                    Ok(Decision::from(true))
                })
            })?;
        }
        let gate = Gate::for_user(None)?;
        let gate_line = line!() + 1;
        let gate_future = gate.with_caller(gate_caller::allows("scoped"));
        let query_line = line!() + 1;
        let query_future = Db::with_caller(query_caller::select("SELECT 81 AS scoped_query_probe"));
        let (scoped, sibling, _, _) = tokio::join!(
            gate_future,
            gate_caller::allows("sibling"),
            query_future,
            query_caller::select("SELECT 82 AS sibling_query_probe"),
        );
        assert!(scoped? && sibling?);
        Response::json(
            http::StatusCode::OK,
            json!({"gate": gate_line, "query": query_line}),
        )
    })
}

#[tokio::test]
async fn watcher_callers_can_cross_async_wrappers_without_leaking_to_siblings() {
    let mut app = application();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let config = json!({
        "ignore_packages": false,
        "ignore_paths": ["support/gate_caller.rs", "support/query_caller.rs"],
    });
    let config = config.as_object().unwrap();
    GateWatcher::new(config.clone())
        .register(app.app())
        .await
        .unwrap();
    QueryWatcher::new(config.clone())
        .register(app.app())
        .await
        .unwrap();

    let response = app.get("/api/scoped-callers").await.unwrap();
    response.assert_ok();
    let expected = response.json();
    let repository = app.app().make::<DatabaseEntriesRepository>().await.unwrap();
    let gates = repository
        .get(Some(EntryType::Gate), EntryQueryOptions::default())
        .await
        .unwrap();
    assert_eq!(gates.len(), 2);
    for gate in &gates {
        assert_eq!(gate.content["result"], "allowed");
        match gate.content["ability"].as_str().unwrap() {
            "scoped" => {
                assert_eq!(gate.content["file"], file!());
                assert_eq!(gate.content["line"], expected["gate"]);
            }
            "sibling" => {
                assert!(gate.content["file"].is_null());
                assert!(gate.content["line"].is_null());
            }
            ability => panic!("未预期的授权能力 {ability}"),
        }
    }
    let queries = repository
        .get(Some(EntryType::Query), EntryQueryOptions::default())
        .await
        .unwrap();
    let probes: Vec<_> = queries
        .iter()
        .filter(|entry| {
            entry.content["sql"]
                .as_str()
                .unwrap()
                .ends_with("_query_probe")
        })
        .collect();
    assert_eq!(probes.len(), 1);
    assert!(
        probes[0].content["sql"]
            .as_str()
            .unwrap()
            .ends_with("scoped_query_probe")
    );
    assert_eq!(probes[0].content["file"], file!());
    assert_eq!(probes[0].content["line"], expected["query"]);
}

fn handler(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        Db::connection(None)
            .unwrap()
            .select("SELECT 42 AS answer", &[])
            .await
            .unwrap();
        for name in [
            "Application\\Visible",
            "OpenRust\\Visible",
            "OpenRust\\Ignored",
        ] {
            Events::dispatch(Probe(name)).await.unwrap();
        }
        Ok(Response::from("observed"))
    })
}
fn application() -> TestApp {
    let app = TestApp::create(|builder| builder
        .with_config(|base, _| Ok(std::collections::BTreeMap::from([
            ("app".into(), json!({"env":"testing","locale":"en"})),
            ("auth".into(), json!({"defaults":{"guard":"gate-source"},"guards":{"gate-source":{"driver":"gate-source"}}})),
            ("database".into(), json!({"default":"test","connections":{"test":database_config(base)}})),
            ("cache".into(),json!({"default":"file","stores":{"file":{"driver":"file","path":base.join("cache"),"lock_path":base.join("locks")}}})),
            ("telescope".into(),json!({"watchers":{"QueryWatcher":false,"EventWatcher":false,"GateWatcher":false,"RequestWatcher":{"size_limit":1},"ClientRequestWatcher":true}})),
        ])))
        .with_providers(vec![Box::new(TelescopeServiceProvider)])
        .with_route_files(Routing::default().api(routes).api(relationship_binding_routes))
    ).unwrap();
    std::fs::write(app.root().join("watchers.sqlite"), []).unwrap();
    app
}

#[tokio::test]
async fn gate_watcher_falls_back_to_the_outer_authorization_in_the_same_future() {
    for ignore_wrapper in [false, true] {
        let mut app = application();
        app.artisan(["migrate", "--force"])
            .await
            .assert_successful();
        let ignore_paths = if ignore_wrapper {
            json!(["support/gate_caller.rs"])
        } else {
            json!([])
        };
        GateWatcher::new(
            json!({"ignore_packages": false, "ignore_paths": ignore_paths})
                .as_object()
                .unwrap()
                .clone(),
        )
        .register(app.app())
        .await
        .unwrap();
        let response = app.get("/api/gate-outer-callers").await.unwrap();
        response.assert_ok();
        let outer_line = response.try_json::<u64>().unwrap();
        let repository = app.app().make::<DatabaseEntriesRepository>().await.unwrap();
        let entries = repository
            .get(Some(EntryType::Gate), EntryQueryOptions::default())
            .await
            .unwrap();
        assert_eq!(entries.len(), 3);
        let mut abilities = std::collections::BTreeSet::new();
        for entry in &entries {
            assert_eq!(entry.content["result"], "allowed");
            let ability = entry.content["ability"].as_str().unwrap();
            assert!(abilities.insert(ability));
            match ability {
                "outer" => {
                    assert_eq!(entry.content["file"], file!());
                    assert_eq!(entry.content["line"], outer_line);
                }
                "inner" if ignore_wrapper => {
                    assert_eq!(entry.content["file"], file!());
                    assert_eq!(entry.content["line"], outer_line);
                }
                "sibling" if ignore_wrapper => {
                    assert!(entry.content["file"].is_null());
                    assert!(entry.content["line"].is_null());
                }
                "inner" | "sibling" => {
                    assert!(
                        entry.content["file"]
                            .as_str()
                            .unwrap()
                            .replace('\\', "/")
                            .ends_with("support/gate_caller.rs")
                    );
                    assert!(entry.content["line"].as_u64().unwrap() > 0);
                }
                ability => panic!("未预期的授权能力 {ability}"),
            }
        }
        repository.clear().await.unwrap();
    }
}

#[tokio::test]
async fn gate_watcher_preserves_public_callers_and_clears_filtered_sources() {
    for (ignore_packages, ignore_paths, visible) in [
        (false, json!([]), true),
        (false, json!(["tests\\watchers.rs"]), false),
        (true, json!([]), false),
    ] {
        let mut app = application();
        app.artisan(["migrate", "--force"])
            .await
            .assert_successful();
        app.app()
            .make::<openrust::auth::AuthManager>()
            .await
            .unwrap()
            .via_request("gate-source", |_| Box::pin(async { Ok(None) }));
        GateWatcher::new(
            json!({
                "ignore_packages":ignore_packages,
                "ignore_paths":ignore_paths,
                "ignore_abilities":["hidden"],
            })
            .as_object()
            .unwrap()
            .clone(),
        )
        .register(app.app())
        .await
        .unwrap();
        let response = app.get("/api/gate-callers").await.unwrap();
        response.assert_ok();
        let expected = response.json();
        let repository = app.app().make::<DatabaseEntriesRepository>().await.unwrap();
        let entries = repository
            .get(Some(EntryType::Gate), EntryQueryOptions::default())
            .await
            .unwrap();
        assert_eq!(entries.len(), 4);
        for entry in entries {
            let ability = entry.content["ability"].as_str().unwrap();
            assert!(expected.get(ability).is_some());
            assert_eq!(entry.content["result"], "allowed");
            if visible {
                assert_eq!(entry.content["file"], file!());
                assert_eq!(entry.content["line"], expected[ability]);
            } else {
                assert!(entry.content["file"].is_null());
                assert!(entry.content["line"].is_null());
            }
        }
        repository.clear().await.unwrap();
    }
}
struct QueryTransactionService(openrust::database::Connection);

impl openrust::database::TransactionalService for QueryTransactionService {
    fn connection(&self) -> openrust::database::DatabaseResult<openrust::database::Connection> {
        Ok(self.0.clone())
    }
}

fn transaction_callers(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::database::TransactionalService;

    Box::pin(async {
        let facade_line = line!() + 1;
        Db::transaction(
            |transaction| {
                Box::pin(query_caller::select_in_transaction(
                    transaction,
                    "select 1 as facade_transaction_probe",
                ))
            },
            1,
        )
        .await?;
        let nested_line = Db::transaction(
            |transaction| {
                Box::pin(async {
                    let nested_line = line!() + 2;
                    transaction
                        .transaction(|nested| {
                            Box::pin(query_caller::select_in_transaction(
                                nested,
                                "select 2 as savepoint_transaction_probe",
                            ))
                        })
                        .await?;
                    Ok(nested_line)
                })
            },
            1,
        )
        .await?;
        let connection = Db::connection(None)?;
        let connection_line = line!() + 2;
        connection
            .transaction_boxed(
                |transaction| {
                    Box::pin(query_caller::select_in_transaction(
                        transaction,
                        "select 3 as connection_transaction_probe",
                    ))
                },
                1,
            )
            .await?;
        let service = QueryTransactionService(connection);
        let service_line = line!() + 2;
        service
            .transaction(
                |transaction| {
                    Box::pin(query_caller::select_in_transaction(
                        transaction,
                        "select 5 as service_transaction_probe",
                    ))
                },
                1,
            )
            .await?;
        let adjacent_line = line!() + 1;
        Db::select("select 4 as adjacent_transaction_probe", &[]).await?;
        Response::json(
            openrust::http::StatusCode::OK,
            json!({
                "facade_transaction_probe": facade_line,
                "savepoint_transaction_probe": nested_line,
                "connection_transaction_probe": connection_line,
                "service_transaction_probe": service_line,
                "adjacent_transaction_probe": adjacent_line,
            }),
        )
    })
}

#[tokio::test]
async fn query_watcher_falls_back_to_public_transaction_and_savepoint_callers() {
    let mut app = application();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    QueryWatcher::new(
        json!({
            "ignore_packages": false,
            "ignore_paths": ["support/query_caller.rs"],
        })
        .as_object()
        .unwrap()
        .clone(),
    )
    .register(app.app())
    .await
    .unwrap();
    let response = app.get("/api/transaction-callers").await.unwrap();
    response.assert_ok();
    let expected = response.json();
    let repository = app.app().make::<DatabaseEntriesRepository>().await.unwrap();
    let entries = repository
        .get(Some(EntryType::Query), EntryQueryOptions::default())
        .await
        .unwrap();
    let queries = entries
        .iter()
        .filter(|entry| {
            entry.content["sql"]
                .as_str()
                .is_some_and(|sql| sql.contains("_transaction_probe"))
        })
        .collect::<Vec<_>>();
    assert_eq!(
        queries.len(),
        5,
        "{:?}",
        queries
            .iter()
            .map(|entry| &entry.content)
            .collect::<Vec<_>>()
    );
    for entry in queries {
        let sql = entry.content["sql"].as_str().unwrap();
        let marker = sql.split_whitespace().last().unwrap();
        assert_eq!(entry.content["file"], file!());
        assert_eq!(entry.content["line"], expected[marker], "{marker}");
    }
}

#[tokio::test]
async fn query_watcher_uses_the_nearest_eligible_entry_across_nested_queries() {
    for (ignore_packages, ignore_paths, inner_skipped) in [
        (false, json!([]), false),
        (false, json!(["support/query_caller.rs"]), true),
        (true, json!([]), false),
    ] {
        let mut app = application();
        app.artisan(["migrate", "--force"])
            .await
            .assert_successful();
        QueryWatcher::new(
            json!({
                "ignore_packages":ignore_packages, "ignore_paths":ignore_paths, "slow":0,
            })
            .as_object()
            .unwrap()
            .clone(),
        )
        .register(app.app())
        .await
        .unwrap();
        let response = app.get("/api/query-callers").await.unwrap();
        response.assert_ok();
        let expected = response.json();
        let repository = app.app().make::<DatabaseEntriesRepository>().await.unwrap();
        let entries = repository
            .get(Some(EntryType::Query), EntryQueryOptions::default())
            .await
            .unwrap();
        let queries: Vec<_> = entries
            .iter()
            .filter(|entry| {
                entry.content["sql"]
                    .as_str()
                    .is_some_and(|sql| sql.contains("_caller"))
            })
            .collect();
        if ignore_packages {
            assert!(queries.is_empty());
        } else {
            assert_eq!(
                queries.len(),
                7,
                "{:?}",
                queries
                    .iter()
                    .map(|entry| &entry.content)
                    .collect::<Vec<_>>()
            );
            let expected = expected.as_object().unwrap();
            for entry in queries {
                let sql = entry.content["sql"].as_str().unwrap();
                if sql.contains("inner_caller") && !inner_skipped {
                    assert!(
                        entry.content["file"]
                            .as_str()
                            .unwrap()
                            .replace('\\', "/")
                            .ends_with("support/query_caller.rs")
                    );
                    assert!(entry.content["line"].as_u64().unwrap() > 0);
                } else {
                    assert_eq!(entry.content["file"], file!());
                    let line = if sql.contains("inner_caller") {
                        &expected["outer_caller"]
                    } else {
                        expected
                            .iter()
                            .find(|(marker, _)| sql.contains(marker.as_str()))
                            .unwrap()
                            .1
                    };
                    assert_eq!(&entry.content["line"], line);
                }
                assert_eq!(entry.content["slow"], true);
            }
        }
        repository.clear().await.unwrap();
    }
}

#[tokio::test]
async fn independent_watchers_use_own_options_and_framework_event_switch_is_application_local() {
    let mut app = application();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let repository = app.app().make::<DatabaseEntriesRepository>().await.unwrap();
    app.get("/api/watchers").await.unwrap().assert_ok();
    assert!(
        repository
            .get(Some(EntryType::Query), EntryQueryOptions::default())
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        repository
            .get(Some(EntryType::Event), EntryQueryOptions::default())
            .await
            .unwrap()
            .is_empty()
    );
    QueryWatcher::new(
        json!({"slow":0,"ignore_packages":false})
            .as_object()
            .unwrap()
            .clone(),
    )
    .register(app.app())
    .await
    .unwrap();
    EventWatcher::new(
        json!({"ignore":"OpenRust\\Ignored"})
            .as_object()
            .unwrap()
            .clone(),
    )
    .register(app.app())
    .await
    .unwrap();
    for enabled in [json!(false), json!(0), json!("0"), json!("")] {
        QueryWatcher::new(
            json!({"enabled":enabled,"ignore_packages":false})
                .as_object()
                .unwrap()
                .clone(),
        )
        .register(app.app())
        .await
        .unwrap();
    }
    app.get("/api/watchers").await.unwrap().assert_ok();
    let entries = repository
        .get(Some(EntryType::Event), EntryQueryOptions::default())
        .await
        .unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].content["name"], "Application\\Visible");
    let telescope = app.app().make::<Telescope>().await.unwrap();
    telescope
        .ignore_framework_events
        .store(false, std::sync::atomic::Ordering::Release);
    app.get("/api/watchers").await.unwrap().assert_ok();
    let entries = repository
        .get(Some(EntryType::Event), EntryQueryOptions::default())
        .await
        .unwrap();
    assert!(
        entries
            .iter()
            .any(|entry| entry.content["name"] == "OpenRust\\Visible")
    );
    assert!(
        entries
            .iter()
            .all(|entry| entry.content["name"] != "OpenRust\\Ignored")
    );
    let queries = repository
        .get(Some(EntryType::Query), EntryQueryOptions::default())
        .await
        .unwrap();
    assert_eq!(
        queries
            .iter()
            .filter(|entry| entry.content["sql"] == "SELECT 42 AS answer")
            .count(),
        2
    );
    assert!(queries.iter().all(|entry| entry.content["slow"] == true));
    let mut other = application();
    other.boot().await.unwrap();
    assert!(
        other
            .app()
            .make::<Telescope>()
            .await
            .unwrap()
            .ignore_framework_events
            .load(std::sync::atomic::Ordering::Acquire)
    );
}

fn response_handler(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        use http::{HeaderName, HeaderValue};
        use openrust::http::{Body, StatusCode};
        match request.trimmed_path() {
            "api/json" => Response::json(
                StatusCode::OK,
                json!({"secret":"hidden","nested":{"password":"hidden"},"actual":true,"meta":{"cleanup":{"receipt":"private-cleanup-receipt","id":"public-operation"}}}),
            ),
            "api/plain" => Ok(Response::from("好".repeat(999)).header(
                HeaderName::from_static("content-type"),
                HeaderValue::from_static("text/plain"),
            )),
            "api/boundary" => Ok(Response::from("好".repeat(1000)).header(
                HeaderName::from_static("content-type"),
                HeaderValue::from_static("text/plain"),
            )),
            "api/large" => Ok(Response::from("好".repeat(2000)).header(
                HeaderName::from_static("content-type"),
                HeaderValue::from_static("text/plain"),
            )),
            _ => Ok(Response::new((StatusCode::OK, Body::from("opaque")))),
        }
    })
}
#[tokio::test]
async fn request_observes_buffered_content_redaction_character_limits_and_route_metadata() {
    let mut app = application();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.app()
        .make::<Telescope>()
        .await
        .unwrap()
        .hide_response_parameters(&["secret", "nested.password"]);
    for path in ["/json", "/plain", "/boundary", "/large", "/opaque"] {
        app.call(
            http::Request::get(format!("/api{path}"))
                .header("x-operation-receipt", "private-cleanup-receipt")
                .body(openrust::http::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
        .assert_ok();
    }
    let entries = app
        .app()
        .make::<DatabaseEntriesRepository>()
        .await
        .unwrap()
        .get(Some(EntryType::Request), EntryQueryOptions::default())
        .await
        .unwrap();
    assert_eq!(entries.len(), 5);
    for entry in entries {
        assert_eq!(entry.content["headers"]["x-operation-receipt"], "********");
        assert!(
            !entry
                .content
                .to_string()
                .contains("private-cleanup-receipt")
        );
        assert!(
            entry.content["controller_action"]
                .as_str()
                .unwrap()
                .ends_with("response_handler")
        );
        assert!(entry.content["middleware"].is_array());
        match entry.content["uri"].as_str().unwrap() {
            "/api/json" => assert_eq!(
                entry.content["response"],
                json!({"secret":"********","nested":{"password":"********"},"actual":true,"meta":{"cleanup":{"receipt":"********","id":"public-operation"}}})
            ),
            "/api/plain" => assert_eq!(entry.content["response"], "好".repeat(999)),
            "/api/boundary" => assert_eq!(entry.content["response"], "好".repeat(1000)),
            "/api/large" => assert_eq!(entry.content["response"], "Purged By Telescope"),
            "/api/opaque" => assert_eq!(entry.content["response"], "Not Captured"),
            value => panic!("unexpected URI {value}"),
        }
    }
}

fn database_config(base: &std::path::Path) -> serde_json::Value {
    // 每个 TestApp 使用独立表前缀，避免共享验收库中的其他用例污染采集结果。
    let prefix = format!("w_{}_", &uuid::Uuid::now_v7().simple().to_string()[24..]);
    let mut connection = match std::env::var("TELESCOPE_TEST_DRIVER")
        .as_deref()
        .unwrap_or("sqlite")
    {
        "sqlite" => json!({"driver":"sqlite","database":base.join("watchers.sqlite")}),
        "pgsql" => {
            assert_eq!(std::env::var("REQUIRE_POSTGRES").as_deref(), Ok("1"));
            json!({"driver":"pgsql","url":std::env::var("TEST_POSTGRES_URL").unwrap()})
        }
        "mysql" => {
            assert_eq!(std::env::var("REQUIRE_MYSQL").as_deref(), Ok("1"));
            json!({"driver":"mysql","url":std::env::var("TEST_MYSQL_URL").unwrap()})
        }
        value => panic!("unsupported isolated driver {value}"),
    };
    connection["prefix"] = prefix.into();
    connection["prefix_indexes"] = true.into();
    connection
}

fn client_routes() -> Result<(), openrust::routing::RoutingError> {
    Route::get("/client/{mode}", client_handler)?;
    Ok(())
}
fn client_handler(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let url = format!("http://example.test/{}", request.route("mode").unwrap());
        let response = openrust::support::facades::Http::get(&url)
            .await
            .map_err(|error| HttpError::Internal {
                source: Box::new(error),
            })?;
        Ok(Response::from(response.status().as_u16().to_string()))
    })
}
#[tokio::test]
async fn client_watcher_handles_closed_streams_and_uses_character_kilobytes() {
    use openrust::http::client::{Factory, Response as ClientResponse};
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|base, _| {
                Ok(std::collections::BTreeMap::from([
                    ("app".into(), json!({"env":"testing","locale":"en"})),
                    (
                        "database".into(),
                        json!({"default":"test","connections":{"test":database_config(base)}}),
                    ),
                    (
                        "telescope".into(),
                        json!({"watchers":{"ClientRequestWatcher":{"size_limit":1}}}),
                    ),
                ]))
            })
            .with_providers(vec![Box::new(TelescopeServiceProvider)])
            .with_route_files(Routing::default().api(client_routes))
    })
    .unwrap();
    std::fs::write(app.root().join("watchers.sqlite"), []).unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let telescope = app.app().make::<Telescope>().await.unwrap();
    telescope.hide_response_parameters(&["secret"]);
    let client = app.app().make::<Factory>().await.unwrap();
    client.fake(|request| {
        Some(Ok(match request.url().path() {
            "/small" => ClientResponse::from_json(
                http::StatusCode::OK,
                &json!({"secret":"value","actual":true}),
            )
            .unwrap(),
            "/large" => ClientResponse::new(
                http::StatusCode::OK,
                [(
                    http::header::CONTENT_TYPE,
                    http::HeaderValue::from_static("text/plain"),
                )]
                .into_iter()
                .collect(),
                "好".repeat(1001).into_bytes(),
            ),
            _ => ClientResponse::new(
                http::StatusCode::OK,
                [(
                    http::HeaderName::from_static("x-close"),
                    http::HeaderValue::from_static("yes"),
                )]
                .into_iter()
                .collect(),
                b"closed",
            ),
        }))
    });
    client.global_response_middleware(|response| {
        if response.header("x-close").is_some() {
            response.close()?;
        }
        Ok(response)
    });
    for mode in ["small", "large", "closed"] {
        app.get(&format!("/api/client/{mode}"))
            .await
            .unwrap()
            .assert_ok();
    }
    let entries = app
        .app()
        .make::<DatabaseEntriesRepository>()
        .await
        .unwrap()
        .get(Some(EntryType::ClientRequest), EntryQueryOptions::default())
        .await
        .unwrap();
    assert_eq!(entries.len(), 3);
    for entry in entries {
        assert_eq!(
            entry.content.get("duration"),
            Some(&serde_json::Value::Null)
        );
        match entry.content["uri"].as_str().unwrap() {
            "http://example.test/small" => assert_eq!(
                entry.content["response"],
                json!({"secret":"********","actual":true})
            ),
            "http://example.test/large" => {
                assert_eq!(entry.content["response"], "Purged By Telescope")
            }
            "http://example.test/closed" => {
                assert_eq!(entry.content["response"], "Stream Response")
            }
            uri => panic!("unexpected URI {uri}"),
        }
    }
}

fn client_error_handler(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let file = tempfile::NamedTempFile::new().unwrap();
        let output = std::fs::OpenOptions::new()
            .write(true)
            .open(file.path())
            .unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                request.push(socket.read_u8().await.unwrap());
            }
            socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK")
                .await
                .unwrap();
        });
        let result = openrust::support::facades::Http::sink(output)
            .unwrap()
            .get(&url)
            .await;
        server.await.unwrap();
        let error = result.unwrap_err();
        assert!(matches!(error, openrust::http::client::Error::Event(_)));
        let mut source: &(dyn std::error::Error + 'static) = &error;
        while let Some(inner) = source.source() {
            source = inner;
        }
        assert!(source.downcast_ref::<std::io::Error>().is_some());
        Ok(Response::from("read error propagated"))
    })
}
#[tokio::test]
async fn client_watcher_propagates_unreadable_seekable_file_errors() {
    let mut app = application();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.get("/api/client-error")
        .await
        .unwrap()
        .assert_see_with_escape("read error propagated", true);
}
