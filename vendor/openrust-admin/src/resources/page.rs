use crate::resources::{Registry, valid_path};
use openrust::{
    auth::access::GateRegistry,
    contracts::container::Container as _,
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{Router, RoutingError},
    support::facades::{App, Gate},
};
use serde::Serialize;
use serde_json::{Value, json};

/// 页面由应用在通过页面授权后按当前请求生成。
pub trait Page: Send + Sync + 'static {
    const PATH: &'static str;
    const LABEL: &'static str;
    /// 只在宿主尚未保存该入口时使用的分组。
    const MENU_GROUP: Option<&'static str> = None;
    /// 设为 Some 后在工作台复用已授权的页面区块，数字小的排在前面。
    const DASHBOARD_ORDER: Option<u16> = None;
    /// 可选工具表单。提交需要单独的 submit 权限。
    const FORM: Option<ToolForm> = None;
    fn blocks(request: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>>;
}

/// 处理通过校验的输入，返回供页面展示的区块。
pub type ToolHandler = fn(&mut Request, Value) -> HttpFuture<'_, Result<Vec<Block>, HttpError>>;

/// 独立工具使用动作字段和验证器。回调只接收已通过校验的参数及当前请求。
#[derive(Clone, Copy)]
pub struct ToolForm {
    pub fields: &'static [crate::Field],
    pub handle: ToolHandler,
}

#[derive(Clone, Copy)]
pub(super) struct PageInfo {
    pub form: Option<ToolForm>,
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

pub(crate) fn submit_ability(path: &str) -> String {
    format!("admin.pages.{path}.submit")
}

pub fn register_page<P: Page>(router: &mut Router) -> Result<(), RoutingError> {
    let registry = App::get_container()?.make::<Registry>()?;
    let mut pages = registry.pages.write().expect("后台页面注册表锁中毒");
    if !valid_path(P::PATH)
        || P::PATH.len() > 100
        || P::LABEL.chars().count() > 100
        || P::LABEL.trim().is_empty()
        || !super::valid_menu_group(P::MENU_GROUP)
        || P::FORM.is_some_and(|form| {
            form.fields.is_empty()
                || !super::valid_inputs(form.fields, |name| {
                    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                })
        })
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
            form: P::FORM,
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
        if P::FORM.is_some() {
            let submit = submit_ability(P::PATH);
            crate::roles::define(&gate, [submit.clone()]);
            router
                .post(&format!("/pages/{}/submit", P::PATH), run::<P>)
                .name(&format!("admin.api.pages.{}.submit", P::PATH))
                .can(&submit, &[]);
        }
        Ok(())
    })
}

fn show<P: Page>(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let blocks = P::blocks(request).await?;
        let mut data = json!({"version":1,"resource":P::PATH,"blocks":blocks});
        if let Some(form) = P::FORM
            && Gate::allows(request, &submit_ability(P::PATH), &[]).await?
        {
            data["tool"] =
                json!({"fields":form.fields,"form":crate::openapi::tool_form(form.fields)});
        }
        Ok(Response::json(StatusCode::OK, ApiResult::success(data))?
            .with_header("cache-control", "private, no-store"))
    })
}

fn run<P: Page>(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        Gate::authorize(request, &ability(P::PATH), &[]).await?;
        let form = P::FORM.ok_or(HttpError::NotFound)?;
        let data = request
            .json_field(None)
            .await?
            .ok_or_else(|| super::invalid("body"))?;
        let values = super::actions::parameters(form.fields, data).await?;
        let blocks = (form.handle)(request, values).await?;
        Ok(Response::json(StatusCode::OK, ApiResult::success(blocks))?
            .with_header("cache-control", "private, no-store"))
    })
}
