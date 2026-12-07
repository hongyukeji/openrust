use crate::{
    EngineManager, Error, RawPage, Result, Searchable,
    engines::{Engine, SearchResults},
};
use openrust::{
    database::{Value, eloquent::Builder as EloquentBuilder},
    pagination::{Paginator, PaginatorOptions, SimplePaginator},
};
use std::sync::Arc;
pub type QueryCallback<M> =
    dyn Fn(EloquentBuilder<'static, M>) -> Result<EloquentBuilder<'static, M>> + Send + Sync;
pub type RawCallback = dyn Fn(SearchResults) -> Result<SearchResults> + Send + Sync;
#[derive(Clone)]
pub struct Where {
    pub field: String,
    pub operator: String,
    pub value: Value,
}
pub struct Builder<M: Searchable> {
    pub model: M,
    pub query: String,
    pub index: Option<String>,
    pub wheres: Vec<Where>,
    pub where_ins: Vec<(String, Vec<Value>)>,
    pub where_not_ins: Vec<(String, Vec<Value>)>,
    pub orders: Vec<(String, String)>,
    pub limit: Option<usize>,
    pub options: serde_json::Value,
    pub semantic_search: bool,
    pub minimum_similarity: Option<f64>,
    pub hybrid_search: Option<(f64, f64)>,
    pub callback: Option<Arc<QueryCallback<M>>>,
    pub query_callback: Option<Arc<QueryCallback<M>>>,
    pub after_raw_search_callback: Option<Arc<RawCallback>>,
    pub(crate) manager: Arc<EngineManager>,
}
impl<M: Searchable> Clone for Builder<M> {
    fn clone(&self) -> Self {
        Self {
            model: self.model.clone(),
            query: self.query.clone(),
            index: self.index.clone(),
            wheres: self.wheres.clone(),
            where_ins: self.where_ins.clone(),
            where_not_ins: self.where_not_ins.clone(),
            orders: self.orders.clone(),
            limit: self.limit,
            options: self.options.clone(),
            semantic_search: self.semantic_search,
            minimum_similarity: self.minimum_similarity,
            hybrid_search: self.hybrid_search,
            callback: self.callback.clone(),
            query_callback: self.query_callback.clone(),
            after_raw_search_callback: self.after_raw_search_callback.clone(),
            manager: self.manager.clone(),
        }
    }
}
impl<M: Searchable> Builder<M> {
    pub fn new(model: M, query: impl Into<String>, manager: Arc<EngineManager>) -> Self {
        let mut wheres = Vec::new();
        if manager.boolean("soft_delete") && model.get_deleted_at_column().is_some() {
            wheres.push(Where {
                field: "__soft_deleted".into(),
                operator: "=".into(),
                value: 0_i64.into(),
            });
        }
        Self {
            model,
            query: query.into(),
            manager,
            index: None,
            wheres,
            where_ins: Vec::new(),
            where_not_ins: Vec::new(),
            orders: Vec::new(),
            limit: None,
            options: serde_json::json!({}),
            semantic_search: false,
            minimum_similarity: None,
            hybrid_search: None,
            callback: None,
            query_callback: None,
            after_raw_search_callback: None,
        }
    }
    pub fn within(mut self, index: impl Into<String>) -> Self {
        self.index = Some(index.into());
        self
    }
    pub fn r#where(
        mut self,
        field: impl Into<String>,
        operator: impl Into<String>,
        value: impl Into<Value>,
    ) -> Self {
        self.wheres.push(Where {
            field: field.into(),
            operator: operator.into(),
            value: value.into(),
        });
        self
    }
    pub fn where_in(mut self, field: impl Into<String>, values: Vec<Value>) -> Self {
        let field = field.into();
        self.where_ins.retain(|(key, _)| *key != field);
        self.where_ins.push((field, values));
        self
    }
    pub fn where_not_in(mut self, field: impl Into<String>, values: Vec<Value>) -> Self {
        let field = field.into();
        self.where_not_ins.retain(|(key, _)| *key != field);
        self.where_not_ins.push((field, values));
        self
    }
    pub fn with_trashed(mut self) -> Self {
        self.wheres.retain(|w| w.field != "__soft_deleted");
        self
    }
    pub fn only_trashed(self) -> Self {
        self.with_trashed().r#where("__soft_deleted", "=", 1_i64)
    }
    pub fn take(mut self, limit: usize) -> Self {
        self.limit = Some(limit);
        self
    }
    pub fn order_by(mut self, column: impl Into<String>, direction: &str) -> Self {
        self.orders.push((
            column.into(),
            if direction.eq_ignore_ascii_case("asc") {
                "asc"
            } else {
                "desc"
            }
            .into(),
        ));
        self
    }
    pub fn order_by_desc(self, column: impl Into<String>) -> Self {
        self.order_by(column, "desc")
    }
    pub fn latest(self, column: Option<&str>) -> Self {
        let column = column
            .unwrap_or_else(|| self.model.get_created_at_column().unwrap_or("created_at"))
            .to_owned();
        self.order_by(column, "desc")
    }
    pub fn oldest(self, column: Option<&str>) -> Self {
        let column = column
            .unwrap_or_else(|| self.model.get_created_at_column().unwrap_or("created_at"))
            .to_owned();
        self.order_by(column, "asc")
    }
    pub fn options(mut self, options: serde_json::Value) -> Self {
        self.options = options;
        self
    }
    pub fn query(
        mut self,
        callback: impl Fn(EloquentBuilder<'static, M>) -> Result<EloquentBuilder<'static, M>>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        self.query_callback = Some(Arc::new(callback));
        self
    }
    pub fn callback(
        mut self,
        callback: impl Fn(EloquentBuilder<'static, M>) -> Result<EloquentBuilder<'static, M>>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        self.callback = Some(Arc::new(callback));
        self
    }
    pub fn with_raw_results(
        mut self,
        callback: impl Fn(SearchResults) -> Result<SearchResults> + Send + Sync + 'static,
    ) -> Self {
        self.after_raw_search_callback = Some(Arc::new(callback));
        self
    }
    pub fn semantic(mut self, min_similarity: Option<f64>) -> Result<Self> {
        if self.query.trim().is_empty() {
            return Err(Error::InvalidConfiguration(
                "Semantic searches require a non-empty query.".into(),
            ));
        }
        self.semantic_search = true;
        self.hybrid_search = None;
        self.minimum_similarity = min_similarity;
        Ok(self)
    }
    pub fn hybrid(
        mut self,
        text_weight: f64,
        semantic_weight: f64,
        min_similarity: Option<f64>,
    ) -> Result<Self> {
        if self.query.trim().is_empty()
            || !text_weight.is_finite()
            || !semantic_weight.is_finite()
            || text_weight <= 0.0
            || semantic_weight <= 0.0
        {
            return Err(Error::InvalidConfiguration(
                "Hybrid searches require a non-empty query and positive finite weights.".into(),
            ));
        }
        self.semantic_search = false;
        self.hybrid_search = Some((text_weight, semantic_weight));
        self.minimum_similarity = min_similarity;
        Ok(self)
    }
    pub fn engine(&self) -> Result<Arc<dyn Engine<M>>> {
        let engine = self.manager.engine_for(&self.model)?;
        if (self.semantic_search || self.hybrid_search.is_some())
            && !engine.supports_semantic_search()
        {
            return Err(Error::NotSupported(
                "The configured Scout engine does not support semantic search.".into(),
            ));
        }
        Ok(engine)
    }
    pub async fn raw(&self) -> Result<SearchResults> {
        self.engine()?.search(self).await
    }
    pub async fn keys(&self) -> Result<Vec<Value>> {
        self.engine()?.keys(self).await
    }
    pub fn apply_after_raw_search_callback(&self, results: SearchResults) -> Result<SearchResults> {
        match &self.after_raw_search_callback {
            Some(callback) => callback(results),
            None => Ok(results),
        }
    }
    pub async fn get(&self) -> Result<openrust::database::eloquent::Collection<M>> {
        self.engine()?.get(self).await
    }
    pub async fn first(&self) -> Result<Option<M>> {
        Ok(self.get().await?.into_iter().next())
    }
    pub async fn paginate(&self, per_page: u64, page: u64) -> Result<Paginator<M>> {
        if per_page == 0 {
            return Err(Error::InvalidConfiguration(
                "Scout page size must be positive".into(),
            ));
        }
        let engine = self.engine()?;
        // Validate native sizes/offsets before executing an engine query.
        Paginator::<M>::with_options(vec![], 0, per_page, Some(page), PaginatorOptions::default())?;
        let raw = engine.paginate(self, per_page, page).await?;
        let total = engine.get_total_count(&raw);
        let page_ids = self.countable_page_ids(engine.as_ref(), &raw);
        let results = self.apply_after_raw_search_callback(raw)?;
        let models = engine.map(self, &results).await?;
        let total = self.page_total(engine.as_ref(), total, page_ids).await?;
        let mut paginator = Paginator::with_options(
            models,
            total,
            per_page,
            Some(page),
            PaginatorOptions::default(),
        )?;
        paginator.append_query(&[("query".into(), self.query.clone())]);
        Ok(paginator)
    }
    pub async fn simple_paginate(&self, per_page: u64, page: u64) -> Result<SimplePaginator<M>> {
        if per_page == 0 {
            return Err(Error::InvalidConfiguration(
                "Scout page size must be positive".into(),
            ));
        }
        let engine = self.engine()?;
        SimplePaginator::<M>::new(vec![], per_page, Some(page), PaginatorOptions::default())?;
        let raw = engine.paginate(self, per_page, page).await?;
        let total = engine.get_total_count(&raw);
        let results = self.apply_after_raw_search_callback(raw)?;
        let mut paginator = SimplePaginator::new(
            engine.map(self, &results).await?,
            per_page,
            Some(page),
            PaginatorOptions::default(),
        )?;
        paginator.has_more_pages_when(per_page.saturating_mul(page) < total);
        paginator.append_query(&[("query".into(), self.query.clone())]);
        Ok(paginator)
    }
    /// 返回当前页的引擎响应和总数，保留提供方数据结构。
    pub async fn paginate_raw(&self, per_page: u64, page: u64) -> Result<RawPage<Paginator<()>>> {
        self.paginate_raw_with(per_page, Some(page), PaginatorOptions::default())
            .await
    }
    pub async fn paginate_raw_with(
        &self,
        per_page: u64,
        page: Option<u64>,
        options: PaginatorOptions<'_>,
    ) -> Result<RawPage<Paginator<()>>> {
        let page = SimplePaginator::<()>::new(vec![], per_page, page, options)?.current_page();
        let engine = self.engine()?;
        let results =
            self.apply_after_raw_search_callback(engine.paginate(self, per_page, page).await?)?;
        let total = self
            .page_total(
                engine.as_ref(),
                engine.get_total_count(&results),
                self.countable_page_ids(engine.as_ref(), &results),
            )
            .await?;
        let mut pagination = Paginator::with_options(
            vec![(); results.ids.len()],
            total,
            per_page,
            Some(page),
            options,
        )?;
        pagination.append_query(&[("query".into(), self.query.clone())]);
        Ok(RawPage {
            results,
            pagination,
        })
    }
    /// 返回当前页的引擎响应及上一页和下一页链接。
    pub async fn simple_paginate_raw(
        &self,
        per_page: u64,
        page: u64,
    ) -> Result<RawPage<SimplePaginator<()>>> {
        self.simple_paginate_raw_with(per_page, Some(page), PaginatorOptions::default())
            .await
    }
    pub async fn simple_paginate_raw_with(
        &self,
        per_page: u64,
        page: Option<u64>,
        options: PaginatorOptions<'_>,
    ) -> Result<RawPage<SimplePaginator<()>>> {
        let page = SimplePaginator::<()>::new(vec![], per_page, page, options)?.current_page();
        let engine = self.engine()?;
        let results =
            self.apply_after_raw_search_callback(engine.paginate(self, per_page, page).await?)?;
        let mut pagination =
            SimplePaginator::new(vec![(); results.ids.len()], per_page, Some(page), options)?;
        pagination
            .has_more_pages_when(per_page.saturating_mul(page) < engine.get_total_count(&results));
        pagination.append_query(&[("query".into(), self.query.clone())]);
        Ok(RawPage {
            results,
            pagination,
        })
    }
    fn countable_page_ids(
        &self,
        engine: &dyn Engine<M>,
        results: &SearchResults,
    ) -> Option<Vec<Value>> {
        (self.query_callback.is_some() && !engine.queries_model_rows())
            .then(|| engine.map_ids_from(results, &self.model.get_scout_key_name()))
    }
    async fn page_total(
        &self,
        engine: &dyn Engine<M>,
        total: u64,
        ids: Option<Vec<Value>>,
    ) -> Result<u64> {
        let Some(mut ids) = ids else {
            return Ok(total);
        };
        if (ids.len() as u64) < total {
            let total = usize::try_from(total).unwrap_or(usize::MAX);
            let limit = self.limit.map_or(total, |limit| limit.min(total));
            ids = engine.keys(&self.clone().take(limit)).await?;
        }
        Ok(self
            .model
            .query_scout_models_by_ids(self, ids)?
            .get_count_for_pagination("*")
            .await?)
    }
    pub fn cursor(&self) -> futures_util::stream::BoxStream<'static, Result<M>> {
        use futures_util::StreamExt as _;
        let builder = self.clone();
        futures_util::stream::once(async move {
            let engine = builder.engine()?;
            engine.cursor(&builder).await
        })
        .map(|result| match result {
            Ok(stream) => stream,
            Err(error) => futures_util::stream::once(async { Err(error) }).boxed(),
        })
        .flatten()
        .boxed()
    }
    pub fn model_connection_type(&self) -> Result<String> {
        Ok(self.model.get_connection()?.get_driver_name().into())
    }
    pub(crate) fn collection_query(&self) -> Result<EloquentBuilder<'static, M>> {
        let mut query = self.apply_query_constraints(M::query_on(&self.model.get_connection()?))?;
        for (column, direction) in &self.orders {
            query = query.order_by_column(column, direction);
        }
        if self.orders.is_empty() {
            query = query.order_by_column(self.model.get_scout_key_name(), "desc");
        }
        Ok(query)
    }
    pub(crate) fn apply_query_constraints(
        &self,
        mut query: EloquentBuilder<'static, M>,
    ) -> Result<EloquentBuilder<'static, M>> {
        if let Some(callback) = &self.callback {
            query = callback(query)?;
        } else {
            for clause in &self.wheres {
                if clause.field != "__soft_deleted" {
                    query.r#where(&clause.field, &clause.operator, clause.value.clone());
                }
            }
            for (field, values) in &self.where_ins {
                query.where_in(field, values.clone());
            }
            for (field, values) in &self.where_not_ins {
                query.where_nested(|conditions| conditions.where_not_in(field, values.clone()));
            }
        }
        let soft = self.wheres.iter().find(|w| w.field == "__soft_deleted");
        if self.model.get_deleted_at_column().is_some() {
            query = match soft.map(|w| &w.value) {
                Some(Value::Integer(1)) => query.only_trashed(),
                Some(Value::Integer(0)) => query.without_trashed(),
                _ if self.manager.boolean("soft_delete") => query.with_trashed(),
                _ => query,
            };
        }
        Ok(query)
    }
}
