use std::sync::Arc;

use minijinja::{
    AutoEscape, Environment, Error, ErrorKind, UndefinedBehavior, Value,
    value::{Kwargs, Rest, ValueKind},
};

use crate::{
    contracts::routing::UrlRoutable,
    http::{HttpError, HttpFuture},
    routing::{RouteParameter, UrlError, UrlResult, UrlValue},
    support::facades::{App, Url},
    url::Params,
};

use super::{
    FileViewFinder, ViewData, ViewError, ViewResult, engines::FileEngine,
    file_view_finder::ViewSource,
};

pub(super) type Configure = Arc<dyn Fn(&mut Environment<'static>) + Send + Sync>;

pub(super) fn render(
    source: &ViewSource,
    data: &ViewData,
    finder: Arc<FileViewFinder>,
    config: &[Configure],
) -> ViewResult<String> {
    let content = FileEngine.get(&source.root, &source.resolved)?;
    let mut environment = Environment::new();
    environment.set_auto_escape_callback(|_| AutoEscape::Html);
    environment.set_undefined_behavior(UndefinedBehavior::SemiStrict);
    environment.set_formatter(|output, state, value| {
        if value.is_none() {
            return Ok(());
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
    environment.set_loader(move |name| match finder.html_source(name) {
        Ok(source) => FileEngine
            .get(&source.root, &source.resolved)
            .map(Some)
            .map_err(|error| template_error(format!("无法读取模板 `{name}`。")).with_source(error)),
        Err(ViewError::NotFound) => Ok(None),
        Err(error) => Err(Error::new(
            ErrorKind::TemplateNotFound,
            format!("无法加载模板 `{name}`。"),
        )
        .with_source(error)),
    });
    environment.add_function("route", route);
    for configure in config {
        configure(&mut environment);
    }
    let data = data
        .iter()
        .map(|(key, value)| value.to_json().map(|value| (key.clone(), value)))
        .collect::<Result<serde_json::Map<_, _>, _>>()
        .map_err(|error| ViewError::RenderFailed(Box::new(error)))?;
    let name = source
        .path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("view.html");
    environment
        .template_from_named_str(name, &content)
        .map_err(|error| ViewError::CompileFailed(Box::new(error)))?
        .render(data)
        .map_err(|error| ViewError::RenderFailed(Box::new(error)))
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
        .map(|value| RouteParameter::positional(UrlValue::Model(value)))
        .chain(
            named
                .iter()
                .map(|(key, value)| RouteParameter::named(*key, UrlValue::Model(value))),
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
