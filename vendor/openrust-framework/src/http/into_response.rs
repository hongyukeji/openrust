use std::convert::Infallible;

use axum::body::Bytes;
use http::{HeaderMap, HeaderName, HeaderValue};

use super::{Body, IntoStatusCode, Response, ResponseHeaders, ResponseOutput, StatusCode};

/// 将处理器的返回值转换成 HTTP 响应。应用可以为自己的类型实现此契约。
pub trait IntoResponse: Sized {
    fn into_response(self) -> Response;

    /// 设置响应状态码。
    fn with_status(self, status: impl IntoStatusCode) -> Response {
        self.into_response().with_status(status)
    }

    /// 将 Cookie 附加到转换后的响应。
    fn with_cookie(self, cookie: impl Into<crate::cookie::Cookie>) -> Response {
        self.into_response().with_cookie(cookie)
    }

    /// 删除名称、路径与域匹配的 Cookie。
    fn without_cookie(self, cookie: impl Into<crate::cookie::Removal>) -> Response {
        self.into_response().without_cookie(cookie)
    }

    /// 设置一个响应头，同名值由后写入的值替换。
    fn with_header<K, V>(self, name: K, value: V) -> Response
    where
        K: TryInto<HeaderName>,
        V: TryInto<HeaderValue>,
    {
        self.into_response().with_header(name, value)
    }

    /// 批量设置响应头。
    fn with_headers<H, Kind>(self, headers: H) -> Response
    where
        H: ResponseHeaders<Kind>,
    {
        self.into_response().with_headers(headers)
    }
}

impl<T: ResponseOutput> IntoResponse for T {
    fn into_response(self) -> Response {
        ResponseOutput::into_response(self).unwrap_or_else(Response::failed_build)
    }
}

impl<T: IntoResponse, E: IntoResponse> IntoResponse for Result<T, E> {
    fn into_response(self) -> Response {
        match self {
            Ok(value) => value.into_response(),
            Err(error) => error.into_response(),
        }
    }
}

impl<R: IntoResponse> IntoResponse for (R,) {
    fn into_response(self) -> Response {
        self.0.into_response()
    }
}

// 末尾允许使用框架响应，前置部件沿用 Axum 的约束与执行顺序。
macro_rules! response_tuple {
    ($($part:ident: $value:ident),+) => {
        impl<$($part,)+ R> IntoResponse for ($($part,)+ R)
        where
            R: IntoResponse,
            ($($part,)+ http::Response<Body>): axum::response::IntoResponse,
        {
            fn into_response(self) -> Response {
                let ($($value,)+ response) = self;
                response.into_response().apply_response_tuple(|response| {
                    axum::response::IntoResponse::into_response(($($value,)+ response))
                })
            }
        }
    };
}

macro_rules! response_tuples {
    ([$($part:ident: $value:ident),*]; $next:ident: $item:ident $(, $rest:ident: $tail:ident)*) => {
        response_tuple!($($part: $value,)* $next: $item);
        response_tuples!([$($part: $value,)* $next: $item]; $($rest: $tail),*);
    };
    ([$($part:ident: $value:ident),*];) => {};
}

response_tuples!([];
    P1: p1, P2: p2, P3: p3, P4: p4, P5: p5, P6: p6, P7: p7, P8: p8,
    P9: p9, P10: p10, P11: p11, P12: p12, P13: p13, P14: p14, P15: p15, P16: p16
);

impl IntoResponse for Infallible {
    fn into_response(self) -> Response {
        match self {}
    }
}

macro_rules! from_axum {
    ($($ty:ty),* $(,)?) => {
        $(
            impl IntoResponse for $ty {
                fn into_response(self) -> Response {
                    Response::from_http(axum::response::IntoResponse::into_response(self))
                }
            }
        )*
    };
}

from_axum!(
    (),
    StatusCode,
    HeaderMap,
    http::response::Parts,
    Body,
    Bytes
);
