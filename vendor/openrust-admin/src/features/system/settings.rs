use crate::{Field, FieldType, resources::Registry};
use openrust::{
    auth::access::GateRegistry,
    contracts::{container::Container as _, validation::Validator as _},
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{Router, RoutingError},
    support::facades::{App, Db, Gate, Validator},
    validation::{Data, RuleSet},
};
use openrust_settings::{Settings, SettingsError, SettingsGroup};
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// 仅公开列出的标量设置，沿用宿主设置组的校验和持久化策略。
pub trait SettingsPage: SettingsGroup {
    const LABEL: &'static str;
    /// 在读取页面时提供只读的运行环境信息，不参与保存和恢复。
    fn context() -> Result<Option<Value>, HttpError> {
        Ok(None)
    }
    /// 写入前校验当前部署条件，允许读取和修复部署变更前保存的设置。
    fn validate_changes(&self) -> HttpFuture<'_, Result<(), HttpError>> {
        Box::pin(async { Ok(()) })
    }
    /// 对当前操作者执行附加检查，保存、单参数恢复及整组恢复使用同一入口。
    fn validate_actor<'a>(
        &'a self,
        _request: &'a mut Request,
    ) -> HttpFuture<'a, Result<(), HttpError>> {
        Box::pin(async { Ok(()) })
    }
    /// 仅恢复页面声明的可写字段，宿主分组须显式开启。
    const RESETTABLE: bool = false;
    /// 显式允许参数页展示已登记字段的默认值，并说明其生效范围。
    const PARAMETER_SCOPE: Option<&'static str> = None;
    /// 允许显式发布媒体库图片的文本字段，保存时维护引用并校验附件访问权。
    const PUBLIC_IMAGES: &'static [&'static str] = &[];
    /// 功能开关仅接受显式列出的布尔字段，沿用设置组权限、范围和版本检查。
    const RUNTIME_SWITCHES: &'static [&'static str] = &[];
    /// 启用独立测试端点，并在保存和恢复前执行相同的外部资源检查。
    const PREFLIGHT: bool = false;
    fn preflight(&self) -> HttpFuture<'_, Result<(), HttpError>> {
        Box::pin(async { Ok(()) })
    }
    const FIELDS: &'static [Field];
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

pub(crate) fn abilities(group: &str) -> [String; 2] {
    ["view", "update"].map(|name| format!("admin.settings.{group}.{name}"))
}

#[derive(Clone, Copy)]
pub(crate) struct Page {
    pub label: &'static str,
    pub switches: &'static [&'static str],
    pub describe: fn(&mut Value),
}

pub fn register_settings<T: SettingsPage>(router: &mut Router) -> Result<(), RoutingError> {
    let group = T::group();
    let valid = |s: &str| {
        !s.is_empty() && s.len() <= 128 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    };
    let mut keys = BTreeSet::new();
    let mut switches = BTreeSet::new();
    let registry = App::get_container()?.make::<Registry>()?;
    let mut pages = registry.settings.write().expect("后台设置注册表锁中毒");
    if !valid(group)
        || pages.contains_key(group)
        || T::FIELDS.is_empty()
        || (!T::RUNTIME_SWITCHES.is_empty()
            && (!T::RESETTABLE || T::PARAMETER_SCOPE.is_none_or(|s| s.trim().is_empty())))
        || T::RUNTIME_SWITCHES.iter().any(|key| {
            !switches.insert(*key)
                || !T::FIELDS
                    .iter()
                    .any(|f| f.name == *key && f.kind == FieldType::Boolean)
        })
        || T::PUBLIC_IMAGES.iter().any(|key| {
            !T::FIELDS
                .iter()
                .any(|f| f.name == *key && f.kind == FieldType::Text)
        })
        || T::FIELDS.iter().any(|f| {
            !valid(f.name)
                || f.only_when_required
                || f.range_start().is_some()
                || f.collection_limit().is_some()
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
    pages.insert(
        group,
        Page {
            label: T::LABEL,
            switches: T::RUNTIME_SWITCHES,
            describe: crate::openapi::settings::group::<T>,
        },
    );
    drop(pages);
    let gates = App::get_container()?.make::<GateRegistry>()?;
    crate::roles::define(&gates, abilities(group));
    let [view, update] = abilities(group);
    let path = format!("/settings/{group}");
    router.group_with(crate::api_group(), |router| {
        router
            .get(&path, show::<T>)
            .name(&format!("admin.api.settings.{group}.show"))
            .can(&view, &[]);
        router
            .patch(&path, save::<T, false, false>)
            .name(&format!("admin.api.settings.{group}.update"))
            .can(&view, &[])
            .can(&update, &[]);
        if T::PREFLIGHT {
            router
                .post(&format!("{path}/test"), save::<T, false, true>)
                .name(&format!("admin.api.settings.{group}.test"))
                .can(&view, &[])
                .can(&update, &[]);
        }
        if T::RESETTABLE {
            if T::PARAMETER_SCOPE.is_some() {
                router
                    .post(
                        &format!("{path}/reset/{{parameter}}"),
                        save::<T, true, false>,
                    )
                    .name(&format!("admin.api.settings.{group}.reset_parameter"))
                    .can(&view, &[])
                    .can(&update, &[]);
            }
            router
                .post(&format!("{path}/reset"), save::<T, true, false>)
                .name(&format!("admin.api.settings.{group}.reset"))
                .can(&view, &[])
                .can(&update, &[]);
        }
        Ok(())
    })
}

pub(crate) async fn visible(request: &mut Request) -> Result<Vec<Value>, HttpError> {
    let registry = App::make::<Registry>().await?;
    let pages = registry
        .settings
        .read()
        .expect("后台设置注册表锁中毒")
        .clone();
    let gate = Gate::for_request(request).await?;
    let mut result = Vec::new();
    for (group, page) in pages {
        let [view, update] = abilities(group);
        if gate.allows(&view, &[]).await? {
            let mut item = json!({"group":group,"label":page.label,"editable":gate.allows(&update,&[]).await?});
            if !page.switches.is_empty() {
                item["switches"] = json!(page.switches);
            }
            result.push(item);
        }
    }
    Ok(result)
}

pub fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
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
            FieldType::Textarea
            | FieldType::Text
            | FieldType::Email
            | FieldType::Url
            | FieldType::Date
            | FieldType::Time
            | FieldType::UtcDateTime => value.is_string(),
        };
        if !matches {
            return Err(openrust::abort(500).into());
        }
        values[field.name] = value;
    }
    Ok(values)
}

// 管理页的显式读取、提交前快照及登录安全决策不能等待其他进程的定期对账。
// refresh 会丢弃作用域内的草稿，只在填充候选值之前调用。
pub(crate) async fn fresh<T: SettingsPage>() -> Result<std::sync::Arc<Settings<T>>, HttpError> {
    let settings = App::make::<Settings<T>>().await?;
    settings.refresh().await.map_err(|_| openrust::abort(503))?;
    Ok(settings)
}

fn show<T: SettingsPage>(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let settings = fresh::<T>().await?;
        let values = project(settings.get().await)?;
        let mut data = json!({"fields":T::FIELDS,"values":values,"resettable":T::RESETTABLE,"public_images":T::PUBLIC_IMAGES});
        if let Some(context) = T::context()? {
            data["context"] = context;
        }
        if let Some(scope) = T::PARAMETER_SCOPE {
            data["scope"] = json!(scope);
            data["revision"] = json!(settings.revision().await);
            for field in T::FIELDS {
                let key = field.name;
                data["parameters"][key] = json!({
                    "default":settings.default_value(key).map_err(failure)?,
                    "overridden":settings.is_overridden(key).await.map_err(failure)?,
                    "locked":settings.is_locked(key).await.map_err(failure)?,
                });
            }
        }
        Response::json(StatusCode::OK, ApiResult::success(data))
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

async fn persist<T: SettingsPage>(
    request: &mut Request,
    settings: &Settings<T>,
    original: &Value,
) -> Result<Response, HttpError> {
    let next = project(settings.get().await)?;
    let changed: Vec<_> = T::PUBLIC_IMAGES
        .iter()
        .copied()
        .filter(|key| next[*key] != original[*key])
        .collect();
    if changed.is_empty() {
        settings.save().await.map_err(failure)?;
        return Ok(Response::no_content());
    }
    let mut images = Vec::new();
    for &field in &changed {
        if let Some(key) = next[field].as_str().and_then(|s| s.strip_prefix("media:")) {
            let id = key
                .parse::<i64>()
                .ok()
                .filter(|id| *id > 0 && id.to_string() == key)
                .ok_or_else(|| openrust::abort(422))?;
            images.push((id, field));
        }
    }
    images.sort_unstable();
    let owner = if images.is_empty() {
        None
    } else {
        if !Gate::allows(request, "admin.media.view", &[]).await? {
            return Err(openrust::abort(403).into());
        }
        if Gate::allows(request, "admin.media.manage_all", &[]).await? {
            None
        } else {
            Some(
                openrust::auth::user_id(request)
                    .await?
                    .and_then(|id| id.0.as_i64())
                    .ok_or_else(|| openrust::abort(403))?,
            )
        }
    };
    let mut tx = Db::begin_transaction().await?;
    for &(id, _) in &images {
        let mut query = tx.table("admin_media").r#where("id", "=", id);
        if let Some(user) = owner {
            query = query.r#where("user_id", "=", user);
        }
        let row = query
            .lock_for_update()
            .first_row()
            .await?
            .ok_or(HttpError::NotFound)?;
        if !matches!(
            row.try_get::<String>("mime")?.as_str(),
            "image/png" | "image/jpeg" | "image/webp"
        ) {
            return Err(openrust::abort(422).into());
        }
    }
    settings.save_in(&mut tx).await.map_err(failure)?;
    for field in changed {
        tx.table("admin_media_references")
            .r#where("settings_group", "=", T::group())
            .r#where("field_name", "=", field)
            .delete()
            .await?;
    }
    for (id, field) in images {
        tx.table("admin_media_references")
            .insert(&[std::collections::BTreeMap::from([
                ("settings_group".into(), T::group().into()),
                ("field_name".into(), field.into()),
                ("media_id".into(), id.into()),
            ])])
            .await?;
    }
    tx.commit().await?;
    Ok(Response::no_content())
}

fn save<T: SettingsPage, const RESET: bool, const TEST: bool>(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    if !matches!(T::group(), "ui_security" | "ui_mail" | "ui_sms") {
        return apply::<T, RESET, TEST>(request);
    }
    // 登录检查与通道启停跨设置组，单组快照无法排除另一节点同时关闭通道。
    Box::pin(async move {
        let mut lock = openrust::cache::Cache::lock(
            "admin:settings:login-channels",
            Some(std::time::Duration::from_secs(30)),
        )
        .map_err(|_| openrust::abort(503))?;
        if !lock
            .acquire_exclusive()
            .await
            .map_err(|_| openrust::abort(503))?
        {
            return Err(failure(SettingsError::Conflict));
        }
        let result = apply::<T, RESET, TEST>(request).await;
        if lock.release().await.is_err() {
            openrust::report(std::io::Error::other("释放登录设置锁失败"));
        }
        result
    })
}

fn apply<T: SettingsPage, const RESET: bool, const TEST: bool>(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let mut body = request
            .json_field(None)
            .await?
            .ok_or_else(|| openrust::abort(422))?;
        // 宿主的空串转 null 中间件也会处理原始快照。设置投影中的文本始终为字符串。
        for key in ["original", "values"] {
            if let Some(map) = body.get_mut(key).and_then(Value::as_object_mut) {
                for field in T::FIELDS {
                    if matches!(
                        field.kind,
                        FieldType::Text
                            | FieldType::Email
                            | FieldType::Url
                            | FieldType::Date
                            | FieldType::Time
                            | FieldType::UtcDateTime
                            | FieldType::Textarea
                    ) && let Some(value) = map.get_mut(field.name)
                        && value.is_null()
                    {
                        *value = Value::String(String::new());
                    }
                }
            }
        }
        let revision = body.get("revision");
        let parameter = request.route("parameter");
        if body.as_object().map(|o| o.len())
            != Some(1 + usize::from(!RESET) + usize::from(revision.is_some()))
            || (parameter.is_some() && revision.is_none())
            || revision
                .is_some_and(|v| T::PARAMETER_SCOPE.is_none() || !(v.is_null() || v.is_string()))
            || !body["original"].is_object()
        {
            return Err(openrust::abort(422).into());
        }
        let settings = fresh::<T>().await?;
        if let Some(revision) = revision
            && *revision != json!(settings.revision().await)
        {
            return Err(failure(SettingsError::Conflict));
        }
        if RESET {
            if project(settings.get().await)? != body["original"] {
                return Err(failure(SettingsError::Conflict));
            }
            if let Some(key) = parameter {
                let field = T::FIELDS
                    .iter()
                    .find(|f| f.name == key)
                    .ok_or(HttpError::NotFound)?;
                settings.reset(field.name).await.map_err(failure)?;
                #[cfg(feature = "activitylog")]
                request
                    .parts_mut()
                    .extensions
                    .insert(crate::audit::ActionInfo(field.name, Vec::new()));
            } else {
                for field in T::FIELDS {
                    settings.reset(field.name).await.map_err(failure)?;
                }
            }
            settings.get().await.validate_changes().await?;
            settings.get().await.validate_actor(request).await?;
            if T::PREFLIGHT {
                settings.get().await.preflight().await?;
            }
            return persist(request, &settings, &body["original"]).await;
        }
        let changes = body["values"]
            .as_object()
            .filter(|m| !m.is_empty())
            .ok_or_else(|| openrust::abort(422))?;
        if changes
            .keys()
            .any(|key| !T::FIELDS.iter().any(|f| f.name == key))
        {
            return Err(openrust::abort(422).into());
        }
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
            rules = field.with_constraints(rules, None)?;
        }
        let input = Validator::make(Data::new(body["values"].clone())?, rules)?
            .validate()
            .await?
            .into_value();
        settings.fill(input).await.map_err(failure)?;
        settings.get().await.validate_changes().await?;
        settings.get().await.validate_actor(request).await?;
        #[cfg(feature = "activitylog")]
        if !TEST
            && changes.len() == 1
            && let Some(field) = T::FIELDS.iter().find(|f| changes.contains_key(f.name))
        {
            request
                .parts_mut()
                .extensions
                .insert(crate::audit::ActionInfo(field.name, Vec::new()));
        }
        if T::PREFLIGHT {
            settings.get().await.preflight().await?;
        }
        if TEST {
            return Ok(Response::no_content());
        }
        persist(request, &settings, &body["original"]).await
    })
}
