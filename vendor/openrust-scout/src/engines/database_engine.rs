use super::{Engine, SearchResults};
use crate::{Builder, Error, Result, ScoutFuture, Searchable};
use openrust::database::{
    eloquent::{Builder as ModelQuery, Collection, ModelKeyType, SearchColumn},
    query::{Conditions, any, col},
};
use openrust::pagination::{PaginatorOptions, SimplePaginator};

/// 通过模型数据库直接检索文本。
#[derive(Default)]
pub struct DatabaseEngine;

impl DatabaseEngine {
    fn query<M: Searchable>(builder: &Builder<M>) -> Result<ModelQuery<'static, M>> {
        let connection = builder.model.get_connection()?;
        let mut query = M::query_on(&connection);
        let key = builder.model.get_scout_key_name();
        let qualified_key = query.qualify_column(&key);
        let terms = builder.query.trim();
        let mut full_text = Vec::new();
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
            if fields.is_empty() {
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
                    M::database_full_text_options(),
                ));
            }
            query = query.filter(any(alternatives));
        }

        query = builder.apply_query_constraints(query)?;
        if let Some(callback) = &builder.query_callback {
            query = callback(query)?;
        }
        if builder.orders.is_empty()
            && !full_text.is_empty()
            && connection.get_driver_name() == "pgsql"
        {
            query = query.order_by_full_text(
                full_text,
                terms.to_owned(),
                M::database_full_text_options(),
            );
        }
        for (column, direction) in &builder.orders {
            query = query.order_by_column(column, direction);
        }
        Ok(query.order_by_column(&qualified_key, "desc"))
    }

    fn limited_query<M: Searchable>(builder: &Builder<M>) -> Result<ModelQuery<'static, M>> {
        let query = Self::query(builder)?;
        Ok(match builder.limit {
            Some(limit) => query.limit(limit as u64),
            None => query,
        })
    }
}

impl<M: Searchable> Engine<M> for DatabaseEngine {
    fn queries_model_rows(&self) -> bool {
        true
    }

    fn search<'a>(&'a self, builder: &'a Builder<M>) -> ScoutFuture<'a, SearchResults> {
        Box::pin(async move {
            let rows: Vec<_> = Self::limited_query(builder)?
                .get_collection()
                .await?
                .into_iter()
                .collect();
            SearchResults::from_models(&rows, rows.len() as u64)
        })
    }

    fn get<'a>(&'a self, builder: &'a Builder<M>) -> ScoutFuture<'a, Collection<M>> {
        Box::pin(async move {
            if builder.after_raw_search_callback.is_none() {
                return Ok(Self::limited_query(builder)?.get_collection().await?);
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
            let query = Self::query(builder)?;
            let total = query.clone_query()?.get_count_for_pagination("*").await?;
            let rows: Vec<_> = query
                .for_page(page, per_page)
                .get_collection()
                .await?
                .into_iter()
                .collect();
            SearchResults::from_models(&rows, total)
        })
    }

    fn update<'a>(&'a self, _: &'a [M]) -> ScoutFuture<'a, ()> {
        Box::pin(async { Ok(()) })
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
