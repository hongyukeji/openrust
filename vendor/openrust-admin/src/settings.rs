use crate::{Field, FieldType, resource::Registry};
use openrust::{
    auth::access::GateRegistry,
    contracts::{
        container::Container as _, foundation::Application as _, validation::Validator as _,
    },
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{Router, RoutingError},
    support::facades::{App, Gate, Validator},
    validation::{Data, RuleSet},
};
use openrust_settings::{
    Settings, SettingsError, SettingsGroup, SettingsManager, SettingsResult,
    SettingsServiceProvider,
};
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// 仅公开列出的标量设置，沿用宿主设置组的校验和持久化策略。
pub trait SettingsPage: SettingsGroup {
    const LABEL: &'static str;
    const FIELDS: &'static [Field];
}

/// 登录页和工作区共用的公开品牌，不允许从数据库配置脚本地址。
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Brand {
    title: String,
    primary: String,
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
        if self.title.trim().is_empty() || !valid_primary(&self.primary) {
            return Err(SettingsError::InvalidValue);
        }
        Ok(())
    }
}

impl SettingsPage for Brand {
    const LABEL: &'static str = "后台外观";
    const FIELDS: &'static [Field] = &[
        Field::new("title", "后台名称").writable("required|string|max:60"),
        Field::new("primary", "品牌色").writable("required|string|size:7|hex_color"),
    ];
}

pub(super) async fn boot(
    app: &openrust::foundation::Application,
) -> openrust::support::ProviderResult {
    // 手动装配的宿主可能没有加载设置服务。
    if app.container().bound::<SettingsManager>() {
        SettingsServiceProvider::register_settings::<Brand>(app).await?;
    }
    Ok(())
}

pub(super) fn register_brand(router: &mut Router) -> Result<(), RoutingError> {
    if App::get_container()?.bound::<Settings<Brand>>() {
        register_settings::<Brand>(router)?;
    }
    Ok(())
}

#[cfg(feature = "ui")]
pub(super) async fn apply_brand(config: &mut Value) -> Result<(), HttpError> {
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
    }
    Ok(())
}

/// 在设置类型旁登记页面，宿主仍负责注册 SettingsGroup 的作用域绑定。
#[macro_export]
macro_rules! register_settings {
    ($settings:ty) => {
        $crate::__inventory::submit! {
            $crate::Registration(concat!("settings/", stringify!($settings)), $crate::register_settings::<$settings>)
        }
    };
}

pub(super) fn abilities(group: &str) -> [String; 2] {
    ["view", "update"].map(|name| format!("admin.settings.{group}.{name}"))
}

pub fn register_settings<T: SettingsPage>(router: &mut Router) -> Result<(), RoutingError> {
    let group = T::group();
    let valid = |s: &str| {
        !s.is_empty() && s.len() <= 128 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    };
    let mut keys = BTreeSet::new();
    let registry = App::get_container()?.make::<Registry>()?;
    let mut pages = registry.settings.write().expect("后台设置注册表锁中毒");
    if !valid(group)
        || pages.contains_key(group)
        || T::FIELDS.is_empty()
        || T::FIELDS.iter().any(|f| {
            !valid(f.name)
                || !f.valid_options()
                || !keys.insert(f.name)
                || T::encrypted().contains(&f.name)
                || f.write_rules.is_none()
                || f.sortable
                || f.filterable
        })
    {
        return Err(RoutingError::ExtensionRegistration {
            source: format!("设置组 {group} 重复、包含加密字段或字段定义无效").into(),
        });
    }
    pages.insert(group, T::LABEL);
    drop(pages);
    let gates = App::get_container()?.make::<GateRegistry>()?;
    super::roles::define(&gates, abilities(group));
    let [view, update] = abilities(group);
    let path = format!("/settings/{group}");
    router.group_with(super::api_group(), |router| {
        router
            .get(&path, show::<T>)
            .name(&format!("admin.api.settings.{group}.show"))
            .can(&view, &[]);
        router
            .patch(&path, save::<T>)
            .name(&format!("admin.api.settings.{group}.update"))
            .can(&view, &[])
            .can(&update, &[]);
        Ok(())
    })
}

pub(super) async fn visible(request: &mut Request) -> Result<Vec<Value>, HttpError> {
    let registry = App::make::<Registry>().await?;
    let pages = registry
        .settings
        .read()
        .expect("后台设置注册表锁中毒")
        .clone();
    let gate = Gate::for_request(request).await?;
    let mut result = Vec::new();
    for (group, label) in pages {
        let [view, update] = abilities(group);
        if gate.allows(&view, &[]).await? {
            result.push(
                json!({"group":group,"label":label,"editable":gate.allows(&update,&[]).await?}),
            );
        }
    }
    Ok(result)
}

pub(super) fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(
        async move { Response::json(StatusCode::OK, ApiResult::success(visible(request).await?)) },
    )
}

fn project<T: SettingsPage>(settings: T) -> Result<Value, HttpError> {
    let mut all = serde_json::to_value(settings).map_err(|_| openrust::abort(500))?;
    let mut values = json!({});
    for field in T::FIELDS {
        let value = all[field.name].take();
        let matches = match field.kind {
            FieldType::Boolean => value.is_boolean(),
            FieldType::Integer => value.is_i64(),
            FieldType::Textarea | FieldType::Text => value.is_string(),
        };
        if !matches {
            return Err(openrust::abort(500).into());
        }
        values[field.name] = value;
    }
    Ok(values)
}

fn show<T: SettingsPage>(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let values = project(App::make::<Settings<T>>().await?.get().await)?;
        Response::json(
            StatusCode::OK,
            ApiResult::success(json!({"fields":T::FIELDS,"values":values})),
        )
    })
}

fn failure(error: SettingsError) -> HttpError {
    match error {
        SettingsError::Locked | SettingsError::Conflict => {
            openrust::abort_with(409, "设置已锁定或变更，请刷新后重试").into()
        }
        SettingsError::InvalidValue
        | SettingsError::LimitExceeded
        | SettingsError::UnknownProperty => openrust::abort(422).into(),
        _ => openrust::abort(500).into(),
    }
}

fn save<T: SettingsPage>(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let body = request
            .json_field(None)
            .await?
            .ok_or_else(|| openrust::abort(422))?;
        let changes = body["values"]
            .as_object()
            .filter(|m| !m.is_empty())
            .ok_or_else(|| openrust::abort(422))?;
        if body.as_object().map(|o| o.len()) != Some(2)
            || !body["original"].is_object()
            || changes
                .keys()
                .any(|key| !T::FIELDS.iter().any(|f| f.name == key))
        {
            return Err(openrust::abort(422).into());
        }
        let settings = App::make::<Settings<T>>().await?;
        if project(settings.get().await)? != body["original"] {
            return Err(failure(SettingsError::Conflict));
        }
        let mut rules = RuleSet::parse(
            T::FIELDS
                .iter()
                .filter(|f| changes.contains_key(f.name))
                .map(|f| (f.name, f.write_rules.expect("已验证设置字段"))),
        )?;
        for field in T::FIELDS.iter().filter(|f| changes.contains_key(f.name)) {
            rules = field.with_options(rules)?;
        }
        let input = Validator::make(Data::new(body["values"].clone())?, rules)?
            .validate()
            .await?
            .into_value();
        settings.fill(input).await.map_err(failure)?;
        settings.save().await.map_err(failure)?;
        Ok(Response::no_content())
    })
}
