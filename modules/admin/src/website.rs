use openrust_admin::{Field, SettingsPage};
use openrust_settings::{SettingsError, SettingsGroup, SettingsResult};

/// 站点公开资料。宿主可通过 Settings<Website> 读取，不包含凭据或后台访问策略。
#[derive(Clone, serde::Serialize, serde::Deserialize, Default)]
pub struct Website {
    pub name: String,
    pub description: String,
    pub logo: String,
    pub icon: String,
    pub timezone: String,
    pub locale: String,
    pub copyright: String,
    pub contact: String,
    pub icp: String,
    pub police: String,
    pub keywords: String,
}

pub(super) fn image(path: &str) -> bool {
    path.is_empty()
        || path.strip_prefix("media:").is_some_and(|s| {
            s.parse::<i64>()
                .is_ok_and(|id| id > 0 && id.to_string() == s)
        })
        || (path.starts_with('/')
            && !path.contains("//")
            && !path.contains("..")
            && path
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'-' | b'_'))
            && matches!(
                path.rsplit('.').next(),
                Some("png" | "jpg" | "jpeg" | "ico" | "webp")
            ))
}

impl SettingsGroup for Website {
    fn group() -> &'static str {
        "website"
    }
    fn defaults(config: &dyn openrust::contracts::config::Repository) -> SettingsResult<Self> {
        let app = config.get("app").unwrap_or_default();
        let value = |key: &str, default: &str| {
            app[key]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(default)
                .to_owned()
        };
        Ok(Self {
            name: value("name", "OpenRust"),
            timezone: value("timezone", "UTC"),
            locale: value("locale", "en"),
            ..Self::default()
        })
    }
    fn validate(&self) -> SettingsResult<()> {
        if self.name.trim().is_empty()
            || !image(&self.icon)
            || !image(&self.logo)
            || openrust::support::Date::timezone(&self.timezone).is_err()
            || self.locale.is_empty()
            || !self
                .locale
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        {
            return Err(SettingsError::InvalidValue);
        }
        Ok(())
    }
}

impl SettingsPage for Website {
    const PUBLIC_IMAGES: &'static [&'static str] = &["logo", "icon"];
    const RESETTABLE: bool = true;
    const PARAMETER_SCOPE: Option<&'static str> = Some("网站公开资料与站点标识");
    const LABEL: &'static str = "网站设置";
    const FIELDS: &'static [Field] = &[
        Field::new("name", "站点名称").writable("required|string|max:100"),
        Field::new("description", "网站描述").writable("string|max:500"),
        Field::new("logo", "Logo 路径").writable("string|max:255"),
        Field::new("icon", "站点图标路径").writable("string|max:255"),
        Field::new("timezone", "时区").writable("required|string|max:64|timezone"),
        Field::new("locale", "默认语言").writable("required|string|max:35"),
        Field::new("copyright", "版权").writable("string|max:180"),
        Field::new("contact", "公开联系方式").writable("string|max:180"),
        Field::new("icp", "ICP备案").writable("string|max:100"),
        Field::new("police", "公安备案").writable("string|max:100"),
        Field::new("keywords", "SEO 关键词").writable("string|max:255"),
    ];
}
