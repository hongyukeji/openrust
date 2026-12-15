# CSRF Protection

## Preventing CSRF Requests

With a configured session driver, the default `web` group runs `PreventRequestForgery` before route model binding. GET, HEAD and OPTIONS are read requests. For other methods, `Sec-Fetch-Site: same-origin` is accepted. When browser fetch metadata is unavailable or does not match, the middleware checks the current session token.

Use the `_token` form field, the `X-CSRF-TOKEN` header, or the decoded value of the `XSRF-TOKEN` cookie in the `X-XSRF-TOKEN` header. A missing or mismatched token returns HTTP 403 with the `X-CSRF-Error: token-mismatch` header. The encrypted `XSRF-TOKEN` cookie is readable by JavaScript.

## Excluding URIs

When building middleware directly, use `openrust::session::PreventRequestForgery::new().except(["hooks/*"]).origin_only()`. Each `except` consumes the builder and adds paths. Replace `use_origin_only(true)` with `origin_only()` and `allow_same_site(true)` with `allow_same_site()`. Omit either call for `false`. The three-argument application configuration is unchanged.

Use `prevent_request_forgery` in `with_middleware` to exclude paths such as a third-party webhook. The second argument selects origin-only mode, which rejects origin mismatches with HTTP 403 and suppresses the XSRF cookie. The third argument permits same-site fetch metadata.

```rust
use openrust::foundation::configuration::Middleware;

fn configure(middleware: &mut Middleware) {
    middleware.prevent_request_forgery(["hooks/*"], false, false);
}
```
