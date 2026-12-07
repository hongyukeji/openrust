use std::sync::Arc;

use crate::{
    container::Container,
    contracts::{config::Repository, container::Container as _},
    database::{Connection, DatabaseError, DatabaseResult},
    search::{Hits, Ranking, Search, engine, lookup_key, semantic},
    support::facades::{application_scope, current_container},
};

use super::{Builder, Collection, Mode, SearchBuilder, Searchable};

pub(super) enum Remote {
    Discard,
    Engine(Arc<Container>),
}

impl Remote {
    pub(super) fn configured<M: Searchable>(query: &Builder<'static, M>) -> Option<Self> {
        let container = current_container().or_else(|| {
            query
                .source_connection()
                .ok()
                .and_then(|source| Connection::model_container(Some(&source)))
        })?;
        let config = container.make::<dyn Repository>().ok()?;
        match engine::configured(config.as_ref()).0.as_str() {
            "database" => None,
            "discard" => Some(Self::Discard),
            _ => Some(Self::Engine(container)),
        }
    }

    pub(super) fn validate<M: Searchable>(&self, search: &SearchBuilder<M>) -> DatabaseResult<()> {
        search.validate_ranking()?;
        if let Some(error) = &search.invalid {
            return Err(DatabaseError::InvalidSearch(error.clone()));
        }
        if search
            .declared
            .as_ref()
            .is_some_and(|declared| declared.sql_controls)
        {
            return Err(DatabaseError::UnsupportedOperation(
                "外部引擎请使用类型化 filter 和 order_by，数据库筛选可以放入 indexed",
            ));
        }
        Ok(())
    }

    pub(super) async fn hits<M: Searchable>(
        &self,
        search: &SearchBuilder<M>,
        offset: u64,
        limit: Option<u64>,
        count: bool,
    ) -> DatabaseResult<Hits> {
        self.validate(search)?;
        let Self::Engine(container) = self else {
            return Ok(Hits::new(Vec::new(), 0));
        };
        let declared = search.declared.as_ref().expect("外部搜索需要模型声明");
        let mut query = Search {
            terms: declared.terms.clone(),
            ranking: Ranking::Text,
            filters: declared
                .filters
                .iter()
                .map(|(_, filter)| filter.clone())
                .collect(),
            sort: declared
                .orders
                .iter()
                .filter_map(|(_, sort)| sort.clone())
                .collect(),
            offset,
            limit,
            count,
            options: search.options.clone(),
        };
        application_scope(container.clone(), async {
            let index = (declared.schema.index)();
            if search.mode != Mode::Text {
                let vector = if let Some(dimensions) = index.dimensions {
                    semantic::embed(&index, dimensions, vec![query.terms.clone()])
                        .await
                        .map_err(DatabaseError::SearchEngine)?
                        .pop()
                } else {
                    None
                };
                query.ranking = match search.mode {
                    Mode::Semantic => Ranking::Semantic {
                        vector,
                        min_similarity: search.similarity,
                    },
                    Mode::Hybrid => {
                        let (text_weight, semantic_weight) = search.weights.unwrap_or((1.0, 1.0));
                        Ranking::Hybrid {
                            vector,
                            min_similarity: search.similarity,
                            text_weight,
                            semantic_weight,
                        }
                    }
                    Mode::Text => Ranking::Text,
                };
            }
            let engine = engine::current(container.clone())
                .await
                .map_err(DatabaseError::SearchEngine)?
                .ok_or(DatabaseError::InvalidQuery("应用的搜索引擎已变更"))?;
            engine
                .search(&index, &query)
                .await
                .map_err(DatabaseError::SearchEngine)
        })
        .await
    }
}

pub(super) async fn load<M: Searchable>(
    mut base: Builder<'static, M>,
    hits: Hits,
) -> DatabaseResult<Collection<M>> {
    if hits.keys.is_empty() {
        return Ok(M::new_collection(Vec::new()));
    }
    let schema = M::__search_schema().expect("外部搜索需要模型声明");
    let keys = hits
        .keys
        .into_iter()
        .map(|key| lookup_key(schema, key))
        .collect::<DatabaseResult<Vec<_>>>()?;
    let column = base.qualify_column(M::__primary_key());
    base.where_in(&column, keys.clone());
    base.reorder()
        .in_order_of(column.as_str(), keys)
        .get_collection()
        .await
}
