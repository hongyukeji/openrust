use crate::{Field, SettingsPage, register_settings};
#[cfg(feature = "ui")]
use openrust::http::HttpError;
use openrust::{
    contracts::{container::Container as _, foundation::Application as _},
    routing::{Router, RoutingError},
    support::facades::App,
};
use openrust_settings::{
    Settings, SettingsError, SettingsGroup, SettingsManager, SettingsResult,
    SettingsServiceProvider,
};
#[cfg(feature = "ui")]
use serde_json::{Value, json};
/// 登录页和工作区共用的公开品牌，不允许从数据库配置脚本地址。
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Brand {
    title: String,
    primary: String,
    #[serde(default)]
    logo: String,
    #[serde(default)]
    background: String,
    #[serde(default)]
    watermark: bool,
    #[serde(default = "default_layout")]
    layout: String,
}

fn default_layout() -> String {
    "side".into()
}

fn valid_primary(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

impl SettingsGroup for Brand {
    fn group() -> &'static str {
        "ui_brand"
    }

    fn defaults(config: &dyn openrust::contracts::config::Repository) -> SettingsResult<Self> {
        let admin = config.get("admin").unwrap_or_default();
        Ok(Self {
            logo: String::new(),
            background: String::new(),
            watermark: admin["brand_watermark"].as_bool().unwrap_or(false),
            layout: admin["brand_layout"]
                .as_str()
                .filter(|value| matches!(*value, "side" | "top" | "mixed"))
                .map(str::to_owned)
                .unwrap_or_else(default_layout),
            title: admin["title"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("OpenRust Admin")
                .to_owned(),
            primary: admin["primary"]
                .as_str()
                .filter(|s| valid_primary(s))
                .unwrap_or("#1677ff")
                .to_owned(),
        })
    }

    fn validate(&self) -> SettingsResult<()> {
        if self.title.trim().is_empty()
            || !matches!(self.layout.as_str(), "side" | "top" | "mixed")
            || !valid_primary(&self.primary)
            || !crate::website::image(&self.logo)
            || !crate::website::image(&self.background)
        {
            return Err(SettingsError::InvalidValue);
        }
        Ok(())
    }
}

impl SettingsPage for Brand {
    const PUBLIC_IMAGES: &'static [&'static str] = &["logo", "background"];
    const RESETTABLE: bool = true;
    const PARAMETER_SCOPE: Option<&'static str> = Some("后台登录页与工作区");
    const LABEL: &'static str = "后台外观";
    const FIELDS: &'static [Field] = &[
        Field::new("title", "后台名称").writable("required|string|max:60"),
        Field::new("primary", "品牌色").writable("required|string|size:7|hex_color"),
        Field::new("logo", "后台 Logo").writable("string|max:255"),
        Field::new("background", "登录背景").writable("string|max:255"),
        Field::new("layout", "默认布局")
            .radio()
            .writable("required|string")
            .options(&[
                ("side", "左侧菜单"),
                ("top", "顶部菜单"),
                ("mixed", "混合布局"),
            ]),
        Field::new("watermark", "工作区账号水印")
            .checkbox()
            .writable("required|boolean"),
    ];
}

pub(crate) async fn boot(
    app: &openrust::foundation::Application,
) -> openrust::support::ProviderResult {
    // 手动装配的宿主可能没有加载设置服务。
    if app.container().bound::<SettingsManager>() {
        app.container()
            .singleton::<dyn crate::security::LoginMailer, _>(|_| {
                Ok(std::sync::Arc::new(crate::mail::LoginMail))
            })?;
        SettingsServiceProvider::register_settings::<crate::uploads::Uploads>(app).await?;
        SettingsServiceProvider::register_settings::<Brand>(app).await?;
        SettingsServiceProvider::register_settings::<crate::mail::Channel>(app).await?;
        #[cfg(feature = "sms")]
        if app.container().bound::<openrust_sms::SmsManager>() {
            SettingsServiceProvider::register_settings::<crate::sms::Channel>(app).await?;
        }
        SettingsServiceProvider::register_settings::<crate::security::Security>(app).await?;
        let gates = app.make::<openrust::auth::access::GateRegistry>().await?;
        if !gates.for_user(None).has("fortify.registration") {
            gates.define_guest("fortify.registration", |_, _| {
                Box::pin(async { Ok(crate::security::current().await?.allow_registration.into()) })
            });
        }
        SettingsServiceProvider::register_settings::<crate::Website>(app).await?;
    }
    Ok(())
}

pub(crate) fn register_brand(router: &mut Router) -> Result<(), RoutingError> {
    if App::get_container()?.bound::<Settings<Brand>>() {
        register_settings::<crate::uploads::Uploads>(router)?;
        register_settings::<Brand>(router)?;
        register_settings::<crate::mail::Channel>(router)?;
        #[cfg(feature = "sms")]
        if App::get_container()?.bound::<Settings<crate::sms::Channel>>() {
            register_settings::<crate::sms::Channel>(router)?;
            router.group_with(crate::panel::api_group(), |router| {
                crate::sms::routes(router);
                Ok(())
            })?;
        }
        router.group_with(crate::panel::api_group(), |router| {
            crate::mail::routes(router);
            Ok(())
        })?;
        register_settings::<crate::security::Security>(router)?;
        register_settings::<crate::Website>(router)?;
    }
    Ok(())
}

#[cfg(feature = "ui")]
pub(crate) async fn apply_brand(config: &mut Value) -> Result<(), HttpError> {
    if App::get_container()?.bound::<Settings<Brand>>() {
        // 安装器在迁移前也能打开登录页。品牌读取失败时沿用宿主配置，设置 API 仍报告错误。
        let Ok(settings) = App::make::<Settings<Brand>>().await else {
            openrust::report(std::io::Error::other(
                "无法读取后台品牌设置，已沿用应用配置",
            ));
            return Ok(());
        };
        let brand = settings.get().await;
        config["title"] = json!(brand.title);
        config["primary"] = json!(brand.primary);
        config["brand_logo"] = json!(brand.logo);
        config["brand_background"] = json!(brand.background);
        config["brand_layout"] = json!(brand.layout);
        config["brand_watermark"] = json!(brand.watermark);
        if let Ok(settings) = App::make::<Settings<crate::Website>>().await {
            let website = settings.get().await;
            config["website_name"] = json!(website.name);
            config["website_icon"] = json!(website.icon);
            if brand.logo.is_empty() {
                config["brand_logo"] = json!(website.logo);
            }
        }
    }
    Ok(())
}
