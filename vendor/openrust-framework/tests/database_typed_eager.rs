use std::{collections::BTreeMap, path::Path, sync::Arc, time::Duration};

use openrust::{
    config::{ConfigError, Environment},
    console::{Command, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output},
    contracts::http::Kernel as _,
    database::{
        Connection, DatabaseResult, Db,
        eloquent::{
            Collection, ModelMetadata, ModelState, NamedRelations, RelatedCollection,
            relations::{BelongsTo, HasMany, MorphTarget, MorphTo},
        },
    },
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{HttpError, Json as ResponseJson},
    model::Model,
    prelude::Relation as _,
    routing::Router,
};
use serde_json::{Value as Json, json};

macro_rules! model {
    ($name:ident, $table:literal $(, $method:item)*) => {
        struct $name(ModelState);

        impl Model for $name {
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

    fn mentor(&self) -> BelongsTo<Self, Self> {
        Self::mentor_relation()
    }

    fn mentor_relation() -> BelongsTo<Self, Self> {
        BelongsTo::new("mentor_id", "id")
    }
}

impl Post {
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
            .target::<Post>("post", "id")
    }
}

fn store_configuration(root: &Path, mut connection: Json) {
    connection["prefix"] = json!("case_");
    std::fs::write(
        root.join("fixture-settings.json"),
        json!({
            "app": {"locale":"en"},
            "database":{"default":"eager","connections":{"eager":connection}},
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
        "CREATE TABLE case_eager_posts (id BIGINT PRIMARY KEY, author_id BIGINT NOT NULL)",
        "CREATE TABLE case_eager_comments (id BIGINT PRIMARY KEY, post_id BIGINT NOT NULL)",
        "CREATE TABLE case_eager_tags (id BIGINT PRIMARY KEY, post_id BIGINT NOT NULL)",
        "CREATE TABLE case_eager_sources (id BIGINT PRIMARY KEY, target_type VARCHAR(32), target_id BIGINT)",
        "INSERT INTO case_eager_authors VALUES (1, NULL), (2, 1), (3, NULL)",
        "INSERT INTO case_eager_posts VALUES (10, 2), (11, 2), (20, 1)",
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
        .order_by("id", "asc")
        .get()
        .await
}

async fn authors_with_cached_posts() -> DatabaseResult<Collection<Author>> {
    let mut authors = Author::query()?
        .order_by("id", "asc")
        .get()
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
        .order_by("id", "asc")
        .get()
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
        .order_by("id", "asc")
        .get()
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
    let mut found = Author::query_on(connection).with(Author::posts);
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

    exercise_load_missing(connection).await?;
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
    let mut app = Application::configure(root.path().into())
        .with_config(configuration)
        .create()
        .unwrap();
    app.boot().await.unwrap();
    app.scope(async { exercise(&Db::connection(None)?).await })
        .await
}

#[tokio::test]
async fn sqlite_typed_eager() -> DatabaseResult<()> {
    run(json!({"driver":"sqlite","database":":memory:"})).await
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
    for emulate in [false, true] {
        run(json!({"url":url,"max_connections":2,"emulate_prepares":emulate})).await?;
    }
    Ok(())
}

#[tokio::test]
async fn sqlite_typed_eager_through_http() {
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

    let root = tempfile::tempdir().unwrap();
    std::fs::File::create(root.path().join("eager.sqlite")).unwrap();
    store_configuration(
        root.path(),
        json!({"driver":"sqlite","database":"eager.sqlite"}),
    );
    let mut app = Application::configure(root.path().into())
        .with_config(configuration)
        .with_routing(Routing::default().api(|router: &mut Router| {
            router.get("/authors", index)?;
            router.get("/authors/missing", missing)?;
            Ok(())
        }))
        .create()
        .unwrap();
    app.boot().await.unwrap();
    app.scope(async { seed(&Db::connection(None).unwrap()).await.unwrap() })
        .await;
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let kernel = Arc::new(kernel);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/api/authors", listener.local_addr().unwrap());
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
    let response = client.get(format!("{url}/missing")).send().await.unwrap();
    let status = response.status();
    let body: Json = response.json().await.unwrap();
    assert_eq!(status, 200, "{body}");
    let restricted = body[1]["posts"].as_array().unwrap();
    assert_eq!(restricted.len(), 1);
    assert_eq!(restricted[0]["comments"].as_array().unwrap().len(), 1);
    assert_eq!(restricted[0]["tags"].as_array().unwrap().len(), 1);
    assert_eq!(body[0]["posts"].as_array().unwrap().len(), 1);
    server.abort();
}

struct Probe(CommandDefinition);

impl Command for Probe {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }

    fn handle<'a>(
        &'a self,
        _: &'a Application,
        _: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            exercise(&Db::connection(None)?).await?;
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
        let mut app = Application::configure(root.path().into())
            .with_config(configuration)
            .with_commands(|artisan| {
                artisan.add_command(Box::new(Probe(CommandDefinition::new(clap::Command::new(
                    "db:typed-eager",
                )))))
            })
            .create()
            .unwrap();
        app.boot().await.unwrap();
        assert_eq!(
            app.handle_command(&["db:typed-eager".into()])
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
