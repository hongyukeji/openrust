use serde::{Deserialize, Serialize};

use super::{
    Expression, ViewData, ViewResult, ViewValue, expressions, invalid, render_error, separators,
};
use crate::support::Arr;

mod dates;

#[derive(Serialize, Deserialize)]
enum Operation {
    CurrentLocale,
    Route,
    Repository,
    FrameworkVersion,
    Query,
    Except,
    InArray,
    HasTranslationForLocale,
    Config,
    HasConfig,
    StringConfig,
    ViteAsset,
    ViteContent,
    ViteHash,
    ViteNonce,
    ViteHot,
    ViteDevServer,
    ViteHtml,
    ViteMacro(String),
    Request(RequestOperation),
    Head,
    VendorAsset,
    Feature,
    Date,
    ForHumans,
    CompactForHumans,
}

#[derive(Serialize, Deserialize)]
enum RequestOperation {
    Query,
    Old,
    Input,
    Header,
    Path,
    PathInfo,
    BaseUrl,
    Url,
    FullUrl,
    Method,
    Secure,
    LocaleSelection,
}

/// 仅开放已实现的只读助手，不执行任意 PHP／Rust 调用。
#[derive(Serialize, Deserialize)]
pub(super) struct Helper {
    operation: Operation,
    arguments: Vec<Expression>,
}

impl Helper {
    pub(super) fn parse(source: &str, depth: usize) -> ViewResult<Option<Self>> {
        let constant = match source {
            "Application::REPOSITORY" => Some(Operation::Repository),
            "Application::VERSION" => Some(Operation::FrameworkVersion),
            _ => None,
        };
        if let Some(operation) = constant {
            return Ok(Some(Self {
                operation,
                arguments: Vec::new(),
            }));
        }
        let mut calls = vec![
            ("App::currentLocale", Operation::CurrentLocale, 0, 0),
            ("App::getLocale", Operation::CurrentLocale, 0, 0),
            ("Arr::query", Operation::Query, 1, 1),
            ("Arr::except", Operation::Except, 2, 2),
            ("in_array", Operation::InArray, 2, 3),
            ("old", Operation::Request(RequestOperation::Old), 0, 2),
            ("config", Operation::Config, 1, 2),
            ("head", Operation::Head, 0, 0),
            ("feature", Operation::Feature, 1, 1),
            ("date", Operation::Date, 1, 3),
            ("for_humans", Operation::ForHumans, 1, 1),
            ("compact_for_humans", Operation::CompactForHumans, 1, 1),
            ("route", Operation::Route, 1, 3),
            ("vendor_asset", Operation::VendorAsset, 2, 2),
            ("URL::route", Operation::Route, 1, 3),
            ("Config::get", Operation::Config, 1, 2),
            ("Config::has", Operation::HasConfig, 1, 1),
            ("Config::string", Operation::StringConfig, 1, 1),
            ("Vite::asset", Operation::ViteAsset, 1, 2),
            ("Vite::content", Operation::ViteContent, 1, 2),
            ("Vite::manifestHash", Operation::ViteHash, 0, 1),
            ("Vite::cspNonce", Operation::ViteNonce, 0, 0),
            ("Vite::isRunningHot", Operation::ViteHot, 0, 0),
            ("Vite::devServerUrl", Operation::ViteDevServer, 0, 0),
            ("Vite::toHtml", Operation::ViteHtml, 0, 0),
            (
                "Lang::hasForLocale",
                Operation::HasTranslationForLocale,
                1,
                2,
            ),
        ];
        let request = source
            .strip_prefix("request()")
            .and_then(|rest| rest.trim_start().strip_prefix("->"))
            .or_else(|| source.strip_prefix("Request::"));
        let source = if let Some(source) = request {
            calls = vec![
                ("query", Operation::Request(RequestOperation::Query), 0, 2),
                ("input", Operation::Request(RequestOperation::Input), 0, 2),
                ("old", Operation::Request(RequestOperation::Old), 0, 2),
                ("header", Operation::Request(RequestOperation::Header), 1, 2),
                ("path", Operation::Request(RequestOperation::Path), 0, 0),
                (
                    "getPathInfo",
                    Operation::Request(RequestOperation::PathInfo),
                    0,
                    0,
                ),
                (
                    "getBaseUrl",
                    Operation::Request(RequestOperation::BaseUrl),
                    0,
                    0,
                ),
                ("url", Operation::Request(RequestOperation::Url), 0, 0),
                (
                    "fullUrl",
                    Operation::Request(RequestOperation::FullUrl),
                    0,
                    0,
                ),
                ("method", Operation::Request(RequestOperation::Method), 0, 0),
                ("secure", Operation::Request(RequestOperation::Secure), 0, 0),
                (
                    "localeSelection",
                    Operation::Request(RequestOperation::LocaleSelection),
                    0,
                    0,
                ),
            ];
            source.trim_start()
        } else {
            source
        };
        // 内置方法优先；动态资源宏延迟到渲染时解析，保留应用注册时机。
        if let Some((prefix, _)) = source.split_once('(')
            && let Some(name) = prefix.trim().strip_prefix("Vite::")
        {
            let name = name.trim();
            if name
                .chars()
                .next()
                .is_some_and(|character| character == '_' || character.is_alphabetic())
                && name
                    .chars()
                    .all(|character| character == '_' || character.is_alphanumeric())
            {
                calls.push((
                    prefix.trim(),
                    Operation::ViteMacro(name.to_owned()),
                    0,
                    usize::MAX,
                ));
            }
        }
        for (name, operation, minimum, maximum) in calls {
            let Some(source) = source
                .strip_prefix(name)
                .and_then(|rest| rest.trim_start().strip_prefix('('))
                .and_then(|rest| rest.strip_suffix(')'))
            else {
                continue;
            };
            let mut start = 0;
            let mut arguments = Vec::new();
            for end in separators(source, ",").chain(std::iter::once(source.len())) {
                let argument = source[start..end].trim();
                if !argument.is_empty() || end != source.len() {
                    arguments.push(expressions::parse_expression(argument, depth + 1)?);
                }
                start = end + 1;
            }
            if !(minimum..=maximum).contains(&arguments.len()) {
                return Err(invalid("辅助函数的参数数量无效。"));
            }
            return Ok(Some(Self {
                operation,
                arguments,
            }));
        }
        Ok(None)
    }

    pub(super) fn evaluate(
        &self,
        data: &ViewData,
        bindings: &[(&str, &ViewValue)],
    ) -> ViewResult<ViewValue> {
        let arguments = self
            .arguments
            .iter()
            .map(|argument| expressions::value(argument, data, bindings))
            .collect::<ViewResult<Vec<_>>>()?;
        let array = |index: usize| -> ViewResult<serde_json::Value> {
            let value = arguments[index].as_ref();
            if !matches!(value, ViewValue::Array(_) | ViewValue::Object(_)) {
                return Err(render_error("数组函数需要数组参数。"));
            }
            value
                .to_json()
                .map_err(|source| super::ViewError::RenderFailed(Box::new(source)))
        };
        match self.operation {
            Operation::Date => dates::format(
                arguments[0].as_ref(),
                arguments.get(1).map(|value| value.as_ref()),
                arguments.get(2).map(|value| value.as_ref()),
            ),
            Operation::ForHumans => dates::relative(arguments[0].as_ref(), false),
            Operation::CompactForHumans => dates::relative(arguments[0].as_ref(), true),
            Operation::ViteMacro(ref name) => {
                crate::support::facades::Vite::macro_call::<ViewValue, _>(
                    name,
                    arguments
                        .iter()
                        .map(|value| value.as_ref().clone())
                        .collect::<Vec<_>>(),
                )
                .map_err(|error| super::ViewError::RenderFailed(Box::new(error)))
            }
            Operation::CurrentLocale => crate::support::facades::App::current_locale()
                .map(ViewValue::String)
                .map_err(|source| super::ViewError::RenderFailed(Box::new(source))),
            Operation::Route => {
                let name = arguments[0]
                    .as_ref()
                    .as_str()
                    .ok_or_else(|| render_error("路由名称必须是字符串。"))?;
                let parameters = arguments
                    .get(1)
                    .map(|value| route_parameters(value.as_ref()))
                    .transpose()?
                    .unwrap_or_default();
                let absolute = match arguments.get(2).map(|value| value.as_ref()) {
                    None => true,
                    Some(ViewValue::Bool(value)) => *value,
                    Some(_) => return Err(render_error("路由绝对地址选项必须是布尔值。")),
                };
                crate::support::facades::Url::route(name, &parameters, absolute)
                    .map(ViewValue::String)
                    .map_err(|source| super::ViewError::RenderFailed(Box::new(source)))
            }
            Operation::Repository => Ok(crate::foundation::Application::REPOSITORY.into()),
            Operation::VendorAsset => {
                let namespace = arguments[0]
                    .as_ref()
                    .as_str()
                    .ok_or_else(|| render_error("包资源命名空间必须是字符串。"))?;
                let path = arguments[1]
                    .as_ref()
                    .as_str()
                    .ok_or_else(|| render_error("包资源路径必须是字符串。"))?;
                crate::url::vendor_asset_url(namespace, path)
                    .map(ViewValue::String)
                    .map_err(|source| super::ViewError::RenderFailed(Box::new(source)))
            }
            Operation::FrameworkVersion => Ok(crate::foundation::Application::VERSION.into()),
            Operation::ViteAsset
            | Operation::ViteContent
            | Operation::ViteHash
            | Operation::ViteNonce
            | Operation::ViteHot
            | Operation::ViteDevServer
            | Operation::ViteHtml => {
                use crate::support::facades::Vite;
                let text = |index: usize| -> ViewResult<&str> {
                    arguments[index]
                        .as_ref()
                        .as_str()
                        .ok_or_else(|| render_error("前端资源参数必须是字符串"))
                };
                let optional = |index: usize| -> ViewResult<Option<&str>> {
                    arguments
                        .get(index)
                        .filter(|value| !value.is_null())
                        .map(|_| text(index))
                        .transpose()
                };
                let error = |source| super::ViewError::RenderFailed(Box::new(source));
                match self.operation {
                    Operation::ViteAsset => Vite::asset(text(0)?, optional(1)?)
                        .map(ViewValue::String)
                        .map_err(error),
                    Operation::ViteContent => {
                        let bytes = Vite::content(text(0)?, optional(1)?).map_err(error)?;
                        String::from_utf8(bytes)
                            .map(ViewValue::String)
                            .map_err(|source| super::ViewError::RenderFailed(Box::new(source)))
                    }
                    Operation::ViteHash => Vite::manifest_hash(optional(0)?)
                        .map(|value| value.map(ViewValue::String).unwrap_or_default())
                        .map_err(error),
                    Operation::ViteNonce => Vite::csp_nonce()
                        .map(|value| value.map(ViewValue::String).unwrap_or_default())
                        .map_err(error),
                    Operation::ViteHot => {
                        Vite::is_running_hot().map(ViewValue::Bool).map_err(error)
                    }
                    Operation::ViteDevServer => Vite::dev_server_url()
                        .map(|value| value.map(ViewValue::String).unwrap_or_default())
                        .map_err(error),
                    Operation::ViteHtml => Vite::to_html().map(ViewValue::String).map_err(error),
                    _ => unreachable!(),
                }
            }
            Operation::StringConfig => {
                let key = arguments[0]
                    .as_ref()
                    .as_str()
                    .ok_or_else(|| render_error("配置键必须是字符串。"))?;
                crate::support::facades::Config::string(key)
                    .map(ViewValue::String)
                    .map_err(|source| super::ViewError::RenderFailed(Box::new(source)))
            }
            Operation::Head => crate::head::render()
                .map(|html| ViewValue::String(html.to_string()))
                .map_err(|source| super::ViewError::RenderFailed(Box::new(source))),
            Operation::Feature => {
                let name = arguments[0]
                    .as_ref()
                    .as_str()
                    .ok_or_else(|| render_error("特性名称必须是字符串"))?;
                crate::feature::template_value(name)
                    .map(ViewValue::from)
                    .map_err(|source| super::ViewError::RenderFailed(Box::new(source)))
            }
            Operation::Config | Operation::HasConfig => {
                let key = arguments[0]
                    .as_ref()
                    .as_str()
                    .ok_or_else(|| render_error("配置键必须是字符串。"))?;
                let value = crate::support::facades::Config::get(key)
                    .map_err(|source| super::ViewError::RenderFailed(Box::new(source)))?;
                Ok(if matches!(self.operation, Operation::HasConfig) {
                    value.is_some().into()
                } else {
                    value.map(Into::into).unwrap_or_else(|| {
                        arguments
                            .get(1)
                            .map(|value| value.as_ref().clone())
                            .unwrap_or_default()
                    })
                })
            }
            Operation::Request(ref operation) => {
                use crate::view::request_data::{self, RequestRead};
                let key = match arguments.first().map(|value| value.as_ref()) {
                    None | Some(ViewValue::Null) => None,
                    Some(ViewValue::String(key)) => Some(key.clone()),
                    _ => return Err(render_error("请求读取键必须是字符串或 null。")),
                };
                let default = arguments
                    .get(1)
                    .map(|value| value.as_ref().clone())
                    .unwrap_or_default();
                request_data::read(match operation {
                    RequestOperation::Query => RequestRead::Query(key, default),
                    RequestOperation::Input => RequestRead::Input(key, default),
                    RequestOperation::Old => RequestRead::Old(key, default),
                    RequestOperation::Header => RequestRead::Header(
                        key.ok_or_else(|| render_error("请求头名称必须是字符串。"))?,
                        default,
                    ),
                    RequestOperation::Path => RequestRead::Path,
                    RequestOperation::PathInfo => RequestRead::PathInfo,
                    RequestOperation::BaseUrl => RequestRead::BaseUrl,
                    RequestOperation::Url => RequestRead::Url,
                    RequestOperation::FullUrl => RequestRead::FullUrl,
                    RequestOperation::Method => RequestRead::Method,
                    RequestOperation::Secure => RequestRead::Secure,
                    RequestOperation::LocaleSelection => RequestRead::LocaleSelection,
                })
            }
            Operation::HasTranslationForLocale => {
                let key = arguments[0]
                    .as_ref()
                    .as_str()
                    .ok_or_else(|| render_error("翻译键必须是字符串。"))?;
                let locale = match arguments.get(1).map(|value| value.as_ref()) {
                    None | Some(ViewValue::Null) => None,
                    Some(ViewValue::String(locale)) => Some(locale.as_str()),
                    _ => return Err(render_error("翻译语言必须是字符串或 null。")),
                };
                crate::localization::Lang::has_for_locale(key, locale)
                    .map(ViewValue::Bool)
                    .map_err(|source| super::ViewError::RenderFailed(Box::new(source)))
            }
            Operation::Query => Arr::query(&array(0)?)
                .map(ViewValue::String)
                .map_err(|source| super::ViewError::RenderFailed(Box::new(source))),
            Operation::Except => {
                let keys = match arguments[1].as_ref() {
                    ViewValue::String(key) => vec![key.as_str()],
                    ViewValue::Array(keys) => keys
                        .iter()
                        .map(|key| {
                            key.as_str()
                                .ok_or_else(|| render_error("数组键必须是字符串。"))
                        })
                        .collect::<ViewResult<Vec<_>>>()?,
                    _ => return Err(render_error("排除的数组键必须是字符串或字符串数组。")),
                };
                Arr::except(&array(0)?, &keys)
                    .map(ViewValue::from)
                    .map_err(|source| super::ViewError::RenderFailed(Box::new(source)))
            }
            Operation::InArray => {
                let strict = match arguments.get(2).map(|value| value.as_ref()) {
                    None => false,
                    Some(ViewValue::Bool(strict)) => *strict,
                    _ => return Err(render_error("in_array 的 strict 参数必须是布尔值。")),
                };
                let contains = |item: &ViewValue| {
                    if strict {
                        expressions::strict_equal(arguments[0].as_ref(), item)
                    } else {
                        expressions::loose_equal(arguments[0].as_ref(), item)
                    }
                };
                let found = match arguments[1].as_ref() {
                    ViewValue::Array(items) => items.iter().any(contains),
                    ViewValue::Object(items) => items.values().any(contains),
                    _ => return Err(render_error("in_array 的候选必须是数组。")),
                };
                Ok(ViewValue::Bool(found))
            }
        }
    }
}

/*
 * 只将模板中的数据映射到现有URL参数类型，编码、缺失参数和签名规则仍由URL生成器处理。
 */
fn route_parameters(value: &ViewValue) -> ViewResult<crate::routing::RouteParameters<'static>> {
    use crate::routing::{RouteParameter, UrlValue};
    fn convert(value: serde_json::Value) -> UrlValue<'static> {
        match value {
            serde_json::Value::Null => UrlValue::Null,
            serde_json::Value::Bool(value) => UrlValue::Bool(value),
            serde_json::Value::Number(value) => UrlValue::Number(value),
            serde_json::Value::String(value) => UrlValue::String(value),
            serde_json::Value::Array(items) => UrlValue::Array(
                items
                    .into_iter()
                    .map(|value| RouteParameter::positional(convert(value)))
                    .collect(),
            ),
            serde_json::Value::Object(items) => UrlValue::Array(
                items
                    .into_iter()
                    .map(|(name, value)| RouteParameter::named(name, convert(value)))
                    .collect(),
            ),
        }
    }
    match value {
        ViewValue::Null => Ok(vec![]),
        ViewValue::Array(items) => items
            .iter()
            .map(|value| {
                value
                    .to_json()
                    .map(|value| RouteParameter::positional(convert(value)))
                    .map_err(|source| super::ViewError::RenderFailed(Box::new(source)))
            })
            .collect(),
        ViewValue::Object(items) => items
            .iter()
            .map(|(name, value)| {
                value
                    .to_json()
                    .map(|value| {
                        if name
                            .parse::<i64>()
                            .is_ok_and(|index| index.to_string() == *name)
                        {
                            RouteParameter::positional(convert(value))
                        } else {
                            RouteParameter::named(name, convert(value))
                        }
                    })
                    .map_err(|source| super::ViewError::RenderFailed(Box::new(source)))
            })
            .collect(),
        value => value
            .to_json()
            .map(|value| vec![RouteParameter::positional(convert(value))])
            .map_err(|source| super::ViewError::RenderFailed(Box::new(source))),
    }
}
