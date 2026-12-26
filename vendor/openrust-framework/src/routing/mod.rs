//! Route registration and dispatch.

pub(crate) mod binding;
pub(crate) mod bound;
pub(crate) mod console;
mod controller_dispatcher;
mod controller_middleware;
mod current_route;
mod error;
pub mod events;
mod form_request_handler;
mod handler_resource;
pub mod middleware;
mod model_response;
mod model_scope;
pub(crate) mod params;
mod params_de;
mod redirect_target;
mod redirector;
mod request_path;
mod resource;
mod response_output;
mod route;
pub(crate) mod route_cache;
mod route_group;
mod route_pattern;
mod route_url_generator;
pub mod table;
pub(crate) use route_url_generator::append_segment as append_url_segment;
mod assets;
mod router;
pub mod signed;
mod static_mount;
mod url_generator;
mod view_controller;

pub use crate::{foundation::configuration::PackageRouting as Routing, url};
pub use binding::BindingContext;
#[doc(hidden)]
pub use bound::{
    __Parameter, __RouteColumn, __RouteColumnCondition, __extract_route_model,
    __unknown_model_field, __unknown_route_field, RouteModelLookup as __RouteModelLookup,
};
pub use bound::{Bound, RouteModel};
pub use controller_dispatcher::{
    ControllerDependencies, ControllerDispatcher, InvokableController,
};
pub use controller_middleware::{ControllerMiddleware, HasMiddleware};
pub use current_route::{CurrentRoute, HandlerId, RouteHandler, RouteMatcher};
pub use error::RoutingError;
#[doc(hidden)]
pub use handler_resource::{
    __AddResourceAction, __MissingResourceAction, __ResourceAction, __SkipResourceAction,
    ResourceDefinition,
};
pub use handler_resource::{Actions, Resource, ResourceRoutes};
#[doc(hidden)]
pub use inventory as __inventory;
pub use middleware::{IntoMiddleware, MiddlewareEntry};
#[doc(hidden)]
pub use model_response::ModelResponse;
#[doc(hidden)]
pub use model_scope::{
    __RouteParent, __RouteParentLookup, __RouteScope, __RouteScopeFuture, __RouteScopeSide,
    __find_declared_route_model, __scope_belongs_to,
};
/// 在异步函数定义处检查处理器的参数、返回值和 Future。
///
/// 读取请求正文的原生提取器须放在参数末尾。
///
/// ```compile_fail,E0277
/// use openrust::{http::Request, routing::{Params, debug_handler}};
///
/// #[debug_handler]
/// async fn show(_: Request, _: Params<u32>) -> String {
///     String::new()
/// }
/// ```
///
/// 处理器的返回值须能转换为路由响应。
///
/// ```compile_fail,E0277
/// use openrust::routing::debug_handler;
///
/// struct UnsupportedResponse;
///
/// #[debug_handler]
/// async fn show() -> UnsupportedResponse {
///     UnsupportedResponse
/// }
/// ```
pub use openrust_routing_macros::debug_handler;
pub use openrust_routing_macros::{controller, resource};
pub use params::Params;
pub use resource::ResourceAction as Action;
pub(crate) use resource::ResourceKind;
pub use resource::{ResourceAction, ResourceController, ResourceRegistration};
#[doc(hidden)]
pub use response_output::RouteDependency;
pub use route::{Route, RouteMetadata};
pub use route_group::{RouteGroup, RouterGroup};
pub use router::{IntoRouteHandler, RouteListEntry, Router};
pub use table::{Group, RouteInfo, RouteTable};
pub use view_controller::{ViewController, ViewRouteOptions};

pub use route_url_generator::RouteUrlGenerator;
pub(crate) use route_url_generator::encode_path_text;
pub use url_generator::{
    RouteParameter, RouteParameters, SignatureMode, SignatureQueryFilter, UrlError, UrlGenerator,
    UrlResult, UrlValue,
};

pub(crate) use url_generator::{encode_query_value, json_parameters, url_uri, valid_http_url};

pub(crate) use redirector::redirect_response;
pub use redirector::{RedirectOptions, Redirector};

#[doc(hidden)]
pub mod __debug {
    use std::future::{Future, Ready};

    use super::{IntoRouteHandler, RouteDependency};
    use crate::{
        foundation::http::{FormRequest, ValidatedFormRequest},
        http::{HttpError, Request, Response},
    };

    pub struct ValidatedForm;

    #[diagnostic::on_unimplemented(
        message = "参数 `{Self}` 无法放在处理器末尾参数之前",
        label = "检查此参数",
        note = "读取正文的原生提取器须放在最后"
    )]
    pub trait Argument<Mode> {}

    impl<T: RouteDependency> Argument<()> for T {}

    // FormRequest 由单独的路由适配器解析，可以与 Inject 参数一起使用。
    impl<T: FormRequest + Default + 'static> Argument<ValidatedForm> for ValidatedFormRequest<T> {}

    pub fn argument<T: Argument<Mode>, Mode>() {}

    pub fn last_argument<T, Args>()
    where
        fn(T) -> Ready<Result<Response, HttpError>>: IntoRouteHandler<Args>,
    {
    }

    // 以唯一的正文参数验证原生响应适配，避开无参数的模型和 API 资源适配。
    pub fn output<T, Args>(_: &impl Future<Output = T>)
    where
        fn(Request) -> Ready<T>: IntoRouteHandler<Args>,
    {
    }

    pub fn output_without_arguments<T, Args>(_: &impl Future<Output = T>)
    where
        fn() -> Ready<T>: IntoRouteHandler<Args>,
    {
    }

    pub fn handler<Arguments>(_: impl IntoRouteHandler<Arguments>) {}

    pub fn send(_: impl Future + Send) {}

    pub fn value<T>() -> T {
        unreachable!("处理器诊断仅在编译时进行")
    }
}
