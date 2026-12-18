use openrust::http::HttpError;

/// 仅收紧后台内置登录和密码写入。宿主认证管线仍自行控制其登录策略。
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Security {
    pub password_min: usize,
    pub attempts: u64,
    pub decay_seconds: u64,
}

impl Default for Security {
    fn default() -> Self {
        Self {
            password_min: 12,
            attempts: 5,
            decay_seconds: 60,
        }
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
        if !(12..=32).contains(&self.password_min)
            || !(2..=5).contains(&self.attempts)
            || !(60..=900).contains(&self.decay_seconds)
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
    const PARAMETER_SCOPE: Option<&'static str> = Some("后台新密码与内置登录，宿主认证除外");
    const FIELDS: &'static [crate::Field] = &[
        crate::Field::new("password_min", "密码最少字符数（12–32）")
            .kind(crate::FieldType::Integer)
            .writable("required|integer|min:12|max:32"),
        crate::Field::new("attempts", "登录失败次数上限（2–5）")
            .kind(crate::FieldType::Integer)
            .writable("required|integer|min:2|max:5"),
        crate::Field::new("decay_seconds", "登录限流窗口（60–900 秒）")
            .kind(crate::FieldType::Integer)
            .writable("required|integer|min:60|max:900"),
    ];
}

pub async fn current() -> Result<Security, HttpError> {
    #[cfg(feature = "settings")]
    {
        use openrust::{contracts::container::Container as _, support::facades::App};
        use openrust_settings::Settings;
        if App::get_container()?.bound::<Settings<Security>>() {
            return Ok(App::make::<Settings<Security>>().await?.get().await);
        }
    }
    Ok(Security::default())
}
