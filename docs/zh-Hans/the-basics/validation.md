# 验证

嵌套映射可使用 UUID、ULID、IP 地址、字符或布尔值作为键。解码成功后，验证规则按规范化的键查找成员，错误路径保留提交时的拼写。不同键解码为同一个值时，验证会报告键冲突。列表和映射的值也可使用 `NonZeroU32` 等非零整数类型。

整数映射键使用规范十进制写法：可以用 `0`、`1` 和有符号的 `-1`，不能用 `01`、`+1` 或 `-0`。要保留前导零，请使用字符串键。表单的布尔键 `on` 与 `true` 会发生冲突。嵌套映射还支持用 `jiff::Timestamp`、本地日期、时间、日期时间和 `jiff::SignedDuration` 作键。

如果 `counts` 使用整数键，`counts[01]` 的错误路径为 `counts.01`，保留提交时的拼写。在验证错误预算内，一次请求可以同时报告多个非法键。

例如，声明 `type Counts = BTreeMap<u32, u8>` 后，提交 `counts[01]=2&counts[3]=300` 可同时报告 `counts.01`（键不合法）和 `counts.3`（值超出范围）。

表单列表内嵌集合时，验证错误保留提交时的下标。例如，即使列表中只有一个组，`groups[9][contacts][5][name]` 的错误路径仍为 `groups.9.contacts.5.name`。

集合内嵌列表也保留提交下标。例如，`groups[7][3]` 的值不合法时，即使该列表在集合中和另一项合并，错误路径仍是 `groups.7.3`。

集合字段声明 `#[transform(uppercase)]` 或 `#[transform(lowercase)]` 时，验证器会先转换嵌套的文本值，再查找去重后保留的集合成员。映射键保留原大小写。例如，转大写会将 `{"regionCode":"eu"}` 转为 `{"regionCode":"EU"}`。

## 验证已构造的值 {#validating-a-constructed-value}

为结构体派生 `Validate`，即可在命令、导入任务或服务中验证已经构造的记录。

```rust
use openrust::validation::{Validate, ValidationResult};

#[derive(Validate)]
struct ImportedPost {
    #[validate(required, max_length(255))]
    title: String,
    #[validate(required)]
    body: String,
}

async fn check(post: &ImportedPost) -> ValidationResult<()> {
    post.validate().await
}
```

规则按声明顺序执行。`min_length` 和 `max_length` 按 Unicode 字符计算文本长度。`Option::None` 表示字段缺失，`required` 会拒绝该字段。应用内使用已注册的验证器，可通过 `#[validate(rule(表达式))]` 使用扩展规则。独立调用使用内置验证器。用 `#[validate(form = "post")]` 指定错误袋名称。

派生宏默认使用 Rust 字段名，也支持 Serde 输入重命名。普通字段须实现 `Serialize`，嵌套输入类型使用自己的结构体投影。示例中的记录本身只需派生 `Validate`。

## 手动创建验证器

用 `Validator::make` 创建验证器，再调用 `validate().await`。返回值包含通过验证的字段。用点路径和 `*` 选择嵌套元素。用 `nullable` 允许显式 null，用 `sometimes` 在字段存在时才运行规则。

```rust
use openrust::{
    contracts::validation::Validator as _,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::Validator,
    validation::{Data, RuleSet},
};

fn store(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let data = Data::new(request.input(None).await?.unwrap_or_default())?;
        let rules = RuleSet::parse([
            ("name", "required|string|min:2"),
            ("users.*.email", "required|string"),
        ])?;
        let input = Validator::make(data, rules)?.validate().await?;
        Response::json(StatusCode::OK, input.into_value())
    })
}
```

`email` 和 `email:rfc` 接受仅有警告的 RFC 地址。`strict` 拒绝 RFC 解析警告；`filter`、`filter_unicode` 使用原生式过滤，后者允许地址本地部分中的 Unicode 字母和数字。`spoof` 检查 Unicode 高度限制脚本组合。`dns` 检查邮件域 DNS，包含 MX 拒收记录与地址记录回退，不检查邮箱是否存在。逗号组合表示全部检查都需通过。单独使用 DNS 或 spoof 不会额外添加 RFC 语法校验。未知模式字符串按 RFC 回退。

## 验证类型化请求 {#validating-typed-requests}

将 `Valid<T>` 放在路由处理器的最后一个参数。框架先授权，再解码输入并执行规则，全部通过后才调用处理器。

```rust
use openrust::prelude::*;
use serde::Serialize;

#[openrust::input]
#[derive(Serialize)]
#[validate(anyone)]
struct StorePost {
    #[validate(required, max_length(255))]
    title: String,
}

async fn store(Valid(post): Valid<StorePost>) -> Json<StorePost> {
    Json(post)
}
```

`#[openrust::input]` 会派生 `Deserialize` 和 `Validate`，也可以显式派生这两个 trait。验证和错误路径使用 `#[serde(rename = "...")]` 与 `#[serde(rename_all = "camelCase")]` 指定的输入字段名。只需解码非文件输入时，用 `request.parse::<T>().await?`，这一步不执行授权和声明规则。Request 门面也提供 `Request::parse::<T>()`。需要授权和规则校验的提交使用 `Valid<T>`。

用 `#[validate(anyone)]` 允许公开提交，用 `#[validate(authenticated)]` 要求用户已登录。业务授权可自行实现 `ValidatesRequest`。它的 `rules` 钩子会收到原有规则，可用 `RuleSet::append_field` 追加依赖请求的约束。已有请求实例时，可用 `request.validate_input::<T>().await?`。

JSON 输入遵循 Serde 的类型。对于 URL 编码表单，`count=2` 可以解码为整数，`published=on` 可以解码为 `true`，字符串字段仍按文本读取。验证失败时沿用应用的 JSON 错误或 Web 重定向。

类型化请求和查询用 `#[serde(alias = "...")]` 接受别名，仍按声明字段执行同一套规则。规则引用使用声明的输入名。错误键优先使用客户端实际提交的名称，字段未提交时使用声明的输入名。

### 分别指定输入和输出名称 {#serde-input-output-names}

Serde 分别声明输入和输出名称时，验证使用反序列化名称。本例接收 `displayName` 和字面键 `group.code`，返回 JSON 时序列化为 `display-name` 和 `group-code`。两个方向可以写在不同属性中。

```rust
#[openrust::input]
#[derive(serde::Serialize)]
#[serde(rename_all(serialize = "kebab-case"))]
#[serde(rename_all(deserialize = "camelCase"))]
#[validate(anyone)]
struct Contact {
    #[validate(required, min_length(3))]
    display_name: String,

    #[serde(rename(serialize = "group-code"))]
    #[serde(rename(deserialize = "group.code"))]
    #[validate(required, min_length(2))]
    group_code: String,
}
```

### 通过策略授权 {#authorizing-with-a-policy}

表单可以在验证输入前调用策略方法。在 `PUT /posts/{post}` 等路由上，`route("post")` 按策略参数的 `RouteModel` 类型查找记录。路由已通过 `.model::<Post>("post")` 绑定模型时，策略使用该绑定。策略和处理器共享解析出的模型，找不到记录时返回 404。策略方法可以是同步或异步函数，接收 `&User` 时要求登录，接收 `Option<&User>` 时可自行判断访客权限。可返回布尔值或 `Access`，也可通过 `Result` 返回两种结果。策略无需路由参数时可写 `authorize(PostPolicy::create)`。

```rust
use crate::policies::PostPolicy;

#[openrust::input]
#[validate(authorize(PostPolicy::update, route("post")))]
struct UpdatePost {
    #[validate(required, max_length(255))]
    title: String,
}
```

### 自定义字段解码器 {#custom-field-decoders}

字段使用专用输入格式时，可以声明 `#[serde(deserialize_with = "...")]` 或 `#[serde(with = "...")]`。`Valid<T>` 对 JSON 和表单使用同一个解码器。多个字段解码失败时，响应可以按提交时的字段名分别报告错误。用 `#[validate(invalid = "...")]` 配置错误文案。

同一响应可以同时报告解码错误和其他字段的声明规则错误。解码失败的字段仍可报告声明的类型或格式错误，缺失或为 null 时可报告必填类错误。字段类型不符时，其自定义业务规则在解码成功后才执行。

某个字段解码失败时，声明规则仍可读取成功解码的字段及其文本转换结果。本例中，提交无效设备编号并指定模式 `live` 时，会同时收到设备编号错误和签名缺失错误。

使用 Serde 默认序列解码器的 `Vec` 中，即使某个元素解码失败，声明规则仍可按提交下标读取已经成功解码的字段。带自定义集合解码器或会去重的集合在这一错误处理过程中使用原始值。

比较解码值的条件可以读取成功解码字段的 Serde 默认值。对请求正文使用 `required_if` 时，被引用的字段仍须实际提交。

```rust
use serde::{Deserialize, Deserializer};

fn decode_hex<'de, D: Deserializer<'de>>(source: D) -> Result<u32, D::Error> {
    let input = String::deserialize(source)?;
    u32::from_str_radix(&input, 16).map_err(serde::de::Error::custom)
}

#[openrust::input]
#[validate(anyone)]
struct UpdateDevice {
    #[validate(min_value(1))]
    count: u32,
    #[serde(alias = "legacyId", deserialize_with = "decode_hex")]
    #[validate(invalid = "Enter a hexadecimal device ID.")]
    device_id: u32,
    #[transform(uppercase)]
    mode: Option<String>,
    #[validate(required_if(mode, "LIVE"))]
    signature: Option<String>,
}
```

自定义解码字段允许省略时，使用 Serde 的 `default` 声明默认值。

字段类型为 `InputNumber` 时，自定义解码器可调用 `InputNumber::deserialize(source)` 读取 JSON 数字原文。预验证和相邻字段出错后的字段诊断也使用相同的数字写法。

### 根据请求追加规则 {#adding-rules-from-the-request}

在 `ValidatesRequest::rules` 中使用已解码的表单和当前请求追加规则。下面的订单表单查找实现了 `RouteModel` 的商品，并按库存限制数量。处理器随后调用 `request.model("product").await?` 会复用查找结果。授权失败时不会执行此规则回调。

```rust
use openrust::prelude::*;
use openrust::validation::{Rule, RuleSet};

use crate::catalog::Product;

#[openrust::input]
struct StoreOrder {
    #[validate(required, min_value(1))]
    quantity: u32,
}

impl ValidatesRequest for StoreOrder {
    async fn authorize(request: &mut Request) -> Result<bool, HttpError> {
        Ok(request.user(None).await?.is_some())
    }

    async fn rules(&self, request: &mut Request, rules: RuleSet) -> Result<RuleSet, HttpError> {
        let product: Product = request.model("product").await?;
        Ok(rules.append_field("quantity", [Rule::max_value(product.stock)])?)
    }
}
```

### 流式构造规则 {#fluent-input-rules}

用 `Rules` 按声明顺序添加规则。对同一字段再次调用 `field` 会追加规则。可以传入数组、迭代器，也可以用元组混合规则和构造器。`label` 设置显示名。`nullable` 跳过 null 值的普通规则，`sometimes` 在未提交键时跳过全部规则。

```rust
use openrust::validation::{Rule, Rules};

let rules = Rules::new()
    .field("name", [Rule::required().message("Enter :attribute.")])
    .field("name", [Rule::max_length(20)])
    .label("name", "project name")
    .field("format", (Rule::required(), Rule::regex(r"/\A[a-z]+\z/")))
    .nullable("description");
let input = serde_json::from_value(serde_json::json!({
    "name": "Example",
    "format": "text",
    "description": null
}))?;
rules.validate(&input).await?;
```

规则依赖请求时，实现 `ValidatesRequest::fluent_rules(&self, request: &mut Request, rules: Rules)` 并返回追加后的 `Rules`。当前请求可用于查找路由参数和模型。已有的 `ValidatesRequest::rules` 钩子继续接收 `RuleSet`。

### 流式规则的字段别名 {#fluent-rule-aliases}

用 `alias` 为 `Rules` 校验的字段增加请求别名。提交多个名称时，优先使用主名称，其次按声明顺序查找别名。错误键使用实际提交的名称。请求的类型化字段在流式规则前解码，这些字段的解码别名用 Serde 声明。

```rust
use openrust::validation::{Rule, Rules};

let rules = Rules::new()
    .field("contact.email", [Rule::required(), Rule::email()])
    .alias("contact.email", "address");
let input = serde_json::from_value(serde_json::json!({
    "contact": {"address": "reader@example.org"}
}))?;
rules.validate(&input).await?;
```

### 用 Rules 验证嵌套对象与集合 {#fluent-collection-rules}

用 `nested::<T>` 验证对象，`each::<T>` 验证列表中的对象，`each_value` 为每项添加规则。类型化项规则与 `each_value` 一起执行。`keyed` 验证映射的每项，`nullable_items` 允许项为 null，`item_label` 设置错误消息中的项目名称。错误保留实际提交的列表索引或映射键。

```rust
use openrust::validation::{Rule, Rules};

#[openrust::input]
struct LineItem {
    #[validate(required, max_length(12))]
    sku: String,
}

let rules = Rules::new()
    .nested::<LineItem>("primary")
    .each::<LineItem>("items")
    .each_value("tags", [Rule::string(), Rule::max_length(20)])
    .item_label("tags", "tag")
    .each_value("notes", [Rule::string()])
    .keyed("notes")
    .nullable_items("notes");
let input = serde_json::from_value(serde_json::json!({
    "primary": {"sku": "A12"},
    "items": [{"sku": "B17"}],
    "tags": ["new"],
    "notes": {"public": null}
}))?;
rules.validate(&input).await?;
```

### 对象和集合的形状错误文案 {#fluent-invalid-messages}

用 `invalid` 设置对象或集合的形状错误提示。用 `item_invalid` 设置集合项需要对象时的提示。可用 `:attribute` 引用显示名。显式规则失败时保留该规则的消息。类型化字段的 Serde 解码错误可用字段上的 `#[validate(invalid = "...")]` 自定义。

```rust
use openrust::validation::Rules;

#[openrust::input]
struct ShipmentLine {
    #[validate(required)]
    sku: String,
}

let rules = Rules::new()
    .each::<ShipmentLine>("items")
    .label("items", "shipment items")
    .invalid("items", "Send :attribute as a list.")
    .item_label("items", "shipment item")
    .item_invalid("items", "Send each :attribute as an object.");
let input = serde_json::from_value(serde_json::json!({
    "items": [{"sku": "A12"}]
}))?;
rules.validate(&input).await?;
```

### 请求可以省略的字段 {#fields-a-request-may-leave-out}

部分更新使用 `Sometimes<T>`。未提交的字段是 `Sometimes::Missing`，包括 `required` 在内的规则都会跳过。提交的字段是 `Sometimes::Present(value)`，按原规则验证。

```rust
use openrust::prelude::*;

#[openrust::input]
#[validate(anyone)]
struct EditProfile {
    #[validate(required, max_length(255))]
    name: Sometimes<String>,

    #[validate(max_length(1000))]
    bio: Sometimes<Option<String>>,
}
```

`Sometimes<Option<T>>` 收到显式 null 时得到 `Present(None)`。用 `is_missing()` 判断是否保留原值，用 `is_null()` 判断是否清空可空字段，用 `present()` 读取已提交的值。输入和查询宏会补上缺省值。手动派生 Serde 反序列化时，给 `Sometimes` 字段加 `#[serde(default)]`。

### 转换输入字段 {#transforming-input-fields}

在 `#[openrust::input]` 或 `#[openrust::query]` 结构体字段上声明 `#[transform(lowercase)]` 或 `#[transform(uppercase)]`。大小写转换遵循 Unicode，可用于字符串，以及可选值、列表、集合和映射值中的字符串。映射键保留原值。泛型字段的类型支持 `TransformText` 时，也可使用相同声明。

```rust
#[openrust::input]
#[validate(anyone)]
struct RegisterUser {
    #[transform(lowercase)]
    #[validate(required, email, confirmed)]
    email: String,

    #[transform(uppercase)]
    #[validate(required, min_length(2), max_length(2))]
    country: String,
}
```

类型化请求解码时会执行转换，验证、请求规则和处理器都读取转换后的值。默认值、`Request::parse` 和 `Json<T>` 正文解码也会执行转换。Web 表单失败后仍按原始输入回填。

使用 `confirmed` 时，确认字段使用声明的输入名加 `_confirmation`，主字段使用别名时也遵循同一规则。验证器按字段类型解码确认值，应用相同转换后再比较。类型化请求通过 `fluent_rules` 追加的 `Rule::confirmed()` 也采用此规则。

类型化数值字段在解码后比较数值。表单可用 `042` 确认值为 `42` 的字段。JSON 中整数类型的字段及确认值都应提交为数字。

### 将输入保存到模型 {#saving-the-input-to-a-model}

用 `#[openrust::input(fills = Post)]` 将已验证字段关联到模型。模型声明类型化 `Column<Post, T>` 常量，例如 `Post::HEADLINE` 和 `Post::SUMMARY`。输入字段和目标列名称不同时使用 `#[fill(column = "headline")]`。只参与验证的字段使用 `#[fill(skip)]`。

```rust
use openrust::{
    http::{HttpError, Json},
    model::create,
    validation::{Sometimes, Valid},
};
use serde_json::{Value, json};

use crate::models::Post;

#[openrust::input(fills = Post)]
#[validate(anyone)]
struct StorePost {
    #[fill(column = "headline")]
    #[validate(required, max_length(60))]
    title: String,
    summary: Sometimes<Option<String>>,
}

async fn store(Valid(form): Valid<StorePost>) -> Result<Json<Value>, HttpError> {
    create!(Post { ..&form }).await?;
    Ok(Json(json!({ "title": form.title })))
}
```

填充范围由输入类型声明的字段决定。模型仍执行批量赋值白名单、类型转换和持久化事件。`create!` 中的显式字段优先。参与填充的字段支持 `Clone` 时，可以用 `..&form` 继续使用表单。更新已有记录用 `update_filled(&mut post, form).await?`。`Sometimes::Missing` 省略该列，`Sometimes::Present(None)` 向可空列写入 NULL。

### 和已验证输入一起使用请求 {#retaining-the-validated-request}

将 `ValidRequest<T>` 放在异步处理器的最后一个参数，`into_parts()` 按值返回 `(T, Request)`。需要修改中间件使用的原请求时，请将原来带生命周期的参数迁移为下例中的 `BorrowedValidRequest`。

```rust
async fn store_owned(input: ValidRequest<StorePost>) -> Json<StorePost> {
    let (post, request) = input.into_parts();
    let _client_ip = request.ip();
    Json(post)
}
```

```rust
fn store(
    input: BorrowedValidRequest<'_, StorePost>,
) -> HttpFuture<'_, Result<Json<StorePost>, HttpError>> {
    Box::pin(async move {
        let (post, request) = input.into_parts();
        let _client_ip = request.ip();
        Ok(Json(post))
    })
}
```

通过包装类型读取输入，用 `request()` 查看请求，或用 `request_mut()` 修改请求。`into_parts()` 返回类型化输入和借用的请求。用 `HttpFuture` 将处理器的异步执行绑定到该借用。使用 Request 门面的处理器，可用 `Request::validate_input::<T>().await?` 和 `Request::json_as::<T>().await?` 委托当前请求。

### 返回业务验证错误 {#adding-errors-after-validation}

输入通过声明规则后，用 `invalid!` 返回业务校验的字段错误。字段可写标识符、`"items.0.code"` 这样的路径或字符串表达式。同一个字段有多条消息时，传入列表。

```rust
use openrust::prelude::*;

#[openrust::input]
#[validate(anyone, form = "booking")]
struct Booking {
    #[validate(required)]
    starts_on: String,
}

async fn book(Valid(input): Valid<Booking>) -> Result<&'static str, HttpError> {
    if input.starts_on == "taken" {
        invalid!(starts_on => ["The room is unavailable.", "Choose another day."]);
    }
    Ok("Booked")
}
```

API 客户端收到 422 和字段错误。使用会话的浏览器会回到表单并显示错误和旧输入。用 `#[validate(form = "booking")]` 为错误袋命名。提交非空 `_form` 可指定某个表单实例，声明规则和后续业务错误都使用该实例。若需显式指定错误位置，用 `ValidationException::for_form`。

需要先汇总多条错误时，从 `openrust::validation` 引入 `InvalidInput`，对每个问题调用 `add(field, message)`。有错误时用 `Err(errors.into())` 返回。要跳转到指定位置，可返回 `Redirect::to("/cart").with_errors(errors)`。两种方式都可以用 `errors.for_form("booking")` 指定错误袋。

`Valid<T>` 验证失败和 `InvalidInput` 触发的 HTML 自动重定向也只会暂存当前表单的错误。

在同一个重定向上连续调用 `with_errors` 可以保留多个表单的错误。同名表单以后一次的消息为准。上一请求的错误不会再次写入闪存。

重定向需要 `_form` 时，会在写入任何闪存数据前读取输入。正文超时（408）或超限（413）会中止重定向，不会留下部分闪存数据。所有错误袋都通过 `for_form` 指定时，跳过这次读取。不同错误袋可以共存，同一错误袋以最后一次写入为准。

用 `view("booking.form", ()).with_errors(&errors)` 直接渲染错误，不写入下一次请求的会话。`View` 和 `Redirect` 都接受错误对象或其引用。表单名依次取显式 `for_form`、已读取的 `_form`、验证类型声明的表单名和 `default`。在 MiniJinja 中用 `error("email", form="booking")` 读取具名错误。

### 枚举和 ID 字段 {#enum-and-id-fields}

为无字段枚举派生 `Enum`，使用 Serde 声明输入名称。`one_of` 等规则按解码后枚举的序列化名称比较。为单字段结构体派生 `Newtype`，可验证内部值，处理器仍接收独立的 Rust 类型。

```rust
use openrust::prelude::{Enum, Newtype};

#[derive(serde::Serialize, serde::Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
enum Visibility {
    Draft,
    Published,
    TeamOnly,
}

#[derive(serde::Deserialize, Newtype)]
struct CategoryId(i64);

#[openrust::input]
#[validate(anyone)]
struct StorePost {
    #[validate(one_of("published", "team_only"))]
    visibility: Visibility,
    #[validate(min_value(1))]
    category_id: CategoryId,
}
```

`min_value` 和 `max_value` 按数值比较。像 `CategoryId` 这样的元组包装类型，可以通过 `Params<CategoryId>` 读取路由参数，也可以传给路由链接生成函数。字符串包装类型可用 `#[transform(uppercase)]` 或 `#[transform(lowercase)]` 转换内部文本。

无法识别的 Serde 枚举成员名使用提交字段的标准枚举验证消息，缺少必填字段使用必填消息。响应报告字段名，不回显被拒绝的值或 Serde 的枚举列表。可用 `#[validate(invalid = "请选择可见性。")]` 自定义字段无法解码时的消息。

### 嵌套输入对象 {#nested-objects}

嵌套字段可用 `serde_json::Value` 或 `serde_json::Map<String, Value>` 接收原始 JSON。比较两个原始 JSON 字段时，`same` 和 `different` 忽略对象键的顺序，但保留数组顺序。对对象使用 `contains(1)` 时，只查找值中的数字 `1`，不匹配字符串 `"1"` 或名为 `"1"` 的键。

列表和映射的值可以使用 `jiff::civil::DateTime`、`jiff::civil::Time`、`jiff::Zoned`、`jiff::SignedDuration` 和 `ExactDuration`。条件规则按解析后的值比较前四种类型以及 UUID、ULID 和 IP 地址。例如，IPv6 地址 `::1` 与 `0:0:0:0:0:0:0:1` 相等。`ExactDuration` 不匹配文本条件。

为每个嵌套对象定义自己的 `#[openrust::input]` 类型。外层输入也会执行嵌套对象的规则，包括列表和映射中的对象。只有接收请求的外层类型需要声明提交授权。

```rust
#[openrust::input]
#[validate(anyone)]
struct StoreOrder {
    shipping: Address,
    billing: Option<Address>,
}

#[openrust::input]
struct Address {
    #[validate(required, max_length(255))]
    city: String,
}
```

客户端可提交 JSON 对象，表单可用 `shipping[city]` 这样的名称。验证错误会带位置，例如 `shipping.city`、`items.1.label` 或 `titles.fr.label`。省略可选对象时不会执行其子字段规则。

手写规则时使用 `Rule::allowed_keys(["en", "fr"])` 和 `Rule::required_keys(["en"])`。两者按提交时的键名逐字比较，不使用类型转换后的键。数组下标写成 `"0"`、`"1"` 等字符串。

### 集合规则 {#collection-rules}

在集合字段声明 `min_items`、`max_items` 和 `list`，在 `each(...)` 中声明逐项规则。使用 `bail` 时，集合规则失败会跳过其下的验证，因此可以用数量上限阻止逐项查询数据库。

```rust
use std::collections::BTreeMap;

use openrust::validation::Rule;

#[openrust::input]
#[validate(anyone)]
struct Assignment {
    #[validate(bail, min_items(1), max_items(20), list, each(rule(Rule::exists_named("tags", Some("id")))))]
    tags: Vec<u64>,
    #[validate(allowed_keys("en", "fr"), required_keys("en"), each(nullable, max_length(120)))]
    titles: BTreeMap<String, Option<String>>,
}
```

`required_keys` 检查键是否存在，值可以为 null。逐项错误显示在具体路径上，例如 `tags.2` 或 `titles.fr`。

列表和映射可用 `contains(...)` 要求包含全部指定值，用 `doesnt_contain(...)` 拒绝任一指定值，用 `distinct` 检查列表元素或映射值是否重复。

```rust
#[openrust::input]
struct UpdateRoles {
    #[validate(required, contains("member"), doesnt_contain("owner"), distinct)]
    roles: Vec<String>,
}
```

文本比较区分大小写。比较参数按声明的成员类型解析，因此 `contains("1")` 能匹配 `Vec<u64>` 中解码后的整数。原始 JSON 成员仍区分字符串 `"1"` 和数字 `1`。

在 `Vec<String>` 中，`contains(1)` 不匹配 `"1"`。在 `Vec<Decimal>` 中，`contains("1.00")` 能匹配 `1.0`。`doesnt_contain` 使用相同的比较规则。映射只比较值，不比较键。

对于类型化的十进制数，`confirmed` 将 `1.0` 和 `1.00` 视为相等，`distinct` 会拒绝同时包含这两个值的列表。比较不会改变解码后的小数位数。嵌套对象中的集合忽略成员顺序，列表则保留顺序。

对于 `BTreeSet` 等集合，`max_items` 检查原始提交数量，`min_items` 检查解码后的成员数量。`distinct` 会拒绝在解码或字段转换时合并的重复项。

### 自定义消息和标签 {#custom-messages-and-labels}

用 `label = "..."` 设置消息中的字段名称，也可给 `each(...)` 链接 `.label(...)` 为每个元素设置名称。给单条规则链接 `.message(...)` 可覆盖该条提示。错误键仍使用提交的字段路径。

```rust
#[openrust::input]
struct UpdateRoles {
    #[validate(
        max_items(10).message("最多选择 :max 个:attribute。"),
        label = "账户角色",
        each(max_length(50).message("第 :position 个:attribute不能超过 :max 个字符。"))
            .label("角色"),
    )]
    roles: Vec<String>,
}
```

消息可使用 `:attribute`、`:Attribute` 或 `:ATTRIBUTE` 读取标签，使用 `:max` 等规则参数，以及用 `:index` 或 `:position` 表示列表位置。首项索引为 0，位置为 1。

提交值无法解码为声明的类型时，可用字段的 `invalid = "..."` 或 `each(...)` 的 `.invalid(...)` 指定提示。

```rust
#[openrust::input]
#[validate(anyone)]
struct ReserveTickets {
    #[validate(required, label = "票数", invalid = "请输入整数:attribute。")]
    quantity: u32,
    #[validate(each(nullable).label("座位").invalid("第 :position 个座位号必须是整数。"))]
    seats: Vec<Option<u32>>,
}
```

`Request::parse` 和类型化查询也使用这类提示。缺少必填字段或普通规则失败时，仍使用对应规则的消息。

类型化请求、显式解析和类型化查询可在同一份输入中报告多个类型错误。错误路径包含列表位置、映射键、嵌套字段名和 Serde 接受的别名。

映射部分解码并可恢复时，校验按解码后的键关联恢复成员。错误路径保留提交的写法，包括展开写法的 IPv6 地址。同一次提交中的等价键仍会报告冲突。

声明式列表首次解码失败后，后续诊断从失败位置继续检查，并使用提交时的原始下标。

JSON 解码重试时可以跳过已读取的序列前缀。新增错误及恢复值均通过完整序列确认。自定义 Serde 访问器拒绝缩短的序列时，后续重读使用完整序列。

诊断用占位文本成功读过某个列表字段后，后续相同字段可优先尝试该文本。这让解码器能用更多重读预算报告原始下标上的错误。

`Request::parse` 先检查声明字段，错误报告达到上限后结束诊断重读。校验需要读取成功解码的相邻字段时，可恢复这些字段的值供规则判断。只有原始输入成功解码时，请求处理器才会收到解码值。

### 文本、选项与位数 {#typed-text-rules}

可在类型化输入上直接声明文本规则。位数规则统计 ASCII 数字。需要保留前导零时，请使用 `String`。`same` 和 `different` 与所在对象中被引用字段的解码值比较。输入声明中的 `one_of` 和 `not_one_of` 按字段类型解释文本候选。例如 `"02"` 匹配整数 `2`，`"on"` 匹配 `true`。字符串逐字比较，保留前导零并区分大小写。程序化 `Rule::one_of` 和 `Rule::not_one_of` 对传入的 JSON 值按类型和值比较。

对于 `Decimal` 字段，`one_of("1.00")` 接受 `1.0`，`not_one_of("1.00")` 则拒绝它。`required_if` 等条件规则也按十进制数值比较。

对 `jiff::Zoned` 字段，`one_of` 和 `not_one_of` 比较同一时刻，时区可以不同。浮点候选必须在字段精度下为有限值。`Option`、`Sometimes` 或 `Box` 包装的 JSON 值沿用标量匹配，例如 `one_of("1")` 接受 JSON 的 `true`。

用 `same` 或 `different` 比较类型化字段时，`Decimal` 值 `1.00` 等于整数 `1`，但不等于字符串 `"1.00"`。两个集合的成员顺序不同仍可相等。

```rust
#[openrust::input]
#[validate(anyone)]
struct UserProfile {
    #[validate(required, alpha_dash, ascii, lowercase, not_one_of("root", "admin"))]
    username: String,
    #[validate(starts_with("+1", "+44"))]
    phone: String,
    #[validate(required, digits(4))]
    pin: String,
    #[validate(same(pin))]
    repeat: String,
}
```

```rust
#[openrust::input]
#[validate(anyone)]
struct JobOptions {
    #[validate(one_of("02", "04"))]
    attempts: u32,
    #[validate(not_one_of("off"))]
    enabled: bool,
}
```

### 数值范围与小数位数 {#typed-numeric-rules}

数值规则使用十进制比较。`gt`、`gte`、`lt` 和 `lte` 引用同一对象内的另一字段。`decimal(2)` 要求两位小数，`decimal(2, 4)` 接受一个范围。要保留提交值的尾零，请发送十进制字符串并用 `String` 接收。`multiple_of` 使用精确的十进制值进行比较。JSON 数字读入 `f64` 时会舍入到可表示的值。整数字段保留整数精度。

```rust
#[openrust::input]
#[validate(anyone)]
struct ProductPrice {
    #[validate(required, decimal(2), min_value(0), multiple_of(0.05))]
    price: String,
    #[validate(between(0.0, 5.0))]
    minimum_rating: f64,
    #[validate(between(0.0, 5.0), gte(minimum_rating))]
    maximum_rating: f64,
}
```

#### 精确十进制值 {#exact-decimal-values}

精确十进制输入使用字符串解析。整数通过 `From` 转换，`TryFrom<f32>` 和 `TryFrom<f64>` 转换有限的二进制浮点值并拒绝非有限值。通过 `with_scale` 调整小数位数，使用 `normalized` 去除尾零。

需要精确十进制运算的金额可使用 `numeric::Decimal`。`Valid<T>` 和 `Request::parse` 会从表单文本、JSON 字符串和 JSON 数字中保留 `Decimal` 字段提交的数字与尾零，包括 `1e400` 这样的值。`Json<T>` 和 `Request::json_as` 同样保留 `Decimal` 字段的 JSON 数字原文。Decimal 值序列化为字符串。`round(digits)` 使用四舍六入五成双。

已声明的 Decimal 字段超出有限浮点范围时，解析后的输入视图以字符串保留提交的数字原文，原始 JSON 字节仍可读取。对象键重复时，类型化解码检查该键最后一次出现的值。

用 `openrust::validation::InputNumber` 配合 `Json<T>`、`Request::json_as` 或已缓冲的 `Request::json` 读取 JSON 数字原文。`as_str()` 保留提交时的写法。`as_i64()` 和 `as_u64()` 要求范围内的整数字面量，`as_f64()` 溢出时返回 `None`。Serde JSON 写出原始数字。

`#[openrust::input]` DTO 可声明 `InputNumber` 字段，供 `Request::parse` 或 `Valid<T>` 读取。嵌套字段和使用 Serde 别名的字段均保留 JSON 数字原文。带引号的数字属于字符串，解码为 `InputNumber` 时会报错。

```rust
use openrust::numeric::Decimal;

#[openrust::input]
#[validate(anyone)]
struct ProductPrice {
    #[validate(required, decimal(2), min_value(0), multiple_of(0.05))]
    price: Decimal,
}
```

解码后仍会执行声明规则。以下输入接受非负数值，不要求恰好两位小数。

```rust
#[openrust::input]
#[validate(anyone)]
struct ScientificAmount {
    #[validate(required, min_value(0))]
    amount: Decimal,
}
```

### 日期和时间戳 {#typed-temporal-rules}

`%f` 和 `%.f` 接受最多九位小数秒，含末尾的零。用 `%.3f` 要求小数点后恰好三位。

用 `date` 验证 `YYYY-MM-DD` 日历日期，用 `datetime` 验证带秒和明确偏移的 RFC 3339 时间戳。`after` 等规则按实际时刻比较时间戳，按日期比较日历值。规则引用同一对象的字段。以“今天”为边界的规则使用应用时钟的 UTC 日期。其他格式的日期和本地时间可用 `date_format` 和 strftime 格式。`time::civil::Date` 和 `time::Timestamp` 字段自动检查对应格式。时间戳规则检查提交文本，避免解码归整掩盖闰秒等格式错误。

```rust
use openrust::time::{Timestamp, civil::Date};

#[openrust::input]
#[validate(anyone)]
struct Appointment {
    starts_on: Date,
    #[validate(required)]
    starts_at: Timestamp,
    #[validate(required, after(starts_at))]
    ends_at: Timestamp,
    #[validate(date_format("%d/%m/%Y"))]
    booked_on: String,
    #[validate(timezone)]
    timezone: String,
}
```

### URL、标识符和正则表达式 {#typed-format-rules}

`url` 接受 HTTP 和 HTTPS 绝对地址，可用 `url("https")` 等限制协议。用 `uuid` 验证带连字符的 UUID，或用 `uuid(7)` 限制版本。字段声明中的正则使用 Rust 语法，无需分隔符，模式无效会报编译错误。在代码中追加相同规则可用 `Rule::url_schemes`、`Rule::uuid_version`、`Rule::rust_regex` 和 `Rule::rust_not_regex`。

查询字符串接受原始方括号，例如 `?filter[status]=active&sort[]=name`。路径和片段中的方括号应写为 `%5B` 和 `%5D`。验证会保留提交的字符串。

查询字符串和表单中的类型化列表接受不连续的数字键。例如，`items[10]=pen&items[2]=paper` 解码为 `["paper", "pen"]`。请使用 `0` 和 `2` 这类规范的非负整数键。如果键 `10` 的值未通过验证，错误使用提交时的路径 `items.10`。映射字段保留其键。

稀疏列表解码失败时，后续诊断按数字键顺序从失败项开始。之前已经成功解码的元素不会再次占用诊断预算。

JSON 中的类型化列表也接受使用这类键的对象。例如，`{"items":{"10":"pen","2":"paper"}}` 按与表单相同的顺序解码列表。类型化映射仍接收 `"10"` 和 `"2"` 两个键。

域名可以带一个末尾的 DNS 根点，例如 `https://example.test./`。前导点和连续的点会产生空域名标签，校验会拒绝这类地址。

使用 `str::Uuid`、`str::Ulid` 或标准库的 IP 地址类型可以接收解析后的值，并自动应用对应的格式规则。

ULID 验证检查规范化前的提交文本。即使字段类型是 `str::Ulid`，首字符也必须是 `0` 到 `7` 之间的数字。

```rust
use std::net::Ipv6Addr;

use openrust::str::{Ulid, Uuid};

#[openrust::input]
#[validate(anyone)]
struct RegisterDevice {
    #[validate(required, uuid(7))]
    device_id: Uuid,
    key: Ulid,
    address: Ipv6Addr,
    #[validate(url("https"))]
    callback: String,
    #[validate(regex(r"\A[A-Z]{3}-[0-9]{4}\z"))]
    code: String,
}
```

### 类型化输入的邮件地址 {#typed-email-addresses}

在类型化输入上用 `#[validate(email)]` 检查邮件地址语法。它支持国际化域名和本地部分，拒绝无引号本地部分中的注释，并检查 UTF-8 本地部分和地址总长度。规则集中的同等检查用 `Rule::email_address()`，单独检查字符串用 `validation::valid_email`。需要 RFC 警告处理、DNS 或防欺骗时使用可配置的邮件规则。

```rust
#[openrust::input]
#[validate(anyone)]
struct Subscribe {
    #[validate(required, email)]
    email: String,
}
```

### 类型化输入的数据库规则 {#typed-database-rules}

用 `exists` 和 `unique` 在默认连接的表中检查提交值。省略列名时使用 Rust 字段名，兼容请求的 Serde 名或别名。`filter` 可用查询构造器条件限制参与检查的行。用 `each(...)` 检查每个列表项；提交量不受限制时同时使用 `bail` 和数量上限。

```rust
use openrust::database::query::Conditions;

fn active() -> Conditions {
    Conditions::default().r#where("active", "=", 1)
}

#[openrust::input]
#[validate(anyone)]
struct StorePost {
    #[serde(rename = "categoryId", alias = "category")]
    #[validate(required, exists("validation_categories", filter = active()))]
    category_id: u32,
    #[validate(required, unique("validation_posts", "headline", filter = active()))]
    title: String,
    #[validate(bail, max_items(20), each(exists("validation_categories", "category_id")))]
    tags: Vec<u32>,
}
```

#### 查询模型声明的列 {#typed-model-columns}

在 Eloquent 模型上声明 `Column<Model, ValueType>`，即可在 `exists` 或 `unique` 中使用它。规则读取模型的表和连接。编译器核对 Rust 字段类型，支持集合成员和兼容的数值类型。示例中的 `Category` 已实现 `Model`。

```rust
use openrust::database::{eloquent::Column, query::Conditions};

impl Category {
    const ID: Column<Self, i64> = Column::new("id");
    const LABEL: Column<Self, String> = Column::new("label");
}

#[openrust::input]
#[validate(anyone)]
struct ModelLookup {
    #[serde(alias = "selected")]
    #[validate(exists(Category::ID, filter = Conditions::default().r#where("active", "=", 1)))]
    category_id: Option<u32>,
    #[validate(required, unique(Category::LABEL).message("Choose another :attribute."))]
    label: String,
    #[validate(bail, max_items(4), each(exists(Category::ID)))]
    tags: Vec<i32>,
}
```

使用 `Rule::exists` 和 `Rule::unique` 查询模型列。默认连接上的指定表可使用 `Rule::exists_in::<T>` 和 `Rule::unique_in::<T>` 按 Rust 类型读取标量。已有的两参数 `Rule::unique_named(table, column)` 和 `Rule::exists_named(table, column)` 可继续用于动态规则。

```rust
use openrust::validation::{DatabaseRules, Rule, Rules};

fn category_rules() -> Rules {
    Rules::new()
        .field("model", [Rule::exists(Category::ID).message("No model matches :attribute.")])
        .field("unique", [Rule::unique(Category::LABEL).message(":Attribute is already used here.")])
        .field("default", [Rule::exists_in::<u32>("typed_default_categories", "id")])
}
```

两个构造器都支持 `.message(...)` 覆盖查询无匹配或重复时的提示。输入类型错误沿用自身的提示。

使用 `.filter(col("active").eq(1))` 将查询限定为符合条件的记录。多个过滤条件必须同时匹配，可用 `None::<Conditions>` 省略可选条件。

#### 排除正在更新的那一行 {#unique-ignore-row}

用 `ignore = user` 允许已登录用户保留当前邮箱。验证器使用当前认证守卫，访客会检查所有行。用 `user("external_key")` 可将同一个认证标识与另一列比较。写入操作仍需单独授权。

```rust
#[openrust::input]
#[validate(anyone)]
struct UserEmail {
    #[validate(required, unique("validation_exclusion_users", "email", ignore = user))]
    email: String,
}
```

类型化模型列可用 `ignore = route("team")`。验证器与 `Bound<Team>` 共享路由模型查找，支持按 slug 绑定，最终按模型主键比较。模型缺失返回路由的 404。使用表名时写明模型类型 `route::<Team>("team")`。

```rust
#[openrust::input]
#[validate(anyone)]
struct TeamEdit {
    #[validate(required, unique(Team::LABEL, ignore = route("team")))]
    label: String,
}
```

程序化规则提供 `ignore_user()`、`ignore_route::<Team>("team")` 和 `ignore_column("external_key")`。显式标识使用 `ignore(id)`，默认列为 `id`。可通过 `ignore_column` 指定其他列，传入 `None::<i64>` 表示不排除任何记录。

`ignore_user()` 优先使用请求守卫的身份，其 ID 必须能序列化为字符串或数字。请求用户与已配置的会话用户属于同一模型类型时，使用该模型的认证标识列；否则使用 `id`。显式指定的 `ignore_column()` 始终优先。

#### 按绑定的路由模型过滤 {#database-route-filters}

数据库规则可以使用当前路由已绑定模型的主键。在 `filter` 中写 `route::<Team>("team")`，并指定模型类型和参数名。模型列可以用 `eq`、可空列可以用 `is_null` 构造条件。用 `&`、`|` 和 `!` 组合条件。指定表名时可通过 `database::query::col` 构造相同条件。

```rust
#[openrust::input]
#[validate(anyone)]
struct AssignLabels {
    #[validate(
        bail,
        max_items(4),
        each(exists(
            Label::ID,
            filter = Label::TEAM_ID.eq(route::<Team>("team"))
                & Label::ARCHIVED_AT.is_null()
                & (Label::ACTIVE.eq(true) | !Label::HIDDEN.eq(true))
        ))
    )]
    labels: Vec<i64>,
}
```

团队缺失返回 HTTP 404。验证规则和处理器共享同一个路由绑定。程序化规则可用 `filter_with_request` 从请求取得模型查找 Future，再将它移入过滤器的 Future。

```rust
use openrust::{
    database::query::col,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::{DatabaseRules, Rule, RuleSet, Rules},
};

fn unique_label_name(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = Rules::new().field(
            "name",
            [
                Rule::unique(Label::NAME).filter_with_request(|request| {
                    let team = request.model::<Team>("team");
                    Box::pin(async move {
                        let team = team.await?;
                        let id = team.get_key().cloned().ok_or(HttpError::NotFound)?;
                        Ok(col("team_id").eq(id))
                    })
                }),
            ],
        );
        request.validate(RuleSet::try_from(rules)?).await?;
        Response::json(StatusCode::OK, json!({"verified":true}))
    })
}
```

### 字段存在与接受确认 {#typed-presence-rules}

`required` 要求提交非空值，整数可以为零，布尔值可以为 false。`present` 要求提交键，`missing` 要求省略键，`filled` 要求已经提交的可选键有值。`prohibited` 只接受空值或省略。`accepted` 和 `declined` 校验复选框。HTML 表单会省略未选中的复选框，可用 Serde 默认值接收可选布尔字段。

```rust
#[openrust::input]
#[validate(anyone)]
struct RegisterTerms {
    #[serde(default)]
    #[validate(accepted)]
    terms: bool,
    #[serde(default)]
    newsletter: bool,
    #[validate(present)]
    memo: Option<String>,
    #[validate(filled)]
    nickname: Option<String>,
}
```

### 引用其他字段 {#typed-rule-field-references}

在比较规则中可写 Rust 字段名或点号连接的 Rust 字段路径。输入宏检查完整的 Rust 字段名，包括开头的下划线，并解析为 Serde 名称。带引号的字符串直接表示序列化路径。列表中的每个对象分别解析自己的引用。

```rust
#[openrust::input]
#[serde(rename_all = "camelCase")]
#[validate(anyone)]
struct QuantityRange {
    #[serde(rename = "minUnits")]
    _min_units: u64,
    #[validate(gte(_min_units))]
    max_units: u64,
}
```

### 声明式条件规则 {#declared-conditional-rules}

条件不成立时允许缺省的字段用 `Option<T>`。引用采用 Rust 字段名，支持嵌套字段和 Serde 改名。列表中的每个对象各自检查同对象字段。

```rust
#[openrust::input]
#[serde(rename_all = "camelCase")]
#[validate(anyone)]
struct StoreShipment {
    delivery_mode: String,
    #[validate(required_if(delivery_mode, "ship"))]
    address: Option<String>,
    #[validate(prohibited_if(delivery_mode, "ship"))]
    pickup_notes: Option<String>,
}
```

`required_with` 和 `required_with_all` 分别检查任一或全部引用字段是否有值。`required_without` 和 `required_without_all` 检查空值。`present_*` 和 `missing_*` 判断请求有没有提交对应的键，显式 null 也算提交。当前字段有值时，`prohibits` 要求引用的字段均为空。

文本比较区分大小写。布尔值和数值也匹配等价的请求文本，例如 `"on"` 匹配 `true`，`"2"` 匹配 `2`。依赖其他字段的复选框状态时，使用 `required_if_accepted`、`required_if_declined`、`prohibited_if_accepted` 或 `prohibited_if_declined`。`accepted_if` 和 `declined_if` 则检查当前字段的复选框值。

### 已解码字段的条件比较 {#decoded-conditional-rules}

用 Rust 字段名引用浮点数、日期或时间字段时，按解码后的类型比较。读数转为 `f32` 后等于 `0.3` 时，必须填写 `reading_note`。`2025-01-01T12:00:00Z` 与规则中的偏移时间表示同一时刻，因此必须填写 `time_note`。

```rust
use openrust::time::Timestamp;

#[openrust::input]
#[validate(anyone)]
struct SensorReading {
    reading: f32,
    observed: Timestamp,
    #[validate(required_if(reading, 0.3))]
    reading_note: Option<String>,
    #[validate(required_if(observed, "2025-01-01T07:00:00-05:00"))]
    time_note: Option<String>,
}
```

加引号的字段路径使用序列化后的字段名和原始值比较规则。

### 类型化集合的条件比较 {#aggregate-conditional-rules}

列表按顺序比较元素。集合按成员比较，忽略顺序和重复值。映射比较键及各键对应的解码值。下例中，`[2, 3]` 和 `[3, 2, 3]` 都要求填写 `reason`。

```rust
use std::collections::BTreeSet;

#[openrust::input]
#[validate(anyone)]
struct ShipmentGroups {
    groups: BTreeSet<u32>,
    #[validate(required_if(groups, [3, 2]))]
    reason: Option<String>,
}
```

### 类型化结构体的条件 {#struct-conditional-rules}

类型化结构体按序列化名称和已解码类型比较声明字段，忽略比较对象中结构体未声明的键。比较对象省略的键按 null 处理。本例提交读数 `0.3000000005` 且没有偏移量时，必须填写 `notes`。加引号的字段路径仍比较完整对象。

Serde 默认值即使没有提交，也参与类型化比较。本例省略 `revision` 时解码为 `1`。请求正文的字段存在检查仍按实际提交判断。

```rust
use serde_json::json;

#[openrust::input]
struct Reading {
    #[serde(alias = "sample")]
    value: f32,
    offset: Option<i32>,
    #[serde(default = "standard_revision")]
    revision: u32,
}

fn standard_revision() -> u32 {
    1
}

#[openrust::input]
#[validate(anyone)]
struct Calibrate {
    readings: Vec<Reading>,
    #[validate(required_if(readings, json!([{"value":0.3,"revision":1,"source":"lab"}])))]
    notes: Option<String>,
}
```

### JSON 值的条件比较 {#json-conditional-rules}

对派生了 `database::Json` 的类型，条件规则比较字段解码后重新序列化得到的完整 JSON 值。比较对象和数组时保留成员类型。标量条件沿用通常的布尔和数值转换。本例提交 `{"locale":"fr"}` 或使用 Serde 别名提交 `{"language":"fr"}`，都必须填写 `confirm`。

```rust
use openrust::database;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Deserialize, Serialize, database::Json)]
struct Preferences {
    #[serde(alias = "language")]
    locale: String,
}

#[openrust::input]
struct Profile {
    preferences: Preferences,
    #[validate(required_if(preferences, json!({"locale":"fr"})))]
    confirm: Option<String>,
}
```

### 程序化条件规则 {#programmatic-conditional-rules}

以 `_value` 结尾的条件构造器接收字段路径和一个类型化比较值。嵌套字段从所属对象查找依赖。字符串区分大小写。数组和对象按完整值比较。

```rust
use openrust::validation::{Rule, Rules, ValidationResult};
use serde_json::{Map, Value};

async fn validate_shipment(input: &Map<String, Value>) -> ValidationResult<()> {
    Rules::new()
        .field("address", [Rule::required_if_value("delivery", "ship")])
        .field("signature", [Rule::required_if_value("registered", true)])
        .field("pickup_code", [Rule::prohibited_unless_value("delivery", "pickup")])
        .validate(input)
        .await
}
```

依赖另一个输入字段时使用 `required_if_value`。已有的 `required_if` 接收布尔值或回调。依赖字段未提交时，`required_if_value` 跳过。其他类型化条件比较 null 时，也匹配缺失的依赖字段。用 `RuleValue::try_from` 转换 `i128` 和 `u128`。超出验证器精确表示范围的 JSON 整数会被拒绝。

对于 `i64` 和 `u64` 字段，`required_if` 在 JSON 和表单中都能区分最大值与相邻的较小整数，也能区分 `i64::MIN` 和 `i64::MIN + 1`。越界整数会按提交的字段名返回 422，不会触发依赖字段的必填错误。

`f32` 和 `f64` 字段只接受有限值。语法正确但超出字段范围的 JSON 数字（如 `f32` 的 `1e39` 或 `f64` 的 `1e309`）按提交字段返回 422。表单中的 `NaN` 和 `inf` 也返回 422。JSON 语法错误（如 `1e+`）返回 400。

列表以 `rows` 提交时，`Valid<T>` 和 `Json<T>` 使用提交的字段名和原始下标报告错误，例如 `rows.0.wire` 和 `rows.2.wide`。中间的有效项不会改变错误下标。

## 验证传入请求 {#validating-incoming-requests}

在处理器中直接调用 `request.validate(rules).await?`。它使用应用验证器和当前请求，只返回通过验证的输入。失败走正常的 JSON 422 或 Web 重定向／Session 错误管线。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::RuleSet,
};

fn store(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::parse([("title", "required|string|max:255")])?;
        let data = request.validate(rules).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}
```

用 `request.validate_with_bag("post", rules).await?` 选择具名错误包。Request 门面转发到同一实例方法。在验证中间件中，Precognition 会按 `Precognition-Validate-Only` 筛选字段，并在预验证成功时提前返回，后续业务逻辑不会执行。普通路由动作不参与预验证执行；需要预验证时使用 Form Request 或验证中间件。

## 数据库验证规则 {#database-validation-rules}

用 `exists:table,column` 要求存在匹配行，用 `unique:table,column` 拒绝已有值。省略列名时使用字段名，在表名前加 `connection.` 可指定具名连接。两条规则都使用写连接。数组形式的 `exists` 用一次查询检查所有不同的值是否存在。

字符串规则的参数值含逗号时，用双引号包住该值，如 `exists:directory.references,reference,namespace,"team,west"`。用于排除记录的文本 ID 如 `001` 会保留前导零。数组存在性验证按标量字符串形式统计不同输入。

```rust
use openrust::validation::{Rule, RuleSet, ValidationResult};

fn account_rules() -> ValidationResult<RuleSet> {
    RuleSet::parse([
        ("account_id", "required|integer|exists:directory.accounts"),
        ("ref", r#"exists:directory.references,reference,namespace,"team,west""#),
    ])?
        .field("email", [
            Rule::unique_named("directory.accounts", Some("email"))
                .without_trashed(None)
                .into(),
        ])
}
```

流式规则支持附加查询条件和软删除筛选。更新记录时，用 `ignore` 传入可信的记录标识，或把应用已解析并授权的模型传给 `ignore_model`。并发写入的唯一性由数据库唯一约束保证。

`r#where` 接收字段或 `DatabaseWhere::callback`，以及单个或数组类型化绑定值。数组转为 `where_in`；`where_not` 的数组转为 `where_not_in`，包含空数组。回调或空值约束显式传入 `Value::Null`：Rust 无法重载方法参数数量或省略普通参数。回调复用原嵌套查询条件，显式空值占位不增加 SQL 条件。使用示例前需配置名为 `directory` 的数据库连接。

```rust
use openrust::{database::Value, validation::{Rule, RuleSet, ValidationResult, rules::DatabaseWhere}};
fn directory_rules() -> ValidationResult<RuleSet> {
    RuleSet::new()
        .field("id", [Rule::exists_named("directory.accounts", Some("account_id"))
            .r#where(DatabaseWhere::callback(|query| query.r#where("tenant", "=", 7).or_where("tenant", "=", 8)), Value::Null)
            .where_null("deleted_at").into()])?
        .field("email", [Rule::unique_named("directory.accounts", Some("email"))
            .r#where("tenant", [7, 8]).where_null("deleted_at").into()])
}
```

## 表单请求验证 {#form-request-validation}

### 创建表单请求 {#creating-form-requests}

```sh
./artisan make:request StoreArticleRequest
./artisan make:request Admin/StoreArticleRequest
```

命令创建 `app/http/requests/store_article_request.rs`，嵌套名称写入 `admin/` 子模块。生成类型实现 `FormRequest`、派生 `Default`，并提供 `authorize` 和 `rules`。默认拒绝授权，使用前须明确编写授权逻辑；规则初始为空，由应用声明字段。

在 `app/http/mod.rs` 声明 `pub(crate) mod requests;`，并在 `app/http/requests/mod.rs` 声明生成文件模块，例如 `pub(crate) mod store_article_request;`。Rust 需要编译期模块声明；生成器保留已有模块文件。之后以 `ValidatedFormRequest<StoreArticleRequest>` 作为动作的类型化参数。

`-f`／`--force` 覆盖已有文件；不加选项重复生成会报告冲突、保留内容并退出 0，与通用生成器契约一致；无效名称或写入错误退出 1。`./artisan stub:publish` 发布 `stubs/request.rs.stub`，修改后用于后续生成。嵌套名称接受 `/` 或 `\`，也支持 `App/Http/Requests/StoreArticleRequest`。

把 `ValidatedFormRequest<F>` 声明为 action 的类型参数。路由在调用 action 前创建表单请求，依次准备输入、授权、验证并调用 `passed_validation`。授权拒绝返回 HTTP 403。

```rust
use openrust::{
    foundation::http::{FormRequest, ValidatedFormRequest},
    http::{HttpError, Response, StatusCode},
    routing::RoutingError,
    support::facades::Route,
    validation::{RuleSet, ValidationResult},
};

#[derive(Default)]
struct StoreUser;

impl FormRequest for StoreUser {
    fn rules(&self) -> ValidationResult<RuleSet> {
        RuleSet::parse([("name", "required|string")])
    }
}

async fn store(form: ValidatedFormRequest<StoreUser>) -> Result<Response, HttpError> {
    Response::json(StatusCode::OK, form.validated().all())
}

fn register() -> Result<(), RoutingError> {
    Route::post("/users", store)?;
    Ok(())
}
```

表单请求实现 `Default` 用于构造。需要构造依赖时，可在容器中为表单类型注册瞬态绑定。普通控制器方法用 `ControllerDispatcher::with_form_request`，资源控制器用 `ResourceController::action_with_form_request`。两种控制器都可接收原始请求及其路由参数。需要显式验证时调用 `validate_resolved`。

## 文件验证 {#validating-files}

手动验证 multipart 时使用 `Data::from_request`。FormRequest 会自动包含上传文件。通过 `validated.file` 读取已验证的文件，支持 `attachments.0` 等点路径。JSON 视图中的文件位置表示为 null。

### 类型化 multipart 字段 {#typed-multipart-fields}

上传字段可以声明为 `UploadedFile`、`Option<UploadedFile>` 或 `Vec<UploadedFile>`。`Valid<T>` 执行规则后把实际上传文件交给处理器。`Request::parse` 可以只解码文件及其他字段。上传内容来自 multipart 文件分段，支持字段别名。

```rust
use openrust::http::UploadedFile;

#[openrust::input]
#[validate(anyone)]
struct UploadProfile {
    #[validate(required, image, max_kilobytes(2048))]
    avatar: UploadedFile,
    #[serde(alias = "document")]
    #[validate(mimes("pdf"), max_kilobytes(10240))]
    resume: Option<UploadedFile>,
    #[validate(file, min_items(1), mimes("image/*"))]
    photos: Vec<UploadedFile>,
}
```

文件规则也接受列表和有键的集合。每个成员都须是文件且通过规则，空集合校验失败。文件数量用 `min_items` 和 `max_items` 限制。

| 属性 | 检查内容 |
| --- | --- |
| `file` | 上传文件 |
| `image` | JPEG、PNG、GIF、BMP 或 WebP 的内容签名 |
| `mimes("pdf", "video/*")` | 按扩展名、MIME 类型或 MIME 类别匹配内容签名 |
| `extensions("csv")` | 客户端文件名的扩展名，忽略大小写 |
| `min_kilobytes(10)` | 文件至少有 10 × 1,024 字节 |
| `max_kilobytes(2048)` | 文件最多有 2,048 × 1,024 字节 |

改文件名或提交其他 MIME 头不会改变内容检查结果。`image` 属性排除 SVG。CSV 和普通文本没有受支持的内容签名。可用 `extensions("csv")` 检查提交的文件名，并另行验证内容。

程序化规则使用 `Rule::uploaded_file()` 直接得到 `Rule`。`Rule::file()` 继续返回可配置的 `File` 构造器。

```rust
use openrust::validation::{Rule, Rules};

fn attachment_rules() -> Rules {
    Rules::new().field("attachment", [
        Rule::required(),
        Rule::uploaded_file(),
        Rule::mimes(["pdf", "image/*"]),
        Rule::max_kilobytes(5120),
    ])
}
```

也可以验证已构造的输入。调用 `Validate::validate()` 会检查 Rust 值持有的文件，包括嵌套字段。这会运行声明的规则，不触发 HTTP 请求授权。

```rust
use openrust::validation::{Validate, ValidationError};

async fn validate_profile(profile: &UploadProfile) -> Result<(), ValidationError> {
    profile.validate().await
}
```

### 字符串规则与文件构造器

`mimes` 和 `mimetypes` 从文件内容推断类型，`extensions` 检查客户端文件名的扩展名。内容和扩展名都有要求时可同时使用。用 `image:allow_svg` 或 `File::image(true)` 接受 SVG。`size`、`min`、`max` 和 `between` 以 KiB 计量文件大小，每 KiB 为 1,024 字节。

内容检测将 JSON 对象和数组识别为 `application/json`，将 CSV 内容识别为纯文本，将空上传识别为 `application/x-empty`。需要检查客户端文件名的 CSV 扩展名时，使用 `extensions:csv`。

用 `dimensions` 限制宽、高或宽高比。比例可写成小数或 `16/9` 这样的分数。图片规则允许的 SVG 会跳过位图尺寸约束。用 `encoding:UTF-8` 或 `File::default().encoding("UTF-8")` 检查文件字节。可使用 UTF-8、ASCII、UTF-16、UTF-32、SJIS、CP932 和 EUC-CN 等受支持的编码名称。Windows Shift-JIS 扩展使用 CP932 或 SJIS-win。

单字节文件可用 `encoding:CP850` 或 `File::default().encoding("ArmSCII-8")` 校验。CP850 接受所有字节。ArmSCII-8 以及存在未定义位置的 Windows 和 ISO 编码按 PHP mbstring 的字表拒绝这些字节。编码校验保留上传文件原始字节。

验证东亚双字节文件时，请选择文件实际使用的编码。`encoding:BIG-5` 和 `encoding:EUC-KR` 检查标准字节范围，对应的 Windows 扩展可用 `File::default().encoding("CP950")` 或 `File::default().encoding("UHC")`。各编码按 PHP mbstring 的字表拒绝不完整字节对和未分配位置。

`encoding:EUC-CN` 校验该编码已分配的双字节位置，`encoding:CP936` 校验 Windows 的字节范围。`encoding:GB18030` 和 `File::default().encoding("GB18030-2022")` 都遵循 PHP mbstring，接受相同的双字节及四字节序列。

日文 EUC 文件可按实际字表使用 `encoding:EUC-JP` 或 `encoding:eucJP-win`。Fluent 文件规则也支持 `File::default().encoding("CP51932")` 和 `File::default().encoding("EUC-JP-2004")`。各变体已分配的双字节和三字节位置按 PHP mbstring 校验。

Shift-JIS 文件校验还支持 `SJIS-mac`、`SJIS-2004`、`SJIS-Mobile#DOCOMO`、`SJIS-Mobile#KDDI` 和 `SJIS-Mobile#SOFTBANK`。按实际编码选择规则，例如 `encoding:SJIS-mac` 或 `File::default().encoding("SJIS-Mobile#SOFTBANK")`。SoftBank 变体也会验证旧式表情转义序列。

`encoding:ISO-2022-JP` 和 `encoding:JIS` 校验日文转义序列，并要求输入结束前切回 ASCII。文件规则也支持 `ISO-2022-JP-MS`、`ISO-2022-JP-2004`、`ISO-2022-JP-MOBILE#KDDI` 及 `CP50220` 至 `CP50222`，各变体按 PHP mbstring 校验字表和结束状态。

HZ、EUC-TW 和 ISO-2022-KR 文件可用 `encoding:HZ`、`File::default().encoding("EUC-TW")` 或 `encoding:ISO-2022-KR` 校验。HZ 和 ISO-2022-KR 的转义与移位遵循 PHP mbstring，EUC-TW 检查 CNS 11643 第 1、2、14 平面的已分配位置。

四种移动版 UTF-8 按标准 UTF-8 校验字节。可用 `encoding:UTF-8-Mobile#DOCOMO` 或 `File::default().encoding("UTF-8-Mobile#SOFTBANK")`，另外两个名称为 `UTF-8-Mobile#KDDI-A` 和 `UTF-8-Mobile#KDDI-B`。校验保留原始字节中的私用区字符。

TIFF 和 ICO 上传可以使用 `file` 和 `dimensions:width=100,height=100` 一起验证。TIFF 从第一个图像目录取尺寸，ICO 从位深最高的条目取尺寸，位深相同时取最后一个。尺寸校验只读取元数据。`image` 规则排除 TIFF 和 ICO。

PSD 和 JPEG 2000 上传也可以使用这组规则。JP2 从第一个根级码流读取尺寸，裸 JPEG 2000 码流从 SIZ 标记读取尺寸。`image` 规则也排除这两种格式。

相同的元数据校验也支持 IFF 位图、WBMP、XBM，以及未压缩或使用 zlib 压缩的 SWF。SWF 的尺寸来自舞台矩形。

```rust
use openrust::{
    contracts::validation::Validator as _,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::Validator,
    validation::{Data, Rule, RuleSet, rules::File},
};

fn upload(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let data = Data::from_request(request).await?;
        let rules = RuleSet::new().field("image", [
            Rule::required(),
            File::image(false)
                .dimensions(Rule::dimensions().min_width(256).ratio("1/1"))
                .max("2mb")
                .into(),
        ])?;
        let validated = Validator::make(data, rules)?.validate().await?;
        let size = validated.file("image").map(|file| file.get_size());
        Response::json(StatusCode::OK, serde_json::json!({ "size": size }))
    })
}
```

### 传输编码 {#transfer-encoding}

用 `base64` 验证规范的 Base64 字符串。上传文件的 `encoding:BASE64` 按 PHP mbstring 检查字符表，允许 `=`、空格、制表符及 CR/LF 出现在任意位置。`Quoted-Printable`、`HTML-ENTITIES` 和 `UUENCODE` 的 mbstring 兼容检查接受任意字节。

```rust
use openrust::validation::{Rule, RuleSet, ValidationResult, rules::File};

fn transfer_rules() -> ValidationResult<RuleSet> {
    RuleSet::parse([("value", "required|base64")])?
        .field("upload", [Rule::required(), File::default().encoding("BASE64").into()])
}
```

### UTF-7 与 UTF7-IMAP {#utf7-encoding}

用 `UTF-7` 检查标准 UTF-7，用 `UTF7-IMAP` 检查 IMAP 的变体。两者都会检查移位段中的 UTF-16 码元，拒绝错误的代理对和非零填充位。UTF7-IMAP 的每个移位段都须以 `-` 结束。

```rust
use openrust::validation::{RuleSet, ValidationResult};

fn mailbox_rules() -> ValidationResult<RuleSet> {
    RuleSet::parse([
        ("subject", "required|string|encoding:UTF-7"),
        ("folder", "required|string|encoding:UTF7-IMAP"),
    ])
}
```

## 验证错误响应格式

请求期望 JSON 时，验证失败返回 HTTP 422，正文包含 `message` 和按字段索引的 `errors`。展开后的字段用点路径表示，例如 `users.0.email`。可在当前语言的 `lang/<locale>/validation.json` 中覆盖规则消息和字段名称。

规则路径中的字面点号、星号和反斜杠须以反斜杠转义。完整路径连同分隔符和转义字符最多占 1,024 个 UTF-8 字节，通配符展开后的路径同样受此限制。

自动验证和类型化解码累计达到 1,000 个失败字段，或字段键与消息累计达到 256 KiB 的 UTF-8 字节时，停止追加错误。达到或超过字节阈值的那条错误会保留，第一条错误也适用。

## 显示验证错误

启用会话的 Web 路由验证失败时，会重定向回表单，并把错误和提交的输入闪存到下一次请求。Blade 视图通过 `$errors` 取得当前请求的错误包。可用 `request.old(Some("profile.name"))` 回填字段。

重定向依次使用显式配置的目标、同源 Referer、会话保存的上一页。上一页的查询字符串会保留。没有可用目标时重定向到 `/`。

### 命名错误包

在验证器上调用 `validate_with_bag("profile")`，或覆盖 `FormRequest::error_bag`，即可指定错误包。在 Blade 中，`$errors->profile->name` 选择该包内 name 字段的消息。

### 排除敏感输入

密码字段会从旧输入中排除。可在 `with_exceptions` 中用 `dont_flash` 注册额外路径。

```rust
use openrust::foundation::configuration::Exceptions;

fn configure(exceptions: &mut Exceptions) {
    exceptions.dont_flash(["profile.secret"]);
}
```
## 标准规则与验证钩子

规则解析支持 `numeric`、`date`、`in:a,b`、`regex:/pattern/u`、`required_if:field,value`、`exclude_if:field,value`、`accepted`、`url`、`uuid`、`array:key1,key2`。`array:key1,key2` 拒绝清单外的键；`in` 与 `array` 组合时逐项检查数组。被排除的字段及上传文件不会出现在已验证数据中，规则按声明顺序执行。

默认 `integer` 遵循 PHP 整数验证，包含部分整数值浮点数和 `true`；`integer:strict` 只接受 JSON 整数，`boolean:strict` 只接受 JSON 布尔值。数值大小规则支持负数和小数阈值，使用十进制比较，避免浮点舍入。科学计数法指数超出 -1000 至 1000 时返回执行错误。

尺寸规则只在声明 `numeric`、`integer` 或 `decimal` 时比较数值；其余字符串按字符数、数组按项数、上传文件按 KB 计算。错误消息类型由声明的规则决定，优先级为数值、array/list、文件、字符串。布尔值和 null 使用标量文本长度；浮点数在比较前沿用 14 位有效数字的标量转换。验证结果保留原输入类型。

浮点数先按 PHP 默认的 14 位有效数字转为文本，例如浮点值 `1e13` 通过、`1e14` 不通过，而整数值 `100000000000000` 通过。`regex` 只接受字符串或数值；布尔值与未声明 `nullable` 的 `null` 不通过。

正则包含 `|` 时，使用 `RuleSet::field` 的规则数组并通过 `Rule::parse` 解析，避免被当成规则分隔符。支持 PCRE2 修饰符 `i m s x u A U J n D S X r`；`D` 使 `$` 仅匹配输入末尾，多行模式下遵循 PCRE2 原生语义。`S` 接受但不额外 study，`X` 沿用 PCRE2 已有的严格转义检查，`r` 限制 ASCII 与非 ASCII 字符间的大小写折叠。忽略模式开头的 ASCII 空白和修饰符间的空格／换行；未知修饰符（含修饰符间的制表符）返回 `InvalidRule`。

`Validator::after` 在规则检查后运行，可追加错误。`sometimes` 按条件追加规则，通配符回调收到所在父项。`stop_on_first_failure(true)` 在不同字段间停止检查，`bail` 只停止当前字段。`safe()` 必须在验证成功后调用，只暴露已验证的数据。

FormRequest 顺序为 `prepare_for_validation`、`authorize`、`with_validator`、验证和 `after`、`passed_validation`。授权或验证失败不会执行业务方法。携带 `Precognition-Validate-Only` 的预验证成功后不调用 `passed_validation`；未带该头时可能先调用，再短路业务方法。验证器按请求隔离。

## 使用验证后的数据 {#working-with-validated-input}

`Validator::safe()` 在验证成功后返回 `support::ValidatedInput`；`ValidatedFormRequest::safe()` 借用已验证的结果。`only`、`except` 按具体嵌套路径筛选，`merge` 返回新结果，`collect` 返回已有的 `Collection<RequestValue>`。原数据保持不变，借用和拥有式迭代均提供顶层键值对。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::RuleSet,
};
use serde_json::json;

fn store_safe(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let input = request.validate(RuleSet::parse([
            ("name", "required|string"),
            ("email", "required|email"),
        ])?).await?;
        let selected = input.only(&["name", "email"])?;
        let without_email = input.except(&["email"])?;
        let merged = input.merge(json!({"role": "reader"}))?;
        let collection = input.collect();
        Response::json(StatusCode::CREATED, json!({
            "selected": selected,
            "without_email": without_email,
            "merged": merged,
            "collection": collection,
            "name": input["name"],
        }))
    })
}
```

子集保留为类型化的 `ValidatedInput`，而不是无类型数组，以保留筛选和合并后的上传文件句柄。通过 `file()` 或类型化集合读取文件；JSON 投影将文件表示为 `null`，不公开本地路径。`to_array()` 和索引读取此 JSON 投影。`contracts::support::{ValidatedData, Arrayable, ArrayAccess}` 提供对应泛型契约。手动构造 `ValidatedInput::new` 不执行验证；不可信输入应通过请求或验证器处理。

## 枚举与值列表 {#rule-enum}

`Rule::r#enum::<E>()` 和 `rules::Enum<E>` 通过已有 `BackedEnum` 映射验证应用枚举。`only`、`except` 接收枚举成员；非空 `only` 列表优先。`when`、`unless`、`when_else` 按条件配置同一个规则；Rust 没有可选函数参数，`when_else` 显式传入两个分支。JSON 保持后备标量，不转换成 Rust 枚举对象。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    support::BackedEnum,
    validation::{Rule, RuleSet},
};

#[derive(PartialEq)]
enum ServerStatus { Pending, Active }

impl BackedEnum for ServerStatus {
    type Backing = String;
    fn try_from_backing(value: String) -> Option<Self> {
        match value.as_str() {
            "pending" => Some(Self::Pending),
            "active" => Some(Self::Active),
            _ => None,
        }
    }
}

fn store_status(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rule = Rule::r#enum::<ServerStatus>()
            .when(true, |rule| rule.only([ServerStatus::Active]));
        let data = request.validate(RuleSet::new()
            .field("status", [Rule::required(), rule.into()])?).await?;
        Response::json(StatusCode::CREATED, data)
    })
}

fn store_zone(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let data = request.validate(RuleSet::new()
            .field("zone", [Rule::required(), Rule::r#in(["first-zone", "second-zone"]).into()])?
            .field("topping", [Rule::not_in(["sprinkles", "cherries"]).into()])?).await?;
        Response::json(StatusCode::CREATED, data)
    })
}
```

`Rule::r#in`、`rules::In`、`Rule::not_in`、`rules::NotIn` 保留每个列表成员边界，包括逗号和引号。成员接收 `Into<serde_json::Value>`，复用已有标量转换；列表中的应用枚举显式映射为后备值。`r#` 是 Rust 关键字所需语法，不改变方法名。类型化规则与普通规则放入同一个数组时使用 `.into()`。

## 类型化输入的自定义规则 {#native-custom-rules}

实现 `validation::ValidationRule`，在 `#[validate(...)]` 中引用规则的 Rust 名称即可。也可以在规则集中使用 `Rule::custom(Slug)`。 规则声明可以使用 Rust 表达式，例如 `Slug`、`checks::Slug::new()` 或带泛型参数的构造表达式。逐项规则 `each(...)` 同样支持这些写法。

```rust
use openrust::validation::{Field, RuleError, ValidationRule};

pub struct Slug;

impl ValidationRule for Slug {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        match field.value.and_then(|value| value.as_str()) {
            Some(value) if value.chars().all(|c| c.is_ascii_lowercase() || c == '-') => Ok(()),
            _ => Err(field.reject("The :attribute field must be a slug.")),
        }
    }
}

#[openrust::input]
#[validate(anyone)]
struct StoreArticle {
    #[validate(required, max_length(100), Slug)]
    slug: String,
}
```

`field.value` 读取当前的验证值，上传文件可用 `as_file()` 访问。`field.get("country")` 从同一个对象（包括列表项）读取其他字段，`field.input.get("country")` 从完整输入读取。可通过 `Message::new(template).with("country", country)` 设置自定义占位符，`Slug.message("请选择有效的 :attribute。")` 可以覆盖该字段的提示。`field.label()` 和 `field.other_label("country")` 读取验证器使用的字段标签。

规则可以等待数据库查询并通过 `?` 传播服务错误。`field.reject(...)` 通过模板返回字段错误。`RuleError::invalid(...)` 原样显示文本，保留其中看起来像占位符的内容。前面加 `bail` 时，已有规则失败会跳过后续检查。`implicit()` 返回 `true` 时也检查缺失、空字符串和可空字段里的 null。

### 读取当前请求 {#custom-rule-request}

通过 `Valid<T>`、`ValidRequest<T>` 或 `request.validate(rules)` 执行规则时，可以用 `field.request(rule_name)` 读取请求头和路由元数据。独立验证调用同一规则时返回带规则名称的执行错误。

原生 `Query<T>` 处理器及当前请求的 `Request::query_as` 也可以读取同一请求。请在请求借用释放前等待查询验证完成。单独使用 Axum 抽取器时，规则也可以从无正文的请求视图读取请求头、URI 和请求扩展。

```rust
use openrust::validation::{Field, RuleError, ValidationRule};

struct RequestRegion;

impl ValidationRule for RequestRegion {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let request = field.request("request_region")?;
        let region = request.headers().get("x-region").and_then(|value| value.to_str().ok());
        if region.is_some() && field.value.and_then(|value| value.as_str()) == region {
            Ok(())
        } else {
            Err(field.reject("The region does not match this request."))
        }
    }
}

#[openrust::input]
#[validate(anyone)]
struct RegionalInput {
    #[validate(RequestRegion)]
    region: String,
}

#[openrust::query]
struct RegionalQuery {
    #[validate(RequestRegion)]
    region: String,
}
```

### 规则中的数组、对象和上传文件 {#custom-rule-input-view}

用 `field.input.array(path)` 按数组顺序读取元素，用 `field.input.object(path)` 读取对象的键和值。这两个视图借用已有的上传文件。读取根对象可用 `field.input.fields()`。输入值的 `as_array()` 和 `as_object()` 提供 JSON 视图。

路径可以使用声明的输入名或请求实际提交的别名。相邻字段标签使用同一映射。

`field.submitted_value()` 读取当前字段类型转换前的值。`field.input.submitted()` 按客户端提交时使用的键读取完整输入，包括别名和上传文件。这两个入口读取的是经过请求中间件和输入准备的解析结果。例如表单提交的 `2` 在该视图中仍为字符串，类型化验证值则可以是数字。

用 `InputValue::as_exact_number` 将 JSON 数值读取为 `InputNumber`，再用 `as_str()` 取得含尾零和指数写法的数字文本。类型转换改变当前值时，可从提交字段读取原值。对 `InputValue` 做穷尽匹配时，需要处理 `Number` 分支。

用 `InputValue::get` 按字面键读取对象。`value.get("a.b")` 读取键 `a.b`，而 `value.get("a").and_then(|a| a.get("b"))` 读取嵌套成员。键不存在或值不是对象时返回 `None`。对象内的上传文件和数字原文会保留。穷举匹配时需增加 `InputValue::Container` 分支，也可以改用访问器。

用 `value.at(0)` 读取数组首项。`value.array()` 和 `value.object()` 遍历类型化成员，保留上传文件和数字原文。`as_array()` 和 `as_object()` 返回 JSON 视图。

```rust
use openrust::http::UploadedFile;
use openrust::validation::{Field, InputValue, RuleError, ValidationRule};

struct StartsWithManifest;

impl ValidationRule for StartsWithManifest {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let submitted = field.input.submitted();
        let first = submitted.array("documents")
            .or_else(|| submitted.array("attachments"))
            .and_then(|mut files| files.next());
        if first.and_then(InputValue::as_file)
            .is_some_and(|file| file.get_client_original_name() == "manifest.txt")
        {
            Ok(())
        } else {
            Err(field.reject("Upload manifest.txt as the first attachment."))
        }
    }
}

#[openrust::input]
#[validate(anyone)]
struct Upload {
    #[serde(alias = "documents")]
    #[validate(StartsWithManifest)]
    attachments: Vec<UploadedFile>,
}
```

## 链式规则构建器 {#fluent-rule-builders}

`rules::{StringRule, ArrayRule, Numeric, Date}` 编译到已有规则管线，共用执行顺序、错误消息、通配依赖和验证投影。导入 `RuleBuilder` 后可链式配置字符串和数组，同时保留已有 `Rule::min`、`Rule::max` 构造器；Rust 不允许静态构造器与固有实例方法同名。类型化构建器也可直接通过 `.into()` 传入。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::{Rule, RuleBuilder, RuleSet},
};

fn store_policy(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::new()
            .field("name", [Rule::required(), Rule::string().alpha_dash(true).min(2).max(20)])?
            .field("amount", [Rule::required(), Rule::numeric(false).min(1).max(100).decimal(2, Some(2)).into()])?
            .field("starts_on", [Rule::required(), Rule::date().format("Y-m-d").after("2023-12-31").into()])?
            .field("website", [Rule::required(), Rule::url().protocols(["https"]).into()])?
            .field("id", [Rule::required(), Rule::uuid().version(4).into()])?
            .field("address", [Rule::required(), Rule::ip().version(4)?.into()])?
            .field("zone", [Rule::required(), Rule::timezone(["per_country", "US"]).into()])?;
        Response::json(StatusCode::CREATED, request.validate(rules).await?)
    })
}

fn store_typed(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::validation::rules::{ArrayRule, Numeric, StringRule};
    Box::pin(async move {
        let rules = RuleSet::new()
            .field("name", [StringRule::new().min(2).max(20).into()])?
            .field("profile", [ArrayRule::new(["name", "email"]).min(1).into()])?
            .field("count", [Numeric::new(true).integer(true).min(1).into()])?;
        Response::json(StatusCode::CREATED, request.validate(rules).await?)
    })
}
fn store_condition(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::validation::RuleCondition;
    Box::pin(async move {
        let required = RuleCondition::callback(|data| Ok(data.as_value()["requires_title"] == true));
        let rules = RuleSet::new()
            .field("title", [Rule::required_if(required).into()])?
            .field("metadata", [Rule::when(true, vec![Rule::array()], Vec::new()).into()])?;
        Response::json(StatusCode::CREATED, request.validate(rules).await?)
    })
}

```

`Numeric` 支持小数位、位数、比较、倍数和严格整数检查；小数边界显式使用 `BigDecimal`。`Date` 支持格式、前后／相等、开闭区间及 today／now 快捷方法，复用当前应用时钟和时区。日期参数接收字符串或 `support::Date`，日期对象在添加约束时按当时格式转换。构建器支持 `when`、`unless`、`when_else`。

`rules::{Url, Uuid, IpAddress, Distinct, Timezone}` 实现 `contracts::validation::ParameterizedRule`，自定义实现通过 `Rule::parameterized` 接入。`Rule::distinct().strict().ignore_case()` 配置元素比较。IP 版本接收 4 或 6，其他值返回错误。URL 协议、UUID 版本（含 `nil`／`max`）及 `numeric:strict` 也支持字符串规则。`integer_strict()`、`boolean_strict()` 在保留原零参数构造器的同时提供严格版本。

`Rule::when`、`Rule::unless` 在通配展开前编译选择完整规则列表；`RequiredIf`、`RequiredUnless`、`ExcludeIf`、`ExcludeUnless`、`ProhibitedIf`、`ProhibitedUnless` 等布尔／回调对象按展开后的属性编译。`RuleCondition::lazy` 接收零参数回调，`callback` 接收已有类型化 `Data`。条件在 `set_data`、`set_rules` 后重新运行，不在每次验证时重复执行。

### 命名规则工厂 {#named-rule-factories}

命名工厂和字符串规则使用同一个验证器。`rules::{AcceptedIf, DeclinedIf, MissingIf, MissingUnless, PresentIf, PresentUnless}` 接收字段和单个或列表比较值。`RequiredWith`、`RequiredWithout`、`PresentWith` 等字段列表规则显式接收数组或迭代器；Rust 方法没有可变参数。参数化规则保留逗号和引号边界。`ArrayKeys`、`Contains`、`DoesntContain`、`Regex`、`NotRegex` 也能作为真实类型通过 `.into()` 使用。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::{Rule, RuleBuilder, RuleSet},
};
fn store_factories(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::new()
            .field("username", [Rule::required(), Rule::regex("/^[a-z]+$/").into(), Rule::confirmed().custom_field("confirmation")])?
            .field("terms", [Rule::accepted_if("account_type", ["personal", "business"]).into()])?
            .field("nickname", [Rule::exclude_with("username").into()])?
            .field("email", [Rule::required_without(["phone", "mobile"]).into()])?
            .field("settings", [Rule::present_if("account_type", "business").into()])?
            .field("profile", [Rule::array_keys(["name", "email"]).into()])?
            .field("roles", [Rule::contains(["reader"]).into(), Rule::doesnt_contain(["admin"]).into()])?;
        Response::json(StatusCode::CREATED, request.validate(rules).await?)
    })
}
```

`Confirmed::new().custom_field("confirmation")` 和 `Rule::confirmed().custom_field("confirmation")` 选择自定义确认字段。`CurrentPassword::new().guard("web")` 或 `Rule::current_password(None).guard("web")` 选择具名认证 guard，替换默认选择；需要实际认证 guard 和已配置的哈希器。`Rule::file()` 返回 `File`；`Rule::image_file(false)` 返回 `ImageFile`。ImageFile 复用文件大小、扩展名、编码和尺寸约束；允许 SVG 时显式传入 `true`。

## 接收数据与验证器的规则 {#accessing-additional-data}

实现 `DataAwareRule::set_data` 接收当前类型化 `Data`，包括上传元数据；实现 `ValidatorAwareRule::set_validator` 接收同一个验证器的句柄。分别通过 `Rule::data_aware`、`Rule::validator_aware` 接入，两种 trait 都实现时使用 `Rule::aware`。稳定 Rust 无法动态发现 `dyn ValidationRule` 上的可选 trait，因此由适配器明确选择 setter；`Rule::custom` 保持普通无状态入口。

```rust
use openrust::{
    contracts::validation::{DataAwareRule, ValidationRule, ValidatorAwareRule},
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::{
        Data, Rule, RuleContext, RuleFailure, RuleSet, ValidationError,
        ValidationFuture, ValidationResult, ValidatorHandle,
    },
};
use serde_json::{Value, json};

#[derive(Default)]
struct MatchesConfirmation { expected: Option<Value> }
impl DataAwareRule for MatchesConfirmation {
    fn set_data(&mut self, data: &Data) -> ValidationResult<()> {
        // 只保留当前规则需要的字段，不复制整份输入。
        self.expected = data.as_value().get("confirmation").cloned();
        Ok(())
    }
}
impl ValidationRule for MatchesConfirmation {
    fn validate<'a>(
        &'a self, _: &'a RuleContext<'_>, _: &'a str, value: Option<&'a Value>,
    ) -> ValidationFuture<'a, ValidationResult<Vec<RuleFailure>>> {
        Box::pin(async move {
            Ok(if value == self.expected.as_ref() {
                Vec::new()
            } else {
                vec![RuleFailure::new("validation.confirmed")]
            })
        })
    }
}

#[derive(Default)]
struct NeedsReview { validator: Option<ValidatorHandle> }
impl ValidatorAwareRule for NeedsReview {
    fn set_validator(&mut self, validator: ValidatorHandle) -> ValidationResult<()> {
        self.validator = Some(validator);
        Ok(())
    }
}
impl ValidationRule for NeedsReview {
    fn validate<'a>(
        &'a self, _: &'a RuleContext<'_>, _: &'a str, _: Option<&'a Value>,
    ) -> ValidationFuture<'a, ValidationResult<Vec<RuleFailure>>> {
        Box::pin(async move {
            let validator = self.validator.as_ref().ok_or(ValidationError::NotValidated)?;
            validator.with(|validator| {
                if validator.get_value("review")? == Some(&json!(true)) {
                    validator.errors_mut().add("review", "需要人工复核。");
                }
                Ok(())
            })?;
            Ok(Vec::new())
        })
    }
}

fn store_aware(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::new()
            .field("value", [Rule::required(), Rule::data_aware(MatchesConfirmation::default())])?
            .field("status", [Rule::required(), Rule::validator_aware(NeedsReview::default())])?;
        Response::json(StatusCode::CREATED, request.validate(rules).await?)
    })
}
```

同时实现两个 trait 时，先执行 `set_data`，再执行 `set_validator`，最后运行 `validate`。普通缺失／空串／nullable 跳过也跳过 setter，隐式规则沿用现有调度。setter 使用 `&mut self` 和 `ValidationResult<()>`，失败进入原异常管线。只有同一状态感知规则对象的 setter 与验证期间串行借用，普通规则不加该锁。

`ValidatorHandle::with` 安全读写原验证器的值、消息和错误包，`with_async` 支持异步借用；嵌套冲突借用返回错误，不无限等待。句柄仅在当前规则任务有效，完成或取消后失效，不继承到新建子任务；同一验证器执行期间禁止递归验证。`RuleContext` 和已提供的 `Data` 是不可变快照，修改后应通过句柄读取实时状态。后续规则读取更新后的值，取消时把原验证器恢复给调用方。

`RuleContext::file()` 提供传给规则的原始值所对应的上传文件，即使 setter 已替换该字段也能读取。`context.data` 是 setter 执行后的快照，通过句柄读取验证器实时状态；规范转义路径保留在内部，规则参数接收可显示的属性名。

## 消息包 {#message-bags}

使用 `MessageBag` 收集有序字段错误，`ViewErrorBag` 管理命名包。`add` 去重，`merge(&other)` 保留重复。`first(key, format)` 在没有消息时返回空字符串。`get(key, format)` 返回 `MessageLookup::Exact` 或保留字段名的通配映射；仅在确实需要扁平消息时调用 `into_messages()`。

```rust
use openrust::support::{MessageBag, ViewErrorBag};

let mut messages = MessageBag::new([("email", ["Invalid email"])]);
messages.add_if(true, "name", "Required");
assert_eq!(messages.first(Some("email"), None), "Invalid email");
assert!(messages.has_any(["email", "phone"]));
messages.set_format(":key: :message");
assert_eq!(messages.first(Some("name"), None), "name: Required");
let mut errors = ViewErrorBag::new();
errors.put("profile", messages);
assert_eq!(errors.get_bag("profile").count(), 2);
assert_eq!(errors.count(), 0);
```

命名包计数及转发的只读方法只针对 `default` 包。读取缺失包不会登记它；用 `get_bag_mut` 修改已有包，或用 `put` 添加包。JSON 保存原始消息，不受显示格式影响；反序列化恢复默认格式。消息列表使用连续的 Rust 索引，JSON 选项遵循 Serde，不提供 PHP 数组索引、JSON 位标志或运行期动态方法分派。


## 标量与数字位数规则

使用 `ascii`、`alpha`、`alpha_dash` 和 `alpha_num` 限制字符。三个 alpha 规则接受 `ascii` 参数，默认支持 Unicode 字母和组合标记，后两者还接受数字。`list` 要求从零开始的连续整数键。地址格式使用 `ip`、`ipv4`、`ipv6` 和 `mac_address`；`hex_color` 接受以 `#` 开头的 3、4、6 或 8 位十六进制颜色。

`json` 验证标量中的 JSON 文本，解析器接受少于 128 层的容器嵌套。`digits:n`、`digits_between:min,max`、`min_digits:n` 和 `max_digits:n` 按标量转换后的 ASCII 数字计数，正负号及小数点不能通过数字位数规则。`decimal:n` 或 `decimal:min,max` 检查小数位数，不接受科学计数法。缺少必需参数或边界不是数字时返回 `InvalidRule`。这些规则沿用缺失字段、空白字符串和 `nullable` 行为；必须提供值时同时使用 `required`。

使用 `lowercase`、`uppercase` 检查 Unicode 大小写，不修改输入。`starts_with:a,b`、`ends_with:a,b`、`doesnt_start_with:a,b`、`doesnt_end_with:a,b` 接受字符串和数字，以任一非空参数匹配。`not_regex:/pattern/flags` 拒绝匹配的值，模式语法与 `regex` 相同；非法模式返回 `InvalidRule`。模式含管道字符时，通过 `RuleSet` 传入单独的 `Rule::parse` 结果。

## 字段存在与条件规则

`missing` 要求字段缺失，显式传入 `null` 也算存在。`filled` 允许缺失，但已提供的字段不能是空值。`declined` 接受 `no`、`off`、`0`、整数零、`false` 字符串或布尔假值。`prohibited` 允许缺失和空值，拒绝已填写的值。`same:other` 使用严格相等，`different:other,third` 对每个已提供的关联字段检查严格不等。

条件存在规则包括 `accepted_if`、`declined_if`、`missing_if`、`missing_unless`、`missing_with`、`missing_with_all`、`present_if`、`present_unless`、`present_with`、`present_with_all`。条件必填使用 `required_unless`、`required_with`、`required_with_all`、`required_without`、`required_without_all`、`required_if_accepted`、`required_if_declined`。存在检查把 null 视为存在；必填检查还考虑空字符串和空数组。条件参数中的通配索引按当前字段展开。

`prohibited_if`、`prohibited_unless`、`prohibited_if_accepted`、`prohibited_if_declined` 和 `prohibits` 按条件拒绝已填写的字段。`exclude`、`exclude_unless`、`exclude_with`、`exclude_without` 从验证结果移除匹配字段，并移除子字段错误和上传文件。排除按声明顺序执行，前面的必填失败可能提前停止字段校验。`nullable` 不跳过隐式的存在规则。

## 数组成员与格式规则

`array_keys:a,b` 限制允许的键；`required_array_keys:a,b` 要求全部键存在，`in_array_keys:a,b` 要求至少一个键存在。`contains:a,b` 对每个指定值使用宽松比较；`doesnt_contain:a,b` 以严格比较拒绝列出的字符串。`not_in:a,b` 反转 `in`；同时使用 `array` 时，反转的是整个数组的检查结果。

`in_array:pool.*` 对展开的候选字段使用严格相等检查。`distinct` 在声明的通配字段中拒绝重复值；`strict` 保留标量类型区别，`ignore_case` 对字符串使用 Unicode 正则大小写匹配。`date_format:Y-m-d,Y/m/d` 接受任一给定格式，并检查格式化结果与原输入是否相等，错误消息显示第一个格式。`ulid` 检查 26 个字符及首字符范围。

`multiple_of:0.1` 检查精确十进制余数，除数为零时始终失败。输入或除数的科学计数指数超出 -1000 至 1000 时返回执行错误。可通过 `:unexpected` 定制额外数组键的错误说明；`:Unexpected` 只将整段列表的首字符大写，`:UNEXPECTED` 将全部字母大写。

## 日期、大小与 DNS

`before:other`、`before_or_equal:other`、`after:other`、`after_or_equal:other` 和 `date_equals:other` 将日期与字面量或另一字段比较，使用应用时区和测试时钟。未声明 `date_format` 时按整秒比较，声明格式时纳入微秒。要求输入本身是有效日期时，同时使用 `date` 或 `date_format`。

`gt:other`、`lt:other`、`gte:other` 和 `lte:other` 比较数值、字符串字符数、数组项数或文件千字节数。数值输入也可与字面量阈值比较；字段值应同类型，双方均为数值时可跨数值类型。每条比较规则独立确定数值分类，不改变后续大小规则。

`timezone` 接受内置 IANA 2025b 数据中的精确标识。`timezone:all_with_bc` 包含兼容别名，`timezone:asia` 等参数限制地区，`timezone:per_country,CN` 按国家筛选。标识区分大小写，分组及国家参数不区分大小写。非法分组或国家参数长度返回 `InvalidRule`。

`active_url` 要求主机存在 DNS A 或 AAAA 记录，使用异步 DNS 查询，不因操作系统能解析数字 IP 就判为成功。`validator.set_dns_resolver(resolver)` 接受 Hickory 0.25 解析器，可指定域名服务器、超时及重试策略；DNS 查询失败即验证失败。测试时用 `validator.fake_dns_lookups(true)` 对当前验证器启用仅检查主机名的行为，传入 `false` 恢复实际 DNS 查询。开关按实例隔离，并发验证器互不影响。

## 修改验证器

用 `get_data`、`get_value` 和 `get_rules` 读取输入及展开后的规则。`get_rules` 按声明顺序返回 `(字段路径, 规则)`，路径使用原生转义。`set_value` 更新一个具体路径，拒绝通配符。`set_data` 替换输入，并恢复最近一次 `set_rules` 或工厂创建时的规则。`add_rules` 合并临时规则；`append_rules` 同时将合并后的声明作为下次重置的基准。

`set_custom_messages` 合并消息。`set_attribute_names`、`set_value_names` 替换对应映射；`add_custom_attributes`、`add_custom_values` 按字段合并。`get_localizer`、`set_localizer` 读取或替换错误消息使用的译器。在验证执行之外修改后，会丢弃缓存的成功结果和错误，需要重新执行 `validate().await`，再读取 `validated()` 或 `safe()`。

`get_exception`、`set_exception` 使用类型化函数 `fn(MessageBag, Option<&Localizer>) -> ValidationException`，可定制实际拒绝响应的状态、错误包和重定向。固定返回类型替代运行期异常类名及继承，每个验证器独立保存工厂。

## 注册验证扩展

在服务提供者中用 `Validator::extend` 注册普通规则，`extend_implicit` 注册缺失或空值也必须执行的规则，`extend_dependent` 注册参数引用其他字段的规则。名称可用 `ProjectCode` 或 `project_code`，声明统一使用 `project_code`。工厂创建验证器时复制当前注册项，后续注册不会改变已创建的实例。

```rust
use openrust::support::facades::Validator;

Validator::extend("upper_code", |_, value, _, _| {
    Ok(value.and_then(serde_json::Value::as_str)
        .is_some_and(|value| value.chars().all(|ch| ch.is_ascii_uppercase())))
}, Some(":attribute 必须由大写字母组成。"))?;
```

回调接收字段名、`Option<&Value>`、参数和只读验证器，返回 `ValidationResult<bool>`。普通规则跳过缺失和空字符串；`nullable` 跳过 null，`sometimes` 仍限制缺失字段。隐式规则可检查缺失、空字符串及 null。依赖规则将 `items.*.other` 替换为当前项的具体路径。执行错误通过 `Err` 传播，不当作普通验证失败。异步规则继续使用 `Rule::custom` 和 `ValidationRule`。

用 `Validator::replacer` 注册消息替换回调，参数为消息、字段、规则名、参数列表及只读验证器，返回最终消息。先选择自定义或翻译消息并替换字段名称，再调用替换器；注册替换器后，由它处理 `:min` 等规则参数。`Factory::resolver` 接收并返回拥有的验证器，用于创建时的定制。Rust 使用闭包及显式解析的服务，不支持运行期 `Class@method` 字符串或动态验证器子类。

单个验证器可使用 `add_extension`、`add_implicit_extension`、`add_dependent_extension` 和 `add_replacer`；对应复数方法接受 `(String, Arc<回调>)`。这些修改会清除已有验证结果，需要再次验证。

工厂默认 `exclude_unvalidated_array_keys()`：父字段声明无参数 `array` 或 `list` 且有子字段规则时，只返回经过验证的子键。用 `include_unvalidated_array_keys()` 将之后创建的验证器切换为包含父字段全部键；调用 `exclude_unvalidated_array_keys()` 恢复默认。`array:name,email` 已显式限制允许键，不采用该裁剪策略。单个验证器的 `exclude_unvalidated_array_keys` 布尔字段可独立调整，`validated()` 和 `safe()` 随即采用新策略。

## 自定义消息与字段显示名 {#custom-validation-messages}

需要可选的消息和字段显示名时使用 `validate_with(rules, messages, attributes)`；具名错误包使用 `validate_with_bag_and_options(bag, rules, messages, attributes)`。Request 门面提供同样的入口；原有 `validate` 和 `validate_with_bag` 默认行为不变。Rust 用额外方法表达 PHP 的可选参数。

```rust
use std::collections::BTreeMap;
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::RuleSet,
};

fn store_with_messages(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::parse([("title", "required|string|min:3")])?;
        let messages = BTreeMap::from([("title.required".into(), "Please provide :attribute.".into())]);
        let attributes = BTreeMap::from([("title".into(), "article title".into())]);
        let data = request.validate_with(rules, messages, attributes).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}
```

手动创建验证器时调用 `Validator::make_with(data, rules, messages, attributes)`。Form Request 可覆盖 `messages()` 和 `attributes()`，两者返回 `BTreeMap<String, String>`。这些入口复用应用验证工厂，保留 JSON 422、Web 重定向／错误包和 Precognition；文案只影响本次验证器，不修改共享翻译。

## 拒绝未知字段 {#failing-on-unknown-fields}

在 `FormRequest::fail_on_unknown_fields` 返回 `Some(true)`，拒绝正文中没有规则声明的字段。`Some(false)` 显式关闭此表单的策略，默认 `None` 继承应用默认值；应用默认关闭。

```rust
use openrust::{
    foundation::http::FormRequest,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::{RuleSet, ValidationResult},
};

struct StoreArticle;

impl FormRequest for StoreArticle {
    fn rules(&self) -> ValidationResult<RuleSet> {
        RuleSet::parse([("title", "required|string")])
    }

    fn fail_on_unknown_fields(&self) -> Option<bool> {
        Some(true)
    }
}

fn store_strict(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let data = StoreArticle.validate_resolved(request).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}
```

在 Provider 的 boot 阶段，通过 `app.container().make::<FormRequestDefaults>()?` 获取 `foundation::http::FormRequestDefaults`，调用 `fail_on_unknown_fields(true)`。这里以应用级状态替代上游进程静态开关，避免一个应用改变另一个应用。策略核对正文叶子键，支持嵌套、通配符声明和确认字段；查询参数、上传文件、`_token` 和 `_method` 不在此拒绝范围。只有 `array` 规则并不代表任意子键都被授权。失败复用已翻译的 `validation.prohibited`、JSON 422 或 Web 错误包；Precognition 也在成功响应前执行此检查。

具名错误包也可使用 `@error` 及其 `@else` 回退分支：

```blade
@error('title', 'article')
    <span>{{ $message }}</span>
@else
    <span>—</span>
@enderror
```

### 类型化输入中的未知字段 {#typed-unknown-fields}

对类型化输入，在结构体上声明 `#[serde(deny_unknown_fields)]`。未声明的键按提交字段名报告 `prohibited` 错误，空值也一样。声明只作用于当前结构体；需要拒绝未知键的嵌套结构体要分别声明。

```rust
use openrust::prelude::*;

#[openrust::input]
#[serde(deny_unknown_fields)]
#[validate(anyone)]
struct ArticleInput {
    title: String,
}

async fn store(Valid(article): Valid<ArticleInput>) -> Json<String> {
    Json(article.title)
}
```

`Valid<T>`、`Request::parse` 和 `Json<T>` 在 JSON 响应中以 422 返回字段错误，严格的 `Query<T>` 返回 400。使用 `Valid<T>` 的 Web 表单在重定向后从表单错误袋读取错误。

## 生成规则对象 {#creating-custom-rules}

使用不同名称，分别生成普通规则和隐式规则：

```sh
./artisan make:rule Uppercase
./artisan make:rule RequiredTitle --implicit
```

文件分别位于 `app/rules/uppercase.rs` 和 `app/rules/required_title.rs`。在 `app/rules/mod.rs` 声明模块，并在 `app/mod.rs` 导出 `rules` 模块；导入生成的类型后交给 `Rule::custom`。支持 `Admin/Uppercase` 等嵌套名称。`-i` 等同于 `--implicit`；`-f` / `--force` 覆盖已有文件。不带 force 的重名操作报告冲突并保留原文件。

执行 `./artisan stub:publish` 后，可通过 `stubs/rule.rs.stub` 与 `stubs/rule.implicit.rs.stub` 自定义生成模板。两种模板最初均返回空失败列表；隐式标志本身不代表字段必填。请在 `validate` 中实现拒绝逻辑，例如下文所示。模板使用模块限定导入，类型命名为 `RuleContext`、`Box`、`Option` 或 `Result` 也不会与内部名称冲突。

## 字段级闭包 {#using-closures}

直接向 `Rule::custom` 传入同步闭包，无需应用级注册。参数为当前规则上下文、已反转义的字段名和 `Option<&Value>`，返回 `RuleFailure` 列表。执行错误进入原有 HTTP 异常管线；规则对象保留既有异步 `ValidationRule::validate` 契约。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::{Rule, RuleContext, RuleFailure, RuleSet, ValidationResult},
};
use serde_json::Value;

fn store_callback(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rule = Rule::custom(|_: &RuleContext<'_>, attribute: &str, value: Option<&Value>| -> ValidationResult<_> {
            Ok(if value.and_then(Value::as_str) == Some("foo") {
                vec![RuleFailure::new(format!("The {attribute} is invalid."))]
            } else {
                Vec::new()
            })
        });
        let rules = RuleSet::new().field("title", [Rule::required(), Rule::string(), rule])?;
        let data = request.validate(rules).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}
```

## 隐式规则对象 {#implicit-rules}

覆盖 `ValidationRule::is_implicit()`，在字段缺失、为空或 null 时也执行，包括 nullable 字段；`sometimes` 仍跳过缺失字段。标志本身不会拒绝输入，是否返回失败由规则决定。普通闭包跳过缺失字段、原始空字符串和 nullable null；正常 HTTP 的空串转 null 发生在请求验证前。`RuleContext::data` 借用本验证器的输入，不向共享规则对象复制状态。失败消息的翻译键使用验证器当前翻译器；本接口不提供ValidatorAware setter。

```rust
use openrust::{
    contracts::validation::ValidationRule,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::{Rule, RuleContext, RuleFailure, RuleSet, ValidationFuture, ValidationResult},
};
use serde_json::Value;

struct RequiredTitle;

impl ValidationRule for RequiredTitle {
    fn is_implicit(&self) -> bool { true }

    fn validate<'a>(
        &'a self,
        _context: &'a RuleContext<'_>,
        _attribute: &'a str,
        value: Option<&'a Value>,
    ) -> ValidationFuture<'a, ValidationResult<Vec<RuleFailure>>> {
        Box::pin(async move {
            Ok(if value.is_none_or(|v| v.is_null() || v.as_str().is_some_and(|s| s.trim().is_empty())) {
                vec![RuleFailure::new("validation.required")]
            } else {
                Vec::new()
            })
        })
    }
}

fn store_implicit(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::new().field("title", [Rule::bail(), Rule::custom(RequiredTitle), Rule::string()])?;
        let data = request.validate(rules).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}
```

## 翻译规则失败消息 {#translating-validation-messages}

调用 `RuleFailure::translate`，传入当前 `RuleContext`、替换参数与可选语言；`None` 使用当前验证器语言。可使用 `lang/fr/rules.json` 中的 `rules.invalid` 等应用词条。`translate_choice(context, count, replacements, locale)` 额外通过现有翻译器选择复数分支。每条失败单独保存选择，不改变其他失败或请求语言。缺失词条保留键名，字面消息仍替换参数；显式翻译的消息不被通用规则消息覆盖。请使用 `RuleFailure::new` 构造失败，翻译标志不进入 HTTP 序列化响应。显式上下文借用原翻译器并立即解析消息，避免隐藏全局状态和延迟语言选择。

```rust
use openrust::validation::{RuleContext, RuleFailure};
use std::collections::BTreeMap;

fn localized_failure(context: &RuleContext<'_>) -> RuleFailure {
    RuleFailure::new("rules.invalid").translate(
        context,
        BTreeMap::from([("token".into(), "X".into())]),
        Some("fr"),
    )
}
```

## 任一完整规则组 {#rule-any-of}

`Rule::any_of` 接收多组备选规则。一组中的全部规则通过即可，成功后不再执行后续组；`rules::AnyOf::new` 提供相同构造器。缺失字段也必须拒绝时，请在外层另加 `required`。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::{Rule, RuleSet},
};

fn store_choice(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let choice = Rule::any_of([
            vec![Rule::email()],
            vec![Rule::string(), Rule::min(6)],
        ]);
        let rules = RuleSet::new().field("contact", [Rule::required(), choice.into()])?;
        let data = request.validate(rules).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}

fn store_contact(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let choice = Rule::any_of([
            RuleSet::parse([("email", "required|email")])?,
            RuleSet::parse([("name", "required|string|min:6")])?,
        ]);
        let rules = RuleSet::new().field("contact", [Rule::required(), choice.into()])?;
        let data = request.validate(rules).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}
```

关联输入可传入由 `RuleSet` 构成的备选组，每组验证各自的字段映射。子验证器使用当前应用工厂，保留扩展、数据库存在性验证、自定义消息和字段显示名；嵌套组内的上传文件保留类型化句柄。检查规则组不会用子验证器过滤后的结果替换外层值；需要拒绝额外字段时，应声明允许的数组键。

此规则与其他验证门面一样，需要活动的应用门面作用域。空备选列表拒绝已提供的值；单个空规则组则通过。所有组失败时，在外层字段报告 `validation.any_of`，并支持该规则的自定义消息。

## 编译每项规则 {#accessing-nested-array-data}

`Rule::for_each` 返回 `NestedRules`。回调在创建验证器时执行，先于字段验证，接收当前值和展开后的属性名。返回 `Vec<Rule>` 表示当前值的规则，或返回字段相对于当前值的 `RuleSet`。替换整份数据或规则会重新编译，重复验证不会重复执行回调。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    validation::{Rule, RuleSet},
};
use serde_json::Value;

fn store_each(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::new()
            .field("companies", [Rule::array()])?
            .field("companies.*.id", [Rule::for_each(|_value, _attribute| {
                Ok(vec![Rule::required(), Rule::integer(), Rule::min(1)])
            }).into()])?;
        let data = request.validate(rules).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}

fn store_bulk(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::new()
            .field("items", [Rule::array()])?
            .field("items.*.bulk", [Rule::sometimes(), Rule::parse("boolean:strict")?])?
            .field("items.*.quantity", [Rule::for_each_with(|_value, _attribute, _flat, item| {
                let bulk = item.and_then(|item| item.get("bulk")).and_then(Value::as_bool) == Some(true);
                Ok(vec![Rule::required(), Rule::integer(), Rule::min(if bulk { 10 } else { 1 })])
            }).into()])?;
        let data = request.validate(rules).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}

fn store_nested(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::new()
            .field("items", [Rule::array()])?
            .field("items.*", [Rule::for_each(|_value, _attribute| {
                RuleSet::parse([("id", "required|integer"), ("tag", "sometimes|string")])
            }).into()])?;
        let data = request.validate(rules).await?;
        Response::json(StatusCode::CREATED, data.into_value())
    })
}
```

需要完整四个参数时，使用 `Rule::for_each_with` 或 `NestedRules::new`：当前值、属性名、收集后的扁平数据和父项上下文。扁平映射使用规范转义路径，字面点与嵌套路径不会互相覆盖。自定义编译器可实现 `contracts::validation::CompilableRules`，并调用 `Rule::compile`。返回列表中的数据库规则继续使用原工厂和存在性验证器。 需要按文件信息编译时，使用 `Rule::for_each_context` 或 `NestedRules::with_context`：`NestedRuleContext::file()` 读取原类型化文件，`data` 保留原始输入，`flattened` 保留当前收集的映射；其中 `attribute` 是规范转义路径。自定义编译器可通过 `CompilableRules::compile_context` 使用相同上下文。

编译后的字段保留通配符消息匹配、错误位置、Precognition 选择和 validated 字段过滤。既有不返回 Result 的 `set_data` / `set_rules` 会保留编译错误，下次 `get_rules` 或验证返回原错误种类；修正数据或规则后恢复。空的类型化映射仍序列化为 JSON 对象，不把 PHP 数组／对象歧义引入既有响应契约。

## 数组错误索引与位置 {#error-message-indexes-and-positions}

`:index` 从零开始，`:position` 从一开始，`:ordinal-position` 输出 `2nd` 等序数。更深层数字路径使用 `:second-index`、`:second-position`、`:second-ordinal-position`，也支持第三至第十层对应单词；`other` 对应第十一层数字段。没有对应层级时保留占位符。`:input` 使用标量或空值的显示值，包括已配置的值标签；数组不替换。序数复用数字格式化的默认英语语言，与验证消息语言分别处理。

```rust
use std::collections::BTreeMap;
use openrust::{http::{HttpError, HttpFuture, Request, Response, StatusCode}, validation::RuleSet};
fn store_photos(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::parse([("photos.*.description", "required|string")])?;
        let messages = BTreeMap::from([("photos.*.description.required".into(), "请描述第 :position 张照片（:ordinal-position），输入=:input。".into())]);
        let data = request.validate_with(rules, messages, BTreeMap::new()).await?;
        Response::json(StatusCode::CREATED, data)
    })
}
```

## 邮箱验证模式 {#email-validation-modes}

`RuleBuilder` 保留原 `Rule::email()` 返回类型并接通链式方法。`Email::new()` 提供类型化构建器，包含 `strict`、`when`、`unless`、`when_else` 与附加 `rules`。附加检查通过原工厂创建嵌套验证器，执行原 resolver 并读取当前扩展注册，使用原类型化数据、消息和属性；自定义 DataAware/ValidatorAware 规则接收这个嵌套验证器。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::Validator,
    validation::{Rule, RuleBuilder, RuleSet, ValidationResult, rules::Email},
};
fn store_email(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::new().field("email", [Rule::required(), Rule::email()
            .rfc_compliant(false).validate_mx_record().prevent_spoofing()])?;
        Response::json(StatusCode::CREATED, request.validate(rules).await?)
    })
}
fn store_native_email(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::new().field("email", [Email::new().with_native_validation(true).into()])?;
        Response::json(StatusCode::CREATED, request.validate(rules).await?)
    })
}
fn store_custom_email(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let email = Email::new().rfc_compliant(false)
            .rules([Rule::not_in(["blocked@example.com"]).into()]);
        let rules = RuleSet::new().field("email", [email.into()])?;
        Response::json(StatusCode::CREATED, request.validate(rules).await?)
    })
}
fn configure_email_tests() -> ValidationResult<()> {
    Validator::fake_dns_lookups(true)
}
```

测试中，在应用作用域内调用 `Validator::fake_dns_lookups(true)`，或配置当前应用的 `Factory::fake_dns_lookups(true)`；传入 `false` 恢复真实查询。已创建验证器也会观察其应用工厂的切换，其他应用不受影响；实例方法仍可显式覆盖单个验证器。Rust 需要明确传入布尔值。DNS 模拟保留其他已选检查及保留域处理；成功模拟用 `example.com` 等域名，不用 `.test`。

工厂的克隆共享注册表和 DNS 测试策略。需要独立注册状态时，用 `Factory::default` 或 `Factory::new` 创建新工厂。

## 语言文件消息与字段名称 {#language-file-messages}

在 `lang/zh-Hans/validation.json` 创建或覆盖词条。语言文件 `custom` 的通配符可以跨嵌套路径；内联消息与字段名称的通配符只匹配一层。尺寸专用消息按声明规则选择 `numeric`、`array`、`file` 或 `string`，精确词条优先。字段名称先查当前语言的完整 attributes 组，再执行组级后备语言回退。未指定名称的通配字段保留原路径；普通字段的下划线或驼峰名称转换为单词。

```json
{
  "custom": {
    "photos.*.description": {
      "min": {
        "string": "第 :position 张：:attribute至少需要 :min 个字符。"
      }
    }
  },
  "attributes": {
    "photos.*.description": "描述"
  }
}
```

## 密码策略 {#password-policies}

在 `bootstrap/providers.rs` 注册该 Provider。`Password::defaults()` 读取应用策略，`set_defaults` 注册回调；Rust 将无参数读取与回调设置分为两个方法。没有应用上下文时默认至少八个字符。`required()` 和 `sometimes()` 使用已配置的策略，`min(n)` 则创建新的显式策略。修改默认值不会改变已经创建的策略对象。

```rust
use openrust::{
    foundation::Application,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    support::{ProviderResult, ServiceProvider},
    validation::{Rule, RuleSet, rules::Password},
};

struct PasswordServiceProvider;
impl ServiceProvider for PasswordServiceProvider {
    fn boot<'a>(&'a mut self, _: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async {
            Password::set_defaults(|| Password::min(12).mixed_case().numbers())?;
            Ok(())
        })
    }
}

fn store_password(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rule = Password::defaults()?.symbols().rules([Rule::max(64)]);
        request.validate(RuleSet::new().field("password", [rule.into()])?).await?;
        Ok(Response::empty(StatusCode::CREATED))
    })
}
```

### 声明密码策略 {#native-password-policy}

在 `with_services` 中注册类型化的 `PasswordRule`，为 `#[validate(password)]` 和 `Rule::password()` 设置默认规则。缺省需要至少八个字符。可按字段指定独立策略。用 `current_password` 核对当前登录用户的密码。

用 `hash::Password` 声明密码字段。它读取字符串，调试输出脱敏，可直接传给哈希门面。类型化验证最多接受 72 个 UTF-8 字节。类型化请求验证或解析后，旧输入会去除密码和确认字段，包括别名及嵌套集合键下的值。

自定义 JSON 解码器先将输入缓冲到独立的 `serde_json::Value` 时，请将 DTO 字段声明为 `hash::Password`。这样 `Request::json` 可按提交的别名检查字节上限，并在请求诊断中遮蔽该字段和确认字段。

在嵌套列表中，请在列表项的类型上声明密码字段。即使自定义解码器在读取 `rows.0.passcode` 前就因 `rows.0.mode` 报错，请求诊断仍能按提交的名称遮蔽 `passcode` 和 `passcode_confirmation`。

嵌套输入可以使用 `BTreeMap<u32, MemberInput>`，无需为 `MemberInput` 派生 `Serialize`。JSON 对象使用键 `"7"`，表单使用 `teams[7][label]`。如果前导零有意义，请保留字符串键。

以 UUID 为键的嵌套记录可使用 `HashMap<uuid::Uuid, MemberInput>`。编号必须大于零时，可使用 `IndexMap<std::num::NonZeroU32, MemberInput>`。无效 UUID 或零编号会导致解码失败。

查询映射使用 `u32` 键时，`rows[7]` 与 `rows[07]` 指向同一个键。两者同时提交时，必填映射返回 HTTP 400，可选映射回退到 `None`，其他有效参数保留。

对于 `BTreeSet<u32>`，`each` 按提交位置报告错误。使用 `each(min_value(1))` 时，提交 `[9, 0, 0]` 会同时报告 `options.1` 和 `options.2`，即使集合只保留一个零。

`BTreeSet<Member>` 可以验证嵌套输入字段，无需为 `Member` 派生 `Serialize`。两个无效项经转换后相同时，错误仍使用各自提交的位置和别名，例如 `members.1.title` 和 `members.2.title`。

如果 `IndexSet<Contact>` 仅按 ID 判断相等，验证器会在每个匹配的位置检查集合保留的联系人。例如同一 ID 提交两个姓名时，两个位置都检查第一个姓名。需要分别验证每个姓名时，请使用 `Vec<Contact>`。

列表的 `#[validate(confirmed)]` 比较解码后的字段。例如，若 `legacy` 是 `credential` 的别名，`members[0][legacy]` 可以与 `members_confirmation[0][credential]` 匹配。字段类型为 `Password` 时，旧输入会移除两处密码，保留 `label` 等普通字段。

集合成员使用 `confirmed` 时，每个提交项都需要自己的确认值，包括重复项。如果 `token` 是 `code` 的别名，请一起提交 `rows[5][token]` 和 `rows[5][code_confirmation]`。错误键使用提交的别名。

要将 `members.*.code` 与同一项的另一字段比较，请使用 `confirmed:members.*.repeat`。即使集合去重，通配符仍匹配原提交位置。确认字段 `repeat` 无需在 DTO 中声明。

对 `Vec<IndexSet<String>>` 使用 `confirmed` 时，按列表顺序比较各组，忽略组内成员的顺序。调换组的顺序或更改成员会导致确认失败。

对于嵌套的 `#[openrust::input]` 字段，`confirmed` 会按同一输入类型解码确认值，先应用子字段的别名、自定义解码器和文本转换，再比较结果。嵌套类型无需派生 `Serialize`。

嵌套集合的错误路径保留每一层提交的键。即使集合移除了重复联系人，`groups[3][contacts][5][name]` 的错误仍显示为 `groups.3.contacts.5.name`。

字符串集合的 `each` 按提交位置检查转换后的文本。`#[transform(uppercase)]` 在检查长度前把 `ß` 转为 `SS`。两个无效项即使转换后相同，也会分别报错。

类型化映射中的每个 UUID 只能使用一种写法。两个键仅大小写不同、解码为同一个 UUID 时，请求验证会在映射字段本身报错。

无数据枚举字段缺失或无效时，`Valid<T>` 可临时使用首个变体来识别动态密码规则。请求仍然验证失败，原始输入不会被替换。如果自定义解码器阻止恢复时也必须隐藏密码，请使用 `hash::Password` 或静态密码规则。

如果解码器将该独立值转为普通 `String`，请在 DTO 字段上标注 `#[validate(password)]`，以便在请求诊断中遮蔽该字段和确认字段。`Request::json` 不执行验证规则，`String` 也不会继承 `hash::Password` 的 72 字节上限。

类型化解码失败时，框架尝试用占位值补齐失败字段。若能得到临时值，会调用 `ValidatesRequest::fluent_rules` 识别密码路径，同时处理别名和确认字段。请求仍使用原始输入和声明规则返回解码错误，动态规则和钩子错误不会覆盖它。若字段在无法补齐类型时仍应脱敏，请使用 `hash::Password` 或静态密码规则声明。

请求验证器在执行时确定的密码规则也会保护对应的旧输入。确认字段和已声明的别名同样会去除，即使验证在前一个字段已经停止。

```rust
use openrust::{
    foundation::configuration::ApplicationBuilder,
    hash::Password,
    validation::PasswordRule,
};

fn register_password_policy(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder.with_services(|app| {
        app.instance(PasswordRule::min(12).letters().mixed_case().numbers());
    })
}

#[openrust::input]
#[validate(anyone)]
struct ResetPassword {
    #[validate(required, password(min = 12, symbols), confirmed)]
    password: Password,
}
```

使用 `letters`、`mixed_case`、`numbers`、`symbols`、`max`、`when`、`unless` 和 `when_else` 组合策略。`rules` 替换前一批附加规则。基础与附加规则使用原验证工厂，包含自定义消息和 aware 规则；复杂度检查仍读取原密码。迭代策略得到基础与附加规则，复杂度和泄漏检查属于策略本身。`applied_rules()` 返回类型化状态，`to_password_rules_string()` 生成 HTML `passwordrules` 属性。

追加 `.uncompromised(0)` 拒绝任何已知泄漏，传入更高阈值则允许出现不超过该次数。默认验证器只向泄漏范围 API 发送 SHA-1 大写哈希的前五位并启用填充，基础规则失败时不查询。依固定机制，连接异常会报告；服务不可达或响应不成功时允许密码通过，因此该检查是本地策略的补充。默认超时 30 秒。可替换 `UncompromisedVerifier` 契约接入其他来源；独立工厂可调用 `set_uncompromised_verifier`。Trait 显式接收值与有符号阈值，替代动态数据数组。默认策略与绑定按应用隔离，不使用进程全局可变状态。

## 直接验证与手动错误重定向 {#direct-validator-entries}

`Validator::validate` 创建并执行当前应用配置的验证器；自定义消息与字段名称使用 `validate_with`。`Factory::validate` 显式接收四个参数。具体验证器的 `passes().await` 重新执行验证，返回与 `fails()` 相反的结果。

```rust
use openrust::{
    contracts::validation::Validator as _,
    foundation::http::FormRequest,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::{Redirect, Validator},
    validation::{AfterValidation, AfterValidationRule, Data, RuleSet, ValidationResult},
};

fn validate_article(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let data = Validator::validate(
            Data::from_request(request).await?,
            RuleSet::parse([("title", "required|string|min:3")])?,
        ).await?;
        Response::json(StatusCode::CREATED, data)
    })
}

fn save_form(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let mut validator = Validator::make(
            Data::from_request(request).await?,
            RuleSet::parse([("title", "required|string|min:3")])?,
        )?;
        if !validator.passes().await? {
            return Ok(Redirect::to("/edit", Default::default())?
                .with_errors(request, &validator, "article")?
                .with_input(request, None).await?.into());
        }
        Response::json(StatusCode::CREATED, validator.validated()?)
    })
}

struct CheckTitle;
impl AfterValidationRule for CheckTitle {
    fn after(&self, validator: &mut openrust::validation::Validator) -> ValidationResult<()> {
        if validator.get_value("title")?.and_then(|value| value.as_str()) == Some("blocked") {
            validator.errors_mut().add("title", "Title is blocked.");
        }
        Ok(())
    }
}

struct StoreArticle;
impl FormRequest for StoreArticle {
    fn rules(&self) -> ValidationResult<RuleSet> {
        RuleSet::parse([("title", "required|string")])
    }
    fn after(&self) -> Vec<AfterValidation> {
        vec![CheckTitle.into_callback()]
    }
}
fn validate_form(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let data = StoreArticle.validate_resolved(request).await?;
        Response::json(StatusCode::CREATED, data)
    })
}
```

`with_errors` 接收验证器、`MessageProvider`、消息包或消息数组，例如 `[("title", "标题无效。")]`。已有消息包保持借用直到会话存储，适配器不会先复制一次。请求与错误包名称需显式提供。`after_many` 追加盒装回调列表；`after_rule` 和 `after_rules` 注册实现 `AfterValidationRule` 的服务。在 Form Request 中，`into_callback()` 将服务转换为原回调类型并保留其列表顺序。这些入口适配动态可调用对象，不改变执行顺序或验证管线。

## 对多个字段添加条件规则 {#conditional-multiple-fields}

`sometimes` 接收单个字段、数组、向量或借用切片，保留字段顺序、重复字段及每个通配项的回调上下文。条件在验证前读取原始数据，因此示例复用既有标量比较桥，保留数值字符串和布尔值的比较行为。Rust 回调接收 `&Data` 与 `Option<&Value>`，替代动态 Fluent 对象。单字段借用不分配新字符串。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    support::{facades::Validator, php_integer_less_than_value, php_loose_string_value_equal},
    validation::{Data, Rule, RuleSet},
};

pub fn store_collector(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let mut validator = Validator::make(
            Data::from_request(request).await?,
            RuleSet::parse([("games", "required|integer|min:0")])?,
        )?;
        validator.sometimes(["reason", "cost"], vec![Rule::required()], |input, _| {
            let games = &input.as_value()["games"];
            php_integer_less_than_value(100, games) || php_loose_string_value_equal("100", games)
        })?;
        Response::json(StatusCode::CREATED, validator.validate_request(request).await?)
    })
}
```

内联消息依次查找字段／规则、规则、字段，每层保留原生 `BTreeMap` 的遍历顺序。同层中较早的通配词条可以优先于后面的精确词条；若不希望顺序决定消息，应避免重叠词条。内联通配符只匹配一层，也支持通配规则名；语言文件 custom 消息仍走单独的跨路径查找。`sometimes` 条件为 false 时也记录已解析通配字段的主名称，供后续错误标签使用。

## 显示错误并恢复表单输入 {#displaying-errors-and-old-input}

`web` 中间件共享当前请求的 `$errors` 对象；没有错误时也存在。可调用默认包的 `any`、`all`、`first`、`get`、`has`，或选择具名包。`@error` 读取首条匹配消息并支持通配字段；`$message` 只在该指令内绑定。

```blade
@if ($errors->any())
    <ul>
        @foreach ($errors->all() as $error)
            <li>{{ $error }}</li>
        @endforeach
    </ul>
@endif

<input name="title" value="{{ old('title', 'Untitled') }}">
@error('title')
    <p>{{ $message }}</p>
@enderror

@error('title', 'login')
    <p>{{ $message }}</p>
@enderror
<p>{{ $errors->login->first('title') }}</p>
```

`old(key, default)` 与 `request()->old(key, default)` 通过 HTTP 渲染桥读取已有会话闪存。缺失键使用默认值，已保存的 `null` 仍为 null。返回视图或使用 `Response::view` 渲染，确保真实请求可用。转义输出会保护错误文字与旧输入。后续请求按原机制回收闪存，模板缓存仍读取当前请求的错误和旧值。


## 表单请求的重定向目标 {#form-request-redirect-targets}

通过 `redirect_to()` 指定 URL，或通过 `redirect_route()` 指定命名路由。显式 URL 优先，并经当前请求的 URL 生成器构造；命名路由仅在验证失败后解析。这里用原生 trait 方法表达 URL／命名路由属性。接受请求前须注册 `dashboard`；未知路由传播 URL 生成错误，不静默回退。目标可解析时 JSON 失败仍返回 422；验证成功不会解析失败目标。

```rust
use openrust::{
    foundation::http::{FormRequest, ValidatedFormRequest},
    http::{HttpError, Response, StatusCode},
    validation::{RuleSet, ValidationResult},
};

#[derive(Default)]
pub struct StorePostRequest;

impl FormRequest for StorePostRequest {
    fn rules(&self) -> ValidationResult<RuleSet> {
        RuleSet::parse([("title", "required|string")])
    }

    fn redirect_route(&self) -> Option<&str> {
        Some("dashboard")
    }

    fn error_bag(&self) -> &str {
        "post"
    }
}

pub async fn store_post(_: ValidatedFormRequest<StorePostRequest>) -> Result<Response, HttpError> {
    Ok(Response::empty(StatusCode::CREATED))
}
```
