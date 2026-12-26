use std::{convert::Infallible, fmt::Write as _};

use axum::{
    body::Body,
    extract::{MatchedPath, OriginalUri},
    response::Response,
};
use http::{Extensions, Request, uri::PathAndQuery};
use tokio::sync::OnceCell;
use tower::{ServiceExt as _, service_fn};

use crate::routing::params::{MatchedPathParameters, parameter_error};

use super::HttpError;

static EMPTY_PATH: OnceCell<Extensions> = OnceCell::const_new();

#[derive(Clone)]
struct AxumPathInstalled;

pub(super) async fn install(extensions: &mut Extensions) -> Result<(), HttpError> {
    let Some(captures) = extensions.get::<MatchedPathParameters>() else {
        return Ok(());
    };
    if extensions.get::<AxumPathInstalled>().is_some() {
        return Ok(());
    }

    let mut scratch = EMPTY_PATH
        .get_or_try_init(|| {
            route_extensions("/", PathAndQuery::from_static("/"), Extensions::new())
        })
        .await?
        .clone();
    for (name, value) in captures.raw.as_deref().unwrap_or(&captures.with_defaults) {
        // 单个通配段保留捕获中的斜杠和路径长度，也适用于多个参数逐次收集。
        let path = capture_path(value)?;
        scratch = route_extensions(&format!("/{{*{name}}}"), path, scratch).await?;
    }
    extensions.extend(scratch);
    extensions.insert(AxumPathInstalled);
    Ok(())
}

pub(super) fn clear(extensions: &mut Extensions) {
    if extensions.remove::<AxumPathInstalled>().is_some()
        && let Some(empty) = EMPTY_PATH.get()
    {
        extensions.extend(empty.clone());
    }
}

fn capture_path(value: &str) -> Result<PathAndQuery, HttpError> {
    let mut path = String::with_capacity(1 + value.len());
    path.push('/');
    for ch in value.chars() {
        match ch {
            '\0'..=' ' | '%' | '?' | '#' | '<' | '>' | '`' | '\u{7f}' => {
                write!(path, "%{:02X}", ch as u32).expect("写入 String 不会失败");
            }
            _ => path.push(ch),
        }
    }
    path.parse()
        .map_err(|_| parameter_error("Axum 路径参数无法表示为路由段"))
}

async fn route_extensions(
    template: &str,
    path: PathAndQuery,
    extensions: Extensions,
) -> Result<Extensions, HttpError> {
    // 借用 Axum 的路由服务创建私有路径捕获。临时 URI 和路由标识只在这里使用。
    let service = service_fn(|request: Request<Body>| async move {
        let (mut parts, _) = request.into_parts();
        parts.extensions.remove::<OriginalUri>();
        parts.extensions.remove::<MatchedPath>();
        let mut response = Response::new(Body::empty());
        *response.extensions_mut() = parts.extensions;
        Ok::<_, Infallible>(response)
    });
    let mut request = Request::new(Body::empty());
    *request.uri_mut() = path.into();
    *request.extensions_mut() = extensions;
    let mut response = axum::Router::new()
        .route_service(template, service)
        .oneshot(request)
        .await
        .unwrap_or_else(|error| match error {});
    if response.status().is_success() {
        Ok(std::mem::take(response.extensions_mut()))
    } else {
        Err(parameter_error("Axum 路由服务未接收捕获参数"))
    }
}
