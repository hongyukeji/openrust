//! 按应用作用域生成路径和处理器链接。

use std::time::{Duration, SystemTime};

#[doc(inline)]
pub use crate::route;
pub use crate::routing::signed::InvalidSignature;

use crate::{
    contracts::routing::UrlRoutable,
    routing::{HandlerId, RouteHandler, UrlError, UrlResult, UrlValue},
    support::facades::Url,
};

/// 返回处理器对应路由的绝对 URL。
pub fn route<H, Arguments>(handler: H, parameters: impl RouteParams) -> UrlResult<String>
where
    H: RouteHandler<Arguments>,
{
    route_to(HandlerId::of(handler), parameters)
}

/// 使用处理器类型标识生成 URL。
pub fn route_to(handler: HandlerId, parameters: impl RouteParams) -> UrlResult<String> {
    route_from(&Url::generator()?, handler, parameters)
}

/// 在当前请求的 origin 下生成绝对 URL。应用作用域中的独立任务使用应用配置。
#[track_caller]
#[must_use]
pub fn to(path: &str) -> String {
    let urls = Url::generator().expect("url::to() 只能在应用作用域中调用");
    if is_url(path) {
        return path.to_owned();
    }

    let (path, query) = path
        .split_once('?')
        .map_or((path, None), |(path, query)| (path, Some(query)));
    let path = path.trim_matches('/');
    let mut url = urls.context_origin();
    if !path.is_empty() {
        url.push('/');
        url.push_str(path);
    }
    if let Some(query) = query {
        url.push('?');
        url.push_str(query);
    }
    url
}

fn is_url(path: &str) -> bool {
    ["#", "//", "http://", "https://", "mailto:", "tel:", "sms:"]
        .iter()
        .any(|prefix| path.starts_with(prefix))
        || path.split_once("://").is_some_and(|(scheme, _)| {
            !scheme.is_empty()
                && scheme
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"+-.".contains(&byte))
        })
}

/// 百分号编码单个路径段，包含需要保留的点号段。
#[must_use]
pub fn encode_segment(segment: &str) -> String {
    let mut encoded = String::with_capacity(segment.len());
    crate::routing::append_url_segment(&mut encoded, segment);
    encoded
}

/// 生成包资源 URL。已注册的文件用内容散列标记版本。
#[track_caller]
#[must_use]
pub fn vendor_asset(namespace: &str, path: &str) -> String {
    vendor_asset_url(namespace, path).expect("url::vendor_asset() 只能在应用作用域中调用")
}

pub(crate) fn vendor_asset_url(namespace: &str, path: &str) -> UrlResult<String> {
    let urls = Url::generator()?;
    let path = path.trim_start_matches('/');
    let mut url = format!("{}/vendor/{namespace}/{path}", urls.context_origin());
    if let Some(hash) = urls.package_asset_hash(namespace, path) {
        url.push_str("?id=");
        url.push_str(&hash);
    }
    Ok(url)
}

pub(crate) fn route_from(
    urls: &crate::routing::UrlGenerator,
    handler: HandlerId,
    parameters: impl RouteParams,
) -> UrlResult<String> {
    let parameters = urls.handler_parameters(handler, parameters.into_params())?;
    urls.route_handler(handler, &parameters)
}

/// 生成绑定到绝对地址的签名路由链接。
pub fn signed_route<H, Arguments>(handler: H, parameters: impl RouteParams) -> UrlResult<String>
where
    H: RouteHandler<Arguments>,
{
    let generator = Url::generator()?;
    let handler = HandlerId::of(handler);
    let parameters = generator.handler_parameters(handler, parameters.into_params())?;
    generator.signed_handler_route(handler, &parameters, None)
}

/// 签名链接到期时刻，或从应用时钟开始计算的有效时长。
pub enum Expiration {
    At(SystemTime),
    After(Duration),
}

impl From<SystemTime> for Expiration {
    fn from(value: SystemTime) -> Self {
        Self::At(value)
    }
}

impl From<Duration> for Expiration {
    fn from(value: Duration) -> Self {
        Self::After(value)
    }
}

impl From<Expiration> for crate::time::Moment {
    fn from(expiration: Expiration) -> Self {
        match expiration {
            Expiration::At(time) => time.into(),
            Expiration::After(duration) => duration.into(),
        }
    }
}

/// 为处理器生成具有有效期的签名链接。
pub fn temporary_signed_route<H, Arguments>(
    handler: H,
    expiration: impl Into<crate::time::Moment>,
    parameters: impl RouteParams,
) -> UrlResult<String>
where
    H: RouteHandler<Arguments>,
{
    temporary_signed_route_to(HandlerId::of(handler), expiration, parameters)
}

/// 为已识别的处理器类型生成具有有效期的签名链接。
pub fn temporary_signed_route_to(
    handler: HandlerId,
    expiration: impl Into<crate::time::Moment>,
    parameters: impl RouteParams,
) -> UrlResult<String> {
    let generator = Url::generator()?;
    let expiration = expiration.into().time();
    let parameters = generator.handler_parameters(handler, parameters.into_params())?;
    generator.signed_handler_route(handler, &parameters, Some(expiration))
}

/// 可放入路由路径、域名或查询字符串的值。
pub trait RouteParam {
    fn to_route_param(&self) -> String;

    #[doc(hidden)]
    fn __to_route_field(&self, _field: Option<&str>) -> Result<String, String> {
        Ok(self.to_route_param())
    }

    #[doc(hidden)]
    fn as_url_value(&self) -> UrlValue<'_> {
        UrlValue::String(self.to_route_param())
    }

    #[doc(hidden)]
    fn into_url_value<'a>(self) -> UrlValue<'a>
    where
        Self: 'a + Sized,
    {
        UrlValue::String(self.to_route_param())
    }
}

macro_rules! display_parameters {
    ($($kind:ty),+ $(,)?) => {
        $(
            impl RouteParam for $kind {
                fn to_route_param(&self) -> String { self.to_string() }
            }
        )+
    };
}

display_parameters!(
    str,
    String,
    i8,
    i16,
    i32,
    i64,
    i128,
    isize,
    u8,
    u16,
    u32,
    u64,
    u128,
    usize,
    uuid::Uuid,
    ulid::Ulid,
);

impl<T: RouteParam> RouteParam for Option<T> {
    fn __to_route_field(&self, field: Option<&str>) -> Result<String, String> {
        self.as_ref()
            .map_or_else(|| Ok(String::new()), |value| value.__to_route_field(field))
    }

    fn to_route_param(&self) -> String {
        self.as_ref().map(T::to_route_param).unwrap_or_default()
    }

    fn as_url_value(&self) -> UrlValue<'_> {
        self.as_ref()
            .map_or(UrlValue::Null, RouteParam::as_url_value)
    }

    fn into_url_value<'a>(self) -> UrlValue<'a>
    where
        Self: 'a,
    {
        self.map_or(UrlValue::Null, RouteParam::into_url_value)
    }
}

impl<T: RouteParam + ?Sized> RouteParam for &T {
    fn __to_route_field(&self, field: Option<&str>) -> Result<String, String> {
        T::__to_route_field(*self, field)
    }

    fn to_route_param(&self) -> String {
        T::to_route_param(*self)
    }

    fn as_url_value(&self) -> UrlValue<'_> {
        T::as_url_value(*self)
    }

    fn into_url_value<'a>(self) -> UrlValue<'a>
    where
        Self: 'a,
    {
        T::as_url_value(self)
    }
}

/// 手写 UrlRoutable 的借用适配器，保留目标占位符指定的字段。
pub fn model(value: &dyn UrlRoutable) -> impl RouteParam + '_ {
    ModelParam(value)
}

struct ModelParam<'a>(&'a dyn UrlRoutable);

impl RouteParam for ModelParam<'_> {
    fn __to_route_field(&self, field: Option<&str>) -> Result<String, String> {
        self.0
            .__route_parameter(field)
            .and_then(|key| key.map_or(Ok(None), |value| value.scalar()))
            .map(Option::unwrap_or_default)
            .map_err(|error| error.to_string())
    }

    fn to_route_param(&self) -> String {
        self.__to_route_field(None).unwrap_or_default()
    }

    fn as_url_value(&self) -> UrlValue<'_> {
        UrlValue::Model(self.0)
    }

    fn into_url_value<'a>(self) -> UrlValue<'a>
    where
        Self: 'a,
    {
        UrlValue::Model(self.0)
    }
}

/// 构造路由 URL 时使用的具名参数与位置参数。
#[derive(Default)]
pub struct Params<'a>(pub(crate) Vec<__private::Param<'a>>);

impl std::fmt::Debug for Params<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Params").field("len", &self.0.len()).finish()
    }
}

/// 接受单个值、元组、具名参数列表或空元组。
pub trait RouteParams {
    #[doc(hidden)]
    fn into_params<'a>(self) -> Params<'a>
    where
        Self: 'a;
}

impl RouteParams for () {
    fn into_params<'a>(self) -> Params<'a> {
        Params::default()
    }
}

impl RouteParams for Params<'_> {
    fn into_params<'a>(self) -> Params<'a>
    where
        Self: 'a,
    {
        self
    }
}

impl<T: RouteParam> RouteParams for T {
    fn into_params<'a>(self) -> Params<'a>
    where
        Self: 'a,
    {
        Params(vec![__private::positional(self)])
    }
}

macro_rules! tuple_parameters {
    ($($kind:ident: $value:ident),+) => {
        impl<$($kind: RouteParam),+> RouteParams for ($($kind,)+) {
            fn into_params<'a>(self) -> Params<'a>
            where
                Self: 'a,
            {
                let ($($value,)+) = self;
                Params(vec![$(__private::positional($value)),+])
            }
        }
    };
}

tuple_parameters!(A: a, B: b);
tuple_parameters!(A: a, B: b, C: c);
tuple_parameters!(A: a, B: b, C: c, D: d);

fn named_parameters<'a, K: AsRef<str>, V: RouteParam + 'a>(
    values: impl IntoIterator<Item = (K, V)>,
) -> Params<'a> {
    Params(
        values
            .into_iter()
            .map(|(key, value)| __private::named(key.as_ref(), value))
            .collect(),
    )
}

impl<K: AsRef<str>, V: RouteParam, const N: usize> RouteParams for [(K, V); N] {
    fn into_params<'a>(self) -> Params<'a>
    where
        Self: 'a,
    {
        named_parameters(self)
    }
}

impl<K: AsRef<str>, V: RouteParam> RouteParams for Vec<(K, V)> {
    fn into_params<'a>(self) -> Params<'a>
    where
        Self: 'a,
    {
        named_parameters(self)
    }
}

impl<K: AsRef<str>, V: RouteParam> RouteParams for &[(K, V)] {
    fn into_params<'a>(self) -> Params<'a>
    where
        Self: 'a,
    {
        Params(
            self.iter()
                .map(|(key, value)| __private::named(key.as_ref(), value))
                .collect(),
        )
    }
}

impl<K: AsRef<str>, V: RouteParam, const N: usize> RouteParams for &[(K, V); N] {
    fn into_params<'a>(self) -> Params<'a>
    where
        Self: 'a,
    {
        self.as_slice().into_params()
    }
}

impl<K: AsRef<str>, V: RouteParam> RouteParams for &Vec<(K, V)> {
    fn into_params<'a>(self) -> Params<'a>
    where
        Self: 'a,
    {
        self.as_slice().into_params()
    }
}

#[doc(hidden)]
pub mod __private {
    use super::{Params, RouteParam};

    pub struct Param<'a> {
        pub(crate) name: Option<String>,
        pub(crate) value: Box<dyn RouteParam + 'a>,
    }

    pub fn name(identifier: &str) -> &str {
        identifier.strip_prefix("r#").unwrap_or(identifier)
    }

    pub fn positional<'a, T: RouteParam + 'a>(value: T) -> Param<'a> {
        Param { name: None, value: Box::new(value) }
    }

    pub fn named<'a, T: RouteParam + 'a>(key: &str, value: T) -> Param<'a> {
        Param { name: Some(key.to_owned()), value: Box::new(value) }
    }

    pub fn params(parameters: Vec<Param<'_>>) -> Params<'_> {
        Params(parameters)
    }
}

/// 以处理器生成 URL，支持位置参数或具名参数。
#[macro_export]
macro_rules! route {
    (@key $name:ident) => { $crate::url::__private::name(stringify!($name)) };
    (@key $name:literal) => { $name };
    ($handler:expr $(,)?) => {
        $crate::url::route($handler, ())
    };
    ($handler:expr, $($name:tt = $value:expr),+ $(,)?) => {
        $crate::url::route($handler, $crate::url::__private::params(vec![
            $($crate::url::__private::named($crate::route!(@key $name), $value)),+
        ]))
    };
    ($handler:expr, $parameters:expr $(,)?) => {
        $crate::url::route($handler, $parameters)
    };
    ($handler:expr, $($value:expr),+ $(,)?) => {
        $crate::url::route($handler, $crate::url::__private::params(vec![
            $($crate::url::__private::positional($value)),+
        ]))
    };
}
