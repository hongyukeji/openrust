#[cfg(feature = "captcha")]
pub use super::captcha::BuiltinCaptcha;
pub use super::captcha::{CaptchaPrompt, LoginCaptcha};
use openrust::http::{HttpError, HttpFuture};

#[derive(Clone, Copy, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PasswordComposition {
    #[default]
    Length,
    Alphanumeric,
    Mixed,
    Strong,
}

/// 使用产品已配置的邮件通道，禁止回退到日志邮件器。
pub trait LoginMailer: Send + Sync {
    fn ready(&self) -> HttpFuture<'_, Result<bool, HttpError>>;
    fn send<'a>(&'a self, to: &'a str, code: &'a str) -> HttpFuture<'a, Result<(), HttpError>>;
}

/// 可收紧宿主公开注册。登录策略只作用于后台内置登录，宿主仍管理自身登录管线。
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Security {
    pub allow_registration: bool,
    pub password_login: bool,
    pub login_captcha: bool,
    pub email_code: bool,
    pub sms_code: bool,
    pub code_ttl: u64,
    pub code_interval: u64,
    pub code_daily: u64,
    pub code_attempts: u64,
    pub login_mode: String,
    pub password_min: usize,
    pub password_composition: PasswordComposition,
    pub attempts: u64,
    pub decay_seconds: u64,
    pub session_minutes: u64,
}

impl Default for Security {
    fn default() -> Self {
        Self {
            allow_registration: true,
            password_login: true,
            login_captcha: false,
            email_code: false,
            sms_code: false,
            code_ttl: 300,
            code_interval: 60,
            code_daily: 10,
            code_attempts: 5,
            login_mode: "configured".into(),
            password_min: 6,
            password_composition: PasswordComposition::Length,
            attempts: 5,
            decay_seconds: 60,
            session_minutes: 0,
        }
    }
}

impl Security {
    pub(crate) fn password_rule(&self) -> openrust::validation::Rule {
        let rule = openrust::validation::PasswordRule::min(self.password_min);
        match self.password_composition {
            PasswordComposition::Length => rule,
            PasswordComposition::Alphanumeric => rule.letters().numbers(),
            PasswordComposition::Mixed => rule.mixed_case().numbers(),
            PasswordComposition::Strong => rule.mixed_case().numbers().symbols(),
        }
        .into()
    }
}

#[cfg(feature = "settings")]
impl openrust_settings::SettingsGroup for Security {
    fn group() -> &'static str {
        "ui_security"
    }
    fn defaults(
        _: &dyn openrust::contracts::config::Repository,
    ) -> openrust_settings::SettingsResult<Self> {
        Ok(Self::default())
    }
    fn validate(&self) -> openrust_settings::SettingsResult<()> {
        if !matches!(
            self.login_mode.as_str(),
            "configured"
                | "email"
                | "username"
                | "phone"
                | "username_phone"
                | "email_username"
                | "email_phone"
                | "email_username_phone"
        ) || !(self.password_login || self.email_code || self.sms_code)
            || !(60..=600).contains(&self.code_ttl)
            || !(30..=self.code_ttl).contains(&self.code_interval)
            || !(1..=20).contains(&self.code_daily)
            || !(1..=5).contains(&self.code_attempts)
            || !(6..=32).contains(&self.password_min)
            || !(2..=5).contains(&self.attempts)
            || !(60..=900).contains(&self.decay_seconds)
            || !matches!(self.session_minutes, 0 | 5..=1440)
        {
            return Err(openrust_settings::SettingsError::InvalidValue);
        }
        Ok(())
    }
}

#[cfg(feature = "settings")]
impl crate::SettingsPage for Security {
    const LABEL: &'static str = "注册与安全";
    const RESETTABLE: bool = true;
    const PARAMETER_SCOPE: Option<&'static str> = Some("Fortify 公开注册、后台新密码与内置登录");
    fn context() -> Result<Option<serde_json::Value>, HttpError> {
        let registration_routes: Vec<_> = ["register.store", "user.api.register"]
            .into_iter()
            .filter(|name| openrust::support::facades::Url::route(name, &[], false).is_ok())
            .collect();
        Ok(Some(serde_json::json!({
            "host_login":crate::session::host_login()?,
            "configured_fields":crate::session::effective_fields("configured")?,
            "registration_routes":registration_routes
        })))
    }
    fn validate_changes(&self) -> HttpFuture<'_, Result<(), HttpError>> {
        Box::pin(async move {
            // 即使宿主暂时接管登录，也不能保存卸载宿主认证后无法使用的内置策略。
            if self.login_captcha && !super::captcha::ready()? {
                return Err(openrust::abort_with(422, "请先启用图形验证码渲染器").into());
            }
            if self.password_login && crate::session::effective_fields(&self.login_mode)?.is_empty()
            {
                return Err(
                    openrust::abort_with(422, "请至少选择一种部署已开放的密码登录标识").into(),
                );
            }
            if self.email_code && !crate::login_code::ready("email_code").await? {
                return Err(openrust::abort_with(422, "请先配置并启用后台 SMTP 邮件").into());
            }
            if self.sms_code && !crate::login_code::ready("sms_code").await? {
                return Err(openrust::abort_with(422, "请先启用手机号并配置真实短信通道").into());
            }
            Ok(())
        })
    }
    fn validate_actor<'a>(
        &'a self,
        request: &'a mut openrust::http::Request,
    ) -> HttpFuture<'a, Result<(), HttpError>> {
        Box::pin(async move {
            if crate::session::host_login()?
                || (self.password_login
                    && crate::session::has_password_identifier(request, &self.login_mode).await?)
                || crate::login_code::has_destination(request, self).await?
            {
                return Ok(());
            }
            Err(openrust::abort_with(422,"当前账号无法使用所选登录方式。请保留能唯一匹配本人的密码登录标识，或绑定唯一的收件地址并启用对应验证码登录。").into())
        })
    }
    const FIELDS: &'static [crate::Field] = &[
        crate::Field::new("allow_registration", "允许宿主开放注册")
            .kind(crate::FieldType::Boolean)
            .writable("required|boolean"),
        crate::Field::new("password_login", "密码登录")
            .kind(crate::FieldType::Boolean)
            .writable("required|boolean"),
        crate::Field::new("login_captcha", "内置密码登录及验证码发送前验证图片")
            .kind(crate::FieldType::Boolean)
            .writable("required|boolean"),
        crate::Field::new("login_mode", "内置登录方式")
            .writable("required|string")
            .options(&[
                ("configured", "跟随部署配置"),
                ("email", "仅邮箱"),
                ("username", "仅用户名"),
                ("phone", "仅手机号"),
                ("username_phone", "用户名或手机号"),
                ("email_username", "邮箱及已配置的用户名"),
                ("email_phone", "邮箱及已配置的手机号"),
                ("email_username_phone", "用户名、手机号或邮箱"),
            ]),
        crate::Field::new("sms_code", "手机号＋短信验证码")
            .kind(crate::FieldType::Boolean)
            .writable("required|boolean"),
        crate::Field::new("email_code", "邮箱＋邮件验证码")
            .kind(crate::FieldType::Boolean)
            .writable("required|boolean"),
        crate::Field::new("code_ttl", "验证码有效期（秒，60–600）")
            .kind(crate::FieldType::Integer)
            .writable("required|integer|min:60|max:600"),
        crate::Field::new("code_interval", "重发间隔（秒，至少 30）")
            .kind(crate::FieldType::Integer)
            .writable("required|integer|min:30|max:600"),
        crate::Field::new("code_daily", "每个收件地址 24 小时发送上限（1–20）")
            .kind(crate::FieldType::Integer)
            .writable("required|integer|min:1|max:20"),
        crate::Field::new("code_attempts", "单个验证码尝试上限（1–5）")
            .kind(crate::FieldType::Integer)
            .writable("required|integer|min:1|max:5"),
        crate::Field::new("password_min", "密码最少字符数（6–32）")
            .kind(crate::FieldType::Integer)
            .writable("required|integer|min:6|max:32"),
        crate::Field::new("password_composition", "新密码字符要求")
            .writable("required|string")
            .options(&[
                ("length", "仅限制长度"),
                ("alphanumeric", "字母和数字"),
                ("mixed", "大小写字母和数字"),
                ("strong", "大小写字母、数字和符号"),
            ]),
        crate::Field::new("attempts", "登录失败次数上限（2–5）")
            .kind(crate::FieldType::Integer)
            .writable("required|integer|min:2|max:5"),
        crate::Field::new("decay_seconds", "登录限流窗口（60–900 秒）")
            .kind(crate::FieldType::Integer)
            .writable("required|integer|min:60|max:900"),
        crate::Field::new("session_minutes", "内置登录最长会话（分钟，0 或 5–1440）")
            .kind(crate::FieldType::Integer)
            .writable("required|integer|min:0|max:1440"),
    ];
}

pub async fn current() -> Result<Security, HttpError> {
    #[cfg(feature = "settings")]
    {
        use openrust::{contracts::container::Container as _, support::facades::App};
        use openrust_settings::Settings;
        if App::get_container()?.bound::<Settings<Security>>() {
            return Ok(crate::settings::fresh::<Security>().await?.get().await);
        }
    }
    Ok(Security::default())
}
