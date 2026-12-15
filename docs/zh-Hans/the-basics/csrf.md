# CSRF 保护

## 防止 CSRF 请求

配置会话驱动后，默认 `web` 组在路由模型绑定前运行 `PreventRequestForgery`。GET、HEAD 和 OPTIONS 视为读取请求。其他请求可通过 `Sec-Fetch-Site: same-origin` 直接通过验证。浏览器未提供可接受的来源信息时，中间件回退到当前会话令牌校验。

可通过表单字段 `_token`、请求头 `X-CSRF-TOKEN`，或将解码后的 `XSRF-TOKEN` Cookie 值放入 `X-XSRF-TOKEN` 请求头传入令牌。令牌缺失或不匹配时返回 HTTP 403，并附带 `X-CSRF-Error: token-mismatch` 响应头。JavaScript 可以读取加密的 `XSRF-TOKEN` Cookie。

## 排除 URI

直接构造中间件时可用 `openrust::session::PreventRequestForgery::new().except(["hooks/*"]).origin_only()`。每次调用 `except` 都会取得构造器所有权并追加路径。将 `use_origin_only(true)` 改为 `origin_only()`，将 `allow_same_site(true)` 改为 `allow_same_site()`；原参数为 `false` 时省略对应调用。应用的三参数配置保持不变。

在 `with_middleware` 中用 `prevent_request_forgery` 排除第三方 webhook 等路径。第二个参数开启仅来源模式，来源不匹配时返回 HTTP 403，并停止写入 XSRF Cookie。第三个参数允许同站来源。

```rust
use openrust::foundation::configuration::Middleware;

fn configure(middleware: &mut Middleware) {
    middleware.prevent_request_forgery(["hooks/*"], false, false);
}
```
