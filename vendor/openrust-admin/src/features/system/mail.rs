//! 后台邮件复用宿主命名邮件器。凭据和网络目的地只由宿主配置。
use crate::{Field, FieldType, SettingsPage};
use openrust::{
    auth::Auth,
    database::Value,
    http::{HttpError, HttpFuture, Request, Response},
    mail::{Mailer, Message},
    routing::Router,
    support::facades::{Config, Mail},
};
use openrust_settings::{SettingsError, SettingsGroup, SettingsResult};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct Channel {
    enabled: bool,
    from_address: String,
    from_name: String,
}

impl SettingsGroup for Channel {
    fn group() -> &'static str {
        "ui_mail"
    }
    fn defaults(config: &dyn openrust::contracts::config::Repository) -> SettingsResult<Self> {
        let sender = config.get("mail.from").unwrap_or_default();
        Ok(Self {
            enabled: false,
            from_address: sender["address"].as_str().unwrap_or_default().into(),
            from_name: sender["name"].as_str().unwrap_or_default().into(),
        })
    }
    fn validate(&self) -> SettingsResult<()> {
        if self.enabled
            && (self.from_address.is_empty()
                || self.from_name.trim().is_empty()
                || self.from_name.chars().any(char::is_control)
                || self.from_address.chars().any(char::is_control))
        {
            return Err(SettingsError::InvalidValue);
        }
        Ok(())
    }
}

impl SettingsPage for Channel {
    fn validate_changes(&self) -> HttpFuture<'_, Result<(), HttpError>> {
        Box::pin(async move {
            if !self.enabled && crate::security::current().await?.email_code {
                return Err(openrust::abort_with(409, "请先关闭邮件验证码登录").into());
            }
            Ok(())
        })
    }
    const LABEL: &'static str = "邮件与短信";
    const PARAMETER_SCOPE: Option<&'static str> = Some("后台使用宿主指定的邮件器");
    const RESETTABLE: bool = true;
    const FIELDS: &'static [Field] = &[
        Field::new("enabled", "启用后台邮件")
            .kind(FieldType::Boolean)
            .writable("required|boolean"),
        Field::new("from_address", "发件邮箱")
            .kind(FieldType::Email)
            .writable("required|max:254"),
        Field::new("from_name", "发件人名称").writable("required|string|max:100"),
    ];
}

pub(crate) struct LoginMail;
impl crate::security::LoginMailer for LoginMail {
    fn ready(&self) -> HttpFuture<'_, Result<bool, HttpError>> {
        Box::pin(async {
            Ok(crate::settings::fresh::<Channel>()
                .await?
                .get()
                .await
                .enabled
                && host_mailer().is_ok())
        })
    }
    fn send<'a>(&'a self, to: &'a str, code: &'a str) -> HttpFuture<'a, Result<(), HttpError>> {
        Box::pin(async move {
            send_admin_mail(
                to,
                "OpenRust Admin Login",
                &format!("登录验证码：{code}。请勿转发。"),
            )
            .await
        })
    }
}

pub(crate) fn routes(router: &mut Router) {
    router
        .post("/settings/ui_mail/send-test", send_test)
        .name("admin.api.settings.ui_mail.send_test")
        .can("admin.settings.ui_mail.view", &[])
        .can("admin.settings.ui_mail.update", &[])
        .middleware_name("throttle:3,1,admin-mail-test");
}

fn host_mailer() -> Result<(&'static str, std::sync::Arc<Mailer>), HttpError> {
    let name = Config::string_or("admin.mailer", "smtp");
    let profiles = Config::get("mail.mailers")?.unwrap_or_default();
    let profile = &profiles[&name];
    let transport = match profile["transport"].as_str() {
        Some("smtp")
            if !profile["url"].as_str().is_some_and(|url| {
                !url.is_empty() && !url.starts_with("smtp://") && !url.starts_with("smtps://")
            }) =>
        {
            "SMTP"
        }
        Some("ses") => "SES",
        Some("ses-v2") => "SESv2",
        _ => return Err(openrust::abort_with(503, "宿主未配置支持的后台邮件器").into()),
    };
    let mailer =
        Mail::mailer(Some(&name)).map_err(|_| openrust::abort_with(503, "后台邮件器配置不可用"))?;
    Ok((transport, mailer))
}

impl Channel {
    async fn send(&self, to: &str, subject: Option<&str>, body: &str) -> Result<(), HttpError> {
        if !self.enabled {
            return Err(openrust::abort_with(409, "请先启用后台邮件并保存").into());
        }
        let (transport, mailer) = host_mailer()?;
        let subject = subject.map_or_else(|| format!("OpenRust Admin {transport}"), str::to_owned);
        let message = Message::new()
            .from((self.from_address.clone(), self.from_name.clone()))
            .to(to.to_owned())
            .subject(subject)
            .text(body.to_owned());
        if !matches!(mailer.send_now(&message).await, Ok(Some(_))) {
            return Err(
                openrust::abort_with(502, "邮件未确认受理，请检查邮件器配置及收件地址").into(),
            );
        }
        Ok(())
    }
}

/// 使用已保存的后台发件人和启停策略，同步提交纯文本邮件至宿主选定的邮件器。
pub async fn send_admin_mail(to: &str, subject: &str, body: &str) -> Result<(), HttpError> {
    crate::settings::fresh::<Channel>()
        .await?
        .get()
        .await
        .send(to, Some(subject), body)
        .await
}

fn send_test(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let input = request
            .json_field(None)
            .await?
            .ok_or_else(|| openrust::abort(422))?;
        if !input
            .as_object()
            .is_some_and(|m| m.len() == 1 && m.contains_key("revision"))
        {
            return Err(openrust::abort(422).into());
        }
        let settings = crate::settings::fresh::<Channel>().await?;
        if input["revision"] != serde_json::json!(settings.revision().await) {
            return Err(openrust::abort_with(409, "邮件设置已变更，请刷新后重试").into());
        }
        let user = Auth::user(request).await?.ok_or(HttpError::NotFound)?;
        let Some(Value::Text(email)) = user.get_auth_attribute("email")? else {
            return Err(openrust::abort_with(422, "当前账号缺少收件邮箱").into());
        };
        settings
            .get()
            .await
            .send(&email, None, "这是一封后台邮件渠道测试邮件，无需回复。")
            .await?;
        Ok(Response::no_content())
    })
}
