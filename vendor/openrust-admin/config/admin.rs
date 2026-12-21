use openrust::config::{ConfigError, Environment, Value};

pub(super) fn load(env: &Environment) -> Result<Value, ConfigError> {
    // 仅登记宿主实际具备的唯一登录字段。运行时已保存的站点设置优先。
    Ok(serde_json::json!({
        "login_fields": ["email"],
        // 后台只接受宿主登记的 SMTP 或 SES 邮件器。
        "mailer": env.get_utf8("ADMIN_MAILER")?.unwrap_or("smtp"),
        // 个人 OAuth 客户端只接受此清单内完整匹配的 HTTPS 回调地址。
        "passport_redirects": [],
        // 指定宿主 OIDC 登录入口后关闭内置密码和验证码登录。空数组会暂停所有 OIDC 入口。
        "oidc_providers": null,
        "title": "OpenRust Admin",
        "menu_depth": 4,
        "schema_tables": {},
        "cache_scopes": {},
        "cache_locks": {},
        "brand_layout": "side",
        "brand_watermark": false
    }))
}
