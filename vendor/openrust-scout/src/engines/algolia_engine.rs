use openrust::{
    contracts::config::Repository,
    http::{
        HeaderMap, Method, StatusCode, Uri,
        client::{Error as HttpError, Http, Response},
    },
    search::Operator,
};
use serde::Deserialize;
use serde_json::{Map, Value as Json, json};

use super::{Engine, SearchResults, remote};
use crate::{Builder, Error, Result, ScoutFuture, Searchable, jobs, searchable::normalized_key};

const OBJECT_ID: &str = "objectID";
const SOFT_DELETED: &str = "__soft_deleted";

#[derive(Deserialize)]
struct Settings {
    id: Option<String>,
    secret: Option<String>,
    base_url: Option<String>,
    #[serde(default = "default_batch_size")]
    batch_size: usize,
}

const fn default_batch_size() -> usize {
    1000
}

pub(crate) struct AlgoliaEngine {
    search_url: String,
    write_url: String,
    headers: HeaderMap,
    batch_size: usize,
    soft_delete: bool,
}

impl AlgoliaEngine {
    pub(crate) fn configured(config: &dyn Repository, soft_delete: bool) -> Result<Self> {
        let settings: Settings =
            serde_json::from_value(config.get("scout.algolia").unwrap_or_else(|| json!({})))?;
        let id = settings
            .id
            .filter(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_alphanumeric()))
            .ok_or_else(|| {
                Error::InvalidConfiguration("Algolia 需要有效的 ALGOLIA_APP_ID".into())
            })?;
        let secret = settings
            .secret
            .filter(|secret| !secret.trim().is_empty())
            .ok_or_else(|| Error::InvalidConfiguration("Algolia 需要 ALGOLIA_SECRET".into()))?;
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-algolia-application-id",
            id.parse().map_err(|_| invalid_header())?,
        );
        headers
            .entry("x-algolia-api-key")
            .or_insert(secret.parse().map_err(|_| invalid_header())?)
            .set_sensitive(true);
        if settings.batch_size == 0 {
            return Err(Error::InvalidConfiguration(
                "Algolia batch_size 须大于零".into(),
            ));
        }
        let (search_url, write_url) = match settings.base_url {
            Some(base) => {
                let uri: Uri = base.parse().map_err(|_| invalid_url())?;
                if !matches!(uri.scheme_str(), Some("http" | "https"))
                    || uri.host().is_none()
                    || uri
                        .authority()
                        .is_some_and(|value| value.as_str().contains('@'))
                    || uri.query().is_some()
                    || base.contains(['#', '{', '}'])
                {
                    return Err(invalid_url());
                }
                let base = base.trim_end_matches('/').to_owned();
                (base.clone(), base)
            }
            None => (
                format!("https://{id}-dsn.algolia.net"),
                format!("https://{id}.algolia.net"),
            ),
        };
        Ok(Self {
            search_url,
            write_url,
            headers,
            batch_size: settings.batch_size,
            soft_delete,
        })
    }

    async fn request(
        &self,
        base: &str,
        name: &str,
        suffix: &str,
        method: Method,
        body: &Json,
    ) -> Result<Option<Response>> {
        if name.is_empty() || matches!(name, "." | "..") {
            return Err(Error::InvalidConfiguration("Algolia 索引名称无效".into()));
        }
        let request = Http::accept_json()
            .map_err(openrust::Error::from)?
            .without_redirecting()
            .with_headers(self.headers.clone())
            .with_url_parameters(Map::from_iter([("index".into(), json!(name))]));
        let url = format!("{base}/1/indexes/{{index}}{suffix}");
        let response = match method {
            Method::POST if !body.is_null() => request.post(&url, body).await,
            Method::PUT => request.put(&url, body).await,
            _ => request.send(method, &url).await,
        }
        .map_err(openrust::Error::from)?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !response.successful() {
            return Err(openrust::Error::from(HttpError::RequestFailed(Box::new(response))).into());
        }
        Ok(Some(response))
    }

    async fn write(&self, name: &str, suffix: &str, method: Method, body: &Json) -> Result<()> {
        let allow_missing = method == Method::DELETE || suffix == "/clear";
        if self
            .request(&self.write_url, name, suffix, method, body)
            .await?
            .is_none()
            && !allow_missing
        {
            return Err(Error::InvalidConfiguration(format!(
                "Algolia 索引 `{name}` 不存在"
            )));
        }
        Ok(())
    }

    pub(crate) async fn drop_index(&self, name: &str) -> Result<()> {
        self.write(name, "", Method::DELETE, &Json::Null).await
    }

    pub(crate) fn prepare_index_settings(
        &self,
        settings: Option<Json>,
        uses_soft_delete: bool,
    ) -> Result<Map<String, Json>> {
        let mut settings = match settings {
            None | Some(Json::Null) => Map::new(),
            Some(Json::Object(settings)) => settings,
            Some(_) => {
                return Err(Error::InvalidConfiguration(
                    "Algolia 索引设置必须为对象".into(),
                ));
            }
        };
        if self.soft_delete && uses_soft_delete {
            let facets = settings
                .entry("attributesForFaceting")
                .or_insert_with(|| json!([]));
            let facets = facets.as_array_mut().ok_or_else(|| {
                Error::InvalidConfiguration("Algolia attributesForFaceting 必须为数组".into())
            })?;
            if !facets
                .iter()
                .any(|value| value == "filterOnly(__soft_deleted)")
            {
                facets.push(json!("filterOnly(__soft_deleted)"));
            }
        }
        Ok(settings)
    }

    pub(crate) async fn apply_index_settings(
        &self,
        name: &str,
        settings: Map<String, Json>,
    ) -> Result<()> {
        self.write(name, "/settings", Method::PUT, &Json::Object(settings))
            .await
    }

    async fn batch(&self, name: &str, records: &[Json]) -> Result<()> {
        for chunk in records.chunks(self.batch_size) {
            self.write(name, "/batch", Method::POST, &json!({"requests":chunk}))
                .await?;
        }
        Ok(())
    }

    async fn perform_search<M: Searchable>(
        &self,
        builder: &Builder<M>,
        page: Option<(u64, u64)>,
    ) -> Result<SearchResults> {
        if builder.callback.is_some() || !builder.orders.is_empty() {
            return Err(Error::NotSupported(
                "Algolia 搜索使用 query 加载回调及 within 选择预设排序的副本索引".into(),
            ));
        }
        let name = match &builder.index {
            Some(index) => index.clone(),
            None => builder
                .manager
                .in_context(|| builder.model.searchable_as())?,
        };
        let mut options = builder
            .options
            .as_object()
            .cloned()
            .ok_or_else(|| Error::InvalidConfiguration("Algolia 查询选项必须为对象".into()))?;
        options
            .entry("query")
            .or_insert_with(|| json!(builder.query));
        let Some(mut filters) = search_filters(builder)? else {
            return Ok(no_hits());
        };
        if let Some(native) = options.remove("filters").filter(|value| !value.is_null()) {
            let native = native.as_str().ok_or_else(|| {
                Error::InvalidConfiguration("Algolia filters 必须为字符串".into())
            })?;
            if !native.trim().is_empty() {
                filters.insert(0, native.into());
            }
        }
        if !filters.is_empty() {
            options.insert("filters".into(), json!(filters.join(" AND ")));
        }
        if let Some((per_page, page)) = page {
            options.insert("hitsPerPage".into(), json!(per_page));
            options.insert("page".into(), json!(page.saturating_sub(1)));
        } else if let Some(limit) = builder.limit {
            options.insert("hitsPerPage".into(), json!(limit));
        }
        let Some(response) = self
            .request(
                &self.search_url,
                &name,
                "/query",
                Method::POST,
                &Json::Object(options),
            )
            .await?
        else {
            return Ok(no_hits());
        };
        let raw: Json = response.json().map_err(openrust::Error::from)?;
        let ids = raw["hits"]
            .as_array()
            .ok_or_else(|| invalid_response("hits"))?
            .iter()
            .map(|hit| {
                jobs::key_from_json(&hit[OBJECT_ID]).map(|key| normalized_key(&builder.model, key))
            })
            .collect::<Result<Vec<_>>>()?;
        let total = raw["nbHits"]
            .as_u64()
            .ok_or_else(|| invalid_response("nbHits"))?;
        Ok(SearchResults { ids, total, raw })
    }
}

impl<M: Searchable> Engine<M> for AlgoliaEngine {
    fn metadata_hits<'a>(&self, results: &'a SearchResults) -> &'a [Json] {
        results.raw["hits"].as_array().map_or(&[], Vec::as_slice)
    }

    fn metadata_key(&self, _: &M) -> String {
        OBJECT_ID.into()
    }

    fn update<'a>(&'a self, models: &'a [M]) -> ScoutFuture<'a, ()> {
        Box::pin(async move {
            let Some(first) = models.first() else {
                return Ok(());
            };
            let mut requests = Vec::new();
            for model in models {
                let mut record = model.to_searchable_array()?;
                if record.is_empty() {
                    continue;
                }
                record.extend(model.scout_metadata().clone());
                if self.soft_delete && model.get_deleted_at_column().is_some() {
                    record.insert(SOFT_DELETED.into(), json!(u8::from(model.trashed())));
                }
                record.insert(OBJECT_ID.into(), json!(model_key(model)?));
                requests.push(json!({"action":"addObject","body":record}));
            }
            self.batch(&first.indexable_as()?, &requests).await
        })
    }

    fn delete<'a>(&'a self, models: &'a [M]) -> ScoutFuture<'a, ()> {
        Box::pin(async move {
            let Some(first) = models.first() else {
                return Ok(());
            };
            let requests = models
                .iter()
                .map(|model| {
                    Ok(json!({"action":"deleteObject","body":{"objectID":model_key(model)?}}))
                })
                .collect::<Result<Vec<_>>>()?;
            self.batch(&first.indexable_as()?, &requests).await
        })
    }

    fn search<'a>(&'a self, builder: &'a Builder<M>) -> ScoutFuture<'a, SearchResults> {
        Box::pin(self.perform_search(builder, None))
    }

    fn paginate<'a>(
        &'a self,
        builder: &'a Builder<M>,
        per_page: u64,
        page: u64,
    ) -> ScoutFuture<'a, SearchResults> {
        Box::pin(self.perform_search(builder, Some((per_page, page))))
    }

    fn flush<'a>(&'a self, model: &'a M) -> ScoutFuture<'a, ()> {
        Box::pin(async move {
            self.write(&model.indexable_as()?, "/clear", Method::POST, &Json::Null)
                .await
        })
    }

    fn create_index<'a>(&'a self, _: &'a str, _: &'a Json) -> ScoutFuture<'a, ()> {
        Box::pin(async {
            Err(Error::NotSupported("Algolia 在首次写入时创建索引".into()))
        })
    }

    fn delete_index<'a>(&'a self, name: &'a str) -> ScoutFuture<'a, ()> {
        Box::pin(self.drop_index(name))
    }
}

fn model_key(model: &impl Searchable) -> Result<String> {
    let key = model
        .get_scout_key()
        .ok_or_else(|| Error::InvalidConfiguration("可搜索模型必须有 Scout 主键".into()))?;
    Ok(match jobs::key_to_json(key)? {
        Json::String(value) => value,
        value => value.to_string(),
    })
}

fn search_filters(builder: &Builder<impl Searchable>) -> Result<Option<Vec<String>>> {
    use Operator::{Eq, Ge, Gt, In, Le, Lt, Ne, NotIn};
    let mut expressions = Vec::new();
    let key = builder.model.get_scout_key_name();
    for filter in remote::filters(builder)? {
        let field = if filter.field == key {
            OBJECT_ID
        } else {
            &filter.field
        };
        match filter.operator {
            In | NotIn => {
                let values = filter.value.as_array().expect("Scout 集合筛选由数组构造");
                if filter.operator == In && values.is_empty() {
                    return Ok(None);
                }
                let clauses = values
                    .iter()
                    .map(|value| facet(field, value, filter.operator == NotIn))
                    .collect::<Result<Vec<_>>>()?;
                if filter.operator == In {
                    expressions.push(format!("({})", clauses.join(" OR ")));
                } else {
                    expressions.extend(clauses);
                }
            }
            Eq | Ne => expressions.push(facet(field, &filter.value, filter.operator == Ne)?),
            Lt | Le | Gt | Ge if filter.value.is_number() && field != OBJECT_ID => {
                let op = match filter.operator {
                    Lt => "<",
                    Le => "<=",
                    Gt => ">",
                    _ => ">=",
                };
                expressions.push(format!("{field}{op}{}", filter.value));
            }
            _ => {
                return Err(Error::NotSupported(
                    "Algolia 只支持用数值进行范围筛选".into(),
                ));
            }
        }
    }
    Ok(Some(expressions))
}

fn facet(field: &str, value: &Json, negate: bool) -> Result<String> {
    let value = match value {
        Json::Bool(value) if field != OBJECT_ID => value.to_string(),
        Json::String(value) => format!("'{}'", value.replace('\\', "\\\\").replace('\'', "\\'")),
        Json::Number(value) => format!("'{value}'"),
        _ => {
            return Err(Error::NotSupported(
                "Algolia facet 需要字符串、数值或布尔值".into(),
            ));
        }
    };
    let prefix = if negate { "NOT " } else { "" };
    Ok(format!("{prefix}{field}:{value}"))
}

fn no_hits() -> SearchResults {
    SearchResults {
        raw: json!({"hits":[],"nbHits":0}),
        ..SearchResults::default()
    }
}

fn invalid_header() -> Error {
    Error::InvalidConfiguration("Algolia 凭据包含无效的 HTTP 标头字符".into())
}

fn invalid_url() -> Error {
    Error::InvalidConfiguration("Algolia 服务地址无效".into())
}

fn invalid_response(field: &str) -> Error {
    Error::InvalidConfiguration(format!("Algolia 查询响应缺少有效的 {field}"))
}
