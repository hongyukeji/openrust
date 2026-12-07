use openrust::config::{ConfigError, Environment};
use serde_json::{Value, json};
pub fn load(env: &Environment) -> Result<Value, ConfigError> {
    /*
    |--------------------------------------------------------------------------
    | 默认搜索引擎与索引前缀
    |--------------------------------------------------------------------------
    | SCOUT_DRIVER 默认 collection；SCOUT_PREFIX 默认空字符串。
    */
    let boolean = |key: &str, default: bool| -> Result<bool, ConfigError> {
        match env.get_utf8(key)?.map(str::to_ascii_lowercase).as_deref() {
            None => Ok(default),
            Some("true" | "(true)" | "1") => Ok(true),
            Some("false" | "(false)" | "0") => Ok(false),
            _ => Err(ConfigError::InvalidType {
                key: key.into(),
                expected: "a boolean",
            }),
        }
    };
    let driver = env.get_utf8("SCOUT_DRIVER")?.unwrap_or("collection");
    let prefix = env.get_utf8("SCOUT_PREFIX")?.unwrap_or("");
    let integer = |key: &str, default| -> Result<u64, ConfigError> {
        env.get_utf8(key)?.map_or(Ok(default), |value| {
            value.parse().map_err(|_| ConfigError::InvalidType {
                key: key.into(),
                expected: "a non-negative integer",
            })
        })
    };
    /*
    |--------------------------------------------------------------------------
    | 模型同步、事务与软删除
    |--------------------------------------------------------------------------
    | SCOUT_QUEUE、SCOUT_AFTER_COMMIT 和 SCOUT_SOFT_DELETE 默认关闭。
    | 队列连接与队列名称可在编译型配置的 queue 对象中指定。
    */
    Ok(
        json!({"driver":driver,"prefix":prefix,"queue":boolean("SCOUT_QUEUE",false)?,
        "after_commit":boolean("SCOUT_AFTER_COMMIT",false)?,
        "soft_delete":boolean("SCOUT_SOFT_DELETE",false)?,
        "chunk":{"searchable":500,"unsearchable":500},
        "identify":boolean("SCOUT_IDENTIFY",false)?,
        "algolia":{
            "id":env.get_utf8("ALGOLIA_APP_ID")?,
            "secret":env.get_utf8("ALGOLIA_SECRET")?,
            "base_url":env.get_utf8("ALGOLIA_BASE_URL")?,
            "fallback_urls":env.get_utf8("ALGOLIA_FALLBACK_URLS")?.map(|urls| {
                if urls.trim().is_empty() {
                    Vec::new()
                } else {
                    urls.split(',').map(str::trim).collect::<Vec<_>>()
                }
            }),
            "connect_timeout":integer("ALGOLIA_CONNECT_TIMEOUT",2)?,
            "read_timeout":integer("ALGOLIA_READ_TIMEOUT",5)?,
            "write_timeout":integer("ALGOLIA_WRITE_TIMEOUT",30)?,
            "max_rate_limit_retries":integer("ALGOLIA_MAX_RATE_LIMIT_RETRIES",3)?,
            "batch_size":integer("ALGOLIA_BATCH_SIZE",1000)?,
            "index-settings":{}
        },
        "meilisearch":{
            "host":env.get_utf8("MEILISEARCH_HOST")?.unwrap_or("http://localhost:7700"),
            "key":env.get_utf8("MEILISEARCH_KEY")?,
            "index-settings":{},
            "model-settings":{}
        },
        "typesense":{
            "client-settings":{
                "api_key":env.get_utf8("TYPESENSE_API_KEY")?,
                "nodes":[{
                    "host":env.get_utf8("TYPESENSE_HOST")?.unwrap_or("localhost"),
                    "port":env.get_utf8("TYPESENSE_PORT")?.unwrap_or("8108"),
                    "protocol":env.get_utf8("TYPESENSE_PROTOCOL")?.unwrap_or("http"),
                    "path":env.get_utf8("TYPESENSE_PATH")?.unwrap_or("")
                }]
            },
            "model-settings":{},
            "import_action":env.get_utf8("TYPESENSE_IMPORT_ACTION")?.unwrap_or("upsert")
        },
        "turbopuffer":{
            "api_key":env.get_utf8("TURBOPUFFER_API_KEY")?,
            "region":env.get_utf8("TURBOPUFFER_REGION")?.unwrap_or("gcp-us-central1"),
            "base_url":env.get_utf8("TURBOPUFFER_BASE_URL")?,
            "timeout":integer("TURBOPUFFER_TIMEOUT",60)?,
            "connect_timeout":integer("TURBOPUFFER_CONNECT_TIMEOUT",5)?,
            "retries":integer("TURBOPUFFER_RETRIES",3)?,
            "model-settings":{}
        }}),
    )
}
