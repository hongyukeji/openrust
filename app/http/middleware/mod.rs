//! 应用 HTTP 中间件。

use openrust::http::{Next, Request, Response, middleware};

#[middleware]
pub async fn default_middleware(request: Request, next: Next) -> Response {
    next.run(request).await
}
