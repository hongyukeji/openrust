use openrust::config::{ConfigError, Environment, Value};
use serde_json::json;

use super::env::get;

pub(super) fn load(env: &Environment) -> Result<Value, ConfigError> {
    /*
    |--------------------------------------------------------------------------
    | 第三方服务凭据
    |--------------------------------------------------------------------------
    |
    | 通过环境变量配置邮件供应商、Slack 通知与第三方登录所需的凭据。
    | 微信登录集中在 wechat：WECHAT_WEB_* 为网站扫码，
    | WECHAT_OFFICIAL_ACCOUNT_* 为公众号网页授权；各自独立配置凭据及回调。
    | WECHAT_MINI_APP_APPID 与 WECHAT_MINI_APP_SECRET 为小程序凭据，无需回调地址。
    | TWITTER_OAUTH 默认 1 使用 OAuth1，整数 2 使用 OAuth2；
    | TWITTER_SCOPE 为 OAuth1 可选访问级别，与 OAuth2 scopes 分开。
    |
    */
    let slack = openrust::config::slack::Slack::try_from_env(env)?;
    let mut values = json!({
        "wechat": {
            "web": {
                "client_id": get(env, "WECHAT_WEB_CLIENT_ID", Value::Null)?,
                "client_secret": get(env, "WECHAT_WEB_CLIENT_SECRET", Value::Null)?,
                "redirect": get(env, "WECHAT_WEB_REDIRECT_URI", Value::Null)?,
            },
            "official_account": {
                "client_id": get(env, "WECHAT_OFFICIAL_ACCOUNT_CLIENT_ID", Value::Null)?,
                "client_secret": get(env, "WECHAT_OFFICIAL_ACCOUNT_CLIENT_SECRET", Value::Null)?,
                "redirect": get(env, "WECHAT_OFFICIAL_ACCOUNT_REDIRECT_URI", Value::Null)?,
            },
            "mini_app": {
                "app_id": get(env, "WECHAT_MINI_APP_APPID", Value::Null)?,
                "secret": get(env, "WECHAT_MINI_APP_SECRET", Value::Null)?,
            },
        },
        "qq": {
            "client_id": get(env, "QQ_CLIENT_ID", Value::Null)?,
            "client_secret": get(env, "QQ_CLIENT_SECRET", Value::Null)?,
            "redirect": get(env, "QQ_REDIRECT_URI", Value::Null)?,
        },
        "facebook": {
            "client_id": get(env, "FACEBOOK_CLIENT_ID", Value::Null)?,
            "client_secret": get(env, "FACEBOOK_CLIENT_SECRET", Value::Null)?,
            "redirect": get(env, "FACEBOOK_REDIRECT_URI", Value::Null)?,
        },
        "google": {
            "client_id": get(env, "GOOGLE_CLIENT_ID", Value::Null)?,
            "client_secret": get(env, "GOOGLE_CLIENT_SECRET", Value::Null)?,
            "redirect": get(env, "GOOGLE_REDIRECT_URI", Value::Null)?,
        },
        "twitter": {
            "client_id": get(env, "TWITTER_CLIENT_ID", Value::Null)?,
            "client_secret": get(env, "TWITTER_CLIENT_SECRET", Value::Null)?,
            "redirect": get(env, "TWITTER_REDIRECT_URI", Value::Null)?,
            "oauth": get(env, "TWITTER_OAUTH", 1)?,
            "scope": get(env, "TWITTER_SCOPE", Value::Null)?,
        },
        "x": {
            "client_id": get(env, "X_CLIENT_ID", Value::Null)?,
            "client_secret": get(env, "X_CLIENT_SECRET", Value::Null)?,
            "redirect": get(env, "X_REDIRECT_URI", Value::Null)?,
        },
        "github": {
            "client_id": get(env, "GITHUB_CLIENT_ID", Value::Null)?,
            "client_secret": get(env, "GITHUB_CLIENT_SECRET", Value::Null)?,
            "redirect": get(env, "GITHUB_REDIRECT_URI", Value::Null)?,
        },
        "gitlab": {
            "client_id": get(env, "GITLAB_CLIENT_ID", Value::Null)?,
            "client_secret": get(env, "GITLAB_CLIENT_SECRET", Value::Null)?,
            "redirect": get(env, "GITLAB_REDIRECT_URI", Value::Null)?,
            "host": get(env, "GITLAB_HOST", "https://gitlab.com")?,
        },
        "bitbucket": {
            "client_id": get(env, "BITBUCKET_CLIENT_ID", Value::Null)?,
            "client_secret": get(env, "BITBUCKET_CLIENT_SECRET", Value::Null)?,
            "redirect": get(env, "BITBUCKET_REDIRECT_URI", Value::Null)?,
        },
        "linkedin": {
            "client_id": get(env, "LINKEDIN_CLIENT_ID", Value::Null)?,
            "client_secret": get(env, "LINKEDIN_CLIENT_SECRET", Value::Null)?,
            "redirect": get(env, "LINKEDIN_REDIRECT_URI", Value::Null)?,
        },
        "linkedin-openid": {
            "client_id": get(env, "LINKEDIN_OPENID_CLIENT_ID", Value::Null)?,
            "client_secret": get(env, "LINKEDIN_OPENID_CLIENT_SECRET", Value::Null)?,
            "redirect": get(env, "LINKEDIN_OPENID_REDIRECT_URI", Value::Null)?,
        },
        "slack-openid": {
            "client_id": get(env, "SLACK_OPENID_CLIENT_ID", Value::Null)?,
            "client_secret": get(env, "SLACK_OPENID_CLIENT_SECRET", Value::Null)?,
            "redirect": get(env, "SLACK_OPENID_REDIRECT_URI", Value::Null)?,
        },
        "postmark": {"token": get(env, "POSTMARK_TOKEN", Value::Null)?},
        "cloudflare": {
            "account_id": get(env, "CLOUDFLARE_ACCOUNT_ID", Value::Null)?,
            "key": get(env, "CLOUDFLARE_KEY", Value::Null)?,
        },
        "mailgun": {
            "domain": get(env, "MAILGUN_DOMAIN", Value::Null)?,
            "secret": get(env, "MAILGUN_SECRET", Value::Null)?,
            "endpoint": get(env, "MAILGUN_ENDPOINT", Value::Null)?,
        },
        "resend": {"key": get(env, "RESEND_KEY", Value::Null)?},
                "slack": {
            "client_id": slack.client_id,
            "client_secret": slack.client_secret,
            "signing_secret": slack.signing_secret,
            "timeout": slack.timeout.as_secs(),
            "redirect": get(env, "SLACK_REDIRECT_URI", Value::Null)?,
            "notifications": {
                "bot_user_oauth_token": slack.bot_token,
                "channel": get(env, "SLACK_BOT_USER_DEFAULT_CHANNEL", Value::Null)?,
            },
        },
    });
    if openrust::foundation::starter::SES_ENABLED || openrust::foundation::starter::SESV2_ENABLED {
        values["ses"] = json!({
            "key": get(env, "AWS_ACCESS_KEY_ID", Value::Null)?,
            "secret": get(env, "AWS_SECRET_ACCESS_KEY", Value::Null)?,
            "token": get(env, "AWS_SESSION_TOKEN", Value::Null)?,
            "region": get(env, "AWS_DEFAULT_REGION", "us-east-1")?,
        });
    }
    Ok(values)
}
