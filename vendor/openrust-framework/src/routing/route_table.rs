use std::collections::HashMap;

use super::{HandlerId, RouteHandler, RouteInfo};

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

    pub(crate) fn for_handler(&self, id: HandlerId) -> impl Iterator<Item = &RouteInfo> {
        self.handlers
            .get(&id)
            .into_iter()
            .flatten()
            .map(|&index| &self.routes[index])
    }
}
