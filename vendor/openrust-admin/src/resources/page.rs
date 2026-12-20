use crate::resources::{Registry, valid_path};
use openrust::{
    auth::access::GateRegistry,
    contracts::container::Container as _,
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{Router, RoutingError},
    support::facades::App,
};
use serde::Serialize;
use serde_json::json;

/// 页面由应用在通过页面授权后按当前请求生成。
pub trait Page: Send + Sync + 'static {
    const PATH: &'static str;
    const LABEL: &'static str;
    /// 只在宿主尚未保存该入口时使用的分组。
    const MENU_GROUP: Option<&'static str> = None;
    /// 设为 Some 后在工作台复用已授权的页面区块，数字小的排在前面。
    const DASHBOARD_ORDER: Option<u16> = None;
    fn blocks(request: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>>;
}

#[derive(Clone, Copy)]
pub(super) struct PageInfo {
    pub label: &'static str,
    pub group: Option<&'static str>,
    pub dashboard_order: Option<u16>,
}

/// 仅渲染文本和结构化数据，组件由应用在 Rust 侧组合。
#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Block {
    Text {
        title: String,
        body: String,
    },
    Statistic {
        title: String,
        value: String,
    },
    Details {
        title: String,
        items: Vec<(String, String)>,
    },
    /// 按传入顺序显示事件和说明。应用先完成权限检查，再提供可见的文本。
    Timeline {
        title: String,
        items: Vec<(String, String)>,
    },
    /// 由宿主同源模块注册的 Web Component。名称使用 admin- 前缀。
    Component {
        title: String,
        name: &'static str,
        data: serde_json::Value,
    },
}

#[macro_export]
macro_rules! register_page {
    ($page:ty) => {
        $crate::__inventory::submit! {
            $crate::Registration(<$page as $crate::Page>::PATH,$crate::register_page::<$page>)
        }
    };
}

pub(crate) fn ability(path: &str) -> String {
    format!("admin.pages.{path}.view")
}

pub fn register_page<P: Page>(router: &mut Router) -> Result<(), RoutingError> {
    let registry = App::get_container()?.make::<Registry>()?;
    let mut pages = registry.pages.write().expect("后台页面注册表锁中毒");
    if !valid_path(P::PATH)
        || P::PATH.len() > 100
        || P::LABEL.chars().count() > 100
        || P::LABEL.trim().is_empty()
        || !super::valid_menu_group(P::MENU_GROUP)
        || pages.contains_key(P::PATH)
        || registry.has_resource(P::PATH)
    {
        return Err(RoutingError::ExtensionRegistration {
            source: format!("后台页面 {} 定义无效或路径重复", P::PATH).into(),
        });
    }
    pages.insert(
        P::PATH,
        PageInfo {
            label: P::LABEL,
            group: P::MENU_GROUP,
            dashboard_order: P::DASHBOARD_ORDER,
        },
    );
    drop(pages);
    let gate = App::get_container()?.make::<GateRegistry>()?;
    let permission = ability(P::PATH);
    crate::roles::define(&gate, [permission.clone()]);
    router.group_with(crate::api_group(), |router| {
        router
            .get(&format!("/schemas/{}", P::PATH), show::<P>)
            .name(&format!("admin.api.pages.{}", P::PATH))
            .can(&permission, &[]);
        Ok(())
    })
}

fn show<P: Page>(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let blocks = P::blocks(request).await?;
        Ok(Response::json(
            StatusCode::OK,
            ApiResult::success(json!({"version":1,"resource":P::PATH,"blocks":blocks})),
        )?
        .with_header("cache-control", "private, no-store"))
    })
}
