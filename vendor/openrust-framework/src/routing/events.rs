//! 路由分发事件。

use crate::{contracts::events::Event, http::RequestParts, routing::RouteMetadata};

/// 路由选定并绑定原始参数后、中间件执行前的快照。
pub struct RouteMatched {
    pub route: RouteMetadata,
    pub request: RequestParts,
    pub route_name: Option<String>,
    pub parameters: Vec<(String, String)>,
}

impl RouteMatched {
    pub const NAME: &'static str = r"OpenRust\Routing\Events\RouteMatched";
}

impl Event for RouteMatched {
    fn name(&self) -> &str {
        Self::NAME
    }
}
