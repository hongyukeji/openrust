//! 可信模板的对象调用边界；服务生命周期和解析仍由现有应用容器负责。
use std::{fmt, sync::Arc};

use super::{ViewError, ViewFuture, ViewResult, ViewValue, rendering::render_error};
use crate::{
    container::{
        EnvironmentQuery, EnvironmentResult, ParameterKey, ParameterOverrides, ParameterValue,
    },
    contracts::{config::Repository, container::Container as _, foundation::Application as _},
    database::{
        DatabaseResult, Value,
        eloquent::{Collection, Model, model_identity},
    },
    foundation::Application,
    support::facades::{App, Facade, WeakContextSnapshot, context_snapshot},
};
type ObjectResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Rust 服务显式公开给模板的调用接口，不依赖运行时反射。
/// 使用现有 ClassProjection 或 dyn ViewObject 容器绑定暴露实际服务。
pub trait ViewObject: std::any::Any + Send + Sync + 'static {
    /// 返回供诊断显示的 Rust 类型名称。
    #[doc(hidden)]
    fn diagnostic_type_name(&self) -> &'static str {
        std::any::type_name::<Self>()
    }

    /// 对象严格比较使用服务实例身份，而非临时适配器的地址。
    fn identity(&self) -> usize {
        std::ptr::from_ref(self).cast::<()>().addr()
    }
    /// 显式公开只读属性与JSON投影；默认服务对象仍不可序列化。
    fn properties(&self) -> Option<&super::ViewData> {
        None
    }
    fn property(&self, name: &str) -> ViewResult<Option<ViewValue>> {
        Ok(self
            .properties()
            .and_then(|properties| properties.get(name))
            .cloned())
    }
    fn call(&self, method: &str, arguments: &[ViewValue]) -> ViewResult<ViewValue>;

    /// HTTP 渲染由已有请求桥接执行异步调用；同步实现无需重复适配。
    fn call_async<'a>(
        &'a self,
        method: &'a str,
        arguments: Vec<ViewValue>,
    ) -> ViewFuture<'a, ViewResult<ViewValue>> {
        Box::pin(async move { self.call(method, &arguments) })
    }
}

// 显式信任的标记是数据，没有服务句柄或模板方法。
pub(super) struct TrustedMarkup(pub(super) crate::http::Html);

impl ViewObject for TrustedMarkup {
    fn call(&self, _: &str, _: &[ViewValue]) -> ViewResult<ViewValue> {
        Err(render_error("HTML 标记无法调用模板方法。"))
    }
}

/// 可调用对象受应用／请求作用域约束；纯数据按自身类型投影。
#[derive(Clone)]
pub struct ObjectValue {
    value: Arc<dyn ViewObject>,
    context: WeakContextSnapshot,
}
impl ObjectValue {
    pub(super) fn new(value: Arc<dyn ViewObject>) -> Self {
        Self {
            value,
            context: context_snapshot().downgrade(),
        }
    }

    pub(super) fn trusted_markup(&self) -> Option<&str> {
        let markup = (&*self.value as &dyn std::any::Any).downcast_ref::<TrustedMarkup>()?;
        Some(markup.0.as_str())
    }

    pub(super) fn from_model(model: &impl Model) -> DatabaseResult<Self> {
        let (key, table, connection) = model_identity(model);
        let properties = model
            .to_array()?
            .into_iter()
            .map(|(name, value)| (name, ViewValue::from(value)))
            .collect();
        Ok(Self::new(Arc::new(ModelViewObject {
            key: key.clone(),
            table,
            connection: connection.map(str::to_owned),
            properties,
        })))
    }

    pub(crate) fn model_identity(&self) -> Option<(&Value, &'static str, Option<&str>)> {
        let model = (&*self.value as &dyn std::any::Any).downcast_ref::<ModelViewObject>()?;
        Some((&model.key, model.table, model.connection.as_deref()))
    }

    pub(super) fn from_model_collection<M: Model>(models: &Collection<M>) -> DatabaseResult<Self> {
        let entries = models
            .entries()
            .map(|(key, model)| Ok((key.to_string(), ViewValue::from_model(model)?)))
            .collect::<DatabaseResult<_>>()?;
        Ok(Self::new(Arc::new(ModelCollectionViewObject(entries))))
    }

    pub(crate) fn model_collection(&self) -> Option<&super::ViewData> {
        let collection =
            (&*self.value as &dyn std::any::Any).downcast_ref::<ModelCollectionViewObject>()?;
        Some(&collection.0)
    }

    pub(super) fn model_collection_for_render(&self) -> Option<&super::ViewData> {
        self.check().ok()?;
        self.model_collection()
    }
    fn check(&self) -> ViewResult<()> {
        if !self.context.is_current() {
            Err(render_error("视图服务对象已离开所属应用或请求作用域。"))
        } else {
            Ok(())
        }
    }
    pub(super) fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if let Some(markup) = self.trusted_markup() {
            return serializer.serialize_str(markup);
        }
        self.check().map_err(serde::ser::Error::custom)?;
        let _guard = ProjectionGuard::enter(Arc::as_ptr(&self.value).cast::<()>().addr())
            .map_err(serde::ser::Error::custom)?;
        if let Some(entries) = self.model_collection()
            && entries
                .keys()
                .enumerate()
                .all(|(index, key)| key == &index.to_string())
        {
            return serializer.collect_seq(entries.values());
        }
        let properties = self
            .value
            .properties()
            .ok_or_else(|| serde::ser::Error::custom("视图服务对象不能序列化。"))?;
        serde::Serialize::serialize(properties, serializer)
    }
    pub(super) fn diagnostic_type_name(&self) -> &'static str {
        self.value.diagnostic_type_name()
    }

    pub(super) fn properties(&self) -> Option<&super::ViewData> {
        self.check().ok()?;
        self.value.properties()
    }
    pub(super) fn property(&self, name: &str) -> ViewResult<Option<ViewValue>> {
        self.check()?;
        self.value.property(name)
    }
    pub(super) fn call(&self, method: &str, arguments: &[ViewValue]) -> ViewResult<ViewValue> {
        self.check()?;
        self.value.call(method, arguments)
    }
    pub(super) async fn call_async(
        &self,
        method: &str,
        arguments: Vec<ViewValue>,
    ) -> ViewResult<ViewValue> {
        self.check()?;
        self.value.call_async(method, arguments).await
    }
}

struct ModelViewObject {
    key: Value,
    table: &'static str,
    connection: Option<String>,
    properties: super::ViewData,
}

impl ViewObject for ModelViewObject {
    fn properties(&self) -> Option<&super::ViewData> {
        Some(&self.properties)
    }

    fn call(&self, _: &str, _: &[ViewValue]) -> ViewResult<ViewValue> {
        Err(render_error("视图模型快照仅提供属性读取。"))
    }
}

struct ModelCollectionViewObject(super::ViewData);

impl ViewObject for ModelCollectionViewObject {
    fn properties(&self) -> Option<&super::ViewData> {
        Some(&self.0)
    }

    fn call(&self, _: &str, _: &[ViewValue]) -> ViewResult<ViewValue> {
        Err(render_error("视图模型集合快照仅提供条目读取。"))
    }
}
impl fmt::Debug for ObjectValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ViewObject(<service>)")
    }
}
impl PartialEq for ObjectValue {
    fn eq(&self, other: &Self) -> bool {
        self.value.as_ref().type_id() == other.value.as_ref().type_id()
            && self.value.identity() == other.value.identity()
    }
}

pub(super) fn application() -> ViewResult<ViewValue> {
    let app = App::get_facade_root().map_err(|source| ViewError::RenderFailed(Box::new(source)))?;
    Ok(ViewValue::from_object(Arc::new(ApplicationObject(
        Arc::downgrade(&app),
    ))))
}
struct ApplicationObject(std::sync::Weak<Application>);
struct ConfigurationObject(Arc<dyn Repository>);

fn arity(arguments: &[ViewValue], minimum: usize, maximum: usize) -> ViewResult<()> {
    if (minimum..=maximum).contains(&arguments.len()) {
        Ok(())
    } else {
        Err(render_error("模板方法参数数量不正确。"))
    }
}
fn string(value: &ViewValue) -> ViewResult<&str> {
    value
        .as_str()
        .ok_or_else(|| render_error("模板方法参数必须是字符串。"))
}
fn parameters(value: Option<&ViewValue>) -> ViewResult<ParameterOverrides> {
    let mut parameters = ParameterOverrides::new();
    let entries: Vec<_> = match value {
        None => Vec::new(),
        Some(ViewValue::Array(values)) => values
            .iter()
            .enumerate()
            .map(|(i, v)| (ParameterKey::Index(i as i64), v))
            .collect(),
        Some(ViewValue::Object(values)) => values
            .iter()
            .map(|(key, value)| (ParameterKey::name(key.as_str()), value))
            .collect(),
        _ => return Err(render_error("服务构造参数必须是数组。")),
    };
    for (key, value) in entries {
        // 模板动态参数以原生标量进入已有类型化容器；复合值保留 ViewValue。
        let value = match value {
            ViewValue::Null => ParameterValue::null(),
            ViewValue::String(value) => ParameterValue::new(value.clone()),
            ViewValue::Bool(value) => ParameterValue::new(*value),
            ViewValue::Number(value) if value.is_i64() => {
                ParameterValue::new(value.as_i64().unwrap())
            }
            ViewValue::Number(value) if value.is_u64() => {
                ParameterValue::new(value.as_u64().unwrap())
            }
            ViewValue::Number(value) => ParameterValue::new(value.as_f64().unwrap()),
            value => ParameterValue::new(value.clone()),
        };
        parameters.insert(key, value);
    }
    Ok(parameters)
}
impl ApplicationObject {
    fn application(&self) -> ObjectResult<Arc<Application>> {
        self.0
            .upgrade()
            .ok_or_else(|| render_error("模板所属应用已结束。").into())
    }
    fn resolve(&self, arguments: &[ViewValue]) -> ObjectResult<ViewValue> {
        arity(arguments, 1, 2)?;
        let key = string(&arguments[0])?;
        let parameters = parameters(arguments.get(1))?;
        let app = self.application()?;
        let container = app.container();
        let canonical = container.get_alias(key)?;
        if canonical == container.get_alias("app")? {
            let _ = container.make_with_named::<Application>("app", parameters)?;
            return Ok(ViewValue::from_object(Arc::new(Self(self.0.clone()))));
        }
        if canonical == container.get_alias("config")? {
            return Ok(ViewValue::from_object(Arc::new(ConfigurationObject(
                container.make_with_named("config", parameters)?,
            ))));
        }
        Ok(ViewValue::from_object(
            container.make_with_named::<dyn ViewObject>(key, parameters)?,
        ))
    }
    async fn resolve_async(&self, arguments: &[ViewValue]) -> ObjectResult<ViewValue> {
        arity(arguments, 1, 2)?;
        let key = string(&arguments[0])?;
        let parameters = parameters(arguments.get(1))?;
        let app = self.application()?;
        let container = app.container();
        let canonical = container.get_alias(key)?;
        if canonical == container.get_alias("app")? || canonical == container.get_alias("config")? {
            return self.resolve(arguments);
        }
        Ok(ViewValue::from_object(
            app.make_with_named::<dyn ViewObject>(key, parameters)
                .await?,
        ))
    }
}
impl ApplicationObject {
    fn invoke(&self, method: &str, arguments: &[ViewValue]) -> ObjectResult<ViewValue> {
        let app = self.application()?;
        match method {
            "make" | "makeWith" => self.resolve(arguments),
            "currentLocale" | "getLocale" => {
                arity(arguments, 0, 0)?;
                Ok(app.current_locale()?.into())
            }
            "isLocale" => {
                arity(arguments, 1, 1)?;
                Ok(app.is_locale(string(&arguments[0])?)?.into())
            }
            "getFallbackLocale" => {
                arity(arguments, 0, 0)?;
                Ok(app.get_fallback_locale()?.into())
            }
            "version" => {
                arity(arguments, 0, 0)?;
                Ok(app.version().into())
            }
            "bound" | "has" | "resolved" | "isShared" => {
                arity(arguments, 1, 1)?;
                let key = string(&arguments[0])?;
                let app = self.application()?;
                let container = app.container();
                Ok(match method {
                    "bound" | "has" => container.has(key),
                    "resolved" => container.resolved(key)?,
                    _ => container.is_shared(key),
                }
                .into())
            }
            "environment" => {
                let values = if let [ViewValue::Array(values)] = arguments {
                    values.as_slice()
                } else {
                    arguments
                };
                let patterns = values.iter().map(string).collect::<ViewResult<Vec<_>>>()?;
                let query = if arguments.is_empty() {
                    None
                } else {
                    Some(EnvironmentQuery::Names(&patterns))
                };
                Ok(match app.environment(query)? {
                    EnvironmentResult::String(value) => value.as_ref().into(),
                    EnvironmentResult::Boolean(value) => value.into(),
                })
            }
            "basePath" | "publicPath" | "storagePath" => {
                arity(arguments, 0, 1)?;
                let path = arguments.first().map(string).transpose()?.unwrap_or("");
                let base = match method {
                    "basePath" => app.base_path().to_path_buf(),
                    "publicPath" => app.public_path(),
                    _ => app.storage_path(""),
                };
                Ok(crate::foundation::paths::join(&base, path)
                    .to_string_lossy()
                    .into_owned()
                    .into())
            }
            "configurationIsCached" | "routesAreCached" | "runningUnitTests" => {
                arity(arguments, 0, 0)?;
                Ok(match method {
                    "configurationIsCached" => app.configuration_is_cached(),
                    "routesAreCached" => app.routes_are_cached(),
                    _ => app.running_unit_tests()?,
                }
                .into())
            }
            "setFallbackLocale" => {
                arity(arguments, 1, 1)?;
                app.set_fallback_locale(string(&arguments[0])?)?;
                Ok(ViewValue::Null)
            }
            "setLocale" => Err(render_error("异步语言切换需要通过 HTTP 响应渲染。").into()),
            _ => Err(render_error("应用未公开此模板调用方法。").into()),
        }
    }
}
impl ViewObject for ApplicationObject {
    fn identity(&self) -> usize {
        self.0
            .upgrade()
            .map_or(0, |app| Arc::as_ptr(&app.container_handle()).addr())
    }
    fn call(&self, method: &str, arguments: &[ViewValue]) -> ViewResult<ViewValue> {
        self.invoke(method, arguments)
            .map_err(ViewError::RenderFailed)
    }
    fn call_async<'a>(
        &'a self,
        method: &'a str,
        arguments: Vec<ViewValue>,
    ) -> ViewFuture<'a, ViewResult<ViewValue>> {
        Box::pin(async move {
            let result: ObjectResult<ViewValue> = async {
                match method {
                    "make" | "makeWith" => self.resolve_async(&arguments).await,
                    "setLocale" => {
                        arity(&arguments, 1, 1)?;
                        self.application()?
                            .set_locale(string(&arguments[0])?)
                            .await?;
                        Ok(ViewValue::Null)
                    }
                    _ => self.invoke(method, &arguments),
                }
            }
            .await;
            result.map_err(ViewError::RenderFailed)
        })
    }
}
impl ConfigurationObject {
    fn invoke(&self, method: &str, arguments: &[ViewValue]) -> ObjectResult<ViewValue> {
        match method {
            "get" => {
                arity(arguments, 1, 2)?;
                Ok(self
                    .0
                    .get(string(&arguments[0])?)
                    .map(Into::into)
                    .unwrap_or_else(|| arguments.get(1).cloned().unwrap_or_default()))
            }
            "has" => {
                arity(arguments, 1, 1)?;
                Ok(self.0.has(string(&arguments[0])?).into())
            }
            "all" => {
                arity(arguments, 0, 0)?;
                Ok(ViewValue::Object(
                    self.0
                        .all()
                        .into_iter()
                        .map(|(k, v)| (k, v.into()))
                        .collect(),
                ))
            }
            "set" | "push" | "prepend" => {
                arity(arguments, 2, 2)?;
                let key = string(&arguments[0])?;
                let value = arguments[1]
                    .to_json()
                    .map_err(|e| super::ViewError::RenderFailed(Box::new(e)))?;
                match method {
                    "set" => self.0.set(key, value)?,
                    "push" => self.0.push(key, value)?,
                    _ => self.0.prepend(key, value)?,
                };
                Ok(ViewValue::Null)
            }
            _ => Err(render_error("配置仓储未公开此模板调用方法。").into()),
        }
    }
}

impl ViewObject for ConfigurationObject {
    fn identity(&self) -> usize {
        Arc::as_ptr(&self.0).cast::<()>().addr()
    }
    fn call(&self, method: &str, arguments: &[ViewValue]) -> ViewResult<ViewValue> {
        self.invoke(method, arguments)
            .map_err(ViewError::RenderFailed)
    }
}

pub(super) fn validate_arguments(arguments: &[ViewValue]) -> ViewResult<()> {
    if let Some(value) = arguments.get(1) {
        parameters(Some(value))?;
    }
    Ok(())
}

thread_local! { static SERIALIZING_PROJECTIONS:std::cell::RefCell<Vec<usize>>=const {std::cell::RefCell::new(Vec::new())}; }
struct ProjectionGuard(usize);
impl ProjectionGuard {
    fn enter(identity: usize) -> Result<Self, &'static str> {
        SERIALIZING_PROJECTIONS.with(|stack| {
            let mut stack = stack.borrow_mut();
            if stack.len() >= 64 || stack.contains(&identity) {
                return Err("视图对象JSON投影包含循环或超过64层对象边界。");
            }
            stack.push(identity);
            Ok(Self(identity))
        })
    }
}
impl Drop for ProjectionGuard {
    fn drop(&mut self) {
        SERIALIZING_PROJECTIONS.with(|stack| {
            let popped = stack.borrow_mut().pop();
            debug_assert_eq!(popped, Some(self.0));
        });
    }
}
