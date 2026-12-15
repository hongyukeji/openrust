use std::{
    fmt,
    sync::{Arc, RwLock, Weak},
};

use minijinja::{
    AutoEscape, Environment, Error, ErrorKind, State, UndefinedBehavior, Value,
    value::{Enumerator, Kwargs, Object, ObjectRepr, Rest, ValueKind},
};

use crate::{
    contracts::routing::UrlRoutable,
    http::{HttpError, HttpFuture},
    routing::{UrlError, UrlResult, UrlValue},
    session::old_input_field,
    support::facades::{App, Url, Vite},
    url::Params,
};

use super::{
    Engine, FileViewFinder, Format, Html, Template, TemplateError, TemplateSession, ViewError,
};

mod attributes;
mod dates;

pub(super) type Configure = Arc<dyn Fn(&mut Environment<'static>) + Send + Sync>;

/// 内置 MiniJinja 引擎。生产环境按视图查找器、扩展名和输出格式缓存模板。
#[derive(Default)]
pub struct MiniJinja {
    environments: RwLock<Vec<CachedEnvironment>>,
}

struct CachedEnvironment {
    finder: Weak<FileViewFinder>,
    extension: String,
    format: Format,
    revision: u64,
    environment: Arc<Environment<'static>>,
}

impl CachedEnvironment {
    fn belongs_to(&self, template: &Template<'_>) -> bool {
        self.finder.as_ptr() == Arc::as_ptr(template.finder())
            && self.extension == template.extension()
            && self.format == template.format()
    }
}

impl MiniJinja {
    pub fn new() -> Self {
        Self::default()
    }

    fn prepared(&self, template: &Template<'_>) -> Arc<Environment<'static>> {
        if template.debug() {
            return Arc::new(environment(template));
        }
        let find = |entries: &[CachedEnvironment]| {
            entries
                .iter()
                .find(|entry| {
                    entry.belongs_to(template) && entry.revision == template.finder_revision
                })
                .map(|entry| Arc::clone(&entry.environment))
        };
        if let Some(cached) = find(&self.environments.read().unwrap()) {
            return cached;
        }
        // 用户配置回调可以渲染视图，不能在持有缓存锁时执行。
        let prepared = Arc::new(environment(template));
        let mut entries = self.environments.write().unwrap();
        if let Some(cached) = find(&entries) {
            return cached;
        }
        if template.finder_revision == template.finder().revision() {
            let retired: Vec<_> = entries
                .extract_if(.., |entry| {
                    entry.finder.strong_count() == 0 || entry.belongs_to(template)
                })
                .collect();
            entries.push(CachedEnvironment {
                finder: Arc::downgrade(template.finder()),
                extension: template.extension().to_owned(),
                format: template.format(),
                revision: template.finder_revision,
                environment: Arc::clone(&prepared),
            });
            drop(entries);
            drop(retired);
        }
        prepared
    }
}

impl fmt::Debug for MiniJinja {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("MiniJinja").finish_non_exhaustive()
    }
}

impl Engine for MiniJinja {
    fn render(&self, template: &Template<'_>) -> crate::Result<Html> {
        render(template, &self.prepared(template))
    }
}

fn environment(template: &Template<'_>) -> Environment<'static> {
    let mut environment = Environment::new();
    environment.set_debug(template.debug());
    let escape = if template.is_plain_text() {
        AutoEscape::None
    } else {
        AutoEscape::Html
    };
    environment.set_auto_escape_callback(move |_| escape);
    environment.set_undefined_behavior(UndefinedBehavior::SemiStrict);
    environment.set_formatter(|output, state, value| {
        if value.is_none() {
            return Ok(());
        }
        if let Some(attributes) = value.downcast_object_ref::<attributes::TemplateAttributes>() {
            return output
                .write_str(&attributes.to_string())
                .map_err(Error::from);
        }
        if value.kind() == ValueKind::Bool {
            return output
                .write_str(if value.is_true() { "true" } else { "false" })
                .map_err(Error::from);
        }
        if state.auto_escape() == AutoEscape::Html
            && !value.is_safe()
            && let Some(text) = value.as_str()
        {
            let mut escaped = String::new();
            crate::support::escape_html(&mut escaped, text);
            return output.write_str(&escaped).map_err(Error::from);
        }
        minijinja::escape_formatter(output, state, value)
    });
    let finder = Arc::downgrade(template.finder());
    let extension = template.extension().to_owned();
    environment.set_loader(move |name| {
        let finder = finder
            .upgrade()
            .ok_or_else(|| template_error("视图查找器已释放。"))?;
        match finder.find_with(name, &[&extension]) {
            Ok(source) => source
                .contents()
                .map(|content| Some(content.into_owned()))
                .map_err(|error| {
                    template_error(format!("无法读取模板 `{name}`。")).with_source(error)
                }),
            Err(ViewError::NotFound) => Ok(None),
            Err(error) => Err(Error::new(
                ErrorKind::TemplateNotFound,
                format!("无法加载模板 `{name}`。"),
            )
            .with_source(error)),
        }
    });
    helpers(&mut environment, template.format());
    for (name, key) in [
        ("app_name", "app.name"),
        ("app_url", "app.url"),
        ("mail_logo", "mail.logo"),
    ] {
        environment.add_global(name, Value::from_serialize(template.config().get(key)));
    }
    for configure in template.minijinja {
        configure(&mut environment);
    }
    environment
}

fn render(template: &Template<'_>, environment: &Environment<'static>) -> crate::Result<Html> {
    let mut data = std::collections::BTreeMap::new();
    let layers = template.data_layers();
    for layer in [layers.shared, layers.request, layers.view] {
        data.extend(
            layer
                .iter()
                .map(|(key, value)| (key.as_str(), Value::from_serialize(value))),
        );
    }
    if let Some(bags) = layers
        .request
        .get("errors")
        .and_then(serde_json::Value::as_object)
    {
        data.insert("form_errors", Value::from_serialize(bags));
        data.insert("errors", Value::from_serialize(bags.get("default").unwrap_or(&serde_json::json!({}))));
        for (key, value) in layers.view {
            data.insert(key, Value::from_serialize(value));
        }
    }
    for (key, forms) in [("errors", false), ("form_errors", true)] {
        let value = data.entry(key).or_insert_with(|| Value::from_serialize(serde_json::json!({})));
        *value = ValidationMap::wrap(value.clone(), forms);
    }
    data.extend(
        layers
            .markup
            .iter()
            .map(|(key, html)| (key.as_str(), safe(html.as_str()))),
    );
    if let Some(session) = template.session() {
        data.insert(SESSION, Value::from_object(RenderSession(session.clone())));
    }
    if let Some(input) = template.old_input() {
        data.insert(
            OLD_INPUT,
            Value::from_object(RenderInput(serde_json::Value::Object(input.clone()))),
        );
    }
    let failed = |error: Error| {
        let file = error
            .name()
            .filter(|name| *name != template.name())
            .and_then(|name| {
                template
                    .finder()
                    .find_with(name, &[template.extension()])
                    .ok()
            });
        let (path, source) = match &file {
            Some(file) => (file.path.as_path(), file.contents().ok()),
            None => (template.path(), template.source().ok()),
        };
        let mut diagnostic = TemplateError::new(error.to_string(), path);
        if let Some(line) = error.line() {
            diagnostic = diagnostic.line(line);
        }
        if let Some(source) = source {
            diagnostic = diagnostic.contents(source);
        }
        diagnostic.caused_by(error)
    };
    let content = template
        .direct_file
        .then(|| template.source())
        .transpose()?;
    let compiled = match content.as_deref() {
        Some(content) => environment.template_from_named_str(template.name(), content),
        None => environment.get_template(template.name()),
    }
    .map_err(failed)?;
    let data = Value::from_iter(data);
    let markup = match template.block() {
        #[expect(deprecated, reason = "渲染指定块需要求值以解析模板继承")]
        Some(block) => compiled
            .eval_to_state(&data)
            .and_then(|mut state| state.render_block(block)),
        None => compiled.render(data),
    }
    .map_err(failed)?;
    Ok(Html::raw(markup))
}

fn safe(markup: impl Into<String>) -> Value {
    Value::from_safe_string(markup.into())
}

fn helpers(environment: &mut Environment<'static>, format: Format) {
    environment.add_global("mail_text", format == Format::TextVersion);
    environment.add_filter("date", dates::date);
    environment.add_filter("for_humans", |value: &Value| dates::relative(value, false));
    environment.add_filter("compact_for_humans", |value: &Value| {
        dates::relative(value, true)
    });
    environment.add_filter("js", |value: Value| {
        super::js(value)
            .map(|html| safe(html.into_string()))
            .map_err(helper_error)
    });
    environment.add_filter("escape", escape);
    environment.add_filter("e", escape);
    environment.add_function("attributes", attributes::attributes);
    environment.add_function("route", route);
    environment.add_function("url", crate::url::to);
    environment.add_function("vendor_asset", crate::url::vendor_asset);
    environment.add_function("vite", vite);
    environment.add_function("vite_react_refresh", || {
        Vite::react_refresh()
            .map(|html| safe(html.map_or_else(String::new, |html| html.to_html().to_owned())))
            .map_err(helper_error)
    });
    environment.add_function("csp_nonce", || {
        Vite::csp_nonce()
            .map(|nonce| nonce.unwrap_or_default())
            .map_err(helper_error)
    });
    environment.add_function("head", |state: &State<'_, '_>| {
        if state.lookup("inertia_head").is_some() {
            return Err(template_error(
                "Inertia 根视图使用 inertia_head 渲染页面头部。",
            ));
        }
        crate::head::render()
            .map(|html| safe(html.to_html()))
            .map_err(helper_error)
    });

    environment.add_function(
        "old",
        |state: &State<'_, '_>, key: &str, default: Option<Value>| {
            state
                .lookup(OLD_INPUT)
                .and_then(|input| {
                    input
                        .downcast_object_ref::<RenderInput>()
                        .and_then(|input| old_input_field(&input.0, key))
                        .map(Value::from_serialize)
                })
                .or_else(|| {
                    session_value(state, |session| {
                        old_input_field(session.get("_old_input")?, key).map(Value::from_serialize)
                    })
                    .flatten()
                })
                .or(default)
                .unwrap_or_else(|| Value::from(()))
        },
    );
    environment.add_function("session", |state: &State<'_, '_>, key: &str| {
        needed_session(state, "session", |session| {
            Value::from_serialize(session.get(key))
        })
    });
    environment.add_function("csrf_token", |state: &State<'_, '_>| {
        needed_session(state, "csrf_token", |session| {
            session.token().unwrap_or_default().to_owned()
        })
    });
    environment.add_function("csrf_field", |state: &State<'_, '_>| {
        needed_session(state, "csrf_field", |session| {
            safe(crate::session::token_field(session.token().unwrap_or_default()).into_string())
        })
    });
    environment.add_function("error", field_error);
}

fn helper_error(error: impl std::fmt::Display) -> Error {
    template_error(error.to_string())
}

const SESSION: &str = "view::session";
const OLD_INPUT: &str = "view::old_input";

struct RenderSession(TemplateSession);
struct RenderInput(serde_json::Value);

impl fmt::Debug for RenderSession {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RenderSession")
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for RenderInput {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RenderInput")
            .finish_non_exhaustive()
    }
}

impl Object for RenderSession {}
impl Object for RenderInput {}

fn session_value<T>(state: &State<'_, '_>, read: impl FnOnce(&TemplateSession) -> T) -> Option<T> {
    let value = state.lookup(SESSION)?;
    Some(read(&value.downcast_object_ref::<RenderSession>()?.0))
}

fn needed_session<T>(
    state: &State<'_, '_>,
    helper: &str,
    read: impl FnOnce(&TemplateSession) -> T,
) -> Result<T, Error> {
    session_value(state, read).ok_or_else(|| {
        template_error(format!(
            "`{helper}()` 需要会话，请在启动会话的 Web 路由中使用。"
        ))
    })
}

fn vite(entries: Rest<Value>) -> Result<Value, Error> {
    Vite::render(string_arguments(&entries)?, None)
        .map(|html| safe(html.to_html()))
        .map_err(helper_error)
}

fn string_arguments(entries: &[Value]) -> Result<Vec<String>, Error> {
    let mut paths = Vec::new();
    for entry in entries.iter() {
        if let Some(path) = entry.as_str() {
            paths.push(path.to_owned());
        } else {
            for item in entry.try_iter()? {
                paths.push(
                    item.as_str()
                        .ok_or_else(|| template_error("参数必须是字符串或字符串列表。"))?
                        .to_owned(),
                );
            }
        }
    }
    Ok(paths)
}

fn escape(value: &Value) -> Value {
    if let Some(attributes) = value.downcast_object_ref::<attributes::TemplateAttributes>() {
        return safe(attributes.to_string());
    }
    if value.is_safe() {
        return value.clone();
    }
    let mut markup = String::new();
    if !value.is_none() && !value.is_undefined() {
        crate::support::escape_html(&mut markup, &value.to_string());
    }
    safe(markup)
}

#[expect(clippy::needless_pass_by_value, reason = "MiniJinja 按值传递模板参数")]
// 缺少表单或字段时提供可遍历的空值，不向实际错误集合添加占位键。
#[derive(Debug)]
struct ValidationMap {
    entries: Value,
    forms: bool,
}

impl ValidationMap {
    fn wrap(entries: Value, forms: bool) -> Value {
        if entries.kind() == ValueKind::Map {
            Value::from_object(Self { entries, forms })
        } else {
            entries
        }
    }
}

impl Object for ValidationMap {
    fn repr(self: &Arc<Self>) -> ObjectRepr {
        ObjectRepr::Map
    }

    fn is_true(self: &Arc<Self>) -> bool {
        self.entries.is_true()
    }

    fn enumerator_len(self: &Arc<Self>) -> Option<usize> {
        self.entries.len()
    }

    fn enumerate(self: &Arc<Self>) -> Enumerator {
        Enumerator::Values(self.entries.try_iter().into_iter().flatten().collect())
    }

    fn get_value(self: &Arc<Self>, key: &Value) -> Option<Value> {
        key.as_str()?;
        let item = self.entries.get_item(key).ok()?;
        Some(match (self.forms, item.is_undefined()) {
            (true, true) => Self::wrap(Value::from_serialize(serde_json::json!({})), false),
            (true, false) => Self::wrap(item, false),
            (false, true) => Value::from(Vec::<Value>::new()),
            (false, false) => item,
        })
    }
}

fn field_error(state: &State<'_, '_>, field: &str, options: Kwargs) -> Result<Value, Error> {
    let form: Option<&str> = options.get("form")?;
    options.assert_all_used()?;
    let errors = match form {
        None => state.lookup("errors"),
        Some(form) => state
            .lookup("form_errors")
            .and_then(|forms| forms.get_item(&Value::from(form)).ok()),
    };
    Ok(errors
        .and_then(|errors| errors.get_item(&Value::from(field)).ok())
        .filter(|messages| messages.kind() == ValueKind::Seq)
        .and_then(|messages| messages.get_item(&Value::from(0)).ok())
        .filter(|message| !message.is_undefined())
        .unwrap_or_else(|| Value::from(())))
}

#[expect(clippy::needless_pass_by_value, reason = "MiniJinja 按值传递模板参数")]
fn route(name: &str, parameters: Rest<Value>, named: Kwargs) -> Result<String, Error> {
    let positional = parameters
        .0
        .into_iter()
        .map(TemplateParameter::new)
        .collect::<Result<Vec<_>, _>>()?;
    let named = named
        .args()
        .map(|key| TemplateParameter::new(named.get::<Value>(key)?).map(|value| (key, value)))
        .collect::<Result<Vec<_>, Error>>()?;
    let parameters = positional
        .iter()
        .map(|value| crate::url::__private::positional(crate::url::model(value)))
        .chain(
            named
                .iter()
                .map(|(key, value)| crate::url::__private::named(key, crate::url::model(value))),
        )
        .collect();

    let app = App::get_instance()
        .map_err(|error| template_error("route() 需要应用作用域。").with_source(error))?;
    let urls = Url::generator()
        .map_err(|error| template_error("无法取得 URL 服务。").with_source(error))?;
    app.routes()
        .destination_named(name, Params(parameters), &urls.context_origin())
        .map(|destination| destination.url())
        .map_err(template_error)
}

fn template_error(message: impl Into<std::borrow::Cow<'static, str>>) -> Error {
    Error::new(ErrorKind::InvalidOperation, message)
}

struct TemplateParameter(Value);

impl TemplateParameter {
    fn new(value: Value) -> Result<Self, Error> {
        match value.kind() {
            ValueKind::String | ValueKind::Number | ValueKind::Map => Ok(Self(value)),
            kind => Err(template_error(format!(
                "路由参数应为字符串、数字或映射，收到 {kind}。"
            ))),
        }
    }

    fn field(&self, name: &str) -> Option<UrlValue<'static>> {
        let value = if self.0.kind() == ValueKind::Map {
            self.0.get_attr(name).ok()?
        } else {
            self.0.clone()
        };
        matches!(value.kind(), ValueKind::Number | ValueKind::String)
            .then(|| UrlValue::from(value.to_string()))
    }
}

impl UrlRoutable for TemplateParameter {
    fn get_route_key(&self) -> UrlResult<Option<UrlValue<'static>>> {
        Ok(self.field("id"))
    }

    fn __route_parameter(&self, field: Option<&str>) -> UrlResult<Option<UrlValue<'static>>> {
        let field = field.unwrap_or("id");
        self.field(field).map(Some).ok_or_else(|| {
            UrlError::ModelRouteField(format!("路由参数映射缺少可用的 `{field}` 字段。"))
        })
    }

    fn resolve_route_binding(
        _: crate::routing::BindingContext<'_>,
    ) -> HttpFuture<'_, Result<Option<Self>, HttpError>> {
        Box::pin(async { Ok(None) })
    }
}
