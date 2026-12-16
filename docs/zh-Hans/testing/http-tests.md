# HTTP 测试

## 分发请求

使用 [TestApp](getting-started.md) 配置应用，并在测试进程中经 HTTP 内核分发请求。空 GET 用 `get`，需要指定方法、请求头和正文时，将 HTTP 请求传给 `call`。
测试应用默认使用 `testing` 环境和 `en` 语言。替换配置加载器时，请为应用设置测试所需的语言。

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

## 构建应用测试请求 {#native-request-builder}

导入 `MakesHttpRequests` 或测试 Prelude，可在应用实例上构建测试请求，等待后得到 `TestResponse`。常用方法有 `get`、`head`、`post`、`put`、`patch` 和 `delete`，其他方法通过 `request(method, uri)` 发送。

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

相对地址使用 `APP_URL`，自定义 Host 头可改变相对请求的主机。请求默认来自 `127.0.0.1`，并发送 `Sec-Fetch-Site: same-origin`。使用 `header`、`token`、`with_ip` 和 `from` 设置请求头、Bearer 令牌、对端地址或来源页。`json` 同时设置内容类型和 Accept 头。`form` 发送 URL 编码表单，`body` 发送原始字节。

直接等待请求时，分发失败会使测试失败。需要自行处理分发错误时使用 `send().await`。响应开始后发生正文流错误，可用 `assert_body_failed` 检查。

### 回传 Cookie 和跟随重定向 {#test-request-cookies-and-redirects}

使用 `cookie` 提供测试明文值。`with_cookies_from` 回传实际响应头中的 Cookie，包括加密值。已删除和过期的 Cookie 不会发出。手动指定的同名 Cookie 优先于响应回传值。

`follow_redirects` 最多跟随十次同源重定向。307 和 308 保留方法和正文，HEAD 保留，其他重定向使用 GET。沿途设置的有效 Cookie 会继续回传。跨源重定向直接返回供断言。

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

### 预设会话和模拟用户 {#test-request-session-and-user}

`with_session` 接收对象作为 Web 会话的初始数据，支持点路径。多次调用会合并数据，跟随重定向时只在首个请求应用预设。

`acting_as` 接受实现 `openrust::auth::Authenticatable` 的用户。匹配的 `Authenticated<U>` 处理器与 `Authenticate::via` 中间件会读取该身份。已配置的 `web` 会话守卫也可以读取与其注册类型匹配的测试用户。测试客户端跟随重定向时保留该身份，会话中不会写入登录记录。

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

### 上传测试附件 {#test-request-attachments}

使用 `attach` 发送 multipart 文件，其他字段用 `form`。`Attachment::from_data` 接收内存字节，`Attachment::from_path` 在发送时读取磁盘文件。相对路径以应用根目录为准。默认媒体类型按文件名推断，可用 `named` 或 `mime` 设置客户端元数据。

上传测试保留 `标题`、`附件[]` 等 UTF-8 字段名。字段名包含控制字符时，请求会在发送前被拒绝。

用 `fake` 验证文件大小规则，用 `fake_image` 生成指定尺寸的 PNG。处理器仍检测并验证实际文件内容。multipart 上传不能同时携带 JSON 或原始正文。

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

### 复用测试请求 {#clone-test-request}

克隆已配置的 `TestRequest`，可以为每次请求分别设置头部、Cookie、会话值或正文。每个请求有独立的配置，并使用同一个应用。调试输出只显示方法、正文长度等元数据，请求值不会出现在输出中。

```rust
use openrust::{Application, testing::MakesHttpRequests};

#[openrust::test]
async fn probes_the_same_application_twice(app: Application) {
    let request = app.get("/up");
    request.clone().header("x-test-probe", "first").await.assert_ok();
    request.header("x-test-probe", "second").await.assert_ok();
}
```

直接等待 `TestRequest` 时，分发失败会在 panic 消息中显示请求的构造位置，克隆的请求也会保留这个位置。需要在测试中处理错误时，使用 `send().await`。

## 检查响应

`TestResponse` 提供状态、响应头和正文。用 `assert_status`、`assert_header`、`assert_content` 或 `assert_exact_json` 断言。正文捕获限制为 1 MiB，超时为五秒。验证连接元数据等传输行为时，启动监听器并使用 HTTP 客户端。

### 读取响应值 {#native-response-inspection}

用 `header` 读取文本头、`assert_header_present` 检查头是否存在、`text` 读取正文。`assert_json_count_at(path, count)` 检查点路径定位的数组或对象的项数。空路径代表响应根。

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

`assert_redirect()` 检查状态为 `3xx` 且有可读取的 `Location` 头。使用 `assert_redirect_to("/account")` 可同时核对目标同源和路径。相对 `Location` 以原请求为基准。`201 Created` 响应可用 `assert_created()` 检查状态，并用 `assert_location(...)` 单独检查地址。用 `cookie(name)` 读取 Cookie 值，可解密时返回明文。`assert_cookie_present` 检查响应发出时设置了有效 Cookie，删除指令会使断言失败。

## 响应断言

`assert_json_path` 检查点路径，`assert_json_structure` 检查嵌套或通配结构，`assert_json_validation_errors` 检查 JSON `errors` 对象中的字段。`assert_redirect`、`assert_session_has`、`assert_download` 检查实际响应及会话状态。不提供 PHP Cookie 反序列化及 PHP 断言的全部可选参数。断言失败会通过 panic 显示不匹配的值或缺少的键。

### Cookie 和下载断言 {#cookies-and-downloads}

直接传入预期字符串。Cookie 断言检查响应设置了有效的 Cookie，能解密时使用解密后的值，否则使用明文。下载断言读取附件的实际文件名，优先使用 UTF-8 的 `filename*` 参数。

```rust
response.assert_cookie("preferences", "Ada Lovelace");
download.assert_download("报告 7; \"final\".csv");
```

`assert_download` 读取首个 `filename*` 参数。无法按 UTF-8 解码时，回退到首个 `filename`。断言失败时会区分缺少响应头、无法解析附件名和文件名不符。

用 `assert_encrypted_cookie(name, Some(text))` 要求 Cookie 解密成功并比较明文。用 `assert_download_php(Some(text))` 比较首个文件名参数。两种方法传入 `None` 时分别检查 Cookie 或附件响应头。

`assert_cookie_expired(name)` 检查响应到达时是否删除了 Cookie。`assert_cookie_not_expired(name)` 检查 Cookie 在当前测试时钟下是否仍可用。`assert_cookie_missing(name)` 检查响应是否缺少同名 Set-Cookie 响应头，删除指令也算作同名响应头。

判断断言和回传时，Max-Age 优先于 Expires。Max-Age 为零或负数时立即删除，为正数时从响应到达时计起。只有 Expires 的 Cookie 在测试时钟超过该时间后过期。恰好到期时 Cookie 仍有效，会话 Cookie 没有到期时间。

## 状态与正文断言

`assert_successful`、`assert_client_error`、`assert_server_error` 检查状态范围；`assert_created`、`assert_not_found`、`assert_unprocessable` 等具名断言检查准确状态。`assert_no_content()` 要求状态为 204 且正文为零字节。检查其他状态的空正文时，可链式调用 `assert_status(status).assert_content("")`。`assert_successful_precognition` 还要求成功响应头。使用 `assert_header_present("x-probe")` 检查响应是否携带该头字段。

`assert_see(text)` 和 `assert_dont_see(text)` 匹配原文或其 HTML 转义形式。`assert_see_html(markup)` 和 `assert_dont_see_html(markup)` 逐字匹配 HTML。`assert_see_in_order(&[...])` 在上次命中后继续搜索，每次选择原文与转义形式中最早出现的位置。使用 `assert_see_with_escape`、`assert_dont_see_with_escape` 或 `assert_see_in_order_with_escape` 可指定转义规则。`assert_see_html_in_order` 解码实体后匹配。`assert_see_text`、`assert_dont_see_text` 和 `assert_see_text_in_order` 移除标签、解码 HTML 4.01 实体并规范化空白后匹配。

响应头断言先查找原名称，也接受下划线与连字符互作别名。用 `headers()` 查看原始名称。

```rust
response.assert_successful().assert_header_missing("x-error");
response.assert_see_in_order(&["Ada", "Bob"]);
response.assert_see_html("<strong>Ada</strong>");
response.assert_see_text_in_order(&["Ada", "Bob"], false);
```

## JSON 断言

`assert_json(expected)` 按类型检查递归子集。`assert_exact_json(expected)` 比较完整文档，忽略对象键顺序。`assert_similar_json(expected)` 还会递归忽略列表顺序。`assert_json_count(count)` 检查根数组或对象的项数，`assert_json_count_at("data", count)` 检查点路径定位的集合。字段名本身含点号时，使用 `assert_json_count_at_segments(2, &["data", "a.b"])`。需要 PHP 比较或路径规则时，使用 `assert_json_php`、`assert_exact_json_php`、`assert_similar_json_php` 或 `assert_json_count_php`。

比较失败时，断言会指出首个差异的路径，例如 `data.2.email`。`assert_similar_json` 中的数组下标对应排序后的列表。

字段名含点号时，可通过 `json_at_segments` 读取。同样的路径段可传给 `assert_json_path_at_segments` 做严格比较，或传给 `assert_json_path_at_segments_where` 做谓词检查。 需要忽略列表顺序时，使用 `assert_json_path_canonicalizing_at_segments`。

`assert_json_fragment(fragment)` 搜索一个包含完整片段的 JSON 值。数组按位置匹配，标量按类型和值匹配。`assert_json_missing(fragment)` 检查片段在整份文档中缺失。`assert_json_fragments` 独立检查多个片段。需要按 PHP 规则逐键比较时，使用 `assert_json_fragment_php`、`assert_json_missing_php` 或 `assert_json_missing_exact`。

使用 `response.json()` 读取完整的 JSON 响应。它返回 `serde_json::Value`，包括 `null` 与 `false` 等根标量。正文无效时会 panic，并显示状态和响应摘录。需要读取类型化数据或处理解码错误时，使用 `response.try_json::<Payload>()`。原 `response.json::<Payload>()` 调用可以沿用原类型迁移到 `try_json`。

`assert_json_path(path, expected)` 序列化预期值，并按具体点路径比较 JSON 的类型和值。`assert_json_paths` 对多个路径执行相同的比较。需要把缺失值按 null 处理时，使用 `assert_json_path_php`。需要忽略列表顺序时使用 `assert_json_path_canonicalizing` 或 `assert_json_paths_canonicalizing`。批量路径预期使用 `serde_json::Map<String, Value>`。`assert_json_missing_path` 和 `assert_json_missing_paths` 检查具体点路径是否缺失。显式 `null` 算作存在。通配符路径使用 `assert_json_missing_path_php`。`assert_json_structure(["data", "meta"])` 要求两个对象键都存在。嵌套结构可写为 `{"data":{"*":["id"]}}`，其中 `*` 将嵌套规则应用到每个数组元素或对象值。结构规则为 `null` 时接受该处的任意值。`assert_exact_json_structure` 还拒绝未声明 `*` 的层级中的额外对象键，包括由通配符匹配到的子对象。PHP 的键类型转换和嵌套 JSON 字符串解码可使用 `assert_json_structure_with_data` 与 `assert_exact_json_structure_with_data`。`assert_json_is_array(key)`、`assert_json_is_object(key)` 区分解码后的列表与关联结构；空对象按空列表处理。 字段名含点号时，使用 `assert_json_is_array_at_segments` 或 `assert_json_is_object_at_segments`。

用 `assert_json_with` 在类型化闭包中链式检查字段。用 `has_scope` 进入嵌套对象或列表，再用 `first` 或 `each` 检查列表项。根对象和嵌套层需要检查所有字段，也可以调用 `etc()` 允许当前层有额外字段。

用 `where_all` 批量严格比较值，`where_type` 或 `where_all_type` 检查 `integer`、`double` 等 PHP 类型，`where_contains` 严格检查集合是否包含指定值。多个备选类型用竖线分隔。只用包含断言检查某个字段时，再用 `has` 标记该字段已检查。

备选类型已有列表时，用 `where_all_type_any` 为每个字段传入类型名切片。

包含断言的谓词需要同时读取值和键时，使用 `where_contains_entry_matching`。数组索引按十进制字符串传入。

用 `count_between` 检查包含两端的数量范围，用 `has_all` 或 `has_any` 检查一组字段，也可用 `has_first` 检查首项并指定可选的总数。

在闭包式断言中，用 `dump(Some("field"))` 查看指定字段，用 `dump(None)` 查看当前层。`dd()` 返回包含当前层 JSON 的诊断错误。

用 `TestResponse::dump_at_segments` 按显式路径段查看 JSON 值。`dd_json_at_segments` 返回包含该值的终止诊断。

用 `PhpAssertableJson::from_value(&value)` 检查独立的 JSON 数组或对象夹具。用 `from_response(&response)` 在闭包外借用已解码的响应。对手动构造的断言层，调用 `interacted()` 检查是否已覆盖所有字段。

用 `when` 或 `unless` 按条件执行断言，用 `when_else` 或 `unless_else` 提供另一个分支。闭包沿用当前断言层。

使用 `assert_json_path_where("meta.total", |total: u64| total > 0)` 先反序列化字段，再检查条件。路径缺失或类型无法反序列化时立即失败。显式 `null` 可在 `Option<T>` 条件中读取为 `None`。

`json_at(Some("data.items"))` 从解码后的响应读取指定路径。用 `collect(None)` 将整个响应转换为保留键的集合，或用 `collect(Some("data.items"))` 转换指定路径。JSON 格式无效或根值为 `null` 或 `false` 时，两种方法都会返回错误。有效响应中的缺失或空值路径转换为空集合。 字段名含点号时，使用 `collect_at_segments(&["data", "a.b"])`。

## 会话与验证断言

用 `assert_session_has_where` 和 `assert_session_has_input_where` 对会话与闪存输入传入类型化条件。缺失键和显式空值均向条件传入 `Value::Null`。 需要断言会话值不满足条件时，使用 `assert_session_missing_where`。 使用 `assert_session_has_all_where` 可依次用各自的条件检查多个会话字段。 使用 `assert_session_has_all_with` 和 `SessionExpectation` 可在一次断言中组合字段存在、值比较和自定义条件。 用 `assert_session_has_inputs_with` 组合检查闪存输入。闪存输入的空值比较会检查字段是否存在且值非空。

`assert_session_has(key, expected)` 和 `assert_session_has_input(key, expected)` 将预期值序列化为 JSON 后严格比较。预期 `null` 匹配显式存储的 `null`。`assert_session_missing(key)` 接受缺失的键或值为 `null` 的会话键。`assert_session_missing_input(key)` 要求闪存输入键缺失。用 `assert_session_present(key)` 检查非空会话值。PHP 风格的比较可通过 `*_php` 方法和现有的批量断言调用。

`assert_session_has_errors(&keys, format, error_bag)` 接受字段列表或精确消息对象。默认消息格式传 `None`，默认包传 `"default"`。`assert_session_has_errors_in(error_bag, &keys, format)` 先指定包。`assert_session_doesnt_have_errors` 拒绝指定错误；选择为空时要求整个 errors 项不存在。`assert_session_has_no_errors` 同样检查该项不存在。

精确比较消息时，数字和数字字符串是不同的值。`assert_session_has_errors` 会先将布尔预期值转为字符串 `"1"` 或 `""`。`assert_session_doesnt_have_errors` 使用原值。 为通配字段绑定精确消息时，传入某个匹配字段完整且有序的消息列表。

`assert_valid(&["email"])` 检查指定字段没有错误，`assert_valid(&[])` 检查所有字段。`assert_invalid(&["email"])` 要求列出的字段都有错误，`assert_invalid(&[])` 要求至少有一项错误。这些断言合并默认会话错误包与 JSON 的 `errors` 对象。需要指定错误包或 JSON 路径时，使用 `assert_valid_at`、`assert_invalid_at` 或 `assert_only_invalid`。这些显式方法在 Content-Type 恰为 `application/json` 时检查 JSON，否则检查会话。

`assert_json_validation_errors(&["email"])` 检查标准 JSON 错误字段。消息预期或其他错误路径使用 `assert_json_validation_errors_at(&errors, response_key)`；单字段使用 `assert_json_validation_error_for`；排他字段集合使用 `assert_only_json_validation_errors`；无错误检查使用 `assert_json_missing_validation_errors`。断言读取已捕获的会话快照，不消耗闪存值。不接受动态 PHP 闭包和 PHP 序列化对象。

### 类型化会话值和验证文案 {#native-session-assertions}

用 `session(key)` 读取会话快照中的值，包含闪存值。显式 null 保留为值，缺失键返回 `None`。`assert_session_present` 要求值非空。`assert_session_where` 按闭包参数类型读取会话值，缺失或类型错误都会导致断言失败。

```rust
let response = app.get("/login/check").await?;
response
    .assert_session_present("attempts")
    .assert_session_where("attempts", |attempts: u32| attempts > 0)
    .assert_invalid_in("login", &["email"]);
assert_eq!(response.session("attempts"), Some(&serde_json::json!(1)));
```

`assert_invalid_in` 检查会话中的具名表单。传入空字段列表时，要求表单至少有一项错误。`assert_invalid_messages` 在 JSON 或默认表单中检查消息片段。同名字段优先使用 JSON 中的错误。

`assert_invalid_in` 要求响应带有会话。这些断言仅读取选定的表单，其他表单格式异常不会影响字段或消息检查。

断言失败时，即使响应不是重定向，响应诊断也会列出会话中具名表单的验证错误。

响应诊断显示 HTTP 状态、可用的重定向目标和最多 2,000 字节的正文摘要。摘要按 UTF-8 字符边界截断，HTML 含有 `<body` 时从该处开始。已捕获异常的服务端错误不展示 HTML 摘要。单独列出的异常和验证错误不受此长度限制。

异常来源链出现重复错误或超过 32 项时，诊断会停止展开并标明已截断。

### 已渲染的异常和异常报告 {#native-response-errors}

用 `error` 读取内核渲染响应时处理的异常。`assert_error` 检查类型，`assert_error_where` 检查该类型异常的具体值。断言沿异常来源链查找。用 `assert_reported` 和 `assert_not_reported` 检查请求期间的异常报告。请求可以报告异常后继续成功返回，渲染的异常也可以按配置省略报告。

按错误类型配置状态码后，HTTP 响应仍保留原始类型供 `assert_error` 使用。错误实际被报告时，也可以用原始类型调用 `assert_reported`。

响应断言失败时，诊断按顺序列出捕获的报告，并显示已渲染的异常或验证消息。

```rust
let response = app.get("/api/checkout").await?;
response.assert_status(openrust::http::StatusCode::INTERNAL_SERVER_ERROR)
    .assert_error_where(|error: &PaymentFailed| error.0 == 17)
    .assert_reported::<PaymentFailed>();
```

### 视图值与片段 {#native-view-assertions}

用 `assert_view_present` 检查传给该视图的值，包括显式 null。`assert_view_where` 按闭包参数类型读取值。这两个断言检查视图自身的绑定，包含创建器和组合器设置的数据。需要确认响应仅输出一个具名 Blade 片段时，用 `assert_fragment_is`。

用 `view_data("item.name")` 借用视图自身绑定中的 JSON 值。路径缺失或响应未渲染视图时返回 `None`。用 `view_snapshot(Some(key))` 读取指定原生值，或用 `view_snapshot(None)` 读取整组原生数据。快照所需的视图或字段缺失会使测试失败。

```rust
let response = app.get("/api/panel").await?;
response.assert_view_present("item.name")
    .assert_view_where("item.name", |name: String| name == "Ada")
    .assert_fragment_is("left");
assert_eq!(response.view_data("item.name"), Some(&serde_json::json!("Ada")));
```

### 分层 JSON 断言 {#native-json-matches}

用 `assert_json_matches` 按点路径和类型谓词检查 JSON 响应。导入 `openrust::testing::AssertableJson` 可编写具名断言函数。每个对象或数组层都会核对直属项目，可在该层调用 `etc()` 允许额外项目。需要按 PHP 规则匹配时，使用 `assert_json_with` 和接收可变 `PhpAssertableJson` 的回调。

`each("", …)` 检查当前集合的所有项目，`first("", …)` 只检查首项。使用 `first` 后，还需检查其余项目或在当前集合范围内调用 `etc()`。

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

### 比较序列化值 {#serialized-assertions}

向 `assert_json`、`assert_exact_json` 或 `assert_similar_json` 传入实现 `Serialize` 的 Rust 值。子集允许额外对象键和末尾数组项，完整匹配保留数组顺序，相似匹配递归忽略数组顺序并保留重复项数量。三种断言都保留 JSON 类型，支持标量根值。

用 `assert_view_has(key, expected)` 按 JSON 比较渲染视图自身的绑定。即使预期值为 `null`，键也必须存在。用 `assert_view_missing(key)` 检查视图自身的绑定中是否缺少该键。显式 `null` 仍算作存在。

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

### 会话认证与状态码 {#native-auth-assertions}

对启用会话的路由响应使用 `assert_authenticated`、`assert_guest` 和 `assert_authenticated_as`。断言读取该请求选定的会话守卫，缺省时读取应用配置的默认守卫。`assert_authenticated_as(&user)` 比较 `openrust::auth::Authenticatable::auth_id()` 的 JSON 值。通过 `openrust::contracts::auth::Authenticatable` 获取的用户可用 `assert_authenticated_as_legacy`。`assert_status` 接受整数或 `StatusCode`。

若请求守卫和默认守卫都无法解析，认证断言会读取 Web 会话身份。已选定的守卫没有登录用户时，不会回退到 Web 身份。

```rust
let response = post(&mut app, "/login/001", None).await?;
response.assert_status(204).assert_authenticated_as(&user);
```

### 断言响应流失败 {#native-body-failure}

通过 `MakesHttpRequests` 构建的请求会保留响应流失败前收到的字节。对此响应的断言失败时，诊断会显示流错误。用 `assert_body_failed` 确认预期的流错误。释放未经确认的响应会使测试失败。超限和超时在请求调用中返回错误。直接调用 `TestApp::get` 或 `TestApp::call` 时，启用 `with_body_failure_capture(true)` 可保留部分响应。

```rust
app.with_body_failure_capture(true);
let response = app.get("/broken").await?;
response.assert_ok().assert_body_failed();
assert_eq!(response.text(), "id,name\n");
```

### 按处理器断言重定向 {#native-handler-redirect-assertions}

向 `assert_redirect_to_route` 传入已登记的函数和路由参数。签名链接用 `assert_redirect_to_signed_route` 核对处理器路由、参数、签名和应用时钟下的到期时间。相对 `Location` 以产生该响应的请求地址为基准。检查具名路由或显式相对签名时，使用 `assert_redirect_to_named_signed_route`。 目标由路由名指定时，使用 `assert_redirect_to_named_route`。

```rust
let response = app.get("/api/redirect/handler").await?;
response.assert_redirect_to_route(handler_target, "a b");

let signed = app.get("/api/redirect/handler-signed").await?;
signed.assert_redirect_to_signed_route(handler_target, "a b");
```

处理器签名断言与请求入口共用绝对签名校验。地址必须恰好包含一个 `signature`，最多包含一个 `expires`。断言会区分签名无效和链接已过期。

### Inertia 重载 {#inertia-reloads}

启用 `inertia` feature 后，`assert_inertia()` 可以通过同一个测试应用执行完整或局部重载。重载沿用初始请求的请求头和浏览器 Cookie。若存在 `resources/js/pages`，`component` 还会检查相应组件文件。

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

首屏 HTML 和包含头部属性的 JSON 响应都支持 `assert_head()`。局部重载须请求该属性，才能断言页面头部。

### HTML 头部断言 {#html-head-assertions}

使用 `assert_head()` 检查渲染后的 HTML 标题、元数据、链接和 JSON-LD。可运行示例见 [Head 断言](../packages/head.md#available-entry-points)。

## 配置正文捕获

每个 `TestApp` 默认使用 1 MiB 正文上限与五秒捕获超时。大响应或慢响应可通过 `with_response_capture` 覆盖，后续请求立即生效，且只影响当前测试应用。超限或超时会丢弃正文流，应用仍可处理后续请求。

```rust
use std::time::Duration;
use openrust::testing::{ResponseCaptureOptions, TestApp};

let mut test = TestApp::create(|builder| builder)?;
test.with_response_capture(ResponseCaptureOptions {
    max_bytes: 8 * 1024 * 1024,
    timeout: Duration::from_secs(30),
});
```

这些限制只属于进程内测试捕获工具。传输行为及无界流使用实际监听器和 HTTP 客户端测试。

## 重定向、流、Cookie 与视图断言

`assert_location(uri)` 通过应用 URL 生成器规范化双方地址。`assert_redirect_contains(text)` 匹配区分大小写的子串。发送请求时用 `.from("/form")` 设置 `Referer`，再用 `assert_redirect_back()` 检查目标。`assert_redirect_back_with_errors(&["email"])` 也检查指定字段的验证错误，`assert_redirect_back_without_errors()` 检查默认错误包和 JSON 均无验证错误。需要检查具名会话错误包时，可链式调用 `assert_session_has_errors`。 `assert_redirect_to_named_route`、`assert_redirect_to_action` 接受显式路由参数。`assert_redirect_to_named_signed_route(name, parameters, absolute)` 检查真实签名和过期时间；`name=None` 时不比较具名路由。

传入相对路径时，`from` 使用应用 URL 的协议和调用时的请求主机。要改变来源主机，请先设置 `Host`。绝对来源地址按原文发送。

`assert_header(name, value)` 精确比较第一个头字段值。`assert_header_contains(name, text)` 匹配区分大小写的子串，允许传入空字符串。两种断言都要求头值可以读作 ASCII 文本。头名称不区分大小写，`x-probe` 和 `x_probe` 是不同字段。`assert_header_missing(name)` 检查是否缺少可读值。`assert_header_present(name)` 检查字段是否存在，含空值和不可读值。

`assert_streamed`、`assert_not_streamed` 检查响应类型。`streamed_content`、`assert_streamed_content` 同时支持文件响应。`assert_streamed_json_content` 比较编码字节，包括 Unicode 与斜线转义，不比较解码后的 JSON。替换响应正文会清除原流或视图元数据。

[Cookie 断言](#cookies-and-downloads)覆盖响应删除指令、有效期和响应头是否存在。

`assert_view_is`、`assert_view_has_php`、`assert_view_has_all`、`assert_view_missing_php`、`view_snapshot(Some(key))` 读取 creator 和 composer 执行后的原始视图数据，包括共享数据。使用 `assert_view_has_where` 对视图字段传入类型化条件，支持点号路径。缺失字段和显式空值都向条件传入 `ViewValue::Null`。用 `assert_view_missing_php` 检查字段缺失。

`offset_get("user.name")` 按字面键读取视图或 JSON 的顶层值。`ResponseOffset` 区分视图值、JSON 值和字节。显式空值仍作为值返回，缺失键返回 `None`，两种情况的 `offset_exists` 均返回 false。对 JSON 字符串使用数字下标时返回一个字节，负下标从末尾计数。

`assert_view_has_all(&bindings)` 支持在同一批中混用字段选择器和具名预期值。选择器本身也可以是列表或绑定对象。整数选择器按十进制字段名查找。
使用 `assert_view_has_all_with` 和 `openrust::testing::ViewExpectation` 在同一批中检查字段存在、值相等和谓词条件。断言按传入顺序执行。
使用 `assert_view_missing_any` 检查列表中是否至少缺少一个字段。空列表通过，显式空值视为字段存在。
用 `ViewValue::from_model(&model)?` 绑定 Eloquent 模型，再用 `assert_view_has_model("record", &expected)` 比较主键、表名和连接。模板从只读快照读取模型的序列化属性。把模型快照作为预期值传入 `assert_view_has_php` 时，也使用同样的身份比较。
用 `ViewValue::from_model_collection(&records)?` 绑定 Eloquent 集合，模板可按原集合顺序遍历快照。`assert_view_has_model_collection("records", &expected)` 核对集合大小，并按相同的集合键比较模型身份。将集合快照作为预期值传入 `assert_view_has_php` 时也按集合键比较。

`get_cookie(name, decrypt)` 返回第一个同名响应 Cookie 及解析后的属性。读取框架加密的 Cookie 时传入 `true`。Cookie 缺失时返回 `Ok(None)`，值无效时返回错误。

使用 `TestResponse::from_base_response(response, options).await` 检查在 `TestApp` 之外构造的响应。它保留响应元数据，并与应用夹具共用正文大小和时间限制。
