# HTTP 请求

## 请求头 {#request-headers}

用 `request.header("X-Trace")` 或传入 `HeaderName` 读取首个可见 ASCII 值。缺少请求头、名称无效或首个值含非 ASCII 字符时返回 `None`。用 `has_header` 检查是否存在，用 `headers()` 读取完整映射。`bearer_token()` 在不区分大小写的 Bearer 方案后提取非空令牌。需要按 UTF-8 读取并由内核将无效名称或无效 UTF-8 渲染为 HTTP 400 时，可用 `try_header` 或 `try_bearer_token`。

用 `headers_mut()` 修改后续处理所用的请求头。它会刷新媒体偏好、语言和原始 Cookie 的缓存。应用继续使用已解析的代理状态和已解密的 Cookie。

```rust
use axum::http::HeaderValue;
use openrust::http::{HttpError, Json, Request};
use serde_json::{Value, json};

async fn request_info(mut request: Request) -> Result<Json<Value>, HttpError> {
    request.headers_mut().insert("x-source", HeaderValue::from_static("guide"));
    Ok(Json(json!({
        "source": request.header("x-source"),
        "origin": request.origin(),

`host()` 返回生效的主机名，保留原始拼写并去掉端口。IPv6 字面地址保留方括号。没有有效主机信息时返回 `localhost`。需要小写且去掉末尾点号的应用主机名时使用 `get_host()?`，需要包含非默认端口时使用 `http_host()?`。
        "prefetch": request.prefetch(),
    })))
}
```

### 浏览器语言偏好 {#language-preferences}

`request.get_languages()` 按权重从高到低返回有效的 `Accept-Language` 范围，同权保留输入顺序。标签使用 BCP 47，例如 `en-US`、`zh-Hant`；`*` 保留为通配符。多个同名请求头合并处理，重复标签保留最高有效权重。无效标签、非法或重复的权重参数、`q=0` 条目会被忽略；权重必须在 0 到 1 之间，最多三位小数。没有有效范围时返回空列表。

```rust,ignore
let languages = request.get_languages();
let preferred = request.get_preferred_language(Some(&["en", "fr-FR"]))?;
```

`get_preferred_language` 按请求偏好依次匹配有序候选：先完整标签，再语言／文字体系／地区组合及基础语言。通配符或没有匹配时选择首个候选。传入 `None` 或空候选时，返回请求的首选范围，没有则为 `None`。候选使用其他语言接口相同的 BCP 47 校验；任意候选无效都会返回翻译错误，即使前面的候选已匹配。返回值是 `Result` 包装的独立 `Option<String>`。 这是偏好选择助手，不会自动返回 406；忽略的 `q=0` 条目不形成永久排除清单，无匹配时仍使用有序候选的首项。

这两个方法始终读取标准 `Accept-Language`，不受 `app.locale_header` 影响，不改变应用语言，也不依中文地区推断文字体系。业务、翻译和页面需要当前实际语言时使用 `App::current_locale()?`。全局 `SetLocale` 另按配置来源选择语言，更换其请求头不会改变 Request 标准方法；可通过 `middleware.set_locale(...)` 覆盖候选或关闭识别，见[应用语言协商](../digging-deeper/localization.md#locale-header)。标准解析结果按请求缓存，通过 `headers_mut()` 或 `parts_mut()` 修改请求头时失效；自定义协商头复用解析器，但不使用该标准头缓存。

## 请求路径、主机和 URL {#request-path-host-and-method}

请求和可信代理提供的主机名只接受 ASCII 字母、数字、点、下划线和连字符，IPv6 地址须用方括号包裹。显式端口须为一至五位十进制数字，且不能超出 `u16` 范围。可信代理的 `X-Forwarded-Port` 还须非零。

`path()` 返回保留斜杠与路由挂载前缀的原始编码路径。用 `trimmed_path()` 读取去掉两端斜杠的应用路径，或用 `decoded_path()` 进一步进行百分号解码。`segments()` 和从 1 开始的 `segment(index)` 读取解码后的应用路径段。`is(pattern)` 匹配解码后的应用路径，`resembles(pattern)` 匹配原始编码路径并忽略两端斜杠。`route_is(&["reports.*"])` 匹配当前路由名称，`is_method("GET")` 检查生效的 HTTP 方法。

`origin()` 返回生效的协议和主机，并保留显式端口。`url()` 加上原始编码路径，`full_url()` 还保留原始查询串的顺序和编码，均返回 `String`。需要包含可信代理基础路径及规范化查询的应用 URL 时，使用 `normalized_url()?` 和 `normalized_full_url()?`。请求门面、Blade 请求助手及 `full_url_is(patterns)?` 使用这种应用 URL。签名验证使用原始请求目标。

`resembles` 的模式可以写成可读路径。`resembles("café/*")` 匹配 `/caf%C3%A9/menu`，模式中已有的百分号编码会原样保留。

### 构建查询 URL {#building-query-urls}

传入有序键值对可添加或替换查询参数，传入原始参数名称列表可移除参数。两种调用均返回 `String`。

```rust
use openrust::http::{Json, Request};
use serde_json::{Value, json};

async fn query_links(request: Request) -> Json<Value> {
    let sorted = request.full_url_with_query([("sort", "name"), ("dir", "asc")]);
    let second_page = request.full_url_with_query([("page", 2)]);
    let first_page = request.full_url_without_query(["page", "filters"]);

    Json(json!({"sorted": sorted, "second_page": second_page, "first_page": first_page}))
}
```

匹配范围是名称相同的参数及其方括号子项。其余参数保留原有顺序和重复项。例如移除 `filters` 会移除 `filters[role]`，并保留 `filters.role`。这些调用保留生效的来源地址、可信代理基础路径和末尾斜杠。已有 JSON 对象和借用切片写法继续使用规范化的查询参数，移除时支持点路径。

## 获取输入

### 获取全部输入 {#retrieving-all-input-data}

用 `request.all().await?` 一起读取普通输入和上传文件。`RequestValue` 表示 JSON 标量、带整数或字符串键的有序集合，以及类型化的 `UploadedFile`。

输入树中的 JSON 数字使用 `RequestValue::Number`。例如，`input.get("items.0.amount").and_then(RequestValue::as_number)` 返回 `InputNumber`，通过 `as_str()` 可读取原有精度、尾零和指数写法。查询参数和表单文本保留字符串类型。对 `RequestValue` 做穷尽匹配时，需要处理 `Number` 分支。

普通输入与上传文件同名时，优先使用普通输入，显式 null 同样优先。嵌套集合保留两边各自独有的字段。上传文件仍可从文件集合读取。

用 `request.all_only(&["items.1.photo", "name"]).await?` 按路径选取字段，缺失字段保留为 null。用 `request.keys().await?` 依次列出普通输入键和文件键。两边都提供的键会出现两次。

### 获取单个输入值 {#retrieving-an-input-value}

字段名可以直接传入，已有 `Some(key)` 和 `None` 调用仍可使用。默认值分别用 `request.input_or("name", "访客").await?`、`request.query_or("page", "1")?` 和 `request.post_or("name", "访客").await?`。`input_or` 保留显式 null；`query_or`、`post_or` 在缺失或 null 时使用默认值。空字符串、零和 false 均保留。解析错误仍向上传播。读取查询参数优先用 `query`，不另加含义重叠的 `get` 别名。

```rust
let name = request.string_or("name", "访客").await?;
let page = request.integer_or("page", 1).await?;
let remember = request.boolean("remember").await?;
let keyword = request.query_or("keyword", "")?;
let title = request.post_or("title", "").await?;
```

用 `request.query("key")` 读取精确的顶层查询键。用 `request.input("team.name").await` 读取嵌套输入，传入 `None` 可读取整组输入。JSON 和表单的顶层字段优先于查询参数。只读取 JSON 正文时使用 `request.json`。

用 `request.post(None).await?` 读取正文参数集合，或用 `request.post("name").await?` 读取精确的顶层键。JSON 请求会读取解码后的正文。查询参数和 multipart 上传对象各自通过独立集合读取。显式 null 在完整集合中保留，按名称读取该值时返回 `None`。

用 `request.fluent(Some("user")).await?` 将一组普通输入包装为独立的 `Fluent` 属性集合。传入 `None` 可包装全部普通输入，字段缺失或为 null 时可用 `fluent_or("user", default)` 提供默认属性集合。标量无法构造属性集合，返回 HTTP 400。用 `fluent_only(&["user.name", "document"]).await?` 获取保留上传对象的独立类型化快照。用 `get` 读取路径，用 `value` 读取精确的顶层键。

用 `scope("user")` 获取独立的子属性集合。标量与文件用索引 `0` 包装。用 `set("user.name", RequestValue::Value(serde_json::json!("Ada")))?` 修改类型化属性集合。通配路径更新已有成员，原请求的输入不受影响。

OpenRust 成功读取普通正文后会保留原始字节。普通正文默认上限为 2 MiB，框架 multipart 解析器处理上传时默认为 16 MiB。直接读取 multipart 的原始字节仍受普通正文上限约束。框架将上传文件流式写入临时存储，字段名、文本值和文件元数据计入普通正文额度。每个表单部分的头部最多 16 KiB。上传的原始字节超出普通额度时，仍可通过文件与表单接口读取解析结果。输入无效返回 400，超量返回 413。

请求缓冲区在收到数据块时复制字节。multipart 预读仅复制检查范围内的数据，正式解析时按原顺序重放正文。

### 请求边界 {#request-boundaries}

路径经百分号解码后若不是有效 UTF-8，路由器在执行路由中间件及处理器前返回 HTTP 404。需要返回 HTTP 400 时，可在全局中间件栈前置 `openrust::http::middleware::ValidatePathEncoding`。声明的 `Content-Length` 超过配置上限时，框架在读取正文前返回 HTTP 413。显式设置 `APP_REQUEST_BODY_LIMIT` 后，该字节数同时覆盖两项应用默认值。可用 `LimitBody` 或 `LimitUploads` 分别覆写。流式路由沿用显式指定的流上限。随项目提供的 Nginx 配置默认为 16 MiB，提高经代理的请求上限时需同步调整 `client_max_body_size`。

HTTP 中间件或传输包装器报告正文超限时，框架返回 HTTP 413。请求正文读取超时返回 HTTP 408，其他正文读取失败返回 HTTP 400。

`APP_REQUEST_FIELD_LIMIT` 默认 1024，分别限制查询字符串、URL 编码表单和 multipart 表单中的字段数。multipart 文件部分计入字段数。设置 `APP_REQUEST_MULTIPART_TEXT_LIMIT` 可为每个 multipart 文本部分另加字节上限。超限时返回 HTTP 413。对应的应用配置键为 `app.request_field_limit` 和 `app.request_multipart_text_limit`。

### 请求诊断 {#request-diagnostics}

`format!("{request:?}")` 显示方法、路径、请求头和已取得的输入。它遮蔽 `Cookie`、`Authorization` 和 `Proxy-Authorization`，以及标准密码键与验证识别的密码字段。查询参数只显示在输入快照中。格式化使用已有的正文缓存，不读取尚未消费的正文。`RequestHandled::payload` 的诊断快照也会遮蔽密码。应用显式调用 `request.input(...)` 仍能读取提交值。

### 类型化查询参数 {#query-string-input}

可从 `openrust::http::Query` 或 Prelude 导入类型化查询抽取器。

用 `#[openrust::query]` 声明查询类型，在处理器中接收 `Query<T>`。它只读取 URL 查询字符串。同一个处理器仍可接收路由参数和类型化正文。

```rust
use openrust::prelude::*;

#[openrust::query]
#[serde(deny_unknown_fields)]
struct Search {
    #[validate(min_length(2))]
    q: String,
    store: u32,

    #[default = 1]
    #[serde(alias = "p")]
    page: u32,
}

async fn index(Query(search): Query<Search>) -> String {
    format!("{}: store {}, page {}", search.q, search.store, search.page)
}
```

必填参数缺失、为空白或无效时返回 400。`Option<T>`、`#[default]`、`#[default = 表达式]` 或 `#[serde(default)]` 提供回退。空白或无效值使用回退，其他有效值继续保留。已有请求实例时，使用 `request.query_as::<T>().await?`。

请求 `?q=x&store=invalid&page=unknown` 时，400 响应同时包含 `q` 的长度错误和 `store` 的解码错误。无效的 `page` 使用默认值。

类型化查询的请求诊断会遮蔽使用 `Password` 类型或密码验证规则的字段及其确认字段。框架将旧输入暂存到会话时也会移除这些字段。

在独立的 Axum 路由器里，`Query<T>` 会把当前请求部件交给验证规则。处理器可以在它之后继续抽取正文。

Rust 字段名以下划线开头时，也可用 `#[default = 表达式]` 设置查询默认值，并通过 Serde 指定查询参数名。

使用 `#[serde(deny_unknown_fields)]` 后，`?q=rust&store=2&extra=` 会返回 400，并指出未知参数 `extra`。已声明参数的空值仍使用对应的默认值。

有默认值的查询参数同时使用主名称和别名提交时，该字段使用默认值。例如 `page=2&p=3` 会使用第 1 页。

### 类型化 JSON 正文 {#typed-json-bodies}

用 `Json<T>` 作为处理器的最后一个参数，解析 JSON 正文。返回 `Json(value)` 即可发送 JSON 响应。路由参数和注入的服务可以放在正文参数前面。

```rust
use openrust::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
struct Post {
    title: String,
    published: bool,
}

async fn store(Json(post): Json<Post>) -> Json<Post> {
    Json(post)
}
```

`Json<T>` 接受 `application/json` 和以 `+json` 结尾的媒体类型。JSON 正文缺失或语法无效返回 400，大小超限返回 413，媒体类型不支持返回 415。正文与 `T` 不匹配时返回 422，并按字段路径报告可定位的解码错误。例如提交 `{"title":false}` 时，会报告 `title` 类型错误以及缺少 `published` 字段。

处理器按值接收 `Request` 时，可用 `request.json::<T>()?` 将已缓冲的原始正文解码为对象、数组或标量。HTTP 输入规范化作用于根对象。借用请求的中间件可以先调用 `load_input().await?`，也可以用 `json_as::<T>().await?` 在一次调用中读取并解码。按点路径查找字段时，使用 `json_field(Some("items.0.sku")).await?`。

同步方法接收 `FromInput` 类型，包括内置标量、输入类型的集合，以及通过 `#[openrust::input]` 或 `#[derive(Deserialize, Validate)]` 声明的 DTO。解码时会执行 DTO 声明的字段转换。请求诊断会遮蔽已声明的密码及其确认字段，其他字段解码失败时同样适用。仅实现 Serde `Deserialize` 的 DTO 可使用 `json_as::<T>().await?`。

类型化 `Password` 最多接受 72 个 UTF-8 字节。超出上限时返回 422，按提交的字段路径报告错误，并可同时报告其他字段的解码错误。根对象包含嵌套容器的确认字段时，诊断会遮蔽确认值中对应的密码。如果确认值的结构无法定位密码，则遮蔽整个确认值。 自定义 Serde 字段解码器读取 `Password` 时，请求会用实际提交的 JSON 键报告错误和脱敏，即使 DTO 最终把结果存为其他类型。

#### JSON 十进制数字 {#decimal-json-numbers}

`Decimal` 字段保留提交的数字原文，包括小数尾零和超出有限浮点范围的指数。`request.json_as::<T>()` 也支持这种解码。`f64` 字段仍要求有限数值。

```rust
use openrust::{http::Json, numeric::Decimal};
use serde::Deserialize;

#[derive(Deserialize)]
struct Price {
    amount: Decimal,
}

async fn quote(Json(price): Json<Price>) -> Json<Decimal> {
    Json(price.amount)
}
```

### 类型化输入

用 `request.integer("page").await?`、`request.float("price").await?`、`request.boolean("remember").await?` 或 `request.string("name").await?` 读取。缺失时分别使用 `0`、`0.0`、`false` 和空字符串。自定义默认值用 `integer_or("page", 1)`、`float_or("price", 1.25)`、`boolean_or("remember", true)` 或 `string_or("name", "访客")`，再加 `.await?`。显式 null 不会被普通默认值替换，而是按原有规则转换。

严格转换用 `integer_strict("value", 42)`、`float_strict("value", 1.25)`、`boolean_strict("value", true)` 或 `string_strict("label", "fallback")`。缺失或类型无效时采用默认值；严格模式不是表单验证，不会因此返回 422。点号路径和输入优先级保持不变。`str`、`str_or`、`str_strict` 分别是对应字符串方法的同义入口。

缺失值使用默认值。启用严格模式后，无效值也使用默认值。例如，`"01"` 无法作为严格整数读取，但可以作为浮点数读取。关闭严格模式后，数值按 PHP 强制转换，可读取字符串开头的数字部分。布尔读取忽略大小写，识别 `1`、`true`、`on`、`yes` 为真，`0`、`false`、`off`、`no` 为假。宽松模式下未识别的布尔输入返回 false。正文格式错误仍会返回输入错误。

用 `request.string_strict("label", "fallback").await?.trim()` 获取可链式操作的字符串，`request.str` 是同义入口。严格模式接受文本和数字。`request.array(Some("items")).await?` 保留列表和关联对象，将标量包成单项列表，缺失值或 null 返回空列表。`request.collect` 返回保留原键的集合。传入 `None` 可读取整组输入。

实现 `BackedEnum`，并以 `String` 或 `i64` 为 backing 类型。用 `request.r#enum::<Stage>("stage", None).await?` 读取单项，用 `request.enums::<Stage>("list").await?` 读取集合。集合保留原键和重复项，跳过未知 case。单项遇到未知 case 时采用给定默认值。无法转换的 backing 类型返回 HTTP 400。

用 `request.date("when", None, None).await?` 按应用时区解析日期。用 `request.date("formatted", Some("!d/m/Y H:i:s.u"), Some("Asia/Tokyo")).await?` 指定 PHP 格式和时区。缺失值、null 和空白返回 `None`，无效日期返回 HTTP 400。解析结果保留实际时区和微秒。

测试中，`TestApp::travel_to` 和冻结时间方法为相对日期及格式中省略的字段提供参考时刻。例如，`tomorrow` 从所用时区的冻结日期计算。格式以 `!` 开头时，省略的字段会重置。详见[控制测试时间](../testing/mocking.md#interacting-with-time)。

用 `request.interval("duration", None).await?` 读取 ISO 8601 区间或 `2 hours 30 minutes` 等表达式。字段以指定单位提供值时，使用 `request.interval("seconds", Some("second")).await?`。结果保留日历分量和微秒，显式传入的 90 秒仍在秒分量中。缺失或空白输入返回 `None`，无效区间或单位返回 HTTP 400。

### 通过动态属性读取输入 {#retrieving-input-via-dynamic-properties}

用 `request.field("name").await?` 执行框架动态请求属性的查找顺序。先读取合并后的输入和文件，显式 null 也算命中。字段缺失时检查当前匹配路由的同名绑定模型或原始参数。匹配 `RequestField::RouteModel(model)` 后用 `model.downcast::<T>()` 读取绑定模型。普通字段、上传文件和原始路由参数使用 `RequestField::Value`。

### 获取部分输入 {#retrieving-a-portion-of-the-input-data}

用 `request.only(&["user.name", "document"]).await?` 从普通输入和上传文件中选取字段。缺失路径会被省略，显式 null 和类型化文件会保留。`request.except(&["document"]).await?` 移除字段并保留剩余数字键。用 `array_only` 或 `collect_only` 将选中字段读为类型化数组或集合。

## Request 门面 {#request-facade}

无请求参数的路由回调可直接使用 `openrust::support::facades::Request`。门面借用当前的原始请求，读取和修改同一份输入、上传、用户与 Session，不会提前消费或复制请求体。

```rust
use openrust::{http::HttpError, support::facades::{Request, Route}};
use serde_json::json;

Route::post("/profile", || async {
    let name = Request::input("name").await?;
    Request::merge(json!({"verified": true})).await?;
    Ok::<_, HttpError>(json!({"name": name}))
})?;
```

控制器动作不需要请求参数时，用 `ControllerDispatcher::without_request(Controller::show)` 注册；其返回类型仍是 `HttpFuture<'_, Result<T, HttpError>>`。动作及其调用的服务可直接使用门面。显式接收 `&mut http::Request` 的处理器已独占借用请求，可以直接使用实例；需要调用使用门面的服务时，先用 `request.with_container(async { /* 调用服务 */ }).await` 借出请求，结束或取消后自动恢复。不要在同一次 `RequestHandle::with_mut`／`with_async` 访问中再借用门面，使用回调收到的请求。

| 功能 | 入口示例 |
| --- | --- |
| 元数据与 URL | `method`、`uri`、`path`、`header`、`full_url`、`get_port` |
| 输入与上传 | `input`、`all`、`only`、`file`、`all_files`、`merge`、`replace` |
| 类型化输入 | `integer`、`string`、`r#enum`、`date`、`interval`、`clamp` |
| 内容协商 | `accepts`、`prefers`、`get_format`、`get_preferred_format` |
| 会话与闪存 | `session`、`old`、`flash`、`flash_only`、`flush` |
| 用户与路由 | `user`、`route`、`route_parameter`、`get_user_resolver`、`set_user_resolver`、`set_route_resolver` |
| 验证与签名 | `validate`、`validate_with_bag`、`has_valid_signature` |
| 扩展 | `r#macro`、`mixin`、`has_macro`、`flush_macros`、`call` |

`session(|store| ...)`／`get_session(|store| ...)` 在一次安全借用内访问 Store；不要把引用带出回调。`route()` 返回可拥有的 `ResolvedRoute`，包含名称、元数据、参数和模型绑定；按名称读取参数或模型用 `route_parameter(name)`。`UserResolver` 和 `RouteResolver` 是显式类型的请求级回调。用户解析器接收可变请求及可选 Guard，返回异步 `HttpFuture<AuthResult<...>>`，可等待业务查询。`set_json` 只接受对象或数组，校验失败时保留原输入。`when_has`、`when_filled`、`when_missing`、`when_enum` 在分支未选中时返回 `None`，并在执行业务回调前释放内部请求借用。

在 HTTP 请求中，`get_user_resolver()` 返回请求自定义解析器或当前应用的用户解析器。使用内置解析器时，传入 `None` 可使用该请求选定的守卫。

`instance()` 和通用 `Facade::get_facade_root()` 返回 `RequestHandle`。用 `with`、`with_mut`、`with_async` 在受保护的借用内访问实例；句柄可在同一 HTTP 请求的多次借用之间复用，包括构造注入，但仅在请求被借出时可访问；HTTP 请求结束后失效。容器的 `request` 名称和 `RequestHandle` 类型也解析到当前句柄，不缓存跨请求状态。`Facade::swap(Arc::new(RequestHandle::from_request(request)))` 替换当前借用的请求，适用于显式重建和测试，不修改其他请求的容器绑定。

`get_payload()` 读取原始表单或 JSON 载荷，不混入 URL 查询参数；`get_content()` 返回有大小限制的原始字节。`uri()` 返回完整地址的 `support::Uri`，传输层的原始 URI 仍通过请求实例的 `uri()` 读取。请求语言设置使用 BCP 47，独立于 `App::set_locale` 的应用翻译语言；格式扩展也按请求隔离。`dump` 输出选定数据；`dd` 通过 HTTP 异常终止当前响应，不退出服务进程。

### 原生服务的配置与构造边界 {#request-facade-native-boundaries}

PHP 进程全局设置不复制成多请求共享的可变静态状态。对应的显式入口如下：

| 原机制 | OpenRust 入口 |
| --- | --- |
| 全局变量捕获、全局工厂、回写全局变量 | 服务器显式提供 `http::Request<Body>`，交给 `Request::capture`／`create`／`create_from_base`；自定义工厂使用普通函数或闭包，不读取或修改 PHP 全局变量 |
| 从框架请求构造 | `create_from` 转移 `http::Request` 的所有权，保留输入缓存、上传和 Session |
| 复制／重新初始化 | `duplicate().await` 导出独立 `http::Request<Bytes>` 传输快照；`initialize(native_request)` 替换当前借用的请求。快照保留原始请求体，不复制后续输入覆盖、会话、路由模型或中间件状态；需要原框架请求的状态时使用句柄，不把快照当作完整框架请求克隆 |
| 可信代理和主机的进程级设置及读取 | 在 `bootstrap/app.rs` 的 `with_middleware` 中持有并配置 `trust_proxies`／`trust_hosts`，或使用已有 `trustedproxy` 配置；不添加全局 Request 静态开关 |
| 方法覆写开关和允许列表 | 在装配闭包外用 `MethodOverride::new(parameter, allowed)` 构造并检查策略，再调用 `middleware.method_override(policy)`；`None` 允许现有安全规则下的目标方法，空列表关闭所有覆写。`parameter=false` 只关闭 `_method` 参数，允许列表仍约束覆写请求头；GET、HEAD、CONNECT、TRACE 不可加入允许列表 |

`get_http_method_parameter_override()` 和 `get_allowed_http_method_override()` 可读取当前应用的有效覆写策略。策略在每次请求路由匹配前应用，不会串到其他应用。没有 CGI 脚本入口的原生服务器中，`get_script_name()` 返回空字符串，基础路径来自可信代理前缀。`server(key)` 返回显式传输元数据，`REMOTE_ADDR` 保留原始连接地址；客户端地址用 `ip()`。

全局默认策略允许 PUT、PATCH 和 DELETE。可使用 `MethodOverride::new` 显式设置应用所需的目标方法。

在 multipart 表单中，把隐藏的 `_method` 字段放在第一个文件字段前。路由匹配前只探测有限的正文前缀，正常解析时重放已读字节。方法覆写请求头仍优先。表单正文超过路由匹配前的读取上限时，可以通过请求头或查询参数覆写方法。

## 客户端 IP 地址 {#request-ip-address}

`request.ip()` 返回首个解析出的客户端 `IpAddr`，传输层未提供对端地址时返回 `0.0.0.0`。IPv4 映射的 IPv6 地址按 IPv4 返回。需用 `None` 表示对端地址缺失时，使用 `request.get_client_ip()`。用 `request.ips()` 读取地址链。配置可信代理后，地址链会过滤可信节点，从最近的非可信地址开始。如果所有节点均可信，则只包含链中的第一个可信地址。见[可信代理配置](#configuring-trusted-proxies)。

在当前 HTTP 请求内的控制器和服务中，也可以通过 IP 门面读取：

```rust
use openrust::support::facades::Request;

let ip = Request::ip()?;   // Option<std::net::IpAddr>
let ips = Request::ips()?; // Vec<std::net::IpAddr>
```

`Request::get_client_ip()` 和 `Request::get_client_ips()` 提供对应的 IP 入口，请求实例也提供这两个别名。它们读取 HTTP 内核按可信代理策略解析的连接信息。HTTP 请求缺少传输地址时返回 `None`／空列表；不在当前 HTTP 请求内时，门面返回 `BindingResolutionError::FacadeNotSet`。独立启动的任务不会继承此上下文，后台任务需要的地址应显式传递。其他入口与借用边界见 [Request 门面](#request-facade)。

## 内容协商 {#content-negotiation}

用 `request.acceptable_types()` 读取所有 `Accept` 请求头中允许的媒体类型，按质量权重排序，排除 `q=0` 的项。同权重保留客户端声明顺序。

用 `accepts` 检查是否接受指定媒体类型或扩展名，用 `prefers` 从候选中选择。缺少该请求头或候选都不匹配时，`prefers` 返回 `None`。

```rust
use axum::http::{HeaderValue, header};
use openrust::http::{Body, Request, Response, StatusCode};

async fn guide(request: Request) -> Response {
    let (mime, body) = match request.prefers(&["text/html", "text/markdown"]) {
        Some("text/markdown") => ("text/markdown", "# Installation"),
        _ => ("text/html", "<h1>Installation</h1>"),
    };
    Response::new((StatusCode::OK, Body::from(body)))
        .header(header::CONTENT_TYPE, HeaderValue::from_static(mime))
}
```

`wants_json()` 和 `wants_markdown()` 检查首个允许的媒体类型。请求命中通过 `Routing::api` 注册的路由，或首选类型为 JSON 时，`expects_json()` 返回真。对于未携带 `X-Inertia` 的 XMLHttpRequest，没有可接受类型或首选通配符时也会返回真。`is_json()` 检查请求正文的 `Content-Type`。

兼容入口 `get_acceptable_content_types()` 和 `format(...)` 继续使用第一个 `Accept` 请求头。兼容列表保留媒体参数和 `q=0` 的项。按客户端权重选择响应时使用 `acceptable_types()` 和 `prefers`。

### 原生 HTTP 请求 {#native-http-requests}

HTTP 服务将原生请求交给 `Kernel::handle_transport`，由它调用 `Request::from_http` 建立框架请求。可信代理处理和方法覆盖在本次请求的生命周期内执行。

用 `Request::from_http(native)` 和 `request.into_http()` 在框架与原生 HTTP 中间件之间移交同一个请求。往返转换保留已解析的输入、上传文件和请求扩展。`load_input().await?` 在配置的正文限额内读取输入。重复调用和原生 HTTP 往返后的读取会复用解析结果，并继续检查当前正文限额。`content()` 读取已缓存的原始字节，multipart 请求返回 `None`。中间件改写 `Content-Type` 后，已读取正文的分类保持稳定。已解析的 multipart 数据和上传文件句柄通过请求扩展移交。 往返转换适用于正文和请求目标保持原样的请求。路由绑定、会话借用等应用生命周期状态由原框架请求持有。

`uri()` 和 `original_uri()` 返回原始请求目标，保留 Axum 挂载前缀和原始查询串。`effective_uri()` 返回用于应用路由的 URI，其来源由可信代理策略确定。

```rust
use openrust::http::{Body, HttpError, Request};

async fn hand_off(
    native: axum::http::Request<Body>,
) -> Result<axum::http::Request<Body>, HttpError> {
    let mut request = Request::from_http(native);
    request.load_input().await?;
    request.extensions_mut().insert(42_u32);
    Ok(request.into_http())
}
```

用 `extension::<T>()` 和 `extensions_mut()` 读取和附加类型化元数据，`id()` 读取 HTTP 内核分配的请求标识。在路由里可用 `request.to_http_request().await?` 创建独立原生副本，框架请求仍可读取正文。普通传输转换仍可使用 `From` 和 `Into`。

转换后的请求携带传输 URI 和 `method()` 返回的生效方法，包括方法覆盖后的结果。用 `get_real_method()` 读取原始方法。`version()` 和 `extensions()` 读取对应的传输元数据。

返回原生类型的写法见[原生 HTTP 响应](./responses.md#native-http-responses)。

### 检查输入是否存在 {#input-presence}

用 `request.has(&["profile.name"]).await?` 检查键是否存在，显式设置为 `null` 的键也算存在。用 `has_any` 检查任意一个键，用 `missing` 检查是否有键缺失。这些检查也识别上传文件。

用 `filled`、`is_not_filled` 和 `any_filled` 检查输入值。缺失值、`null` 和空白字符串算空。布尔值、零和空数组算已填写。只有上传文件的字段可用 `has_file` 检查。

用 `when_has`、`when_filled` 或 `when_missing` 在条件成立时运行异步回调。`when_has` 和 `when_filled` 将合并后的字段作为 `Option<RequestValue>` 传给回调。匹配 `RequestValue::File(file)` 即可操作上传文件。回调执行时返回 `Some(result)`，可用 `unwrap_or_else` 提供默认结果。

### 合并额外输入 {#merging-additional-input}

用 `request.merge(serde_json::json!({"profile.name": "Ada"})).await?` 按点路径设置输入。`merge_if_missing` 保留请求已有的键，包括显式 `null`、查询回退值和上传文件。用 `replace` 传入对象或数组可替换当前输入来源。

JSON 请求更新 JSON 输入。非 JSON 的 GET 或 HEAD 更新查询数据。其他请求更新表单输入，并继续使用查询回退。这些方法保留原始 URI、原始正文和上传文件。

## 旧输入 {#old-input}

在使用会话中间件的路由中，用 `request.flash().await?` 保存当前输入供下一次请求读取。用 `request.flash_only(&["profile.name", "page"]).await?` 选取字段，或用 `request.flash_except(&["password", "password_confirmation"]).await?` 排除字段。字段选择支持点路径。上传文件保存在文件数据中。

`flash`、`flash_only` 和 `flash_except` 在选择输入后会移除密码字段、验证器标记的敏感字段和 `dont_flash` 指定的路径。显式选择字段不能覆盖这些排除规则。

用 `request.old(Some("profile.name"))` 读取旧输入的一个字段，或用 `request.old(None)` 获取整袋数据。先匹配字面键，再解析点路径。显式空值保留为 `Some(Value::Null)`，缺失时可用 `Option` 方法提供默认值。

用 `request.flush()?` 将旧输入替换为空。会话内的其他值仍可读取。旧输入在下一次请求结束后过期。

## Cookie {#cookies}

用 `request.cookie("theme")` 按字面名称读取首个可用值，返回 `Option<String>`，空 Cookie 返回 `Some(String::new())`。使用 `EncryptCookies` 的路由会解密受保护的 Cookie 并跳过无效值。需要应用 Cookie 集合时使用 `request.cookie_input(None)?`，按键读取用 `request.cookie_input(Some("theme"))?`，检查集合中是否存在该键用 `request.has_cookie("theme")?`。

启用 `EncryptCookies` 后，受保护的 Cookie 会在进入处理器前解密并校验。校验失败时，整个集合仍保留该键，其值为 null。按名称读取会返回 `None`，调用方可用 `Option` 提供默认值。

## 输入修剪与规范化 {#input-trimming-and-normalization}

全局中间件先修剪查询、JSON 和表单中的字符串，再把空字符串转为 `null`。顶层 `current_password`、`password` 和 `password_confirmation` 跳过修剪，其中的空字符串仍会转为 `null`。原始 URI、正文和上传文件仍可读取。

在 `bootstrap/app.rs` 配置字段模式，或为特定请求跳过某一层中间件：

```rust
.with_middleware(|middleware, _| {
    middleware
        .trim_strings(["rows.*.secret"])
        .skip_trim_strings_when(|request| request.is("hooks/*"))
        .convert_empty_strings_to_null(|request| request.is("hooks/*"));
})
```

字段模式使用点路径和 `*` 通配符。例外仅对配置它的应用生效。

JSON 数组的路径以从零开始的元素索引开头。`0.sku` 匹配第一项的 SKU，`*.sku` 匹配所有元素的 SKU。顶层 JSON 字符串使用路径 `0`。类型化 JSON 读取默认修剪这些字符串，并把空字符串转换成 `null`。如需为指定路径保留空字符串，可用 `middleware.replace(...)` 安装 `openrust::foundation::http::middleware` 下的 `ConvertEmptyStringsToNull::except(["*.note"])`。

### 首次读取时转换输入 {#lazy-input-normalization}

应用首次读取查询、JSON 或表单数据时才执行输入规范化。规范化中间件本身不读取正文，原始传输字节仍可访问。无需输入的路由可以保持正文未读取，直接使用的 Axum 抽取器可以返回自己的解码错误。

中间件通过 `Request::transform_input` 注册应用转换，闭包接收输入对象的具名字段。转换立即更新已读取的输入，未读取的输入在解码时应用。各输入来源按注册顺序执行转换。

```rust
use openrust::http::Request;
use serde_json::Value;

fn normalize_email(request: &mut Request) {
    request.transform_input(|input| {
        if let Some(Value::String(email)) = input.get_mut("email") {
            *email = email.to_lowercase();
        }
    });
}
```

## 文件 {#files}

### 读取上传文件 {#retrieving-uploaded-files}

用 `request.file("attachments.0").await?` 读取单个 multipart 上传文件。`UploadedFile` 提供文件字节，以及客户端给出的文件名和媒体类型。保存前应校验文件内容。

用 `request.file_value("photos.*.image").await?` 读取一组文件或通配符匹配结果，用 `request.all_files().await?` 读取整个文件集合。两者用 `UploadedFileValue` 表示文件和带键集合。没有文件名也没有内容的占位字段会被移除。具名零字节文件和含内容的无名文件都计为上传。保留其余文件的数字索引。

`request.has_file("attachments").await?` 检查单个文件或集合的直接成员。要检查更深层的文件，请指定嵌套字段或用通配符选取。

输入读取和 JSON 响应的完整示例见[控制器](./controllers.md)。

### 文件名、类型和扩展名 {#upload-file-metadata}

用 `client_name()`、`client_extension()` 和 `client_content_type()` 读取浏览器提交的信息。`content_type()` 和 `extension()` 用前 8192 字节的内容签名识别格式。普通文本和 CSV 通常没有文件签名。用 `size()` 读取字节数，用 `bytes().await?` 读取文件内容。

```rust
use openrust::http::UploadedFile;
use serde_json::{Value, json};

async fn describe(file: &UploadedFile) -> std::io::Result<Value> {
    let bytes = file.bytes().await?;
    Ok(json!({
        "name": file.client_name(),
        "size": file.size(),
        "content_type": file.content_type(),
        "read_bytes": bytes.len(),
    }))
}
```

### 上传临时路径 {#upload-temporary-path}

multipart 上传按接收到的数据块写入受管临时文件，用 `path().await?` 获取文件路径。通过 `UploadedFile::from_bytes` 构造的上传对象在首次调用时创建临时文件。上传对象的克隆共享该文件，最后一个上传对象释放后删除。框架同时保留限额以内的字节供 `get()` 和 `body_bytes()` 读取。

对于 multipart 上传，`bytes().await?` 从临时文件读取，`store` 系列方法从该文件流式写入配置的磁盘。临时文件缺失时，这些方法会返回错误。请将此路径视为只读。通过 `UploadedFile::from_bytes` 构造的上传对象使用传入的字节读取和存储。

```rust
use openrust::http::UploadedFile;

async fn count_lines(file: &UploadedFile) -> std::io::Result<usize> {
    let path = file.path().await?;
    let contents = tokio::fs::read_to_string(path).await?;
    Ok(contents.lines().count())
}
```

读取路径时保留一个拥有它的上传对象。需要在请求结束后留存内容时，将上传保存到已配置的磁盘。

### 保留上传文件 {#keeping-uploaded-files}

等待 `store` 保存上传文件并生成文件名，或用 `store_as` 指定文件名。两个方法都返回相对于磁盘根目录的路径。使用 `.disk(name)` 可选择具名磁盘，省略时使用默认磁盘。

```rust
use openrust::http::UploadedFile;

async fn save_avatar(avatar: &UploadedFile) -> openrust::Result<(String, String)> {
    let preview = avatar.store("avatars").disk("public").await?;
    let original = avatar.store_as("avatars", "original.png").await?;
    Ok((preview, original))
}
```

### 上传文件数量限制 {#upload-count-limit}

每个 multipart 请求默认最多上传 20 个文件。用 `SERVER_MAX_FILE_UPLOADS` 配置 `server.max_file_uploads`。文件数超限时，HTTP 内核返回 413，即使正文大小还在字节上限之内。设置为 `0` 可禁止上传文件。

multipart 解析器在接收数据块时检查文本字段限额，在读取每个具名文件前检查文件数量。解析成功后，框架在上传限额内保留原始正文，`body_bytes()` 可读取相同的字节。

```sh
SERVER_MAX_FILE_UPLOADS=10 ./artisan config:show server.max_file_uploads
```

### 表单字段上限 {#form-field-limit}

URL 编码表单和 multipart 表单每个请求默认最多接收 1000 个普通字段。同名字段分别计数。multipart 文件部分不计入此上限，查询字符串和 JSON 正文也不受此上限影响。用 `SERVER_MAX_INPUT_VARS`（`server.max_input_vars`）调整上限。

```sh
SERVER_MAX_INPUT_VARS=50 ./artisan config:show server.max_input_vars
```

现有 `APP_REQUEST_FIELD_LIMIT` 仍限制查询参数项数及表单总项数。表单所需总项数超过该上限时，需要同时提高它。超出任一上限都返回 HTTP 413。

框架读取请求输入时执行此上限，包括框架自身的验证提取器。单独接入的 Axum Form 提取器沿用 Axum 的表单解析。

## 配置可信代理 {#configuring-trusted-proxies}

在应用装配时配置可信代理地址。来自非可信对端的转发头不会生效。策略接受 IPv4 和 IPv6 的精确地址与 CIDR。头部掩码指定允许代理设置的字段。

通配符 `*` 仅信任当前连接的代理，地址可以变化。`**` 是同义写法。两种写法都优先于配置中的地址和 CIDR。`request.ip()` 选择转发链上距离该代理最近且与它地址不同的节点。

```rust
use openrust::http::TrustedProxyHeaders;

.with_middleware(|middleware, _| {
    middleware
        .trust_proxies(&["192.0.2.10", "10.20.0.0/16"], TrustedProxyHeaders::DEFAULT)
        .expect("valid trusted proxy policy");
})
```

默认掩码 `TrustedProxyHeaders::DEFAULT` 对应 X-Forwarded 字段。RFC 7239 使用 `FORWARDED`，AWS 负载均衡字段使用 `AWS_ELB`。同时启用的两组头部出现冲突时返回 HTTP 400。

动态名单可以调用 `middleware.try_trust_proxies(proxies.split(','))`。它接受 IP 地址、CIDR 网段或 `*`，使用默认头部掩码。`InvalidProxy` 指出首个无效项，原策略保持不变。直连来源不可信时，内核移除 `Forwarded` 和表示客户端地址、主机、端口、前缀及协议的五个 `X-Forwarded-*` 头。

`Request::secure` 反映生效的协议。URL 生成使用转发来源和前缀，路由匹配使用入站路径。

应用装配未指定代理策略时，HTTP 启动从配置仓库读取 `trustedproxy.proxies`，支持逗号分隔字符串或数组。可选的 `trustedproxy.headers` 支持数值掩码或 `HEADER_X_FORWARDED_AWS_ELB` 等框架预设名。显式 `trust_proxies` 优先，包括空地址列表。

## 配置可信 Host {#configuring-trusted-hosts}

应用配置了 URL 时，默认接受 `app.url` 的主机及其子域。可通过 `trust_hosts` 为原始主机和转发后的主机指定显式允许列表。模式使用不区分大小写的 PCRE 表达式，匹配去掉端口的主机名。未通过校验时，在进入路由前返回 HTTP 400。

```rust
.with_middleware(|middleware, _| {
    middleware
        .trust_hosts(&[r"^edge\.example\.com$"], true)
        .expect("valid host patterns");
})
```

启用 `subdomains` 可同时信任 `app.url` 的主机及其子域。用 `trust_hosts_with` 可在每次请求时异步获取模式。环境名恰好为 `local` 或 `testing` 时跳过 Host 校验。

设置 `MANAGED_CLOUD=1` 后，应用默认信任直接连接的负载均衡器。仅当 `MANAGED_CLOUD` 未设置时，才读取平台注入的 `LARAVEL_CLOUD`。即使平台变量已开启，显式设置 `MANAGED_CLOUD=0` 也会关闭托管平台模式。解析结果保存为 `app.managed_cloud`。修改后请重建配置缓存并重启常驻进程。生产环境仍会核对有效主机是否匹配 `app.url` 或其子域名，除非另行配置主机策略。显式代理设置优先。

HTTP 与数据库共用此开关。值不区分大小写。`1`、`true`、`(true)`、`yes`、`on` 启用，未设置、空值、`0`、`false`、`(false)`、`no`、`off`、`null`、`(null)`、`empty`、`(empty)` 关闭。其他值会导致配置错误。仅在受信任的平台代理后启用此开关，避免客户端伪造转发信息。

## 请求元数据

`ajax()` 检查 `X-Requested-With: XMLHttpRequest`，`pjax()` 检查 `X-PJAX`。`prefetch()` 识别 `X-Moz`、`Purpose` 和 `Sec-Purpose` 中不区分大小写的 `prefetch`，也识别 `Sec-Purpose: prefetch;prerender`。预取请求不会覆盖 Session 上一页地址和路由。`user_agent()` 返回可选请求头值。`fingerprint()` 要求已匹配路由，按方法、域名、URI 和客户端 IP 生成摘要。通过 `user(guard).await` 使用指定 Guard 解析当前用户。
