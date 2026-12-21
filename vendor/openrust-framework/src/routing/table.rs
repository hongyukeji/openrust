//! 应用装配后的路由表。

use std::collections::HashMap;

use serde::Serialize;

use crate::url::Params;

pub use super::current_route::CurrentRoute;
use super::{HandlerId, RouteHandler, RouteUrlGenerator, UrlError, UrlResult};

/// 路由文件注册时指定的中间件组。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Web,
    Api,
}

/// 已装配路由的 HTTP 方法、URI 模板、处理器与中间件。
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct RouteInfo {
    /// 最终装配后的路由名称，匿名路由没有名称。保留原有序列化格式。
    #[serde(skip)]
    pub name: Option<String>,
    pub methods: Vec<String>,
    pub uri: String,
    pub domain: Option<String>,
    pub handler: String,
    pub middleware: Vec<String>,
}

impl RouteInfo {
    pub(crate) fn has_path_placeholder(&self, name: &str) -> bool {
        super::route_pattern::placeholders(&self.uri).any(|slot| slot == name)
    }
}

/// 应用已装配的路由快照。按登记顺序列出普通路由，后备路由排在末尾。
#[derive(Debug, Default)]
pub struct RouteTable {
    routes: Vec<RouteInfo>,
    handlers: HashMap<HandlerId, Vec<usize>>,
    #[cfg(feature = "minijinja")]
    handler_names: HashMap<&'static str, Vec<HandlerId>>,
}

impl RouteTable {
    pub(super) fn record(&mut self, route: RouteInfo, handler_id: Option<HandlerId>) {
        if let Some(handler) = handler_id {
            #[cfg(feature = "minijinja")]
            if !self.handlers.contains_key(&handler) {
                let suffixes = handler
                    .name
                    .as_bytes()
                    .windows(2)
                    .enumerate()
                    .filter(|(_, separator)| *separator == b"::")
                    .map(|(index, _)| &handler.name[index + 2..]);
                for name in std::iter::once(handler.name).chain(suffixes) {
                    self.handler_names.entry(name).or_default().push(handler);
                }
            }
            self.handlers
                .entry(handler)
                .or_default()
                .push(self.routes.len());
        }
        self.routes.push(route);
    }

    pub fn iter(&self) -> impl Iterator<Item = &RouteInfo> {
        self.routes.iter()
    }

    pub const fn len(&self) -> usize {
        self.routes.len()
    }

    pub const fn is_empty(&self) -> bool {
        self.routes.is_empty()
    }

    /// 取实际仍会分发给该处理器的路由。
    pub fn handled_by<H, Arguments>(&self, handler: H) -> impl Iterator<Item = &RouteInfo>
    where
        H: RouteHandler<Arguments>,
    {
        self.for_handler(HandlerId::of(handler))
    }

    /// 以调用者指定的来源解析处理器的唯一路由地址。
    #[doc(hidden)]
    pub fn destination(
        &self,
        handler: HandlerId,
        params: Params<'_>,
        origin: &str,
    ) -> UrlResult<Destination> {
        let mut routes = self.for_handler(handler);
        let route = routes.next().ok_or(UrlError::MissingHandler)?;
        if routes.any(|other| other.uri != route.uri || other.domain != route.domain) {
            return Err(UrlError::AmbiguousHandler);
        }
        let target =
            RouteUrlGenerator::new(route.uri.clone(), route.domain.clone(), HashMap::new());
        target.destination(origin, target.resolve_params(params)?)
    }

    pub(crate) fn for_handler(&self, id: HandlerId) -> impl Iterator<Item = &RouteInfo> {
        self.handlers
            .get(&id)
            .into_iter()
            .flatten()
            .map(|&index| &self.routes[index])
    }

    #[cfg(feature = "minijinja")]
    pub(crate) fn destination_named(
        &self,
        name: &str,
        params: Params<'_>,
        origin: &str,
    ) -> Result<Destination, String> {
        let matches = self.handler_names.get(name).map_or(&[][..], Vec::as_slice);
        let paths = |handlers: &[HandlerId], separator| {
            let mut names: Vec<_> = handlers.iter().map(|handler| handler.name).collect();
            names.sort_unstable();
            names
                .iter()
                .map(|name| format!("`{name}`"))
                .collect::<Vec<_>>()
                .join(separator)
        };
        match matches {
            [handler] => self
                .destination(*handler, params, origin)
                .map_err(|error| format!("无法生成处理器 `{}` 的路由地址。{error}", handler.name)),
            [] => {
                let last = name.rsplit("::").next().unwrap_or(name);
                if let Some(similar) = self.handler_names.get(last) {
                    return Err(format!(
                        "未找到处理器 `{name}`。相近的处理器有 {}。",
                        paths(similar, ", ")
                    ));
                }
                Err(format!("未找到处理器 `{name}`。请查看 `route:list`。"))
            }
            _ => Err(format!(
                "处理器 `{name}` 匹配多个路由。请指定更完整的路径，如 {}。",
                paths(matches, " 或 ")
            )),
        }
    }
}

/// 处理器的绝对来源和已编码路径。路径包含生成的查询字符串。
#[derive(Debug)]
pub struct Destination {
    pub origin: String,
    pub path: String,
}

impl Destination {
    #[doc(hidden)]
    pub fn url(self) -> String {
        let path = self
            .path
            .strip_prefix('/')
            .filter(|rest| rest.is_empty() || rest.starts_with('?'))
            .unwrap_or(&self.path);
        format!("{}{path}", self.origin)
    }
}
