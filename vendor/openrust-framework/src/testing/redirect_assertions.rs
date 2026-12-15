use crate::{
    contracts::routing::UrlGenerator as _,
    routing::{HandlerId, RouteHandler, RouteParameter, signed::InvalidSignature},
    url::{RouteParams, route_from},
};

use super::{TestResponse, response_metadata::resolve_url};

impl TestResponse {
    /// 按路由名称和参数断言重定向目标。
    #[track_caller]
    pub fn assert_redirect_to_named_route<'params>(
        &self,
        name: impl AsRef<str>,
        parameters: impl AsRef<[RouteParameter<'params>]>,
    ) -> &Self {
        let target = self.redirect_url(
            self.urls().route(name.as_ref(), parameters.as_ref(), true),
            "无法生成预期路由",
        );
        self.assert_redirect().assert_location(&target)
    }

    /// 按已登记的处理器和参数断言重定向目标。
    #[track_caller]
    pub fn assert_redirect_to_route<H, Arguments>(
        &self,
        handler: H,
        parameters: impl RouteParams,
    ) -> &Self
    where
        H: RouteHandler<Arguments>,
    {
        let target = self.redirect_url(
            route_from(self.urls(), HandlerId::of(handler), parameters),
            "无法生成预期处理器路由",
        );
        self.assert_redirect_to(target)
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
        let location = self.assert_redirect_location();
        let current = self.urls().current().ok();
        let mut location = resolve_url(current.as_deref(), location)
            .unwrap_or_else(|| panic!("签名重定向地址无效{}", self.response_diagnostic()));
        if let Err(error) = self.urls().validate_absolute_signature_at(
            &location.origin().ascii_serialization(),
            location.path(),
            location.query(),
            &[],
            &[],
            self.assertion_time(),
        ) {
            let reason = match error {
                InvalidSignature::Expired => "签名链接已过期",
                InvalidSignature::Incorrect => "重定向签名无效",
            };
            panic!("{reason}{}", self.response_diagnostic());
        }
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
