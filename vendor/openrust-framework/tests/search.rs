use std::{collections::BTreeMap, sync::Arc, time::Duration};

use openrust::{
    config::Repository,
    contracts::http::Kernel as _,
    database::{
        self, Connection, DatabaseError, DatabaseManager, DatabaseResult, Db, QueryDecode, Value,
        eloquent::{Builder, Model, ModelMetadata, ModelState, Scope, SearchColumn, Searchable},
        query::{FullTextOptions, col, search},
    },
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{HttpError, Json as ResponseJson},
    model::model,
    pagination::PageOptions,
    routing::Router,
    search::{self as model_search, __Declared, Index, Kind, Text},
};
use serde_json::{Value as Json, json};

fn connection(config: Json) -> Connection {
    let config = Repository::new(BTreeMap::from([(
        "database".into(),
        json!({"default":"test","connections":{"test":config}}),
    )]));
    DatabaseManager::new(Arc::new(config), ".")
        .connection(None)
        .unwrap()
}

struct Article(ModelState);

#[model(table = "query_search_articles", searchable(index = "ranked_articles"))]
struct SearchArticle {
    id: i64,
    #[search(full_text)]
    title: String,
    #[search(full_text)]
    body: Option<String>,
}

impl Searchable for SearchArticle {}

#[model(table = "articles")]
struct MixedSearchArticle {
    id: i64,
    #[search(full_text)]
    title: String,
    #[search(full_text)]
    body: String,
    #[search(prefix, filterable)]
    slug: String,
}

impl Searchable for MixedSearchArticle {
    fn indexed(query: Builder<'static, Self>) -> Builder<'static, Self> {
        query.filter(Self::id.ne(5_i64))
    }
}

impl Model for Article {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata = ModelMetadata::new("articles").timestamps(None, None);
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
}

impl Searchable for Article {
    fn searchable_columns() -> &'static [SearchColumn] {
        &[
            SearchColumn::FullText("title"),
            SearchColumn::FullText("body"),
            SearchColumn::Prefix("slug"),
        ]
    }
}

struct Note(ModelState);

impl Model for Note {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata = ModelMetadata::new("notes")
            .timestamps(None, None)
            .soft_deletes("deleted_at");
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
        &[("tenant", &Tenant)]
    }
}

struct Tenant;

impl Scope<Note> for Tenant {
    fn apply(&self, query: &mut Builder<'_, Note>) -> DatabaseResult<()> {
        query.r#where("tenant_id", "=", 7);
        Ok(())
    }
}

impl Searchable for Note {
    fn searchable_columns() -> &'static [SearchColumn] {
        &[
            SearchColumn::Prefix("id"),
            SearchColumn::Contains("title"),
            SearchColumn::Prefix("slug"),
        ]
    }
}

#[model(table = "search_labels")]
struct SearchLabel {
    #[key]
    #[search(text, sortable)]
    code: String,
}

impl Searchable for SearchLabel {}

#[model(table = "notes")]
struct SearchControls {
    id: i64,
    #[search(filterable, sortable)]
    #[column("tenant_id")]
    group: i64,
    #[search]
    title: String,
    #[search(prefix)]
    slug: String,
    #[search(filterable)]
    deleted_at: Option<String>,
}

impl Searchable for SearchControls {}

#[model(table = "notes")]
struct SearchRelatedNote {
    id: i64,
    tenant_id: i64,
    #[search]
    title: String,
    #[search(prefix)]
    slug: String,
    deleted_at: Option<String>,
    #[belongs_to]
    tenant: openrust::model::BelongsTo<SearchTenant>,
    #[has_many(foreign_key = "note_id")]
    remarks: openrust::model::HasMany<SearchRemark>,
}

#[model(table = "search_tenants")]
struct SearchTenant {
    id: i64,
    label: String,
}

#[model(table = "search_remarks")]
struct SearchRemark {
    id: i64,
    note_id: i64,
    label: String,
}

impl Searchable for SearchRelatedNote {
    fn indexed(query: Builder<'static, Self>) -> Builder<'static, Self> {
        query
            .filter(Self::tenant_id.eq(7_i64) & Self::deleted_at.is_null())
            .with(Self::tenant)
    }
}

#[model(table = "notes", searchable(document = NoteDocument, embedding(dimensions = 4)))]
struct DocumentNote {
    id: i64,
    tenant_id: i64,
    title: String,
    slug: String,
    deleted_at: Option<String>,
}

#[derive(model_search::Document)]
struct NoteDocument {
    #[search(full_text, weight = 2)]
    title: String,
    #[search(sortable)]
    tenant_id: i64,
    #[search(filterable, sortable)]
    excerpt: Option<String>,
    #[search]
    external_text: String,
}

impl From<&DocumentNote> for NoteDocument {
    fn from(note: &DocumentNote) -> Self {
        Self {
            title: note.title.clone(),
            tenant_id: note.tenant_id,
            excerpt: None,
            external_text: format!("external/{}", note.slug),
        }
    }
}

impl Searchable for DocumentNote {
    fn indexed(query: Builder<'static, Self>) -> Builder<'static, Self> {
        query.filter(Self::tenant_id.eq(7_i64) & Self::deleted_at.is_null())
    }
}

#[model(table = "notes", searchable(index = "external_notes", document = ExternalDocument))]
struct ExternalNote {
    id: i64,
}

#[derive(model_search::Document)]
struct ExternalDocument {
    #[search]
    generated: String,
}

impl From<&ExternalNote> for ExternalDocument {
    fn from(note: &ExternalNote) -> Self {
        Self {
            generated: format!("note/{}", note.id),
        }
    }
}

impl Searchable for ExternalNote {}

#[test]
fn declared_search_exposes_model_index_and_builds_without_an_application() {
    let search: model_search::Query<SearchArticle> = SearchArticle::search("rust".to_owned());
    drop(search);
    model_search::check_registrations().unwrap();
    let index = Index::of::<SearchArticle>();
    assert_eq!(
        (index.name.as_str(), index.model, index.key, index.key_kind),
        ("ranked_articles", "SearchArticle", "id", Kind::Integer)
    );
    assert_eq!(index.field("title").unwrap().text, Some(Text::FullText));
    assert!(!index.optional("id"));
    assert!(index.optional("body"));
    let document = Index::of::<DocumentNote>();
    assert_eq!(document.name, "notes");
    assert_eq!(document.dimensions, Some(4));
    assert_eq!(document.field("title").unwrap().weight, 2);
    assert!(document.optional("excerpt"));
}

#[tokio::test]
async fn search_keys_decode_the_declared_text_primary_key() {
    let db = connection(json!({"driver":"sqlite","database":":memory:"}));
    db.unprepared(
        "CREATE TABLE search_labels (code TEXT PRIMARY KEY);
         INSERT INTO search_labels VALUES ('rust-a'), ('rust-b'), ('other');",
    )
    .await
    .unwrap();
    let search = SearchLabel::search_on(&db, "rust").order_by(SearchLabel::code.asc());
    assert_eq!(search.keys().await.unwrap(), ["rust-a", "rust-b"]);
    assert_eq!(search.limit(1).keys().await.unwrap(), ["rust-a"]);
}

async fn seed_notes(db: &Connection) -> DatabaseResult<()> {
    db.get_schema_builder()
        .create("notes", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("title", 100);
            table.string("slug", 100);
            table.string("deleted_at", 30).nullable();
        })
        .await?;
    let notes = [
        (12, 7, "Rust cookbook", "guide", None),
        (123, 7, "Plant notes", "rust-layout", None),
        (3, 7, "Plant notes", "deep-rust", None),
        (4, 7, "Rust archive", "archive", Some("2026-01-01 00:00:00")),
        (5, 8, "Rust private", "private", None),
    ]
    .map(|(id, tenant, title, slug, deleted_at)| {
        BTreeMap::from([
            ("id".into(), id.into()),
            ("tenant_id".into(), tenant.into()),
            ("title".into(), title.into()),
            ("slug".into(), slug.into()),
            (
                "deleted_at".into(),
                deleted_at.map_or(Value::Null, Value::from),
            ),
        ])
    });
    db.table("notes").insert(&notes).await?;
    Ok(())
}

async fn seed_search_relations(db: &Connection) -> DatabaseResult<()> {
    let mut schema = db.get_schema_builder();
    schema
        .create("search_tenants", |table| {
            table.id();
            table.string("label", 100);
        })
        .await?;
    schema
        .create("search_remarks", |table| {
            table.id();
            table.big_integer("note_id");
            table.string("label", 100);
        })
        .await?;
    db.table("search_tenants")
        .insert(&[BTreeMap::from([
            ("id".into(), 7.into()),
            ("label".into(), "Public".into()),
        ])])
        .await?;
    db.table("search_remarks")
        .insert(&[BTreeMap::from([
            ("id".into(), 1.into()),
            ("note_id".into(), 12.into()),
            ("label".into(), "Reviewed".into()),
        ])])
        .await?;
    Ok(())
}

async fn verify_indexed_search(db: &Connection) {
    seed_notes(db).await.unwrap();
    seed_search_relations(db).await.unwrap();
    let search = SearchRelatedNote::search_on(db, "rust")
        .order_by(SearchRelatedNote::id.asc())
        .with((SearchRelatedNote::remarks, SearchRelatedNote::tenant));

    let notes = search.get().await.unwrap();
    assert_eq!(
        notes.iter().map(|note| note.id).collect::<Vec<_>>(),
        [12, 123]
    );
    assert_eq!(notes[0].remarks[0].label, "Reviewed");
    assert!(notes[1].remarks.is_loaded() && notes[1].remarks.is_empty());
    assert!(notes.iter().all(|note| note.tenant.label == "Public"));
    let first = search.first().await.unwrap().unwrap();
    assert_eq!(
        (first.id, first.tenant.id, first.remarks[0].note_id),
        (12, 7, 12)
    );
    let page = search.paginate(1).page(1).await.unwrap();
    assert_eq!(page.total(), 2);
    assert_eq!(page.items()[0].remarks[0].label, "Reviewed");
    let simple = search.simple_paginate(1).page(2).await.unwrap();
    assert!(!simple.has_more_pages());
    assert_eq!(simple.items()[0].id, 123);
    assert!(simple.items()[0].tenant.is_loaded());
    assert!(simple.items()[0].remarks.is_loaded());

    db.enable_query_log();
    assert_eq!(search.keys().await.unwrap(), [12, 123]);
    let queries = db.get_query_log();
    assert_eq!(queries.len(), 1);
    assert!(queries[0].query.contains("notes"));
    db.flush_query_log();

    let invalid = search
        .options(json!({"matchingStrategy": "all"}))
        .options(json!({}));
    for error in [
        invalid.keys().await.unwrap_err(),
        invalid.get().await.err().unwrap(),
        invalid.first().await.err().unwrap(),
        invalid.paginate(1).await.err().unwrap(),
        invalid.simple_paginate(1).await.err().unwrap(),
        invalid.raw().await.unwrap_err(),
        invalid
            .paginate_with(PageOptions::default())
            .await
            .err()
            .unwrap(),
    ] {
        assert!(
            matches!(error, DatabaseError::UnsupportedOperation(message) if message.contains("引擎专用选项")),
            "{error}"
        );
    }
    assert!(db.get_query_log().is_empty());

    let invalid = SearchRelatedNote::search_on(db, "rust")
        .options(json!({"matchingStrategy": "all"}))
        .filter(SearchRelatedNote::title.eq("rust"));
    assert!(matches!(
        invalid.raw().await,
        Err(DatabaseError::InvalidSearch(_))
    ));
    assert!(matches!(
        invalid.keys().await,
        Err(DatabaseError::InvalidSearch(_))
    ));
    assert!(db.get_query_log().is_empty());
    assert_eq!(
        SearchRelatedNote::search_on(db, "rust")
            .options(json!({}))
            .keys()
            .await
            .unwrap(),
        [123, 12]
    );

    for table in ["search_remarks", "search_tenants", "notes"] {
        db.get_schema_builder().drop(table).await.unwrap();
    }
}

#[tokio::test]
async fn sqlite_indexed_search_preserves_scope_and_eager_loading() {
    let db = connection(json!({"driver":"sqlite","database":":memory:"}));
    verify_indexed_search(&db).await;
    seed_notes(&db).await.unwrap();
    assert_eq!(
        DocumentNote::search_on(&db, "Rust").keys().await.unwrap(),
        [12]
    );
    assert_eq!(
        DocumentNote::search_on(&db, " ").keys().await.unwrap(),
        [123, 12, 3]
    );
    assert!(matches!(
        DocumentNote::search_on(&db, "rust")
            .order_by(col("excerpt").asc()).raw().await,
        Err(DatabaseError::InvalidSearch(message)) if message.contains("excerpt")
    ));
}

#[tokio::test]
async fn mysql_indexed_search_preserves_scope_and_eager_loading() {
    let Ok(url) = std::env::var("TEST_SEARCH_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_SEARCH_MYSQL").is_none());
        return;
    };
    let prefix = format!("search_{:x}_", fastrand::u64(..));
    verify_indexed_search(&connection(json!({"url":url,"prefix":prefix}))).await;
}

#[tokio::test]
async fn postgres_indexed_search_preserves_scope_and_eager_loading() {
    if let Some(db) = postgres_search_connection() {
        verify_indexed_search(&db).await;
    }
}

#[tokio::test]
#[should_panic(expected = "搜索 options 需要 JSON 对象")]
async fn model_search_rejects_non_object_options_when_chained() {
    let db = connection(json!({"driver":"sqlite","database":":memory:"}));
    let _ = SearchRelatedNote::search_on(&db, "rust").options(json!(["matchingStrategy"]));
}

#[tokio::test]
async fn typed_search_controls_validate_the_model_field_and_condition_before_sql() {
    use openrust::database::query::Conditions;

    let db = connection(json!({"driver":"sqlite","database":":memory:"}));
    seed_notes(&db).await.unwrap();
    let search = || SearchControls::search_on(&db, "rust");
    let marked = search()
        .when(false, |search| {
            search.filter(SearchControls::title.eq("rust"))
        })
        .when_some(Some(7_i64), |search, group| {
            search.filter(SearchControls::group.eq(group))
        })
        .when_some(None::<i64>, |search, id| {
            search.filter(SearchControls::id.eq(id))
        })
        .filter(None::<Conditions>)
        .filter(SearchControls::deleted_at.is_null())
        .filter(SearchControls::id.is_not_in([3]))
        .latest(SearchControls::group)
        .order_by(SearchControls::id.asc());
    assert_eq!(marked.keys().await.unwrap(), [12, 123]);
    assert_eq!(marked.get().await.unwrap()[1].id, 123);
    assert_eq!(
        search()
            .oldest(SearchControls::group)
            .order_by("id")
            .keys()
            .await
            .unwrap(),
        [4, 12, 123, 5]
    );
    assert_eq!(
        search()
            .filter(SearchControls::deleted_at.is_not_null())
            .first()
            .await
            .unwrap()
            .unwrap()
            .id,
        4
    );
    assert_eq!(
        search()
            .filter(SearchControls::id.is_in([12]))
            .keys()
            .await
            .unwrap(),
        [12]
    );
    db.enable_query_log();
    for (query, expected) in [
        (
            search().filter(SearchControls::title.eq("rust")),
            "#[search(filterable)]",
        ),
        (
            search().order_by(SearchControls::title.desc()),
            "#[search(sortable)]",
        ),
        (
            search().filter(SearchControls::title.contains("rust")),
            "一个字段",
        ),
        (
            search().filter(SearchControls::id.ge(1) & SearchControls::group.eq(7)),
            "一个字段",
        ),
        (
            search().filter(SearchControls::id.eq(SearchControls::group)),
            "一个字段",
        ),
        (
            search().filter(col("foreign_table.id").eq(1_i64)),
            "foreign_table.id",
        ),
        (search().order_by((col("id") * 2_i64).desc()), "模型字段"),
    ] {
        assert!(
            matches!(query.keys().await, Err(DatabaseError::InvalidSearch(message)) if message.contains(expected))
        );
    }
    let invalid = search().filter(SearchControls::title.eq("rust"));
    assert!(matches!(
        invalid.get().await,
        Err(DatabaseError::InvalidSearch(_))
    ));
    assert!(matches!(
        invalid.first().await,
        Err(DatabaseError::InvalidSearch(_))
    ));
    assert!(matches!(
        invalid.paginate(1).await,
        Err(DatabaseError::InvalidSearch(_))
    ));
    assert!(matches!(
        invalid.simple_paginate(1).await,
        Err(DatabaseError::InvalidSearch(_))
    ));
    assert!(matches!(
        invalid.raw().await,
        Err(DatabaseError::InvalidSearch(_))
    ));
    assert!(db.get_query_log().is_empty());
}

#[tokio::test]
async fn model_search_respects_scopes_soft_deletes_and_search_strategies() {
    let db = connection(json!({"driver":"sqlite","database":":memory:"}));
    seed_notes(&db).await.unwrap();
    let rust = Note::search_on(&db, "rust").paginate(1).await.unwrap();
    assert_eq!(rust.total(), 2);
    assert_eq!(rust.items()[0].get_key(), Some(&123.into()));
    let query = Note::search_on(&db, "rust");
    let numbered = query.paginate(1).page(2);
    let simple = query.simple_paginate(1).page(1);
    assert_eq!(query.get().await.unwrap().len(), 2);
    assert_eq!(
        numbered.await.unwrap().items()[0].get_key(),
        Some(&12.into())
    );
    assert!(simple.await.unwrap().has_more_pages());
    let limited = Note::search_on(&db, "rust").limit(0);
    assert!(limited.get().await.unwrap().is_empty());
    assert!(limited.keys().await.unwrap().is_empty());
    assert_eq!(
        limited.first().await.unwrap().unwrap().get_key(),
        Some(&123.into())
    );
    let page = limited
        .paginate_with(PageOptions {
            page: Some(2),
            per_page: Some(1),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(page.total(), 2);
    assert_eq!(page.items()[0].get_key(), Some(&12.into()));
    assert!(
        Note::search_on(&db, "kotlin")
            .first()
            .await
            .unwrap()
            .is_none()
    );
    db.enable_query_log();
    assert!(matches!(
        Note::search_on(&db, "rust").raw().await,
        Err(DatabaseError::UnsupportedOperation(_))
    ));
    assert!(db.get_query_log().is_empty());
    let ordered = Note::search_on(&db, "rust")
        .order_by("id")
        .get()
        .await
        .unwrap();
    assert_eq!(ordered.first().unwrap().get_key(), Some(&12.into()));
    let numeric = Note::search_on(&db, "12").get().await.unwrap();
    assert_eq!(numeric.len(), 1);
    assert_eq!(numeric.first().unwrap().get_key(), Some(&12.into()));
    let archived = Note::search_on(&db, "rust")
        .only_trashed()
        .get()
        .await
        .unwrap();
    assert_eq!(archived.len(), 1);
    assert_eq!(archived.first().unwrap().get_key(), Some(&4.into()));
    assert_eq!(Note::search_on(&db, "  ").get().await.unwrap().len(), 3);
    assert!(
        Note::search_on(&db, "rust")
            .r#where("id", "=", 3)
            .get()
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn full_text_binds_the_search_string_and_rejects_unsupported_dialects() {
    let sqlite = connection(json!({"driver":"sqlite","database":":memory:"}));
    assert!(matches!(
        sqlite
            .table("articles")
            .where_full_text(&["title"], "rust")
            .to_sql(),
        Err(DatabaseError::InvalidQuery(_))
    ));
    let mysql = connection(json!({"driver":"mysql","database":"example","prefix":"app_"}));
    let mut query = mysql
        .table("articles")
        .r#where("published", "=", true)
        .where_nested(|group| {
            group
                .where_full_text(&["articles.title", "articles.body"], "O'Reilly ?")
                .or_where_full_text_with(&["title"], "+rust -draft", FullTextOptions::Boolean)
        });
    assert_eq!(
        query.to_sql().unwrap(),
        "select * from `app_articles` where `published` = ? and (match (`app_articles`.`title`, `app_articles`.`body`) against (? in natural language mode) or match (`title`) against (? in boolean mode))"
    );
    assert_eq!(
        query.get_bindings().unwrap(),
        [true.into(), "O'Reilly ?".into(), "+rust -draft".into()]
    );
    assert!(matches!(
        mysql
            .table("articles")
            .where_full_text(&[], "rust")
            .to_sql(),
        Err(DatabaseError::InvalidQuery(_))
    ));
}

#[tokio::test]
async fn search_expressions_compile_modes_scores_and_bindings() {
    let postgres = connection(json!({"driver":"pgsql","database":"example"}));
    let offset = 2;
    let criteria = Db::search(
        [
            col("p.title"),
            database::raw!("repeat(p.body, {offset})").into(),
        ],
        "rust -java",
    )
    .websearch()
    .language("simple");
    let mut query = postgres
        .table("posts as p")
        .select(("p.id", criteria.relevance().alias("score")))
        .filter(criteria.clone() & col("p.id").gt(1))
        .order_by(criteria);
    let sql = query.to_sql().unwrap();
    assert!(sql.contains("ts_rank(to_tsvector('simple', coalesce(\"p\".\"title\", '')) || to_tsvector('simple', coalesce(repeat(p.body, ?), '')), websearch_to_tsquery('simple', ?))"), "{sql}");
    assert!(
        sql.contains("@@ websearch_to_tsquery('simple', ?)"),
        "{sql}"
    );
    assert!(sql.ends_with("websearch_to_tsquery('simple', ?)) desc"));
    assert_eq!(
        query.get_bindings().unwrap(),
        [
            2.into(),
            "rust -java".into(),
            2.into(),
            "rust -java".into(),
            1.into(),
            2.into(),
            "rust -java".into()
        ]
    );

    for driver in ["mysql", "mariadb"] {
        let mysql = connection(json!({"driver":driver,"database":"example"}));
        let criteria = search(["title", "body"], "rust")
            .language("german")
            .expanded();
        let mut query = mysql
            .table("posts")
            .filter(!criteria.clone())
            .order_by(criteria);
        let match_sql =
            "match (`title`, `body`) against (? in natural language mode with query expansion)";
        assert_eq!(
            query.to_sql().unwrap(),
            format!("select * from `posts` where not ({match_sql}) order by {match_sql} desc")
        );
        assert_eq!(
            query.get_bindings().unwrap(),
            ["rust".into(), "rust".into()]
        );
        assert!(matches!(
            mysql
                .table("posts")
                .filter(search(["body"], "rust").phrase())
                .to_sql(),
            Err(DatabaseError::UnsupportedOperation(_))
        ));
    }
    for criteria in [
        search(["title"], "rust").boolean(),
        search(["title"], "rust").expanded(),
    ] {
        assert!(matches!(
            postgres.table("posts").filter(criteria).to_sql(),
            Err(DatabaseError::UnsupportedOperation(_))
        ));
    }
    for criteria in [
        search([] as [&str; 0], "rust"),
        search(["title"], "rust").language("english'"),
        search(["posts.*"], "rust"),
    ] {
        assert!(matches!(
            postgres.table("posts").filter(criteria).to_sql(),
            Err(DatabaseError::InvalidQuery(_))
        ));
    }
    let sqlite = connection(json!({"driver":"sqlite","database":":memory:"}));
    assert!(matches!(
        sqlite
            .table("posts")
            .filter(search(["title"], "rust"))
            .get_rows()
            .await,
        Err(DatabaseError::UnsupportedOperation(_))
    ));
}

#[tokio::test]
async fn public_search_matches_ranks_and_uses_the_http_consumer() {
    let Ok(driver) = std::env::var("TEST_SEARCH_EXPRESSION_DRIVER") else {
        assert!(std::env::var_os("REQUIRE_SEARCH_EXPRESSION").is_none());
        return;
    };
    let url = std::env::var("TEST_SEARCH_EXPRESSION_URL").unwrap();
    let db = connection(json!({"driver": driver, "url": url}));
    let table = "query_search_articles";
    db.get_schema_builder()
        .create(table, |schema| {
            schema.integer("id").primary();
            schema.string("title", 100);
            schema.text("body").nullable();
            schema.full_text(&["title", "body"], Some("query_search_words"));
        })
        .await
        .unwrap();
    let articles = || db.table(table);
    articles()
        .insert(
            &[
                (
                    1,
                    "Rust databases",
                    Some("Building a query builder in Rust"),
                ),
                (
                    2,
                    "Java databases",
                    Some("Connection pools in Java and Rust"),
                ),
                (3, "Gardening", Some("Growing tomatoes in summer")),
                (
                    4,
                    "Rust tips",
                    Some("Rust ownership Rust lifetimes and Rust traits"),
                ),
                (5, "Weekly digest", None),
            ]
            .map(|(id, title, body)| {
                BTreeMap::from([
                    ("id".into(), id.into()),
                    ("title".into(), title.into()),
                    ("body".into(), body.map_or(Value::Null, Value::from)),
                ])
            }),
        )
        .await
        .unwrap();

    let rust = search(["title", "body"], "rust");
    let matches = articles()
        .filter(rust.clone())
        .order_by(rust.clone())
        .pluck_values("id")
        .await
        .unwrap();
    assert_eq!(matches, [4.into(), 1.into(), 2.into()]);
    let marked = SearchArticle::search_on(&db, "rust")
        .filter(SearchArticle::id.ge(2))
        .order_by(SearchArticle::id.desc());
    assert_eq!(marked.keys().await.unwrap(), [4, 2]);
    let scores = articles()
        .select([rust.relevance().alias("score")])
        .filter(rust.clone())
        .order_by(rust)
        .pluck_values("score")
        .await
        .unwrap();
    let scores = scores
        .into_iter()
        .map(f64::decode_query_value)
        .collect::<DatabaseResult<Vec<_>>>()
        .unwrap();
    assert!(scores.windows(2).all(|pair| pair[0] > pair[1]));
    assert_eq!(
        articles()
            .filter(search(["title", "body"], "digest"))
            .pluck_values("id")
            .await
            .unwrap(),
        [5.into()]
    );
    assert_eq!(
        articles()
            .where_full_text(&["title", "body"], "digest")
            .pluck_values("id")
            .await
            .unwrap(),
        [5.into()]
    );
    if driver == "pgsql" {
        let mut tx = db.begin_transaction().await.unwrap();
        tx.statement("set local enable_seqscan = off", &[])
            .await
            .unwrap();
        let mut query = tx
            .table(table)
            .filter(search(["title", "body"], "rust -java").websearch());
        let sql = format!("explain {}", query.to_sql().unwrap());
        let bindings = query.get_bindings().unwrap();
        let plan = tx.select(&sql, &bindings).await.unwrap();
        assert!(plan.iter().any(|row| matches!(row.get_at(0), Some(Value::Text(line)) if line.contains("Bitmap Index Scan on query_search_words"))), "{plan:?}");
        assert_eq!(
            tx.table(table)
                .filter(search(["title", "body"], "rust -java").websearch())
                .order_by("id")
                .pluck_values("id")
                .await
                .unwrap(),
            [1.into(), 4.into()]
        );
        tx.roll_back(None).await.unwrap();
        let phrase = search(["title", "body"], "query builder").phrase();
        assert_eq!(
            articles().filter(phrase).pluck_values("id").await.unwrap(),
            [1.into()]
        );
    } else {
        let boolean = search(["title", "body"], "+rust -java").boolean();
        assert_eq!(
            articles()
                .filter(boolean)
                .order_by("id")
                .pluck_values("id")
                .await
                .unwrap(),
            [1.into(), 4.into()]
        );
        let expanded = search(["title", "body"], "tomatoes").expanded();
        assert!(
            articles()
                .filter(expanded & col("id").eq(3))
                .exists()
                .await
                .unwrap()
        );
    }

    async fn ranked() -> Result<ResponseJson<Vec<i64>>, HttpError> {
        let criteria = search(
            [SearchArticle::title.expr(), SearchArticle::body.expr()],
            "rust",
        );
        let ids = SearchArticle::query()
            .from("query_search_articles as ranked")
            .filter(criteria.clone())
            .order_by(criteria)
            .pluck(SearchArticle::id)
            .await?;
        Ok(ResponseJson(ids))
    }

    async fn declared() -> Result<ResponseJson<Json>, HttpError> {
        let query = SearchArticle::search("  rust  ");
        let page = query.paginate(2).await?;
        let sorted = SearchArticle::search("rust")
            .order_by(SearchArticle::id.asc())
            .keys()
            .await?;
        Ok(ResponseJson(json!({
            "index": Index::of::<SearchArticle>().name,
            "total": page.total(),
            "ranked": query.keys().await?,
            "paged": page.items().iter().map(|article| article.id).collect::<Vec<_>>(),
            "sorted": sorted,
        })))
    }

    async fn mixed() -> Result<ResponseJson<Json>, HttpError> {
        let query = MixedSearchArticle::search("runs")?
            .filter(MixedSearchArticle::id.ne(3_i64))
            .order_by(MixedSearchArticle::id.asc());
        let page = query.paginate(2).page(2).await?;
        Ok(ResponseJson(json!({
            "total": page.total(),
            "keys": query.keys().await?,
            "page": page.items().iter().map(|article| article.id).collect::<Vec<_>>(),
        })))
    }

    if driver == "pgsql" {
        seed_mixed_search_articles(&db).await;
    }
    let root = tempfile::tempdir().unwrap();
    let configuration = json!({
        "app": {"env":"testing", "locale":"en", "debug":true},
        "database": {"default":"search", "connections":{"search":{"driver":driver,"url":url}}},
        "search": {"prefix":"example_"},
    });
    std::fs::write(
        root.path().join("search-settings.json"),
        configuration.to_string(),
    )
    .unwrap();
    let mut app = Application::configure_at(root.path().into())
        .with_config(|root, _| {
            let bytes = std::fs::read(root.join("search-settings.json")).unwrap();
            Ok(serde_json::from_slice(&bytes).unwrap())
        })
        .with_route_files(Routing::default().api(|router: &mut Router| {
            router.get("/indexed-articles", ranked);
            router.get("/declared-search", declared);
            router.get("/mixed-search", mixed);
            Ok(())
        }))
        .create();
    app.boot().await.unwrap();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let kernel = Arc::new(kernel);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/api", listener.local_addr().unwrap());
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
    let response = client
        .get(format!("{url}/indexed-articles"))
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body: Json = response.json().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body, json!([4, 1, 2]));
    let response = client
        .get(format!("{url}/declared-search"))
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body: Json = response.json().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body,
        json!({"index":"example_ranked_articles", "total":3, "ranked":[4,1,2], "paged":[4,1], "sorted":[1,2,4]})
    );
    if driver == "pgsql" {
        let response = client
            .get(format!("{url}/mixed-search"))
            .send()
            .await
            .unwrap();
        let status = response.status();
        let body: Json = response.json().await.unwrap();
        assert_eq!(status, 200, "{body}");
        assert_eq!(body, json!({"total":3, "keys":[1,2,4], "page":[4]}));
        db.get_schema_builder().drop("articles").await.unwrap();
    }
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    db.get_schema_builder().drop(table).await.unwrap();
}

#[tokio::test]
async fn mysql_indexes_queries_pages_updates_and_deletes_searchable_rows() {
    let Ok(url) = std::env::var("TEST_SEARCH_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_SEARCH_MYSQL").is_none());
        return;
    };
    let prefix = format!("search_{:x}_", fastrand::u64(..));
    let db = connection(json!({"url":url,"prefix":prefix}));
    let table = "articles";
    let mut schema = db.get_schema_builder();
    schema
        .create(table, |definition| {
            definition.id();
            definition.string("title", 150);
            definition.text("body");
            definition.string("slug", 80).default("");
            definition.full_text(&["title", "body"], None);
        })
        .await
        .unwrap();
    let row = |title: &str, body: &str| {
        BTreeMap::from([("title".into(), title.into()), ("body".into(), body.into())])
    };
    db.table(table)
        .insert(&[
            row("Orchid framework", "full text search foundation"),
            row("Orchid cookbook", "image tutorial"),
            row("Organic gardening", "plant guide"),
        ])
        .await
        .unwrap();

    let page = db
        .table(table)
        .where_full_text(&["title", "body"], "orchid")
        .order_by_column("id", "asc")
        .paginate_with(PageOptions {
            per_page: Some(1),
            page: Some(2),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(page.total(), 2);
    assert_eq!(
        page.items()[0].get("title"),
        Some(&Value::from("Orchid cookbook"))
    );
    let mut model_query = Article::query_on(&db);
    model_query.where_full_text(&["title", "body"], "orchid");
    let article = model_query
        .order_by_column("id", "asc")
        .first()
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        article.get_attribute("title"),
        Some(&Value::from("Orchid framework"))
    );

    db.table(table)
        .r#where("title", "=", "Orchid cookbook")
        .update(BTreeMap::from([("slug".into(), "oxide-guide".into())]))
        .await
        .unwrap();
    let page = Article::search_on(&db, "orchid")
        .r#where("id", ">", 1)
        .order_by("id")
        .paginate(1)
        .await
        .unwrap();
    assert_eq!(page.total(), 1);
    assert_eq!(
        page.items()[0].get_attribute("title"),
        Some(&Value::from("Orchid cookbook"))
    );
    let simple = Article::search_on(&db, "orchid")
        .order_by("id")
        .simple_paginate(1)
        .page(2)
        .await
        .unwrap();
    assert_eq!(
        simple.items()[0].get_attribute("title"),
        Some(&Value::from("Orchid cookbook"))
    );
    assert!(!simple.has_more_pages());
    let limited = Article::search_on(&db, "orchid").order_by("id").limit(1);
    assert_eq!(limited.keys().await.unwrap(), [1]);
    assert_eq!(limited.get().await.unwrap().len(), 1);
    assert_eq!(
        limited
            .first()
            .await
            .unwrap()
            .unwrap()
            .get_attribute("title"),
        Some(&Value::from("Orchid framework"))
    );
    assert_eq!(limited.paginate(1).page(2).await.unwrap().total(), 2);
    assert_eq!(
        Article::search_on(&db, "oxide").get().await.unwrap().len(),
        1
    );
    let boolean = db
        .table(table)
        .where_full_text_with(
            &["title", "body"],
            "+orchid -cookbook",
            FullTextOptions::Boolean,
        )
        .get_rows()
        .await
        .unwrap();
    assert_eq!(boolean.len(), 1);
    assert_eq!(
        boolean[0].get("title"),
        Some(&Value::from("Orchid framework"))
    );
    assert!(
        !db.table(table)
            .where_full_text_with(
                &["title", "body"],
                "orchid",
                FullTextOptions::QueryExpansion
            )
            .get_rows()
            .await
            .unwrap()
            .is_empty()
    );

    let mut locker = db.begin_transaction().await.unwrap();
    locker
        .table(table)
        .r#where("title", "=", "Organic gardening")
        .update(BTreeMap::from([("body".into(), "temporary draft".into())]))
        .await
        .unwrap();
    let (release, released) = tokio::sync::oneshot::channel();
    let release = Arc::new(std::sync::Mutex::new(Some(release)));
    let locker = tokio::spawn(async move {
        released.await.unwrap();
        locker.roll_back(None).await.unwrap();
    });
    let attempts = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    db.transaction_boxed(
        |transaction| {
            let release = release.clone();
            let attempts = attempts.clone();
            Box::pin(async move {
                let attempt = attempts.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                transaction
                    .unprepared("SET SESSION innodb_lock_wait_timeout = 1")
                    .await?;
                let result = transaction
                    .table(table)
                    .r#where("title", "=", "Organic gardening")
                    .update(BTreeMap::from([("body".into(), "orchid example".into())]))
                    .await;
                if attempt == 0 {
                    release.lock().unwrap().take().unwrap().send(()).unwrap();
                    assert!(result.is_err(), "the held row should force a lock timeout");
                }
                result
            })
        },
        2,
    )
    .await
    .unwrap();
    locker.await.unwrap();
    assert_eq!(attempts.load(std::sync::atomic::Ordering::SeqCst), 2);
    assert_eq!(
        db.table(table)
            .where_full_text(&["title", "body"], "orchid")
            .get_rows()
            .await
            .unwrap()
            .len(),
        3
    );
    db.table(table)
        .r#where("title", "=", "Orchid cookbook")
        .delete()
        .await
        .unwrap();
    assert_eq!(
        db.table(table)
            .where_full_text(&["title", "body"], "orchid")
            .get_rows()
            .await
            .unwrap()
            .len(),
        2
    );
    schema.drop_if_exists(table).await.unwrap();
}

#[tokio::test]
async fn model_search_paginates_through_the_http_entry_point() {
    use axum::{Router, extract::State};
    use openrust::{
        contracts::{container::Container as _, foundation::Application as _, http::Kernel as _},
        foundation::{Application, configuration::Routing, http::Kernel},
        http::{HttpError, HttpFuture, Request, Response, StatusCode, client::Factory},
        support::facades::Route,
    };

    fn endpoint(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async move {
            let term = request
                .query(Some("q"))?
                .and_then(|value| value.as_str().map(str::to_owned))
                .ok_or(HttpError::InvalidRequest)?;
            let internal = |source: DatabaseError| HttpError::Internal {
                source: Box::new(source),
            };
            let note_id = |note: Note| match note.get_key() {
                Some(Value::Integer(id)) => *id,
                _ => panic!("expected integer key"),
            };
            let query = Note::search(&term).map_err(internal)?;
            let mode = request.query(Some("mode"))?;
            let page = match mode.as_ref().and_then(Json::as_str) {
                Some("simple") => {
                    let page = query
                        .limit(1)
                        .simple_paginate(1)
                        .page_name("result_page")
                        .await
                        .map_err(internal)?;
                    json!(page.map(note_id))
                }
                Some("explicit") => {
                    let page = query
                        .limit(1)
                        .paginate(1)
                        .page_name("result_page")
                        .page(1)
                        .await
                        .map_err(internal)?;
                    json!(page.map(note_id))
                }
                Some("keys") => json!(query.limit(1).keys().await.map_err(internal)?),
                Some("first") => json!(query.first().await.map_err(internal)?.map(note_id)),
                Some("limited") => json!(
                    query
                        .limit(1)
                        .get()
                        .await
                        .map_err(internal)?
                        .into_iter()
                        .map(note_id)
                        .collect::<Vec<_>>()
                ),
                Some("typed-controls") => json!(
                    SearchControls::search(&term)
                        .map_err(internal)?
                        .when(true, |search| search
                            .filter(SearchControls::deleted_at.is_null()))
                        .when_some(Some(7_i64), |search, group| search
                            .filter(SearchControls::group.eq(group)))
                        .order_by(SearchControls::id.asc())
                        .keys()
                        .await
                        .map_err(internal)?
                ),
                Some("invalid-typed-controls") => {
                    let query = SearchControls::search(&term)
                        .map_err(internal)?
                        .filter(SearchControls::title.eq("rust"));
                    let _ = query.paginate(1).await.map_err(internal)?;
                    unreachable!("不可筛选字段应在执行 SQL 前被拒绝");
                }
                Some("eager") => {
                    let page = SearchRelatedNote::search(&term)
                        .map_err(internal)?
                        .with(SearchRelatedNote::remarks)
                        .order_by(SearchRelatedNote::id.asc())
                        .options(json!({}))
                        .paginate(1)
                        .await
                        .map_err(internal)?;
                    json!(page.map(|note| json!({
                        "id": note.id,
                        "tenant": note.tenant.label,
                        "remarks": note.remarks.iter().map(|remark| &remark.label).collect::<Vec<_>>(),
                    })))
                }
                Some("engine-options") => {
                    let _ = query
                        .options(json!({"matchingStrategy": "all"}))
                        .paginate(1)
                        .await
                        .map_err(internal)?;
                    unreachable!("引擎选项应在执行 SQL 前被拒绝");
                }
                Some("declared-document") => {
                    let query = DocumentNote::search(&term).order_by(DocumentNote::tenant_id.asc());
                    let page = query.simple_paginate(2).await.map_err(internal)?;
                    json!(
                        page.items()
                            .iter()
                            .map(|note| {
                                let document = note.__document();
                                json!({"key": document.key, "fields": document.fields})
                            })
                            .collect::<Vec<_>>()
                    )
                }
                Some("invalid-document-field") => {
                    let _ = DocumentNote::search(&term)
                        .filter(col("excerpt").is_null())
                        .get()
                        .await
                        .map_err(internal)?;
                    unreachable!("文档字段必须能映射数据库列");
                }
                Some("document-without-column") => {
                    let _ = ExternalNote::search(&term).keys().await.map_err(internal)?;
                    unreachable!("数据库模式需要一个映射到数据库列的搜索文本字段");
                }
                Some("keys_error") => json!(
                    query
                        .r#where("notes.missing_search_column", "=", 1)
                        .keys()
                        .await
                        .map_err(internal)?
                ),
                Some("failure") => {
                    query
                        .r#where("notes.missing_search_column", "=", 1)
                        .paginate(1)
                        .await
                        .map_err(internal)?;
                    unreachable!("查询应在执行时返回数据库错误");
                }
                _ => json!(query.paginate(1).await.map_err(internal)?.map(note_id)),
            };
            Response::json(StatusCode::OK, page)
        })
    }

    async fn transport(
        State(kernel): State<Arc<Kernel>>,
        request: axum::extract::Request,
    ) -> axum::response::Response {
        kernel.handle_transport(request).await
    }

    let app = Application::configure_at(std::env::temp_dir())
        .with_config(|_, _| {
            Ok(BTreeMap::from([
                (
                    "app".into(),
                    json!({"locale": "en", "fallback_locale": "en"}),
                ),
                (
                    "database".into(),
                    json!({
                        "default": "test",
                        "connections": {"test": {"driver":"sqlite","database":":memory:"}}
                    }),
                ),
            ]))
        })
        .with_route_files(Routing::default().web(|| {
            Route::get("/search", endpoint)?;
            Ok(())
        }))
        .create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let db = kernel
        .get_application()
        .container()
        .make::<DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap();
    seed_notes(&db).await.unwrap();
    seed_search_relations(&db).await.unwrap();
    db.enable_query_log();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = Router::new()
        .fallback(transport)
        .with_state(Arc::new(kernel));
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let client = Factory::new().unwrap();
    let get = |path: &str, status: u16| {
        let url = format!("http://{address}{path}");
        let client = &client;
        async move {
            let response = client
                .pending_request()
                .accept_json()
                .get(&url)
                .await
                .unwrap();
            assert_eq!(
                response.status(),
                status,
                "{}",
                String::from_utf8_lossy(&response.body().unwrap())
            );
            response.json::<Json>().unwrap()
        }
    };
    let page = get("/search?q=rust&page=2", 200).await;
    assert_eq!(page["total"], 2);
    assert_eq!(page["current_page"], 2);
    assert_eq!(page["data"], json!([12]));
    assert_eq!(page["prev_page_url"], "/search?q=rust&page=1");
    assert!(
        db.get_query_log()
            .iter()
            .any(|entry| entry.query.contains("count("))
    );
    db.flush_query_log();
    let simple = get(
        "/search?q=rust&mode=simple&tag=a&tag=b&result_page=1&result_page=9",
        200,
    )
    .await;
    assert_eq!(simple["data"], json!([123]));
    assert!(simple.get("total").is_none());
    let queries = db.get_query_log();
    assert_eq!(queries.len(), 1);
    assert!(!queries[0].query.contains("count("));
    assert_eq!(
        simple["next_page_url"],
        "/search?q=rust&mode=simple&tag=a&tag=b&result_page=2"
    );
    let next = get(simple["next_page_url"].as_str().unwrap(), 200).await;
    assert_eq!(next["data"], json!([12]));
    assert!(next["next_page_url"].is_null());
    let explicit = get("/search?q=rust&mode=explicit&result_page=9", 200).await;
    assert_eq!(explicit["data"], json!([123]));
    assert_eq!(explicit["current_page"], 1);
    assert_eq!(explicit["total"], 2);
    assert_eq!(
        explicit["next_page_url"],
        "/search?q=rust&mode=explicit&result_page=2"
    );
    let empty = get("/search?q=rust&page=9", 200).await;
    assert_eq!(empty["data"], json!([]));
    assert_eq!(empty["total"], 2);
    db.flush_query_log();
    assert_eq!(get("/search?q=rust&mode=keys", 200).await, json!([123]));
    let key_queries = db.get_query_log();
    assert_eq!(key_queries.len(), 1);
    assert!(
        key_queries[0]
            .query
            .starts_with("select \"notes\".\"id\" from ")
    );
    assert_eq!(get("/search?q=rust&mode=limited", 200).await, json!([123]));
    assert_eq!(get("/search?q=rust&mode=first", 200).await, json!(123));
    assert_eq!(get("/search?q=kotlin&mode=first", 200).await, Json::Null);
    assert_eq!(
        get("/search?q=rust&mode=typed-controls", 200).await,
        json!([12, 123])
    );
    db.flush_query_log();
    get("/search?q=rust&mode=invalid-typed-controls", 500).await;
    assert!(db.get_query_log().is_empty());
    let related = get("/search?q=rust&mode=eager", 200).await;
    assert_eq!(related["total"], 2);
    assert_eq!(
        related["data"],
        json!([{"id": 12, "tenant": "Public", "remarks": ["Reviewed"]}])
    );
    let related = get(related["next_page_url"].as_str().unwrap(), 200).await;
    assert_eq!(
        related["data"],
        json!([{"id": 123, "tenant": "Public", "remarks": []}])
    );
    db.flush_query_log();
    get("/search?q=rust&mode=engine-options", 500).await;
    assert!(db.get_query_log().is_empty());
    let document = get("/search?q=%20Rust%20&mode=declared-document", 200).await;
    assert_eq!(
        document,
        json!([{"key":12, "fields":{"title":"Rust cookbook", "tenant_id":7, "excerpt":null, "external_text":"external/guide"}}])
    );
    assert_eq!(
        get("/search?q=%25&mode=declared-document", 200).await,
        json!([])
    );
    db.flush_query_log();
    get("/search?q=rust&mode=invalid-document-field", 500).await;
    get("/search?q=rust&mode=document-without-column", 500).await;
    assert!(db.get_query_log().is_empty());
    get("/search?q=rust&mode=keys_error", 500).await;
    get("/search?q=rust&mode=failure", 500).await;
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

fn postgres_search_connection() -> Option<Connection> {
    match std::env::var("TEST_SEARCH_POSTGRES_URL") {
        Ok(url) => Some(connection(json!({
            "url": url,
            "prefix": format!("search_{:x}_", fastrand::u64(..)),
            "prefix_indexes": true,
        }))),
        Err(_) => {
            assert!(std::env::var_os("REQUIRE_SEARCH_POSTGRES").is_none());
            None
        }
    }
}

async fn postgres_articles(db: &Connection) {
    db.get_schema_builder()
        .create("articles", |table| {
            table.id();
            table.string("title", 100);
            table.text("body");
            table.string("slug", 80).default("");
            table
                .full_text(&["title", "body"], None)
                .language("english");
        })
        .await
        .unwrap();
    for (id, title, body) in [
        (1, "Running", "running running safely"),
        (2, "Training", "running safely outdoors"),
        (3, "Fitness", "running safely indoors"),
        (4, "Gardening", "water plants"),
    ] {
        let generated = db
            .table("articles")
            .insert_get_id_untyped(BTreeMap::from([
                ("title".into(), title.into()),
                ("body".into(), body.into()),
            ]))
            .await
            .unwrap();
        assert_eq!(generated, id.into());
    }
}

async fn seed_mixed_search_articles(db: &Connection) {
    postgres_articles(db).await;
    let scope_excluded = BTreeMap::from([
        ("title".into(), "Running".into()),
        ("body".into(), "running".into()),
        ("slug".into(), "runs-hidden".into()),
    ]);
    db.table("articles")
        .insert(&[scope_excluded])
        .await
        .unwrap();
    db.table("articles")
        .filter(col("id").eq(2_i64))
        .update(BTreeMap::from([("slug".into(), "runs-both".into())]))
        .await
        .unwrap();
    db.table("articles")
        .filter(col("id").eq(4_i64))
        .update(BTreeMap::from([("slug".into(), "runs-prefix".into())]))
        .await
        .unwrap();
}

#[tokio::test]
async fn postgres_mixed_model_search_uses_full_text_gin() {
    let Some(db) = postgres_search_connection() else {
        return;
    };
    seed_mixed_search_articles(&db).await;
    let build = || {
        MixedSearchArticle::search_on(&db, "runs")
            .filter(MixedSearchArticle::id.ne(3_i64))
            .order_by(MixedSearchArticle::id.asc())
    };
    assert_eq!(build().keys().await.unwrap(), [1, 2, 4]);
    let page = build().paginate(2).page(2).await.unwrap();
    assert_eq!(page.total(), 3);
    assert_eq!(page.items()[0].id, 4);

    let mut query = build().into_query().to_base().unwrap();
    let sql = format!("explain {}", query.to_sql().unwrap());
    let bindings = query.get_bindings().unwrap();
    let mut transaction = db.begin_transaction().await.unwrap();
    transaction
        .statement("set local enable_seqscan = off", &[])
        .await
        .unwrap();
    let plan = transaction.select(&sql, &bindings).await.unwrap();
    transaction.roll_back(None).await.unwrap();
    assert!(
        plan.iter().any(|row| matches!(
            row.get_at(0),
            Some(Value::Text(line))
                if line.contains("Bitmap Index Scan") && line.contains("title_body_fulltext")
        )),
        "{sql}\n{plan:?}"
    );

    db.get_schema_builder().drop("articles").await.unwrap();
}

#[tokio::test]
async fn postgres_uses_gin_and_ranks_before_pagination() {
    use openrust::database::{query::PostgresFullTextMode, schema::Blueprint};

    let Some(db) = postgres_search_connection() else {
        return;
    };
    postgres_articles(&db).await;
    assert!(db.get_schema_builder().has_table("articles").await.unwrap());
    let prefix = db.get_table_prefix();
    let mut transaction = db.begin_transaction().await.unwrap();
    transaction
        .statement("set local enable_seqscan = off", &[])
        .await
        .unwrap();
    let mut query = transaction
        .table("articles")
        .where_full_text(&["title", "body"], "runs");
    let sql = format!("explain {}", query.to_sql().unwrap());
    let bindings = query.get_bindings().unwrap();
    let plan = transaction.select(&sql, &bindings).await.unwrap();
    assert!(
        plan.iter().any(|row| matches!(
            row.get_at(0),
            Some(Value::Text(line)) if line.contains("Bitmap Index Scan")
        )),
        "{plan:?}"
    );
    transaction.roll_back(None).await.unwrap();

    let mut query = db
        .table("articles")
        .where_full_text(&["title", "body"], "runs");
    assert!(!query.to_sql().unwrap().contains("order by"));
    assert_eq!(query.count_column("*").await.unwrap(), 3);
    let get_ids = |page| {
        let db = &db;
        async move {
            let result = Article::search_on(db, "runs")
                .paginate(1)
                .page(page)
                .await
                .unwrap();
            assert_eq!(result.total(), 3);
            result.items()[0].get_attribute("id").unwrap().clone()
        }
    };
    assert_eq!(get_ids(1).await, 1.into());
    assert_eq!(get_ids(2).await, 3.into());
    assert_eq!(get_ids(3).await, 2.into());
    let limited = Article::search_on(&db, "runs").limit(2);
    assert_eq!(limited.keys().await.unwrap(), [1, 3]);
    assert_eq!(
        limited.first().await.unwrap().unwrap().get_key(),
        Some(&1.into())
    );
    assert_eq!(limited.paginate(1).page(3).await.unwrap().total(), 3);
    let explicit = Article::search_on(&db, "runs")
        .order_by("id")
        .get()
        .await
        .unwrap();
    assert_eq!(explicit[1].get_attribute("id"), Some(&2.into()));

    let options = |mode| FullTextOptions::Postgres {
        language: "english",
        mode,
        vector: false,
    };
    for (mode, term, expected) in [
        (PostgresFullTextMode::Phrase, "running safely", 3),
        (PostgresFullTextMode::WebSearch, "running -indoors", 2),
        (PostgresFullTextMode::Raw, "run & indoors", 1),
    ] {
        assert_eq!(
            db.table("articles")
                .where_full_text_with(&["title", "body"], term, options(mode))
                .count_column("*")
                .await
                .unwrap(),
            expected
        );
    }

    db.get_schema_builder()
        .table("articles", |table: &mut Blueprint| {
            table
                .full_text(&["body"], Some("article_body_simple"))
                .language("simple");
        })
        .await
        .unwrap();
    let simple = FullTextOptions::Postgres {
        language: "simple",
        mode: PostgresFullTextMode::Plain,
        vector: false,
    };
    assert_eq!(
        db.table("articles")
            .where_full_text_with(&["body"], "running", simple)
            .count_column("*")
            .await
            .unwrap(),
        3
    );
    assert_eq!(
        db.table("articles")
            .where_full_text_with(&["body"], "runs", simple)
            .count_column("*")
            .await
            .unwrap(),
        0
    );
    assert!(db.select("select indexdef from pg_indexes where tablename = ?",
        &[format!("{prefix}articles").into()]).await.unwrap().iter().any(|row| matches!(
            row.get_at(0),
            Some(Value::Text(sql)) if sql.contains("USING gin") && sql.contains("'simple'::regconfig")
    )));
    let mut schema = db.get_schema_builder();
    assert!(
        schema
            .has_index("articles", "article_body_simple")
            .await
            .unwrap()
    );
    schema
        .table("articles", |table| {
            table.drop_full_text("article_body_simple")
        })
        .await
        .unwrap();
    assert!(
        !schema
            .has_index("articles", "article_body_simple")
            .await
            .unwrap()
    );
    schema
        .table("articles", |table| {
            table
                .tsvector("search_terms")
                .stored_as("to_tsvector('english', body)");
            table
                .index(&["search_terms"], Some("article_search_terms"))
                .algorithm("gin");
        })
        .await
        .unwrap();
    let column = schema
        .get_column("articles", "search_terms")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(column.type_name, "tsvector");
    assert!(
        schema
            .has_index("articles", "article_search_terms")
            .await
            .unwrap()
    );
    let stored = FullTextOptions::Postgres {
        language: "english",
        mode: PostgresFullTextMode::Plain,
        vector: true,
    };
    let stored_rows = db
        .table("articles")
        .select_raw(
            "search_terms, tsvectorsend(search_terms) as expected, null::tsvector as missing",
            vec![],
        )
        .where_full_text_with(&["search_terms"], "runs", stored)
        .get_rows()
        .await
        .unwrap();
    assert_eq!(stored_rows.len(), 3);
    for row in &stored_rows {
        let terms = row.get("search_terms");
        assert!(matches!(terms, Some(Value::Bytes(bytes)) if !bytes.is_empty()));
        assert_eq!(terms, row.get("expected"));
        assert_eq!(row.get("missing"), Some(&Value::Null));
    }
    schema.drop_if_exists("articles").await.unwrap();
}

#[tokio::test]
async fn postgres_search_reflects_commit_rollback_and_serialization_retry() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let Some(db) = postgres_search_connection() else {
        return;
    };
    postgres_articles(&db).await;

    async fn count(db: &Connection, term: &str) -> DatabaseResult<u64> {
        db.table("articles")
            .where_full_text(&["title", "body"], term)
            .count_column("*")
            .await
    }

    let mut update = db.begin_transaction().await.unwrap();
    assert_eq!(
        update
            .table("articles")
            .r#where("id", "=", 1)
            .update(BTreeMap::from([
                ("title".into(), "Archives".into()),
                ("body".into(), "historical research".into()),
            ]))
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        update
            .table("articles")
            .where_full_text(&["title", "body"], "archives")
            .count_column("*")
            .await
            .unwrap(),
        1
    );
    assert_eq!(count(&db, "archives").await.unwrap(), 0);
    assert_eq!(count(&db, "runs").await.unwrap(), 3);
    let commits = Arc::new(AtomicUsize::new(0));
    let observed = commits.clone();
    let reader = db.clone();
    update
        .after_commit_boxed(move || {
            Box::pin(async move {
                assert_eq!(count(&reader, "archives").await?, 1);
                assert_eq!(count(&reader, "runs").await?, 2);
                observed.fetch_add(1, Ordering::Relaxed);
                Ok(())
            })
        })
        .unwrap();
    update.commit().await.unwrap();
    assert_eq!(commits.load(Ordering::Relaxed), 1);

    for commit in [false, true] {
        let mut delete = db.begin_transaction().await.unwrap();
        assert_eq!(
            delete
                .table("articles")
                .r#where("id", "=", 1)
                .delete()
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            delete
                .table("articles")
                .where_full_text(&["title", "body"], "archives")
                .count_column("*")
                .await
                .unwrap(),
            0
        );
        assert_eq!(count(&db, "archives").await.unwrap(), 1);
        if commit {
            delete.commit().await.unwrap();
        } else {
            delete.roll_back(None).await.unwrap();
        }
        assert_eq!(count(&db, "archives").await.unwrap(), u64::from(!commit));
    }

    let retries = AtomicUsize::new(0);
    let reader = db.clone();
    let attempts = &retries;
    db.transaction_boxed(
        |writer| {
            let attempt = attempts.fetch_add(1, Ordering::Relaxed);
            let reader = reader.clone();
            Box::pin(async move {
                writer
                    .statement("set transaction isolation level repeatable read", &[])
                    .await?;
                assert_eq!(
                    writer
                        .table("articles")
                        .r#where("id", "=", 2)
                        .count_column("*")
                        .await?,
                    1
                );
                if attempt == 0 {
                    // 普通查询在当前任务内会加入事务，另起任务模拟独立的并发写入。
                    let updated = tokio::spawn(async move {
                        reader
                            .table("articles")
                            .r#where("id", "=", 2)
                            .update(BTreeMap::from([(
                                "body".into(),
                                "orbital telescope".into(),
                            )]))
                            .await
                    })
                    .await
                    .unwrap()?;
                    assert_eq!(updated, 1);
                }
                assert_eq!(
                    writer
                        .table("articles")
                        .r#where("id", "=", 2)
                        .update(BTreeMap::from([(
                            "body".into(),
                            "astronomical observatory".into()
                        ),]))
                        .await?,
                    1
                );
                Ok(())
            })
        },
        2,
    )
    .await
    .unwrap();
    assert_eq!(retries.load(Ordering::Relaxed), 2);
    assert_eq!(count(&db, "observatory").await.unwrap(), 1);
    assert_eq!(count(&db, "telescope").await.unwrap(), 0);
    assert_eq!(count(&db, "runs").await.unwrap(), 1);
    db.get_schema_builder()
        .drop_if_exists("articles")
        .await
        .unwrap();
}

#[tokio::test]
async fn postgres_retries_a_deadlock_before_publishing_index_updates() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::sync::Barrier;

    let Some(db) = postgres_search_connection() else {
        return;
    };
    postgres_articles(&db).await;
    let barrier = Arc::new(Barrier::new(2));
    let attempts = AtomicUsize::new(0);
    let run = |first: i64, second: i64, term: &'static str| {
        let db = &db;
        let barrier = barrier.clone();
        let attempts = &attempts;
        async move {
            let mut initial_attempt = true;
            db.transaction_boxed(
                |tx| {
                    let initial = std::mem::replace(&mut initial_attempt, false);
                    attempts.fetch_add(1, Ordering::Relaxed);
                    let barrier = barrier.clone();
                    Box::pin(async move {
                        tx.table("articles")
                            .r#where("id", "=", first)
                            .update(BTreeMap::from([("body".into(), term.into())]))
                            .await?;
                        if initial {
                            barrier.wait().await;
                        }
                        tx.table("articles")
                            .r#where("id", "=", second)
                            .update(BTreeMap::from([("body".into(), term.into())]))
                            .await?;
                        Ok(())
                    })
                },
                2,
            )
            .await
        }
    };
    let (left, right) = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        tokio::join!(run(1, 2, "zephyr"), run(2, 1, "monsoon"))
    })
    .await
    .unwrap();
    left.unwrap();
    right.unwrap();
    assert_eq!(attempts.load(Ordering::Relaxed), 3);
    let first = Article::search_on(&db, "zephyr").get().await.unwrap().len();
    let second = Article::search_on(&db, "monsoon")
        .get()
        .await
        .unwrap()
        .len();
    assert!(matches!((first, second), (0, 2) | (2, 0)));
    db.get_schema_builder()
        .drop_if_exists("articles")
        .await
        .unwrap();
}
