use std::{
    collections::BTreeMap,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use openrust::{
    config::{ConfigError, Environment},
    console::{
        ArtisanCommand as Command, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output,
    },
    contracts::http::Kernel as _,
    database::{
        Connection, DatabaseError, DatabaseFuture, DatabaseResult, Db, QueryDecode, Value, Values,
        eloquent::{
            Collection, ModelMetadata, ModelState, NamedRelations, Observer, RelatedCollection,
            concerns::{ModelEvent, ModelEventResponse},
            factories::Factory,
            relations::{
                BelongsTo, BelongsToMany, ConstrainableRelation, HasMany, HasManyThrough,
                MorphTarget, MorphTo, MorphToMany, Relation as _,
            },
        },
        query::{Expression, col},
    },
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{HttpError, Json as ResponseJson},
    model::{
        Column, CreateMany, Faker, Fill, FoundOrCreated, IntoCreate, JoinRelation, JoinRow,
        JoinedCollection, Model, ModelList, Morph, MorphKey, MorphType, MorphedByMany, SyncChanges,
        create, factory, join_row, joined, model, morph, row, update,
    },
    numeric::Decimal,
    prelude::{MorphRelation as _, Relation as _},
    routing::Router,
    str::{Ulid, Uuid},
};

use futures_util::TryStreamExt as _;
use serde_json::{Value as Json, json};

#[model(table = "declared_writes")]
struct DeclaredWrite {
    id: i64,
    #[column("entry_title")]
    title: String,
    category: String,
    description: Option<String>,
    #[default]
    status: String,
    #[default]
    score: i64,
}

#[model(table = "declared_writes")]
struct WrongWriteResult {
    id: i64,
    #[column("entry_title")]
    title: String,
    category: String,
    #[default]
    status: i64,
}

#[model(table = "declared_writes")]
struct DecimalWrite {
    id: i64,
    amount: Decimal,
}

#[model(table = "stamped_writes")]
struct StampedWrite {
    id: i64,
    #[column("entry_label")]
    label: String,
    created_at: String,
    updated_at: String,
}

#[derive(
    Debug, Clone, Copy, Default, PartialEq, openrust::Newtype, serde::Serialize, serde::Deserialize,
)]
#[serde(transparent)]
struct Score(i64);

impl std::ops::Add for Score {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self(self.0 + other.0)
    }
}

#[model(table = "declared_writes")]
struct TypedCounterWrite {
    id: i64,
    score: Score,
}

#[derive(Fill)]
#[fills(DeclaredWrite)]
struct WriteInput {
    title: String,
    category: String,
}

#[derive(Default, Clone)]
struct WriteObserver(Arc<AtomicUsize>);

impl Observer<DeclaredWrite> for WriteObserver {
    const EVENTS: &'static [ModelEvent] = &[
        ModelEvent::Creating,
        ModelEvent::Created,
        ModelEvent::Updating,
        ModelEvent::Updated,
        ModelEvent::Deleting,
        ModelEvent::Deleted,
    ];

    fn creating<'a>(
        &'a self,
        model: &'a mut DeclaredWrite,
        connection: &'a Connection,
    ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
        Box::pin(async move {
            if model.title == "由观察者补全" {
                model.set_attribute("category", "observed");
            } else if model.title == "取消写入" {
                return Ok(ModelEventResponse::Cancel);
            }
            if matches!(model.title.as_str(), "创查并发命中" | "创查并发更新") {
                connection
                    .clone()
                    .outside_transaction()
                    .table("declared_writes")
                    .insert(&[BTreeMap::from([
                        ("entry_title".into(), model.title.clone().into()),
                        ("category".into(), "竞争记录".into()),
                    ])])
                    .await?;
            }
            Ok(ModelEventResponse::Continue)
        })
    }

    fn created<'a>(
        &'a self,
        model: &'a mut DeclaredWrite,
        _: &'a Connection,
    ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
        Box::pin(async {
            assert_eq!(model.status, "draft");
            if model.title == "创建后错误" {
                return Err(DatabaseError::InvalidQuery("创建后事件失败"));
            }
            self.0.fetch_add(1, Ordering::Relaxed);
            Ok(ModelEventResponse::Continue)
        })
    }

    fn updating<'a>(
        &'a self,
        model: &'a mut DeclaredWrite,
        _: &'a Connection,
    ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
        Box::pin(async {
            if model.category == "observer-counter" {
                assert_eq!(model.score, 25);
                model.score = 90;
            }
            Ok(ModelEventResponse::Continue)
        })
    }

    fn updated<'a>(
        &'a self,
        _: &'a mut DeclaredWrite,
        _: &'a Connection,
    ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
        Box::pin(async {
            self.0.fetch_add(1, Ordering::Relaxed);
            Ok(ModelEventResponse::Continue)
        })
    }

    fn deleting<'a>(
        &'a self,
        model: &'a mut DeclaredWrite,
        _: &'a Connection,
    ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
        Box::pin(async {
            match model.title.as_str() {
                "取消删除" => Ok(ModelEventResponse::Cancel),
                "禁止删除" => Err(DatabaseError::InvalidQuery("删除前事件失败")),
                _ => Ok(ModelEventResponse::Continue),
            }
        })
    }

    fn deleted<'a>(
        &'a self,
        _: &'a mut DeclaredWrite,
        _: &'a Connection,
    ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
        Box::pin(async {
            self.0.fetch_add(1, Ordering::Relaxed);
            Ok(ModelEventResponse::Continue)
        })
    }
}

async fn write_schema(connection: &Connection) -> DatabaseResult<()> {
    connection
        .get_schema_builder()
        .create("declared_writes", |table| {
            table.id();
            table.string("entry_title", 80).unique();
            table.string("category", 80);
            table.string("description", 80).nullable();
            table.string("status", 80).default("draft");
            table.big_integer("score").default(0);
            table.decimal("amount", 10, 2).default(0);
        })
        .await
}

async fn exercise_generated_writes(
    connection: &Connection,
    observer: &WriteObserver,
) -> DatabaseResult<()> {
    write_schema(connection).await?;
    connection.enable_query_log();
    connection.flush_query_log();
    let input = WriteInput {
        title: "表单标题".into(),
        category: "releases".into(),
    };
    drop(DeclaredWrite::create().fill(&input));
    assert!(matches!(DeclaredWrite::create().await,
        Err(DatabaseError::MissingModelColumns { columns, .. })
            if columns == ["entry_title", "category"]));
    assert!(connection.get_query_log().is_empty());
    assert!(matches!(
        DeclaredWrite::create()
            .title("取消写入")
            .category("news")
            .await,
        Err(DatabaseError::InvalidQuery("模型创建已被取消"))
    ));
    assert!(connection.get_query_log().is_empty());

    let mut post = DeclaredWrite::create()
        .fill(&input)
        .title("实际标题")
        .description("初始说明")
        .await?;
    assert!(post.id > 0 && post.state().exists() && post.state().was_recently_created());
    assert_eq!(post.get_connection_name(), Some(connection.get_name()));
    assert_eq!(post.status, "draft");
    assert_eq!(post.title, "实际标题");
    assert_eq!(post.category, input.category);
    assert_eq!(observer.0.load(Ordering::Relaxed), 1);
    let supplied = create!(DeclaredWrite {
        id: 900,
        title: "宏创建",
        ..&input
    })
    .await?;
    assert_eq!(supplied.id, 900);
    assert_eq!(supplied.status, "draft");
    let observed = DeclaredWrite::create().title("由观察者补全").await?;
    assert_eq!(observed.category, "observed");

    let mut quiet = DeclaredWrite::create()
        .title("安静创建")
        .category("news")
        .quietly()
        .await?;
    quiet.update().title("安静更新").quietly().await?;
    assert_eq!(observer.0.load(Ordering::Relaxed), 3);
    post.update().description(None::<String>).await?;
    assert_eq!(post.description, None);
    assert_eq!(observer.0.load(Ordering::Relaxed), 4);
    assert!(post.update().title("宏创建").await.is_err());
    assert_eq!(post.title, "实际标题");
    assert_eq!(post.description, None);
    assert_eq!(post.fresh().await?.unwrap().title, "实际标题");

    assert!(
        WrongWriteResult::create()
            .title("错误返回应回滚")
            .category("news")
            .await
            .is_err()
    );
    assert!(
        DeclaredWrite::query()
            .filter(DeclaredWrite::title.eq("错误返回应回滚"))
            .first()
            .await?
            .is_none()
    );
    let result: DatabaseResult<()> = connection
        .transaction_boxed(
            |_| {
                Box::pin(async {
                    DeclaredWrite::create()
                        .title("事务回滚")
                        .category("news")
                        .quietly()
                        .await?;
                    Err(DatabaseError::InvalidQuery("回滚验收"))
                })
            },
            1,
        )
        .await;
    assert!(matches!(
        result,
        Err(DatabaseError::InvalidQuery("回滚验收"))
    ));
    assert!(
        DeclaredWrite::query()
            .filter(DeclaredWrite::title.eq("事务回滚"))
            .first()
            .await?
            .is_none()
    );
    Box::pin(exercise_generated_mass_update(
        connection,
        post.id,
        supplied.id,
    ))
    .await?;
    assert_eq!(observer.0.load(Ordering::Relaxed), 4);
    Box::pin(exercise_update_macro(
        connection,
        observer,
        post.id,
        supplied.id,
    ))
    .await?;
    Box::pin(exercise_generated_rows(connection, observer)).await?;
    Box::pin(exercise_generated_create_many(connection, observer)).await?;
    Box::pin(exercise_declared_destroy(observer)).await?;
    Box::pin(exercise_declared_find_create(connection)).await?;
    Box::pin(exercise_declared_direct_update(observer)).await?;
    Box::pin(exercise_upsert_segments(connection)).await?;
    connection
        .get_schema_builder()
        .drop("declared_writes")
        .await
}

async fn exercise_upsert_segments(connection: &Connection) -> DatabaseResult<()> {
    let category = "初始";
    DeclaredWrite::upsert(
        row!([
            DeclaredWrite {
                title: "分段默认",
                category
            },
            DeclaredWrite {
                title: "分段显式",
                category,
                score: 18
            },
            DeclaredWrite {
                title: "分段末尾",
                category
            }
        ]),
        [DeclaredWrite::title],
        (DeclaredWrite::category, DeclaredWrite::score),
    )
    .await?;
    let row = |title: &str| DeclaredWrite::query().filter(DeclaredWrite::title.eq(title));
    assert_eq!(row("分段默认").first_or_fail().await?.score, 0);
    assert_eq!(row("分段显式").first_or_fail().await?.score, 18);
    assert_eq!(row("分段末尾").first_or_fail().await?.status, "draft");

    // 模拟部署期间部分列尚未迁移，只有最后一段写入会引用缺失列。
    connection
        .get_schema_builder()
        .table("declared_writes", |table| {
            table.drop_column(&["description"]);
        })
        .await?;
    let result = DeclaredWrite::upsert(
        row!([
            DeclaredWrite {
                title: "分段默认",
                category: "应回滚"
            },
            DeclaredWrite {
                title: "新增应回滚",
                category: "新增",
                score: 3
            },
            DeclaredWrite {
                title: "缺列",
                category: "失败",
                description: "未迁移"
            }
        ]),
        [DeclaredWrite::title],
        (DeclaredWrite::category,),
    )
    .await;
    assert!(result.is_err());
    assert!(
        connection
            .table("declared_writes")
            .r#where("entry_title", "=", "分段默认")
            .r#where("category", "=", "初始")
            .exists()
            .await?
    );
    assert!(
        !connection
            .table("declared_writes")
            .r#where("entry_title", "=", "新增应回滚")
            .exists()
            .await?
    );
    Ok(())
}

async fn exercise_declared_direct_update(observer: &WriteObserver) -> DatabaseResult<()> {
    let mut first = DeclaredWrite::create()
        .title("表达式原记录")
        .category("测试")
        .score(4)
        .await?;
    let second = DeclaredWrite::create()
        .title("表达式更新目标")
        .category("测试")
        .score(5)
        .await?;
    let first_id = first.id;
    let events = observer.0.load(Ordering::Relaxed);
    first.id = second.id;
    let _: () = first
        .update_values(openrust::database::values! { score: col("score") * 3 })
        .await?;
    assert_eq!(
        (first.id, first.title.as_str(), first.score),
        (second.id, "表达式更新目标", 15)
    );
    assert_eq!(DeclaredWrite::find_or_fail(first_id).await?.score, 4);
    assert_eq!(observer.0.load(Ordering::Relaxed), events);

    first.score = 99;
    assert!(
        first
            .update_values(openrust::database::values! { invalid_update_column: 1 })
            .await
            .is_err()
    );
    assert_eq!(first.score, 99);
    assert_eq!(DeclaredWrite::find_or_fail(second.id).await?.score, 15);
    first.update_values(Values::new()).await?;
    assert_eq!(first.score, 15);
    let mut stale = DeclaredWrite::find_or_fail(second.id).await?;
    assert!(
        first
            .update_if_version("score", 15, openrust::database::values! {category:"已更新"})
            .await?
    );
    assert_eq!(first.score, 16);
    assert!(
        !stale
            .update_if_version(
                "score",
                15,
                openrust::database::values! {category:"过期写入"}
            )
            .await?
    );
    assert_eq!(stale.score, 15);
    assert!(
        first
            .update_if_version("score", 16, openrust::database::values! {score:0})
            .await
            .is_err()
    );
    let saved = DeclaredWrite::find_or_fail(second.id).await?;
    assert_eq!((saved.score, saved.category.as_str()), (16, "已更新"));
    assert_eq!(observer.0.load(Ordering::Relaxed), events);
    Ok(())
}

async fn exercise_declared_find_create(connection: &Connection) -> DatabaseResult<()> {
    let condition = DeclaredWrite::title.eq("创查原始标题")
        & DeclaredWrite::description.is_null()
        & DeclaredWrite::category.eq("查询分类");
    let input = DeclaredWrite::create().category("创建分类");
    connection.flush_query_log();
    let pending = DeclaredWrite::first_or_create(condition, input);
    assert!(connection.get_query_log().is_empty());
    let created = pending.found_or_created().await?;
    assert!(matches!(&created, FoundOrCreated::Created(_)));
    assert_eq!(created.model().title, "创查原始标题");
    assert_eq!(created.model().description, None);
    assert_eq!(created.model().category, "创建分类");
    let original = created.into_model();

    let change = DeclaredWrite::create().category("不应写入的分类");
    connection.flush_query_log();
    assert!(matches!(
        DeclaredWrite::update_or_create(None::<openrust::database::query::Condition>, change,)
            .await,
        Err(openrust::database::DatabaseError::InvalidQuery(_))
    ));
    let category = openrust::database::eloquent::Attributes::from([(
        "category".into(),
        "不应写入的分类".into(),
    )]);
    assert!(matches!(
        DeclaredWrite::query()
            .update_or_create(Default::default(), category.clone())
            .await,
        Err(openrust::database::DatabaseError::InvalidQuery(_))
    ));
    assert!(connection.get_query_log().is_empty());
    let mut transaction = connection.begin_transaction().await?;
    assert!(matches!(
        DeclaredWrite::query()
            .update_or_create_in_transaction(&mut transaction, Default::default(), category)
            .await,
        Err(openrust::database::DatabaseError::InvalidQuery(_))
    ));
    transaction.rollback().await?;
    assert_eq!(
        DeclaredWrite::find_or_fail(original.id).await?.category,
        "创建分类"
    );
    let found_with_filter = DeclaredWrite::query()
        .filter(DeclaredWrite::id.eq(original.id))
        .update_or_create(
            Default::default(),
            openrust::database::eloquent::Attributes::new(),
        )
        .await?;
    assert_eq!(found_with_filter.id, original.id);

    let found = DeclaredWrite::first_or_create(
        DeclaredWrite::id.eq(original.id),
        DeclaredWrite::create().category("保留已有分类"),
    )
    .found_or_created()
    .await?;
    assert!(matches!(&found, FoundOrCreated::Found(_)));
    assert_eq!(found.model().category, "创建分类");
    let changed = DeclaredWrite::update_or_create(
        DeclaredWrite::title.eq("创查原始标题"),
        create!(DeclaredWrite {
            description: "仅更新显式输入",
            ..
        }),
    )
    .found_or_created()
    .await?;
    assert!(!changed.was_created());
    assert_eq!(changed.model().id, original.id);
    assert_eq!(changed.model().category, "创建分类");
    assert_eq!(
        changed.model().description.as_deref(),
        Some("仅更新显式输入")
    );

    let inserted = DeclaredWrite::update_or_create(
        DeclaredWrite::title.eq("创查缺失条目") & DeclaredWrite::category.eq("按条件创建"),
        DeclaredWrite::create(),
    )
    .await?;
    assert_eq!(inserted.title, "创查缺失条目");
    assert_eq!(inserted.category, "按条件创建");
    let conflicting = DeclaredWrite::first_or_create(
        DeclaredWrite::title.eq("创查无匹配项"),
        DeclaredWrite::create()
            .title(original.title.as_str())
            .category("冲突值"),
    )
    .await;
    assert!(
        matches!(&conflicting, Err(error) if error.is_unique_violation()),
        "{:?}",
        conflicting.as_ref().err()
    );

    // 分别结束两次创查持有的锁。MariaDB 快照冲突需要重试外层事务。
    for (update, continuation) in [(false, "查找冲突后继续写入"), (true, "更新冲突后继续写入")]
    {
        if connection.get_driver_name() == "sqlite" {
            verify_find_create_race(update, continuation).await?;
        } else {
            connection
                .transaction_boxed(
                    move |_| Box::pin(verify_find_create_race(update, continuation)),
                    if connection.get_driver_name() == "mariadb" {
                        2
                    } else {
                        1
                    },
                )
                .await?;
        }
        assert!(
            DeclaredWrite::first_where(DeclaredWrite::title.eq(continuation))
                .await?
                .is_some()
        );
    }
    Ok(())
}

async fn verify_find_create_race(update: bool, continuation: &str) -> DatabaseResult<()> {
    let (result, category) = if update {
        let category = "更新竞争记录";
        (
            DeclaredWrite::update_or_create(
                DeclaredWrite::title.eq("创查并发更新"),
                DeclaredWrite::create().category(category),
            )
            .found_or_created()
            .await?,
            category,
        )
    } else {
        (
            DeclaredWrite::first_or_create(
                DeclaredWrite::title.eq("创查并发命中"),
                DeclaredWrite::create().category("失去插入竞争"),
            )
            .found_or_created()
            .await?,
            "竞争记录",
        )
    };
    assert!(!result.was_created());
    assert_eq!(result.model().category, category);
    DeclaredWrite::create()
        .title(continuation)
        .category("恢复写入")
        .await?;
    Ok(())
}

async fn exercise_declared_destroy(observer: &WriteObserver) -> DatabaseResult<()> {
    let mut ids = Vec::new();
    for title in ["允许删除", "取消删除", "禁止删除"] {
        let model = DeclaredWrite::create()
            .title(title)
            .category("删除验证")
            .await?;
        ids.push(model.id);
    }
    let events = observer.0.load(Ordering::Relaxed);
    let keys = [ids[0], ids[0], ids[1], -1];
    assert_eq!(DeclaredWrite::destroy(keys.as_slice()).await?, 1);
    assert_eq!(DeclaredWrite::destroy(keys.as_slice()).await?, 0);
    assert_eq!(DeclaredWrite::destroy(core::iter::empty::<i64>()).await?, 0);
    assert!(matches!(
        DeclaredWrite::destroy([ids[2]]).await,
        Err(DatabaseError::InvalidQuery("删除前事件失败"))
    ));
    assert!(DeclaredWrite::find(ids[0]).await?.is_none());
    assert!(DeclaredWrite::find(ids[1]).await?.is_some());
    assert!(DeclaredWrite::find(ids[2]).await?.is_some());
    assert_eq!(observer.0.load(Ordering::Relaxed), events + 1);
    Ok(())
}

async fn exercise_generated_create_many(
    connection: &Connection,
    observer: &WriteObserver,
) -> DatabaseResult<()> {
    let input = WriteInput {
        title: "展开标题".into(),
        category: "创建表单".into(),
    };
    let before = observer.0.load(Ordering::Relaxed);
    connection.flush_query_log();
    let draft: CreateMany<DeclaredWrite> = create!([
        DeclaredWrite {
            title: "批量模型一",
            description: None,
            ..&input
        },
        DeclaredWrite {
            title: "批量模型二",
            category: "显式类别",
            ..&input
        },
    ]);
    assert!(connection.get_query_log().is_empty());
    let created = draft.await?;
    assert_eq!(created.len(), 2);
    assert_eq!(created[0].title, "批量模型一");
    assert_eq!(created[0].category, input.category);
    assert_eq!(created[0].description, None);
    assert_eq!(created[1].title, "批量模型二");
    assert_eq!(created[1].category, "显式类别");
    assert_ne!(created[0].id, created[1].id);
    assert!(created.iter().all(|model| model.state().exists()
        && model.state().was_recently_created()
        && model.status == "draft"));
    assert_eq!(observer.0.load(Ordering::Relaxed), before + 2);

    let quiet = create!([
        DeclaredWrite {
            title: "批量静默一",
            ..&input
        },
        DeclaredWrite {
            title: "批量静默二",
            ..&input
        },
    ])
    .quietly()
    .await?;
    assert_eq!(quiet.len(), 2);
    let single = create!(DeclaredWrite {
        title: "单条静默",
        ..&input
    })
    .description("追加列")
    .quietly()
    .await?;
    assert_eq!(single.description.as_deref(), Some("追加列"));
    assert_eq!(observer.0.load(Ordering::Relaxed), before + 2);

    let cancelled = create!([
        DeclaredWrite {
            title: "取消前创建",
            ..&input
        },
        DeclaredWrite {
            title: "取消写入",
            ..&input
        },
    ])
    .await;
    assert!(matches!(
        cancelled,
        Err(DatabaseError::InvalidQuery("模型创建已被取消"))
    ));
    assert!(
        create!([
            DeclaredWrite {
                title: "冲突前创建",
                ..&input
            },
            DeclaredWrite {
                title: "批量模型一",
                ..&input
            },
        ])
        .await
        .is_err()
    );
    let event_failure = create!([
        DeclaredWrite {
            title: "事件失败前创建",
            ..&input
        },
        DeclaredWrite {
            title: "创建后错误",
            ..&input
        },
    ])
    .await;
    assert!(matches!(
        event_failure,
        Err(DatabaseError::InvalidQuery("创建后事件失败"))
    ));
    assert!(
        DeclaredWrite::query()
            .filter(
                DeclaredWrite::title.eq("取消前创建")
                    | DeclaredWrite::title.eq("冲突前创建")
                    | DeclaredWrite::title.eq("事件失败前创建")
                    | DeclaredWrite::title.eq("创建后错误")
            )
            .first()
            .await?
            .is_none()
    );

    let configured = create!([DeclaredWrite {
        title: "切换的批量模型",
        ..&input
    },]);
    Db::using_connection("reporting", async {
        let configured = configured.await?;
        assert_eq!(configured[0].get_connection_name(), Some("reporting"));
        assert!(
            DeclaredWrite::query()
                .find(configured[0].id)
                .await?
                .is_some()
        );
        Ok(())
    })
    .await?;
    assert!(
        DeclaredWrite::query()
            .filter(DeclaredWrite::title.eq("切换的批量模型"))
            .first()
            .await?
            .is_none()
    );

    let raw_fill = WriteInput {
        title: "批量通用输入".into(),
        category: "其他入口".into(),
    };
    let from_fill: Vec<DeclaredWrite> =
        openrust::database::eloquent::__create_many([raw_fill]).await?;
    assert_eq!(from_fill[0].title, "批量通用输入");
    Ok(())
}

async fn exercise_generated_rows(
    connection: &Connection,
    observer: &WriteObserver,
) -> DatabaseResult<()> {
    let events = observer.0.load(Ordering::Relaxed);
    connection.flush_query_log();
    let category = "批量插入";
    let prepared = row!([
        DeclaredWrite {
            title: "同形状一",
            category
        },
        DeclaredWrite {
            title: "同形状二",
            category
        },
    ]);
    assert!(connection.get_query_log().is_empty());
    assert_eq!(DeclaredWrite::insert(prepared).await?, 2);
    assert_eq!(connection.get_query_log().len(), 1);

    let input = WriteInput {
        title: "类型化输入".into(),
        category: "表单".into(),
    };
    assert_eq!(DeclaredWrite::insert([&input]).await?, 1);
    assert_eq!(
        DeclaredWrite::insert(row!([
            DeclaredWrite {
                title: "数据库默认",
                ..&input
            },
            DeclaredWrite {
                title: "显式状态",
                status: "queued",
                description: None,
                ..&input
            },
        ]))
        .await?,
        2
    );
    let row = |title: &str| DeclaredWrite::query().filter(DeclaredWrite::title.eq(title));
    assert_eq!(
        row("类型化输入").first_or_fail().await?.category,
        input.category
    );
    assert_eq!(row("数据库默认").first_or_fail().await?.status, "draft");
    assert_eq!(row("显式状态").first_or_fail().await?.status, "queued");

    connection.flush_query_log();
    assert_eq!(
        DeclaredWrite::insert(Vec::<DeclaredWriteRow>::new()).await?,
        0
    );
    assert!(matches!(
        DeclaredWrite::insert([row!(DeclaredWrite { title: "缺少分类" })]).await,
        Err(DatabaseError::MissingModelColumns { columns, .. }) if columns == ["category"]
    ));
    assert!(connection.get_query_log().is_empty());
    assert!(
        DeclaredWrite::insert(row!([
            DeclaredWrite {
                title: "前一组回滚",
                category
            },
            DeclaredWrite {
                title: "同形状一",
                category,
                score: 9
            },
        ]))
        .await
        .is_err()
    );
    assert!(row("前一组回滚").first().await?.is_none());

    let affected = DeclaredWrite::upsert(
        row!([
            DeclaredWrite {
                title: "同形状一",
                category: "冲突更新",
                score: 8
            },
            DeclaredWrite {
                title: "UPSERT 新增",
                category,
                score: 1
            },
        ]),
        [DeclaredWrite::title],
        (DeclaredWrite::category, DeclaredWrite::score),
    )
    .await?;
    assert_eq!(
        affected,
        if matches!(connection.get_driver_name(), "mysql" | "mariadb") {
            3
        } else {
            2
        }
    );
    let updated = row("同形状一").first_or_fail().await?;
    assert_eq!(updated.category, "冲突更新");
    assert_eq!(updated.score, 8);
    assert_eq!(row("UPSERT 新增").first_or_fail().await?.score, 1);
    DeclaredWrite::upsert(
        [row!(DeclaredWrite {
            title: "同形状一",
            category
        })],
        [DeclaredWrite::title],
        (DeclaredWrite::score,),
    )
    .await?;
    let updated = row("同形状一").first_or_fail().await?;
    assert_eq!(updated.score, 0);
    assert_eq!(updated.category, "冲突更新");
    assert_eq!(observer.0.load(Ordering::Relaxed), events);

    let pending = DeclaredWrite::insert([row!(DeclaredWrite {
        title: "具名连接批量",
        category
    })]);
    Db::using_connection("reporting", async {
        assert_eq!(pending.await?, 1);
        let stored = row("具名连接批量").first_or_fail().await?;
        assert_eq!(stored.get_connection_name(), Some("reporting"));
        Ok(())
    })
    .await?;
    assert!(row("具名连接批量").first().await?.is_none());

    let result: DatabaseResult<()> = connection
        .transaction_boxed(
            |_| {
                Box::pin(async move {
                    assert_eq!(
                        DeclaredWrite::insert(row!([
                            DeclaredWrite {
                                title: "外层事务一",
                                category
                            },
                            DeclaredWrite {
                                title: "外层事务二",
                                category,
                                score: 9
                            },
                        ]))
                        .await?,
                        2
                    );
                    Err(DatabaseError::InvalidQuery("外层事务回滚"))
                })
            },
            1,
        )
        .await;
    assert!(matches!(
        result,
        Err(DatabaseError::InvalidQuery("外层事务回滚"))
    ));
    assert!(row("外层事务一").first().await?.is_none());
    assert!(row("外层事务二").first().await?.is_none());

    connection
        .get_schema_builder()
        .create("stamped_writes", |table| {
            table.id();
            table.string("entry_label", 80).unique();
            table.string("created_at", 80);
            table.string("updated_at", 80);
        })
        .await?;
    let old = "2000-01-01 00:00:00";
    StampedWrite::insert([row!(StampedWrite {
        label: "时间戳",
        created_at: old,
        updated_at: old
    })])
    .await?;
    StampedWrite::upsert(
        [row!(StampedWrite { label: "时间戳" })],
        [StampedWrite::label],
        (StampedWrite::label,),
    )
    .await?;
    let mut stamped = StampedWrite::query().first_or_fail().await?;
    assert_eq!(stamped.created_at, old);
    assert_ne!(stamped.updated_at, old);
    assert!(!stamped.updated_at.is_empty());
    stamped
        .update_values(openrust::database::values! { updated_at: old })
        .await?;
    assert_eq!(stamped.updated_at, old);
    stamped
        .update_values(openrust::database::values! { entry_label: "直接更新时间戳" })
        .await?;
    assert_eq!(stamped.label, "直接更新时间戳");
    assert_ne!(stamped.updated_at, old);
    assert_eq!(stamped.created_at, old);
    connection
        .get_schema_builder()
        .drop("stamped_writes")
        .await?;
    Ok(())
}

async fn exercise_generated_mass_update(
    connection: &Connection,
    first: i64,
    second: i64,
) -> DatabaseResult<()> {
    let mut query = DeclaredWrite::query();
    query.with_scope(
        &|query: &mut openrust::database::eloquent::Builder<'_, DeclaredWrite>| {
            query.where_in("id", vec![first.into(), second.into()]);
            Ok(())
        },
    )?;
    let query = query.order_by(DeclaredWrite::id);
    connection.flush_query_log();
    assert_eq!(query.update().await?, 0);
    assert!(connection.get_query_log().is_empty());

    let update = query
        .update()
        .increment(DeclaredWrite::score, 3)
        .category("batch")
        .score(8)
        .decrement(DeclaredWrite::score, 1);
    assert!(connection.get_query_log().is_empty());
    assert_eq!(update.await?, 2);
    assert_eq!(connection.get_query_log().len(), 1);
    let read = query.clone_query()?.get_collection().await?;
    assert_eq!(read.len(), 2);
    assert!(
        read.iter()
            .all(|post| post.score == 10 && post.category == "batch")
    );

    let input = WriteInput {
        title: "分页标题".into(),
        category: "分页更新".into(),
    };
    let limited = query.clone_query()?.offset(1).limit(1);
    assert_eq!(
        limited
            .update()
            .fill(&input)
            .increment(DeclaredWrite::score, 2)
            .await?,
        1
    );
    assert_eq!(limited.first_or_fail().await?.id, second);
    let unchanged = DeclaredWrite::query().find_or_fail(first).await?;
    assert_eq!(unchanged.score, 10);
    let changed = DeclaredWrite::query().find_or_fail(second).await?;
    assert_eq!(changed.title, input.title);
    assert_eq!(changed.category, input.category);
    assert_eq!(changed.score, 12);

    let joined = DeclaredWrite::query()
        .join_columns(
            "declared_writes as matched",
            "declared_writes.id",
            "=",
            "matched.id",
        )
        .filter(col("matched.entry_title").eq("分页标题"));
    assert_eq!(joined.update().decrement(DeclaredWrite::score, 4).await?, 1);
    assert_eq!(DeclaredWrite::query().find_or_fail(second).await?.score, 8);

    assert!(query.update().title("唯一约束冲突").await.is_err());
    assert_eq!(
        DeclaredWrite::query().find_or_fail(first).await?.title,
        unchanged.title
    );
    assert_eq!(
        DeclaredWrite::query().find_or_fail(second).await?.title,
        input.title
    );
    connection.flush_query_log();
    assert!(
        DeclaredWrite::query()
            .having_column("score", ">", 0)
            .update()
            .category("无效写入")
            .await
            .is_err()
    );
    assert!(connection.get_query_log().is_empty());

    let query = DeclaredWrite::query().filter(DeclaredWrite::id.eq(first));
    assert_eq!(
        query
            .into_builder()
            .update([("category".into(), "属性映射".into())].into())
            .await?,
        1
    );
    assert_eq!(
        DeclaredWrite::query().find_or_fail(first).await?.category,
        "属性映射"
    );
    let decimal = DecimalWrite::query().filter(DecimalWrite::id.eq(second));
    let start: Decimal = "8.25".parse().unwrap();
    let change: Decimal = "3.50".parse().unwrap();
    assert_eq!(
        decimal
            .update()
            .amount(start)
            .increment(DecimalWrite::amount, change)
            .await?,
        1
    );
    let amount = connection
        .table("declared_writes")
        .r#where("id", "=", second)
        .value_untyped("amount")
        .await?;
    match amount {
        Value::Text(text) => {
            assert_eq!(text.parse::<Decimal>().unwrap(), "11.75".parse().unwrap())
        }
        Value::Real(amount) => assert_eq!(amount, 11.75),
        other => panic!("unexpected decimal result {other:?}"),
    }

    let reporting = Db::connection(Some("reporting"))?;
    write_schema(&reporting).await?;
    let deferred = DeclaredWrite::query().filter(DeclaredWrite::id.eq(660));
    Db::using_connection("reporting", async {
        DeclaredWrite::create()
            .id(660)
            .title("报表节点")
            .category("隔离写入")
            .quietly()
            .await?;
        assert_eq!(deferred.update().score(9).await?, 1);
        let report = DeclaredWrite::query().find_or_fail(660).await?;
        assert_eq!(report.score, 9);
        assert_eq!(report.get_connection_name(), Some("reporting"));
        Ok(())
    })
    .await?;
    assert!(DeclaredWrite::query().find(660).await?.is_none());
    Ok(())
}

async fn exercise_update_macro(
    connection: &Connection,
    observer: &WriteObserver,
    first: i64,
    second: i64,
) -> DatabaseResult<()> {
    let query = || DeclaredWrite::query().filter(DeclaredWrite::id.eq(first));
    let mut post = query().first_or_fail().await?;
    assert_eq!(post.score, 10);
    assert_eq!(update!(query() { score: 20 }).await?, 1);
    let mut evaluation = Vec::new();
    let input = WriteInput {
        title: "应被覆盖".into(),
        category: "字段输入".into(),
    };
    let description = Some("简写字段");
    update!(post {
        title: { evaluation.push("title"); format!("{}已修改", post.title) },
        score += { evaluation.push("score"); 3 },
        description,
        ..{ evaluation.push("fill"); &input }
    })
    .await?;
    assert_eq!(evaluation, ["fill", "title", "score"]);
    assert_eq!(post.title, "实际标题已修改");
    assert_eq!(post.category, input.category);
    assert_eq!(post.description.as_deref(), description);
    assert_eq!(post.score, 13);
    assert_eq!(query().first_or_fail().await?.score, 23);
    post.refresh().await?;

    update!(post { score += 2, category: "observer-counter", description: None }).await?;
    assert_eq!(post.description, None);
    assert_eq!(post.score, 90);
    assert_eq!(query().first_or_fail().await?.score, 90);
    assert_eq!(observer.0.load(Ordering::Relaxed), 6);

    assert!(
        update!(post { title: "分页标题", score -= 4, category: "failure" })
            .await
            .is_err()
    );
    assert_eq!(post.title, "实际标题已修改");
    assert_eq!(post.score, 90);
    assert_eq!(post.category, "observer-counter");
    let stored = query().first_or_fail().await?;
    assert_eq!(stored.title, post.title);
    assert_eq!(stored.score, post.score);

    let mut typed = TypedCounterWrite::query().find_or_fail(first).await?;
    update!(typed { score += Score(1) }).await?;
    typed
        .update()
        .increment(TypedCounterWrite::score, Score(1))
        .await?;
    assert_eq!(typed.score, Score(92));
    assert_eq!(
        TypedCounterWrite::query().find_or_fail(first).await?.score,
        Score(92)
    );

    let mut decimal = DecimalWrite::query().find_or_fail(second).await?;
    let difference: Decimal = "1.25".parse().unwrap();
    update!(decimal { amount -= difference }).await?;
    assert_eq!(decimal.amount, "10.50".parse().unwrap());
    assert_eq!(
        DecimalWrite::query().find_or_fail(second).await?.amount,
        decimal.amount
    );

    connection.flush_query_log();
    update!(post {}).await?;
    assert_eq!(update!(query() {}).await?, 0);
    assert!(connection.get_query_log().is_empty());
    update!(post { category: "quiet-counter", score -= 2 })
        .quietly()
        .await?;
    assert_eq!(post.score, 88);
    assert_eq!(query().first_or_fail().await?.score, 90);
    assert_eq!(observer.0.load(Ordering::Relaxed), 6);
    Ok(())
}

#[openrust::model::model(table = "eager_authors")]
struct DeclaredAuthor {
    id: i64,
    mentor_id: Option<i64>,
    #[has_many(foreign_key = "author_id")]
    posts: openrust::model::HasMany<DeclaredPost>,
    #[has_one(foreign_key = "author_id")]
    favorite: openrust::model::HasOne<Option<DeclaredPost>>,
    #[has_one(
        foreign_key = "author_id",
        latest_of_many,
        filter = DeclaredPost::score.eq(9081_i64)
    )]
    latest_scored_post: openrust::model::HasOne<Option<DeclaredPost>>,
    #[has_one(
        foreign_key = "author_id",
        oldest_of_many = DeclaredPost::score,
        filter = DeclaredPost::score.eq(9081_i64)
    )]
    earliest_scored_post: openrust::model::HasOne<Option<DeclaredPost>>,
    #[has_one(foreign_key = "author_id", of_many(DeclaredPost::score, max))]
    highest_scored_post: openrust::model::HasOne<Option<DeclaredPost>>,
    #[belongs_to]
    mentor: openrust::model::BelongsTo<Option<DeclaredAuthor>>,
    #[belongs_to_many(foreign_join_key = "author_id", related_join_key = "post_id")]
    linked_posts: openrust::model::BelongsToMany<DeclaredPost, AuthorPost>,
    #[belongs_to_many(
        table = "eager_author_posts",
        foreign_join_key = "author_id",
        related_join_key = "post_id"
    )]
    raw_linked_posts: openrust::model::BelongsToMany<DeclaredPost>,
    #[belongs_to_many(
        table = "eager_created_tag_links",
        foreign_join_key = "author_id",
        related_join_key = "tag_id"
    )]
    generated_tags: openrust::model::BelongsToMany<GeneratedTag>,
}

#[model(table = "eager_created_tags")]
struct GeneratedTag {
    id: i64,
    label: String,
}

#[model(table = "nested_create_owners")]
struct NestedOwner {
    id: i64,
    name: String,
    supervisor_id: Option<i64>,
    #[belongs_to]
    supervisor: openrust::model::BelongsTo<Option<NestedOwner>>,
    #[has_many(foreign_key = "supervisor_id")]
    trainees: openrust::model::HasMany<NestedOwner>,
    #[has_one(foreign_key = "owner_id")]
    featured_note: openrust::model::HasOne<NestedNote>,
    #[has_many(foreign_key = "owner_id")]
    notes: openrust::model::HasMany<NestedNote>,
    #[has_many(foreign_key = "owner_id")]
    reporting_notes: openrust::model::HasMany<NestedReportingNote>,
}

#[model(table = "nested_create_notes")]
struct NestedNote {
    id: i64,
    title: String,
    owner_id: i64,
    #[belongs_to]
    owner: openrust::model::BelongsTo<NestedOwner>,
}

#[model(table = "nested_create_notes", connection = "reporting")]
struct NestedReportingNote {
    id: i64,
    title: String,
    owner_id: i64,
}

#[model(table = "nested_pivot_articles")]
struct NestedPivotArticle {
    id: i64,
    title: String,
    #[belongs_to_many(
        table = "nested_pivot_links",
        foreign_join_key = "article_id",
        related_join_key = "tag_id"
    )]
    tags: openrust::model::BelongsToMany<NestedPivotTag>,
    #[belongs_to_many(foreign_join_key = "article_id", related_join_key = "tag_id")]
    weighted_tags: openrust::model::BelongsToMany<NestedPivotTag, NestedPivotLink>,
}

#[model(table = "nested_pivot_tags")]
struct NestedPivotTag {
    id: i64,
    name: String,
}

#[factory(NestedPivotArticle)]
struct PivotArticleFactory;

impl PivotArticleFactory {
    fn definition(_: &mut Faker) -> impl IntoCreate<NestedPivotArticle> {
        create!(NestedPivotArticle {
            title: "具名工厂文章"
        })
    }
}

#[factory(NestedPivotTag)]
struct PivotTagFactory;

impl PivotTagFactory {
    fn definition(_: &mut Faker) -> impl IntoCreate<NestedPivotTag> {
        create!(NestedPivotTag {
            name: "具名工厂标签"
        })
    }
}

#[join_row(table = "nested_pivot_weights")]
struct NestedPivotLink {
    tag_id: i64,
    #[default]
    weight: i64,
}

#[model(table = "filter_boards")]
struct FilterBoard {
    id: i64,
    #[has_many(
        foreign_key = "board_id",
        filter = FilterItem::approved.eq(true) & FilterItem::review.is_null()
    )]
    approved_items: openrust::model::HasMany<FilterItem>,
    #[has_many(
        foreign_key = "board_id",
        filter = FilterItem::id.eq(20) | FilterItem::approved.eq(false)
    )]
    alternative_items: openrust::model::HasMany<FilterItem>,
    #[has_many(
        foreign_key = "board_id",
        filter = FilterItem::approved.eq(true) & !FilterItem::review.is_null()
    )]
    reviewed_items: openrust::model::HasMany<FilterItem>,
    #[belongs_to_many(
        foreign_join_key = "board_id",
        related_join_key = "role_id",
        filter = FilterRole::active.eq(true) & FilterMembership::level.eq("admin")
    )]
    admin_roles: openrust::model::BelongsToMany<FilterRole, FilterMembership>,
}

#[model(table = "filter_items")]
struct FilterItem {
    id: i64,
    board_id: i64,
    approved: bool,
    review: Option<String>,
    name: String,
}

#[model(table = "filter_roles")]
struct FilterRole {
    id: i64,
    active: bool,
}

#[model(table = "sync_key_groups")]
struct SyncKeyGroup {
    id: i64,
    #[belongs_to_many(
        table = "sync_key_text_links",
        foreign_join_key = "group_id",
        related_join_key = "member_id"
    )]
    text_members: openrust::model::BelongsToMany<TextSyncMember>,
    #[belongs_to_many(
        table = "sync_key_newtype_links",
        foreign_join_key = "group_id",
        related_join_key = "member_id"
    )]
    newtype_members: openrust::model::BelongsToMany<NewtypeSyncMember>,
    #[belongs_to_many(foreign_join_key = "group_id", related_join_key = "member_id")]
    enum_members: openrust::model::BelongsToMany<EnumSyncMember, EnumSyncLink>,
    #[belongs_to_many(
        foreign_join_key = "group_id",
        related_join_key = "member_id",
        filter = EnumSyncMember::code.eq(SyncMemberCode::Invalid)
    )]
    invalid_enum_members: openrust::model::BelongsToMany<EnumSyncMember, EnumSyncLink>,
    #[belongs_to_many(
        table = "sync_key_small_links",
        foreign_join_key = "group_id",
        related_join_key = "member_id"
    )]
    small_members: openrust::model::BelongsToMany<SmallSyncMember>,
    #[belongs_to_many(
        table = "sync_key_legacy_links",
        foreign_join_key = "group_id",
        related_join_key = "member_id"
    )]
    legacy_members: openrust::model::BelongsToMany<Author>,
    #[belongs_to_many(
        table = "sync_key_uuid_links",
        foreign_join_key = "group_id",
        related_join_key = "member_id"
    )]
    uuid_members: openrust::model::BelongsToMany<UuidSyncMember>,
    #[belongs_to_many(
        table = "sync_key_ulid_links",
        foreign_join_key = "group_id",
        related_join_key = "member_id"
    )]
    ulid_members: openrust::model::BelongsToMany<UlidSyncMember>,
}

#[model(table = "sync_key_text_members")]
struct TextSyncMember {
    #[key]
    code: String,
}

#[derive(
    Clone, Debug, Default, PartialEq, openrust::Newtype, serde::Serialize, serde::Deserialize,
)]
#[serde(transparent)]
struct MembershipCode {
    value: String,
}

#[model(table = "sync_key_text_members")]
struct NewtypeSyncMember {
    #[key]
    code: MembershipCode,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, openrust::Enum, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum SyncMemberCode {
    #[default]
    #[serde(rename = "enabled")]
    Active,
    PendingReview,
    Archived,
    Invalid,
}

impl serde::Serialize for SyncMemberCode {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Active => serializer.serialize_str("enabled"),
            Self::PendingReview => serializer.serialize_str("pending_review"),
            Self::Archived => serializer.serialize_str("archived"),
            Self::Invalid => serializer.serialize_u8(1),
        }
    }
}

#[model(table = "sync_key_enum_members")]
struct EnumSyncMember {
    #[key]
    code: SyncMemberCode,
    previous: Option<SyncMemberCode>,
}

#[derive(Clone, openrust::Newtype, serde::Serialize, serde::Deserialize)]
struct ProjectionLabel(String);

#[model(table = "projection_tracks")]
struct ProjectionTrack {
    id: i64,
    plays: Option<i64>,
    label: Option<ProjectionLabel>,
    recorded_at: Option<openrust::time::Timestamp>,
}

#[join_row(table = "sync_key_enum_links")]
struct EnumSyncLink {
    member_id: SyncMemberCode,
    #[default]
    weight: i64,
}

#[model(table = "sync_key_small_members")]
struct SmallSyncMember {
    id: i16,
}

#[model(table = "sync_key_uuid_members")]
struct UuidSyncMember {
    id: Uuid,
}

#[model(table = "sync_key_ulid_members")]
struct UlidSyncMember {
    id: Ulid,
}

#[join_row(table = "filter_memberships")]
struct FilterMembership {
    role_id: i64,
    level: String,
    #[default]
    weight: i64,
    note: Option<String>,
}

#[morph]
enum LinkedMedia {
    Story(LinkedStory),
    Clip(LinkedClip),
}

#[join_row(table = "typed_media_links")]
struct MediaLink {
    subject: MorphKey<LinkedMedia>,
    #[default]
    priority: i64,
    created_at: Option<openrust::time::Timestamp>,
}

#[model(table = "typed_link_stories", morph = "feature-story")]
struct LinkedStory {
    id: i64,
    #[morph_to_many(MediaLink::subject, related_join_key = "label_ref")]
    labels: openrust::model::MorphToMany<LinkedLabel, MediaLink>,
}

#[model(table = "typed_link_clips", morph = "short-clip")]
struct LinkedClip {
    id: i64,
    #[morph_to_many(MediaLink::subject, related_join_key = "label_ref")]
    labels: openrust::model::MorphToMany<LinkedLabel>,
}

#[model(table = "typed_link_labels")]
struct LinkedLabel {
    id: i64,
    #[default]
    name: String,
    #[morphed_by_many(MediaLink::subject, foreign_join_key = "label_ref")]
    stories: MorphedByMany<LinkedStory, MediaLink>,
    #[morphed_by_many(MediaLink::subject, foreign_join_key = "label_ref")]
    clips: MorphedByMany<LinkedClip>,
}

#[factory(LinkedLabel)]
struct LinkedLabelFactory;

impl LinkedLabelFactory {
    fn definition(_: &mut Faker) -> impl IntoCreate<LinkedLabel> {
        create!(LinkedLabel {
            name: "具名多态标签"
        })
    }
}

#[morph]
enum EagerMedia {
    Article(EagerArticle),
    Video(EagerVideo),
}

#[model(table = "typed_morph_articles")]
struct EagerArticle {
    id: i64,
    headline: String,
    #[morph_many(EagerMediaLabel::media)]
    labels: openrust::model::MorphMany<EagerMediaLabel>,
    #[morph_one(EagerMediaLabel::previous)]
    prior_label: openrust::model::MorphOne<Option<EagerMediaLabel>>,
}

#[model(table = "typed_morph_videos", morph = "clip")]
struct EagerVideo {
    id: i64,
    caption: String,
    #[morph_many(EagerMediaLabel::media)]
    labels: openrust::model::MorphMany<EagerMediaLabel>,
    #[morph_one(EagerMediaLabel::media, latest_of_many)]
    latest_label: openrust::model::MorphOne<Option<EagerMediaLabel>>,
    #[morph_one(EagerMediaLabel::media, oldest_of_many = EagerMediaLabel::rank)]
    first_ranked_label: openrust::model::MorphOne<Option<EagerMediaLabel>>,
    #[morph_one(
        EagerMediaLabel::media,
        of_many(EagerMediaLabel::rank, max),
        filter = !EagerMediaLabel::rank.eq(9096_i64)
    )]
    highest_label: openrust::model::MorphOne<Option<EagerMediaLabel>>,
}

#[model(table = "typed_morph_labels")]
struct EagerMediaLabel {
    id: i64,
    media_type: MorphType<EagerMedia>,
    #[column("former_type")]
    previous_type: Option<MorphType<EagerMedia>>,
    media_id: i64,
    rank: Option<i64>,
    #[column("former_id")]
    previous_id: Option<i64>,
    #[morph_to]
    media: openrust::model::MorphTo<EagerMedia>,
    #[morph_to]
    previous: openrust::model::MorphTo<Option<EagerMedia>>,
}

#[factory(EagerVideo)]
struct MorphVideoFactory;

impl MorphVideoFactory {
    fn definition(_: &mut Faker) -> impl IntoCreate<EagerVideo> {
        create!(EagerVideo {
            caption: "具名工厂视频"
        })
    }
}

#[factory(EagerMediaLabel)]
struct MorphLabelFactory;

impl MorphLabelFactory {
    fn definition(_: &mut Faker) -> impl IntoCreate<EagerMediaLabel> {
        EagerMediaLabel::create()
    }
}

#[morph]
#[allow(clippy::large_enum_variant)]
enum ThroughWorkspace {
    Project(ThroughProject),
    Other(ThroughOther),
}

#[model(table = "through_projects", morph = "project")]
struct ThroughProject {
    id: i64,
    #[morph_many(ThroughEnvironment::workspace, filter = ThroughEnvironment::active.eq(true))]
    environments: openrust::model::MorphMany<ThroughEnvironment>,
    #[has_many_through(ThroughProject::environments, ThroughEnvironment::deployments)]
    deployments: openrust::model::HasManyThrough<ThroughDeployment>,
    #[has_one_through(
        ThroughProject::environments,
        ThroughEnvironment::deployments,
        latest_of_many = ThroughDeployment::rank,
        filter = !ThroughEnvironment::name.eq("sandbox") & !ThroughDeployment::name.eq("candidate")
    )]
    latest: openrust::model::HasOneThrough<Option<ThroughDeployment>>,
}

#[model(table = "through_others", morph = "other")]
struct ThroughOther {
    id: i64,
}

#[morph]
enum ThroughHost {
    Environment(ThroughEnvironment),
    Other(ThroughOther),
}

#[model(table = "through_environments", morph = "environment")]
struct ThroughEnvironment {
    id: i64,
    name: String,
    active: bool,
    workspace_type: MorphType<ThroughWorkspace>,
    workspace_id: i64,
    #[morph_to]
    workspace: openrust::model::MorphTo<ThroughWorkspace>,
    #[morph_many(ThroughDeployment::host, filter = ThroughDeployment::visible.eq(true))]
    deployments: openrust::model::MorphMany<ThroughDeployment>,
}

#[model(table = "through_deployments")]
struct ThroughDeployment {
    id: i64,
    name: String,
    visible: bool,
    #[column("deployment_rank")]
    rank: i64,
    host_type: MorphType<ThroughHost>,
    host_id: i64,
    #[morph_to]
    host: openrust::model::MorphTo<ThroughHost>,
}

#[morph]
enum KeyedMedia {
    Reference(MediaReference),
}

#[model(table = "typed_morph_refs")]
struct MediaReference {
    #[key]
    code: String,
}

#[derive(Fill)]
#[fills(NestedNote)]
struct OwnerOverride {
    owner_id: i64,
}

#[openrust::model::model(table = "eager_posts")]
struct DeclaredPost {
    id: i64,
    author_id: i64,
    score: Option<i64>,
    #[belongs_to]
    author: openrust::model::BelongsTo<DeclaredAuthor>,
}

macro_rules! model {
    ($name:ident, $table:literal $(, $method:item)*) => {
        struct $name(ModelState);

        impl Model for $name {
            type Key = i64;
            type Create = openrust::database::eloquent::CreateBuilder<Self>;

            fn metadata() -> &'static ModelMetadata {
                static META: ModelMetadata = ModelMetadata::new($table).timestamps(None, None);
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
            $($method)*
        }
    };
}

model!(
    Author,
    "eager_authors",
    fn named_relations() -> NamedRelations<Self> {
        NamedRelations::default()
            .nested_method("posts", Self::posts, Self::posts_relation)
            .nested_method(
                "visible_posts",
                Self::visible_posts,
                Self::visible_posts_relation,
            )
            .nested_method(
                "linked_posts",
                Self::linked_posts,
                Self::linked_posts_relation,
            )
            .nested_method("memberships", Self::memberships, Self::memberships_relation)
            .nested_method(
                "post_comments",
                Self::post_comments,
                Self::post_comments_relation,
            )
            .nested_method("mentor", Self::mentor, Self::mentor_relation)
    }
);
model!(
    Post,
    "eager_posts",
    fn named_relations() -> NamedRelations<Self> {
        NamedRelations::default()
            .nested_method("comments", Self::comments, Self::comments_relation)
            .nested_method("tags", Self::tags, Self::tags_relation)
    }
);
model!(Comment, "eager_comments");
model!(Tag, "eager_tags");

#[derive(openrust::Newtype, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
struct PostId(i64);

#[join_row(table = "eager_author_posts")]
struct AuthorPost {
    post_id: i64,
    #[column("access_level")]
    level: String,
    note: Option<String>,
    #[default]
    weight: i64,
    created_at: openrust::time::Timestamp,
    updated_at: openrust::time::Timestamp,
}

#[join_row]
struct DefaultJoinRow {
    id: i64,
}
model!(
    Source,
    "eager_sources",
    fn named_relations() -> NamedRelations<Self> {
        NamedRelations::default().morph_to_method("target", Self::target, Self::target_relation)
    }
);

impl Author {
    fn posts(&self) -> HasMany<Self, Post> {
        Self::posts_relation()
    }

    fn posts_relation() -> HasMany<Self, Post> {
        HasMany::new("id", "author_id")
    }

    fn visible_posts(&self) -> HasMany<Self, Post> {
        Self::visible_posts_relation()
    }

    fn visible_posts_relation() -> HasMany<Self, Post> {
        Self::posts_relation().constrain(|posts| posts.filter(col("id").ne(99)))
    }

    fn linked_posts(&self) -> BelongsToMany<Self, Post> {
        Self::linked_posts_relation()
    }

    fn linked_posts_relation() -> BelongsToMany<Self, Post> {
        BelongsToMany::new("eager_author_posts", "author_id", "post_id", "id", "id")
    }

    fn memberships(&self) -> JoinRelation<Self, Post, AuthorPost> {
        Self::memberships_relation()
    }

    fn memberships_relation() -> JoinRelation<Self, Post, AuthorPost> {
        Self::linked_posts_relation().with_join_row().unwrap()
    }

    fn post_comments(&self) -> HasManyThrough<Self, Post, Comment> {
        Self::post_comments_relation()
    }

    fn post_comments_relation() -> HasManyThrough<Self, Post, Comment> {
        HasManyThrough::new("author_id", "post_id", "id", "id")
    }

    fn mentor(&self) -> BelongsTo<Self, Self> {
        Self::mentor_relation()
    }

    fn mentor_relation() -> BelongsTo<Self, Self> {
        BelongsTo::new("mentor_id", "id")
    }
}

impl Post {
    const ID: Column<Self, PostId> = Column::new("id");
    const SCORE: Column<Self, Option<i64>> = Column::new("score");
    const AMOUNT: Column<Self, Option<Decimal>> = Column::new("amount");
    const PUBLISHED: Column<Self, Option<openrust::time::civil::Date>> = Column::new("published");

    fn comments(&self) -> HasMany<Self, Comment> {
        Self::comments_relation()
    }

    fn comments_relation() -> HasMany<Self, Comment> {
        HasMany::new("id", "post_id")
    }

    fn tags(&self) -> HasMany<Self, Tag> {
        Self::tags_relation()
    }

    fn tags_relation() -> HasMany<Self, Tag> {
        HasMany::new("id", "post_id")
    }
}

impl Source {
    fn target(&self) -> MorphTo<Self> {
        Self::target_relation()
    }

    fn target_relation() -> MorphTo<Self> {
        MorphTo::new("target_type", "target_id")
            .target::<Author>("author", "id")
            .target::<Author>("author_by_mentor", "mentor_id")
            .target::<Post>("post", "id")
    }
}

fn store_configuration(root: &Path, mut connection: Json) {
    connection["prefix"] = json!("case_");
    std::fs::write(
        root.join("fixture-settings.json"),
        json!({
            "app": {"locale":"en"},
            "database":{"default":"eager","connections":{
                "eager":connection,
                "reporting":{"driver":"sqlite","database":":memory:","prefix":"case_"},
                "identity_archive":{"driver":"sqlite","database":":memory:","prefix":"case_"}
            }},
        })
        .to_string(),
    )
    .unwrap();
}

fn configuration(root: &Path, _: &Environment) -> Result<BTreeMap<String, Json>, ConfigError> {
    Ok(
        serde_json::from_slice(&std::fs::read(root.join("fixture-settings.json")).unwrap())
            .unwrap(),
    )
}

async fn seed(connection: &Connection) -> DatabaseResult<()> {
    for sql in [
        "CREATE TABLE case_eager_authors (id BIGINT PRIMARY KEY, mentor_id BIGINT)",
        "CREATE TABLE case_eager_posts (id BIGINT PRIMARY KEY, author_id BIGINT NOT NULL, score BIGINT, amount DECIMAL(10,2), published DATE)",
        "CREATE TABLE case_eager_comments (id BIGINT PRIMARY KEY, post_id BIGINT NOT NULL)",
        "CREATE TABLE case_eager_tags (id BIGINT PRIMARY KEY, post_id BIGINT NOT NULL)",
        "CREATE TABLE case_eager_sources (id BIGINT PRIMARY KEY, target_type VARCHAR(32), target_id BIGINT)",
        "INSERT INTO case_eager_authors VALUES (1, NULL), (2, 1), (3, NULL)",
        "INSERT INTO case_eager_posts (id, author_id, score, amount, published) VALUES (10, 2, 3, 0.25, '2026-01-01'), (11, 2, 4, 1.5, '2026-01-10'), (20, 1, NULL, NULL, NULL)",
        "INSERT INTO case_eager_comments VALUES (100, 10), (101, 10)",
        "INSERT INTO case_eager_tags VALUES (200, 10)",
        "INSERT INTO case_eager_sources VALUES (1, 'author', 2), (2, 'post', 10), (3, NULL, NULL)",
    ] {
        connection.statement(sql, &[]).await?;
    }
    Ok(())
}

async fn authors() -> DatabaseResult<Collection<Author>> {
    Author::query()?
        .with((Author::posts.with(Post::comments), Author::mentor))
        .with(Author::posts.with(Post::tags))
        .with(Author::posts)
        .order_by_column("id", "asc")
        .get_collection()
        .await
}

async fn authors_with_cached_posts() -> DatabaseResult<Collection<Author>> {
    let mut authors = Author::query()?
        .order_by_column("id", "asc")
        .get_collection()
        .await?
        .into_iter()
        .collect::<Vec<_>>();
    let favorite = Author::posts_relation().constrain(|mut posts| {
        posts.where_key(10);
        posts.with_named(
            "comments",
            Post::comments_relation().constrain(|mut comments| {
                comments.where_key(100);
                comments
            }),
        )
    });
    authors[1].load_named("posts", &favorite).await?;
    Ok(Collection::new(authors))
}

fn posts(author: &Author) -> &RelatedCollection<Post> {
    author.get_relation("posts").unwrap()
}

async fn seed_query_constraints(connection: &Connection) -> DatabaseResult<()> {
    for sql in [
        "INSERT INTO case_eager_posts (id, author_id) VALUES (21, 1), (99, 2)",
        "INSERT INTO case_eager_comments VALUES (102, 20), (103, 21), (104, 11)",
        "CREATE TABLE case_eager_author_posts (author_id BIGINT NOT NULL, post_id BIGINT NOT NULL, owner_type VARCHAR(40), access_level VARCHAR(20) NOT NULL, note VARCHAR(40), weight BIGINT NOT NULL DEFAULT 3, created_at VARCHAR(32) NOT NULL, updated_at VARCHAR(32) NOT NULL)",
        "INSERT INTO case_eager_author_posts (author_id, post_id, access_level, created_at, updated_at) VALUES (1, 10, 'member', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z'), (1, 21, 'owner', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z'), (2, 11, 'member', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z'), (2, 20, 'owner', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
    ] {
        connection.statement(sql, &[]).await?;
    }
    Ok(())
}

async fn authors_with_ranked_posts() -> DatabaseResult<Collection<Author>> {
    let sort_column = String::from("id");
    let declared = std::cell::Cell::new(false);
    let ranked = Author::visible_posts.with(Post::tags).query(|posts| {
        declared.set(true);
        let posts = posts
            .order_by_column(&sort_column, "desc")
            .offset(1)
            .limit(1);
        drop(sort_column);
        posts
    });
    assert!(declared.get());
    Author::query()?
        .with(
            Author::visible_posts
                .query(|posts| posts.filter(col("id").eq(-1)).with(Post::comments)),
        )
        .with(ranked)
        .with(Author::visible_posts)
        .order_by_column("id", "asc")
        .get_collection()
        .await
}

async fn authors_with_comment() -> DatabaseResult<Collection<Author>> {
    Author::query()?
        .has_where(
            Author::posts,
            Post::comments.exists_where(col("id").eq(100)),
        )
        .get_collection()
        .await
}

async fn authors_by_post_count() -> DatabaseResult<Collection<Author>> {
    Author::query()?
        .filter(Author::posts.count_where(col("id").lt(50)).ge(2))
        .order_by(Author::posts.count().desc())
        .get_collection()
        .await
}

async fn authors_with_aggregates() -> DatabaseResult<Collection<Author>> {
    Author::query()?
        .with_count((
            Author::posts,
            Author::mentor,
            Author::visible_posts.query(|posts| {
                posts
                    .filter(col("id").gt(10))
                    .order_by("id")
                    .limit(1)
                    .offset(1)
                    .with(Post::tags)
            }),
        ))
        .with_exists((Author::posts, Author::mentor))
        .order_by("id")
        .get_collection()
        .await
}

async fn authors_with_column_aggregates() -> DatabaseResult<Collection<Author>> {
    Author::query()?
        .with_sum(Author::posts, Post::SCORE)
        .with_avg(Author::posts, Post::SCORE)
        .with_min(Author::posts, Post::SCORE)
        .with_sum(Author::posts, Post::AMOUNT)
        .with_max(Author::posts, Post::PUBLISHED)
        .with_sum(
            Author::visible_posts.query(|posts| posts.order_by("id").limit(1).offset(1)),
            Post::ID,
        )
        .with_max(Author::linked_posts, AuthorPost::post_id)
        .with_count(Author::posts)
        .order_by("id")
        .get_collection()
        .await
}

async fn authors_with_memberships() -> DatabaseResult<Collection<Author>> {
    Author::query()?
        .with(Author::memberships.query(|posts| posts.filter(AuthorPost::level.eq("owner"))))
        .with_count(Author::memberships)
        .order_by("id")
        .get_collection()
        .await
}

async fn declared_authors() -> DatabaseResult<Collection<DeclaredAuthor>> {
    DeclaredAuthor::query()
        .with((
            DeclaredAuthor::favorite,
            DeclaredAuthor::mentor,
            DeclaredAuthor::linked_posts,
        ))
        .with_count(DeclaredAuthor::posts)
        .with_sum(DeclaredAuthor::posts, DeclaredPost::score)
        .order_by(DeclaredAuthor::id)
        .get_collection()
        .await
}

mod static_model_reads {
    use openrust::database::{DatabaseError, DatabaseResult, Db, query::col};
    use openrust::model::Relation as _;

    use super::{DeclaredAuthor, DeclaredPost};

    #[openrust::model::model(table = "eager_authors")]
    struct ReloadAuthor {
        id: i64,
        mentor_id: Option<i64>,
        #[has_many(foreign_key = "author_id")]
        unavailable_posts: openrust::model::HasMany<UnavailablePost>,
    }

    #[openrust::model::model(table = "missing_reload_posts")]
    struct UnavailablePost {
        id: i64,
        author_id: i64,
    }

    #[openrust::model::model(table = "eager_authors")]
    #[derive(serde::Deserialize)]
    struct IdentityAuthor {
        id: i64,
        mentor_id: Option<i64>,
    }

    pub async fn exercise() -> DatabaseResult<()> {
        let mut ids: Vec<_> = DeclaredAuthor::all()
            .await?
            .into_iter()
            .map(|author| author.id)
            .collect();
        ids.sort_unstable();
        assert_eq!(ids, [1, 2, 3]);
        assert_eq!(
            DeclaredAuthor::find(1_i32).await?.map(|author| author.id),
            Some(1)
        );
        assert!(DeclaredAuthor::find(-1).await?.is_none());
        assert!(matches!(
            missing().await,
            Err(DatabaseError::ModelNotFound("eager_authors"))
        ));
        assert_eq!(DeclaredAuthor::find_or_fail(&2_i64).await?.id, 2);
        let keys = [2_i64, 2, -1];
        let batch: Vec<DeclaredAuthor> = DeclaredAuthor::find_many(keys.as_slice()).await?;
        assert_eq!(
            batch.iter().map(|author| author.id).collect::<Vec<_>>(),
            [2]
        );
        assert!(
            DeclaredAuthor::find_many(std::iter::empty::<i64>())
                .await?
                .is_empty()
        );
        let condition = DeclaredAuthor::id.ge(2) & DeclaredAuthor::id.lt(3);
        assert_eq!(
            DeclaredAuthor::first_where(condition)
                .await?
                .map(|author| author.id),
            Some(2)
        );
        assert!(
            DeclaredAuthor::first_where(DeclaredAuthor::id.eq(-1))
                .await?
                .is_none()
        );
        assert!(
            DeclaredAuthor::first_where(col("eager_authors.missing_static_model_column").eq(1))
                .await
                .is_err()
        );
        Ok(())
    }

    pub async fn compare_instances() -> DatabaseResult<()> {
        let author = IdentityAuthor::find_or_fail(2).await?;
        let mut edited = author.clone();
        edited.mentor_id = None;
        assert!(author.is(&edited));
        edited.id = 1;
        assert!(author.is_not(&edited));
        assert!(edited.is(&IdentityAuthor::find_or_fail(1).await?));

        let cached: IdentityAuthor = serde_json::from_value(serde_json::json!({
            "id": 2,
            "mentor_id": 1,
        }))
        .expect("反序列化应保留模型字段");
        assert!(author.is(&cached) && cached.is(&author));

        let archive = Db::connection(Some("identity_archive"))?;
        archive
            .statement(
                "CREATE TABLE case_eager_authors (id BIGINT PRIMARY KEY, mentor_id BIGINT)",
                &[],
            )
            .await?;
        archive
            .statement("INSERT INTO case_eager_authors VALUES (2, 1)", &[])
            .await?;
        let archived = Db::using_connection("identity_archive", async {
            IdentityAuthor::find_or_fail(2).await
        })
        .await?;
        assert!(author.is_not(&archived));
        assert!(archived.is_not(&cached));
        let cached_uses_temporary_default =
            Db::using_connection("identity_archive", async { Ok(cached.is(&archived)) }).await?;
        assert!(cached_uses_temporary_default);
        Ok(())
    }

    pub async fn reload() -> DatabaseResult<()> {
        let mut author = DeclaredAuthor::query()
            .with(DeclaredAuthor::posts)
            .find_or_fail(2)
            .await?;
        assert!(author.posts.is_loaded());
        assert!(!author.mentor.is_loaded());
        assert_eq!(author.posts[0].author_id, 2);

        let copy = author.fresh();
        author.id = 1;
        let original = copy.await?.expect("构造时选定的模型应存在");
        assert_eq!(original.id, 2);
        assert!(!original.posts.is_loaded());
        let _: () = author.refresh().await?;
        assert_eq!(author.id, 1);
        assert_eq!(author.mentor_id, None);
        assert!(author.posts.is_loaded() && !author.posts.is_empty());
        assert!(author.posts.iter().all(|post| post.author_id == 1));
        assert!(!author.mentor.is_loaded());

        author.id = -1;
        assert!(author.fresh().await?.is_none());
        assert!(matches!(
            author.refresh().await,
            Err(DatabaseError::ModelNotFound("eager_authors"))
        ));
        assert_eq!(author.id, -1);
        assert!(author.posts.is_loaded() && !author.posts.is_empty());

        let mut broken = author_with_unavailable_posts().await?;
        broken.mentor_id = Some(91);
        let failure = broken.refresh().await;
        assert!(
            matches!(
                failure,
                Err(DatabaseError::Driver { .. }
                    | DatabaseError::Sqlite { .. }
                    | DatabaseError::Postgres { .. }
                    | DatabaseError::Mysql { .. })
            ),
            "{:?}",
            failure.as_ref().err()
        );
        assert_eq!(broken.mentor_id, Some(91));
        assert!(broken.unavailable_posts.is_loaded());
        assert_eq!(
            broken.fresh().await?.expect("作者应存在").mentor_id,
            Some(1)
        );
        Ok(())
    }

    async fn author_with_unavailable_posts() -> DatabaseResult<ReloadAuthor> {
        let mut broken = ReloadAuthor::find_or_fail(2).await?;
        openrust::model::Model::set_relation::<
            openrust::database::eloquent::relations::HasMany<ReloadAuthor, UnavailablePost>,
        >(
            &mut broken,
            "unavailable_posts",
            openrust::database::eloquent::RelatedCollection::from_shared(Vec::new()),
        );
        assert!(broken.unavailable_posts.is_loaded());
        Ok(broken)
    }

    pub async fn write_with_failed_reload() -> DatabaseResult<()> {
        let mut broken = author_with_unavailable_posts().await?;
        broken.mentor_id = Some(91);
        let result = broken
            .update_values(openrust::database::values! { mentor_id: 92 })
            .await;
        let mut saved = broken.fresh().await?.expect("作者应存在");
        let persisted = saved.mentor_id;
        saved
            .update_values(openrust::database::values! { mentor_id: 1 })
            .await?;
        assert!(
            matches!(
                result,
                Err(DatabaseError::Driver { .. }
                    | DatabaseError::Sqlite { .. }
                    | DatabaseError::Postgres { .. }
                    | DatabaseError::Mysql { .. })
            ),
            "{result:?}"
        );
        assert_eq!(persisted, Some(92));
        assert_eq!(broken.mentor_id, Some(91));
        assert!(broken.unavailable_posts.is_loaded());
        Ok(())
    }

    pub async fn load_instances() -> DatabaseResult<()> {
        let mut author = DeclaredAuthor::find_or_fail(2).await?;
        let count: openrust::database::DatabaseFuture<'_, DatabaseResult<()>> =
            author.load_count(DeclaredAuthor::posts);
        count.await?;
        author.load_exists(DeclaredAuthor::posts).await?;
        author
            .load_sum(DeclaredAuthor::posts, DeclaredPost::score)
            .await?;
        author
            .load_avg(DeclaredAuthor::posts, DeclaredPost::score)
            .await?;
        author
            .load_min(DeclaredAuthor::posts, DeclaredPost::score)
            .await?;
        author
            .load_max(DeclaredAuthor::posts, DeclaredPost::score)
            .await?;
        assert_eq!(author.posts.count(), 3);
        assert!(author.posts.exists());
        assert_eq!(author.posts.sum(DeclaredPost::score), 7);
        assert_eq!(author.posts.avg(DeclaredPost::score), Some(3.5));
        assert_eq!(author.posts.min(DeclaredPost::score), Some(3));
        assert_eq!(author.posts.max(DeclaredPost::score), Some(4));
        assert!(!author.posts.is_loaded());

        author
            .load(DeclaredAuthor::posts.query(|posts| posts.filter(DeclaredPost::id.eq(10))))
            .await?;
        assert_eq!(author.posts.len(), 1);
        author
            .load_missing((DeclaredAuthor::posts, DeclaredAuthor::favorite))
            .await?;
        assert_eq!(author.posts.len(), 1);
        assert!(author.favorite.is_loaded());
        author.load(DeclaredAuthor::posts).await?;
        assert_eq!(author.posts.len(), 3);

        author.mentor_id = Some(91);
        let copy = author.without_relations();
        assert!(!copy.posts.is_loaded() && !copy.favorite.is_loaded());
        assert_eq!(copy.mentor_id, Some(91));
        assert_eq!(
            openrust::model::Model::get_connection_name(&copy),
            openrust::model::Model::get_connection_name(&author)
        );
        assert_eq!(
            openrust::model::Model::get_raw_original(&copy, "mentor_id"),
            Some(&1_i64.into())
        );
        assert!(openrust::model::Model::get_attribute(&copy, "posts_count").is_none());
        assert!(openrust::model::Model::get_attribute(&copy, "posts_sum_score").is_none());
        assert!(author.posts.is_loaded() && author.favorite.is_loaded());
        assert_eq!(author.posts.count(), 3);
        Ok(())
    }

    pub async fn missing() -> DatabaseResult<DeclaredAuthor> {
        DeclaredAuthor::find_or_fail(-1).await
    }

    pub async fn missing_refresh() -> DatabaseResult<DeclaredAuthor> {
        let mut author = DeclaredAuthor::find_or_fail(2).await?;
        author.id = -1;
        author.refresh().await?;
        Ok(author)
    }
}

async fn exercise_declared_models(connection: &Connection) -> DatabaseResult<()> {
    Box::pin(static_model_reads::exercise()).await?;
    Box::pin(static_model_reads::compare_instances()).await?;
    Box::pin(static_model_reads::reload()).await?;
    Box::pin(static_model_reads::load_instances()).await?;
    Box::pin(static_model_reads::write_with_failed_reload()).await?;
    Box::pin(replica_consumer::exercise(connection)).await?;
    Box::pin(delete_consumer::exercise(connection)).await?;
    Box::pin(create_hook_consumer::exercise(connection)).await?;
    Box::pin(credential_consumer::exercise(connection)).await?;
    let result = declared_authors().await?;
    let author = &result[1];
    assert_eq!(author.id, 2);
    assert_eq!(author.mentor.as_ref().map(|mentor| mentor.id), Some(1));
    assert!(author.favorite.is_some());
    assert!(result[2].favorite.is_loaded() && result[2].favorite.is_none());
    assert_eq!(author.linked_posts.len(), 2);
    assert_eq!(author.posts.count(), 3);
    assert_eq!(author.posts.sum(DeclaredPost::score), 7);
    assert!(!author.posts.is_loaded());
    let mut author = author.clone();
    author
        .load(DeclaredAuthor::posts.query(|posts| posts.order_by(DeclaredPost::id)))
        .await?;
    assert!(author.posts.is_loaded());
    assert_eq!(author.posts[0].id, 10);
    assert_eq!(author.posts[0].score, Some(3));
    author.unset_relation("posts");
    assert!(!author.posts.is_loaded());
    assert!(
        matches!(DeclaredAuthor::query().select(["id"]).get_collection().await,
        Err(DatabaseError::MissingAttribute { attribute, .. }) if attribute == "mentor_id")
    );

    let mut post = DeclaredPost::query()
        .with(DeclaredPost::author)
        .find_or_fail(10)
        .await?;
    assert_eq!(post.author.id, 2);
    post.score = Some(9);
    assert!(post.is_dirty()?);
    assert!(post.save().await?);
    let read_back = DeclaredPost::query().find_or_fail(10).await?;
    assert_eq!(read_back.score, Some(9));
    post.set_attribute("score", Value::Integer(3));
    assert_eq!(post.score, Some(3));
    assert!(post.save().await?);
    exercise_declared_relation_writes(connection, &author).await?;
    Box::pin(exercise_bound_owner()).await?;
    Box::pin(exercise_chained_children(connection, &author)).await?;
    Box::pin(exercise_declared_relation_creates(connection, &author)).await?;
    Box::pin(exercise_declared_many_to_many_creates(connection, &author)).await?;
    Box::pin(exercise_bound_pivot_expressions(connection, &author)).await?;
    Box::pin(exercise_nested_owner_creates(connection)).await?;
    Box::pin(exercise_typed_morph_columns(connection)).await?;
    Box::pin(exercise_declared_through(connection)).await?;
    Box::pin(exercise_declared_filter_defaults(connection)).await?;
    Box::pin(exercise_bound_sync_keys(connection)).await?;

    connection
        .table("eager_posts")
        .insert(&[BTreeMap::from([
            ("id".into(), 9201_i64.into()),
            ("author_id".into(), 999_i64.into()),
        ])])
        .await?;
    assert!(
        matches!(DeclaredPost::query().with(DeclaredPost::author).find_or_fail(9201).await,
        Err(DatabaseError::MissingAttribute { attribute, .. }) if attribute == "author")
    );
    connection
        .table("eager_posts")
        .r#where("id", "=", 9201_i64)
        .delete()
        .await?;
    Ok(())
}

mod credential_consumer {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    use openrust::{
        auth::RememberToken,
        database::{Connection, DatabaseError, DatabaseResult, Db, QueryDecode, Value},
        foundation::Application,
        hash::{self, MAX_PASSWORD_BYTES, Password, PasswordHash},
        model::{Faker, IntoCreate, Model, create, factory, model, row},
    };

    #[model(table = "typed_credentials")]
    struct Account {
        id: i64,
        name: String,
        #[serde(skip)]
        password: PasswordHash,
        #[serde(skip_serializing)]
        remember_token: Option<RememberToken>,
    }

    #[factory(Account)]
    struct AccountFactory;

    impl AccountFactory {
        fn definition(fake: &mut Faker) -> DatabaseResult<impl IntoCreate<Account>> {
            let remember_token = fake.regexify("fixture-token")?;
            Ok(create!(Account {
                name: "工厂账户",
                password: "fixture-password",
                remember_token,
            }))
        }
    }

    #[model(table = "typed_credentials")]
    struct LimitedAccount {
        id: i64,
        name: String,
        #[serde(skip)]
        password: PasswordHash,
    }

    #[factory(LimitedAccount)]
    struct LimitedAccountFactory;

    impl LimitedAccountFactory {
        fn definition(fake: &mut Faker) -> DatabaseResult<impl IntoCreate<LimitedAccount>> {
            let name = fake
                .unique_with_retries(false, 1)
                .regexify("unique-account")?;
            Ok(create!(LimitedAccount {
                name,
                password: "fixture-password"
            }))
        }
    }

    async fn create_table(connection: &Connection) -> DatabaseResult<()> {
        connection
            .get_schema_builder()
            .create("typed_credentials", |table| {
                table.id();
                table.string("name", None).unique();
                table.string("password", None);
                table.string("remember_token", None).nullable();
            })
            .await
    }

    #[tokio::test]
    async fn fixture_passwords_are_shared_by_concurrent_factories_in_one_application()
    -> DatabaseResult<()> {
        async fn cached_hash() -> DatabaseResult<PasswordHash> {
            let root = tempfile::tempdir().unwrap();
            super::store_configuration(
                root.path(),
                serde_json::json!({"driver":"sqlite","database":":memory:"}),
            );
            let mut app = Application::configure_at(root.path().into())
                .with_config(super::configuration)
                .create();
            app.boot().await.unwrap();
            app.scope(async {
                create_table(&Db::connection(None)?).await?;
                let (first, second) = tokio::try_join!(
                    async { create!(Account::factory() {name: "并发一"}).await },
                    async { create!(Account::factory() {name: "并发二"}).await },
                )?;
                assert_ne!(first.id, second.id);
                assert_eq!(first.password, second.password);
                Ok(first.password)
            })
            .await
        }
        assert_ne!(cached_hash().await?, cached_hash().await?);
        Ok(())
    }

    pub async fn exercise(connection: &Connection) -> DatabaseResult<()> {
        create_table(connection).await?;
        let state_calls = Arc::new(AtomicUsize::new(0));
        let track_state = Arc::clone(&state_calls);
        let exhausted = LimitedAccount::factory()
            .count(2)
            .sequence(move |row, _, _| {
                track_state.fetch_add(1, Ordering::Relaxed);
                row
            })
            .create()
            .await;
        assert!(matches!(
            exhausted,
            Err(DatabaseError::InvalidQuery("unique Faker values exhausted"))
        ));
        assert_eq!(Account::query().count().await?, 0);
        assert_eq!(state_calls.load(Ordering::Relaxed), 1);

        let too_long = "x".repeat(MAX_PASSWORD_BYTES + 1);
        let invalid_batch = too_long.clone();
        let denied = create!(Account {
            name: "拒绝明文",
            password: too_long.clone(),
        })
        .await;
        assert!(matches!(
            denied,
            Err(DatabaseError::AttributeHashing(
                hash::HashError::PasswordTooLong
            ))
        ));
        assert_eq!(Account::query().count().await?, 0);
        let denied_batch = Account::factory()
            .count(2)
            .sequence(move |row, _, index| {
                let password = if index == 0 {
                    "first-valid"
                } else {
                    invalid_batch.as_str()
                };
                row.name(format!("回滚{index}")).password(password)
            })
            .create()
            .await;
        assert!(matches!(
            denied_batch,
            Err(DatabaseError::AttributeHashing(
                hash::HashError::PasswordTooLong
            ))
        ));
        assert_eq!(Account::query().count().await?, 0);

        let mut account = create!((Account::factory()
            .state(move |create, _| create.password(too_long.clone()))) {
            name: "显式覆盖",
            password: Password::from("validated-password"),
        })
        .await?;
        assert!(hash::check("validated-password", &account.password).await);
        assert_eq!(
            account.remember_token.as_ref().unwrap().as_str(),
            "fixture-token"
        );
        let public = account.to_array()?;
        assert!(!public.contains_key("password"));
        assert!(!public.contains_key("remember_token"));
        let json = serde_json::to_value(&account).unwrap();
        assert!(json.get("password").is_none() && json.get("remember_token").is_none());

        let same_hash = Account::factory()
            .count(2)
            .sequence(|row, _, index| row.name(format!("批次{index}")))
            .create()
            .await?;
        assert_ne!(same_hash[0].id, same_hash[1].id);
        assert_eq!(same_hash[0].password, same_hash[1].password);
        assert!(hash::check("fixture-password", &same_hash[0].password).await);
        let repeated = create!(Account::factory() { name: "另一工厂操作" }).await?;
        let overridden =
            create!(Account::factory() { name: "覆盖相同明文", password: "fixture-password" })
                .await?;
        assert_eq!(repeated.password, same_hash[0].password);
        assert_ne!(overridden.password, repeated.password);
        assert!(hash::check("fixture-password", &overridden.password).await);

        account
            .update()
            .password("updated-password")
            .remember_token(None::<&str>)
            .await?;
        assert!(hash::check("updated-password", &account.password).await);
        assert!(account.remember_token.is_none());
        let existing_hash = hash::make("persisted-hash")
            .await
            .map_err(DatabaseError::AttributeHashing)?;
        account.update().password(existing_hash.as_str()).await?;
        assert_ne!(account.password, existing_hash);
        assert!(hash::check(existing_hash.as_str(), &account.password).await);
        account.password = existing_hash.clone();
        account.remember_token = Some(RememberToken::from("dirty-token"));
        account.save().await?;
        let stored = Account::find_or_fail(account.id).await?;
        assert_eq!(stored.password, existing_hash);
        assert_eq!(
            stored.remember_token.as_ref().unwrap().as_str(),
            "dirty-token"
        );
        assert!(format!("{:?}", stored.password).contains("[redacted]"));
        assert!(!format!("{:?}", stored.remember_token).contains("dirty-token"));

        let projected = Account::query()
            .filter(Account::id.eq(account.id))
            .value(Account::password)
            .await?
            .unwrap();
        assert_eq!(projected, existing_hash);
        assert!(PasswordHash::decode_query_value(Value::from(1_i64)).is_err());
        assert!(RememberToken::decode_query_value(Value::from(1_i64)).is_err());

        assert_eq!(
            Account::insert([row!(Account {
                name: "批量插入",
                password: "inserted-password"
            })])
            .await?,
            1
        );
        assert_eq!(
            Account::factory()
                .count(1)
                .sequence(|row, _, _| row.name("直接工厂插入"))
                .insert()
                .await?,
            1
        );
        let inserted = Account::first_where(Account::name.eq("批量插入"))
            .await?
            .unwrap();
        assert!(hash::check("inserted-password", &inserted.password).await);
        let predicate = Account::query().filter(Account::id.eq(inserted.id));
        assert_eq!(predicate.update().password("mass-password").await?, 1);
        assert!(
            hash::check(
                "mass-password",
                Account::find_or_fail(inserted.id).await?.password
            )
            .await
        );
        assert_eq!(connection.table("typed_credentials").count().await?, 7);
        connection
            .get_schema_builder()
            .drop("typed_credentials")
            .await?;
        Ok(())
    }
}

mod create_hook_consumer {
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    };

    use openrust::{
        database::{
            Connection, DatabaseError, DatabaseFuture, DatabaseResult, Db, Value,
            eloquent::{
                Attributes, Model as _, Observer,
                concerns::{ModelEvent, ModelEventResponse},
                factories::{Factory, FactoryRecords},
            },
            query::col,
        },
        foundation::Application,
        model::{
            BelongsTo, CreateMany, Draft, Faker, Fill, HasMany, Hooks, IntoCreate, create, factory,
            model, row,
        },
    };

    #[model(table = "eager_authors")]
    struct Owner {
        id: i64,
        mentor_id: Option<i64>,
        #[has_many(foreign_key = "owner_id", filter = Entry::note.eq("关系默认值"))]
        entries: HasMany<Entry>,
        #[has_many(foreign_key = "owner_id", filter = col("hook_creates.note").eq("普通关系条件"))]
        raw_entries: HasMany<Entry>,
        #[has_one(foreign_key = "owner_id")]
        first_entry: openrust::model::HasOne<Option<Entry>>,
    }

    #[model(hooks, table = "hook_creates")]
    struct Entry {
        id: i64,
        label: String,
        note: Option<String>,
        slug: String,
        owner_id: i64,
        #[belongs_to]
        owner: BelongsTo<Owner>,
        created_at: String,
        updated_at: String,
    }

    #[factory(Owner)]
    struct HookOwnerFactory;

    impl HookOwnerFactory {
        fn definition(_fake: &mut Faker) -> impl IntoCreate<Owner> {
            create!(Owner { id: 191_i64 })
        }
    }

    #[factory(Entry)]
    struct HookEntryFactory;

    impl HookEntryFactory {
        fn definition(fake: &mut Faker) -> impl IntoCreate<Entry> {
            create!(Entry {
                label: fake.uuid().to_string(),
                owner: Owner::factory()
            })
        }

        fn noted(self) -> Self {
            self.state(|row, _| row.note("类型化状态"))
        }
    }

    #[derive(Fill)]
    #[fills(Entry)]
    struct Input {
        label: String,
        note: Option<String>,
    }

    impl Hooks for Entry {
        async fn creating(draft: &mut Draft<Self>) -> DatabaseResult<()> {
            assert!(draft.get(Self::id).is_none());
            assert!(draft.get(Self::created_at).is_none());
            assert!(draft.get(Self::updated_at).is_none());
            let label = draft.get(Self::label).expect("创建输入应包含标签");
            let owner = *draft.get(Self::owner_id).expect("创建输入应包含外键");
            if label == "拒绝创建" {
                if owner == 94 {
                    assert!(Owner::find(owner).await?.is_some());
                }
                return Err(DatabaseError::InvalidQuery("创建钩子拒绝此记录"));
            }
            let note = match draft.get(Self::note) {
                Some(Some(note)) => note.as_str(),
                Some(None) => "显式空值",
                None => "未提供",
            };
            let slug = format!("{label}:{owner}:{note}");
            draft.set(Self::slug, slug.clone());
            assert_eq!(draft.get(Self::slug), Some(&slug));
            Ok(())
        }
    }

    struct RecordCreation;

    impl Observer<Entry> for RecordCreation {
        const EVENTS: &'static [ModelEvent] = &[ModelEvent::Created];

        fn created<'a>(
            &'a self,
            entry: &'a mut Entry,
            connection: &'a Connection,
        ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
            Box::pin(async move {
                connection
                    .table("hook_create_audit")
                    .insert(&[Attributes::from([("entry_id".into(), entry.id.into())])])
                    .await?;
                Ok(ModelEventResponse::Continue)
            })
        }
    }

    pub fn observe(app: &Application) -> DatabaseResult<()> {
        <Entry as openrust::model::Model>::observe(app, RecordCreation)?;
        super::update_hook_consumer::observe(app)
    }

    #[tokio::test]
    async fn zero_factory_rows_need_no_application() {
        let inserted = Factory::<Entry>::new(|| panic!("空批次读取了工厂定义"))
            .count(0)
            .insert()
            .await
            .unwrap();
        assert_eq!(inserted, 0);
    }

    #[test]
    fn owned_factory_requires_application_when_built() {
        fn outside() -> Factory<Entry> {
            Factory::<Entry>::new(|| panic!("没有应用时不应运行工厂定义"))
        }

        let panics = [
            std::panic::catch_unwind(|| drop(outside().create())),
            std::panic::catch_unwind(|| drop(create!((outside()) { note: "应用外" }))),
            std::panic::catch_unwind(|| drop(outside().count(1).create())),
            std::panic::catch_unwind(|| drop(outside().count(1).insert())),
        ];
        for panic in panics {
            let message = panic.expect_err("构建操作时应报缺少应用作用域");
            assert_eq!(
                message.downcast_ref::<&str>(),
                Some(&"模型工厂必须在应用作用域内求值")
            );
        }
        drop(outside().count(0).create());
    }

    async fn exercise_direct_factories(connection: &Connection) -> DatabaseResult<()> {
        let factory = |label: &'static str| {
            Factory::<Entry>::new(move || {
                Attributes::from([
                    ("label".into(), label.into()),
                    ("owner_id".into(), 2_i64.into()),
                ])
            })
        };
        let direct = factory("直接工厂")
            .after_making(|entry| {
                assert_eq!(entry.slug, "直接工厂:2:未提供");
                Ok(())
            })
            .create()
            .await?;
        assert!(direct.id > 0);
        let audit = || connection.table("hook_create_audit");
        let calls = Arc::new(AtomicUsize::new(0));
        let callback_calls = Arc::clone(&calls);
        let lifecycle = Arc::new(Mutex::new(Vec::new()));
        let definition_steps = Arc::clone(&lifecycle);
        let state_steps = Arc::clone(&lifecycle);
        connection.flush_query_log();
        let pending = Factory::<Entry>::with_faker(move |faker| {
            definition_steps.lock().unwrap().push("定义");
            Attributes::from([
                ("label".into(), faker.name().into()),
                ("owner_id".into(), 2_i64.into()),
            ])
        })
        .state(move |attributes| {
            assert!(matches!(&attributes["label"], Value::Text(name) if !name.is_empty()));
            state_steps.lock().unwrap().push("状态");
            Attributes::from([("label".into(), "工厂状态标签".into())])
        })
        .after_creating_mut(move |entry| {
            assert_eq!(entry.slug, "类型化直接创建:2:构建器说明");
            callback_calls.fetch_add(1, Ordering::Relaxed);
            Ok(())
        })
        .create()
        .label("类型化直接创建")
        .note("构建器说明");
        assert!(connection.get_query_log().is_empty());
        assert_eq!(calls.load(Ordering::Relaxed), 0);
        assert_eq!(lifecycle.lock().unwrap().as_slice(), ["定义", "状态"]);
        let recorded = audit().count().await?;
        connection.flush_query_log();
        let created = pending.await?;
        assert!(!connection.get_query_log().is_empty());
        assert_eq!(created.label, "类型化直接创建");
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        assert_eq!(lifecycle.lock().unwrap().as_slice(), ["定义", "状态"]);
        assert_eq!(audit().count().await?, recorded + 1);

        let owner = Owner::find(2).await?.unwrap();
        let quiet = factory("静默创建初始标签")
            .r#for(
                Entry::owner,
                Factory::<Owner>::new(|| panic!("已覆盖所属模型不应运行工厂定义")),
            )
            .create()
            .owner(&owner)
            .label("构建器静默创建")
            .quietly()
            .await?;
        assert_eq!(quiet.slug, "构建器静默创建:2:未提供");
        assert_eq!(audit().count().await?, recorded + 1);
        assert!(Owner::find(81).await?.is_none());

        let invalid_factory = || {
            Factory::<Entry>::try_with_faker(|_| Err(DatabaseError::InvalidQuery("工厂定义错误")))
        };
        connection.flush_query_log();
        assert!(matches!(
            invalid_factory().create().label("不能覆盖错误").await,
            Err(DatabaseError::InvalidQuery("工厂定义错误"))
        ));
        assert!(matches!(
            invalid_factory().count(2).create().await,
            Err(DatabaseError::InvalidQuery("工厂定义错误"))
        ));
        assert!(matches!(
            invalid_factory().count(2).insert().await,
            Err(DatabaseError::InvalidQuery("工厂定义错误"))
        ));
        assert!(connection.get_query_log().is_empty());

        let configured = Arc::new(AtomicUsize::new(0));
        let definitions = Arc::clone(&configured);
        let missing_connection = Factory::<Entry>::with_faker(move |faker| {
            definitions.fetch_add(1, Ordering::Relaxed);
            Attributes::from([("label".into(), faker.name().into())])
        })
        .connection(Some("missing_factory_connection"))
        .create();
        assert_eq!(configured.load(Ordering::Relaxed), 1);
        assert!(matches!(missing_connection.await,
            Err(DatabaseError::UnknownConnection(name)) if name == "missing_factory_connection"));
        assert!(connection.get_query_log().is_empty());

        let failed = factory("直接构建器回调失败")
            .r#for(
                Entry::owner,
                Factory::<Owner>::new(|| Attributes::from([("id".into(), 82_i64.into())])),
            )
            .after_creating_mut(|_| Err(DatabaseError::InvalidQuery("直接创建回调失败")))
            .create()
            .await;
        assert!(matches!(
            failed,
            Err(DatabaseError::InvalidQuery("直接创建回调失败"))
        ));
        assert!(Owner::find(82).await?.is_none());
        assert!(
            Entry::first_where(Entry::label.eq("直接构建器回调失败"))
                .await?
                .is_none()
        );
        assert_eq!(audit().count().await?, recorded + 1);

        let before_quiet = audit().count().await?;
        let quiet = factory("直接工厂静默").create_quietly().await?;
        assert_eq!(quiet.slug, "直接工厂静默:2:未提供");
        assert_eq!(audit().count().await?, before_quiet);

        let made = factory("只构造工厂")
            .make_one(Attributes::from([("slug".into(), "原值".into())]))
            .await?;
        assert_eq!(made.slug, "原值");
        assert!(
            Entry::first_where(Entry::label.eq("只构造工厂"))
                .await?
                .is_none()
        );
        factory("直接工厂插入")
            .insert(Attributes::from([("slug".into(), "保持插入值".into())]))
            .await?;
        assert_eq!(
            Entry::first_where(Entry::label.eq("直接工厂插入"))
                .await?
                .unwrap()
                .slug,
            "保持插入值"
        );
        assert_eq!(audit().count().await?, before_quiet);

        let with_owner =
            Factory::<Entry>::new(|| Attributes::from([("label".into(), "拒绝创建".into())]))
                .r#for(
                    Entry::owner,
                    Factory::<Owner>::new(|| Attributes::from([("id".into(), 94_i64.into())])),
                );
        assert!(matches!(
            with_owner.create_one(Attributes::new()).await,
            Err(DatabaseError::InvalidQuery("创建钩子拒绝此记录"))
        ));
        assert!(Owner::find(94).await?.is_none());
        let retry = with_owner
            .create_with_state(|_| Attributes::from([("label".into(), "工厂重试".into())]))
            .await?;
        assert_eq!(retry.slug, "工厂重试:94:未提供");
        assert!(Owner::find(94).await?.is_some());

        let before_counted = audit().count().await?;
        let empty = Factory::<Entry>::new(|| panic!("空创建批次读取了工厂定义"))
            .count(0)
            .create()
            .await?;
        assert!(empty.is_empty());
        let lifecycle = Arc::new(Mutex::new(Vec::new()));
        let definitions = Arc::clone(&lifecycle);
        let states = Arc::clone(&lifecycle);
        let owners = Arc::clone(&lifecycle);
        let before_write = Arc::clone(&lifecycle);
        let after_write = Arc::clone(&lifecycle);
        connection.flush_query_log();
        let counted: CreateMany<Entry> = Factory::<Entry>::new(move || {
            definitions.lock().unwrap().push("定义".to_owned());
            Attributes::new()
        })
        .count(2)
        .sequence(move |index| {
            states.lock().unwrap().push(format!("状态{index}"));
            Attributes::from([("label".into(), format!("计数工厂{index}").into())])
        })
        .r#for(
            Entry::owner,
            Factory::<Owner>::new(move || {
                owners.lock().unwrap().push("生成所属模型".to_owned());
                Attributes::from([("id".into(), 86_i64.into())])
            }),
        )
        .after_making(move |entry| {
            before_write
                .lock()
                .unwrap()
                .push(format!("构造{}", entry.label));
            Ok(())
        })
        .after_creating_mut(move |entry| {
            assert!(entry.id > 0);
            after_write
                .lock()
                .unwrap()
                .push(format!("创建{}", entry.label));
            Ok(())
        })
        .create()
        .quietly();
        assert_eq!(
            lifecycle.lock().unwrap().as_slice(),
            ["定义", "状态0", "定义", "状态1"]
        );
        assert!(connection.get_query_log().is_empty());
        assert!(Owner::find(86).await?.is_none());
        let models: Vec<Entry> = counted.await?;
        assert_eq!(models[0].slug, "计数工厂0:86:未提供");
        assert_eq!(models[1].slug, "计数工厂1:86:未提供");
        assert_eq!(
            lifecycle.lock().unwrap().as_slice(),
            [
                "定义",
                "状态0",
                "定义",
                "状态1",
                "生成所属模型",
                "构造计数工厂0",
                "创建计数工厂0",
                "构造计数工厂1",
                "创建计数工厂1"
            ]
        );
        assert_eq!(audit().count().await?, before_counted);

        let before_failures = audit().count().await?;
        let records = FactoryRecords::Attributes(vec![
            Attributes::from([("label".into(), "多条工厂首行".into())]),
            Attributes::from([("label".into(), "拒绝创建".into())]),
        ]);
        assert!(matches!(
            factory("批量工厂").create_many(records).await,
            Err(DatabaseError::InvalidQuery("创建钩子拒绝此记录"))
        ));
        assert_eq!(audit().count().await?, before_failures);
        assert!(
            Entry::first_where(Entry::label.eq("多条工厂首行"))
                .await?
                .is_none()
        );

        let fail = factory("计数失败")
            .count(2)
            .sequence(|index| {
                Attributes::from([("label".into(), format!("计数失败{index}").into())])
            })
            .r#for(
                Entry::owner,
                Factory::<Owner>::new(|| Attributes::from([("id".into(), 87_i64.into())])),
            )
            .after_creating_mut(|entry| {
                if entry.label == "计数失败1" {
                    return Err(DatabaseError::InvalidQuery("第二个工厂回调失败"));
                }
                Ok(())
            })
            .create()
            .await;
        assert!(matches!(
            fail,
            Err(DatabaseError::InvalidQuery("第二个工厂回调失败"))
        ));
        assert_eq!(audit().count().await?, before_failures);
        assert!(Owner::find(87).await?.is_none());
        assert!(
            Entry::first_where(Entry::label.eq("计数失败0"))
                .await?
                .is_none()
        );
        assert!(
            Entry::first_where(Entry::label.eq("计数失败1"))
                .await?
                .is_none()
        );
        Ok(())
    }

    async fn exercise_factory_insert(connection: &Connection) -> DatabaseResult<()> {
        let owner = Owner::find(2).await?.unwrap();
        let generated =
            || Factory::<Owner>::new(|| Attributes::from([("id".into(), 83_i64.into())]));
        let factory = |label: &'static str| {
            Factory::<Entry>::new(move || {
                Attributes::from([
                    ("label".into(), label.into()),
                    ("slug".into(), "直接写入".into()),
                ])
            })
        };
        let audit = || connection.table("hook_create_audit");
        let events = audit().count().await?;
        connection.enable_query_log();
        connection.flush_query_log();
        let invalid = factory("待拒绝的外键")
            .parent_attribute("owner_id", generated())
            .count(2)
            .sequence(|index| {
                if index == 0 {
                    Attributes::from([("owner_id".into(), 2_i64.into())])
                } else {
                    Attributes::new()
                }
            })
            .insert()
            .await;
        assert!(
            matches!(invalid, Err(DatabaseError::InvalidQuery(message)) if message.contains("关联记录"))
        );
        assert!(matches!(
            factory("不执行回调").after_creating(|_| async { panic!("直接插入执行了创建后回调") }).count(1).insert().await,
            Err(DatabaseError::InvalidQuery(message)) if message.contains("after_creating")
        ));
        assert!(matches!(
            Factory::<Owner>::new(|| Attributes::from([("id".into(), 83_i64.into())]))
                .has(Owner::entries, factory("不创建子记录"))
                .count(1).insert().await,
            Err(DatabaseError::InvalidQuery(message)) if message.contains("关联记录")
        ));
        assert!(matches!(
            factory("外键未给出").count(1).insert().await,
            Err(DatabaseError::MissingModelColumns { columns, .. }) if columns == ["owner_id"]
        ));
        assert!(connection.get_query_log().is_empty());
        assert!(Owner::find(83).await?.is_none());

        let inserted = factory("关联已有记录")
            .r#for(Entry::owner, &owner)
            .count(1)
            .insert()
            .await?;
        assert_eq!(inserted, 1);
        let inserted = factory("回收已有记录")
            .r#for(Entry::owner, generated())
            .recycle(&owner)
            .count(1)
            .insert()
            .await?;
        assert_eq!(inserted, 1);
        let inserted = factory("覆盖生成外键")
            .r#for(Entry::owner, generated())
            .set("owner_id", 2_i64)
            .count(1)
            .insert()
            .await?;
        assert_eq!(inserted, 1);
        let evaluated = Arc::new(AtomicUsize::new(0));
        let states = Arc::clone(&evaluated);
        let shaped = factory("不同列形状").count(2).sequence(move |index| {
            states.fetch_add(1, Ordering::Relaxed);
            let mut row = Attributes::from([
                ("label".into(), format!("不同列形状{index}").into()),
                ("owner_id".into(), 2_i64.into()),
            ]);
            if index == 1 {
                row.insert("note".into(), "显式备注".into());
            }
            row
        });
        connection.flush_query_log();
        let inserted = shaped.insert();
        assert_eq!(evaluated.load(Ordering::Relaxed), 2);
        assert!(connection.get_query_log().is_empty());
        assert_eq!(inserted.await?, 2);
        assert_eq!(evaluated.load(Ordering::Relaxed), 2);
        assert_eq!(connection.get_query_log().len(), 2);
        let row = Entry::first_where(Entry::label.eq("不同列形状1"))
            .await?
            .unwrap();
        assert_eq!(row.owner_id, 2);
        assert_eq!(row.slug, "直接写入");
        assert_eq!(row.note.as_deref(), Some("显式备注"));
        assert!(!row.created_at.is_empty());
        assert_eq!(row.created_at, row.updated_at);
        assert!(
            Entry::first_where(Entry::label.eq("不同列形状0"))
                .await?
                .unwrap()
                .note
                .is_none()
        );

        let failure = factory("成功的独立语句")
            .set("owner_id", 2_i64)
            .count(2)
            .sequence(|index| {
                if index == 0 {
                    Attributes::new()
                } else {
                    Attributes::from([
                        ("label".into(), "不同列形状1".into()),
                        ("note".into(), "重复标签".into()),
                    ])
                }
            })
            .insert()
            .await;
        assert!(failure.is_err());
        assert!(
            Entry::first_where(Entry::label.eq("成功的独立语句"))
                .await?
                .is_some()
        );

        let bulk = factory("批量直接写入")
            .set("owner_id", 2_i64)
            .count(6_001)
            .sequence(|index| {
                Attributes::from([("label".into(), format!("批量直接写入{index}").into())])
            });
        connection.flush_query_log();
        assert_eq!(bulk.insert().await?, 6_001);
        assert_eq!(connection.get_query_log().len(), 2);
        assert_eq!(audit().count().await?, events);
        assert!(Owner::find(83).await?.is_none());
        Ok(())
    }

    async fn exercise_async_factory_callbacks(connection: &Connection) -> DatabaseResult<()> {
        let audit = || connection.table("hook_create_audit");
        let before_audit = audit().count().await?;
        let before_entries = connection.table("hook_creates").count().await?;
        let children = |label: &'static str| {
            Factory::<Entry>::new(Attributes::new)
                .count(2)
                .sequence(move |index| {
                    Attributes::from([
                        ("label".into(), format!("{label}{index}").into()),
                        ("slug".into(), format!("async-{index}").into()),
                    ])
                })
                .after_creating(|entry| async move {
                    assert!(entry.owner.is_loaded());
                    assert_eq!(entry.owner.id, entry.owner_id);
                    let stored = Entry::find_or_fail(entry.id).await?;
                    assert_eq!(stored.slug, entry.slug);
                    let on = entry.get_connection()?;
                    let siblings = on
                        .table("hook_creates")
                        .r#where("owner_id", "=", entry.owner_id)
                        .count()
                        .await?;
                    assert_eq!(siblings, if entry.label.ends_with('0') { 1 } else { 2 });
                    on.table("hook_create_audit")
                        .insert(&[Attributes::from([("entry_id".into(), entry.id.into())])])
                        .await?;
                    Ok(())
                })
        };
        let owner = |id| {
            Factory::<Owner>::new(move || Attributes::from([("id".into(), Value::Integer(id))]))
        };
        let created = owner(181)
            .has(Owner::entries, children("异步创建"))
            .after_creating(|owner| async move {
                assert!(owner.entries.is_loaded());
                assert_eq!(owner.entries.len(), 2);
                for entry in &*owner.entries {
                    assert_eq!(entry.owner_id, owner.id);
                    assert_eq!(
                        owner
                            .get_connection()?
                            .table("hook_create_audit")
                            .r#where("entry_id", "=", entry.id)
                            .count()
                            .await?,
                        1
                    );
                }
                Ok(())
            })
            .create()
            .quietly()
            .await?;
        assert_eq!(created.entries.len(), 2);
        assert_eq!(audit().count().await?, before_audit + 2);

        let failed = owner(182)
            .has(Owner::entries, children("异步回滚"))
            .after_creating(|owner| async move {
                assert_eq!(owner.entries.len(), 2);
                assert!(Owner::find(owner.id).await?.is_some());
                Err(DatabaseError::InvalidQuery("异步创建回调回滚"))
            })
            .create()
            .await;
        assert!(matches!(
            failed,
            Err(DatabaseError::InvalidQuery("异步创建回调回滚"))
        ));
        assert!(Owner::find(182_i64).await?.is_none());
        assert_eq!(
            connection.table("hook_creates").count().await?,
            before_entries + 2
        );
        assert_eq!(audit().count().await?, before_audit + 2);
        Ok(())
    }

    async fn exercise_typed_factory(connection: &Connection) -> DatabaseResult<()> {
        let entries = || connection.table("hook_creates");
        let owner = Owner::find_or_fail(2_i64).await?;
        let before = entries().count().await?;
        let factory = Entry::factory().noted();
        let pending = create!((factory.clone()) { label: "类型化工厂目标", owner: &owner });
        assert_eq!(entries().count().await?, before);
        let created = pending.await?;
        assert_eq!(created.slug, "类型化工厂目标:2:类型化状态");
        assert!(Owner::find(191_i64).await?.is_none());

        let created = factory.clone().create().label("延迟声明模型").await?;
        assert_eq!(created.owner.id, 191);
        let models = factory
            .clone()
            .recycle(&owner)
            .count(2)
            .sequence(|row, _, index| row.label(format!("类型化工厂批次{index}")))
            .after_creating(|entry| async move {
                assert_eq!(
                    Entry::find_or_fail(entry.id).await?.owner_id,
                    entry.owner_id
                );
                Ok(())
            })
            .create()
            .quietly()
            .await?;
        assert_eq!(
            models
                .iter()
                .map(|entry| entry.label.as_str())
                .collect::<Vec<_>>(),
            ["类型化工厂批次0", "类型化工厂批次1"]
        );
        assert!(models.iter().all(|entry| entry.owner_id == 2));

        let failed = factory
            .clone()
            .state(|row, _| row.owner(Owner::factory().state(|owner, _| owner.id(192_i64))))
            .after_creating(|_| async {
                Err(DatabaseError::InvalidQuery("类型化工厂回调回滚"))
            })
            .create()
            .label("回滚类型化模型")
            .await;
        assert!(matches!(
            failed,
            Err(DatabaseError::InvalidQuery("类型化工厂回调回滚"))
        ));
        assert!(Owner::find(192_i64).await?.is_none());
        assert!(
            Entry::first_where(Entry::label.eq("回滚类型化模型"))
                .await?
                .is_none()
        );

        let existing = owner.clone();
        let inserted = factory
            .clone()
            .state(move |row, _| row.owner(&existing).slug("无钩子批次"))
            .count(2)
            .sequence(|row, _, index| row.label(format!("类型化插入{index}")))
            .insert()
            .await?;
        assert_eq!(inserted, 2);
        assert_eq!(
            Entry::first_where(Entry::label.eq("类型化插入0"))
                .await?
                .unwrap()
                .slug,
            "无钩子批次"
        );
        let inserted = factory
            .clone()
            .recycle(&owner)
            .state(|row, _| row.slug("使用复用所属模型").label("类型化插入复用"))
            .count(1)
            .insert()
            .await?;
        assert_eq!(inserted, 1);
        assert_eq!(
            Entry::first_where(Entry::label.eq("类型化插入复用"))
                .await?
                .unwrap()
                .owner_id,
            owner.id
        );
        assert!(matches!(
            factory.count(1).insert().await,
            Err(DatabaseError::InvalidQuery(_))
        ));

        let parent = Owner::factory()
            .state(|row, _| row.id(193_i64))
            .has(
                Owner::entries,
                Factory::<Entry>::new(|| {
                    Attributes::from([
                        ("label".into(), "具名工厂子模型".into()),
                        ("slug".into(), "固定子模型".into()),
                    ])
                }),
            )
            .create()
            .await?;
        assert_eq!(parent.entries.len(), 1);
        assert_eq!(parent.entries[0].owner.id, parent.id);
        exercise_typed_factory_relations(connection, &owner).await?;
        Ok(())
    }

    async fn exercise_typed_factory_relations(
        connection: &Connection,
        existing: &Owner,
    ) -> DatabaseResult<()> {
        let owner_number = Arc::new(AtomicUsize::new(194));
        let evaluating_owner = Arc::clone(&owner_number);
        let shared = Owner::factory()
            .state(move |row, _| row.id(evaluating_owner.fetch_add(1, Ordering::Relaxed) as i64));
        let pair = Entry::factory().count(2).for_(Entry::owner, shared.clone());
        connection.flush_query_log();
        let pending = pair.clone().create();
        assert_eq!(owner_number.load(Ordering::Relaxed), 194);
        assert!(connection.get_query_log().is_empty());
        let first = pending.await?;
        let second = pair.create().await?;
        assert!(first.iter().all(|entry| entry.owner.id == 194));
        assert!(second.iter().all(|entry| entry.owner.id == 195));
        assert_eq!(owner_number.load(Ordering::Relaxed), 196);

        let literal = Entry::factory()
            .for_(Entry::owner, existing)
            .create()
            .await?;
        assert_eq!(literal.owner.id, existing.id);
        let pairs = [existing, &first[0].owner];
        let recycled = Entry::factory()
            .for_(Entry::owner, shared.clone())
            .recycle(pairs)
            .count(4)
            .create()
            .await?;
        let reused = recycled[0].owner_id;
        assert!(pairs.iter().any(|owner| owner.id == reused));
        assert!(recycled.iter().all(|entry| entry.owner_id == reused));
        let overridden = create!((Entry::factory().for_(Entry::owner, shared.clone())) {
            owner: existing
        })
        .await?;
        assert_eq!(overridden.owner_id, existing.id);
        assert_eq!(owner_number.load(Ordering::Relaxed), 196);

        let inserted = Entry::factory()
            .for_(Entry::owner, shared.clone())
            .recycle(pairs)
            .count(2)
            .sequence(|row, _, index| {
                row.label(format!("复用同一所属模型{index}"))
                    .slug("直接插入")
            })
            .insert()
            .await?;
        assert_eq!(inserted, 2);
        let inserted_first = Entry::first_where(Entry::label.eq("复用同一所属模型0"))
            .await?
            .unwrap();
        let inserted_second = Entry::first_where(Entry::label.eq("复用同一所属模型1"))
            .await?
            .unwrap();
        assert_eq!(inserted_first.owner_id, inserted_second.owner_id);
        assert_eq!(owner_number.load(Ordering::Relaxed), 196);

        let evaluated = Arc::new(AtomicUsize::new(0));
        let building = Arc::clone(&evaluated);
        let nested = Entry::factory()
            .count(2)
            .sequence(move |row, _, index| {
                building.fetch_add(1, Ordering::Relaxed);
                row.label(format!("类型化子模型{index}"))
            })
            .after_creating(|entry| async move {
                assert_eq!(entry.owner.id, 197);
                let siblings = Entry::query()
                    .filter(Entry::owner_id.eq(entry.owner_id))
                    .count()
                    .await?;
                assert_eq!(siblings, if entry.label.ends_with('0') { 1 } else { 2 });
                Ok(())
            });
        connection.flush_query_log();
        let pending = Owner::factory()
            .state(|row, _| row.id(197_i64))
            .has(Owner::entries, nested)
            .create();
        assert_eq!(evaluated.load(Ordering::Relaxed), 2);
        assert!(connection.get_query_log().is_empty());
        let parent = pending.await?;
        assert_eq!(parent.entries[0].label, "类型化子模型0");
        assert_eq!(parent.entries[1].label, "类型化子模型1");
        assert_eq!(parent.entries[1].note.as_deref(), Some("关系默认值"));

        let single = Owner::factory()
            .state(|row, _| row.id(198_i64))
            .has(
                Owner::first_entry,
                Entry::factory().state(|row, _| row.label("单条工厂关系")),
            )
            .create()
            .await?;
        assert_eq!(single.first_entry.as_ref().unwrap().owner.id, single.id);
        assert!(
            std::panic::catch_unwind(|| {
                drop(Owner::factory().has(Owner::first_entry, Entry::factory().count(1)));
            })
            .is_err()
        );

        let failed = Owner::factory()
            .state(|row, _| row.id(199_i64))
            .has(
                Owner::entries,
                Entry::factory()
                    .count(2)
                    .sequence(|row, _, index| row.label(format!("回滚具名子工厂{index}")))
                    .after_creating(|entry| async move {
                        if entry.label.ends_with('1') {
                            return Err(DatabaseError::InvalidQuery("拒绝第二条具名子记录"));
                        }
                        Ok(())
                    }),
            )
            .create()
            .await;
        assert!(matches!(
            failed,
            Err(DatabaseError::InvalidQuery("拒绝第二条具名子记录"))
        ));
        assert!(Owner::find(199_i64).await?.is_none());
        assert_eq!(
            Entry::query()
                .filter(Entry::owner_id.eq(199_i64))
                .count()
                .await?,
            0
        );
        Ok(())
    }

    pub async fn exercise(connection: &Connection) -> DatabaseResult<()> {
        connection.enable_query_log();
        let mut schema = connection.get_schema_builder();
        schema
            .create("hook_creates", |table| {
                table.id();
                table.string("label", None).unique();
                table.string("note", None).nullable();
                table.string("slug", None);
                table.big_integer("owner_id");
                table.string("created_at", None);
                table.string("updated_at", None);
            })
            .await?;
        schema
            .create("hook_create_audit", |table| {
                table.big_integer("entry_id");
            })
            .await?;

        Box::pin(exercise_creation_hooks(connection)).await?;
        Box::pin(exercise_direct_factories(connection)).await?;
        Box::pin(exercise_factory_insert(connection)).await?;
        Box::pin(exercise_async_factory_callbacks(connection)).await?;
        Box::pin(exercise_typed_factory(connection)).await?;
        Box::pin(super::update_hook_consumer::exercise(connection)).await?;
        schema.drop("hook_create_audit").await?;
        schema.drop("hook_creates").await?;
        Ok(())
    }

    async fn exercise_creation_hooks(connection: &Connection) -> DatabaseResult<()> {
        let owner = Owner::find_or_fail(2).await?;
        let input = Input {
            label: "展开输入".into(),
            note: None,
        };
        let created = create!(Entry {
            owner: &owner,
            ..&input
        })
        .await?;
        assert_eq!(created.slug, "展开输入:2:显式空值");
        assert!(created.id > 0 && !created.created_at.is_empty());
        assert_eq!(Db::table("hook_create_audit")?.count().await?, 1);
        let quiet = Entry::create()
            .label("静默")
            .owner_id(2_i64)
            .quietly()
            .await?;
        assert_eq!(quiet.slug, "静默:2:未提供");
        assert_eq!(Db::table("hook_create_audit")?.count().await?, 1);

        let typed = Entry::first_or_create(
            Entry::label.eq("类型化条件") & Entry::note.eq("类型化值"),
            Entry::create().owner_id(2_i64),
        )
        .found_or_created()
        .await?;
        assert!(typed.was_created());
        assert_eq!(typed.model().slug, "类型化条件:2:类型化值");
        let found = Entry::first_or_create(
            Entry::label.eq("类型化条件"),
            Entry::create().label("拒绝创建").owner_id(2_i64),
        )
        .found_or_created()
        .await?;
        assert!(!found.was_created());
        assert_eq!(found.model().id, typed.model().id);
        let raw = Entry::first_or_create(
            Entry::label.eq("普通条件") & col("hook_creates.note").eq("仅作写入默认值"),
            Entry::create().owner_id(2_i64),
        )
        .await?;
        assert_eq!(raw.note.as_deref(), Some("仅作写入默认值"));
        assert_eq!(raw.slug, "普通条件:2:未提供");
        let override_raw = Entry::first_or_create(
            Entry::label.eq("覆盖条件") & col("hook_creates.note").eq("原值"),
            Entry::create().owner_id(2_i64).note("显式值"),
        )
        .await?;
        assert_eq!(override_raw.slug, "覆盖条件:2:显式值");

        let rela = create!(owner.entries() { label: "关联创建" }).await?;
        assert_eq!(rela.slug, "关联创建:2:关系默认值");
        let related_raw = create!(owner.raw_entries() { label: "普通条件关联" }).await?;
        assert_eq!(related_raw.slug, "普通条件关联:2:未提供");
        assert_eq!(related_raw.note.as_deref(), Some("普通关系条件"));
        let evaluated = Arc::new(AtomicUsize::new(0));
        let definitions = Arc::clone(&evaluated);
        let factory = Factory::<Entry>::new(move || {
            definitions.fetch_add(1, Ordering::Relaxed);
            Attributes::from([("label".into(), "工厂创建".into())])
        })
        .r#for(
            Entry::owner,
            Factory::<Owner>::new(|| panic!("宏覆盖的所属模型不应求值")),
        );
        connection.flush_query_log();
        let pending = create!((factory) { note: "工厂覆盖", owner: &owner });
        assert_eq!(evaluated.load(Ordering::Relaxed), 1);
        assert!(connection.get_query_log().is_empty());
        let factory_entry = pending.await?;
        assert!(!connection.get_query_log().is_empty());
        assert_eq!(factory_entry.slug, "工厂创建:2:工厂覆盖");

        assert!(matches!(
            create!(Entry {
                label: "拒绝创建",
                owner: Owner { id: 94_i64 }
            })
            .await,
            Err(DatabaseError::InvalidQuery("创建钩子拒绝此记录"))
        ));
        assert!(Owner::find(94).await?.is_none());
        let recorded = Db::table("hook_create_audit")?.count().await?;
        assert!(matches!(
            create!([
                Entry {
                    label: "回滚首条",
                    owner_id: 2_i64
                },
                Entry {
                    label: "拒绝创建",
                    owner_id: 2_i64
                },
            ])
            .await,
            Err(DatabaseError::InvalidQuery("创建钩子拒绝此记录"))
        ));
        assert!(
            Entry::first_where(Entry::label.eq("回滚首条"))
                .await?
                .is_none()
        );
        assert_eq!(Db::table("hook_create_audit")?.count().await?, recorded);
        assert_eq!(
            Entry::insert([row!(Entry {
                label: "拒绝创建",
                owner_id: 2_i64,
                slug: "直接插入",
            })])
            .await?,
            1
        );
        assert_eq!(
            Entry::first_where(Entry::label.eq("拒绝创建"))
                .await?
                .unwrap()
                .slug,
            "直接插入"
        );

        Ok(())
    }
}

mod update_hook_consumer {
    use openrust::{
        database::{
            Connection, DatabaseError, DatabaseFuture, DatabaseResult, Db, Value,
            eloquent::{
                Attributes, Model, Observer,
                concerns::{ModelEvent, ModelEventResponse},
            },
            values,
        },
        foundation::Application,
        model::{Changes, Hooks, model, update},
    };

    #[model(hooks, table = "hook_updates")]
    struct Entry {
        id: i64,
        title: String,
        slug: String,
        note: Option<String>,
        score: i64,
        updated_at: String,
    }

    impl Hooks for Entry {
        async fn updating(&mut self, changes: &Changes<Self>) -> DatabaseResult<()> {
            assert!(!changes.is_empty());
            if changes.has(Self::title) {
                assert_eq!(changes.new(Self::title), &self.title);
                match self.title.as_str() {
                    "改写" => {
                        assert_eq!(changes.columns().collect::<Vec<_>>(), ["title", "note"]);
                        assert_eq!(changes.old(Self::title), "原始");
                        assert_eq!(changes.old(Self::note).as_deref(), Some("原始备注"));
                        assert_eq!(changes.new(Self::note), &None);
                        let raw = changes.iter().next().unwrap();
                        assert_eq!(raw.column, "title");
                        assert_eq!(raw.old, Value::Text("原始".into()));
                        assert_eq!(raw.new, Value::Text("改写".into()));
                        assert_eq!(changes.old(Self::score), changes.new(Self::score));
                        assert!(!changes.has(Self::updated_at));
                        self.updated_at = "2001-02-03 04:05:06".into();
                    }
                    "撤销" => {
                        self.title.clone_from(changes.old(Self::title));
                        self.score = *changes.old(Self::score);
                        return Ok(());
                    }
                    "拒绝" => {
                        self.slug = "钩子暂存值".into();
                        return Err(DatabaseError::InvalidQuery("更新钩子拒绝写入"));
                    }
                    "仅本次标题" => {
                        assert!(!changes.has(Self::note));
                        assert_eq!(changes.old(Self::note).as_deref(), Some("内存草稿"));
                        assert_eq!(changes.new(Self::note), changes.old(Self::note));
                    }
                    _ => {}
                }
                self.slug = format!("标题:{}", self.title);
            }
            if changes.has(Self::score) {
                assert_eq!(changes.new(Self::score), &self.score);
                assert_eq!(
                    Entry::find_or_fail(self.id).await?.score,
                    *changes.old(Self::score)
                );
                self.score = self.score.min(20);
            }
            Ok(())
        }
    }

    struct RecordUpdate;

    impl Observer<Entry> for RecordUpdate {
        const EVENTS: &'static [ModelEvent] = &[ModelEvent::Updated];

        fn updated<'a>(
            &'a self,
            entry: &'a mut Entry,
            connection: &'a Connection,
        ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
            Box::pin(async move {
                if entry.title == "监听器失败" {
                    return Err(DatabaseError::InvalidQuery("更新监听器失败"));
                }
                connection
                    .table("hook_update_audit")
                    .insert(&[Attributes::from([("entry_id".into(), entry.id.into())])])
                    .await?;
                Ok(ModelEventResponse::Continue)
            })
        }
    }

    pub fn observe(app: &Application) -> DatabaseResult<()> {
        <Entry as Model>::observe(app, RecordUpdate)
    }

    async fn exercise_pending_fields(connection: &Connection) -> DatabaseResult<()> {
        let mut entry = Entry::create()
            .title("未更新")
            .slug("未更新")
            .note("已保存备注")
            .score(5_i64)
            .await?;
        let first_id = entry.id;
        entry.note = Some("内存草稿".into());
        entry.set_attribute("updated_at", "2003-04-05 06:07:08");
        entry.update().title("仅本次标题").await?;

        let stored = Entry::find_or_fail(first_id).await?;
        assert_eq!(stored.title, "仅本次标题");
        assert_eq!(stored.note.as_deref(), Some("已保存备注"));
        assert_ne!(stored.updated_at, "2003-04-05 06:07:08");
        assert_eq!(entry.note.as_deref(), Some("内存草稿"));
        assert_eq!(
            entry.get_dirty()?,
            Attributes::from([("note".into(), "内存草稿".into())])
        );
        assert!(!entry.state().get_changes().contains_key("note"));

        connection.flush_query_log();
        entry.update().note("内存草稿").await?;
        assert!(
            connection
                .get_query_log()
                .iter()
                .all(|query| !query.query.starts_with("update"))
        );
        update!(entry { score += 2 }).await?;
        let stored = Entry::find_or_fail(first_id).await?;
        assert_eq!(stored.score, 7);
        assert_eq!(stored.note.as_deref(), Some("已保存备注"));
        assert_eq!(
            entry.get_dirty()?,
            Attributes::from([("note".into(), "内存草稿".into())])
        );
        assert!(entry.save().await?);
        assert!(!entry.is_dirty()?);
        assert_eq!(
            Entry::find_or_fail(first_id).await?.note.as_deref(),
            Some("内存草稿")
        );

        let target = Entry::create()
            .title("另一条记录")
            .slug("原别名")
            .note("目标备注")
            .score(7_i64)
            .await?;
        entry.id = target.id;
        entry.update().title("换键更新").await?;
        assert_eq!(Entry::find_or_fail(first_id).await?.title, "仅本次标题");
        let stored = Entry::find_or_fail(target.id).await?;
        assert_eq!(stored.title, "换键更新");
        assert_eq!(stored.note.as_deref(), Some("目标备注"));
        assert_eq!(
            entry.state().get_original().get("id"),
            Some(&Value::Integer(target.id))
        );
        Ok(())
    }

    pub async fn exercise(connection: &Connection) -> DatabaseResult<()> {
        let mut schema = connection.get_schema_builder();
        schema
            .create("hook_updates", |table| {
                table.id();
                table.string("title", None).unique();
                table.string("slug", None);
                table.string("note", None).nullable();
                table.big_integer("score");
                table.string("updated_at", None);
            })
            .await?;
        schema
            .create("hook_update_audit", |table| {
                table.big_integer("entry_id");
            })
            .await?;
        let mut entry = Entry::create()
            .title("原始")
            .slug("原始别名")
            .note("原始备注")
            .score(5_i64)
            .await?;
        let audit = || Db::table("hook_update_audit");
        entry.update().title("改写").note(None::<String>).await?;
        let stored = Entry::find_or_fail(entry.id).await?;
        assert_eq!(stored.slug, "标题:改写");
        assert_eq!(stored.updated_at, "2001-02-03 04:05:06");
        assert_eq!(audit()?.count().await?, 1);

        connection.enable_query_log();
        connection.flush_query_log();
        entry.update().title("改写").await?;
        update!(entry { title: "撤销", score += 3 }).await?;
        assert_eq!(entry.title, "改写");
        assert_eq!(entry.score, 5);
        assert_eq!(
            entry.get_attribute("title"),
            Some(&Value::Text("改写".into()))
        );
        assert!(
            connection
                .get_query_log()
                .iter()
                .all(|query| !query.query.starts_with("update"))
        );
        assert_eq!(audit()?.count().await?, 1);
        assert!(matches!(
            update!(entry { title: "拒绝", score += 1 }).await,
            Err(DatabaseError::InvalidQuery("更新钩子拒绝写入"))
        ));
        assert_eq!(entry.title, "改写");
        assert_eq!(entry.slug, "标题:改写");
        assert_eq!(entry.score, 5);
        let stored = entry.fresh().await?.unwrap();
        assert_eq!(stored.score, 5);
        assert_eq!(stored.slug, "标题:改写");

        connection.flush_query_log();
        update!(entry { score += 4 }).await?;
        assert_eq!(entry.score, 9);
        assert!(
            connection
                .get_query_log()
                .iter()
                .any(|query| { query.query.starts_with("update") && query.query.contains(" + ") })
        );
        connection.flush_query_log();
        update!(entry { score += 30 }).await?;
        assert_eq!(entry.score, 20);
        assert!(
            !connection
                .get_query_log()
                .iter()
                .any(|query| { query.query.starts_with("update") && query.query.contains(" + ") })
        );
        assert_eq!(Entry::find_or_fail(entry.id).await?.score, 20);
        assert_eq!(audit()?.count().await?, 3);
        entry.update().title("静默更新").quietly().await?;
        assert_eq!(entry.slug, "标题:静默更新");
        assert_eq!(audit()?.count().await?, 3);

        let matched =
            Entry::update_or_create(Entry::id.eq(entry.id), Entry::create().title("匹配更新"))
                .found_or_created()
                .await?;
        assert!(!matched.was_created());
        assert_eq!(matched.model().slug, "标题:匹配更新");
        assert_eq!(audit()?.count().await?, 4);
        Entry::query()
            .filter(Entry::id.eq(entry.id))
            .update()
            .title("批量直接更新")
            .await?;
        entry.update_values(values! { title: "直接更新" }).await?;
        assert_eq!(entry.slug, "标题:匹配更新");
        assert_eq!(Entry::find_or_fail(entry.id).await?.title, "直接更新");
        assert_eq!(audit()?.count().await?, 4);

        Box::pin(exercise_pending_fields(connection)).await?;
        let mut retry = Entry::create()
            .title("原名")
            .slug("原别名")
            .score(8)
            .await?;
        let conflict = Entry::create()
            .title("占用名")
            .slug("占用名")
            .score(2)
            .await?;
        retry.note = Some("本地草稿".into());
        let original = retry.state().get_original().clone();
        assert!(retry.update().title("占用名").await.is_err());
        assert_eq!(retry.title, "原名");
        assert_eq!(retry.slug, "原别名");
        assert_eq!(retry.note.as_deref(), Some("本地草稿"));
        assert_eq!(retry.state().get_original(), &original);
        conflict.delete().await?;
        retry.update().title("占用名").await?;
        assert_eq!(Entry::find_or_fail(retry.id).await?.title, "占用名");
        assert!(matches!(
            retry.update().title("监听器失败").await,
            Err(DatabaseError::InvalidQuery("更新监听器失败"))
        ));
        assert_eq!(retry.title, "监听器失败");
        assert_eq!(retry.slug, "标题:监听器失败");
        assert_eq!(
            retry.state().get_original().get("title"),
            Some(&"监听器失败".into())
        );
        assert_eq!(Entry::find_or_fail(retry.id).await?.title, "监听器失败");
        schema.drop("hook_update_audit").await?;
        schema.drop("hook_updates").await?;
        Ok(())
    }
}

mod delete_consumer {
    use openrust::{
        database::{
            Connection, DatabaseError, DatabaseFuture, DatabaseResult, Db,
            eloquent::{
                Attributes, Observer,
                concerns::{ModelEvent, ModelEventResponse},
            },
        },
        foundation::Application,
        model::{Hooks, model},
    };

    #[model(hooks, table = "hook_deletes")]
    struct Entry {
        id: i64,
        label: String,
    }

    impl Hooks for Entry {
        async fn deleting(&self) -> DatabaseResult<()> {
            match self.label.as_str() {
                "受保护" => return Err(DatabaseError::InvalidQuery("删除钩子拒绝此记录")),
                "批量停止"
                    if Db::table("hook_deletes")?
                        .r#where("label", "=", "批量停止")
                        .count()
                        .await?
                        == 1 =>
                {
                    return Err(DatabaseError::InvalidQuery("删除钩子停止余下批次"));
                }
                "提前删除" => {
                    Db::table("hook_deletes")?
                        .r#where("id", "=", self.id)
                        .delete()
                        .await?;
                }
                _ => {}
            }
            Ok(())
        }
    }

    struct RecordDeletion;

    impl Observer<Entry> for RecordDeletion {
        const EVENTS: &'static [ModelEvent] = &[ModelEvent::Deleted];

        fn deleted<'a>(
            &'a self,
            model: &'a mut Entry,
            connection: &'a Connection,
        ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
            Box::pin(async move {
                connection
                    .table("hook_delete_audit")
                    .insert(&[Attributes::from([("entry_id".into(), model.id.into())])])
                    .await?;
                Ok(ModelEventResponse::Continue)
            })
        }
    }

    pub fn observe(app: &Application) -> DatabaseResult<()> {
        <Entry as openrust::model::Model>::observe(app, RecordDeletion)
    }

    async fn entry(label: &str) -> DatabaseResult<Entry> {
        Entry::create().label(label).await
    }

    pub async fn exercise(connection: &Connection) -> DatabaseResult<()> {
        let mut schema = connection.get_schema_builder();
        schema
            .create("hook_deletes", |table| {
                table.id();
                table.string("label", None);
            })
            .await?;
        schema
            .create("hook_delete_audit", |table| {
                table.big_integer("entry_id");
            })
            .await?;

        let mut first = entry("原记录").await?;
        let first_id = first.id;
        let second_id = entry("当前主键").await?.id;
        first.id = second_id;
        let _: () = first.delete().await?;
        assert!(Entry::find(first_id).await?.is_some());
        assert!(Entry::find(second_id).await?.is_none());
        assert_eq!(
            Db::table("hook_delete_audit")?
                .r#where("entry_id", "=", second_id)
                .count()
                .await?,
            1
        );

        let quiet = entry("静默删除").await?;
        let quiet_id = quiet.id;
        let _: () = quiet.delete_quietly().await?;
        assert!(Entry::find(quiet_id).await?.is_none());
        assert_eq!(Db::table("hook_delete_audit")?.count().await?, 1);

        let protected = entry("受保护").await?;
        let protected_id = protected.id;
        for result in [
            protected.clone().delete().await,
            protected.delete_quietly().await,
        ] {
            assert!(matches!(
                result,
                Err(DatabaseError::InvalidQuery("删除钩子拒绝此记录"))
            ));
        }
        assert!(Entry::find(protected_id).await?.is_some());
        assert_eq!(Db::table("hook_delete_audit")?.count().await?, 1);

        let removed_in_hook = entry("提前删除").await?.id;
        assert_eq!(Entry::destroy([removed_in_hook, -1]).await?, 0);
        assert!(Entry::find(removed_in_hook).await?.is_none());
        assert_eq!(
            Db::table("hook_delete_audit")?
                .r#where("entry_id", "=", removed_in_hook)
                .count()
                .await?,
            1
        );

        let pair = [entry("批量停止").await?.id, entry("批量停止").await?.id];
        assert!(matches!(
            Entry::destroy(pair.as_slice()).await,
            Err(DatabaseError::InvalidQuery("删除钩子停止余下批次"))
        ));
        assert_eq!(Entry::find_many(pair).await?.len(), 1);

        schema.drop("hook_delete_audit").await?;
        schema.drop("hook_deletes").await?;
        Ok(())
    }
}

mod replica_consumer {
    use openrust::{
        database::{Connection, DatabaseError, DatabaseResult},
        model::{BelongsTo, Replica, create, model},
        str::{Ulid, Uuid},
    };

    use super::DeclaredAuthor;

    #[model(table = "replica_posts")]
    struct ReplicaPost {
        id: i64,
        #[column("display_label")]
        label: String,
        nickname: Option<String>,
        #[default]
        score: i64,
        payload: Vec<u8>,
        author_id: i64,
        #[belongs_to]
        author: BelongsTo<DeclaredAuthor>,
        created_at: String,
        updated_at: String,
    }

    #[model(table = "replica_uuid")]
    struct UuidEntry {
        id: Uuid,
        label: String,
    }

    #[derive(
        Clone, Debug, Default, PartialEq, openrust::Newtype, serde::Serialize, serde::Deserialize,
    )]
    #[serde(transparent)]
    struct EntryId(Ulid);

    #[model(table = "replica_ulid")]
    struct UlidEntry {
        id: EntryId,
        label: String,
    }

    #[model(table = "replica_manual")]
    struct ManualEntry {
        id: String,
        label: String,
    }

    pub async fn exercise(connection: &Connection) -> DatabaseResult<()> {
        let mut schema = connection.get_schema_builder();
        schema
            .create("replica_posts", |table| {
                table.id();
                table.string("display_label", None);
                table.string("nickname", None).nullable();
                table.big_integer("score").default(7_i64);
                table.binary("payload");
                table.big_integer("author_id");
                table.string("created_at", None);
                table.string("updated_at", None);
            })
            .await?;
        schema
            .create("replica_uuid", |table| {
                table.uuid("id").primary();
                table.string("label", None);
            })
            .await?;
        schema
            .create("replica_ulid", |table| {
                table.ulid("id").primary();
                table.string("label", None);
            })
            .await?;
        schema
            .create("replica_manual", |table| {
                table.string("id", None).primary();
                table.string("label", None);
            })
            .await?;

        let old_time = "2000-01-01 00:00:00";
        let mut original = create!(ReplicaPost {
            label: "初始记录",
            nickname: "旧昵称",
            score: 9_i64,
            payload: vec![1_u8, 2],
            author_id: 2_i64,
            created_at: old_time,
            updated_at: old_time,
        })
        .await?;
        original.load(ReplicaPost::author).await?;
        original.payload = vec![0, 255, 17];
        original.score = 12;
        let input: Replica<'_, ReplicaPost> = original.replicate();
        let copy = create!(ReplicaPost {
            label: "同值副本",
            ..input
        })
        .await?;
        assert_ne!(copy.id, original.id);
        assert_ne!(copy.created_at, old_time);
        assert_ne!(copy.updated_at, old_time);
        assert_eq!(copy.label, "同值副本");
        assert_eq!(copy.score, 12);
        assert_eq!(copy.payload, [0, 255, 17]);
        assert_eq!(copy.author_id, 2);
        assert_eq!(copy.nickname.as_deref(), Some("旧昵称"));
        assert!(!copy.author.is_loaded());
        assert!(original.author.is_loaded());

        let defaults = ReplicaPost::create()
            .fill(
                original
                    .replicate()
                    .except((ReplicaPost::nickname, ReplicaPost::score)),
            )
            .label("默认值副本")
            .await?;
        assert_eq!((defaults.nickname, defaults.score), (None, 7));
        assert!(matches!(
            create!(ReplicaPost { ..original.replicate().except([ReplicaPost::label]) }).await,
            Err(DatabaseError::MissingModelColumns { columns, .. }) if columns == ["display_label"]
        ));
        assert_eq!(ReplicaPost::query().count().await?, 3);
        let stored = ReplicaPost::find_or_fail(original.id).await?;
        assert_eq!(
            (stored.label.as_str(), stored.score, stored.payload),
            ("初始记录", 9, vec![1, 2])
        );

        let uuid = create!(UuidEntry {
            label: "UUID 原件"
        })
        .await?;
        let uuid_copy = create!(UuidEntry { ..uuid.replicate() }).await?;
        assert_eq!(uuid_copy.label, uuid.label);
        assert_ne!(uuid_copy.id, uuid.id);
        assert_eq!(uuid_copy.id.get_version_num(), 7);

        let ulid = create!(UlidEntry {
            label: "ULID 原件"
        })
        .await?;
        let ulid_copy = create!(UlidEntry { ..ulid.replicate() }).await?;
        assert_eq!(ulid_copy.label, ulid.label);
        assert_ne!(ulid_copy.id, ulid.id);

        let manual = create!(ManualEntry {
            id: "source",
            label: "自定义主键"
        })
        .await?;
        assert!(matches!(
            create!(ManualEntry { ..manual.replicate() }).await,
            Err(DatabaseError::MissingModelColumns { columns, .. }) if columns == ["id"]
        ));
        let manual_copy = create!(ManualEntry {
            id: "copy",
            ..manual.replicate()
        })
        .await?;
        assert_eq!(
            (manual_copy.id.as_str(), manual_copy.label),
            ("copy", manual.label)
        );

        for table in [
            "replica_posts",
            "replica_uuid",
            "replica_ulid",
            "replica_manual",
        ] {
            schema.drop(table).await?;
        }
        Ok(())
    }
}

async fn exercise_declared_filter_defaults(connection: &Connection) -> DatabaseResult<()> {
    for sql in [
        "CREATE TABLE case_filter_boards (id BIGINT PRIMARY KEY)",
        "CREATE TABLE case_filter_items (id BIGINT PRIMARY KEY, board_id BIGINT NOT NULL, approved BOOLEAN NOT NULL, review VARCHAR(48), name VARCHAR(48) NOT NULL)",
        "CREATE TABLE case_filter_roles (id BIGINT PRIMARY KEY, active BOOLEAN NOT NULL)",
        "CREATE TABLE case_filter_memberships (board_id BIGINT NOT NULL, role_id BIGINT NOT NULL, level VARCHAR(48) NOT NULL, weight BIGINT DEFAULT 0, note VARCHAR(48), PRIMARY KEY (board_id, role_id, level))",
        "INSERT INTO case_filter_roles VALUES (31, TRUE), (32, TRUE), (33, FALSE), (34, TRUE)",
        "INSERT INTO case_filter_memberships (board_id, role_id, level, weight) VALUES (1, 31, 'member', 10), (1, 32, 'member', 11), (1, 33, 'admin', 12)",
    ] {
        connection.statement(sql, &[]).await?;
    }

    let board = create!(FilterBoard { id: 1 }).await?;
    let created = create!(board.approved_items() {
        id: 10, board_id: 9, approved: false, review: Some("ignored".to_owned()), name: "one"
    })
    .await?;
    assert_eq!(
        (created.board_id, created.approved, created.review),
        (1, true, None)
    );
    let batch = board
        .approved_items()
        .query()
        .filter(FilterItem::name.eq("read scope"))
        .create_many([FilterItem::create().id(11).name("two")])
        .await?;
    assert_eq!(
        (batch[0].board_id, batch[0].approved, batch[0].name.as_str()),
        (1, true, "two")
    );
    create!(FilterBoard {
        id: 2,
        approved_items: [FilterItem {
            id: 12,
            name: "nested",
            ..
        }],
    })
    .await?;
    assert!(FilterItem::query().find_or_fail(12).await?.approved);
    let parent = Factory::<FilterBoard>::new(|| BTreeMap::from([("id".into(), 3_i64.into())]))
        .has(
            FilterBoard::approved_items,
            Factory::<FilterItem>::new(|| {
                BTreeMap::from([
                    ("id".into(), 13_i64.into()),
                    ("name".into(), "factory".into()),
                    ("approved".into(), false.into()),
                ])
            }),
        )
        .create_on(connection)
        .await?;
    assert_eq!(parent.approved_items().sole().await?.id, 13);
    assert_eq!(
        parent.approved_items().descriptor().sole(&parent).await?.id,
        13
    );
    assert_eq!(parent.approved_items().first().await?.unwrap().id, 13);
    assert_eq!(
        parent
            .approved_items()
            .value(FilterItem::name)
            .await?
            .as_deref(),
        Some("factory")
    );
    assert!(parent.approved_items().find(10).await?.is_none());
    let page = board
        .approved_items()
        .order_by(FilterItem::id)
        .paginate(1)
        .await?;
    assert_eq!(page.total(), 2);
    assert_eq!(page.items()[0].id, 10);
    let streamed: Vec<FilterItem> = board
        .approved_items()
        .order_by(FilterItem::id)
        .cursor()
        .try_collect()
        .await?;
    assert_eq!(
        streamed.iter().map(|item| item.id).collect::<Vec<_>>(),
        [10, 11]
    );
    assert!(matches!(
        board.approved_items().sole().await,
        Err(DatabaseError::MultipleModelsFound { .. })
    ));
    let empty = create!(FilterBoard { id: 4 }).await?;
    assert!(!empty.approved_items().exists().await?);
    assert!(empty.approved_items().first().await?.is_none());
    assert!(matches!(
        empty.approved_items().sole().await,
        Err(DatabaseError::ModelNotFound(_))
    ));
    let alternative = create!(board.alternative_items() {
        id: 20, approved: true, review: Some("retained".to_owned()), name: "three"
    })
    .await?;
    assert!(alternative.approved);
    assert_eq!(alternative.review.as_deref(), Some("retained"));
    assert!(matches!(
        create!(board.alternative_items() { id: 21, name: "missing", .. }).await,
        Err(DatabaseError::MissingModelColumns { columns, .. }) if columns == ["approved"]
    ));
    let mut query = board
        .approved_items()
        .query()
        .filter(FilterItem::id.eq(999));
    query.or_where("id", "=", 20);
    assert_eq!(query.count().await?, 0);
    let unreviewed = create!(board.reviewed_items() { id: 22, name: "pending review", .. }).await?;
    assert!(unreviewed.approved);
    assert_eq!(unreviewed.review, None);
    assert_eq!(board.reviewed_items().count().await?, 1);

    let roles = board.admin_roles();
    let admin = FilterRole::query().find_or_fail(31).await?;
    roles
        .attach((&admin, joined!(FilterMembership { level: "member" })))
        .await?;
    assert_eq!(roles.count().await?, 1);
    assert_eq!(roles.get().await?[0].id, 31);
    let admin_key = &admin.id;
    assert_eq!(roles.find(admin_key).await?.unwrap().id, 31);
    assert_eq!(roles.find_or_fail(admin_key).await?.id, 31);
    assert_eq!(roles.first_or_fail().await?.id, 31);
    assert!(matches!(
        roles.find_or_fail(33_i64).await,
        Err(DatabaseError::ModelNotFound("filter_roles"))
    ));
    let matching = roles.find_many([33_i64, 31, 31]).await?;
    assert_eq!(
        matching.iter().map(|role| role.id).collect::<Vec<_>>(),
        [31]
    );
    assert!(roles.find_many(Vec::<i64>::new()).await?.is_empty());
    assert!(roles.exists().await?);
    assert_eq!(roles.sole().await?.id, 31);
    assert_eq!(
        roles.value(FilterMembership::level).await?.as_deref(),
        Some("admin")
    );
    assert_eq!(
        board.admin_roles().query().value(FilterRole::id).await?,
        Some(31)
    );
    assert_eq!(
        board
            .admin_roles()
            .query()
            .count_column("filter_roles.id")
            .await?,
        1
    );
    assert!(matches!(
        roles.filter(FilterRole::id.eq(33)).sole().await,
        Err(DatabaseError::ModelNotFound(_))
    ));
    let duplicate = roles
        .attach([
            (34_i64, joined!(FilterMembership { weight: 4 })),
            (31_i64, FilterMembership::values()),
        ])
        .await;
    assert!(duplicate.is_err());
    assert_eq!(roles.count().await?, 1);
    let linked = board.admin_roles().joined().get().await?;
    assert_eq!(linked.len(), 1);
    assert_eq!(
        (linked[0].join.role_id, linked[0].join.level.as_str()),
        (31, "admin")
    );
    assert_eq!(
        FilterBoard::query()
            .has(FilterBoard::admin_roles)
            .count()
            .await?,
        1
    );
    assert_eq!(roles.detach([32_i64, 33]).await?, 0);
    assert_eq!(
        roles
            .update_join_row([&admin], joined!(FilterMembership { weight: 3 }))
            .await?,
        1
    );
    assert_eq!(
        roles
            .update_join_row(31_i64, FilterMembership::values())
            .await?,
        0
    );
    assert_eq!(
        roles
            .update_join_row(33_i64, joined!(FilterMembership { weight: 99 }))
            .await?,
        0
    );
    let synced: SyncChanges<i64> = roles.sync((34_i64, FilterMembership::values())).await?;
    assert_eq!(synced.detached, [31]);
    assert_eq!(synced.attached, [34]);
    let toggled: SyncChanges<i64> = roles.toggle([31_i64, 34]).await?;
    assert_eq!(toggled.attached, [31]);
    assert_eq!(toggled.detached, [34]);
    assert!(toggled.updated.is_empty());
    assert_eq!(roles.first().await?.expect("切换后保留一个角色").id, 31);
    assert_eq!(roles.detach(admin_key).await?, 1);
    assert_eq!(roles.sync(34_i64).await?.attached, [34]);
    let role = create!(board.admin_roles() { id: 35, active: false }).await?;
    assert!(role.active);
    assert_eq!(roles.get().await?.len(), 2);
    assert!(matches!(
        roles.sole().await,
        Err(DatabaseError::MultipleModelsFound { .. })
    ));
    assert_eq!(roles.limit(1).count().await?, 1);
    let page = roles.order_by(FilterRole::id.desc()).paginate(1).await?;
    assert_eq!(page.total(), 2);
    assert_eq!(page.items()[0].id, 35);
    assert!(roles.simple_paginate(1).await?.has_more_pages());
    Box::pin(exercise_bound_pivot_projections(&board)).await?;
    Box::pin(exercise_bound_pivot_callback(connection, &board)).await?;
    let unaffected = connection
        .table("filter_memberships")
        .where_in("weight", vec![10_i64.into(), 11_i64.into(), 12_i64.into()])
        .count_column("*")
        .await?;
    assert_eq!(unaffected, 3);

    for table in [
        "filter_memberships",
        "filter_roles",
        "filter_items",
        "filter_boards",
    ] {
        connection.get_schema_builder().drop(table).await?;
    }
    Ok(())
}

async fn exercise_bound_pivot_projections(board: &FilterBoard) -> DatabaseResult<()> {
    use openrust::pagination::CursorOptions;

    let roles = board.admin_roles();
    roles
        .update_join_row(
            35_i64,
            joined!(FilterMembership {
                weight: 5,
                note: Some("selected".to_owned())
            }),
        )
        .await?;
    let roles = roles.constrain_query(|query| {
        query
            .order_by(FilterMembership::weight.desc())
            .order_by(FilterRole::id.desc())
    });
    assert_eq!(roles.pluck(FilterRole::id).await?, [35, 34]);
    assert_eq!(roles.pluck(FilterMembership::weight).await?, [5, 0]);
    assert_eq!(
        roles.pluck(FilterMembership::note).await?,
        [Some("selected".into()), None]
    );
    assert!(
        roles
            .filter(FilterRole::id.eq(33))
            .pluck_typed(FilterRole::id)
            .await?
            .is_empty()
    );
    assert!(
        roles
            .pluck(Column::<FilterRole, String>::new("id"))
            .await
            .is_err()
    );

    let ranked = board
        .admin_roles()
        .query()
        .select(["filter_roles.id as rank"])
        .order_by(col("rank").desc());
    assert_eq!(ranked.pluck_typed(FilterMembership::weight).await?, [5, 0]);

    let first = roles.cursor_paginate(1).await?;
    assert_eq!(first.items()[0].id, 35);
    assert!(
        !first.items()[0]
            .to_array()?
            .keys()
            .any(|name| name.starts_with("orm_cursor_order_"))
    );
    let second = roles
        .cursor_paginate_with(CursorOptions {
            per_page: Some(1),
            cursor: first.next_cursor_value(),
            ..CursorOptions::default()
        })
        .await?;
    assert_eq!(second.items()[0].id, 34);
    assert!(second.next_cursor().is_none());
    let back = roles
        .cursor_paginate_with(CursorOptions {
            per_page: Some(1),
            cursor: second.previous_cursor_value(),
            ..CursorOptions::default()
        })
        .await?;
    assert_eq!(back.items()[0].id, 35);
    assert_eq!(roles.cursor_paginate(0).await?.per_page(), 1);
    assert!(
        roles
            .cursor_paginate_with(CursorOptions {
                per_page: Some(0),
                ..Default::default()
            })
            .await
            .is_err()
    );
    let nullable = board.admin_roles().order_by(FilterMembership::note.asc());
    assert!(nullable.cursor_paginate(2).await.is_err());
    Ok(())
}

async fn exercise_bound_pivot_callback(
    connection: &Connection,
    board: &FilterBoard,
) -> DatabaseResult<()> {
    let roles = board.admin_roles();
    let scoped = board.admin_roles().constrain_query(|query| {
        query
            .filter(col("filter_roles.id").ge(34_i64))
            .order_by(FilterRole::id.desc())
            .limit(1)
    });
    let matching = scoped.find_many([34_i64, 35]).await?;
    assert_eq!(
        matching.iter().map(|role| role.id).collect::<Vec<_>>(),
        [35]
    );
    assert_eq!(
        scoped
            .get()
            .await?
            .iter()
            .map(|role| role.id)
            .collect::<Vec<_>>(),
        [35]
    );
    let change = scoped
        .sync((35_i64, joined!(FilterMembership { weight: 6 })))
        .await?;
    assert_eq!(change.updated, [35]);
    assert!(change.detached.is_empty());
    assert_eq!(roles.count().await?, 2);
    assert_eq!(scoped.detach(34_i64).await?, 0);
    assert_eq!(
        scoped
            .update_join_row(34_i64, joined!(FilterMembership { weight: 98 }))
            .await?,
        0
    );
    assert!(scoped.toggle([35_i64, 34]).await.is_err());
    assert_eq!(roles.count().await?, 2);

    let inside = scoped.clone();
    let rollback = connection
        .transaction_boxed(
            move |transaction| {
                let inside = inside.clone();
                Box::pin(async move {
                    transaction
                        .table("filter_roles")
                        .r#where("id", "=", 35_i64)
                        .update(BTreeMap::from([("active".into(), false.into())]))
                        .await?;
                    let report = inside.sync(34_i64).await?;
                    assert!(report.detached.is_empty());
                    assert_eq!(inside.detach(34_i64).await?, 1);
                    Err::<(), _>(DatabaseError::InvalidQuery("回滚查询回调验收"))
                })
            },
            1,
        )
        .await;
    assert!(matches!(
        rollback,
        Err(DatabaseError::InvalidQuery("回滚查询回调验收"))
    ));
    assert_eq!(roles.count().await?, 2);
    assert_eq!(
        scoped
            .get()
            .await?
            .iter()
            .map(|role| role.id)
            .collect::<Vec<_>>(),
        [35]
    );
    assert_eq!(scoped.toggle(35_i64).await?.detached, [35]);
    assert_eq!(roles.sole().await?.id, 34);
    Ok(())
}

async fn exercise_bound_sync_keys(connection: &Connection) -> DatabaseResult<()> {
    for statement in [
        "CREATE TABLE case_sync_key_groups (id BIGINT PRIMARY KEY)",
        "CREATE TABLE case_sync_key_text_members (code VARCHAR(16) PRIMARY KEY)",
        "CREATE TABLE case_sync_key_small_members (id BIGINT PRIMARY KEY)",
        "CREATE TABLE case_sync_key_text_links (group_id BIGINT, member_id VARCHAR(16), PRIMARY KEY (group_id, member_id))",
        "CREATE TABLE case_sync_key_newtype_links (group_id BIGINT, member_id VARCHAR(16), weight BIGINT NOT NULL DEFAULT 0, PRIMARY KEY (group_id, member_id))",
        "CREATE TABLE case_sync_key_enum_members (code VARCHAR(32) PRIMARY KEY, previous VARCHAR(32))",
        "CREATE TABLE case_sync_key_enum_links (group_id BIGINT, member_id VARCHAR(32), weight BIGINT NOT NULL DEFAULT 0, PRIMARY KEY (group_id, member_id))",
        "CREATE TABLE case_sync_key_small_links (group_id BIGINT, member_id BIGINT, PRIMARY KEY (group_id, member_id))",
        "CREATE TABLE case_sync_key_legacy_links (group_id BIGINT, member_id BIGINT, PRIMARY KEY (group_id, member_id))",
        "INSERT INTO case_sync_key_groups VALUES (1)",
        "INSERT INTO case_sync_key_text_members VALUES ('0012'), ('0200'), ('0300')",
        "INSERT INTO case_sync_key_enum_members VALUES ('enabled', NULL), ('pending_review', 'enabled')",
        "INSERT INTO case_sync_key_small_members VALUES (7)",
    ] {
        connection.statement(statement, &[]).await?;
    }

    let group = SyncKeyGroup::query().find_or_fail(1).await?;
    let first = String::from("0200");
    let second = String::from("0012");
    let text_members = group.text_members();
    let changes: SyncChanges<String> = text_members.sync([&first, &second]).await?;
    assert_eq!(changes.attached, ["0200", "0012"]);
    let changes: SyncChanges<String> = text_members.toggle(&second).await?;
    assert_eq!(changes.detached, ["0012"]);
    assert!(changes.updated.is_empty());
    assert_eq!(
        text_members
            .sync([second.as_str(), first.as_str()])
            .await?
            .attached,
        ["0012"]
    );

    let small_members = group.small_members();
    let number = &7_i16;
    let changes: SyncChanges<i16> = small_members.sync(number).await?;
    assert_eq!(changes.attached, [7]);
    assert!(small_members.sync(70_000_i64).await.is_err());
    let links = || connection.table("sync_key_small_links");
    assert_eq!(links().count_column("*").await?, 1);
    assert_eq!(links().value_untyped("member_id").await?, Value::Integer(7));

    let legacy_members = group.legacy_members();
    let changes: SyncChanges = legacy_members.sync(1_i64).await?;
    assert_eq!(changes.attached, [Value::Integer(1)]);
    let changes: openrust::database::eloquent::relations::ToggleChanges =
        legacy_members.toggle(1_i64).await?;
    assert_eq!(changes.detached, [Value::Integer(1)]);

    Box::pin(exercise_bound_identifier_keys(connection, &group)).await?;
    Box::pin(exercise_bound_newtype_keys(connection, &group)).await?;
    Box::pin(exercise_bound_enum_keys(connection, &group)).await?;
    for table in [
        "sync_key_legacy_links",
        "sync_key_small_links",
        "sync_key_text_links",
        "sync_key_newtype_links",
        "sync_key_enum_links",
        "sync_key_enum_members",
        "sync_key_small_members",
        "sync_key_text_members",
        "sync_key_groups",
    ] {
        connection.get_schema_builder().drop(table).await?;
    }
    Ok(())
}

async fn exercise_bound_enum_keys(
    connection: &Connection,
    group: &SyncKeyGroup,
) -> DatabaseResult<()> {
    use SyncMemberCode::{Active, Invalid, PendingReview};

    let members = group.enum_members();
    let joined_members = group.enum_members().joined();
    assert!(matches!(
        group.invalid_enum_members().attach(PendingReview).await,
        Err(DatabaseError::QueryBinding(_))
    ));
    assert!(members.get().await?.is_empty());
    Box::pin(exercise_direct_enum_queries()).await?;
    Box::pin(exercise_enum_column_comparisons(connection)).await?;
    members.attach(Active).await?;
    assert!(matches!(
        members.attach([PendingReview, Invalid]).await,
        Err(DatabaseError::Encode { .. })
    ));
    assert!(members.find(PendingReview).await?.is_none());
    let keys: &[SyncMemberCode] = &[Active, PendingReview];
    let changes: SyncChanges<SyncMemberCode> = members.sync(keys).await?;
    assert_eq!(changes.attached, [PendingReview]);
    assert!(members.sync([Invalid]).await.is_err());
    assert!(members.find(Invalid).await.is_err());
    assert!(members.find_many([Active, Invalid]).await.is_err());
    assert!(joined_members.find(Invalid).await.is_err());

    let active = &Active;
    assert_eq!(members.find_or_fail(active).await?.code, Active);
    assert_eq!(members.find_many(keys).await?.len(), 2);
    assert_eq!(
        members
            .update_join_row(active, joined!(EnumSyncLink { weight: 9 }))
            .await?,
        1
    );
    let link = joined_members.find_or_fail(active).await?;
    assert_eq!(link.model.code, Active);
    assert_eq!((link.join.member_id, link.join.weight), (Active, 9));
    assert_eq!(
        connection
            .table("sync_key_enum_links")
            .r#where("weight", "=", 9_i64)
            .value_untyped("member_id")
            .await?,
        Value::Text("enabled".into()),
    );
    assert!(members.detach(Invalid).await.is_err());
    assert_eq!(
        members.toggle(PendingReview).await?.detached,
        [PendingReview]
    );
    assert_eq!(members.detach(active).await?, 1);
    assert!(members.get().await?.is_empty());
    Ok(())
}

async fn exercise_declared_column_projections(connection: &Connection) -> DatabaseResult<()> {
    connection
        .statement(
            "CREATE TABLE case_projection_tracks (id BIGINT PRIMARY KEY, plays BIGINT, label VARCHAR(48), recorded_at TIMESTAMP)",
            &[],
        )
        .await?;
    connection
        .statement(
            "INSERT INTO case_projection_tracks VALUES
            (1,5,'100%_Live','2026-11-14 23:59:59'), (2,50,'100XZLive','2026-11-15 22:30:00'),
            (3,0,'100%_live','2026-11-15 23:00:00'), (4,70,'studio','2026-11-16 00:00:00'),
            (5,5,NULL,NULL), (6,NULL,NULL,NULL), (7,10,'live',NULL)",
            &[],
        )
        .await?;

    let query = ProjectionTrack::query;
    let id = ProjectionTrack::id;
    let plays = ProjectionTrack::plays;
    let label = ProjectionTrack::label;
    let recorded = ProjectionTrack::recorded_at;

    let read = || query().from("projection_tracks as tracks").find_or_fail(1);
    let before = read().await?;
    assert_eq!(before.plays, Some(5));
    connection
        .statement(
            "ALTER TABLE case_projection_tracks ADD COLUMN rollout_label VARCHAR(40) DEFAULT 'new'",
            &[],
        )
        .await?;
    let after = read().await?;
    assert_eq!(after.plays, before.plays);
    assert_eq!(after.get_attribute("rollout_label"), None);
    let widened = query().select(["*"]).find_or_fail(1).await?;
    assert_eq!(widened.get_attribute("rollout_label"), Some(&"new".into()));

    let ids = |condition| async move {
        let models = query()
            .filter(condition)
            .order_by(id.asc())
            .get_collection()
            .await?;
        Ok::<_, DatabaseError>(models.iter().map(|track| track.id).collect::<Vec<_>>())
    };

    assert_eq!(ids(label.like("100%Live")).await?, [1, 2, 3]);
    assert_eq!(ids(label.like_case_sensitive("100%Live")).await?, [1, 2]);
    assert_eq!(ids(label.starts_with("100%_")).await?, [1, 3]);
    assert_eq!(ids(label.ends_with("live")).await?, [1, 2, 3, 7]);
    assert_eq!(ids(!label.contains("%_")).await?, [2, 4, 7]);
    let date: openrust::time::civil::Date = "2026-11-15".parse().unwrap();
    let time: openrust::time::civil::Time = "22:30:00".parse().unwrap();
    assert_eq!(
        ids(recorded.date().eq(date) & recorded.time().eq(time)).await?,
        [2]
    );
    assert_eq!(
        ids(recorded.year().eq(2026) & recorded.month().eq(11) & recorded.day().eq(16)).await?,
        [4]
    );
    let now = openrust::support::Date::from_utc(
        "2026-11-15T22:30:00Z".parse().unwrap(),
        openrust::support::DateTimezone::UTC,
    );
    openrust::support::facades::Date::with_test_now(Some(now), async {
        assert_eq!(ids(recorded.is_past()).await?, [1]);
        assert_eq!(ids(recorded.is_future()).await?, [3, 4]);
        assert_eq!(ids(recorded.is_today()).await?, [2, 3]);
        assert_eq!(ids(recorded.is_before_today()).await?, [1]);
        assert_eq!(ids(!recorded.is_after_today()).await?, [1, 2, 3]);
        Ok::<_, DatabaseError>(())
    })
    .await
    .map_err(DatabaseError::QueryDate)??;
    assert_eq!(
        query()
            .from("projection_tracks as recording")
            .filter(label.contains("%_") & recorded.date().eq(date))
            .order_by(id.asc())
            .model_keys()
            .await?,
        [3.into()]
    );

    let quiet = query().filter(plays.lt(10));
    assert_eq!(ids(id.is_in(quiet.select_column(id)?)).await?, [1, 3, 5]);
    assert_eq!(
        ids(plays.gt(query().select_column(plays.avg())?)).await?,
        [2, 4]
    );
    assert_eq!(
        ids(plays.eq(query().select_column(plays.min())?)).await?,
        [3]
    );
    assert_eq!(
        ids(plays.eq(query().select_column(plays.max())?)).await?,
        [4]
    );
    let quiet_total = query().filter(plays.lt(10)).select_column(plays.sum())?;
    assert_eq!(ids(plays.eq(quiet_total)).await?, [7]);
    assert_eq!(
        ids(plays.lt(query().select_column(id.count())?)).await?,
        [1, 3, 5]
    );
    assert_eq!(
        ids(plays.lt(query().select_column(plays.count_distinct())?)).await?,
        [3]
    );

    let early_total = query()
        .from("projection_tracks as sample")
        .with_global_scope(
            "early",
            |query: &mut openrust::database::eloquent::Builder<'_, ProjectionTrack>| {
                query.r#where("sample.id", "<=", 3);
                Ok(())
            },
        )?
        .select([id.expr()])
        .select_column(plays.sum().alias("plays_total"))?;
    assert_eq!(early_total.get_columns(), ["plays_total"]);
    assert_eq!(ids(plays.gt(early_total)).await?, [4]);

    let row = query()
        .filter(id.lt(0))
        .select([plays.count().alias("tracked"), plays.sum().alias("total")])
        .to_base()?
        .first_row()
        .await?
        .expect("空集聚合仍返回一行");
    assert_eq!(
        i64::decode_query_value(row.get("tracked").unwrap().clone())?,
        0
    );
    assert_eq!(row.get("total"), Some(&Value::Null));

    let row = query()
        .filter(id.eq(1))
        .select(("id", plays.expr()))
        .add_select(("id", (plays.expr() * 2).alias("doubled")))
        .to_base()?
        .first_row()
        .await?
        .expect("编号为 1 的记录应存在");
    assert_eq!(row.get("id"), Some(&1.into()));
    assert_eq!(row.get("plays"), Some(&5.into()));
    assert_eq!(row.get("doubled"), Some(&10.into()));
    let highest = query().filter(id.le(2)).select_column(plays.max())?;
    let row = query()
        .add_select([highest.alias("highest")])
        .filter(id.eq(1))
        .to_base()?
        .first_row()
        .await?
        .expect("编号为 1 的记录应存在");
    assert_eq!(row.get("plays"), Some(&5.into()));
    assert_eq!(row.get("highest"), Some(&50.into()));
    let lower_scores = query().filter(id.le(2)).select([plays.max()]);
    assert_eq!(
        query()
            .filter(col("plays").gt(Db::expr(lower_scores)))
            .model_keys()
            .await?,
        [4.into()]
    );
    let selected = query().filter(plays.gt(5)).select([id.expr()]);
    assert_eq!(
        query()
            .filter(col("id").is_in(selected))
            .order_by(id.asc())
            .model_keys()
            .await?,
        [2.into(), 4.into(), 7.into()]
    );
    let high = query().filter(plays.ge(70));
    assert_eq!(
        query()
            .filter(Db::all([
                Some(Db::exists(high)),
                None,
                Some(Db::any([id.eq(1), id.eq(4)]))
            ]))
            .order_by(id.asc())
            .model_keys()
            .await?,
        [1.into(), 4.into()]
    );
    assert!(matches!(
        query()
            .select_column(plays.max().alias(""))?
            .first_row()
            .await,
        Err(DatabaseError::InvalidQuery(_))
    ));
    Box::pin(exercise_model_unions(connection)).await?;
    Box::pin(exercise_grouped_aggregates(connection)).await?;
    connection
        .get_schema_builder()
        .drop("projection_tracks")
        .await
}

async fn exercise_model_unions(connection: &Connection) -> DatabaseResult<()> {
    let query = ProjectionTrack::query;
    let id = ProjectionTrack::id;
    let plays = ProjectionTrack::plays;

    let selected = Db::union([
        query().filter(plays.ge(5)),
        query().filter(id.is_in([1, 3, 6])),
    ])?
    .order_by(id.asc())
    .offset(2)
    .limit(3);
    assert_eq!(selected.pluck(plays).await?, [Some(0), Some(70), Some(5)]);
    assert_eq!(selected.value(plays).await?, Some(Some(0)));
    assert_eq!(
        selected.pluck("plays").await?,
        [Value::from(0), Value::from(70), Value::from(5)]
    );

    assert_eq!(query().filter(id.eq(6)).value(plays).await?, Some(None));
    assert_eq!(query().filter(id.eq(-1)).value(plays).await?, None);
    assert_eq!(query().limit(0).value(plays).await?, None);
    assert_eq!(
        query().filter(id.eq(1)).value_column(plays).await?,
        Value::from(5)
    );
    assert_eq!(
        query()
            .from("projection_tracks as selected")
            .filter(id.eq(1))
            .value_column("plays")
            .await?,
        Value::from(5)
    );
    assert_eq!(
        query().filter(id.eq(1)).pluck_values(plays).await?,
        [Value::from(5)]
    );

    let repeated = Db::union_all([query().filter(id.le(2)), query().filter(id.eq(1))])?;
    assert_eq!(repeated.order_by(id.asc()).pluck(id).await?, [1, 1, 2]);
    let limited = Db::union([
        query().order_by(id.desc()).limit(2),
        query().order_by(id.asc()).limit(1),
    ])?;
    assert_eq!(limited.order_by(id.asc()).pluck(id).await?, [1, 6, 7]);

    let early = query().filter(plays.ge(5)).with_global_scope(
        "early",
        |query: &mut openrust::database::eloquent::Builder<'_, ProjectionTrack>| {
            query.r#where("projection_tracks.id", "<=", 3);
            Ok(())
        },
    )?;
    let scoped = openrust::db::union([early, query().filter(id.eq(7))]).filter(id.ge(2));
    assert_eq!(scoped.order_by(id.asc()).pluck(id).await?, [2, 7]);

    let authors = Db::union([
        DeclaredAuthor::query()
            .filter(DeclaredAuthor::id.eq(1))
            .with(DeclaredAuthor::posts),
        DeclaredAuthor::query().filter(DeclaredAuthor::id.eq(2)),
    ])?
    .order_by(DeclaredAuthor::id.asc())
    .get_collection()
    .await?;
    assert_eq!(
        authors.iter().map(|author| author.id).collect::<Vec<_>>(),
        [1, 2]
    );
    assert!(authors.iter().all(|author| author.relation_loaded("posts")));

    let raw = Db::union([
        connection
            .table("projection_tracks")
            .select(["id"])
            .r#where("id", "=", 1),
        connection
            .table("projection_tracks")
            .select(["id"])
            .r#where("id", "=", 2),
    ])?;
    assert_eq!(
        raw.order_by_column("id", "asc").pluck_values("id").await?,
        [Value::from(1), Value::from(2)]
    );
    let empty =
        std::iter::empty::<openrust::database::eloquent::DeclaredBuilder<ProjectionTrack>>();
    assert!(
        openrust::db::union_all(empty.clone())
            .pluck(id)
            .await
            .is_err()
    );
    assert!(matches!(
        Db::union(empty),
        Err(DatabaseError::InvalidQuery(_))
    ));
    Ok(())
}

async fn exercise_grouped_aggregates(connection: &Connection) -> DatabaseResult<()> {
    use openrust::database::query::{Column as QueryColumn, Conditions};

    let table = || connection.table("projection_tracks");
    let bucket = Expression::new("coalesce(plays, ?)").with_bindings(vec![Value::from(-1)]);
    let marker = QueryColumn::from(Expression::new("? + 0").with_bindings(vec![Value::from(91)]));
    let count = col("*").count();
    let filtered = table()
        .select([
            col("id").min().alias("first_id"),
            marker.alias("selection_marker"),
        ])
        .r#where("id", ">=", 1)
        .group_by([bucket])
        .having(count.ge(2) | col("id").min().eq(3))
        .having(Some(col("id").max().gt(3)))
        .having(None::<Conditions>)
        .having(QueryColumn::from(Expression::new("1 = 1")));
    assert_eq!(
        filtered.get_bindings()?,
        [91, 1, -1, 2, 3, 3].map(Value::from)
    );
    let rows = filtered.get_rows().await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(
        i64::decode_query_value(rows[0].get("first_id").unwrap().clone())?,
        1
    );

    let grouped = || {
        table()
            .distinct()
            .group_by(["plays"])
            .having(col("*").count().ge(1))
    };
    let model_groups = || ProjectionTrack::query().set_query(grouped());
    assert_eq!(model_groups()?.count().await?, 6);
    assert_eq!(model_groups()?.offset(5).count().await?, 1);
    assert!(grouped().offset(5).exists().await?);
    assert!(!grouped().offset(6).exists().await?);
    let facade_groups = openrust::support::facades::Db::table("projection_tracks")?
        .group_by(["plays"])
        .having(col("*").count().ge(1));
    assert_eq!(facade_groups.count().await?, 6);
    assert_eq!(facade_groups.count().await?, 6);
    let model_source = openrust::support::facades::Db::sub(
        ProjectionTrack::query().select([col("plays")]),
        "track_plays",
    );
    assert_eq!(
        openrust::support::facades::Db::table(model_source)?
            .group_by(["plays"])
            .count()
            .await?,
        6
    );
    let filtered_source = openrust::support::facades::Db::sub(
        ProjectionTrack::query()
            .filter(ProjectionTrack::id.lt(0))
            .select([col("plays")]),
        "filtered_tracks",
    );
    let filtered = openrust::support::facades::Db::table(filtered_source)?;
    assert_eq!(filtered.get_bindings()?, [Value::from(0)]);
    assert_eq!(filtered.count().await?, 0);
    let rejected = openrust::support::facades::Db::sub(
        ProjectionTrack::query().only_trashed(),
        "rejected_tracks",
    );
    assert!(matches!(
        openrust::support::facades::Db::table(rejected)?
            .count()
            .await,
        Err(DatabaseError::Subquery(_))
    ));

    let columns = [ProjectionTrack::id];
    let same_number_of_plays = |minimum| {
        ProjectionTrack::query()
            .join(
                "projection_tracks as votes",
                col("projection_tracks.plays").eq(col("votes.plays")),
            )
            .group_by(columns.as_slice())
            .having(col("votes.id").count().ge(minimum))
    };
    let repeated = same_number_of_plays(2);
    assert_eq!(repeated.count().await?, 2);
    assert!(repeated.exists().await?);
    assert!(!same_number_of_plays(3).exists().await?);

    let calls = Arc::new(AtomicUsize::new(0));
    let observer = Arc::clone(&calls);
    let count = ProjectionTrack::query()
        .before_query(move |query| {
            observer.fetch_add(1, Ordering::Relaxed);
            Ok(query.r#where("id", ">", 3))
        })
        .count()
        .await?;
    assert_eq!(count, 4);
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    Ok(())
}

async fn exercise_direct_enum_queries() -> DatabaseResult<()> {
    use SyncMemberCode::{Active, Archived, Invalid, PendingReview};

    let active = &Active;
    assert_eq!(
        EnumSyncMember::query().find_or_fail(active).await?.code,
        Active
    );
    assert_eq!(
        EnumSyncMember::query()
            .find(PendingReview)
            .await?
            .unwrap()
            .code,
        PendingReview
    );
    assert!(matches!(
        EnumSyncMember::query().find_or_fail(Archived).await,
        Err(DatabaseError::ModelNotFound(_))
    ));
    let selected = EnumSyncMember::query()
        .filter(EnumSyncMember::code.eq(active) | EnumSyncMember::code.eq(PendingReview))
        .get_collection()
        .await?;
    assert_eq!(selected.len(), 2);
    assert!(matches!(
        EnumSyncMember::query().find_or_fail(Invalid).await,
        Err(DatabaseError::Encode { .. })
    ));
    let mut member = EnumSyncMember::find_or_fail(Active).await?;
    assert_eq!(
        member.fresh().await?.expect("枚举主键应能回读").code,
        Active
    );
    member.code = Invalid;
    assert!(matches!(
        member.refresh().await,
        Err(DatabaseError::Encode { .. })
    ));
    assert_eq!(member.code, Invalid);
    let fallback_calls = Arc::new(AtomicUsize::new(0));
    let calls = fallback_calls.clone();
    assert!(
        EnumSyncMember::query()
            .find_or(Invalid, move || async move {
                calls.fetch_add(1, Ordering::Relaxed);
                Ok(())
            })
            .await
            .is_err()
    );
    assert_eq!(fallback_calls.load(Ordering::Relaxed), 0);
    assert!(EnumSyncMember::query().find_or_new(Invalid).await.is_err());

    let invalid_filter = EnumSyncMember::code.eq(Active) | !EnumSyncMember::code.eq(Invalid);
    let query = || EnumSyncMember::query().filter(invalid_filter.clone());
    assert!(
        matches!(query().first().await, Err(DatabaseError::QueryBinding(source)) if matches!(
            source.as_ref(), DatabaseError::Encode { .. }
        ))
    );
    assert!(matches!(
        query().make(BTreeMap::new()),
        Err(DatabaseError::QueryBinding(_))
    ));
    assert!(matches!(
        query().delete().await,
        Err(DatabaseError::QueryBinding(_))
    ));
    assert_eq!(EnumSyncMember::query().count().await?, 2);
    Ok(())
}

async fn exercise_enum_column_comparisons(connection: &Connection) -> DatabaseResult<()> {
    use SyncMemberCode::{Active, Archived, Invalid, PendingReview};

    let query = EnumSyncMember::query;
    let code = EnumSyncMember::code;
    let previous = EnumSyncMember::previous;
    let keys = [PendingReview, Active, Active];
    let required = EnumSyncMember::find_or_fail(&PendingReview).await?;
    assert_eq!(required.code, PendingReview);
    assert!(EnumSyncMember::find(&Archived).await?.is_none());
    let reusable = query().filter(code.ne(PendingReview)).order_by(code.asc());
    let selected: Vec<EnumSyncMember> = reusable.find_many(keys.as_slice()).await?;
    assert_eq!(
        selected
            .iter()
            .map(|member| &member.code)
            .collect::<Vec<_>>(),
        [&Active]
    );
    assert!(reusable.find(PendingReview).await?.is_none());
    assert!(
        reusable
            .find_many(std::iter::empty::<SyncMemberCode>())
            .await?
            .is_empty()
    );
    let found = query()
        .order_by(code.asc())
        .find_many_or_fail(keys.as_slice())
        .await?;
    assert_eq!(
        found.iter().map(|member| &member.code).collect::<Vec<_>>(),
        [&Active, &PendingReview]
    );
    assert_eq!(query().find_many([PendingReview]).await?.len(), 1);
    assert!(query().find_many_values(&[]).await?.is_empty());
    assert!(matches!(
        query().find_many_or_fail([Active, Archived]).await,
        Err(DatabaseError::ModelNotFound(_))
    ));
    assert!(matches!(
        query().find_many([Active, Invalid]).await,
        Err(DatabaseError::Encode { .. })
    ));

    let first_key = &Active;
    let filtered = query().filter(code.ge(first_key) & code.gt(Active) & code.le(PendingReview));
    assert_eq!(filtered.sole().await?.code, PendingReview);
    assert_eq!(
        query().filter(code.lt(PendingReview)).sole().await?.code,
        Active
    );
    assert_eq!(query().filter(code.between(Active, code)).count().await?, 2);
    assert_eq!(
        query().filter(previous.ne(None)).sole().await?.code,
        PendingReview
    );
    assert_eq!(
        query()
            .filter(previous.is_not_null() & previous.ne(code))
            .sole()
            .await?
            .code,
        PendingReview
    );
    assert_eq!(
        query()
            .filter(previous.is_distinct_from(code))
            .count()
            .await?,
        2
    );
    assert_eq!(
        query()
            .filter(!previous.is_distinct_from(None::<SyncMemberCode>))
            .sole()
            .await?
            .code,
        Active
    );
    let active = &Some(Active);
    assert_eq!(
        query().filter(previous.eq(active)).sole().await?.code,
        PendingReview
    );
    assert_eq!(
        query()
            .filter(previous.lt(None::<SyncMemberCode>))
            .count()
            .await?,
        0
    );

    let source = || connection.table("sync_key_enum_members").select(["code"]);
    assert_eq!(
        query()
            .filter(code.eq(source().where_not_null("previous")))
            .sole()
            .await?
            .code,
        PendingReview
    );
    assert_eq!(query().filter(code.is_in(source())).count().await?, 2);
    assert_eq!(
        query()
            .filter(code.is_not_in(source().where_not_null("previous")))
            .sole()
            .await?
            .code,
        Active
    );
    assert_eq!(
        query().filter(code.is_in(keys.as_slice())).count().await?,
        2
    );
    assert_eq!(query().filter(code.is_in([code])).count().await?, 2);
    assert_eq!(
        query().filter(code.is_not_in([Active])).sole().await?.code,
        PendingReview
    );
    assert_eq!(
        query()
            .filter(code.is_in([] as [SyncMemberCode; 0]))
            .count()
            .await?,
        0
    );
    assert_eq!(
        query()
            .filter(code.is_not_in([] as [SyncMemberCode; 0]))
            .count()
            .await?,
        2
    );
    assert!(matches!(
        query().filter(code.is_not_in([Invalid])).delete().await,
        Err(DatabaseError::QueryBinding(_))
    ));
    assert_eq!(query().count().await?, 2);
    Ok(())
}

async fn exercise_bound_newtype_keys(
    connection: &Connection,
    group: &SyncKeyGroup,
) -> DatabaseResult<()> {
    let members = group.newtype_members();
    let first = MembershipCode {
        value: "0012".into(),
    };
    let second = MembershipCode {
        value: "0200".into(),
    };
    let third = MembershipCode {
        value: "0300".into(),
    };

    let wanted: &[MembershipCode] = &[first.clone(), second.clone()];
    let changes: SyncChanges<MembershipCode> = members.sync(wanted).await?;
    assert_eq!(changes.attached, wanted);
    let reference = &first;
    assert_eq!(members.find_or_fail(reference).await?.code, first);
    let existing = members.find_many(wanted).await?;
    assert_eq!(existing.len(), 2);
    assert!(existing.iter().any(|member| member.code == second));
    let values = Values::new().set("weight", 4_i64);
    assert_eq!(members.update_join_row(reference, values).await?, 1);
    assert_eq!(
        connection
            .table("sync_key_newtype_links")
            .r#where("member_id", "=", reference)
            .value_untyped("weight")
            .await?,
        Value::Integer(4),
    );
    assert!(
        members
            .attach([third.clone(), first.clone()])
            .await
            .is_err()
    );
    assert!(members.find(third).await?.is_none());
    assert_eq!(members.toggle(second.clone()).await?.detached, [second]);
    assert_eq!(members.detach(reference).await?, 1);
    assert!(members.get().await?.is_empty());
    Ok(())
}

async fn exercise_bound_identifier_keys(
    connection: &Connection,
    group: &SyncKeyGroup,
) -> DatabaseResult<()> {
    let uuid_column = if connection.get_driver_name() == "pgsql" {
        "UUID"
    } else {
        "VARCHAR(36)"
    };
    for statement in [
        format!("CREATE TABLE case_sync_key_uuid_members (id {uuid_column} PRIMARY KEY)"),
        format!("CREATE TABLE case_sync_key_uuid_links (group_id BIGINT, member_id {uuid_column} REFERENCES case_sync_key_uuid_members(id), PRIMARY KEY (group_id, member_id))"),
        "CREATE TABLE case_sync_key_ulid_members (id VARCHAR(26) PRIMARY KEY)".to_owned(),
        "CREATE TABLE case_sync_key_ulid_links (group_id BIGINT, member_id VARCHAR(26), PRIMARY KEY (group_id, member_id))".to_owned(),
    ] {
        connection.statement(&statement, &[]).await?;
    }

    let first_uuid = Uuid::from_u128(1);
    let second_uuid = Uuid::from_u128(2);
    let first_ulid = Ulid::from(1_u128);
    let second_ulid = Ulid::from(2_u128);
    connection
        .statement(
            "INSERT INTO case_sync_key_uuid_members VALUES (?), (?)",
            &[first_uuid.into(), second_uuid.into()],
        )
        .await?;
    connection
        .statement(
            "INSERT INTO case_sync_key_ulid_members VALUES (?), (?)",
            &[first_ulid.into(), second_ulid.into()],
        )
        .await?;

    let uuid_members = group.uuid_members();
    let borrowed_uuid = &first_uuid;
    uuid_members.attach(borrowed_uuid).await?;
    assert_eq!(
        uuid_members.find(borrowed_uuid).await?.unwrap().id,
        first_uuid
    );
    let wanted: &[Uuid] = &[first_uuid, second_uuid];
    let changes: SyncChanges<Uuid> = uuid_members.sync(wanted).await?;
    assert_eq!(changes.attached, [second_uuid]);
    assert!(changes.detached.is_empty());
    let matching = uuid_members.find_many(wanted).await?;
    assert_eq!(matching.len(), 2);
    assert!(matching.iter().any(|member| member.id == second_uuid));
    assert_eq!(
        uuid_members.toggle(first_uuid).await?.detached,
        [first_uuid]
    );
    assert!(uuid_members.find(first_uuid).await?.is_none());
    assert!(uuid_members.sync("invalid-uuid").await.is_err());
    assert_eq!(
        uuid_members.find(second_uuid).await?.unwrap().id,
        second_uuid
    );

    let ulid_members = group.ulid_members();
    ulid_members.attach(first_ulid).await?;
    let wanted: &[Ulid] = &[second_ulid];
    let changes: SyncChanges<Ulid> = ulid_members.sync(wanted).await?;
    assert_eq!(changes.attached, [second_ulid]);
    assert_eq!(changes.detached, [first_ulid]);
    let borrowed_ulid = &second_ulid;
    assert_eq!(
        ulid_members.find(borrowed_ulid).await?.unwrap().id,
        second_ulid
    );
    assert_eq!(ulid_members.detach(borrowed_ulid).await?, 1);
    let changes: SyncChanges<Ulid> = ulid_members.toggle([first_ulid, second_ulid]).await?;
    assert_eq!(changes.attached, [first_ulid, second_ulid]);

    for table in [
        "sync_key_uuid_links",
        "sync_key_ulid_links",
        "sync_key_uuid_members",
        "sync_key_ulid_members",
    ] {
        connection.get_schema_builder().drop(table).await?;
    }
    Ok(())
}

async fn exercise_declared_through(connection: &Connection) -> DatabaseResult<()> {
    for sql in [
        "CREATE TABLE case_through_projects (id BIGINT PRIMARY KEY)",
        "CREATE TABLE case_through_others (id BIGINT PRIMARY KEY)",
        "CREATE TABLE case_through_environments (id BIGINT PRIMARY KEY, name VARCHAR(48), active BOOLEAN, workspace_type VARCHAR(40), workspace_id BIGINT)",
        "CREATE TABLE case_through_deployments (id BIGINT PRIMARY KEY, name VARCHAR(48), visible BOOLEAN, deployment_rank BIGINT, host_type VARCHAR(40), host_id BIGINT)",
        "INSERT INTO case_through_projects VALUES (1), (2)",
        "INSERT INTO case_through_others VALUES (1), (10)",
        "INSERT INTO case_through_environments VALUES (10, 'production', TRUE, 'project', 1), (11, 'test', TRUE, 'project', 1), (12, 'production', FALSE, 'project', 1), (13, 'production', TRUE, 'other', 1), (14, 'production', TRUE, 'project', 2)",
        "INSERT INTO case_through_deployments VALUES (100, 'stable', TRUE, 10, 'environment', 10), (101, 'beta', TRUE, 12, 'environment', 11), (102, 'disabled environment', TRUE, 98, 'environment', 12), (103, 'different workspace type', TRUE, 98, 'environment', 13), (104, 'different host type', TRUE, 98, 'other', 10), (105, 'hidden', FALSE, 99, 'environment', 10), (106, 'another project', TRUE, 98, 'environment', 14)",
    ] {
        connection.statement(sql, &[]).await?;
    }
    let project = ThroughProject::query()
        .with((ThroughProject::deployments, ThroughProject::latest))
        .with_count(ThroughProject::deployments)
        .find_or_fail(1)
        .await?;
    assert_eq!(project.deployments.count(), 2);
    assert_eq!(project.deployments.len(), 2);
    assert_eq!(project.latest.as_ref().unwrap().id, 101);
    assert_eq!(project.deployments().count().await?, 2);
    assert!(matches!(
        project.deployments().sole().await,
        Err(DatabaseError::MultipleModelsFound { .. })
    ));
    assert!(project.deployments().find(103).await?.is_none());
    assert_eq!(project.latest().sole().await?.id, 101);
    let ordered = || project.deployments().order_by(ThroughDeployment::id);
    let rows: Vec<ThroughDeployment> = ordered().cursor().try_collect().await?;
    assert_eq!(
        rows.iter().map(|row| row.id).collect::<Vec<_>>(),
        [100, 101]
    );
    let page = ordered().paginate(1).await?;
    assert_eq!((page.total(), page.items()[0].id), (2, 100));
    assert_eq!(project.latest().descriptor().sole(&project).await?.id, 101);
    let production = ThroughEnvironment::name.eq("production");
    assert_eq!(
        project
            .deployments()
            .filter(production.clone())
            .sole()
            .await?
            .id,
        100
    );
    assert!(
        project
            .latest()
            .filter(production.clone())
            .first()
            .await?
            .is_none()
    );
    assert_eq!(project.latest().first().await?.unwrap().id, 101);
    assert_eq!(
        ThroughProject::query()
            .has_where(ThroughProject::deployments, production)
            .count()
            .await?,
        2
    );
    let selected = project
        .deployments()
        .filter(ThroughDeployment::id.eq(100_i64) | ThroughDeployment::id.eq(104_i64));
    assert_eq!(update!(selected { name: "updated" }).await?, 1);
    assert_eq!(
        ThroughDeployment::query().find_or_fail(104_i64).await?.name,
        "different host type"
    );
    let aliased = ThroughDeployment::query()
        .order_by(ThroughDeployment::rank)
        .from("through_deployments as selected_deployment")
        .filter(ThroughDeployment::name.eq("updated"))
        .first_or_fail()
        .await?;
    assert_eq!(aliased.id, 100);
    let failure = create!(project.deployments() { id: 107 }).await;
    assert!(matches!(
        failure,
        Err(DatabaseError::ThroughCreation {
            relation: "deployments",
            via: "ThroughEnvironment::deployments"
        })
    ));
    let failure = project
        .latest()
        .create_many([ThroughDeployment::create().id(109)])
        .await;
    assert!(matches!(
        failure,
        Err(DatabaseError::ThroughCreation {
            relation: "latest",
            ..
        })
    ));
    assert!(matches!(
        project.deployments().create().id(108).await,
        Err(DatabaseError::ThroughCreation {
            relation: "deployments",
            via: "ThroughEnvironment::deployments"
        })
    ));
    assert_eq!(ThroughDeployment::query().count().await?, 7);

    for sql in [
        "INSERT INTO case_through_environments VALUES (15, 'sandbox', TRUE, 'project', 1)",
        "INSERT INTO case_through_deployments VALUES (110, 'candidate', TRUE, 97, 'environment', 11), (111, 'in sandbox', TRUE, 96, 'environment', 15)",
    ] {
        connection.statement(sql, &[]).await?;
    }
    assert_eq!(project.deployments().count().await?, 4);
    assert_eq!(project.latest().sole().await?.id, 101);
    let loaded = ThroughProject::query()
        .with(ThroughProject::latest)
        .find_or_fail(project.id)
        .await?;
    assert_eq!(loaded.latest.as_ref().unwrap().id, 101);
    assert_eq!(
        ThroughProject::query()
            .has_where(ThroughProject::latest, ThroughDeployment::id.eq(101))
            .count()
            .await?,
        1
    );
    assert_eq!(update!(project.latest() { name: "published" }).await?, 1);
    assert_eq!(
        ThroughDeployment::query().find_or_fail(110).await?.name,
        "candidate"
    );
    for table in [
        "through_deployments",
        "through_environments",
        "through_others",
        "through_projects",
    ] {
        connection.get_schema_builder().drop(table).await?;
    }
    Ok(())
}

async fn exercise_nested_owner_creates(connection: &Connection) -> DatabaseResult<()> {
    let reporting = Db::connection(Some("reporting"))?;
    for source in [connection, &reporting] {
        let mut schema = source.get_schema_builder();
        schema
            .create("nested_create_owners", |table| {
                table.id();
                table.string("name", 80).unique();
                table.big_integer("supervisor_id").nullable();
            })
            .await?;
        schema
            .create("nested_create_notes", |table| {
                table.id();
                table.string("title", 80).unique();
                table.big_integer("owner_id");
            })
            .await?;
    }

    let nested = create!(NestedNote {
        title: "nested note",
        owner: NestedOwner {
            name: "nested owner",
            supervisor: NestedOwner {
                name: "nested supervisor"
            },
        },
    })
    .await?;
    assert!(nested.owner_id > 0);
    assert_eq!(nested.owner.id, nested.owner_id);
    assert_eq!(nested.owner.name, "nested owner");
    let supervisor = nested.owner.supervisor.as_ref().unwrap();
    assert_eq!(nested.owner.supervisor_id, Some(supervisor.id));
    assert_eq!(supervisor.name, "nested supervisor");
    let saved = NestedNote::query()
        .with(NestedNote::owner)
        .find_or_fail(nested.id)
        .await?;
    assert_eq!(saved.owner.id, nested.owner_id);

    let existing = NestedOwner::query().find_or_fail(nested.owner_id).await?;
    let reused = create!(NestedNote {
        title: "reuse owner",
        owner: &existing
    })
    .await?;
    assert_eq!(reused.owner.id, existing.id);

    let reassigned = NestedNote::update_or_create(
        NestedNote::id.eq(reused.id),
        create!(NestedNote {
            owner: supervisor.as_ref(),
            ..
        }),
    )
    .found_or_created()
    .await?;
    assert!(!reassigned.was_created());
    assert_eq!(reassigned.model().owner_id, supervisor.id);
    assert_eq!(reassigned.model().owner.id, supervisor.id);
    let rejected = NestedNote::update_or_create(
        NestedNote::id.eq(reused.id),
        create!(NestedNote {
            owner: NestedOwner {
                name: "不创建的所属模型"
            },
            ..
        }),
    )
    .await;
    assert!(matches!(rejected, Err(DatabaseError::InvalidQuery(_))));
    assert!(
        NestedOwner::first_where(NestedOwner::name.eq("不创建的所属模型"))
            .await?
            .is_none()
    );
    let with_new_owner = NestedNote::update_or_create(
        NestedNote::title.eq("创查时创建所属模型"),
        create!(NestedNote {
            owner: NestedOwner {
                name: "创查所得所属模型"
            },
            ..
        }),
    )
    .found_or_created()
    .await?;
    assert!(with_new_owner.was_created());
    assert_eq!(with_new_owner.model().owner.name, "创查所得所属模型");

    let generated = create!(NestedNote {
        title: "factory owned note",
        owner: Factory::<NestedOwner>::new(|| {
            BTreeMap::from([("name".into(), "factory owner".into())])
        }),
    })
    .await?;
    assert_eq!(generated.owner.id, generated.owner_id);
    assert_eq!(generated.owner.name, "factory owner");

    let linked = Factory::<NestedNote>::new(|| {
        BTreeMap::from([("title".into(), "factory with typed owner method".into())])
    })
    .r#for(NestedNote::owner, &existing)
    .create()
    .await?;
    assert_eq!(linked.owner_id, existing.id);
    assert_eq!(linked.owner.id, existing.id);

    Box::pin(exercise_factory_has_one()).await?;
    Box::pin(exercise_factory_has_many()).await?;

    let overridden = NestedNote::create()
        .title("override by field")
        .owner(NestedOwner::create().name("ignored by field"))
        .owner_id(existing.id)
        .await?;
    assert_eq!(overridden.owner_id, existing.id);
    let filled = NestedNote::create()
        .title("override by fill")
        .owner(NestedOwner::create().name("ignored by fill"))
        .fill(OwnerOverride {
            owner_id: existing.id,
        })
        .await?;
    assert_eq!(filled.owner_id, existing.id);
    let later = NestedNote::create()
        .title("prefer parent")
        .owner_id(existing.id)
        .owner(NestedOwner::create().name("owner wins"))
        .await?;
    assert_eq!(later.owner.name, "owner wins");
    assert_ne!(later.owner_id, existing.id);
    assert!(
        NestedOwner::query()
            .filter(
                NestedOwner::name.eq("ignored by field") | NestedOwner::name.eq("ignored by fill")
            )
            .first()
            .await?
            .is_none()
    );

    let failed = create!(NestedNote {
        title: "nested note",
        owner: NestedOwner {
            name: "rollback single owner"
        }
    })
    .await;
    assert!(
        matches!(&failed, Err(error) if error.is_unique_violation()),
        "{:?}",
        failed.as_ref().err()
    );
    let batch = create!([
        NestedNote {
            title: "rollback first note",
            owner: NestedOwner {
                name: "rollback first owner"
            }
        },
        NestedNote {
            title: "nested note",
            owner: NestedOwner {
                name: "rollback second owner"
            }
        },
    ])
    .await;
    assert!(
        matches!(&batch, Err(error) if error.is_unique_violation()),
        "{:?}",
        batch.as_ref().err()
    );
    assert!(
        NestedNote::query()
            .filter(NestedNote::title.eq("rollback first note"))
            .first()
            .await?
            .is_none()
    );
    assert!(
        NestedOwner::query()
            .filter(
                NestedOwner::name.eq("rollback single owner")
                    | NestedOwner::name.eq("rollback first owner")
                    | NestedOwner::name.eq("rollback second owner")
            )
            .first()
            .await?
            .is_none()
    );
    let reporting_note = create!(NestedNote::query_on(&reporting) {
        title: "reporting note", owner: NestedOwner { name: "reporting owner" },
    })
    .await?;
    assert_eq!(reporting_note.get_connection_name(), Some("reporting"));
    assert_eq!(
        reporting_note.owner.get_connection_name(),
        Some("reporting")
    );
    assert!(
        NestedOwner::query()
            .filter(NestedOwner::name.eq("reporting owner"))
            .first()
            .await?
            .is_none()
    );
    let mixed = NestedNote::create()
        .title("cross connection")
        .owner(&**reporting_note.owner)
        .await;
    assert!(matches!(
        mixed,
        Err(DatabaseError::InvalidQuery(
            "mixed relationship connections"
        ))
    ));
    Box::pin(exercise_nested_child_creates(&reporting, &existing)).await?;
    for source in [connection, &reporting] {
        let mut schema = source.get_schema_builder();
        schema.drop("nested_create_notes").await?;
        schema.drop("nested_create_owners").await?;
    }
    Ok(())
}

async fn typed_morph_schema(connection: &Connection) -> DatabaseResult<()> {
    let mut schema = connection.get_schema_builder();
    schema
        .create("typed_morph_articles", |table| {
            table.id();
            table.string("headline", 80);
        })
        .await?;
    schema
        .create("typed_morph_videos", |table| {
            table.id();
            table.string("caption", 80);
        })
        .await?;
    schema
        .create("typed_morph_labels", |table| {
            table.id();
            table.string("media_type", 40);
            table.string("former_type", 40).nullable();
            table.big_integer("former_id").nullable();
            table.big_integer("media_id");
            table.big_integer("rank").nullable();
        })
        .await?;
    schema
        .create("typed_morph_refs", |table| {
            table.string("code", 40).primary();
        })
        .await
}

async fn drop_typed_morph_schema(connection: &Connection) -> DatabaseResult<()> {
    let mut schema = connection.get_schema_builder();
    for table in [
        "typed_morph_labels",
        "typed_morph_articles",
        "typed_morph_videos",
        "typed_morph_refs",
    ] {
        schema.drop(table).await?;
    }
    Ok(())
}

async fn exercise_typed_morph_columns(connection: &Connection) -> DatabaseResult<()> {
    typed_morph_schema(connection).await?;

    let article = create!(EagerArticle {
        id: 51,
        headline: "Paper"
    })
    .await?;
    let video = create!(EagerVideo {
        id: 51,
        caption: "Intro"
    })
    .await?;
    let article_type = MorphType::<EagerMedia>::of::<EagerArticle>();
    let video_type = MorphType::<EagerMedia>::of::<EagerVideo>();
    assert_eq!(article_type.name(), "eager_article");
    assert_eq!(MorphType::parse("clip"), Some(video_type));
    assert!(video_type.is::<EagerVideo>());
    assert_eq!(Value::from(&&video_type), Value::from("clip"));
    assert_eq!(MorphType::<EagerMedia>::parse("unlisted"), None);

    let label = create!(EagerMediaLabel {
        media_type: video_type,
        media_id: video.id
    })
    .await?;
    assert_eq!(label.media_type, video_type);
    assert_eq!(label.previous_type, None);
    assert!(!label.media.is_loaded());
    assert!(
        matches!(label.media().first().await?, Some(EagerMedia::Video(value)) if value.caption == "Intro")
    );
    assert!(label.previous().first().await?.is_none());
    let first_label = EagerMediaLabel::query()
        .with((EagerMediaLabel::media, EagerMediaLabel::previous))
        .find_or_fail(label.id)
        .await?;
    assert!(matches!(&*first_label.media, EagerMedia::Video(value) if value.caption == "Intro"));
    let mut local = first_label.clone();
    local.media_type = article_type;
    assert!(
        matches!(local.media().first().await?, Some(EagerMedia::Article(value)) if value.headline == "Paper")
    );
    assert!(
        first_label.previous.is_loaded()
            && first_label
                .previous
                .try_loaded()
                .is_some_and(Option::is_none)
    );
    let stored = connection
        .table("typed_morph_labels")
        .r#where("id", "=", label.id)
        .value_untyped("media_type")
        .await?;
    assert_eq!(stored, Value::Text("clip".into()));
    let mut label = EagerMediaLabel::query()
        .filter(EagerMediaLabel::media_type.eq(video_type))
        .first_or_fail()
        .await?;
    update!(label {
        media_type: article_type,
        previous_type: video_type,
        previous_id: video.id,
    })
    .await?;
    let saved = EagerMediaLabel::query()
        .filter(EagerMediaLabel::previous_type.eq(Some(video_type)))
        .find_or_fail(label.id)
        .await?;
    assert!(saved.media_type.is::<EagerArticle>());
    let saved = EagerMediaLabel::query()
        .with((EagerMediaLabel::media, EagerMediaLabel::previous))
        .find_or_fail(saved.id)
        .await?;
    assert!(matches!(&*saved.media, EagerMedia::Article(value) if value.headline == "Paper"));
    assert!(matches!(&*saved.previous, Some(EagerMedia::Video(value)) if value.caption == "Intro"));
    assert_eq!(
        serde_json::to_value(&saved).unwrap()["previous"],
        json!({"id": 51, "caption": "Intro"})
    );
    assert!(!saved.without_relations().media.is_loaded());
    assert!(!saved.without_relations().previous.is_loaded());

    let second = create!(EagerMediaLabel {
        media_type: video_type,
        media_id: video.id
    })
    .await?;
    let eager = EagerMediaLabel::query()
        .with(EagerMediaLabel::media)
        .with(
            EagerMediaLabel::media
                .morph_with(EagerArticle::labels)
                .query::<EagerVideo>(|videos| videos.with(EagerVideo::labels)),
        )
        .with(EagerMediaLabel::media)
        .order_by_column("id", "asc")
        .get_collection()
        .await?;
    assert!(matches!(&*eager[0].media, EagerMedia::Article(article) if article.labels.is_loaded()));
    assert!(matches!(&*eager[1].media, EagerMedia::Video(video) if video.labels.is_loaded()));
    let filtered = EagerMediaLabel::query()
        .has_where(
            EagerMediaLabel::media.of::<EagerVideo>(),
            EagerVideo::caption.eq("Intro"),
        )
        .get_collection()
        .await?;
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].id, second.id);
    let by_identity = EagerMediaLabel::query()
        .filter(EagerMediaLabel::media.is(&article))
        .first_or_fail()
        .await?;
    assert_eq!(by_identity.id, saved.id);
    let missing = create!(EagerMediaLabel {
        media_type: video_type,
        media_id: video.id + 1
    })
    .await?;
    assert!(missing.media().first().await?.is_none());
    assert!(matches!(
        EagerMediaLabel::query().with(EagerMediaLabel::media).find_or_fail(missing.id).await,
        Err(DatabaseError::MissingAttribute { attribute, .. }) if attribute == "media"
    ));
    assert_eq!(
        serde_json::to_value(saved.media_type).unwrap(),
        json!("eager_article")
    );
    assert_eq!(
        serde_json::from_value::<MorphType<EagerMedia>>(json!("clip")).unwrap(),
        video_type
    );
    assert!(serde_json::from_value::<MorphType<EagerMedia>>(json!("unlisted")).is_err());

    let chosen = EagerMedia::find(video_type, saved.media_id).await?.unwrap();
    assert_eq!(chosen.morph(), video_type);
    assert_eq!(*chosen.key(), video.id);
    assert_eq!(
        serde_json::to_value(chosen).unwrap(),
        json!({"id": 51, "caption": "Intro"})
    );
    assert!(
        matches!(EagerMedia::find(article_type, article.id).await?, Some(EagerMedia::Article(value)) if value.headline == "Paper")
    );
    assert!(EagerMedia::find(video_type, video.id + 1).await?.is_none());
    let reference = create!(MediaReference { code: "ref-a" }).await?;
    let selected = KeyedMedia::find(MorphType::of::<MediaReference>(), reference.code.clone())
        .await?
        .unwrap();
    assert_eq!(selected.key(), "ref-a");

    Box::pin(exercise_typed_morph_edges(&article, &video, second.id)).await?;
    Box::pin(exercise_typed_morph_owner_writes(
        &article, &video, second.id,
    ))
    .await?;
    Box::pin(exercise_chained_morph_children(&article, &video)).await?;
    Box::pin(exercise_chained_ranked_child()).await?;
    Box::pin(exercise_typed_factory_morph(&video)).await?;

    connection
        .table("typed_morph_labels")
        .r#where("id", "=", saved.id)
        .update(openrust::database::query::Record::from([(
            String::from("media_type"),
            Value::from("unlisted"),
        )]))
        .await?;
    let error = EagerMediaLabel::query()
        .find_or_fail(saved.id)
        .await
        .err()
        .expect("数据库中的未知多态别名必须导致解码错误");
    assert!(matches!(
        error,
        DatabaseError::Decode { operation: "解码多态类型列", source, .. }
            if source.to_string().contains("unlisted") && source.to_string().contains("clip")
    ));

    drop_typed_morph_schema(connection).await
}

async fn exercise_typed_factory_morph(existing: &EagerVideo) -> DatabaseResult<()> {
    let owners = EagerVideo::factory().state(|row, _| row.id(9870_i64));
    let labels = EagerMediaLabel::factory()
        .for_(EagerMediaLabel::previous, existing)
        .for_(EagerMediaLabel::media, owners)
        .count(2)
        .create()
        .await?;
    assert!(labels.iter().all(|label| matches!(&*label.media,
        EagerMedia::Video(owner) if owner.id == 9870)));
    assert!(labels.iter().all(|label| matches!(&*label.previous,
        Some(EagerMedia::Video(owner)) if owner.id == existing.id)));
    let children = EagerMediaLabel::factory()
        .count(2)
        .sequence(|row, _, index| row.rank(index as i64));
    let video = EagerVideo::factory()
        .state(|row, _| row.id(9871_i64))
        .has(EagerVideo::labels, children)
        .create()
        .await?;
    assert_eq!(video.labels[0].rank, Some(0));
    assert_eq!(video.labels[1].rank, Some(1));
    assert!(video.labels.iter().all(|label| matches!(&*label.media,
        EagerMedia::Video(owner) if owner.id == video.id)));
    let children = EagerMediaLabel::factory().for_(
        EagerMediaLabel::previous,
        EagerVideo::factory().state(|row, _| row.id(9872_i64)),
    );
    let root = EagerVideo::factory()
        .state(|row, _| row.id(9873_i64))
        .has(EagerVideo::labels, children.clone())
        .create()
        .has(EagerVideo::labels, children)
        .await?;
    let children = root.labels().get().await?;
    assert_eq!(children.len(), 2);
    assert!(children.iter().all(|label| label.previous_id == Some(9872)));
    Ok(())
}

async fn exercise_chained_morph_children(
    article: &EagerArticle,
    video: &EagerVideo,
) -> DatabaseResult<()> {
    let article_type = MorphType::of::<EagerArticle>();
    let video_type = MorphType::of::<EagerVideo>();
    let other = create!(EagerMediaLabel {
        media_type: article_type,
        media_id: article.id,
        rank: 9081
    })
    .await?;
    let created = video
        .labels()
        .filter(EagerMediaLabel::rank.eq(9080_i64))
        .create()
        .media_id(video.id + 1)
        .media_type(article_type)
        .rank(Some(9081))
        .await?;
    assert_eq!(created.media_id, video.id);
    assert_eq!(created.media_type, video_type);
    assert!(video.labels().find(other.id).await?.is_none());
    assert_eq!(
        video
            .labels()
            .filter(EagerMediaLabel::rank.eq(9081_i64))
            .sole()
            .await?
            .id,
        created.id
    );
    let streamed: Vec<EagerMediaLabel> = video.labels().cursor().try_collect().await?;
    assert!(streamed.iter().any(|label| label.id == created.id));
    assert!(
        streamed
            .iter()
            .all(|label| label.media_type == video_type && label.media_id == video.id)
    );

    let other_parent = create!(EagerMediaLabel {
        media_type: video_type,
        media_id: video.id + 1,
        rank: 9081
    })
    .await?;
    let selected = video.labels().filter(
        EagerMediaLabel::id.eq(other.id)
            | EagerMediaLabel::id.eq(other_parent.id)
            | EagerMediaLabel::rank.eq(9081_i64),
    );
    assert_eq!(selected.count().await?, 1);
    assert_eq!(update!(video.labels() {}).await?, 0);
    assert_eq!(update!(selected { rank: 9082 }).await?, 1);
    assert_eq!(
        EagerMediaLabel::query().find_or_fail(other.id).await?.rank,
        Some(9081)
    );
    assert_eq!(
        EagerMediaLabel::query()
            .find_or_fail(other_parent.id)
            .await?
            .rank,
        Some(9081)
    );
    let ordered = video
        .labels()
        .order_by(EagerMediaLabel::rank.desc())
        .filter(EagerMediaLabel::rank.eq(9082_i64))
        .get_collection()
        .await?;
    assert_eq!(ordered.len(), 1);
    assert_eq!(ordered[0].id, created.id);
    assert_eq!(
        video
            .labels()
            .filter(EagerMediaLabel::rank.eq(9082_i64) | EagerMediaLabel::id.eq(other.id))
            .delete()
            .await?,
        1
    );
    assert!(EagerMediaLabel::query().find(other.id).await?.is_some());
    Ok(())
}

async fn exercise_chained_ranked_child() -> DatabaseResult<()> {
    let video = create!(EagerVideo {
        id: 7001,
        caption: "Ranked source"
    })
    .await?;
    let article = create!(EagerArticle {
        id: video.id,
        headline: "Same key, different type"
    })
    .await?;
    let alternate = create!(EagerVideo {
        id: 7002,
        caption: "Different parent"
    })
    .await?;
    let older = create!(video.labels() { rank: 9091 }).await?;
    let excluded = create!(video.labels() { rank: 9096 }).await?;
    let latest = create!(video.labels() { rank: 9092 }).await?;
    let other_type = create!(article.labels() { rank: 9093 }).await?;
    let other_parent = create!(alternate.labels() { rank: 9094 }).await?;
    assert_eq!(video.latest_label().first().await?.unwrap().id, latest.id);
    assert_eq!(video.latest_label().sole().await?.id, latest.id);
    assert_eq!(video.highest_label().sole().await?.id, latest.id);
    assert!(video.latest_label().find(other_type.id).await?.is_none());
    let streamed: Vec<EagerMediaLabel> = video.latest_label().cursor().try_collect().await?;
    assert_eq!(
        streamed.iter().map(|row| row.id).collect::<Vec<_>>(),
        [latest.id]
    );
    assert_eq!(video.latest_label().count().await?, 1);
    assert_eq!(
        video.highest_label().value(EagerMediaLabel::rank).await?,
        Some(Some(9092))
    );
    assert_eq!(
        video.labels().count().await?,
        video.labels().get_results(&video).await?.len() as u64
    );
    let skipped = video.latest_label().filter(
        EagerMediaLabel::id.eq(older.id)
            | EagerMediaLabel::id.eq(other_type.id)
            | EagerMediaLabel::id.eq(other_parent.id),
    );
    assert_eq!(skipped.value(EagerMediaLabel::rank).await?, None);
    assert_eq!(update!(skipped { rank: 9999 }).await?, 0);
    assert_eq!(
        update!(video.latest_label().limit(0) { rank: 9999 }).await?,
        0
    );
    assert_eq!(update!(video.latest_label() { rank: 9095 }).await?, 1);
    let selected = video
        .latest_label()
        .order_by(EagerMediaLabel::id)
        .filter(EagerMediaLabel::id.eq(latest.id) | EagerMediaLabel::id.eq(other_type.id));
    assert_eq!(
        selected.value(EagerMediaLabel::rank).await?,
        Some(Some(9095))
    );
    assert_eq!(selected.delete().await?, 1);
    assert!(EagerMediaLabel::query().find(latest.id).await?.is_none());
    for (preserved, rank) in [
        (older, 9091),
        (other_type, 9093),
        (other_parent, 9094),
        (excluded, 9096),
    ] {
        assert_eq!(
            EagerMediaLabel::query()
                .find_or_fail(preserved.id)
                .await?
                .rank,
            Some(rank)
        );
    }
    Ok(())
}

async fn exercise_typed_morph_edges(
    article: &EagerArticle,
    video: &EagerVideo,
    existing_label: i64,
) -> DatabaseResult<()> {
    let article_type = MorphType::<EagerMedia>::of::<EagerArticle>();
    let video_type = MorphType::<EagerMedia>::of::<EagerVideo>();
    let saved_article = EagerArticle::query()
        .with(EagerArticle::labels)
        .find_or_fail(article.id)
        .await?;
    let saved_video = EagerVideo::query()
        .with(EagerVideo::labels)
        .find_or_fail(video.id)
        .await?;
    assert_eq!(article.id, video.id);
    assert_eq!(saved_article.labels.len(), 1);
    assert_eq!(saved_article.labels[0].media_type, article_type);
    assert_eq!(saved_video.labels.len(), 1);
    assert_eq!(saved_video.labels[0].media_type, video_type);

    let direct = create!(article.labels() { media_type: video_type, media_id: 900 }).await?;
    assert_eq!(
        (direct.media_type, direct.media_id),
        (article_type, article.id)
    );
    assert!(!direct.media.is_loaded());
    let through_one =
        create!(article.prior_label() { media_type: video_type, media_id: video.id }).await?;
    assert_eq!(
        (through_one.previous_type, through_one.previous_id),
        (Some(article_type), Some(article.id))
    );
    assert!(!through_one.previous.is_loaded());

    let graph = create!(EagerArticle {
        headline: "Nested polymorphic owner",
        labels: [EagerMediaLabel { id: 8901 }, EagerMediaLabel { id: 8902 }],
        prior_label: EagerMediaLabel {
            id: 8903,
            media_type: video_type,
            media_id: video.id
        },
    })
    .await?;
    assert_eq!(
        graph
            .labels
            .iter()
            .map(|label| label.id)
            .collect::<Vec<_>>(),
        [8901, 8902]
    );
    for label in &*graph.labels {
        assert_eq!((label.media_id, label.media_type), (graph.id, article_type));
        let EagerMedia::Article(owner) = &*label.media else {
            panic!("子模型应持有多态父模型")
        };
        assert_eq!(owner.id, graph.id);
        assert!(owner.labels.try_loaded().is_none());
        assert!(owner.prior_label.try_loaded().is_none());
    }
    let former = graph.prior_label.as_ref().unwrap();
    assert!(matches!(&*former.previous, Some(EagerMedia::Article(owner)) if owner.id == graph.id));
    let persisted = EagerArticle::query()
        .with((EagerArticle::labels, EagerArticle::prior_label))
        .find_or_fail(graph.id)
        .await?;
    assert_eq!(persisted.labels.len(), 2);
    assert_eq!(persisted.prior_label.as_ref().unwrap().id, 8903);

    let ranked = EagerVideo::create()
        .caption("Ranked video")
        .labels([
            EagerMediaLabel::create().id(8904).rank(2),
            EagerMediaLabel::create().id(8905).rank(1),
        ])
        .await?;
    assert!(matches!(&*ranked.labels[0].media, EagerMedia::Video(owner) if owner.id == ranked.id));
    let persisted = EagerVideo::query()
        .with((
            EagerVideo::latest_label,
            EagerVideo::first_ranked_label,
            EagerVideo::highest_label,
        ))
        .find_or_fail(ranked.id)
        .await?;
    assert_eq!(persisted.latest_label.as_ref().unwrap().id, 8905);
    assert_eq!(persisted.first_ranked_label.as_ref().unwrap().id, 8905);
    assert_eq!(persisted.highest_label.as_ref().unwrap().id, 8904);

    let failure = create!(EagerArticle {
        id: 9400,
        headline: "Rollback polymorphic owner",
        labels: [
            EagerMediaLabel { id: 8910 },
            EagerMediaLabel { id: existing_label }
        ],
    })
    .await;
    assert!(
        matches!(&failure, Err(error) if error.is_unique_violation()),
        "{:?}",
        failure.as_ref().err()
    );
    assert!(EagerArticle::query().find(9400).await?.is_none());
    assert!(EagerMediaLabel::query().find(8910).await?.is_none());
    Ok(())
}

async fn exercise_typed_morph_owner_writes(
    article: &EagerArticle,
    video: &EagerVideo,
    existing_label: i64,
) -> DatabaseResult<()> {
    let article_type = MorphType::<EagerMedia>::of::<EagerArticle>();
    let video_type = MorphType::<EagerMedia>::of::<EagerVideo>();
    let selected = EagerMedia::Article(article.clone());
    let mut label = create!(EagerMediaLabel {
        media: &selected,
        previous: video
    })
    .await?;
    assert_eq!(
        (label.media_type, label.media_id),
        (article_type, article.id)
    );
    assert_eq!(
        (label.previous_type, label.previous_id),
        (Some(video_type), Some(video.id))
    );
    assert!(matches!(&*label.media, EagerMedia::Article(owner) if owner.id == article.id));
    assert!(matches!(&*label.previous, Some(EagerMedia::Video(owner)) if owner.id == video.id));

    update!(label {
        media: video,
        previous: None
    })
    .await?;
    assert_eq!((label.media_type, label.media_id), (video_type, video.id));
    assert!(matches!(&*label.media, EagerMedia::Video(owner) if owner.id == video.id));
    assert!(label.previous.is_loaded() && label.previous.is_none());
    let saved = EagerMediaLabel::query()
        .with((EagerMediaLabel::media, EagerMediaLabel::previous))
        .find_or_fail(label.id)
        .await?;
    assert!(matches!(&*saved.media, EagerMedia::Video(_)));
    assert_eq!((saved.previous_type, saved.previous_id), (None, None));

    let count = update!(EagerMediaLabel::query().filter(EagerMediaLabel::id.eq(label.id)) {
        media: article, previous: video,
    })
    .await?;
    assert_eq!(count, 1);
    let saved = EagerMediaLabel::query().find_or_fail(label.id).await?;
    assert_eq!(
        (saved.media_type, saved.media_id),
        (article_type, article.id)
    );
    assert_eq!(
        (saved.previous_type, saved.previous_id),
        (Some(video_type), Some(video.id))
    );

    let graph = create!(EagerMediaLabel {
        media: create!(EagerVideo {
            caption: "Owner from nested create"
        }),
        previous: EagerArticle {
            headline: "Optional owner from nested create"
        },
    })
    .await?;
    assert!(
        matches!(&*graph.media, EagerMedia::Video(owner) if owner.id == graph.media_id && owner.caption == "Owner from nested create")
    );
    assert!(
        matches!(&*graph.previous, Some(EagerMedia::Article(owner)) if Some(owner.id) == graph.previous_id)
    );
    let saved = EagerMediaLabel::query()
        .with((EagerMediaLabel::media, EagerMediaLabel::previous))
        .find_or_fail(graph.id)
        .await?;
    assert!(
        matches!(&*saved.media, EagerMedia::Video(owner) if owner.caption == "Owner from nested create")
    );
    assert!(
        matches!(&*saved.previous, Some(EagerMedia::Article(owner)) if owner.headline == "Optional owner from nested create")
    );

    let replaced = EagerMediaLabel::create()
        .media(
            EagerVideo::create()
                .id(9450)
                .caption("Discarded nested owner"),
        )
        .media_id(video.id)
        .previous(None)
        .await?;
    assert_eq!(
        (replaced.media_type, replaced.media_id),
        (video_type, video.id)
    );
    assert!(!replaced.media.is_loaded());
    assert!(replaced.previous.is_loaded() && replaced.previous.is_none());
    assert!(EagerVideo::query().find(9450).await?.is_none());

    let bound = create!(article.labels() {
        media: EagerVideo { id: 9451, caption: "Discarded by bound relationship" },
        previous: None,
    })
    .await?;
    assert_eq!(
        (bound.media_type, bound.media_id),
        (article_type, article.id)
    );
    assert!(EagerVideo::query().find(9451).await?.is_none());

    label.update().media(video).media_type(article_type).await?;
    assert!(!label.media.is_loaded());
    assert!(
        matches!(label.media().first().await?, Some(EagerMedia::Article(owner)) if owner.id == article.id)
    );

    let failure = create!(EagerMediaLabel {
        id: existing_label,
        media: EagerArticle {
            id: 9452,
            headline: "Rollback nested morph owner"
        },
        previous: EagerVideo {
            id: 9452,
            caption: "Rollback optional morph owner"
        },
    })
    .await;
    assert!(
        matches!(&failure, Err(error) if error.is_unique_violation()),
        "{:?}",
        failure.as_ref().err()
    );
    assert!(EagerArticle::query().find(9452).await?.is_none());
    assert!(EagerVideo::query().find(9452).await?.is_none());

    let reporting = Db::connection(Some("reporting"))?;
    typed_morph_schema(&reporting).await?;
    let named = create!(EagerMediaLabel::query_on(&reporting) {
        media: EagerVideo { id: 9453, caption: "Owner inherits named connection" },
    })
    .await?;
    assert_eq!(named.get_connection_name(), Some("reporting"));
    assert!(
        matches!(&*named.media, EagerMedia::Video(owner) if owner.get_connection_name() == Some("reporting"))
    );
    assert!(EagerVideo::query().find(9453).await?.is_none());
    let remote = EagerVideo::query_on(&reporting).find_or_fail(9453).await?;
    for error in [
        create!(EagerMediaLabel { media: &remote }).await.err(),
        update!(label { media: &remote }).await.err(),
        update!(EagerMediaLabel::query().filter(EagerMediaLabel::id.eq(label.id)) {
            media: &remote,
        })
        .await
        .err(),
    ] {
        assert!(matches!(
            error,
            Some(DatabaseError::InvalidQuery(
                "mixed relationship connections"
            ))
        ));
    }
    assert_eq!(
        (label.media_type, label.media_id),
        (article_type, article.id)
    );
    assert!(!label.media.is_loaded());
    Box::pin(exercise_morph_factory_owner(
        video,
        &reporting,
        existing_label,
    ))
    .await?;
    Box::pin(exercise_factory_create_target(video, &reporting)).await?;
    Box::pin(exercise_factory_recycle(article, video, &reporting)).await?;
    Box::pin(exercise_factory_relation_methods(article, video, &remote)).await?;
    Box::pin(exercise_factory_child_methods(video)).await?;
    Box::pin(exercise_factory_child_rollback(&reporting)).await?;
    drop_typed_morph_schema(&reporting).await
}

async fn exercise_factory_has_one() -> DatabaseResult<()> {
    let owners = Factory::<NestedOwner>::new(|| {
        BTreeMap::from([("name".into(), "Owner with factory note".into())])
    });
    let notes = Factory::<NestedNote>::new(|| {
        BTreeMap::from([("title".into(), "Note from typed factory".into())])
    });
    let featured = owners
        .has(NestedOwner::featured_note, notes)
        .create()
        .await?;
    assert_eq!(featured.featured_note.owner_id, featured.id);
    assert_eq!(featured.featured_note.owner.id, featured.id);
    Ok(())
}

async fn exercise_factory_has_many() -> DatabaseResult<()> {
    let owner = create!(NestedOwner {
        name: "Owner with factory notes"
    })
    .has(
        NestedOwner::notes,
        Factory::<NestedNote>::new(BTreeMap::new)
            .count(2)
            .sequence(|index| {
                BTreeMap::from([("title".into(), format!("Factory note {index}").into())])
            }),
    )
    .await?;
    assert_eq!(owner.notes.len(), 2);
    for note in &*owner.notes {
        assert_eq!(note.owner_id, owner.id);
        assert_eq!(note.owner.id, owner.id);
    }
    Ok(())
}

async fn exercise_factory_child_methods(existing: &EagerVideo) -> DatabaseResult<()> {
    let calls = Arc::new(AtomicUsize::new(0));
    let resolved = calls.clone();
    let records = Factory::<EagerArticle>::new(|| {
        BTreeMap::from([("headline".into(), "Factory batch parent".into())])
    })
    .count(2)
    .has(
        move |article: &EagerArticle| {
            resolved.fetch_add(1, Ordering::Relaxed);
            article.labels()
        },
        Factory::<EagerMediaLabel>::new(|| BTreeMap::from([("media_id".into(), 777_i64.into())]))
            .after_making(|label| {
                label.set_attribute("media_id", 778_i64);
                Ok(())
            })
            .count(2),
    )
    .after_creating_mut(|article| {
        assert_eq!(article.labels.len(), 2);
        Ok(())
    })
    .create()
    .await?;
    assert_eq!(records.len(), 2);
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    for article in records.iter() {
        for label in &*article.labels {
            assert_eq!(label.media_id, article.id);
            assert!(matches!(&*label.media, EagerMedia::Article(owner) if owner.id == article.id));
        }
        let loaded = EagerArticle::query()
            .with(EagerArticle::labels)
            .find_or_fail(article.id)
            .await?;
        assert_eq!(loaded.labels.len(), 2);
    }

    let single = create!(EagerVideo {
        id: 9620_i64,
        caption: "Single factory child"
    })
    .has(
        EagerVideo::latest_label,
        Factory::<EagerMediaLabel>::new(BTreeMap::new),
    )
    .await?;
    assert_eq!(single.latest_label.as_ref().unwrap().media_id, single.id);
    assert!(
        matches!(&*single.latest_label.as_ref().unwrap().media, EagerMedia::Video(owner) if owner.id == single.id)
    );

    let videos = Factory::<EagerVideo>::new(BTreeMap::new);
    let child = Factory::<EagerMediaLabel>::new(BTreeMap::new).r#for(
        EagerMediaLabel::previous,
        Factory::<EagerVideo>::new(|| panic!("后置子工厂应复用已有视频")),
    );
    let parent = create!((videos) { id: 9622_i64, caption: "Factory child after overrides" })
        .has(EagerVideo::labels, child)
        .recycle(existing)
        .await?;
    assert_eq!(parent.labels.len(), 1);
    assert!(
        matches!(&*parent.labels[0].previous, Some(EagerMedia::Video(owner)) if owner.id == existing.id)
    );

    let failure = create!(EagerVideo {
        id: 9623_i64,
        caption: "Rollback factory child"
    })
    .has(
        EagerVideo::labels,
        Factory::<EagerMediaLabel>::new(|| BTreeMap::from([("id".into(), 9624_i64.into())]))
            .after_creating_mut(|_| Err(DatabaseError::InvalidQuery("子工厂回调失败"))),
    )
    .await;
    assert!(matches!(
        failure,
        Err(DatabaseError::InvalidQuery("子工厂回调失败"))
    ));
    assert!(EagerVideo::query().find(9623).await?.is_none());
    assert!(EagerMediaLabel::query().find(9624).await?.is_none());
    Ok(())
}

async fn exercise_factory_child_rollback(connection: &Connection) -> DatabaseResult<()> {
    const CANCELLED: &str = "直接子工厂回调失败";

    let parents =
        || Factory::<EagerVideo>::new(|| BTreeMap::from([("caption".into(), "Plant".into())]));
    let single = parents().has(
        EagerVideo::labels,
        Factory::<EagerMediaLabel>::new(BTreeMap::new)
            .after_creating_mut(|_| Err(DatabaseError::InvalidQuery(CANCELLED))),
    );
    let mut transaction = connection.begin_transaction().await?;
    let active = connection.clone();
    transaction
        .scope_boxed(move |_| {
            Box::pin(async move {
                let survivor = create!(EagerVideo {
                    id: 9630_i64,
                    caption: "Survivor"
                })
                .await?;
                let failed = single
                    .create_one_on(&active, BTreeMap::from([("id".into(), 9631_i64.into())]))
                    .await;
                assert!(matches!(
                    failed,
                    Err(DatabaseError::InvalidQuery(CANCELLED))
                ));
                assert!(EagerVideo::query().find(survivor.id).await?.is_some());
                assert!(EagerVideo::query().find(9631).await?.is_none());
                Ok(())
            })
        })
        .await?;
    transaction.commit().await?;

    let sequence = AtomicUsize::new(0);
    let batch = parents().count(2).has(
        EagerVideo::labels,
        Factory::<EagerMediaLabel>::new(BTreeMap::new).after_creating_with_parent(
            |_, parent: Option<&EagerVideo>| {
                if parent.expect("子工厂的父模型").id == 9633 {
                    return Err(DatabaseError::InvalidQuery(CANCELLED));
                }
                Ok(())
            },
        ),
    );
    let failed = batch
        .create_with_state_on(connection, |_| {
            let id = 9632 + sequence.fetch_add(1, Ordering::Relaxed) as i64;
            BTreeMap::from([("id".into(), id.into())])
        })
        .await;
    assert!(matches!(
        failed,
        Err(DatabaseError::InvalidQuery(CANCELLED))
    ));
    assert!(EagerVideo::query().find(9630).await?.is_some());
    for id in 9631..=9633_i64 {
        assert!(EagerVideo::query().find(id).await?.is_none());
        assert_eq!(
            EagerMediaLabel::query()
                .filter(EagerMediaLabel::media_id.eq(id))
                .count()
                .await?,
            0
        );
    }
    Ok(())
}

#[test]
#[should_panic(expected = "单条关系的工厂应生成一条记录，实际设置了 2 条")]
fn singular_factory_child_requires_one_record() {
    drop(EagerVideo::create().has(
        EagerVideo::latest_label,
        Factory::<EagerMediaLabel>::new(BTreeMap::new).count(2),
    ));
}

async fn exercise_factory_relation_methods(
    article: &EagerArticle,
    video: &EagerVideo,
    remote: &EagerVideo,
) -> DatabaseResult<()> {
    let source = || Factory::<EagerMediaLabel>::new(BTreeMap::new);
    let labels = source()
        .count(3)
        .r#for(EagerMediaLabel::media, video)
        .for_existing(EagerMediaLabel::previous, article.clone())
        .create()
        .await?;
    assert_eq!(labels.len(), 3);
    assert!(labels.iter().all(|label| label.media_id == video.id
        && label.media_type.name() == "clip"
        && matches!(&*label.media, EagerMedia::Video(owner) if owner.id == video.id)
        && matches!(&*label.previous, Some(EagerMedia::Article(owner)) if owner.id == article.id)));

    let owner_count = Arc::new(AtomicUsize::new(0));
    let counted = owner_count.clone();
    let videos = Factory::<EagerVideo>::new(|| {
        BTreeMap::from([("caption".into(), "Owner made once per batch".into())])
    })
    .after_creating_mut(move |_| {
        counted.fetch_add(1, Ordering::Relaxed);
        Ok(())
    });
    let relations = Arc::new(AtomicUsize::new(0));
    let called = relations.clone();
    let labels = source()
        .count(2)
        .r#for(
            move |label: &EagerMediaLabel| {
                called.fetch_add(1, Ordering::Relaxed);
                label.media()
            },
            videos,
        )
        .create()
        .await?;
    assert_eq!(relations.load(Ordering::Relaxed), 2);
    assert_eq!(owner_count.load(Ordering::Relaxed), 1);
    assert_eq!(labels[0].media_id, labels[1].media_id);
    assert!(
        matches!(&*labels[1].media, EagerMedia::Video(owner) if owner.caption == "Owner made once per batch")
    );

    let factory = source().r#for(
        EagerMediaLabel::media,
        Factory::<EagerVideo>::new(|| panic!("显式所属模型应跳过默认工厂")),
    );
    let overridden = create!((factory) { media: article }).await?;
    assert!(matches!(&*overridden.media, EagerMedia::Article(owner) if owner.id == article.id));

    let named = source()
        .count(2)
        .connection(Some("reporting"))
        .r#for(EagerMediaLabel::media, remote)
        .create()
        .await?;
    assert_eq!(named.len(), 2);
    assert!(named.iter().all(
        |label| label.get_connection_name() == Some("reporting") && label.media_id == remote.id
    ));
    let failed = source()
        .count(2)
        .r#for(EagerMediaLabel::media, remote)
        .create()
        .await;
    assert!(matches!(
        failed,
        Err(DatabaseError::InvalidQuery(
            "mixed relationship connections"
        ))
    ));
    Ok(())
}

async fn exercise_factory_recycle(
    article: &EagerArticle,
    video: &EagerVideo,
    reporting: &Connection,
) -> DatabaseResult<()> {
    type LabelOwner = MorphTo<EagerMediaLabel>;
    type ArticleLabels =
        openrust::database::eloquent::relations::MorphMany<EagerArticle, EagerMediaLabel>;

    let no_new_video = || Factory::<EagerVideo>::new(|| panic!("已有视频应当被复用"));
    let labels = Factory::<EagerMediaLabel>::new(BTreeMap::new).recycle(video);
    let before = create!((labels) { media: no_new_video(), rank: 1 }).await?;
    let labels = Factory::<EagerMediaLabel>::new(BTreeMap::new);
    let articles = vec![article.clone()];
    let after = create!((labels) {
        media: no_new_video(),
        previous: Factory::<EagerArticle>::new(|| panic!("已有文章应当被复用")),
        rank: 2,
    })
    .recycle(video)
    .recycle(&articles)
    .await?;
    assert_eq!(before.media_id, video.id);
    assert_eq!(after.media_id, video.id);
    assert!(matches!(&*after.previous, Some(EagerMedia::Article(owner)) if owner.id == article.id));

    let labels = Factory::<EagerMediaLabel>::new(BTreeMap::new).for_named::<_, LabelOwner>(
        "media",
        Factory::<EagerVideo>::new(|| {
            BTreeMap::from([
                ("id".into(), 9530_i64.into()),
                ("caption".into(), "First operation owner".into()),
            ])
        }),
    );
    let first = labels.create_one(BTreeMap::new()).await?;
    assert_eq!(first.media_id, 9530);
    let second = create!((labels) { rank: 3 })
        .recycle(std::slice::from_ref(video))
        .await?;
    assert!(matches!(&*second.media, EagerMedia::Video(owner) if owner.id == video.id));

    let labels = Factory::<EagerMediaLabel>::new(BTreeMap::new)
        .for_named::<_, LabelOwner>("previous", no_new_video())
        .count(2);
    let articles =
        Factory::<EagerArticle>::new(BTreeMap::new).has_named::<_, ArticleLabels>("labels", labels);
    let parent =
        create!((articles) { id: 9531_i64, headline: "Parent with recycled child owners" })
            .recycle(vec![video.clone()])
            .await?;
    let saved = EagerArticle::query()
        .with(EagerArticle::labels.with(EagerMediaLabel::previous))
        .find_or_fail(parent.id)
        .await?;
    assert_eq!(saved.labels.len(), 2);
    assert!(saved.labels.iter().all(
        |label| matches!(&*label.previous, Some(EagerMedia::Video(owner)) if owner.id == video.id)
    ));

    let labels = Factory::<EagerMediaLabel>::new(BTreeMap::new).connection(Some("reporting"));
    let foreign = create!((labels) {
        media: Factory::<EagerVideo>::new(|| BTreeMap::from([("id".into(), 9532_i64.into()), ("caption".into(), "Named source generated owner".into())])),
    }).recycle(video).await?;
    assert_eq!(foreign.media_id, 9532);
    assert!(
        matches!(&*foreign.media, EagerMedia::Video(owner) if owner.get_connection_name() == Some("reporting"))
    );
    assert!(EagerVideo::query_on(reporting).find(9532).await?.is_some());
    assert!(EagerVideo::query().find(9532).await?.is_none());
    Ok(())
}

#[test]
#[should_panic(expected = "`recycle` 需要从 `EagerVideo::factory()` 开始创建")]
fn factory_recycle_requires_a_factory_target() {
    let owner = EagerVideo::from_state(ModelState::default());
    drop(EagerVideo::create().recycle(&owner));
}

async fn exercise_factory_create_target(
    video: &EagerVideo,
    reporting: &Connection,
) -> DatabaseResult<()> {
    type LabelOwner = MorphTo<EagerMediaLabel>;
    type VideoLabels =
        openrust::database::eloquent::relations::MorphMany<EagerVideo, EagerMediaLabel>;

    let default_owner = Factory::<EagerArticle>::new(|| panic!("显式关系应跳过工厂所属模型"));
    let labels =
        Factory::<EagerMediaLabel>::new(|| BTreeMap::from([("rank".into(), 1_i64.into())]))
            .state(|values| {
                assert_eq!(values.get("rank"), Some(&Value::Integer(1)));
                BTreeMap::from([("rank".into(), 2_i64.into())])
            })
            .for_named::<_, LabelOwner>("media", default_owner)
            .after_making(|label| {
                assert_eq!(label.rank, Some(4));
                assert_eq!(label.media_type.name(), "clip");
                Ok(())
            })
            .after_creating(|label| async move {
                assert!(matches!(&*label.media, EagerMedia::Video(_)));
                Ok(())
            });
    let label = create!((labels) { media: video, rank: 3_i64 })
        .rank(4_i64)
        .await?;
    let stored = EagerMediaLabel::query()
        .with(EagerMediaLabel::media)
        .find_or_fail(label.id)
        .await?;
    assert_eq!(stored.rank, Some(4));
    assert!(matches!(&*stored.media, EagerMedia::Video(owner) if owner.id == video.id));

    let factory = Factory::<EagerMediaLabel>::new(BTreeMap::new)
        .for_named::<_, LabelOwner>(
            "media",
            Factory::<EagerArticle>::new(|| {
                BTreeMap::from([
                    ("id".into(), 9482_i64.into()),
                    ("headline".into(), "Default factory owner".into()),
                ])
            }),
        )
        .connection(Some("reporting"));
    let label = create!((factory) { rank: 5_i64 }).await?;
    assert_eq!(label.get_connection_name(), Some("reporting"));
    assert!(matches!(&*label.media, EagerMedia::Article(owner) if owner.id == 9482));
    assert!(EagerArticle::query().find(9482).await?.is_none());
    assert_eq!(
        EagerArticle::query_on(reporting)
            .find_or_fail(9482)
            .await?
            .headline,
        "Default factory owner"
    );

    let videos = Factory::<EagerVideo>::new(|| {
        BTreeMap::from([("caption".into(), "Overridden factory caption".into())])
    })
    .after_creating(|video| async move {
        assert_eq!(video.labels.len(), 1);
        assert_eq!(video.labels[0].media_id, video.id);
        Ok(())
    });
    let video = create!((videos) {
        id: 9483_i64,
        caption: "Explicit factory caption",
        labels: [EagerMediaLabel { id: 9484_i64 }],
    })
    .await?;
    assert_eq!(video.caption, "Explicit factory caption");
    assert_eq!(video.labels[0].media_type.name(), "clip");

    let videos = Factory::<EagerVideo>::new(BTreeMap::new)
        .has_named::<_, VideoLabels>(
            "labels",
            Factory::<EagerMediaLabel>::new(|| BTreeMap::from([("id".into(), 9486_i64.into())])),
        )
        .after_creating(|_| async {
            Err(DatabaseError::InvalidQuery("工厂创建后回调失败"))
        });
    let failed = create!((videos) { id: 9485_i64, caption: "Rollback factory target" }).await;
    assert!(matches!(
        failed,
        Err(DatabaseError::InvalidQuery("工厂创建后回调失败"))
    ));
    assert!(EagerVideo::query().find(9485).await?.is_none());
    assert!(EagerMediaLabel::query().find(9486).await?.is_none());
    Ok(())
}

async fn exercise_morph_factory_owner(
    existing: &EagerVideo,
    reporting: &Connection,
    duplicate: i64,
) -> DatabaseResult<()> {
    let factory = |caption: &'static str| {
        Factory::<EagerVideo>::new(move || BTreeMap::from([("caption".into(), caption.into())]))
    };
    let ancestor = |id, headline: &'static str| {
        Factory::<EagerArticle>::new(move || {
            BTreeMap::from([
                ("id".into(), Value::from(id)),
                ("headline".into(), headline.into()),
            ])
        })
    };
    let created = Arc::new(AtomicUsize::new(0));
    let creating_count = created.clone();
    let child = create!(EagerMediaLabel {
        media: factory("Factory default")
            .state(|_| BTreeMap::from([("caption".into(), "Factory state".into())]))
            .parent_attribute("id", ancestor(9461_i64, "Expanded factory owner"))
            .after_creating_mut(move |owner| {
                assert!(owner.state().exists());
                creating_count.fetch_add(1, Ordering::Relaxed);
                Ok(())
            }),
        previous: factory("Recycled factory must not be evaluated")
            .recycle(existing.clone())
            .after_making(|_| panic!("已复用模型时不会调用工厂")),
    })
    .await?;
    assert_eq!(created.load(Ordering::Relaxed), 1);
    assert_eq!(child.media_id, 9461);
    assert_eq!(child.media_type.name(), "clip");
    assert!(matches!(&*child.media, EagerMedia::Video(owner) if owner.caption == "Factory state"));
    assert!(matches!(&*child.previous, Some(EagerMedia::Video(owner)) if owner.id == existing.id));
    assert_eq!(
        EagerArticle::query().find_or_fail(9461).await?.headline,
        "Expanded factory owner"
    );
    assert!(
        matches!(child.media().first().await?, Some(EagerMedia::Video(owner)) if owner.id == 9461)
    );

    let overridden = create!(EagerMediaLabel {
        media: Factory::<EagerVideo>::new(|| panic!("显式外键应跳过工厂")),
        media_id: existing.id,
    })
    .await?;
    assert_eq!(overridden.media_type.name(), "clip");
    assert!(!overridden.media.is_loaded());

    let failed = create!(EagerMediaLabel {
        id: duplicate,
        media: factory("Factory owner rolls back")
            .parent_attribute("id", ancestor(9462_i64, "Factory ancestor rolls back")),
    })
    .await;
    assert!(
        matches!(&failed, Err(error) if error.is_unique_violation()),
        "{:?}",
        failed.as_ref().err()
    );
    assert!(EagerVideo::query().find(9462).await?.is_none());
    assert!(EagerArticle::query().find(9462).await?.is_none());

    let named = create!(EagerMediaLabel::query_on(reporting) {
        media: factory("Named factory owner")
            .recycle(existing.clone())
            .parent_attribute("id", ancestor(9463_i64, "Named factory ancestor")),
    })
    .await?;
    assert_eq!(named.media_id, 9463);
    assert!(
        matches!(&*named.media, EagerMedia::Video(owner) if owner.get_connection_name() == Some("reporting"))
    );
    assert!(EagerVideo::query().find(9463).await?.is_none());
    assert!(
        EagerArticle::query_on(reporting)
            .find(9463)
            .await?
            .is_some()
    );

    let foreign = create!(EagerMediaLabel {
        media: Factory::<EagerVideo>::new(|| panic!("跨连接工厂不应开始生成"))
            .connection(Some("reporting")),
    })
    .await;
    assert!(matches!(
        foreign,
        Err(DatabaseError::InvalidQuery(
            "嵌套工厂必须使用所属事务的连接"
        ))
    ));

    let split = create!(EagerMediaLabel {
        media: factory("Nested cross-connection factory").parent_attribute(
            "id",
            ancestor(9464_i64, "Cross-connection ancestor").connection(Some("reporting"))
        ),
    })
    .await;
    assert!(matches!(
        split,
        Err(DatabaseError::InvalidQuery(
            "嵌套工厂必须使用所属事务的连接"
        ))
    ));
    assert!(
        EagerArticle::query_on(reporting)
            .find(9464)
            .await?
            .is_none()
    );
    Ok(())
}

async fn exercise_nested_child_creates(
    reporting: &Connection,
    existing: &NestedOwner,
) -> DatabaseResult<()> {
    let graph = create!(NestedOwner {
        name: "owner with new children",
        supervisor: NestedOwner {
            name: "graph supervisor",
            notes: [NestedNote {
                title: "supervisor graph note"
            }],
        },
        featured_note: NestedNote {
            title: "featured graph note"
        },
        notes: [
            NestedNote {
                title: "graph note one",
                owner_id: existing.id
            },
            NestedNote {
                title: "graph note two"
            },
        ],
    })
    .await?;
    let supervisor = graph.supervisor.as_ref().unwrap();
    assert_eq!(supervisor.name, "graph supervisor");
    assert_eq!(supervisor.notes[0].owner_id, supervisor.id);
    assert_eq!(graph.featured_note.owner_id, graph.id);
    assert_eq!(graph.featured_note.owner.id, graph.id);
    assert_eq!(
        graph
            .notes
            .iter()
            .map(|note| note.title.as_str())
            .collect::<Vec<_>>(),
        ["graph note one", "graph note two"]
    );
    for note in &*graph.notes {
        assert!(note.id > 0);
        assert_eq!(note.owner_id, graph.id);
        assert_eq!(note.owner.id, graph.id);
        assert!(!note.owner.relation_loaded("notes"));
        assert_eq!(
            NestedNote::query().find_or_fail(note.id).await?.owner_id,
            graph.id
        );
    }

    let trainee = create!(graph.trainees() {
        name: "owner under bound supervisor",
        notes: [NestedNote { title: "bound child note" }],
    })
    .await?;
    assert_eq!(trainee.supervisor_id, Some(graph.id));
    assert_eq!(trainee.notes[0].owner_id, trainee.id);

    let fluent = NestedOwner::create()
        .name("fluent child owner")
        .notes([NestedNote::create()
            .title("first fluent note")
            .owner(NestedOwner::create().name("discarded nested owner"))])
        .notes([NestedNote::create().title("second fluent note")])
        .await?;
    assert_eq!(fluent.notes.len(), 2);
    assert_eq!(fluent.notes[0].owner_id, fluent.id);
    assert_eq!(fluent.notes[1].title, "second fluent note");
    assert!(
        NestedOwner::query()
            .filter(NestedOwner::name.eq("discarded nested owner"))
            .first()
            .await?
            .is_none()
    );

    let named = create!(NestedOwner::query_on(reporting) {
        name: "reporting child owner",
        notes: [NestedNote { title: "reporting child note" }],
    })
    .await?;
    assert_eq!(named.notes[0].get_connection_name(), Some("reporting"));
    assert_eq!(named.notes[0].owner.id, named.id);
    assert!(
        NestedNote::query()
            .filter(NestedNote::title.eq("reporting child note"))
            .first()
            .await?
            .is_none()
    );

    let empty = create!(NestedOwner {
        name: "loaded empty children",
        notes: []
    })
    .await?;
    assert!(empty.notes.is_empty());

    let batch = create!([
        NestedOwner {
            name: "rollback complete graph",
            notes: [NestedNote {
                title: "rollback first graph note"
            }],
        },
        NestedOwner {
            name: "rollback failed graph",
            featured_note: NestedNote {
                title: "rollback featured note"
            },
            notes: [NestedNote {
                title: "graph note one"
            }],
        },
    ])
    .await;
    assert!(
        matches!(&batch, Err(error) if error.is_unique_violation()),
        "{:?}",
        batch.as_ref().err()
    );

    let mixed = create!(NestedOwner {
        name: "rollback cross connection graph",
        reporting_notes: [NestedReportingNote {
            title: "cross connection child"
        }],
    })
    .await;
    assert!(matches!(
        mixed,
        Err(DatabaseError::InvalidQuery("model transaction connection"))
    ));
    assert!(
        NestedOwner::query()
            .filter(
                NestedOwner::name.eq("rollback complete graph")
                    | NestedOwner::name.eq("rollback failed graph")
                    | NestedOwner::name.eq("rollback cross connection graph")
            )
            .first()
            .await?
            .is_none()
    );
    assert!(
        NestedNote::query()
            .filter(
                NestedNote::title.eq("rollback first graph note")
                    | NestedNote::title.eq("rollback featured note")
            )
            .first()
            .await?
            .is_none()
    );
    assert!(
        NestedReportingNote::query()
            .filter(NestedReportingNote::title.eq("cross connection child"))
            .first()
            .await?
            .is_none()
    );
    Ok(())
}

async fn exercise_declared_many_to_many_creates(
    connection: &Connection,
    author: &DeclaredAuthor,
) -> DatabaseResult<()> {
    Box::pin(exercise_nested_many_to_many_creates(connection)).await?;
    let mut schema = connection.get_schema_builder();
    schema
        .create("eager_created_tags", |table| {
            table.id();
            table.string("label", 40);
        })
        .await?;
    schema
        .create("eager_created_tag_links", |table| {
            table.big_integer("author_id");
            table.big_integer("tag_id");
        })
        .await?;
    let generated = create!(author.generated_tags() { label: "generated" }).await?;
    assert!(generated.id > 0);
    let id = connection
        .table("eager_created_tag_links")
        .r#where("author_id", "=", author.id)
        .value_untyped("tag_id")
        .await?;
    assert_eq!(id, Value::from(generated.id));
    schema.drop("eager_created_tag_links").await?;
    schema.drop("eager_created_tags").await?;

    let explicit = author
        .linked_posts()
        .create_with(joined!(AuthorPost {
            level: "explicit",
            note: None::<String>,
            weight: 8,
        }))
        .id(9451)
        .author_id(1)
        .score(44)
        .await?;
    assert_eq!(explicit.id, 9451);
    assert_eq!(explicit.author_id, 1);
    assert_eq!(explicit.get_connection_name(), Some(connection.get_name()));

    let filtered = author
        .raw_linked_posts()
        .with_timestamps()
        .with_pivot_value("access_level", "raw")?;
    let raw = create!((filtered) { id: 9452, author_id: 1 }).await?;
    assert_eq!(raw.id, 9452);

    let defaults = joined!(AuthorPost {
        level: "default",
        note: None::<String>
    });
    let first_group = author.linked_posts().with_create_values(defaults.clone())?;
    let direct = first_group.create().id(9453).author_id(1).await?;
    assert_eq!(direct.id, 9453);
    let group = author
        .linked_posts()
        .with_create_values(defaults.clone())?
        .create_many([
            create!(DeclaredPost {
                id: 9454,
                author_id: 1
            }),
            create!(DeclaredPost {
                id: 9455,
                author_id: 1
            }),
        ])
        .await?;
    assert_eq!(
        group.iter().map(|post| post.id).collect::<Vec<_>>(),
        [9454, 9455]
    );

    let typed = author.linked_posts().with_create_values(defaults.clone())?;
    let from_macro = create!((typed) { id: 9456, author_id: 1 }).await?;
    assert_eq!(from_macro.id, 9456);
    let joined = author.linked_posts().joined().get().await?;
    let inserted: Vec<_> = joined.iter().filter(|post| post.model.id >= 9451).collect();
    assert_eq!(inserted.len(), 6);
    let saved = inserted.iter().find(|post| post.model.id == 9451).unwrap();
    assert_eq!(saved.join.level, "explicit");
    assert_eq!(saved.join.note, None);
    assert_eq!(saved.join.weight, 8);
    assert_eq!(
        inserted
            .iter()
            .find(|post| post.model.id == 9452)
            .unwrap()
            .join
            .level,
        "raw"
    );
    assert!(
        inserted
            .iter()
            .filter(|post| post.model.id >= 9453)
            .all(|post| post.join.level == "default" && post.join.weight == 3)
    );

    let raw_links = author
        .raw_linked_posts()
        .with_timestamps()
        .with_pivot_value("access_level", "raw")?;
    assert_eq!(raw_links.count().await?, 1);
    assert_eq!(raw_links.detach(&raw).await?, 1);
    raw_links
        .attach((
            &raw,
            openrust::database::Values::new().set("weight", 11_i64),
        ))
        .await?;
    assert_eq!(raw_links.get().await?[0].id, raw.id);
    let raw_row = || {
        connection
            .table("eager_author_posts")
            .r#where("post_id", "=", raw.id)
    };
    assert_eq!(raw_row().value_untyped("weight").await?, Value::Integer(11));
    let before = raw_row().value_untyped("updated_at").await?;
    assert_ne!(before, Value::Null);
    assert_eq!(
        raw_links
            .update_join_row(&raw, openrust::database::Values::new())
            .await?,
        0
    );
    assert_eq!(raw_row().value_untyped("updated_at").await?, before);

    let missing = create!(author.linked_posts() { id: 9461, author_id: 1 }).await;
    assert!(
        matches!(missing, Err(DatabaseError::MissingAttribute { attribute, .. }) if attribute == "access_level")
    );
    let raw_missing =
        create!(author.raw_linked_posts().with_timestamps() { id: 9462, author_id: 1 }).await;
    assert!(
        matches!(
            raw_missing,
            Err(DatabaseError::Driver { .. }
                | DatabaseError::Sqlite { .. }
                | DatabaseError::Postgres { .. }
                | DatabaseError::Mysql { .. })
        ),
        "{:?}",
        raw_missing.as_ref().err()
    );
    let first = author.linked_posts().with_create_values(defaults)?;
    let batch = create!([
        (first) { id: 9463, author_id: 1 },
        author.linked_posts() { id: 9464, author_id: 1 },
    ])
    .await;
    assert!(
        matches!(batch, Err(DatabaseError::MissingAttribute { attribute, .. }) if attribute == "access_level")
    );
    assert_eq!(
        connection
            .table("eager_posts")
            .r#where("id", ">=", 9461_i64)
            .count_column("*")
            .await?,
        0
    );
    assert_eq!(
        connection
            .table("eager_author_posts")
            .r#where("post_id", ">=", 9461_i64)
            .count_column("*")
            .await?,
        0
    );

    connection
        .table("eager_author_posts")
        .r#where("post_id", ">=", 9451_i64)
        .delete()
        .await?;
    connection
        .table("eager_posts")
        .r#where("id", ">=", 9451_i64)
        .delete()
        .await?;
    Ok(())
}

async fn exercise_bound_pivot_expressions(
    connection: &Connection,
    author: &DeclaredAuthor,
) -> DatabaseResult<()> {
    let posts = create!([
        DeclaredPost {
            id: 9491,
            author_id: 1
        },
        DeclaredPost {
            id: 9492,
            author_id: 1
        },
        DeclaredPost {
            id: 9493,
            author_id: 1
        },
    ])
    .await?;
    let [first, second, third] = posts.as_slice() else {
        unreachable!("三条回归记录")
    };
    let links = author
        .raw_linked_posts()
        .with_timestamps()
        .with_pivot_value("access_level", "expression")?;
    let shadow = author
        .raw_linked_posts()
        .with_timestamps()
        .with_pivot_value("access_level", "shadow")?;
    shadow
        .attach((first, Values::new().set("weight", 900_i64)))
        .await?;
    let value = |sql, amount| {
        Values::new().set(
            "weight",
            Expression::new(sql).with_bindings(vec![Value::Integer(amount)]),
        )
    };
    let weight = |key, level| {
        connection
            .table("eager_author_posts")
            .r#where("post_id", "=", key)
            .r#where("access_level", "=", level)
            .value_untyped("weight")
    };

    links
        .attach([(first, value("10 + ?", 2)), (second, value("10 + ?", 5))])
        .await?;
    assert_eq!(links.count().await?, 2);
    assert_eq!(weight(first.id, "expression").await?, Value::Integer(12));
    assert_eq!(weight(second.id, "expression").await?, Value::Integer(15));
    assert_eq!(
        links
            .update_join_row([first, second], value("weight + ?", 4))
            .await?,
        2
    );
    assert_eq!(weight(first.id, "expression").await?, Value::Integer(16));
    assert_eq!(weight(second.id, "expression").await?, Value::Integer(19));

    let protected = Values::new().set("eager_author_posts.author_id", Expression::new("2"));
    assert!(matches!(
        links.update_join_row(first, protected).await,
        Err(DatabaseError::InvalidQuery(_))
    ));
    let synced = links
        .sync([(first, value("weight + ?", 2)), (third, value("20 + ?", 2))])
        .await?;
    assert_eq!(synced.updated, [first.id]);
    assert_eq!(synced.attached, [third.id]);
    assert_eq!(synced.detached, [second.id]);
    assert_eq!(weight(first.id, "expression").await?, Value::Integer(18));
    assert_eq!(weight(third.id, "expression").await?, Value::Integer(22));

    let toggled = links
        .toggle([(first, Values::new()), (second, value("20 + ?", 3))])
        .await?;
    assert_eq!(toggled.attached, [second.id]);
    assert_eq!(toggled.detached, [first.id]);
    assert!(toggled.updated.is_empty());
    assert_eq!(weight(second.id, "expression").await?, Value::Integer(23));
    assert_eq!(weight(first.id, "shadow").await?, Value::Integer(900));

    let invalid = value("missing_pivot_column + ?", 1);
    let bad_attach = invalid.clone().set("note", "different column shape");
    assert!(
        links
            .attach([(first, value("40 + ?", 1)), (third, bad_attach)])
            .await
            .is_err()
    );
    assert!(links.find(first.id).await?.is_none());
    assert!(
        links
            .sync([(third, value("weight + ?", 1)), (first, invalid.clone())])
            .await
            .is_err()
    );
    assert_eq!(links.count().await?, 2);
    assert_eq!(weight(second.id, "expression").await?, Value::Integer(23));
    assert_eq!(weight(third.id, "expression").await?, Value::Integer(22));
    assert_eq!(links.detach((second, invalid)).await?, 1);
    assert_eq!(shadow.count().await?, 1);

    let keys: Vec<_> = posts.iter().map(|post| Value::Integer(post.id)).collect();
    connection
        .table("eager_author_posts")
        .where_in("post_id", keys.clone())
        .delete()
        .await?;
    connection
        .table("eager_posts")
        .where_in("id", keys)
        .delete()
        .await?;
    Ok(())
}

async fn exercise_nested_many_to_many_creates(connection: &Connection) -> DatabaseResult<()> {
    Box::pin(exercise_declared_morph_join(connection)).await?;
    let reporting = Db::connection(Some("reporting"))?;
    for source in [connection, &reporting] {
        let mut schema = source.get_schema_builder();
        schema
            .create("nested_pivot_articles", |table| {
                table.id();
                table.string("title", 60).unique();
            })
            .await?;
        schema
            .create("nested_pivot_tags", |table| {
                table.id();
                table.string("name", 60).unique();
            })
            .await?;
        schema
            .create("nested_pivot_links", |table| {
                table.big_integer("article_id");
                table.big_integer("tag_id");
                table.boolean("featured").default(false);
            })
            .await?;
        schema
            .create("nested_pivot_weights", |table| {
                table.big_integer("article_id").unique();
                table.big_integer("tag_id");
                table.big_integer("weight").default(7_i64);
            })
            .await?;
    }

    let article = create!(NestedPivotArticle {
        title: "nested links",
        tags: [
            NestedPivotTag { name: "second" },
            NestedPivotTag { name: "first" }
        ],
        weighted_tags: [NestedPivotTag { name: "weighted" }],
    })
    .await?;
    assert_eq!(
        article
            .tags
            .iter()
            .map(|tag| tag.name.as_str())
            .collect::<Vec<_>>(),
        ["second", "first"]
    );
    assert!(article.tags.iter().all(|tag| tag.id > 0));
    let loaded = NestedPivotArticle::query()
        .with(NestedPivotArticle::tags)
        .with(NestedPivotArticle::weighted_tags)
        .find_or_fail(article.id)
        .await?;
    assert_eq!(loaded.tags.len(), 2);
    assert!(
        article
            .tags
            .iter()
            .all(|tag| loaded.tags.iter().any(|saved| saved.id == tag.id))
    );
    assert!(article.weighted_tags.try_loaded().is_none());
    assert_eq!(loaded.weighted_tags[0].name, "weighted");
    assert_eq!(
        loaded.weighted_tags[0].join.tag_id,
        loaded.weighted_tags[0].id
    );
    assert_eq!(loaded.weighted_tags[0].join.weight, 7);

    let fluent = NestedPivotArticle::create()
        .title("fluent nested links")
        .tags([NestedPivotTag::create().name("fluent first")])
        .tags([NestedPivotTag::create().name("fluent second")])
        .weighted_tags([])
        .weighted_tags([NestedPivotTag::create().name("fluent weighted")])
        .weighted_tags([])
        .await?;
    assert_eq!(fluent.tags.len(), 2);
    assert_eq!(fluent.tags[0].name, "fluent first");
    assert_eq!(fluent.tags[1].name, "fluent second");
    assert!(fluent.weighted_tags.try_loaded().is_none());

    let empty = create!(NestedPivotArticle {
        title: "empty links",
        tags: [],
        weighted_tags: []
    })
    .await?;
    assert!(empty.tags.is_empty());
    assert!(empty.weighted_tags.is_empty());

    let named = create!(NestedPivotArticle::query_on(&reporting) {
        title: "reporting links",
        tags: [NestedPivotTag { name: "reporting raw" }],
        weighted_tags: [NestedPivotTag { name: "reporting typed" }],
    })
    .await?;
    assert_eq!(named.tags[0].get_connection_name(), Some("reporting"));
    let typed = named.weighted_tags().joined().get().await?;
    assert_eq!(typed[0].join.weight, 7);
    assert!(
        NestedPivotTag::query()
            .filter(NestedPivotTag::name.eq("reporting typed"))
            .first()
            .await?
            .is_none()
    );

    let tables = [
        "nested_pivot_articles",
        "nested_pivot_tags",
        "nested_pivot_links",
        "nested_pivot_weights",
    ];
    let mut before = Vec::new();
    for table in tables {
        before.push(connection.table(table).count_column("*").await?);
    }
    let failed = create!(NestedPivotArticle {
        title: "rollback single pivot graph",
        tags: [NestedPivotTag {
            name: "raw before failed pivot"
        }],
        weighted_tags: [
            NestedPivotTag {
                name: "first weight"
            },
            NestedPivotTag {
                name: "conflicting weight"
            }
        ],
    })
    .await;
    assert!(
        matches!(&failed, Err(error) if error.is_unique_violation()),
        "{:?}",
        failed.as_ref().err()
    );
    let batch = create!([
        NestedPivotArticle {
            title: "rollback first pivot graph",
            tags: [NestedPivotTag {
                name: "raw in first graph"
            }],
            weighted_tags: [NestedPivotTag {
                name: "first graph weight"
            }],
        },
        NestedPivotArticle {
            title: "rollback second pivot graph",
            weighted_tags: [
                NestedPivotTag {
                    name: "second graph weight"
                },
                NestedPivotTag {
                    name: "second graph conflict"
                }
            ],
        },
    ])
    .await;
    assert!(
        matches!(&batch, Err(error) if error.is_unique_violation()),
        "{:?}",
        batch.as_ref().err()
    );
    for (table, expected) in tables.into_iter().zip(before) {
        assert_eq!(connection.table(table).count_column("*").await?, expected);
    }

    Box::pin(exercise_factory_join_has(connection, &reporting)).await?;
    for source in [connection, &reporting] {
        let mut schema = source.get_schema_builder();
        for table in tables.into_iter().rev() {
            schema.drop(table).await?;
        }
    }
    Ok(())
}

async fn exercise_declared_morph_join(connection: &Connection) -> DatabaseResult<()> {
    let mut schema = connection.get_schema_builder();
    for table in ["typed_link_stories", "typed_link_clips"] {
        schema
            .create(table, |table| {
                table.id();
            })
            .await?;
    }
    schema
        .create("typed_link_labels", |table| {
            table.id();
            table.string("name", 64).default("");
        })
        .await?;
    schema
        .create("typed_media_links", |table| {
            table.big_integer("label_ref");
            table.string("subject_type", 40);
            table.big_integer("subject_id");
            table.big_integer("priority").default(7_i64);
            table.timestamp("created_at", None).nullable();
            table.unique(&["label_ref", "subject_type", "subject_id"], None);
        })
        .await?;

    let label = create!(LinkedLabel { id: 31_i64 }).await?;
    let mut story = create!(LinkedStory { id: 15_i64 })
        .has(
            LinkedStory::labels,
            (&label, joined!(MediaLink { priority: 12 })),
        )
        .await?;
    let clip = create!(LinkedClip { id: 15_i64 })
        .has(
            LinkedClip::labels,
            ([&label], |_| joined!(MediaLink { priority: 5 })),
        )
        .await?;
    assert_eq!(clip.labels[0].id, label.id);
    assert!(!story.labels.is_loaded());
    story.load(LinkedStory::labels).await?;
    let link = &story.labels[0].join;
    assert_eq!(link.subject.key(), &story.id);
    assert!(link.subject.morph().is::<LinkedStory>());
    assert_eq!(link.priority, 12);
    assert!(link.created_at.is_some());
    assert_eq!(
        serde_json::to_value(&link.subject).unwrap(),
        json!({"type": "feature-story", "id": 15})
    );
    let decoded: MorphKey<LinkedMedia> =
        serde_json::from_value(json!({"type": "short-clip", "id": 15})).unwrap();
    assert!(decoded.morph().is::<LinkedClip>());
    assert_eq!(decoded.key(), &clip.id);
    assert!(
        serde_json::from_value::<MorphKey<LinkedMedia>>(json!({"type": "unknown", "id": 15}))
            .is_err()
    );

    let inverse = LinkedLabel::query()
        .with((LinkedLabel::stories, LinkedLabel::clips))
        .find_or_fail(label.id)
        .await?;
    let subject = &inverse.stories[0].join.subject;
    assert_eq!(subject, &link.subject);
    assert!(subject.morph().is::<LinkedStory>());
    assert_eq!(inverse.clips[0].id, clip.id);

    let direct = create!(story.labels() { id: 32_i64 }).await?;
    let reverse = create!(LinkedLabel { id: 33_i64 })
        .has(
            LinkedLabel::stories,
            (&story, joined!(MediaLink { priority: 19 })),
        )
        .await?;
    assert_eq!(reverse.stories().joined().get().await?[0].join.priority, 19);
    assert_eq!(story.labels().count().await?, 3);
    let before_sync = story.labels().joined().get().await?;
    assert!(
        before_sync
            .iter()
            .any(|entry| entry.id == direct.id && entry.join.priority == 7)
    );
    Box::pin(exercise_joined_queries(&story, &clip, &reverse)).await?;
    story
        .labels()
        .sync((&direct, joined!(MediaLink { priority: 27 })))
        .await?;
    assert_eq!(story.labels().joined().get().await?[0].join.priority, 27);
    assert!(label.stories().get().await?.is_empty());
    assert_eq!(label.clips().get().await?[0].id, clip.id);
    assert_eq!(story.labels().detach(&label).await?, 0);
    assert_eq!(label.clips().count().await?, 1);
    assert_eq!(
        LinkedStory::query()
            .where_attached_to(&story.labels(), std::slice::from_ref(&label))?
            .count()
            .await?,
        0
    );
    assert_eq!(
        LinkedClip::query()
            .where_attached_to(&clip.labels(), std::slice::from_ref(&label))?
            .count()
            .await?,
        1
    );
    assert_eq!(
        connection
            .table("typed_media_links")
            .r#where("subject_type", "=", "short-clip")
            .value_untyped("priority")
            .await?,
        Value::Integer(5)
    );

    let outside = connection.clone().outside_transaction();
    let typed_story = create!(LinkedStory::query_on(&outside) { id: 16_i64 })
        .has(
            LinkedStory::labels,
            (LinkedLabel::factory(), joined!(MediaLink { priority: 28 })),
        )
        .await?;
    let typed_link = typed_story.labels().joined().get().await?;
    assert_eq!(typed_link[0].name, "具名多态标签");
    assert_eq!(typed_link[0].join.priority, 28);
    assert!(typed_link[0].join.subject.morph().is::<LinkedStory>());
    assert_eq!(typed_link[0].join.subject.key(), &typed_story.id);

    let legacy_clip = Factory::<LinkedClip>::new(|| BTreeMap::from([("id".into(), 16_i64.into())]))
        .has(LinkedClip::labels, LinkedLabel::factory())
        .create()
        .await?;
    assert_eq!(legacy_clip.labels[0].name, "具名多态标签");
    assert_eq!(legacy_clip.labels().count().await?, 1);

    for table in [
        "typed_media_links",
        "typed_link_labels",
        "typed_link_clips",
        "typed_link_stories",
    ] {
        schema.drop(table).await?;
    }
    Ok(())
}

async fn exercise_joined_queries(
    story: &LinkedStory,
    clip: &LinkedClip,
    pinned: &LinkedLabel,
) -> DatabaseResult<()> {
    let unrelated = create!(LinkedLabel { id: 36_i64 }).await?;
    let mut selected = story.labels().query().filter(MediaLink::priority.eq(19));
    selected.or_where_key(unrelated.id);
    assert_eq!(
        update!(selected {
            name: "Pinned story"
        })
        .await?,
        1
    );
    assert_eq!(
        LinkedLabel::query().find_or_fail(pinned.id).await?.name,
        "Pinned story"
    );
    assert!(
        LinkedLabel::query()
            .find_or_fail(unrelated.id)
            .await?
            .name
            .is_empty()
    );
    assert_eq!(clip.labels().query().count().await?, 1);
    assert_eq!(
        update!(clip.labels().filter(MediaLink::priority.eq(19)) { name: "Other type" }).await?,
        0
    );
    assert_eq!(
        clip.labels()
            .filter(MediaLink::priority.eq(19))
            .count()
            .await?,
        0
    );
    assert_eq!(
        story
            .labels()
            .filter(MediaLink::priority.eq(19))
            .sole()
            .await?
            .id,
        pinned.id
    );
    let labeled = story
        .labels()
        .with(LinkedLabel::stories)
        .filter(LinkedLabel::id.eq(pinned.id))
        .sole()
        .await?;
    assert!(labeled.stories.is_loaded());
    let streamed: Vec<_> = clip.labels().cursor().try_collect().await?;
    assert_eq!(streamed.len(), 1);

    let ordered = story
        .labels()
        .joined()
        .query(|query| query.order_by(MediaLink::priority.desc()));
    let rows = ordered.clone().get().await?;
    assert_eq!(
        rows.iter().map(|row| row.join.priority).collect::<Vec<_>>(),
        [19, 12, 7]
    );
    assert_eq!(rows[0].id, pinned.id);
    assert_eq!(rows[0].join.subject.key(), &story.id);
    let serialized = serde_json::to_value(&rows[0]).unwrap();
    assert_eq!(serialized["join"]["priority"], 19);
    assert!(serialized.get("pivot").is_none());
    assert_eq!(ordered.first().await?.unwrap().id, pinned.id);
    assert_eq!(ordered.first_or_fail().await?.id, pinned.id);
    assert_eq!(ordered.find(pinned.id).await?.unwrap().join.priority, 19);
    assert!(ordered.find(unrelated.id).await?.is_none());
    let different_key = ordered.clone().query(|query| {
        let mut query = query.filter(MediaLink::priority.eq(19));
        query.or_where_key(pinned.id);
        query
    });
    assert!(different_key.find(unrelated.id).await?.is_none());
    assert!(matches!(
        ordered.find_or_fail(unrelated.id).await,
        Err(DatabaseError::ModelNotFound("typed_link_labels"))
    ));
    assert!(matches!(
        ordered
            .clone()
            .query(|mut query| {
                query.where_key(unrelated.id);
                query
            })
            .first_or_fail()
            .await,
        Err(DatabaseError::ModelNotFound("typed_link_labels"))
    ));

    let page = ordered.paginate(2).await?;
    assert_eq!(page.total(), 3);
    assert_eq!(page.items()[0].join.priority, 19);
    assert_eq!(page.items()[1].join.priority, 12);
    let page = ordered.simple_paginate(2).await?;
    assert!(page.has_more_pages());
    assert_eq!(page.items()[0].id, pinned.id);

    let streamed: Vec<_> = ordered.cursor().try_collect().await?;
    assert_eq!(
        streamed.iter().map(|row| row.id).collect::<Vec<_>>(),
        rows.iter().map(|row| row.id).collect::<Vec<_>>()
    );
    let eager = ordered.query(|query| query.with(LinkedLabel::stories));
    assert!(eager.first_or_fail().await?.model.stories.is_loaded());
    assert!(matches!(
        eager.cursor().try_next().await,
        Err(DatabaseError::InvalidQuery(_))
    ));

    let projected = clip
        .labels()
        .joined()
        .query(|query| query.select(["typed_link_labels.id", "typed_link_labels.name"]))
        .first_or_fail()
        .await?;
    assert!(projected.join.subject.morph().is::<LinkedClip>());
    assert_eq!(projected.join.priority, 5);
    let unbound = BelongsToMany::<LinkedStory, LinkedLabel>::new(
        "typed_media_links",
        "subject_id",
        "label_ref",
        "id",
        "id",
    )
    .query();
    let failure = unbound.get_query().connection("reporting").get_rows().await;
    assert!(matches!(failure, Err(DatabaseError::RelationQuery(_))));
    Ok(())
}

async fn exercise_factory_join_has(
    connection: &Connection,
    reporting: &Connection,
) -> DatabaseResult<()> {
    let generated = Factory::<NestedPivotArticle>::new(|| {
        BTreeMap::from([("title".into(), "Factory article with new tags".into())])
    })
    .has(
        NestedPivotArticle::tags,
        (
            Factory::<NestedPivotTag>::new(BTreeMap::new)
                .count(2)
                .sequence(|index| {
                    BTreeMap::from([("name".into(), format!("Factory tag {index}").into())])
                })
                .after_creating(|tag| async move {
                    let on = tag.get_connection()?;
                    let links = || on.table("nested_pivot_links");
                    let article = links()
                        .r#where("tag_id", "=", tag.id)
                        .value_untyped("article_id")
                        .await?;
                    assert!(!matches!(article, Value::Null));
                    let siblings = links().r#where("article_id", "=", article).count().await?;
                    assert_eq!(siblings, if tag.name.ends_with('0') { 1 } else { 2 });
                    Ok(())
                }),
            Values::new().set(
                "featured",
                openrust::database::query::Expression::new("1 = 1"),
            ),
        ),
    )
    .create()
    .await?;
    assert_eq!(generated.tags[0].name, "Factory tag 0");
    assert_eq!(generated.tags[1].name, "Factory tag 1");
    assert_eq!(
        connection
            .table("nested_pivot_links")
            .r#where("article_id", "=", generated.id)
            .r#where("featured", "=", true)
            .count_column("*")
            .await?,
        2
    );

    let existing = [&*generated.tags[1], &*generated.tags[0]];
    let batch = Factory::<NestedPivotArticle>::new(BTreeMap::new)
        .count(2)
        .sequence(|index| {
            BTreeMap::from([("title".into(), format!("Factory article {index}").into())])
        })
        .has(
            NestedPivotArticle::tags,
            (existing, |index| Values::new().set("featured", index == 0)),
        )
        .create()
        .await?;
    assert_eq!(batch.len(), 2);
    for article in batch.iter() {
        assert_eq!(
            article.tags.iter().map(|tag| tag.id).collect::<Vec<_>>(),
            existing.map(|tag| tag.id)
        );
        let featured = connection
            .table("nested_pivot_links")
            .r#where("article_id", "=", article.id)
            .r#where("featured", "=", true)
            .value_untyped("tag_id")
            .await?;
        assert_eq!(featured, Value::from(existing[0].id));
    }

    let mut typed = create!(NestedPivotArticle {
        title: "Factory typed weights"
    })
    .has(
        NestedPivotArticle::weighted_tags,
        (existing[0], joined!(NestedPivotLink { weight: 16 })),
    )
    .await?;
    assert!(!typed.weighted_tags.is_loaded());
    typed.load(NestedPivotArticle::weighted_tags).await?;
    assert_eq!(typed.weighted_tags[0].join.weight, 16);
    assert_eq!(typed.weighted_tags[0].join.tag_id, existing[0].id);
    assert_eq!(
        typed.weighted_tags().joined().get().await?[0].join.weight,
        16
    );

    let mut default = create!(NestedPivotArticle {
        title: "Factory default weight"
    })
    .has(
        NestedPivotArticle::weighted_tags,
        Factory::<NestedPivotTag>::new(|| {
            BTreeMap::from([("name".into(), "Factory weighted tag".into())])
        }),
    )
    .await?;
    default.load(NestedPivotArticle::weighted_tags).await?;
    assert_eq!(default.weighted_tags[0].join.weight, 7);

    let foreign =
        create!(NestedPivotTag::query_on(reporting) { name: "Foreign factory tag" }).await?;
    let denied = create!(NestedPivotArticle {
        title: "Foreign factory article"
    })
    .has(NestedPivotArticle::tags, &foreign)
    .await;
    assert!(matches!(
        denied,
        Err(DatabaseError::InvalidQuery(
            "mixed relationship connections"
        ))
    ));
    assert!(
        NestedPivotArticle::query()
            .filter(NestedPivotArticle::title.eq("Foreign factory article"))
            .first()
            .await?
            .is_none()
    );

    let invalid = create!(NestedPivotArticle {
        title: "Factory duplicate weight"
    })
    .has(
        NestedPivotArticle::weighted_tags,
        Factory::<NestedPivotTag>::new(BTreeMap::new)
            .count(2)
            .sequence(|index| {
                BTreeMap::from([(
                    "name".into(),
                    format!("Rolled back pivot tag {index}").into(),
                )])
            }),
    )
    .await;
    assert!(
        matches!(&invalid, Err(error) if error.is_unique_violation()),
        "{:?}",
        invalid.as_ref().err()
    );
    assert!(
        NestedPivotArticle::query()
            .filter(NestedPivotArticle::title.eq("Factory duplicate weight"))
            .first()
            .await?
            .is_none()
    );
    for name in ["Rolled back pivot tag 0", "Rolled back pivot tag 1"] {
        assert!(
            NestedPivotTag::query()
                .filter(NestedPivotTag::name.eq(name))
                .first()
                .await?
                .is_none()
        );
    }

    let links = || connection.table("nested_pivot_links");
    let before = links().count().await?;
    let failed = create!(NestedPivotArticle {
        title: "异步工厂中间表回滚"
    })
    .has(
        NestedPivotArticle::tags,
        Factory::<NestedPivotTag>::new(BTreeMap::new)
            .count(2)
            .sequence(|index| {
                BTreeMap::from([("name".into(), format!("异步回滚标签{index}").into())])
            })
            .after_creating(|tag| async move {
                if tag.name.ends_with('1') {
                    return Err(DatabaseError::InvalidQuery("中间表工厂异步回调失败"));
                }
                Ok(())
            }),
    )
    .await;
    assert!(matches!(
        failed,
        Err(DatabaseError::InvalidQuery("中间表工厂异步回调失败"))
    ));
    assert_eq!(links().count().await?, before);
    assert!(
        NestedPivotArticle::first_where(NestedPivotArticle::title.eq("异步工厂中间表回滚"))
            .await?
            .is_none()
    );
    for name in ["异步回滚标签0", "异步回滚标签1"] {
        assert!(
            NestedPivotTag::first_where(NestedPivotTag::name.eq(name))
                .await?
                .is_none()
        );
    }
    Box::pin(exercise_typed_factory_join_has(connection)).await?;
    Ok(())
}

async fn exercise_typed_factory_join_has(connection: &Connection) -> DatabaseResult<()> {
    let links = || connection.table("nested_pivot_links");
    let tags = NestedPivotTag::factory()
        .count(2)
        .sequence(|row, _, index| row.name(format!("具名制品标签{index}")))
        .after_creating(|tag| async move {
            let connection = tag.get_connection()?;
            let article = connection
                .table("nested_pivot_links")
                .r#where("tag_id", "=", tag.id)
                .value_untyped("article_id")
                .await?;
            assert_ne!(article, Value::Null);
            let siblings = connection
                .table("nested_pivot_links")
                .r#where("article_id", "=", article)
                .count()
                .await?;
            assert_eq!(siblings, if tag.name.ends_with('0') { 1 } else { 2 });
            Ok(())
        });
    let article = NestedPivotArticle::factory()
        .has(
            NestedPivotArticle::tags,
            (tags, |index| Values::new().set("featured", index == 1)),
        )
        .create()
        .await?;
    assert_eq!(article.tags[0].name, "具名制品标签0");
    assert_eq!(article.tags[1].name, "具名制品标签1");
    assert_eq!(
        links()
            .r#where("article_id", "=", article.id)
            .r#where("featured", "=", true)
            .value_untyped("tag_id")
            .await?,
        Value::from(article.tags[1].id)
    );

    let evaluated = Arc::new(AtomicUsize::new(0));
    let building = Arc::clone(&evaluated);
    let pending = create!(NestedPivotArticle {
        title: "具名工厂权重"
    })
    .has(
        NestedPivotArticle::weighted_tags,
        (
            NestedPivotTag::factory().state(move |row, _| {
                building.fetch_add(1, Ordering::Relaxed);
                row.name("具名加权标签")
            }),
            joined!(NestedPivotLink { weight: 24 }),
        ),
    );
    assert_eq!(evaluated.load(Ordering::Relaxed), 1);
    let mut weighted = pending.await?;
    assert!(!weighted.weighted_tags.is_loaded());
    weighted.load(NestedPivotArticle::weighted_tags).await?;
    assert_eq!(weighted.weighted_tags[0].join.weight, 24);

    let links_before = links().count().await?;
    let failed = NestedPivotArticle::factory()
        .state(|row, _| row.title("回滚具名中间表"))
        .has(
            NestedPivotArticle::tags,
            NestedPivotTag::factory()
                .count(2)
                .sequence(|row, _, index| row.name(format!("回滚具名标签{index}")))
                .after_creating(|tag| async move {
                    if tag.name.ends_with('1') {
                        return Err(DatabaseError::InvalidQuery("拒绝第二条具名中间表记录"));
                    }
                    Ok(())
                }),
        )
        .create()
        .await;
    assert!(matches!(
        failed,
        Err(DatabaseError::InvalidQuery("拒绝第二条具名中间表记录"))
    ));
    assert_eq!(links().count().await?, links_before);
    assert!(
        NestedPivotArticle::first_where(NestedPivotArticle::title.eq("回滚具名中间表"))
            .await?
            .is_none()
    );
    for name in ["回滚具名标签0", "回滚具名标签1"] {
        assert!(
            NestedPivotTag::first_where(NestedPivotTag::name.eq(name))
                .await?
                .is_none()
        );
    }
    Ok(())
}

async fn exercise_declared_relation_creates(
    connection: &Connection,
    author: &DeclaredAuthor,
) -> DatabaseResult<()> {
    let alternate = DeclaredAuthor::query().find_or_fail(1).await?;
    let constrained = author
        .posts()
        .with_attributes([("score".into(), 7_i64.into())].into(), true);
    let explicit_fk = create!((constrained) {
        id: 9401,
        author_id: 999,
        ..
    })
    .await?;
    assert_eq!(
        (explicit_fk.author_id, explicit_fk.score),
        (author.id, Some(7))
    );
    assert_eq!(
        explicit_fk.get_connection_name(),
        Some(connection.get_name())
    );

    let batch = create!([
        author.posts() { id: 9402, score: None },
        alternate.favorite() { id: 9403, score: 5 },
    ])
    .await?;
    assert_eq!(
        (batch[0].id, batch[0].author_id, batch[0].score),
        (9402, author.id, None)
    );
    assert_eq!(
        (batch[1].id, batch[1].author_id, batch[1].score),
        (9403, alternate.id, Some(5))
    );

    let query = DeclaredPost::query()
        .filter(DeclaredPost::id.eq(99))
        .with_attributes(
            [
                ("author_id".into(), alternate.id.into()),
                ("score".into(), 3_i64.into()),
            ]
            .into(),
            true,
        );
    let via_query = create!(query.clone_query()? { id: 9404, .. }).await?;
    assert_eq!(
        (via_query.author_id, via_query.score),
        (alternate.id, Some(3))
    );
    #[derive(Fill)]
    #[fills(DeclaredPost)]
    struct SubmittedPost {
        id: i64,
    }
    let input = SubmittedPost { id: 9405 };
    let from_fill = query.create_many([&input]).await?;
    assert_eq!(
        (from_fill[0].id, from_fill[0].author_id, from_fill[0].score),
        (9405, alternate.id, Some(3))
    );
    let bound = query
        .create_many([create!(author.posts() { id: 9406, score: 12 })])
        .await?;
    assert_eq!((bound[0].author_id, bound[0].score), (author.id, Some(12)));

    assert!(
        create!([
            author.posts() { id: 9410 },
            alternate.posts() { id: 9401 },
        ])
        .await
        .is_err()
    );
    assert!(DeclaredPost::query().find(9410).await?.is_none());

    let reporting = Db::connection(Some("reporting"))?;
    let reporting_author = DeclaredAuthor::query_on(&reporting).find_or_fail(2).await?;
    let named_post = create!(reporting_author.posts() { id: 9414, score: 9 }).await?;
    assert_eq!(named_post.get_connection_name(), Some("reporting"));
    assert!(
        DeclaredPost::query_on(&reporting)
            .find(9414)
            .await?
            .is_some()
    );
    assert!(DeclaredPost::query().find(9414).await?.is_none());
    reporting
        .table("eager_posts")
        .r#where("id", "=", 9414_i64)
        .delete()
        .await?;
    assert!(matches!(
        create!([
            author.posts() { id: 9411 },
            DeclaredPost::query_on(&reporting) { id: 9412, author_id: 2 },
        ])
        .await,
        Err(DatabaseError::InvalidQuery("model transaction connection"))
    ));
    assert!(DeclaredPost::query().find(9411).await?.is_none());
    assert!(
        DeclaredPost::query_on(&reporting)
            .find(9412)
            .await?
            .is_none()
    );

    let missing_key = DeclaredAuthor::from_state(ModelState::default());
    connection.flush_query_log();
    assert!(create!(missing_key.posts() { id: 9413 }).await.is_err());
    assert!(connection.get_query_log().is_empty());
    connection
        .table("eager_posts")
        .r#where("id", ">=", 9401_i64)
        .delete()
        .await?;
    Ok(())
}

async fn exercise_declared_relation_writes(
    connection: &Connection,
    author: &DeclaredAuthor,
) -> DatabaseResult<()> {
    let before = DeclaredPost::query()
        .order_by(DeclaredPost::id)
        .get_collection()
        .await?;
    assert_eq!(update!(author.posts() { score: 22 }).await?, 3);
    assert_eq!(update!(author.favorite() { score: 23 }).await?, 1);
    assert_eq!(
        DeclaredPost::query()
            .filter(DeclaredPost::score.eq(23))
            .into_builder()
            .count_column("*")
            .await?,
        1
    );
    assert_eq!(DeclaredPost::query().find_or_fail(20).await?.score, None);

    let pivot = || {
        connection
            .table("eager_author_posts")
            .order_by_column("post_id", "asc")
    };
    let pivot_before = pivot().get_rows().await?;
    assert_eq!(update!(author.linked_posts() { score: 24 }).await?, 2);
    assert_eq!(
        DeclaredPost::query().find_or_fail(11).await?.score,
        Some(24)
    );
    assert_eq!(
        DeclaredPost::query().find_or_fail(20).await?.score,
        Some(24)
    );
    assert_eq!(DeclaredPost::query().find_or_fail(21).await?.score, None);
    assert_eq!(pivot().get_rows().await?, pivot_before);

    assert_eq!(update!(author.mentor() { mentor_id: 3 }).await?, 1);
    let mentor = DeclaredAuthor::query().find_or_fail(1).await?;
    assert_eq!(mentor.mentor_id, Some(3));
    assert_eq!(update!(author.mentor() { mentor_id: None }).await?, 1);
    let mentor = DeclaredAuthor::query().find_or_fail(1).await?;
    connection.flush_query_log();
    assert_eq!(update!(mentor.mentor() { mentor_id: 2 }).await?, 0);
    assert!(connection.get_query_log().is_empty());

    for post in before.iter() {
        update!(DeclaredPost::query().filter(DeclaredPost::id.eq(post.id)) { score: post.score })
            .await?;
    }
    Ok(())
}

async fn exercise_bound_owner() -> DatabaseResult<()> {
    let owner = create!(DeclaredAuthor { id: 9091 }).await?;
    let other = create!(DeclaredAuthor { id: 9092 }).await?;
    let entry = create!(DeclaredPost {
        id: 9091,
        author_id: owner.id
    })
    .await?;
    assert_eq!(entry.author().sole().await?.id, owner.id);
    let from_bound_connection =
        Db::using_connection("reporting", async { entry.author().sole().await }).await?;
    assert_eq!(from_bound_connection.id, owner.id);
    assert_eq!(entry.author().count().await?, 1);
    assert_eq!(
        entry.author().value(DeclaredAuthor::mentor_id).await?,
        Some(None)
    );
    assert_eq!(
        entry
            .author()
            .order_by(DeclaredAuthor::id)
            .first()
            .await?
            .unwrap()
            .id,
        owner.id
    );

    let mut scoped = entry.author().filter(DeclaredAuthor::id.eq(owner.id));
    scoped.or_where_key(other.id);
    assert_eq!(
        update!(scoped.order_by(DeclaredAuthor::id).limit(1) { mentor_id: 2 }).await?,
        1
    );
    assert_eq!(
        entry.author().value(DeclaredAuthor::mentor_id).await?,
        Some(Some(2))
    );
    assert_eq!(
        DeclaredAuthor::query()
            .find_or_fail(other.id)
            .await?
            .mentor_id,
        None
    );

    assert!(matches!(
        other.mentor().sole().await,
        Err(DatabaseError::ModelNotFound("eager_authors"))
    ));
    let mut missing = other.mentor().filter(DeclaredAuthor::id.eq(owner.id));
    missing.or_where_key(other.id);
    assert_eq!(missing.count().await?, 0);
    assert_eq!(missing.value(DeclaredAuthor::id).await?, None);
    assert_eq!(update!(missing { mentor_id: 2 }).await?, 0);
    assert!(matches!(
        BelongsTo::<DeclaredPost, DeclaredAuthor>::new("author_id", "id")
            .sole()
            .await,
        Err(DatabaseError::RelationQuery(_))
    ));

    let alias_left = create!(DeclaredAuthor {
        id: 9093,
        mentor_id: owner.id
    })
    .await?;
    let alias_right = create!(DeclaredAuthor {
        id: 9094,
        mentor_id: owner.id
    })
    .await?;
    let nonunique = || {
        BelongsTo::<DeclaredPost, DeclaredAuthor>::new("author_id", "mentor_id")
            .__bind_model(&entry)
    };
    assert!(matches!(
        nonunique().sole().await,
        Err(DatabaseError::MultipleModelsFound { count: 2, .. })
    ));
    assert_eq!(
        nonunique()
            .filter(DeclaredAuthor::id.eq(alias_left.id))
            .sole()
            .await?
            .id,
        alias_left.id
    );

    let created = entry.author().create().id(9095).await?;
    assert_eq!(created.id, 9095);
    let created_by_macro = create!(entry.author() { id: 9096 }).await?;
    let batch = entry
        .author()
        .create_many([DeclaredAuthor::create().id(9097)])
        .await?;
    assert_eq!(batch[0].id, 9097);
    assert_eq!(entry.author().sole().await?.id, owner.id);
    assert_eq!(
        entry
            .author()
            .query()
            .order_by(DeclaredAuthor::id)
            .limit(1)
            .delete()
            .await?,
        1
    );
    assert!(entry.author().first().await?.is_none());
    assert!(DeclaredAuthor::query().find(other.id).await?.is_some());
    assert_eq!(
        DeclaredPost::query()
            .filter(DeclaredPost::id.eq(entry.id))
            .delete()
            .await?,
        1
    );
    for id in [
        other.id,
        alias_left.id,
        alias_right.id,
        created.id,
        created_by_macro.id,
        batch[0].id,
    ] {
        assert_eq!(
            DeclaredAuthor::query()
                .filter(DeclaredAuthor::id.eq(id))
                .delete()
                .await?,
            1
        );
    }
    Ok(())
}

async fn exercise_chained_children(
    connection: &Connection,
    author: &DeclaredAuthor,
) -> DatabaseResult<()> {
    let other_id = if author.id == 1 { 2 } else { 1 };
    let other_author = DeclaredAuthor::query().find_or_fail(other_id).await?;
    let other = create!(other_author.posts() { id: 9083, score: 9081 }).await?;
    let original_count = author.posts().count().await?;

    let selected = author.posts().filter(DeclaredPost::score.eq(9081_i64));
    let created = selected
        .create()
        .id(9081)
        .author_id(other_author.id)
        .score(Some(9081))
        .await?;
    assert_eq!(created.author_id, author.id);
    let batch = selected
        .create_many([DeclaredPost::create()
            .id(9082)
            .author(&other_author)
            .score(Some(9081))])
        .await?;
    assert_eq!(batch[0].author_id, author.id);
    assert_eq!(author.posts().count().await?, original_count + 2);
    assert_eq!(selected.count().await?, 2);
    assert_eq!(
        author
            .posts()
            .filter(DeclaredPost::score.eq(9081_i64))
            .count_column("score")
            .await?,
        2
    );
    assert_eq!(
        author
            .favorite()
            .order_by(DeclaredPost::id.desc())
            .first()
            .await?
            .unwrap()
            .id,
        batch[0].id
    );
    assert_eq!(
        author
            .favorite()
            .filter(DeclaredPost::id.eq(other.id))
            .value(DeclaredPost::score)
            .await?,
        None
    );
    assert_eq!(
        author
            .favorite()
            .filter(DeclaredPost::id.eq(created.id))
            .value(DeclaredPost::score)
            .await?,
        Some(Some(9081))
    );
    assert!(author.favorite().value(DeclaredPost::id).await?.is_some());
    assert!(matches!(
        author.favorite().sole().await,
        Err(DatabaseError::MultipleModelsFound { .. })
    ));
    let page = author
        .posts()
        .filter(DeclaredPost::score.eq(9081_i64))
        .order_by(DeclaredPost::id)
        .limit(1)
        .offset(1);
    assert_eq!(page.count().await?, 1);
    assert_eq!(page.offset(2).count().await?, 0);
    let grouped = author
        .posts()
        .filter(DeclaredPost::score.eq(9081_i64))
        .group_by(["score"])
        .distinct();
    assert_eq!(grouped.count().await?, 1);
    let empty_score =
        create!(author.favorite().filter(DeclaredPost::id.eq(other.id)) { id: 9085 }).await?;
    assert_eq!(empty_score.author_id, author.id);
    let exactly_empty = author
        .favorite()
        .filter(DeclaredPost::id.eq(empty_score.id));
    assert_eq!(exactly_empty.value(DeclaredPost::score).await?, Some(None));
    assert_eq!(exactly_empty.value_column("score").await?, Value::Null);
    assert_eq!(update!(exactly_empty { score: 9086 }).await?, 1);
    assert_eq!(
        author
            .favorite()
            .filter(DeclaredPost::id.eq(empty_score.id))
            .delete()
            .await?,
        1
    );
    let failure = selected
        .create_many([
            DeclaredPost::create().id(9084).score(Some(9081)),
            DeclaredPost::create().id(other.id).score(Some(9081)),
        ])
        .await;
    assert!(failure.is_err());
    assert!(DeclaredPost::query().find(9084).await?.is_none());

    let ineligible = author.favorite().create().id(9086).score(9083).await?;
    let unscored = author
        .favorite()
        .create()
        .id(9087)
        .score(None::<i64>)
        .await?;
    assert_eq!(author.latest_scored_post().sole().await?.id, batch[0].id);
    assert_eq!(author.earliest_scored_post().sole().await?.id, created.id);
    assert_eq!(author.highest_scored_post().sole().await?.id, ineligible.id);
    assert!(matches!(
        author
            .latest_scored_post()
            .filter(DeclaredPost::id.eq(created.id))
            .sole()
            .await,
        Err(DatabaseError::ModelNotFound(_))
    ));
    let ranked = DeclaredAuthor::query()
        .with((
            DeclaredAuthor::latest_scored_post,
            DeclaredAuthor::earliest_scored_post,
        ))
        .find_or_fail(author.id)
        .await?;
    assert_eq!(ranked.latest_scored_post.as_ref().unwrap().id, batch[0].id);
    assert_eq!(ranked.earliest_scored_post.as_ref().unwrap().id, created.id);
    let inserted = author
        .latest_scored_post()
        .create()
        .id(9088)
        .score(1)
        .await?;
    assert_eq!(
        (inserted.author_id, inserted.score),
        (author.id, Some(9081))
    );
    author
        .posts()
        .filter(
            DeclaredPost::id.eq(ineligible.id)
                | DeclaredPost::id.eq(unscored.id)
                | DeclaredPost::id.eq(inserted.id),
        )
        .delete()
        .await?;

    let mut selected = selected;
    selected.or_where_key(other.id);
    assert_eq!(update!(selected { score: 9082 }).await?, 2);
    let sorted = author
        .posts()
        .order_by(DeclaredPost::id.desc())
        .filter(DeclaredPost::score.eq(9082_i64))
        .get_collection()
        .await?;
    assert_eq!(
        sorted.iter().map(|post| post.id).collect::<Vec<_>>(),
        [9082, 9081]
    );
    assert_eq!(
        DeclaredPost::query().find_or_fail(other.id).await?.score,
        Some(9081)
    );

    let unbound = || HasMany::<DeclaredAuthor, DeclaredPost>::new("id", "author_id").query();
    assert!(matches!(
        unbound().get_collection().await,
        Err(DatabaseError::RelationQuery(_))
    ));
    assert!(matches!(
        unbound().create().id(9085).author_id(other_author.id).await,
        Err(DatabaseError::RelationQuery(_))
    ));
    assert!(DeclaredPost::query().find(9085).await?.is_none());

    assert_eq!(
        author
            .posts()
            .filter(DeclaredPost::score.eq(9082_i64) | DeclaredPost::id.eq(other.id))
            .delete()
            .await?,
        2
    );
    assert!(DeclaredPost::query().find(other.id).await?.is_some());
    connection
        .table("eager_posts")
        .r#where("id", "=", other.id)
        .delete()
        .await?;
    Ok(())
}

async fn exercise_join_rows(connection: &Connection) -> DatabaseResult<()> {
    assert_eq!(DefaultJoinRow::TABLE, "default_join_row");
    let loaded = authors_with_memberships().await?;
    let memberships = loaded[0]
        .get_relation::<JoinedCollection<Post, AuthorPost>>("memberships")
        .unwrap();
    assert_eq!(memberships.len(), 1);
    assert_eq!(memberships[0].model.get_key(), Some(&21_i64.into()));
    assert_eq!(memberships[0].join.level, "owner");
    assert_eq!(memberships[0].join.note, None);
    assert_eq!(memberships[0].join.weight, 3);
    assert_eq!(aggregate_count(&loaded[0], "memberships_count"), 2);

    let row = openrust::database::query!(connection, "SELECT post_id AS orm_join_post_id, access_level AS orm_join_access_level, note AS orm_join_note, weight AS orm_join_weight, created_at AS orm_join_created_at, updated_at AS orm_join_updated_at FROM case_eager_author_posts WHERE author_id = 1 AND post_id = 21")
        .select_one().await?.unwrap();
    assert_eq!(AuthorPost::__from_row(&row)?.level, "owner");

    let author = Author::query_on(connection).find_or_fail(3).await?;
    let memberships = author.memberships();
    assert!(
        matches!(memberships.attach(&author, &[10_i64.into()], AuthorPost::values()).await,
        Err(DatabaseError::MissingAttribute { attribute, .. }) if attribute == "access_level")
    );
    let selected_time: openrust::time::Timestamp = "2026-04-03T08:00:00Z".parse().unwrap();
    let base = AuthorPost::values().level("member").note("first");
    memberships
        .attach(
            &author,
            &[10_i64.into()],
            joined!(AuthorPost {
                updated_at: selected_time,
                ..base
            }),
        )
        .await?;
    let rows = memberships.get(&author).await?;
    assert_eq!(rows[0].join.post_id, 10);
    assert_eq!(rows[0].join.updated_at, selected_time);
    assert_eq!(rows[0].join.note.as_deref(), Some("first"));
    assert_eq!(rows[0].join.weight, 3);
    assert_ne!(rows[0].join.created_at, selected_time);

    assert!(
        matches!(memberships.sync(&author, [(11_i64.into(), AuthorPost::values())], true).await,
        Err(DatabaseError::MissingAttribute { attribute, .. }) if attribute == "access_level")
    );
    assert_eq!(memberships.get(&author).await?[0].join.post_id, 10);
    let updated = "2026-04-03T09:00:00Z"
        .parse::<openrust::time::Timestamp>()
        .unwrap();
    memberships
        .update_join_row(
            &author,
            &10_i64.into(),
            joined!(AuthorPost {
                level: "owner",
                note: None::<String>,
                updated_at: updated
            }),
        )
        .await?;
    let rows = memberships.get(&author).await?;
    assert_eq!(rows[0].join.level, "owner");
    assert_eq!(rows[0].join.note, None);
    assert_eq!(rows[0].join.updated_at, updated);
    let toggled = memberships
        .toggle(
            &author,
            [(11_i64.into(), joined!(AuthorPost { level: "member" }))],
        )
        .await?;
    assert_eq!(toggled.attached, vec![11_i64.into()]);
    let toggled = memberships
        .toggle(&author, [(11_i64.into(), AuthorPost::values())])
        .await?;
    assert_eq!(toggled.detached, vec![11_i64.into()]);
    memberships
        .attach(
            &author,
            &[10_i64.into()],
            joined!(AuthorPost { level: "reader" }),
        )
        .await?;
    let rows = memberships.get(&author).await?;
    let mut levels = rows
        .iter()
        .map(|row| row.join.level.as_str())
        .collect::<Vec<_>>();
    levels.sort_unstable();
    assert_eq!(levels, ["owner", "reader"]);
    assert_eq!(memberships.detach(&author, None).await?, 2);

    let morph = |kind| {
        MorphToMany::<Author, Post>::new(
            "eager_author_posts",
            "author_id",
            "post_id",
            "id",
            "id",
            "owner_type",
            kind,
        )
        .with_join_row::<AuthorPost>()
    };
    let authored = morph("author")?;
    let imported = morph("import")?;
    authored
        .attach(
            &author,
            &[10_i64.into()],
            joined!(AuthorPost { level: "owner" }),
        )
        .await?;
    imported
        .attach(
            &author,
            &[11_i64.into()],
            joined!(AuthorPost { level: "reader" }),
        )
        .await?;
    assert_eq!(authored.get(&author).await?[0].join.post_id, 10);
    assert_eq!(authored.detach(&author, None).await?, 1);
    assert_eq!(imported.get(&author).await?[0].join.post_id, 11);
    assert_eq!(imported.detach(&author, None).await?, 1);
    Ok(())
}

async fn exercise_column_aggregate_loads(connection: &Connection) -> DatabaseResult<()> {
    connection.flush_query_log();
    let inline = Author::query_on(connection)
        .select(["id"])
        .with_exists(Author::posts)
        .with_min(Author::posts, Post::SCORE)
        .with_max(Author::posts, Post::PUBLISHED)
        .order_by("id")
        .get_collection()
        .await?;
    let queries = connection.get_query_log();
    assert_eq!(
        queries.len(),
        1,
        "{:?}",
        queries.iter().map(|entry| &entry.query).collect::<Vec<_>>()
    );
    let sql = &queries[0].query;
    for fragment in [
        "exists",
        "posts_exists",
        "posts_min_score",
        "posts_max_published",
    ] {
        assert!(sql.contains(fragment), "{sql}");
    }
    assert!(!sql.contains("group by"), "{sql}");
    if matches!(connection.get_driver_name(), "mysql" | "mariadb") {
        assert_eq!(sql.matches("limit 1").count(), 2, "{sql}");
    }
    assert_eq!(
        inline[1].get_attribute("posts_exists"),
        Some(&Value::Bool(true))
    );
    assert_eq!(
        inline[1].get_attribute("posts_min_score"),
        Some(&Value::Integer(3))
    );
    assert_eq!(
        inline[2].get_attribute("posts_max_published"),
        Some(&Value::Null)
    );

    let authors = authors_with_column_aggregates().await?;
    for index in [0, 2] {
        assert_eq!(
            authors[index].get_attribute("posts_sum_score"),
            Some(&Value::Integer(0))
        );
        assert_eq!(
            authors[index].get_attribute("posts_avg_score"),
            Some(&Value::Null)
        );
        assert_eq!(
            authors[index].get_attribute("posts_min_score"),
            Some(&Value::Null)
        );
    }
    let author = &authors[1];
    assert_eq!(
        author.get_attribute("posts_sum_score"),
        Some(&Value::Integer(7))
    );
    assert_eq!(
        author.get_attribute("posts_avg_score"),
        Some(&Value::Real(3.5))
    );
    assert_eq!(
        author.get_attribute("posts_min_score"),
        Some(&Value::Integer(3))
    );
    assert_eq!(
        author.get_attribute("posts_max_published"),
        Some(&Value::Text("2026-01-10".into()))
    );
    assert_eq!(
        author.get_attribute("visible_posts_sum_id"),
        Some(&Value::Integer(21))
    );
    assert_eq!(
        author.get_attribute("linked_posts_max_post_id"),
        Some(&Value::Integer(20))
    );
    assert_eq!(aggregate_count(author, "posts_count"), 3);
    let Some(Value::Text(amount)) = author.get_attribute("posts_sum_amount") else {
        panic!("带精度的总和应以文本表示");
    };
    assert_eq!(amount.parse::<Decimal>().unwrap(), "1.75".parse().unwrap());
    assert!(!author.relation_loaded("posts"));
    assert!(author.get_dirty()?.is_empty());

    let mut author = Author::query_on(connection).find_or_fail(2).await?;
    author.load_max(Author::visible_posts, Post::ID).await?;
    assert_eq!(
        author.get_attribute("visible_posts_max_id"),
        Some(&Value::Integer(11))
    );
    let missing = Column::<Post, i64>::new("missing_field");
    assert!(author.load_sum(Author::posts, missing).await.is_err());
    assert!(author.get_attribute("posts_sum_missing_field").is_none());
    let wrong_type = Column::<Post, i64>::new("amount");
    assert!(author.load_sum(Author::posts, wrong_type).await.is_err());
    assert!(author.get_attribute("posts_sum_amount").is_none());

    let reporting = Db::connection(Some("reporting"))?;
    author
        .load_sum(
            Author::posts.query(|_| Post::query_on(&reporting)),
            Post::ID,
        )
        .await?;
    assert_eq!(
        author.get_attribute("posts_sum_id"),
        Some(&Value::Integer(210))
    );
    let mut collection = Author::query_on(connection)
        .order_by("id")
        .get_collection()
        .await?;
    collection.load_avg(Author::posts, Post::SCORE).await?;
    assert_eq!(
        collection[1].get_attribute("posts_avg_score"),
        Some(&Value::Real(3.5))
    );
    let mut selected = collection.into_iter().collect::<Vec<_>>();
    connection.flush_query_log();
    selected[..2].load_min(Author::posts, Post::ID).await?;
    let queries: Vec<_> = connection
        .get_query_log()
        .into_iter()
        .map(|entry| entry.query)
        .collect();
    assert_eq!(queries.len(), 1, "{queries:?}");
    assert!(queries[0].contains("orm_relation_parent"), "{queries:?}");
    assert!(!queries[0].contains("group by"), "{queries:?}");
    assert_eq!(
        selected[1].get_attribute("posts_min_id"),
        Some(&Value::Integer(10))
    );
    assert!(selected[2].get_attribute("posts_min_id").is_none());

    let mut transaction = connection.begin_transaction().await?;
    transaction
        .table("eager_posts")
        .insert(&[BTreeMap::from([
            ("id".into(), 9100_i64.into()),
            ("author_id".into(), 2_i64.into()),
            ("score".into(), 9_i64.into()),
        ])])
        .await?;
    let mut query = Author::query_on(connection).with_sum(Author::posts, Post::SCORE);
    query.where_key(2);
    let inside = query.get_in_transaction(&mut transaction).await?;
    assert_eq!(
        inside[0].get_attribute("posts_sum_score"),
        Some(&Value::Integer(16))
    );
    transaction.roll_back(None).await?;
    Ok(())
}

fn aggregate_count<M: Model>(model: &M, name: &str) -> u64 {
    match model.get_attribute(name) {
        Some(Value::Integer(count)) => u64::try_from(*count).unwrap(),
        Some(Value::Unsigned(count)) => *count,
        value => panic!("expected {name} to contain a count, got {value:?}"),
    }
}

async fn exercise_aggregate_loads(connection: &Connection) -> DatabaseResult<()> {
    connection.flush_query_log();
    let authors = authors_with_aggregates().await?;
    let queries = connection.get_query_log();
    assert_eq!(queries.len(), 5);
    assert!(queries[0].query.contains("posts_exists"));
    assert!(
        queries
            .iter()
            .skip(1)
            .all(|entry| entry.query.contains("group by") && !entry.query.contains("eager_tags"))
    );
    for (index, (posts, mentor, visible)) in
        [(2, 0, 2), (3, 1, 1), (0, 0, 0)].into_iter().enumerate()
    {
        let author = &authors[index];
        assert_eq!(aggregate_count(author, "posts_count"), posts);
        assert_eq!(aggregate_count(author, "mentor_count"), mentor);
        assert_eq!(aggregate_count(author, "visible_posts_count"), visible);
        assert_eq!(
            author.get_attribute("posts_exists"),
            Some(&Value::Bool(posts != 0))
        );
        assert_eq!(
            author.get_attribute("mentor_exists"),
            Some(&Value::Bool(mentor != 0))
        );
        assert!(!author.relation_loaded("posts") && !author.relation_loaded("mentor"));
        assert!(author.get_dirty()?.is_empty());
    }

    connection.flush_query_log();
    let joined = Author::query_on(connection)
        .with_exists((Author::post_comments, Author::linked_posts))
        .order_by("id")
        .get_collection()
        .await?;
    let queries: Vec<_> = connection
        .get_query_log()
        .into_iter()
        .map(|entry| entry.query)
        .collect();
    assert_eq!(queries.len(), 1, "{queries:?}");
    assert!(!queries[0].contains("group by"), "{queries:?}");
    for name in ["post_comments_exists", "linked_posts_exists"] {
        assert!(queries[0].contains(name), "{queries:?}");
        assert_eq!(joined[0].get_attribute(name), Some(&Value::Bool(true)));
        assert_eq!(joined[2].get_attribute(name), Some(&Value::Bool(false)));
    }

    let loaded = Author::query_on(connection)
        .with_count((Author::post_comments, Author::linked_posts))
        .with(Author::posts.query(|posts| posts.with_count(Post::comments)))
        .select(["id"])
        .find_or_fail(1)
        .await?;
    assert_eq!(aggregate_count(&loaded, "post_comments_count"), 2);
    assert_eq!(aggregate_count(&loaded, "linked_posts_count"), 2);
    assert!(
        posts(&loaded)
            .iter()
            .all(|post| aggregate_count(post.as_ref(), "comments_count") == 1
                && !post.relation_loaded("comments"))
    );

    let mut cached = Author::query_on(connection)
        .with(Author::posts.query(|posts| posts.order_by("id")))
        .find_or_fail(2)
        .await?;
    connection.flush_query_log();
    cached
        .load_missing(Author::posts.query(|posts| posts.with_count(Post::comments)))
        .await?;
    assert_eq!(connection.get_query_log().len(), 1);
    assert_eq!(
        aggregate_count(posts(&cached)[0].as_ref(), "comments_count"),
        2
    );
    assert!(!posts(&cached)[0].relation_loaded("comments"));

    connection.flush_query_log();
    cached.load_exists(Author::posts).await?;
    let queries: Vec<_> = connection
        .get_query_log()
        .into_iter()
        .map(|entry| entry.query)
        .collect();
    assert_eq!(queries.len(), 1, "{queries:?}");
    assert!(queries[0].contains("limit 1"), "{queries:?}");
    assert!(!queries[0].contains("group by"), "{queries:?}");
    assert_eq!(
        cached.get_attribute("posts_exists"),
        Some(&Value::Bool(true))
    );
    assert_eq!(posts(&cached).len(), 3);
    let mut collection = Author::query_on(connection)
        .order_by("id")
        .get_collection()
        .await?;
    collection
        .load_count((Author::posts, Author::mentor))
        .await?;
    collection.load_exists(Author::posts).await?;
    assert_eq!(aggregate_count(&collection[1], "posts_count"), 3);
    assert_eq!(aggregate_count(&collection[1], "mentor_count"), 1);
    assert_eq!(
        collection[2].get_attribute("posts_exists"),
        Some(&Value::Bool(false))
    );
    assert!(!collection[1].relation_loaded("posts"));

    let mut selected = Author::query_on(connection)
        .order_by("id")
        .get_collection()
        .await?
        .into_iter()
        .collect::<Vec<_>>();
    assert_eq!(
        selected.keys(),
        vec![1_i64.into(), 2_i64.into(), 3_i64.into()]
    );
    selected[1..].load_count(Author::posts).await?;
    selected.load_exists(Author::mentor).await?;
    assert!(selected[0].get_attribute("posts_count").is_none());
    assert_eq!(aggregate_count(&selected[1], "posts_count"), 3);
    assert_eq!(
        selected[1].get_attribute("mentor_exists"),
        Some(&Value::Bool(true))
    );
    selected[..1].load(Author::posts).await?;
    selected.load_missing(Author::posts).await?;
    assert!(
        selected
            .iter()
            .all(|author| author.relation_loaded("posts"))
    );

    let reporting = Db::connection(Some("reporting"))?;
    let loaded = Author::query_on(connection)
        .with_count(Author::posts.query(|_| Post::query_on(&reporting)))
        .find_or_fail(2)
        .await?;
    assert_eq!(aggregate_count(&loaded, "posts_count"), 2);
    assert!(
        Author::query_on(connection)
            .with_count(
                Author::posts
                    .query(|posts| { posts.filter(col("eager_posts.missing_field").eq(1)) })
            )
            .get_collection()
            .await
            .is_err()
    );

    let mut tx = connection.begin_transaction().await?;
    tx.table("eager_posts")
        .insert(&[BTreeMap::from([
            ("id".into(), 9100_i64.into()),
            ("author_id".into(), 2_i64.into()),
        ])])
        .await?;
    let mut query = Author::query_on(connection).with_count(Author::posts);
    query.where_key(2);
    let inside = query.get_in_transaction(&mut tx).await?;
    assert_eq!(aggregate_count(&inside[0], "posts_count"), 4);
    tx.roll_back(None).await?;
    Ok(())
}

async fn exercise_relation_count(connection: &Connection) -> DatabaseResult<()> {
    let authors = || Author::query_on(connection);
    assert_eq!(
        authors_by_post_count().await?.model_keys(),
        vec![2_i64.into(), 1_i64.into()]
    );
    assert_eq!(
        authors()
            .order_by(Author::posts.count())
            .model_keys()
            .await?,
        vec![3_i64.into(), 1_i64.into(), 2_i64.into()]
    );
    assert_eq!(
        authors()
            .filter(
                Author::posts.count().between(2, 3)
                    & (Author::posts.count().gt(Author::visible_posts.count())
                        | Author::posts.count().eq(2))
            )
            .order_by("id")
            .model_keys()
            .await?,
        vec![1_i64.into(), 2_i64.into()]
    );
    assert_eq!(
        authors()
            .filter(
                Author::posts.count().lt(2)
                    & Author::posts.count().ne(1)
                    & Author::posts.count().le(0)
            )
            .model_keys()
            .await?,
        vec![3_i64.into()]
    );
    assert_eq!(
        authors()
            .has_where(Author::posts, Post::comments.count().ge(2))
            .model_keys()
            .await?,
        vec![2_i64.into()]
    );
    assert_eq!(
        authors()
            .filter(
                Author::mentor
                    .count_where(col("eager_authors.id").eq(1))
                    .eq(1)
            )
            .from("eager_authors as outer_author")
            .model_keys()
            .await?,
        vec![2_i64.into()]
    );
    assert_eq!(
        authors()
            .filter(
                Author::linked_posts
                    .count_where(col("eager_author_posts.post_id").eq(10))
                    .eq(1)
            )
            .model_keys()
            .await?,
        vec![1_i64.into()]
    );

    let related = Author::posts.count_where(col("id").lt(90));
    let query = connection
        .table("eager_authors as counted_author")
        .select([
            col("id"),
            openrust::database::query::Column::from(related).alias("posts_count"),
        ])
        .filter(Author::posts.count_where(col("id").gt(9)).ge(1))
        .order_by(Author::posts.count_where(col("id").gt(20)).desc())
        .order_by(col("id").desc());
    assert_eq!(
        query.get_bindings()?,
        vec![90_i64.into(), 9_i64.into(), 1_i64.into(), 20_i64.into()]
    );
    let rows = query.get_rows().await?;
    assert_eq!(rows[0].get("id"), Some(&2_i64.into()));
    assert!(matches!(
        rows[0].get("posts_count"),
        Some(Value::Integer(2) | Value::Unsigned(2))
    ));
    let deferred = Author::query()?.filter(Author::posts.count_where(col("id").eq(200)).eq(1));
    assert_eq!(
        Db::using_connection("reporting", deferred.model_keys()).await?,
        vec![2_i64.into()]
    );
    assert!(
        authors()
            .filter(
                Author::posts
                    .count_where(col("eager_posts.missing_field").eq(1))
                    .ge(1)
            )
            .get_collection()
            .await
            .is_err()
    );
    Ok(())
}

async fn sources_with_post() -> DatabaseResult<Collection<Source>> {
    Source::query()?
        .filter(
            Source::target
                .of::<Post>()
                .exists_where(Post::comments.exists_where(col("id").eq(100))),
        )
        .get_collection()
        .await
}

async fn sources_with_relations() -> DatabaseResult<Collection<Source>> {
    Source::query()?
        .filter(col("id").le(3))
        .with(
            Source::target
                .morph_with(Post::comments)
                .morph_with(Author::posts),
        )
        .with(Source::target.query::<Post>(|posts| posts.filter(col("id").eq(10))))
        .with(Source::target)
        .order_by_column("id", "asc")
        .get_collection()
        .await
}

fn morph_target<N: Model>(source: &Source) -> Option<&N> {
    source
        .get_relation::<Option<MorphTarget>>("target")?
        .as_ref()?
        .downcast_ref::<N>()
}

async fn exercise_morph_eager(connection: &Connection) -> DatabaseResult<()> {
    connection.flush_query_log();
    let mixed = sources_with_relations().await?;
    assert_eq!(connection.get_query_log().len(), 5);
    assert!(
        morph_target::<Author>(&mixed[0])
            .unwrap()
            .relation_loaded("posts")
    );
    assert!(
        morph_target::<Post>(&mixed[1])
            .unwrap()
            .relation_loaded("comments")
    );
    assert!(
        !morph_target::<Post>(&mixed[1])
            .unwrap()
            .relation_loaded("tags")
    );
    assert!(
        mixed[2]
            .get_relation::<Option<MorphTarget>>("target")
            .unwrap()
            .is_none()
    );

    let ran = std::cell::Cell::new(false);
    let configured = Source::target
        .query::<Post>(|posts| posts.filter(col("id").eq(-1)).with(Post::tags))
        .morph_with(Post::comments)
        .query::<Post>(|posts| {
            ran.set(true);
            posts.filter(col("id").eq(10))
        })
        .morph_with(Author::posts);
    assert!(ran.get());
    let mut query = Source::query_on(connection).with((configured, Source::target));
    query.where_key([1, 2, 7]);
    let selected = query.order_by_column("id", "asc").get_collection().await?;
    for index in [0, 2] {
        assert!(
            morph_target::<Author>(&selected[index])
                .unwrap()
                .relation_loaded("posts")
        );
    }
    let loaded = morph_target::<Post>(&selected[1]).unwrap();
    assert!(loaded.relation_loaded("comments") && loaded.relation_loaded("tags"));

    let mut cached = Source::query_on(connection)
        .with(Source::target)
        .find_or_fail(2)
        .await?;
    connection.flush_query_log();
    cached
        .load_missing(
            Source::target
                .query::<Post>(|posts| posts.filter(col("id").eq(-1)).with(Post::comments)),
        )
        .await?;
    let current = morph_target::<Post>(&cached).unwrap();
    assert!(current.relation_loaded("comments"));
    let log = connection.get_query_log();
    assert_eq!(log.len(), 1);
    assert!(log[0].query.contains("eager_comments"));
    let address = std::ptr::from_ref(current).addr();
    connection.flush_query_log();
    cached
        .load_missing(Source::target.morph_with(Post::comments))
        .await?;
    assert!(connection.get_query_log().is_empty());
    assert_eq!(
        std::ptr::from_ref(morph_target::<Post>(&cached).unwrap()).addr(),
        address
    );
    assert!(
        cached
            .load_missing(Source::target.morph_with(
                Post::tags.query(|tags| { tags.filter(col("eager_tags.nonexistent").eq(1)) })
            ))
            .await
            .is_err()
    );
    assert_eq!(
        std::ptr::from_ref(morph_target::<Post>(&cached).unwrap()).addr(),
        address
    );
    assert!(
        !morph_target::<Post>(&cached)
            .unwrap()
            .relation_loaded("tags")
    );

    let mut fresh = Source::query_on(connection).find_or_fail(2).await?;
    assert!(
        fresh
            .load_missing(Source::target.morph_with(
                Post::tags.query(|tags| { tags.filter(col("eager_tags.nonexistent").eq(1)) })
            ))
            .await
            .is_err()
    );
    assert!(!fresh.relation_loaded("target"));
    assert!(matches!(
        fresh
            .load(Source::target.query::<Comment>(|comments| comments))
            .await,
        Err(DatabaseError::InvalidQuery("多态关系未注册指定的目标模型"))
    ));

    let fresh_author = Source::query_on(connection).find_or_fail(1).await?;
    let empty = Source::query_on(connection)
        .with(Source::target)
        .find_or_fail(3)
        .await?;
    let mut partial = Collection::new(vec![fresh_author, cached, empty]);
    connection.flush_query_log();
    partial
        .load_missing(
            Source::target
                .morph_with(Author::posts)
                .morph_with(Post::comments),
        )
        .await?;
    let log = connection.get_query_log();
    assert_eq!(log.len(), 2);
    assert!(log[0].query.contains("eager_authors"));
    assert!(log[1].query.contains("eager_posts"));
    assert!(
        morph_target::<Author>(&partial[0])
            .unwrap()
            .relation_loaded("posts")
    );
    assert_eq!(
        std::ptr::from_ref(morph_target::<Post>(&partial[1]).unwrap()).addr(),
        address
    );
    assert!(
        partial[2]
            .get_relation::<Option<MorphTarget>>("target")
            .unwrap()
            .is_none()
    );

    let reporting = Db::connection(Some("reporting"))?;
    let loaded = Source::query_on(connection)
        .with(Source::target.query::<Post>(|_| Post::query_on(&reporting)))
        .find_or_fail(2)
        .await?;
    assert_eq!(
        morph_target::<Post>(&loaded).unwrap().get_connection_name(),
        Some("reporting")
    );
    let inherited = Source::query()?.with(Source::target.query::<Post>(|posts| posts));
    let prepared = inherited.find_or_fail(2);
    let loaded = Db::using_connection("reporting", prepared).await?;
    assert_eq!(
        morph_target::<Post>(&loaded).unwrap().get_connection_name(),
        Some("eager")
    );
    let loaded =
        Db::using_connection("reporting", async { inherited.find_or_fail(2).await }).await?;
    assert_eq!(
        morph_target::<Post>(&loaded).unwrap().get_connection_name(),
        Some("reporting")
    );

    let mut tx = connection.begin_transaction().await?;
    tx.table("eager_comments")
        .insert(&[BTreeMap::from([
            ("id".into(), 9000_i64.into()),
            ("post_id".into(), 10_i64.into()),
        ])])
        .await?;
    let mut query = Source::query_on(connection).with(Source::target.morph_with(Post::comments));
    query.where_key(2);
    let sources = query.get_in_transaction(&mut tx).await?;
    let comments = morph_target::<Post>(&sources[0])
        .unwrap()
        .get_relation::<RelatedCollection<Comment>>("comments")
        .unwrap();
    assert!(
        comments
            .iter()
            .any(|comment| comment.get_key() == Some(&9000_i64.into()))
    );
    tx.roll_back(None).await?;
    Ok(())
}

async fn exercise_morph_methods(connection: &Connection) -> DatabaseResult<()> {
    connection
        .statement(
            "INSERT INTO case_eager_sources VALUES (7, 'author_by_mentor', 1)",
            &[],
        )
        .await?;
    let sources = || Source::query_on(connection).order_by_column("id", "asc");
    let posts = Source::target.of::<Post>();
    let authors = Source::target.of::<Author>();
    assert_eq!(
        sources()
            .filter(Source::target.exists())
            .model_keys()
            .await?,
        vec![1_i64.into(), 2_i64.into(), 7_i64.into()]
    );
    assert_eq!(sources().has(posts).model_keys().await?, vec![2_i64.into()]);
    assert_eq!(
        sources()
            .has_where(posts, col("id").eq(10))
            .model_keys()
            .await?,
        vec![2_i64.into()]
    );
    assert_eq!(
        sources().doesnt_have(posts).model_keys().await?,
        vec![5_i64.into()]
    );
    assert_eq!(
        sources()
            .doesnt_have_where(posts, col("id").eq(11))
            .model_keys()
            .await?,
        vec![2_i64.into(), 5_i64.into()]
    );
    assert_eq!(
        sources().filter(!posts.exists()).model_keys().await?,
        vec![
            1_i64.into(),
            3_i64.into(),
            4_i64.into(),
            5_i64.into(),
            6_i64.into(),
            7_i64.into()
        ]
    );
    assert_eq!(
        sources()
            .filter(posts.exists_where(col("id").eq(10)) | authors.exists_where(col("id").eq(2)))
            .model_keys()
            .await?,
        vec![1_i64.into(), 2_i64.into(), 7_i64.into()]
    );
    assert_eq!(sources_with_post().await?.model_keys(), vec![2_i64.into()]);
    let author = Author::query_on(connection).find_or_fail(2).await?;
    assert_eq!(
        sources()
            .filter(Source::target.is(&author))
            .from("eager_sources as origin_row")
            .model_keys()
            .await?,
        vec![1_i64.into(), 7_i64.into()]
    );
    connection
        .statement(
            "INSERT INTO case_eager_sources VALUES (8, 'author_by_mentor', NULL)",
            &[],
        )
        .await?;
    let author = Author::query_on(connection).find_or_fail(1).await?;
    assert!(
        sources()
            .filter(Source::target.is(&author))
            .model_keys()
            .await?
            .is_empty()
    );
    assert!(matches!(
        sources()
            .has(Source::target.of::<Comment>())
            .get_collection()
            .await,
        Err(DatabaseError::InvalidQuery("多态关系未注册指定的目标模型"))
    ));
    assert!(
        sources()
            .has_where(posts, col("eager_posts.missing_field").eq(1))
            .get_collection()
            .await
            .is_err()
    );
    Ok(())
}

async fn exercise_existence_conditions(connection: &Connection) -> DatabaseResult<()> {
    let authors = || Author::query_on(connection).order_by_column("id", "asc");
    assert_eq!(
        authors().has(Author::posts).model_keys().await?,
        vec![1_i64.into(), 2_i64.into()]
    );
    assert_eq!(
        authors().doesnt_have(Author::posts).model_keys().await?,
        vec![3_i64.into()]
    );
    assert_eq!(
        authors_with_comment().await?.model_keys(),
        vec![2_i64.into()]
    );
    assert_eq!(
        authors()
            .doesnt_have_where(Author::posts, col("id").eq(20))
            .model_keys()
            .await?,
        vec![2_i64.into(), 3_i64.into()]
    );
    assert_eq!(
        authors()
            .filter(!Author::posts.exists() | (col("id").eq(1) & Author::posts.exists()))
            .model_keys()
            .await?,
        vec![1_i64.into(), 3_i64.into()]
    );
    assert_eq!(
        authors()
            .has_where(Author::visible_posts, col("id").eq(99))
            .model_keys()
            .await?,
        vec![]
    );
    let mentor = || col("eager_authors.id").eq(1) & Author::posts.exists();
    assert_eq!(
        authors()
            .has_where(Author::mentor, mentor())
            .model_keys()
            .await?,
        vec![2_i64.into()]
    );
    assert_eq!(
        authors()
            .filter(Author::mentor.exists_where(mentor()))
            .from("eager_authors as outer_author")
            .model_keys()
            .await?,
        vec![2_i64.into()]
    );
    assert!(
        authors()
            .has_where(Author::posts, col("eager_posts.missing_field").eq(1))
            .get_collection()
            .await
            .is_err()
    );

    connection.statement(
        "INSERT INTO case_eager_sources VALUES (4, 'unknown', 10), (5, 'post', 999), (6, NULL, 10)",
        &[],
    ).await?;
    let sources = || Source::query_on(connection).order_by_column("id", "asc");
    assert_eq!(
        sources().has(Source::target).model_keys().await?,
        vec![1_i64.into(), 2_i64.into()]
    );
    assert_eq!(
        sources().doesnt_have(Source::target).model_keys().await?,
        vec![3_i64.into(), 4_i64.into(), 5_i64.into(), 6_i64.into()]
    );

    let reporting = || -> DatabaseResult<_> {
        Ok(Author::query()?.has_where(Author::posts, col("id").eq(200)))
    };
    assert!(reporting()?.model_keys().await?.is_empty());
    assert_eq!(
        Db::using_connection("reporting", reporting()?.model_keys()).await?,
        vec![2_i64.into()]
    );
    Ok(())
}

async fn exercise_query_constraints(connection: &Connection) -> DatabaseResult<()> {
    seed_query_constraints(connection).await?;
    connection.flush_query_log();
    let ranked = authors_with_ranked_posts().await?;
    assert_eq!(connection.get_query_log().len(), 4);
    for (author, id) in ranked.iter().zip([20_i64, 10]) {
        let visible = author
            .get_relation::<RelatedCollection<Post>>("visible_posts")
            .unwrap();
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].get_key(), Some(&id.into()));
        assert!(visible[0].relation_loaded("comments") && visible[0].relation_loaded("tags"));
    }
    assert!(
        ranked[2]
            .get_relation::<RelatedCollection<Post>>("visible_posts")
            .unwrap()
            .is_empty()
    );

    let mut query = Author::query_on(connection).with((
        Author::linked_posts.query(|posts| posts.order_by_column("eager_posts.id", "asc").limit(1)),
        Author::post_comments.query(|comments| {
            comments
                .order_by_column("eager_comments.id", "asc")
                .limit(1)
        }),
        Author::mentor.query(|mentor| mentor.filter(col("id").eq(-1))),
    ));
    query.where_key([1, 2]);
    let related = query.order_by_column("id", "asc").get_collection().await?;
    for (index, (post, comment)) in [(10_i64, 102_i64), (11, 100)].into_iter().enumerate() {
        let author = &related[index];
        let posts = author
            .get_relation::<RelatedCollection<Post>>("linked_posts")
            .unwrap();
        let comments = author
            .get_relation::<RelatedCollection<Comment>>("post_comments")
            .unwrap();
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].get_key(), Some(&post.into()));
        assert_eq!(comments.len(), 1);
        assert_eq!(comments[0].get_key(), Some(&comment.into()));
        assert_eq!(
            author
                .get_relation::<Option<Arc<Author>>>("mentor")
                .map(Option::is_none),
            Some(true)
        );
    }

    let mut cached = authors_with_cached_posts().await?;
    cached
        .load_missing(Author::posts.query(|posts| {
            posts
                .filter(col("id").gt(10))
                .order_by_column("id", "desc")
                .limit(1)
        }))
        .await?;
    assert_eq!(posts(&cached[0])[0].get_key(), Some(&21_i64.into()));
    assert_eq!(posts(&cached[1])[0].get_key(), Some(&10_i64.into()));

    let reporting = Db::connection(Some("reporting"))?;
    seed(&reporting).await?;
    reporting
        .statement("UPDATE case_eager_posts SET id = 200 WHERE id = 11", &[])
        .await?;
    let inherited = Author::query_on(&reporting)
        .with(Author::posts.query(|posts| posts.order_by_column("id", "desc").limit(1)))
        .find_or_fail(2)
        .await?;
    assert_eq!(posts(&inherited)[0].get_key(), Some(&200_i64.into()));
    assert_eq!(
        posts(&inherited)[0].get_connection_name(),
        Some("reporting")
    );
    let explicit = Author::query_on(&reporting)
        .with(Author::posts.query(|_| {
            Post::query_on(connection)
                .filter(col("id").lt(50))
                .order_by_column("id", "desc")
                .limit(1)
        }))
        .find_or_fail(2)
        .await?;
    assert_eq!(posts(&explicit)[0].get_key(), Some(&11_i64.into()));
    assert_eq!(posts(&explicit)[0].get_connection_name(), Some("eager"));

    let mut author = Author::query_on(connection)
        .with(Author::posts)
        .find_or_fail(2)
        .await?;
    let previous = posts(&author)[0].clone();
    assert!(
        author
            .load(Author::posts.query(|posts| posts.filter(col("eager_posts.missing_field").eq(1))))
            .await
            .is_err()
    );
    assert!(Arc::ptr_eq(&previous, &posts(&author)[0]));
    Ok(())
}

async fn exercise_load_missing(connection: &Connection) -> DatabaseResult<()> {
    let mut authors = authors_with_cached_posts().await?;
    let saved_comment = posts(&authors[1])[0]
        .get_relation::<RelatedCollection<Comment>>("comments")
        .unwrap()[0]
        .clone();
    connection.flush_query_log();
    authors
        .load_missing((
            Author::posts.with(Post::comments),
            Author::posts.with(Post::tags),
        ))
        .await?;
    let log = connection.get_query_log();
    assert_eq!(log.len(), 3);
    for (entry, table) in log
        .iter()
        .zip(["eager_posts", "eager_comments", "eager_tags"])
    {
        assert!(entry.query.contains(table), "{}", entry.query);
    }
    assert_eq!(posts(&authors[0]).len(), 1);
    assert!(posts(&authors[2]).is_empty());
    assert_eq!(posts(&authors[1]).len(), 1);
    let post = posts(&authors[1])[0].clone();
    assert_eq!(post.get_key(), Some(&10_i64.into()));
    let comments = post
        .get_relation::<RelatedCollection<Comment>>("comments")
        .unwrap();
    assert_eq!(comments.len(), 1);
    assert!(Arc::ptr_eq(&comments[0], &saved_comment));
    assert_eq!(
        post.get_relation::<RelatedCollection<Tag>>("tags")
            .unwrap()
            .len(),
        1
    );
    assert!(posts(&authors[0])[0].relation_loaded("comments"));

    connection.flush_query_log();
    authors
        .load_missing(Author::posts.with((Post::comments, Post::tags)))
        .await?;
    assert!(connection.get_query_log().is_empty());
    assert!(Arc::ptr_eq(&posts(&authors[1])[0], &post));

    let mut source = Source::query_on(connection).find_or_fail(3).await?;
    source.load_missing(Source::target).await?;
    assert_eq!(
        source
            .get_relation::<Option<MorphTarget>>("target")
            .map(Option::is_none),
        Some(true)
    );
    connection.flush_query_log();
    source.load_missing(Source::target).await?;
    assert!(connection.get_query_log().is_empty());
    Ok(())
}

async fn exercise(connection: &Connection) -> DatabaseResult<()> {
    seed(connection).await?;
    connection.enable_query_log();
    let fetched = authors().await?;
    assert_eq!(connection.get_query_log().len(), 5);
    assert_eq!(fetched.len(), 3);
    let mentor = fetched[1]
        .get_relation::<Option<Arc<Author>>>("mentor")
        .unwrap();
    assert_eq!(mentor.as_ref().unwrap().get_key(), Some(&1_i64.into()));
    assert!(
        fetched[2]
            .get_relation::<RelatedCollection<Post>>("posts")
            .unwrap()
            .is_empty()
    );
    let fetched_posts = fetched[1]
        .get_relation::<RelatedCollection<Post>>("posts")
        .unwrap();
    let post = fetched_posts
        .iter()
        .find(|post| post.get_key() == Some(&10_i64.into()))
        .unwrap();
    assert_eq!(
        post.get_relation::<RelatedCollection<Comment>>("comments")
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        post.get_relation::<RelatedCollection<Tag>>("tags")
            .unwrap()
            .len(),
        1
    );

    let mut author = Author::query_on(connection).find_or_fail(2).await?;
    assert!(!author.relation_loaded("posts"));
    author
        .load((
            Author::posts.with((Post::comments, Post::tags)),
            Author::mentor,
        ))
        .await?;
    assert!(author.relation_loaded("posts") && author.relation_loaded("mentor"));
    let mut collection = Author::query_on(connection)
        .order_by_column("id", "asc")
        .get_collection()
        .await?;
    connection.flush_query_log();
    collection.load(Author::posts.with(Post::comments)).await?;
    assert_eq!(connection.get_query_log().len(), 2);
    assert!(collection[1].relation_loaded("posts"));

    let explicit = Author::query_on(connection)
        .with_named("manual_posts", Author::posts_relation())
        .find_or_fail(2)
        .await?;
    assert!(explicit.relation_loaded("manual_posts") && !explicit.relation_loaded("posts"));
    let named = Author::query_on(connection)
        .with_paths(&["posts.tags"])?
        .find_or_fail(2)
        .await?;
    assert_eq!(
        named
            .get_relation::<RelatedCollection<Post>>("posts")
            .unwrap()
            .len(),
        2
    );

    let targets = Source::query_on(connection)
        .with(Source::target)
        .order_by_column("id", "asc")
        .get_collection()
        .await?;
    let target = |index: usize| {
        targets[index]
            .get_relation::<Option<MorphTarget>>("target")
            .unwrap()
    };
    assert!(
        target(0)
            .as_ref()
            .unwrap()
            .downcast_ref::<Author>()
            .is_some()
    );
    assert!(target(1).as_ref().unwrap().downcast_ref::<Post>().is_some());
    assert!(target(2).is_none());

    let mut tx = connection.begin_transaction().await?;
    tx.table("eager_posts")
        .insert(&[BTreeMap::from([
            ("id".into(), 12_i64.into()),
            ("author_id".into(), 2_i64.into()),
        ])])
        .await?;
    let mut found = Author::query_on(connection)
        .with(Author::posts.query(|posts| posts.order_by_column("id", "asc")))
        .has_where(Author::posts, col("id").eq(12));
    found.where_key(2);
    let rows = found.get_in_transaction(&mut tx).await?;
    assert_eq!(
        rows[0]
            .get_relation::<RelatedCollection<Post>>("posts")
            .unwrap()
            .len(),
        3
    );
    tx.roll_back(None).await?;
    assert_eq!(
        Author::query_on(connection)
            .with(Author::posts)
            .find_or_fail(2)
            .await?
            .get_relation::<RelatedCollection<Post>>("posts")
            .unwrap()
            .len(),
        2
    );

    Box::pin(exercise_load_missing(connection)).await?;
    Box::pin(exercise_query_constraints(connection)).await?;
    Box::pin(exercise_existence_conditions(connection)).await?;
    Box::pin(exercise_morph_methods(connection)).await?;
    Box::pin(exercise_morph_eager(connection)).await?;
    Box::pin(exercise_relation_count(connection)).await?;
    Box::pin(exercise_aggregate_loads(connection)).await?;
    Box::pin(exercise_column_aggregate_loads(connection)).await?;
    Box::pin(exercise_declared_column_projections(connection)).await?;
    Box::pin(exercise_join_rows(connection)).await?;
    Box::pin(exercise_declared_models(connection)).await?;
    let mut cached = Author::query_on(connection)
        .with(Author::posts)
        .find_or_fail(2)
        .await?;
    let original_post = posts(&cached)[0].clone();
    connection.get_schema_builder().drop("eager_tags").await?;
    assert!(
        cached
            .load_missing(Author::posts.with(Post::tags))
            .await
            .is_err()
    );
    assert!(Arc::ptr_eq(&posts(&cached)[0], &original_post));
    assert!(!original_post.relation_loaded("tags"));
    assert!(author.load(Author::posts.with(Post::tags)).await.is_err());
    let original = author
        .get_relation::<RelatedCollection<Post>>("posts")
        .unwrap();
    assert_eq!(original.len(), 2);
    assert!(original.iter().all(|post| post.relation_loaded("tags")));
    for table in [
        "eager_sources",
        "eager_author_posts",
        "eager_comments",
        "eager_posts",
        "eager_authors",
    ] {
        connection.get_schema_builder().drop(table).await?;
    }
    Ok(())
}

async fn run(config: Json) -> DatabaseResult<()> {
    let root = tempfile::tempdir().unwrap();
    store_configuration(root.path(), config);
    let mut app = Application::configure_at(root.path().into())
        .with_config(configuration)
        .create();
    app.boot().await.unwrap();
    delete_consumer::observe(&app)?;
    create_hook_consumer::observe(&app)?;
    let observer = WriteObserver::default();
    DeclaredWrite::observe(&app, observer.clone())?;
    app.scope(async {
        let connection = Db::connection(None)?;
        Box::pin(exercise(&connection)).await?;
        Box::pin(exercise_generated_writes(&connection, &observer)).await
    })
    .await
}

#[tokio::test]
async fn sqlite_typed_eager() -> DatabaseResult<()> {
    run(json!({"driver":"sqlite","database":":memory:"})).await
}

#[tokio::test]
async fn declared_model_update_failures_through_http() {
    async fn probe() -> Result<ResponseJson<Json>, HttpError> {
        update_hook_consumer::exercise(&Db::connection(None)?).await?;
        Ok(ResponseJson(json!({"verified": true})))
    }

    let mut configurations = vec![json!({"driver":"sqlite","database":":memory:"})];
    for (url, required) in [
        ("TEST_TYPED_MYSQL_URL", "REQUIRE_MYSQL"),
        ("TEST_TYPED_POSTGRES_URL", "REQUIRE_POSTGRES"),
    ] {
        match std::env::var(url) {
            Ok(url) => configurations.push(json!({"url":url,"max_connections":2})),
            Err(_) => assert!(std::env::var_os(required).is_none(), "缺少 {url}"),
        }
    }
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(30))
        .build()
        .unwrap();
    for config in configurations {
        let root = tempfile::tempdir().unwrap();
        store_configuration(root.path(), config);
        let mut app = Application::configure_at(root.path().into())
            .with_config(configuration)
            .with_route_files(Routing::default().api(|router: &mut Router| {
                router.post("/declared-model-update", probe);
                Ok(())
            }))
            .create();
        app.boot().await.unwrap();
        update_hook_consumer::observe(&app).unwrap();
        let mut kernel = Kernel::new(app);
        kernel.bootstrap().await.unwrap();
        let kernel = Arc::new(kernel);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let router = axum::Router::new().fallback(move |request: axum::extract::Request| {
                kernel.clone().handle_transport(request)
            });
            axum::serve(listener, router).await.unwrap();
        });
        let response = client
            .post(format!("http://{address}/api/declared-model-update"))
            .send()
            .await
            .unwrap();
        let status = response.status();
        let body: Json = response.json().await.unwrap();
        server.abort();
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["verified"], true);
    }
}

#[tokio::test]
async fn mysql_typed_eager() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return Ok(());
    };
    run(json!({"url":url,"max_connections":2})).await
}

#[tokio::test]
async fn postgres_typed_eager() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    for capacity in [100, 0] {
        run(json!({"url":url,"max_connections":2,"statement_cache_capacity":capacity})).await?;
    }
    Ok(())
}

#[tokio::test]
async fn sqlite_typed_eager_through_http() {
    #[openrust::query]
    struct SortAuthors {
        direction: String,
    }

    async fn sorted(
        input: openrust::http::Query<SortAuthors>,
    ) -> openrust::Result<ResponseJson<Json>> {
        let direction = input.direction.parse::<openrust::db::Direction>()?;
        let ids = openrust::db::table("eager_authors")
            .select(["id"])
            .order_by(openrust::db::col("id").order(direction))
            .get::<i64>()
            .await?;
        Ok(ResponseJson(json!(ids)))
    }

    async fn index() -> Result<ResponseJson<Json>, HttpError> {
        Ok(ResponseJson(json!(authors().await?.to_array()?)))
    }

    async fn missing() -> Result<ResponseJson<Json>, HttpError> {
        let mut authors = authors_with_cached_posts().await?;
        authors
            .load_missing(Author::posts.with((Post::comments, Post::tags)))
            .await?;
        Ok(ResponseJson(json!(authors.to_array()?)))
    }

    async fn ranked() -> Result<ResponseJson<Json>, HttpError> {
        Ok(ResponseJson(json!(
            authors_with_ranked_posts().await?.to_array()?
        )))
    }

    async fn with_comment() -> Result<ResponseJson<Json>, HttpError> {
        Ok(ResponseJson(json!(
            authors_with_comment().await?.to_array()?
        )))
    }

    async fn by_post_count() -> Result<ResponseJson<Json>, HttpError> {
        Ok(ResponseJson(json!(
            authors_by_post_count().await?.to_array()?
        )))
    }

    async fn with_aggregates() -> Result<ResponseJson<Json>, HttpError> {
        Ok(ResponseJson(json!(
            authors_with_aggregates().await?.to_array()?
        )))
    }

    async fn with_column_aggregates() -> Result<ResponseJson<Json>, HttpError> {
        let mut authors = authors_with_column_aggregates().await?;
        authors
            .load_exists((Author::linked_posts, Author::post_comments))
            .await?;
        authors.load_min(Author::posts, Post::ID).await?;
        Ok(ResponseJson(json!(authors.to_array()?)))
    }

    async fn with_memberships() -> Result<ResponseJson<Json>, HttpError> {
        Ok(ResponseJson(json!(
            authors_with_memberships().await?.to_array()?
        )))
    }

    async fn with_declared_models() -> Result<ResponseJson<Json>, HttpError> {
        Box::pin(static_model_reads::exercise()).await?;
        Box::pin(static_model_reads::compare_instances()).await?;
        Box::pin(static_model_reads::reload()).await?;
        Box::pin(static_model_reads::load_instances()).await?;
        Ok(ResponseJson(json!(declared_authors().await?.to_array()?)))
    }

    async fn missing_related_post() -> DatabaseResult<DeclaredPost> {
        let author = DeclaredAuthor::query().find_or_fail(1).await?;
        author.linked_posts().find_or_fail(-1_i64).await
    }

    async fn read_declared_through() -> Result<ResponseJson<Json>, HttpError> {
        Box::pin(exercise_declared_through(&Db::connection(None)?)).await?;
        Ok(ResponseJson(json!({"verified": true})))
    }

    async fn write_declared_filter_defaults() -> Result<ResponseJson<Json>, HttpError> {
        let connection = Db::connection(None)?;
        Box::pin(exercise_declared_filter_defaults(&connection)).await?;
        Box::pin(exercise_bound_sync_keys(&connection)).await?;
        Box::pin(exercise_declared_column_projections(&connection)).await?;
        let author = DeclaredAuthor::query().find_or_fail(1).await?;
        Box::pin(exercise_bound_pivot_expressions(&connection, &author)).await?;
        Ok(ResponseJson(json!({"verified": true})))
    }

    async fn write_bound_owner() -> Result<ResponseJson<Json>, HttpError> {
        Box::pin(exercise_bound_owner()).await?;
        Ok(ResponseJson(json!({"verified": true})))
    }

    async fn write_declared_model() -> Result<ResponseJson<Json>, HttpError> {
        Box::pin(create_hook_consumer::exercise(&Db::connection(None)?)).await?;
        Box::pin(credential_consumer::exercise(&Db::connection(None)?)).await?;
        Box::pin(replica_consumer::exercise(&Db::connection(None)?)).await?;
        Box::pin(exercise_typed_morph_columns(&Db::connection(None)?)).await?;
        Box::pin(exercise_nested_owner_creates(&Db::connection(None)?)).await?;
        Box::pin(exercise_nested_many_to_many_creates(&Db::connection(None)?)).await?;
        Box::pin(write_linked_posts()).await?;
        Box::pin(write_batch()).await?;
        Box::pin(write_post()).await
    }

    async fn write_linked_posts() -> Result<(), HttpError> {
        let author = DeclaredAuthor::query().find_or_fail(1).await?;
        Box::pin(exercise_chained_children(&Db::connection(None)?, &author)).await?;
        let link = author
            .linked_posts()
            .with_create_values(joined!(AuthorPost { level: "http" }))?;
        let attached = create!((link) { id: 9481, author_id: 1 }).await?;
        let joined = author.linked_posts().joined().get().await?;
        assert!(
            joined
                .iter()
                .any(|post| post.model.id == attached.id && post.join.level == "http")
        );
        let db = Db::connection(None)?;
        db.table("eager_author_posts")
            .r#where("post_id", "=", attached.id)
            .delete()
            .await?;
        db.table("eager_posts")
            .r#where("id", "=", attached.id)
            .delete()
            .await?;
        let created = create!(author.posts() { id: 9480, score: 5 }).await?;
        assert_eq!(created.author_id, author.id);
        Db::connection(None)?
            .table("eager_posts")
            .r#where("id", "=", created.id)
            .delete()
            .await?;
        Ok(())
    }

    async fn write_batch() -> Result<(), HttpError> {
        let entries = create!([
            DeclaredWrite {
                title: "HTTP 批量创建一",
                category: "web"
            },
            DeclaredWrite {
                title: "HTTP 批量创建二",
                category: "web"
            },
        ])
        .await?;
        assert_eq!(entries.len(), 2);
        assert!(entries.iter().all(|entry| entry.status == "draft"));
        let keys = [entries[0].id, entries[1].id];
        assert_eq!(DeclaredWrite::destroy(keys.as_slice()).await?, 2);
        assert!(DeclaredWrite::find_many(keys).await?.is_empty());
        DeclaredWrite::insert([row!(DeclaredWrite {
            title: "HTTP 批量插入",
            category: "web"
        })])
        .await?;
        DeclaredWrite::upsert(
            [row!(DeclaredWrite {
                title: "HTTP 批量插入",
                category: "HTTP 冲突更新"
            })],
            [DeclaredWrite::title],
            (DeclaredWrite::category,),
        )
        .await?;
        let imported = DeclaredWrite::query()
            .filter(DeclaredWrite::title.eq("HTTP 批量插入"))
            .first_or_fail()
            .await?;
        assert_eq!(imported.category, "HTTP 冲突更新");
        Ok(())
    }

    async fn write_post() -> Result<ResponseJson<Json>, HttpError> {
        let request_entry = DeclaredWrite::first_or_create(
            DeclaredWrite::title.eq("HTTP 创查"),
            DeclaredWrite::create().category("HTTP 初始值"),
        )
        .found_or_created()
        .await?;
        assert!(request_entry.was_created());
        let request_entry = DeclaredWrite::update_or_create(
            DeclaredWrite::id.eq(request_entry.model().id),
            DeclaredWrite::create().category("HTTP 更新值"),
        )
        .found_or_created()
        .await?;
        assert!(!request_entry.was_created());
        assert_eq!(request_entry.model().category, "HTTP 更新值");
        let mut post = DeclaredWrite::create()
            .title("HTTP 创建")
            .category("web")
            .await?;
        update!(post { title: "HTTP 更新", score += 2 }).await?;
        post.update_values(openrust::database::values! { score: col("score") + 3 })
            .await?;
        Ok(ResponseJson(json!(post.to_array()?)))
    }

    async fn delete_declared_models() -> Result<ResponseJson<Json>, HttpError> {
        Box::pin(delete_consumer::exercise(&Db::connection(None)?)).await?;
        Ok(ResponseJson(json!({"verified": true})))
    }

    async fn with_post() -> Result<ResponseJson<Json>, HttpError> {
        Ok(ResponseJson(json!(sources_with_post().await?.to_array()?)))
    }

    async fn with_relations() -> Result<ResponseJson<Json>, HttpError> {
        Ok(ResponseJson(json!(
            sources_with_relations().await?.to_array()?
        )))
    }

    let root = tempfile::tempdir().unwrap();
    std::fs::File::create(root.path().join("eager.sqlite")).unwrap();
    store_configuration(
        root.path(),
        json!({"driver":"sqlite","database":"eager.sqlite"}),
    );
    let mut app = Application::configure_at(root.path().into())
        .with_config(configuration)
        .with_route_files(Routing::default().api(|router: &mut Router| {
            router.get("/authors", index);
            router.get("/authors/sorted", sorted);
            router.get("/authors/missing", missing);
            router.get("/authors/ranked", ranked);
            router.get("/authors/with-comment", with_comment);
            router.get("/authors/by-post-count", by_post_count);
            router.get("/authors/with-aggregates", with_aggregates);
            router.get("/authors/with-column-aggregates", with_column_aggregates);
            router.get("/authors/with-memberships", with_memberships);
            router.get("/authors/with-declared-models", with_declared_models);
            router.get(
                "/authors/missing-declared-model",
                static_model_reads::missing,
            );
            router.get(
                "/authors/missing-declared-refresh",
                static_model_reads::missing_refresh,
            );
            router.get("/authors/missing-related-post", missing_related_post);
            router.post("/declared-owners", write_bound_owner);
            router.post("/declared-through", read_declared_through);
            router.post("/declared-filter-defaults", write_declared_filter_defaults);
            router.post("/declared-writes", write_declared_model);
            router.delete("/declared-deletions", delete_declared_models);
            router.get("/sources/with-post", with_post);
            router.get("/sources/with-relations", with_relations);
            Ok(())
        }))
        .create();
    app.boot().await.unwrap();
    delete_consumer::observe(&app).unwrap();
    create_hook_consumer::observe(&app).unwrap();
    app.scope(async {
        let connection = Db::connection(None).unwrap();
        seed(&connection).await.unwrap();

        seed_query_constraints(&connection).await.unwrap();
        write_schema(&connection).await.unwrap();
    })
    .await;
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let kernel = Arc::new(kernel);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let url = format!("{base}/api/authors");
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
    let response = client.get(&url).send().await.unwrap();
    let status = response.status();
    let body: Json = response.json().await.unwrap();
    assert_eq!(status, 200, "{body}");
    let post = body[1]["posts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|post| post["id"] == 10)
        .unwrap();
    assert_eq!(post["comments"].as_array().unwrap().len(), 2);
    assert_eq!(post["tags"].as_array().unwrap().len(), 1);
    assert_eq!(body[1]["mentor"]["id"], 1);
    for (direction, expected) in [("asc", [1, 2, 3]), ("DeSc", [3, 2, 1])] {
        let response = client
            .get(format!("{url}/sorted?direction={direction}"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        assert_eq!(response.json::<Json>().await.unwrap(), json!(expected));
    }
    let invalid = client
        .get(format!("{url}/sorted?direction=sideways"))
        .send()
        .await
        .unwrap();
    assert_eq!(invalid.status(), 400);
    let response = client.get(format!("{url}/missing")).send().await.unwrap();
    let status = response.status();
    let body: Json = response.json().await.unwrap();
    assert_eq!(status, 200, "{body}");
    let restricted = body[1]["posts"].as_array().unwrap();
    assert_eq!(restricted.len(), 1);
    assert_eq!(restricted[0]["comments"].as_array().unwrap().len(), 1);
    assert_eq!(restricted[0]["tags"].as_array().unwrap().len(), 1);
    assert_eq!(body[0]["posts"].as_array().unwrap().len(), 2);
    let response = client.get(format!("{url}/ranked")).send().await.unwrap();
    let status = response.status();
    let body: Json = response.json().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body[0]["visible_posts"][0]["id"], 20);
    assert_eq!(body[1]["visible_posts"][0]["id"], 10);
    assert_eq!(
        body[1]["visible_posts"][0]["comments"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        body[1]["visible_posts"][0]["tags"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let response = client
        .get(format!("{url}/with-comment"))
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body: Json = response.json().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body.as_array().unwrap().len(), 1);
    assert_eq!(body[0]["id"], 2);
    let response = client
        .get(format!("{base}/api/sources/with-post"))
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body: Json = response.json().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body.as_array().unwrap().len(), 1);
    assert_eq!(body[0]["id"], 2);
    let response = client
        .get(format!("{base}/api/sources/with-relations"))
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body: Json = response.json().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body[0]["target"]["posts"].as_array().unwrap().len(), 3);
    assert_eq!(body[1]["target"]["comments"].as_array().unwrap().len(), 2);
    assert!(body[2]["target"].is_null());
    let response = client
        .get(format!("{url}/by-post-count"))
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body: Json = response.json().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body.as_array().unwrap().len(), 2);
    assert_eq!(body[0]["id"], 2);
    assert_eq!(body[1]["id"], 1);
    let response = client
        .get(format!("{url}/with-aggregates"))
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body: Json = response.json().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body[0]["visible_posts_count"], 2);
    assert_eq!(body[1]["posts_count"], 3);
    assert_eq!(body[1]["mentor_exists"], true);
    assert_eq!(body[2]["posts_exists"], false);
    assert!(body[1].get("posts").is_none());
    let response = client
        .get(format!("{url}/with-column-aggregates"))
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body: Json = response.json().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body[0]["posts_sum_score"], 0);
    assert_eq!(body[1]["posts_avg_score"], 3.5);
    assert_eq!(body[1]["linked_posts_max_post_id"], 20);
    assert_eq!(body[0]["linked_posts_exists"], true);
    assert_eq!(body[0]["post_comments_exists"], true);
    assert_eq!(body[1]["posts_min_id"], 10);
    assert_eq!(body[2]["linked_posts_exists"], false);
    assert!(body[2]["posts_min_score"].is_null());
    let response = client
        .get(format!("{url}/with-memberships"))
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body: Json = response.json().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body[0]["memberships"][0]["id"], 21);
    assert_eq!(body[0]["memberships"][0]["join"]["level"], "owner");
    assert!(body[0]["memberships"][0].get("pivot").is_none());
    assert_eq!(body[0]["memberships_count"], 2);
    let response = client
        .get(format!("{url}/with-declared-models"))
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body: Json = response.json().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body[1]["posts_count"], 3);
    assert_eq!(body[1]["posts_sum_score"], 7);
    assert_eq!(body[1]["mentor"]["id"], 1);
    assert_eq!(body[0]["linked_posts"][0]["join"]["weight"], 3);
    let response = client
        .get(format!("{url}/missing-declared-model"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 404);
    let response = client
        .get(format!("{url}/missing-declared-refresh"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 404);
    let response = client
        .get(format!("{url}/missing-related-post"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 404);
    let response = client
        .post(format!("{base}/api/declared-owners"))
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body: Json = response.json().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["verified"], true);
    let response = client
        .post(format!("{base}/api/declared-through"))
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body: Json = response.json().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["verified"], true);
    let response = client
        .post(format!("{base}/api/declared-filter-defaults"))
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body: Json = response.json().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["verified"], true);
    let response = client
        .post(format!("{base}/api/declared-writes"))
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body: Json = response.json().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["entry_title"], "HTTP 更新");
    assert_eq!(body["status"], "draft");
    assert_eq!(body["score"], 5);
    let response = client
        .delete(format!("{base}/api/declared-deletions"))
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body: Json = response.json().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["verified"], true);
    server.abort();
}

struct Probe(CommandDefinition);

impl Command for Probe {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }

    fn handle<'a>(
        &'a self,
        app: &'a Application,
        _: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let connection = Db::connection(None)?;
            let observer = WriteObserver::default();
            DeclaredWrite::observe(app, observer.clone())?;
            delete_consumer::observe(app)?;
            create_hook_consumer::observe(app)?;
            // 独立轮询整组模型操作，避免叠加 Artisan 调度器的栈帧。
            openrust::task::spawn(async move {
                Box::pin(exercise(&connection)).await?;
                Box::pin(exercise_generated_writes(&connection, &observer)).await
            })
            .await
            .unwrap()?;
            output.stdout.push_str("typed eager loading verified\n");
            Ok(0)
        })
    }
}

#[tokio::test]
async fn postgres_typed_eager_through_artisan() {
    const CHILD: &str = "TEST_TYPED_EAGER_ARTISAN_CHILD";
    const NAME: &str = "postgres_typed_eager_through_artisan";
    let Ok(url) = std::env::var("TEST_NEUTRAL_ARTISAN_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return;
    };
    if std::env::var_os(CHILD).is_some() {
        let root = tempfile::tempdir().unwrap();
        store_configuration(root.path(), json!({"url":url,"max_connections":2}));
        let mut app = Application::configure_at(root.path().into())
            .with_config(configuration)
            .with_artisan_commands(|artisan| {
                artisan.add_command(Box::new(Probe(CommandDefinition::new(clap::Command::new(
                    "db:typed-eager",
                )))))
            })
            .create();
        app.boot().await.unwrap();
        assert_eq!(
            Box::pin(app.handle_command(&["db:typed-eager".into()]))
                .await
                .unwrap(),
            0
        );
        return;
    }
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", NAME, "--nocapture"])
        .env(CHILD, "1")
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&result.stdout);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(out.contains("typed eager loading verified"), "{out}");
}
