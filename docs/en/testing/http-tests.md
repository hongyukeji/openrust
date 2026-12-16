# HTTP Tests

## Dispatching requests

Use [TestApp](getting-started.md) to configure the application and dispatch requests through the HTTP kernel in the test process. Use `get` for an empty GET or `call` with an HTTP request containing the method, headers, and body.
By default, the test application uses the `testing` environment and the `en` locale. If you supply your own configuration loader, include the locale you want the application to use.

```rust
use openrust::{foundation::configuration::Routing, testing::TestApp};

#[tokio::test]
async fn health_route_responds() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut test = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().health("/up"))
    })?;
    test.get("/up").await?.assert_ok();
    Ok(())
}
```

## Building application requests {#native-request-builder}

Import `MakesHttpRequests` or the testing prelude to build a test request on an application instance. Await the request to get a `TestResponse`. Use `get`, `head`, `post`, `put`, `patch` and `delete`, or call `request(method, uri)` for other methods.

```rust
use openrust::{
    foundation::configuration::Routing,
    testing::{MakesHttpRequests, TestApp},
};

#[tokio::test]
async fn test_health_requests() {
    let fixture = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().health("/up"))
    }).unwrap();
    let app = fixture.app();

    app.get("up")
        .header("accept", "application/json")
        .with_ip([203, 0, 113, 7])
        .await
        .assert_ok();
    app.head("/up").await.assert_ok().assert_content("");
}
```

Relative addresses use `APP_URL`. A custom Host header selects the host for a relative request. The default peer is `127.0.0.1`, and requests send `Sec-Fetch-Site: same-origin`. Use `header`, `token`, `with_ip` and `from` to set headers, a Bearer token, the peer address or the referrer. `json` sets both the content type and Accept header. Use `form` for URL-encoded fields and `body` for raw bytes.

Awaiting a request reports dispatch failures as test failures. Use `send().await` to handle a dispatch error explicitly. A body stream that fails after the response began can be inspected with `assert_body_failed`.

### Replaying cookies and redirects {#test-request-cookies-and-redirects}

Use `cookie` to supply a plain-text test value. `with_cookies_from` replays the response’s cookie values on the wire, including encrypted values. Deleted and expired cookies are skipped. A manually supplied cookie takes precedence over a cookie replayed from a response.

`follow_redirects` follows up to ten redirects within the original origin. It keeps the method and body on 307 and 308, preserves HEAD, and uses GET for other followed redirects. Cookies set along the way carry forward. A redirect to another origin is returned for inspection.

```rust
use openrust::{Application, testing::MakesHttpRequests};

pub async fn check_cookie_round_trip(app: &Application) {
    let response = app.post("/cookies/start").follow_redirects().await;
    response.assert_ok();
    app.get("/cookies/current")
        .with_cookies_from(&response)
        .cookie("theme", "dark")
        .await
        .assert_ok()
        .assert_json_path("theme", &serde_json::json!("dark"));
}
```

### Seeding sessions and acting as a user {#test-request-session-and-user}

`with_session` seeds the Web session with an object. Use dot-notation keys for nested values. Multiple calls merge the seeds, and only the first request in a redirect chain applies them.

`acting_as` accepts a user implementing `openrust::auth::Authenticatable`. A matching `Authenticated<U>` handler or `Authenticate::via` middleware uses that identity. A configured `web` session guard can also read a test user of its registered user type. The test client carries the identity across redirects without writing a login record.

```rust
use openrust::{Application, testing::MakesHttpRequests};
use serde_json::json;

use crate::app::models::Member;

pub async fn check_cart(app: &Application, member: &Member) {
    app.get("/identity/web")
        .acting_as(member)
        .with_session(json!({"cart.quantity": 2}))
        .await
        .assert_ok()
        .assert_json_path("cart.quantity", &json!(2));
}
```

### Uploading test files {#test-request-attachments}

Use `attach` to send multipart files and `form` for the other fields. `Attachment::from_data` uses in-memory bytes, and `Attachment::from_path` reads a file when the request is sent. Relative paths resolve against the application root. The file name determines the default media type. Use `named` or `mime` to set the client metadata.

Multipart requests preserve UTF-8 field names such as `标题` and `附件[]`. Control characters in field names are rejected before dispatch.

Use `fake` to exercise file-size rules and `fake_image` to generate a PNG with specific dimensions. The handler still detects and validates the actual content. A multipart upload cannot also carry a JSON or raw request body.

```rust
use openrust::{Application, http::client::Attachment, testing::MakesHttpRequests};

pub async fn upload_avatar(app: &Application) {
    app.post("/upload/avatar")
        .attach("avatar", Attachment::fake_image("avatar.png", 32, 32))
        .form([("display_name", "Ada")])
        .await
        .assert_ok();
}
```

### Reusing a request {#clone-test-request}

Clone a prepared `TestRequest` to vary headers, cookies, session values, or the payload. Both requests use the same application, but each has its own request configuration. Its debug representation reports metadata such as the method and body length without printing request values.

```rust
use openrust::{Application, testing::MakesHttpRequests};

#[openrust::test]
async fn probes_the_same_application_twice(app: Application) {
    let request = app.get("/up");
    request.clone().header("x-test-probe", "first").await.assert_ok();
    request.header("x-test-probe", "second").await.assert_ok();
}
```

If dispatch fails while awaiting a `TestRequest`, the panic shows where the request was created, even after cloning it. Use `send().await` to handle the error in the test.

## Inspecting responses

The returned `TestResponse` exposes status, headers, and body. Chain `assert_status`, `assert_header`, `assert_content`, or `assert_exact_json` to check them. Body capture has a 1 MiB limit and a five-second timeout. Use a running listener and an HTTP client to test transport behavior such as connection metadata.

### Reading response values {#native-response-inspection}

Use `header` to read a text header, `assert_header_present` to check that a header exists, and `text` to read the response body. `assert_json_count_at(path, count)` counts an array or object at a dot path. An empty path selects the response root.

```rust
use openrust::{foundation::configuration::Routing, http::Body, testing::TestApp};

#[tokio::test]
async fn inspect_health_response() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().health("/up"))
    })?;
    let response = app
        .call(http::Request::get("/up")
            .header("accept", "application/json")
            .body(Body::empty())?)
        .await?;
    response.assert_ok()
        .assert_header_present("content-type")
        .assert_json_count_at("", 1);
    assert_eq!(response.header("content-type"), Some("application/json"));
    assert!(response.text().contains("up"));
    Ok(())
}
```

`assert_redirect()` checks for a `3xx` status and a readable `Location` header. Use `assert_redirect_to("/account")` to also check the target origin and path. A relative `Location` resolves against the original request. A `201 Created` response can be checked with `assert_created()` and a separate `assert_location(...)` assertion. Use `cookie(name)` to read a cookie value, including the decrypted value when applicable. `assert_cookie_present` checks that the response set an active cookie when it was received. A removal directive fails the assertion.

## Response Assertions

Use `assert_json_path` for dot paths, `assert_json_structure` for nested/wildcard structure, and `assert_json_validation_errors` for keys in the JSON `errors` object. `assert_redirect`, `assert_session_has`, and `assert_download` inspect actual response and session state. PHP cookie unserialization and the full set of optional PHP assertion arguments are not provided. Each failed assertion panics with the mismatched value or missing key.

### Cookie and download assertions {#cookies-and-downloads}

Pass the expected text directly. The cookie assertion checks that the response sets an active cookie. It reads the decrypted value when the framework can decrypt it, and otherwise reads the plain value. The download assertion reads the exact attachment name, preferring the UTF-8 `filename*` parameter.

```rust
response.assert_cookie("preferences", "Ada Lovelace");
download.assert_download("报告 7; \"final\".csv");
```

`assert_download` uses the first `filename*` parameter. If it cannot decode that value as UTF-8, it falls back to the first `filename`. Failures distinguish a missing header, an unreadable attachment name and a different filename.

Use `assert_encrypted_cookie(name, Some(text))` to require decryption and verify the plaintext. Use `assert_download_php(Some(text))` to compare the first filename parameter. Passing `None` to either method checks for the respective Cookie or attachment header.

`assert_cookie_expired(name)` checks whether the response removed the cookie when it arrived. `assert_cookie_not_expired(name)` checks whether the cookie is still usable at the current test time. `assert_cookie_missing(name)` checks that the response has no matching Set-Cookie header, including a removal header.

Max-Age takes precedence over Expires for these checks and when replaying cookies. Zero or negative Max-Age removes the cookie immediately. Positive Max-Age starts at response receipt. Other timed cookies expire once the test clock passes their Expires date. A cookie is still valid at the exact expiry time, and a session cookie has no expiry time.

## Status and body assertions

Use `assert_successful`, `assert_client_error`, and `assert_server_error` for status ranges, or a named assertion such as `assert_created`, `assert_not_found`, and `assert_unprocessable` for an exact status. `assert_no_content()` requires status 204 and a zero-byte body. For a different status, chain `assert_status(status).assert_content("")`. `assert_successful_precognition` also requires the success header. Use `assert_header_present("x-probe")` to check whether the response carries the header.

`assert_see(text)` and `assert_dont_see(text)` match the source text or its HTML-escaped form. `assert_see_html(markup)` and `assert_dont_see_html(markup)` match markup exactly. `assert_see_in_order(&[...])` starts each search after the previous match and takes the earliest match of either form. Use `assert_see_with_escape`, `assert_dont_see_with_escape`, or `assert_see_in_order_with_escape` to select an explicit escaping rule. `assert_see_html_in_order` decodes entities before matching. `assert_see_text`, `assert_dont_see_text`, and `assert_see_text_in_order` remove tags, decode HTML 4.01 entities, and normalize whitespace before matching.

Header assertions try the original name first and accept underscores as aliases for hyphens. Use `headers()` to inspect the original header names.

```rust
response.assert_successful().assert_header_missing("x-error");
response.assert_see_in_order(&["Ada", "Bob"]);
response.assert_see_html("<strong>Ada</strong>");
response.assert_see_text_in_order(&["Ada", "Bob"], false);
```

## JSON assertions

`assert_json(expected)` checks a typed recursive subset. `assert_exact_json(expected)` compares the entire document, ignoring object key order. `assert_similar_json(expected)` also ignores list order recursively. `assert_json_count(count)` counts the root array or object, and `assert_json_count_at("data", count)` counts a collection at a dot path. Use `assert_json_count_at_segments(2, &["data", "a.b"])` for a field name with a literal dot. For PHP comparison and path rules, use `assert_json_php`, `assert_exact_json_php`, `assert_similar_json_php`, or `assert_json_count_php`.

On failure, these comparisons identify the first difference by path, such as `data.2.email`. Array indices in `assert_similar_json` refer to the sorted lists.

Use `json_at_segments` to read a field whose name contains a dot. Pass the same path segments to `assert_json_path_at_segments` for strict comparison or `assert_json_path_at_segments_where` for a predicate. Use `assert_json_path_canonicalizing_at_segments` when the comparison should also ignore list order.

`assert_json_fragment(fragment)` searches for one JSON value that contains the entire fragment. Arrays match by position, and scalars match by type and value. `assert_json_missing(fragment)` checks that the fragment occurs nowhere. `assert_json_fragments` checks several fragments independently. For PHP-style key-by-key matching, use `assert_json_fragment_php`, `assert_json_missing_php`, or `assert_json_missing_exact`.

Read a complete JSON response with `response.json()`. It returns a `serde_json::Value`, including scalar roots such as `null` and `false`. An invalid body panics with the status and a response excerpt. Use `response.try_json::<Payload>()` for typed decoding or to handle decoding errors. Code that called `response.json::<Payload>()` can use `try_json` with the same type.

`assert_json_path(path, expected)` serializes the expected value and compares it with the value at a concrete dot path. `assert_json_paths` applies the same comparison to several paths. Use `assert_json_path_php` for the PHP path rules that treat missing values as null. Use `assert_json_path_canonicalizing` or `assert_json_paths_canonicalizing` to ignore list order. Batch path expectations use `serde_json::Map<String, Value>`. `assert_json_missing_path` and `assert_json_missing_paths` require concrete dot paths to be absent. An explicit `null` counts as present. Use `assert_json_missing_path_php` for wildcard paths. `assert_json_structure(["data", "meta"])` requires both object keys. For a nested shape such as `{"data":{"*":["id"]}}`, `*` applies the nested rule to every array item or object value. A `null` shape accepts any value at that location. `assert_exact_json_structure` also rejects extra object keys at levels without `*`, including objects reached through a wildcard. Use `assert_json_structure_with_data` and `assert_exact_json_structure_with_data` for the PHP rules, including key coercion and decoding nested JSON strings. `assert_json_is_array(key)` and `assert_json_is_object(key)` distinguish list and associative shapes after decoding; an empty object is treated as an empty list. Use `assert_json_is_array_at_segments` or `assert_json_is_object_at_segments` for a field name containing a dot.

Use `assert_json_with` for a typed closure that chains field assertions. Use `has_scope` to check a nested object or list, and `first` or `each` to check its items. Check every field in a root object or nested scope, or call `etc()` to allow additional fields in that scope.

Use `where_all` for several strict value checks, `where_type` or `where_all_type` for PHP type names such as `integer` and `double`, and `where_contains` for strict membership. A pipe separates alternative type names. Use `has` to mark a field checked when containment is its only assertion.

Pass a slice of type names per field to `where_all_type_any` when your alternatives are already in a list.

Use `where_contains_entry_matching` when the predicate needs both the value and the key. Array indices are passed as decimal strings.

Use `count_between` for an inclusive range, `has_all` or `has_any` for groups of fields, and `has_first` to check the first item with an optional total count.

Within a fluent assertion, use `dump(Some("field"))` to inspect a field or `dump(None)` to inspect the current scope. Use `dd()` to return a diagnostic error containing the current scope.

Use `TestResponse::dump_at_segments` to inspect a JSON value by explicit path segments. `dd_json_at_segments` returns a diagnostic error containing the selected value.

For a standalone JSON array or object fixture, start with `PhpAssertableJson::from_value(&value)`. Use `from_response(&response)` to borrow the decoded response outside a closure. Call `interacted()` to check that all fields in a manually constructed scope were examined.

Use `when` or `unless` to run assertions conditionally, and `when_else` or `unless_else` to supply an alternate branch. All callbacks use the current assertion scope.

Use `assert_json_path_where("meta.total", |total: u64| total > 0)` to deserialize a field before checking it. A missing path or deserialization error fails before the predicate runs. An explicit `null` can deserialize to `None` for an `Option<T>` predicate.

`json_at(Some("data.items"))` reads a path from the decoded response. Use `collect(None)` for the whole response or `collect(Some("data.items"))` for a path as a keyed collection. Both return an error for malformed JSON or a root of `null` or `false`. A missing or null path in a valid response produces an empty collection. Use `collect_at_segments(&["data", "a.b"])` when a field name contains a dot.

## Session and validation assertions

Use `assert_session_has_where` and `assert_session_has_input_where` for typed predicates on session values and flashed input. Missing keys and explicit null values both pass `Value::Null` to the predicate. Use `assert_session_missing_where` to check that a session value fails a predicate. Use `assert_session_has_all_where` to check several fields against their own predicates in order. Use `assert_session_has_all_with` with `SessionExpectation` to combine presence, equality, and predicates in one assertion. Use `assert_session_has_inputs_with` for the same mix on flashed input. A null equality expectation for flashed input checks for a non-null field.

`assert_session_has(key, expected)` and `assert_session_has_input(key, expected)` serialize the expected value and compare it as JSON. An expected `null` matches an explicitly stored `null`. `assert_session_missing(key)` accepts an absent key or a session value of `null`. `assert_session_missing_input(key)` requires the flashed input key to be absent. Use `assert_session_present(key)` to check for a non-null session value. PHP-style comparisons are available through the `*_php` methods and the existing batch assertions.

`assert_session_has_errors(&keys, format, error_bag)` accepts a field list or an object of exact messages. Use `None` for the default message format and `"default"` for the default bag. `assert_session_has_errors_in(error_bag, &keys, format)` selects the bag first. `assert_session_doesnt_have_errors` rejects selected errors; with an empty selection it requires no errors entry at all. `assert_session_has_no_errors` also checks that entry is absent.

For exact messages, numbers and numeric strings are distinct. `assert_session_has_errors` converts boolean expectations to the strings `"1"` and `""` before matching. `assert_session_doesnt_have_errors` uses the original value. For an exact message binding with a wildcard field, pass the complete ordered message list for one matching field.

`assert_valid(&["email"])` checks that the named field has no errors. `assert_valid(&[])` checks all fields. `assert_invalid(&["email"])` requires errors for each listed field, and `assert_invalid(&[])` requires at least one error. These assertions combine the default session error bag and the JSON `errors` object. Use `assert_valid_at`, `assert_invalid_at` or `assert_only_invalid` for an explicit error bag or JSON path. The explicit methods use JSON when the content type is exactly `application/json` and use the session otherwise.

`assert_json_validation_errors(&["email"])` checks standard JSON field errors. Use `assert_json_validation_errors_at(&errors, response_key)` for message expectations or another errors path, `assert_json_validation_error_for` for one field, `assert_only_json_validation_errors` for an exclusive field set, and `assert_json_missing_validation_errors` for absent errors. Assertions inspect the captured session snapshot; they do not consume flashed values. Dynamic PHP closures and serialized PHP objects are not accepted.

### Typed session values and validation messages {#native-session-assertions}

Use `session(key)` to read a value from the session snapshot, including flashed values. An explicit null is returned as a value, and a missing key returns `None`. `assert_session_present` requires a non-null value. `assert_session_where` deserializes a value into the type declared by the closure and fails on a missing key or type error.

```rust
let response = app.get("/login/check").await?;
response
    .assert_session_present("attempts")
    .assert_session_where("attempts", |attempts: u32| attempts > 0)
    .assert_invalid_in("login", &["email"]);
assert_eq!(response.session("attempts"), Some(&serde_json::json!(1)));
```

`assert_invalid_in` selects a named form in the session. An empty field list checks that the form has at least one error. `assert_invalid_messages` checks message substrings in JSON or the default form. A field in the JSON errors takes precedence over the same session field.

`assert_invalid_in` requires a session. These assertions read only the selected form, so a malformed unrelated form does not prevent field or message checks.

When an assertion fails, response diagnostics include validation errors from named session forms even if the response is not a redirect.

Response diagnostics show the HTTP status, the redirect destination when available, and up to 2,000 bytes of body text, truncated at a UTF-8 boundary. HTML excerpts start at `<body` when present. A handled server error omits the HTML excerpt. The limit does not apply to separately listed exceptions and validation errors.

Diagnostics stop at a repeated error or after 32 entries in an error chain and mark the chain as truncated.

### Rendered errors and reports {#native-response-errors}

Use `error` to inspect the error the HTTP kernel rendered. `assert_error` checks its type, and `assert_error_where` inspects an error of that type. These assertions follow the error source chain. Use `assert_reported` and `assert_not_reported` to check reports during the request. A request can report an error and still return successfully, and a configured reporting rule can suppress an error that was rendered.

Status registration can change an application error’s HTTP status. The response still retains the original type for `assert_error` and, when the error is reported, for `assert_reported`.

A failed response assertion shows the captured reports in order, together with any rendered error or validation messages.

```rust
let response = app.get("/api/checkout").await?;
response.assert_status(openrust::http::StatusCode::INTERNAL_SERVER_ERROR)
    .assert_error_where(|error: &PaymentFailed| error.0 == 17)
    .assert_reported::<PaymentFailed>();
```

### View values and fragments {#native-view-assertions}

Use `assert_view_present` to check values passed to this view, including explicit null. `assert_view_where` deserializes a value into the closure's input type. These assertions check the view's own bindings, including data supplied by creators and composers. Use `assert_fragment_is` when the response should contain a single named Blade fragment.

Use `view_data("item.name")` to borrow a JSON value from local view data. A missing path or a response without a view returns `None`. Use `view_snapshot(Some(key))` for a named native value or `view_snapshot(None)` for the entire native data snapshot. A missing view or snapshot key causes a test failure.

```rust
let response = app.get("/api/panel").await?;
response.assert_view_present("item.name")
    .assert_view_where("item.name", |name: String| name == "Ada")
    .assert_fragment_is("left");
assert_eq!(response.view_data("item.name"), Some(&serde_json::json!("Ada")));
```

### Scoped JSON assertions {#native-json-matches}

Use `assert_json_matches` to check a JSON response with dot paths and typed predicates. Import `openrust::testing::AssertableJson` to write a named assertion function. Each object or array scope checks its direct entries. Use `etc()` in a scope to allow additional entries there. For PHP-style matching, use `assert_json_with` with a mutable `PhpAssertableJson` callback.

`each("", …)` checks every entry in the current collection. `first("", …)` checks only its first entry. Assert on the remaining entries or call `etc()` in that collection’s scope.

```rust
use openrust::testing::{AssertableJson, MakesHttpRequests};

fn assert_users(json: &AssertableJson) -> &AssertableJson {
    json.has_count("data", 2)
        .first("data", |user| user.equals("name", "Ada").etc())
        .each("data", |user| user.satisfies("id", |id: u64| id > 0).etc())
        .scope("meta", |meta| meta.equals("total", 2).has("cursor"))
}

app.get("/api/users").await.assert_json_matches(assert_users);
```

### Comparing serialized values {#serialized-assertions}

Pass a Rust value implementing `Serialize` to `assert_json`, `assert_exact_json`, or `assert_similar_json`. A subset allows extra object keys and trailing list items. Exact matching preserves list order. Similar matching ignores list order recursively and preserves duplicate counts. All three preserve JSON types and accept scalar roots.

Use `assert_view_has(key, expected)` to compare the rendered view’s own data as JSON. The key must exist even when the expected value is `null`. Use `assert_view_missing(key)` to check that the view’s own data lacks the key. An explicit `null` counts as present.

```rust
use openrust::testing::TestResponse;
use serde_json::json;

fn check_responses(users: &TestResponse, numbers: &TestResponse, card: &TestResponse) {
    users.assert_json(json!({"data": [{"id": 1}]}));
    numbers.assert_exact_json([1, 2]).assert_similar_json([2, 1]);
    card.assert_view_has("user.name", "Ada")
        .assert_view_has("user.nil", Option::<String>::None);
}
```

### Session authentication and status codes {#native-auth-assertions}

Use `assert_authenticated`, `assert_guest`, and `assert_authenticated_as` on responses from routes with a session. The assertions read the session guard selected for the request or the configured default guard. `assert_authenticated_as(&user)` compares the JSON value of `openrust::auth::Authenticatable::auth_id()`. Use `assert_authenticated_as_legacy` for users exposed through `openrust::contracts::auth::Authenticatable`. `assert_status` accepts an integer or a `StatusCode`.

If neither guard can be resolved, the assertions read the Web session identity. A selected guard with no logged-in user never falls back to the Web identity.

```rust
let response = post(&mut app, "/login/001", None).await?;
response.assert_status(204).assert_authenticated_as(&user);
```

### Asserting a failed response stream {#native-body-failure}

Requests built with `MakesHttpRequests` preserve the bytes received before a stream failure. An assertion that fails on that response includes the stream error in its diagnostic. Call `assert_body_failed` to acknowledge an expected stream error. Dropping an unacknowledged response fails the test. Size and timeout limits return request errors. For direct `TestApp::get` and `TestApp::call` requests, enable `with_body_failure_capture(true)` to keep the partial response.

```rust
app.with_body_failure_capture(true);
let response = app.get("/broken").await?;
response.assert_ok().assert_body_failed();
assert_eq!(response.text(), "id,name\n");
```

### Redirecting to a registered handler {#native-handler-redirect-assertions}

Pass the registered function and route parameters to `assert_redirect_to_route`. For a signed URL, `assert_redirect_to_signed_route` checks the route, parameters, signature, and expiry against the application's clock. Relative `Location` values resolve against the URL of the request that produced the response. Use `assert_redirect_to_named_signed_route` to check a named route or an explicit relative signature. Use `assert_redirect_to_named_route` when the target is identified by name.

```rust
let response = app.get("/api/redirect/handler").await?;
response.assert_redirect_to_route(handler_target, "a b");

let signed = app.get("/api/redirect/handler-signed").await?;
signed.assert_redirect_to_signed_route(handler_target, "a b");
```

The handler assertion uses the same absolute signature check as the request. The URL must contain exactly one `signature` and at most one `expires`. The assertion distinguishes an invalid signature from an expired link.

### Inertia reloads {#inertia-reloads}

With the `inertia` feature enabled, `assert_inertia()` can send a full or partial reload through the same test application. Reloads retain the request’s headers and browser cookies. If `resources/js/pages` exists, `component` also checks the corresponding page file.

```rust
use openrust::{foundation::Application, testing::MakesHttpRequests};

pub async fn check_page(app: &Application) {
    let response = app.get("/pages").await;
    let page = response.assert_ok().assert_inertia();
    page.component("Pages/Index").equals("name", "Ada");

    page.reload_only(&["name"])
        .await
        .equals("name", "Ada");
}
```

Use `assert_head()` on either the first HTML response or a JSON response that includes the configured Head prop. A partial reload that omits the prop has no head to assert.

### HTML head assertions {#html-head-assertions}

Use `assert_head()` to check titles, metadata, links and JSON-LD in a rendered HTML response. See [Head assertions](../packages/head.md#available-entry-points) for a runnable example.

## Configuring body capture

Each `TestApp` starts with a 1 MiB body limit and a five-second capture timeout. Override these for large or slow responses with `with_response_capture`; settings apply to subsequent requests and stay local to that test application. A limit or timeout error drops the body stream and the application can serve later requests.

```rust
use std::time::Duration;
use openrust::testing::{ResponseCaptureOptions, TestApp};

let mut test = TestApp::create(|builder| builder)?;
test.with_response_capture(ResponseCaptureOptions {
    max_bytes: 8 * 1024 * 1024,
    timeout: Duration::from_secs(30),
});
```

These are capture limits for the in-process test tool. Use a running listener and an HTTP client for transport behavior and unbounded streaming.

## Redirect, stream, cookie and view assertions

`assert_location(uri)` normalizes both addresses through the application URL generator. `assert_redirect_contains(text)` matches a case-sensitive substring. Send the request with `.from("/form")` to set its `Referer`, then use `assert_redirect_back()` to check the destination. `assert_redirect_back_with_errors(&["email"])` also checks validation errors, and `assert_redirect_back_without_errors()` checks that the default error bag and JSON contain no validation errors. Chain `assert_session_has_errors` for a specific session error bag. `assert_redirect_to_named_route` and `assert_redirect_to_action` accept explicit route parameters. `assert_redirect_to_named_signed_route(name, parameters, absolute)` checks the actual signature and expiration; pass `None` to omit the named-route comparison.

For a relative page, `from` uses the application URL scheme and the request host at the time of the call. Set `Host` first to change the origin. An absolute referer is sent unchanged.

`assert_header(name, value)` compares the first value exactly. `assert_header_contains(name, text)` matches a case-sensitive substring, including empty text. Both require a readable ASCII header value. Header names are case-insensitive, and `x-probe` and `x_probe` name separate fields. `assert_header_missing(name)` checks for the absence of a readable value. `assert_header_present(name)` checks whether the field exists, including when its value is empty or unreadable.

`assert_streamed` and `assert_not_streamed` check the response type. `streamed_content` and `assert_streamed_content` also accept file responses. `assert_streamed_json_content` compares encoded bytes, including Unicode and slash escaping; it does not compare decoded JSON. Replacing response content clears the original stream or view metadata.

[Cookie assertions](#cookies-and-downloads) cover response removal, lifetime and header presence.

`assert_view_is`, `assert_view_has_php`, `assert_view_has_all`, `assert_view_missing_php` and `view_snapshot(Some(key))` inspect the original view data after creators and composers, including shared data. Use `assert_view_has_where` for a typed predicate on a view field, including a dotted path. The predicate receives `ViewValue::Null` for missing fields and explicit null values. Use `assert_view_missing_php` to check that the field is absent.

`assert_view_has_all(&bindings)` accepts field selectors and named expectations in the same batch. A selector can itself be a list or a map of bindings. Integer selectors use their decimal field names.
Use `assert_view_has_all_with` with `openrust::testing::ViewExpectation` to mix field presence, equality, and predicates in one batch. Assertions run in the order given.

`offset_get("user.name")` reads a literal top-level view or JSON key. `ResponseOffset` distinguishes a view value, a JSON value, and a byte. An explicit null is returned as a value, and a missing key returns `None`. `offset_exists` returns false for both. For a JSON string, numeric offsets return a byte and negative offsets count from the end.
Use `assert_view_missing_any` to check whether at least one listed field is absent. An empty list passes, and a field set to null counts as present.
Bind an Eloquent model with `ViewValue::from_model(&model)?`, then use `assert_view_has_model("record", &expected)` to compare its primary key, table, and connection. The template reads the model's serialized attributes from the read-only snapshot. An expected snapshot passed to `assert_view_has_php` uses the same identity comparison.
Bind an Eloquent collection with `ViewValue::from_model_collection(&records)?`. The template can iterate over the snapshot in collection order. `assert_view_has_model_collection("records", &expected)` checks the collection size and compares model identities at the same keys, regardless of insertion order. The same comparison applies when you pass an expected collection snapshot to `assert_view_has_php`.

`get_cookie(name, decrypt)` returns the first matching response cookie with its parsed attributes. Pass `true` for framework-encrypted cookies. A missing cookie returns `Ok(None)`, and invalid values return an error.

Use `TestResponse::from_base_response(response, options).await` to inspect a response created outside `TestApp`. It retains response metadata and enforces the same body size and time limits as the application fixture.
