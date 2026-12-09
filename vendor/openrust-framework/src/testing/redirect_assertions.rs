use std::marker::PhantomData;

use crate::{
    contracts::routing::UrlGenerator as _,
    routing::{HandlerId, RouteHandler, RouteParameter, SignatureMode},
    url::{RouteParams, route_from},
};

use super::{TestResponse, response_metadata::resolve_url};

/// 已命名路由的参数类型标记，由断言入口推断。
#[doc(hidden)]
pub struct ByName<'params>(PhantomData<&'params ()>);

/// 已登记处理器的签名类型标记，由断言入口推断。
#[doc(hidden)]
pub struct ByHandler<Arguments>(PhantomData<fn() -> Arguments>);

/// 根据路由名称或已登记处理器生成测试所需的重定向目标。
pub trait RedirectRoute<Parameters, Kind> {
    #[doc(hidden)]
    fn assert_redirect(self, response: &TestResponse, parameters: Parameters) -> &TestResponse;
}

impl<'params, Name, Parameters> RedirectRoute<Parameters, ByName<'params>> for Name
where
    Name: AsRef<str>,
    Parameters: AsRef<[RouteParameter<'params>]>,
{
    #[track_caller]
    fn assert_redirect(self, response: &TestResponse, parameters: Parameters) -> &TestResponse {
        let target = response.redirect_url(
            response
                .urls()
                .route(self.as_ref(), parameters.as_ref(), true),
            "无法生成预期路由",
        );
        response.assert_redirect(Some(&target))
    }
}

impl<H, Arguments, Parameters> RedirectRoute<Parameters, ByHandler<Arguments>> for H
where
    H: RouteHandler<Arguments>,
    Parameters: RouteParams,
{
    #[track_caller]
    fn assert_redirect(self, response: &TestResponse, parameters: Parameters) -> &TestResponse {
        let target = response.redirect_url(
            route_from(response.urls(), HandlerId::of(self), parameters),
            "无法生成预期处理器路由",
        );
        response.assert_redirect_to(target)
    }
}

impl TestResponse {
    /// 按已登记的处理器或路由名断言重定向目标。
    #[track_caller]
    pub fn assert_redirect_to_route<Parameters, Kind>(
        &self,
        route: impl RedirectRoute<Parameters, Kind>,
        parameters: Parameters,
    ) -> &Self {
        route.assert_redirect(self, parameters)
    }

    /// 核对处理器签名路由的地址、参数、绝对签名与到期时间。
    #[track_caller]
    pub fn assert_redirect_to_signed_route<H, Arguments>(
        &self,
        handler: H,
        parameters: impl RouteParams,
    ) -> &Self
    where
        H: RouteHandler<Arguments>,
    {
        let location = self
            .header("location")
            .filter(|_| self.status().is_redirection())
            .unwrap_or_else(|| panic!("响应没有有效的重定向目标{}", self.response_diagnostic()));
        let current = self.urls().current().ok();
        let mut location = resolve_url(current.as_deref(), location)
            .unwrap_or_else(|| panic!("签名重定向地址无效{}", self.response_diagnostic()));
        self.assert_signed_location(
            &location[..url::Position::AfterQuery],
            SignatureMode::Absolute,
        );
        let expected = self.redirect_url(
            route_from(self.urls(), HandlerId::of(handler), parameters),
            "无法生成预期签名处理器路由",
        );
        let expected_url = url::Url::parse(&expected).unwrap_or_else(|error| {
            panic!(
                "预期签名处理器路由无效，{error}{}",
                self.response_diagnostic()
            )
        });
        let query = location
            .query()
            .unwrap_or_default()
            .split('&')
            .filter(|part| {
                !part.is_empty() && !matches!(part.split('=').next(), Some("expires" | "signature"))
            })
            .collect::<Vec<_>>()
            .join("&");
        location.set_query((!query.is_empty()).then_some(query.as_str()));
        assert!(
            location == expected_url,
            "签名重定向目标应为 {expected_url}，实际为 {location}{}",
            self.response_diagnostic()
        );
        self
    }
}
