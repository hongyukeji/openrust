use super::{Engine, SearchResults};
use crate::{Builder, Error, Result, ScoutFuture, SearchEmbedding, Searchable};
use openrust::{
    database::{
        DatabaseError, Value,
        eloquent::{Builder as ModelQuery, Collection, ModelKeyType, SearchColumn},
        query::{
            Conditions, FullTextOptions, PostgresFullTextMode, Values, Vector, any, col,
            grammars::Grammar,
        },
    },
    pagination::{PaginatorOptions, SimplePaginator},
    search::{DATABASE_VECTOR_CANDIDATES, embed_on, fuse_rankings, require_vector_connection},
};

/// 通过模型数据库直接检索文本和向量。
#[derive(Default)]
pub struct DatabaseEngine;

struct TextOptions<'a> {
    full_text: FullTextOptions,
    cover_density: bool,
    trigram: Vec<&'a str>,
    blend: bool,
}

impl<'a> TextOptions<'a> {
    fn resolve<M: Searchable>(builder: &'a Builder<M>, driver: &str) -> Result<Self> {
        let invalid =
            |key: &str| Error::InvalidConfiguration(format!("Scout 全文选项 `{key}` 的值无效"));
        let value = |key: &str| builder.options.get(key).filter(|value| !value.is_null());
        let string = |key: &str| {
            value(key)
                .map(|value| value.as_str().ok_or_else(|| invalid(key)))
                .transpose()
        };
        let boolean = |key: &str| {
            value(key)
                .map(|value| value.as_bool().ok_or_else(|| invalid(key)))
                .transpose()
        };
        let defaults = M::database_full_text_options();
        let mut options = Self {
            full_text: defaults,
            cover_density: false,
            trigram: Vec::new(),
            blend: false,
        };
        if driver == "pgsql" {
            let (mut language, mut mode, mut vector) = match defaults {
                FullTextOptions::Postgres {
                    language,
                    mode,
                    vector,
                } => (language, mode, vector),
                _ => ("english", PostgresFullTextMode::Plain, false),
            };
            if let Some(name) = string("language")? {
                language = Grammar::postgres_full_text_language(name)
                    .ok_or_else(|| invalid("language"))?;
            }
            if let Some(name) = string("mode")? {
                mode = match name {
                    "plain" | "natural" => PostgresFullTextMode::Plain,
                    "phrase" => PostgresFullTextMode::Phrase,
                    "websearch" => PostgresFullTextMode::WebSearch,
                    "raw" => PostgresFullTextMode::Raw,
                    _ => return Err(invalid("mode")),
                };
            }
            if let Some(configured) = boolean("vector")? {
                vector = configured;
            }
            options.full_text = FullTextOptions::Postgres {
                language,
                mode,
                vector,
            };
            options.cover_density = match string("rank")? {
                None | Some("ts_rank") => false,
                Some("ts_rank_cd") => true,
                _ => return Err(invalid("rank")),
            };
            options.blend = match string("trigram_mode")? {
                None | Some("fallback") => false,
                Some("blend") => true,
                _ => return Err(invalid("trigram_mode")),
            };
            options.trigram = match value("trigram") {
                None | Some(serde_json::Value::Bool(false)) => Vec::new(),
                Some(serde_json::Value::String(name)) if !name.trim().is_empty() => vec![name],
                Some(serde_json::Value::Array(names)) => names
                    .iter()
                    .map(|name| {
                        name.as_str()
                            .filter(|name| !name.trim().is_empty())
                            .ok_or_else(|| invalid("trigram"))
                    })
                    .collect::<Result<Vec<_>>>()?,
                _ => return Err(invalid("trigram")),
            };
        } else if matches!(driver, "mysql" | "mariadb") {
            let mode = string("mode")?;
            let expanded = boolean("expanded")?;
            options.full_text = match (mode, expanded) {
                (Some("boolean"), _) => FullTextOptions::Boolean,
                (None | Some("natural"), Some(true)) => FullTextOptions::QueryExpansion,
                (None, None) => defaults,
                (None, Some(false)) if defaults == FullTextOptions::Boolean => defaults,
                (None | Some("natural"), _) => FullTextOptions::NaturalLanguage,
                _ => return Err(invalid("mode")),
            };
        }
        Ok(options)
    }
}

impl DatabaseEngine {
    async fn text_query<M: Searchable>(builder: &Builder<M>) -> Result<ModelQuery<'static, M>> {
        let connection = builder.model.get_connection()?;
        let options = TextOptions::resolve(builder, connection.get_driver_name())?;
        if options.trigram.is_empty() || builder.query.trim().is_empty() {
            return Self::build_text_query(builder, &options, &[]);
        }
        if connection
            .scalar(
                "select to_regprocedure('similarity(text,text)') is not null",
                &[],
            )
            .await?
            != Value::Bool(true)
        {
            return Err(Error::InvalidConfiguration(format!(
                "Scout trigram 搜索需要连接 `{}` 的搜索路径包含 pg_trgm",
                connection.get_name(),
            )));
        }
        if !options.blend {
            let strict = Self::build_text_query(builder, &options, &[])?;
            if strict.clone_query()?.exists().await? {
                return Ok(strict);
            }
        }
        Self::build_text_query(builder, &options, &options.trigram)
    }

    fn build_text_query<M: Searchable>(
        builder: &Builder<M>,
        options: &TextOptions<'_>,
        trigram: &[&str],
    ) -> Result<ModelQuery<'static, M>> {
        let connection = builder.model.get_connection()?;
        let mut query = M::query_on(&connection);
        let key = builder.model.get_scout_key_name();
        let qualified_key = query.qualify_column(&key);
        let terms = builder.query.trim();
        let mut full_text = Vec::new();
        let grammar = query.clone_query()?.get_grammar()?;
        let trigram = trigram
            .iter()
            .map(|column| grammar.column(&query.qualify_column(column)))
            .collect::<openrust::database::DatabaseResult<Vec<_>>>()?;
        if !terms.is_empty() {
            let native_full_text =
                matches!(connection.get_driver_name(), "pgsql" | "mysql" | "mariadb");
            let mut fields = Vec::new();
            let declared = M::database_search_columns();
            if declared.is_empty() {
                fields.extend(
                    builder
                        .model
                        .to_searchable_array()?
                        .into_iter()
                        .map(|(name, _)| (name, false, false)),
                );
            } else {
                fields.extend(declared.iter().map(|field| match field {
                    SearchColumn::Contains(name) => ((*name).into(), false, false),
                    SearchColumn::Prefix(name) => ((*name).into(), true, false),
                    SearchColumn::FullText(name) => ((*name).into(), false, true),
                }));
            }
            if fields.is_empty() && trigram.is_empty() {
                return Err(Error::InvalidConfiguration(
                    "Scout 数据库搜索需要模型声明至少一个可搜索列".into(),
                ));
            }
            let integer_key = builder.model.get_scout_key_type() == ModelKeyType::Integer;
            let exact_key = terms
                .bytes()
                .all(|byte| byte.is_ascii_digit())
                .then(|| terms.parse::<i64>().ok())
                .flatten();
            let mut alternatives = Vec::new();
            for (name, prefix, full) in fields {
                let qualified = query.qualify_column(&name);
                let column = col(&qualified);
                if name == key && integer_key {
                    if let Some(id) = exact_key {
                        alternatives.push(column.eq(id));
                    }
                } else if full && native_full_text {
                    full_text.push(qualified);
                } else if prefix {
                    alternatives.push(column.starts_with(terms));
                } else {
                    alternatives.push(column.contains(terms));
                }
            }
            if !full_text.is_empty() {
                let names: Vec<_> = full_text.iter().map(String::as_str).collect();
                alternatives.push(Conditions::default().where_full_text_with(
                    &names,
                    terms,
                    options.full_text,
                ));
            }
            alternatives.extend(trigram.iter().map(|column| {
                Conditions::default().where_raw(&format!("{column} % ?"), vec![terms.into()])
            }));
            query = query.filter(any(alternatives));
        }

        query = Self::constrain(builder, query)?;
        if builder.orders.is_empty()
            && connection.get_driver_name() == "pgsql"
            && (!full_text.is_empty() || !trigram.is_empty())
        {
            let mut bindings = Vec::new();
            let mut scores = Vec::new();
            if !full_text.is_empty() {
                scores.push(grammar.postgres_full_text_score(
                    &full_text,
                    options.full_text,
                    options.cover_density,
                )?);
                bindings.push(terms.into());
            }
            if !trigram.is_empty() {
                let similarities = trigram
                    .iter()
                    .map(|column| format!("similarity({column}, ?)"))
                    .collect::<Vec<_>>()
                    .join(", ");
                scores.push(format!("coalesce(greatest({similarities}), 0) * 0.25"));
                bindings.extend(trigram.iter().map(|_| Value::from(terms)));
            }
            query = query.order_by_raw(&format!("({}) desc", scores.join(" + ")), bindings);
        }
        for (column, direction) in &builder.orders {
            query = query.order_by_column(column, direction);
        }
        Ok(query.order_by_column(&qualified_key, "desc"))
    }

    fn constrain<M: Searchable>(
        builder: &Builder<M>,
        query: ModelQuery<'static, M>,
    ) -> Result<ModelQuery<'static, M>> {
        let query = builder.apply_query_constraints(query)?;
        match &builder.query_callback {
            Some(callback) => callback(query),
            None => Ok(query),
        }
    }

    async fn query<M: Searchable>(builder: &Builder<M>) -> Result<ModelQuery<'static, M>> {
        if !builder.semantic_search && builder.hybrid_search.is_none() {
            return Self::text_query(builder).await;
        }
        let dimensions = M::database_embedding_dimensions()
            .filter(|size| *size > 0)
            .ok_or_else(|| {
                Error::NotSupported("Scout 数据库向量搜索需要模型声明正数嵌入维数".into())
            })?;
        if !builder.orders.is_empty() {
            return Err(Error::InvalidConfiguration(
                "Scout 向量搜索按相似度排名，请移除字段排序".into(),
            ));
        }
        let similarity = builder.minimum_similarity.unwrap_or(0.4);
        if !(0.0..=1.0).contains(&similarity) {
            return Err(Error::InvalidConfiguration(
                "Scout 搜索相似度必须在 0 到 1 之间".into(),
            ));
        }
        if let Some((text, semantic)) = builder.hybrid_search
            && (!text.is_finite() || !semantic.is_finite() || text <= 0.0 || semantic <= 0.0)
        {
            return Err(Error::InvalidConfiguration(
                "Scout 混合搜索权重必须为有限正数".into(),
            ));
        }
        let connection = builder.model.get_connection()?;
        let column = Self::embedding_column(&builder.model)?;
        let vectors = embed_on(
            &connection,
            builder.model.get_table(),
            dimensions,
            vec![builder.query.clone()],
        )
        .await?;
        let vector: Vec<_> = vectors[0].iter().copied().map(f64::from).collect();
        let query = Self::constrain(builder, M::query_on(&connection))?.reorder();
        let key = query.qualify_column(&builder.model.get_scout_key_name());
        let embedding = query.qualify_column(column);
        let meaning = query
            .clone_query()?
            .where_vector_similar_to(col(embedding), &vector, similarity, true)?
            .order_by_column(&key, "desc");
        let Some(weights) = builder.hybrid_search else {
            return Ok(meaning);
        };
        let text = Self::text_query(builder).await?;
        let (text, meaning) = futures_util::try_join!(
            text.limit(DATABASE_VECTOR_CANDIDATES)
                .to_base()?
                .pluck_values(&key),
            meaning
                .limit(DATABASE_VECTOR_CANDIDATES)
                .to_base()?
                .pluck_values(&key),
        )?;
        let keys = fuse_rankings(&text, &meaning, weights, |key| {
            crate::jobs::key_to_json(key)
                .map_err(|error| DatabaseError::InvalidSearch(error.to_string()))
        })?;
        let mut query = query;
        query.where_in(&key, keys.clone());
        Ok(query.in_order_of(&key, keys))
    }

    fn embedding_column<M: Searchable>(model: &M) -> Result<&str> {
        let column = model.searchable_embedding_column();
        if column.trim().is_empty() {
            return Err(Error::InvalidConfiguration("Scout 向量列名不能为空".into()));
        }
        Ok(column)
    }

    async fn limited_query<M: Searchable>(builder: &Builder<M>) -> Result<ModelQuery<'static, M>> {
        let query = Self::query(builder).await?;
        Ok(match builder.limit {
            Some(limit) => query.limit(limit as u64),
            None => query,
        })
    }

    fn results<M: Searchable>(mut rows: Vec<M>, total: u64) -> Result<SearchResults> {
        if M::database_embedding_dimensions().is_some() {
            for model in &mut rows {
                let column = Self::embedding_column(model)?.to_owned();
                if let Some(value) = model
                    .get_attribute(&column)
                    .filter(|v| !matches!(v, Value::Null))
                {
                    let vector = Vector::try_from(value.clone())?;
                    model.set_attribute(&column, Value::Json(serde_json::to_value(vector)?));
                }
            }
        }
        SearchResults::from_models(&rows, total)
    }
}

impl<M: Searchable> Engine<M> for DatabaseEngine {
    fn supports_semantic_search(&self) -> bool {
        true
    }
    fn queries_model_rows(&self) -> bool {
        true
    }

    fn search<'a>(&'a self, builder: &'a Builder<M>) -> ScoutFuture<'a, SearchResults> {
        Box::pin(async move {
            let rows: Vec<_> = Self::limited_query(builder)
                .await?
                .get_collection()
                .await?
                .into_iter()
                .collect();
            let total = rows.len() as u64;
            Self::results(rows, total)
        })
    }

    fn get<'a>(&'a self, builder: &'a Builder<M>) -> ScoutFuture<'a, Collection<M>> {
        Box::pin(async move {
            if builder.after_raw_search_callback.is_none() {
                return Ok(Self::limited_query(builder).await?.get_collection().await?);
            }
            let results = builder.apply_after_raw_search_callback(self.search(builder).await?)?;
            Ok(M::new_collection(self.map(builder, &results).await?))
        })
    }

    fn paginate<'a>(
        &'a self,
        builder: &'a Builder<M>,
        per_page: u64,
        page: u64,
    ) -> ScoutFuture<'a, SearchResults> {
        Box::pin(async move {
            let page = SimplePaginator::<()>::new(
                vec![],
                per_page,
                Some(page),
                PaginatorOptions::default(),
            )?
            .current_page();
            let query = Self::query(builder).await?;
            let total = query.clone_query()?.get_count_for_pagination("*").await?;
            let rows: Vec<_> = query
                .for_page(page, per_page)
                .get_collection()
                .await?
                .into_iter()
                .collect();
            Self::results(rows, total)
        })
    }

    fn update<'a>(&'a self, models: &'a [M]) -> ScoutFuture<'a, ()> {
        Box::pin(async move {
            let Some(dimensions) = M::database_embedding_dimensions() else {
                return Ok(());
            };
            if dimensions == 0 {
                return Err(Error::InvalidConfiguration(
                    "Scout 数据库向量列的维数必须为正数".into(),
                ));
            }
            for batch in models
                .chunk_by(|left, right| left.get_connection_name() == right.get_connection_name())
            {
                let connection = batch[0].get_connection()?;
                require_vector_connection(&connection)?;
                let mut targets = Vec::with_capacity(batch.len());
                let mut texts = Vec::new();
                let mut positions = Vec::new();
                for model in batch {
                    let key = model.get_key().cloned().ok_or_else(|| {
                        Error::InvalidConfiguration("Scout 写入向量需要模型主键".into())
                    })?;
                    let column = Self::embedding_column(model)?;
                    let vector = match model.to_searchable_embedding()? {
                        Some(SearchEmbedding::Text(text)) if !text.trim().is_empty() => {
                            positions.push(targets.len());
                            texts.push(text);
                            None
                        }
                        Some(SearchEmbedding::Vector(vector)) => {
                            if vector.len() != dimensions as usize
                                || vector.iter().any(|value| !value.is_finite())
                            {
                                return Err(Error::InvalidConfiguration(format!(
                                    "Scout 嵌入必须为 {dimensions} 维有限向量"
                                )));
                            }
                            Some(vector)
                        }
                        _ => None,
                    };
                    targets.push((model, key, column, vector));
                }
                if !texts.is_empty() {
                    let embeddings =
                        embed_on(&connection, batch[0].get_table(), dimensions, texts).await?;
                    for (position, vector) in positions.into_iter().zip(embeddings) {
                        targets[position].3 = Some(vector);
                    }
                }
                for (model, key, column, vector) in targets {
                    let vector: Option<Vector> = vector;
                    model
                        .get_connection()?
                        .table(model.get_table())
                        .r#where(model.get_key_name(), "=", key)
                        .update_values(Values::new().set(column, &vector))
                        .await?;
                }
            }
            Ok(())
        })
    }
    fn delete<'a>(&'a self, _: &'a [M]) -> ScoutFuture<'a, ()> {
        Box::pin(async { Ok(()) })
    }
    fn flush<'a>(&'a self, _: &'a M) -> ScoutFuture<'a, ()> {
        Box::pin(async { Ok(()) })
    }
    fn create_index<'a>(&'a self, _: &'a str, _: &'a serde_json::Value) -> ScoutFuture<'a, ()> {
        Box::pin(async { Ok(()) })
    }
    fn delete_index<'a>(&'a self, _: &'a str) -> ScoutFuture<'a, ()> {
        Box::pin(async { Ok(()) })
    }
}
