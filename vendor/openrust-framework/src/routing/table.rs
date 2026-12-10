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
    pub methods: Vec<String>,
    pub uri: String,
    pub domain: Option<String>,
    pub handler: String,
    pub middleware: Vec<String>,
}

/// 应用已装配的路由快照。按登记顺序列出普通路由，后备路由排在末尾。
#[derive(Debug, Default)]
pub struct RouteTable {
    routes: Vec<RouteInfo>,
    handlers: HashMap<HandlerId, Vec<usize>>,
}

impl RouteTable {
    pub(super) fn record(&mut self, route: RouteInfo, handler_id: Option<HandlerId>) {
        if let Some(handler) = handler_id {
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
        RouteUrlGenerator::new(route.uri.clone(), route.domain.clone(), HashMap::new())
            .destination(origin, params.0)
    }

    pub(crate) fn for_handler(&self, id: HandlerId) -> impl Iterator<Item = &RouteInfo> {
        self.handlers
            .get(&id)
            .into_iter()
            .flatten()
            .map(|&index| &self.routes[index])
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
