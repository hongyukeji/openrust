use std::sync::Arc;

use serde_json::Value as Json;

use crate::{
    container::Container,
    contracts::{config::Repository, container::Container as _},
    database::{Connection, DatabaseError, DatabaseResult, Value},
    search::{__Schema, Hits, Kind, Ranking, Search, engine},
    support::facades::{application_scope, current_container},
};

use super::{Builder, Collection, SearchBuilder, Searchable};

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
        let query = Search {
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
            let engine = engine::current(container.clone())
                .await
                .map_err(DatabaseError::SearchEngine)?
                .ok_or(DatabaseError::InvalidQuery("应用的搜索引擎已变更"))?;
            engine
                .search(&(declared.schema.index)(), &query)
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

pub(super) fn lookup_key(schema: __Schema, key: Json) -> DatabaseResult<Value> {
    let invalid = || DatabaseError::InvalidSearch(format!("引擎返回了无效的模型主键 `{key}`"));
    let value = match schema.key_kind {
        Kind::Integer | Kind::Float => {
            let number = match &key {
                Json::Number(number) => number.clone(),
                Json::String(text) => text.parse::<serde_json::Number>().map_err(|_| invalid())?,
                _ => return Err(invalid()),
            };
            number
                .as_i64()
                .map(Value::Integer)
                .or_else(|| number.as_u64().map(Value::Unsigned))
                .or_else(|| {
                    matches!(schema.key_kind, Kind::Float)
                        .then_some(number.as_f64())
                        .flatten()
                        .map(Value::Real)
                })
                .ok_or_else(invalid)?
        }
        Kind::Text | Kind::Id => key.as_str().map(Value::from).ok_or_else(invalid)?,
        Kind::Bool => Value::Bool(key.as_bool().ok_or_else(invalid)?),
        Kind::Date | Kind::Timestamp => match &key {
            Json::String(text) => Value::from(text.as_str()),
            Json::Number(number) => {
                let seconds = number.as_i64().ok_or_else(invalid)?;
                let time = jiff::Timestamp::from_second(seconds).map_err(|_| invalid())?;
                let text = if matches!(schema.key_kind, Kind::Date) {
                    time.to_zoned(jiff::tz::TimeZone::UTC).date().to_string()
                } else {
                    time.to_string()
                };
                Value::Text(text)
            }
            _ => return Err(invalid()),
        },
    };
    (schema.key_json)(value.clone()).map_err(|_| invalid())?;
    Ok(value)
}
