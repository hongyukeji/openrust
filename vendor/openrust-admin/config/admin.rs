use openrust::config::{ConfigError, Environment, Value};

pub(super) fn load(_env: &Environment) -> Result<Value, ConfigError> {
    // 仅登记宿主实际具备的唯一登录字段。运行时已保存的站点设置优先。
    Ok(serde_json::json!({
        "login_fields": ["email"],
        "title": "OpenRust Admin",
        "menu_depth": 4,
        "schema_tables": {},
        "cache_scopes": {},
        "cache_locks": {},
        "brand_layout": "side",
        "brand_watermark": false
    }))
}
