# 视图

## 创建和渲染视图

将视图放在 `resources/views`。路由通过 `view` 返回命名视图。比如 `view("admin.profile", ())` 按 `view.paths` 的目录顺序，在每个目录查找 `admin/profile.blade.html` 和 `admin/profile.html`。

### Jinja 视图中的路由链接 {#jinja-route-links}

应用构建时向 Cargo 传入 `--features minijinja`，即可将普通 `.html` 视图作为 Jinja 模板渲染。未启用时直接返回普通 HTML 文件原文。Blade 视图使用 `.blade.html` 扩展名。

```html
<a href="{{ route('posts::show', post, tab='comments') }}">阅读文章</a>
```

使用 `route:list` 显示的完整 Rust 处理器路径，也可以从 `::` 后开始写后缀，例如 `articles::show`。位置参数按顺序填充占位符，具名参数按名称填充占位符或加入查询字符串。映射使用自身的 `id`，或者使用 `{post:slug}` 等占位符指定的字段。如果路径匹配多个处理器，请指定更完整的模块路径。输出到 HTML 属性时，模板会转义链接。

可以将整数视图值直接传给 `route('posts::show', post_id)`。无符号整数在 `u64::MAX` 范围内可保留 URL 中的全部数位。数值视图数据也可以参与模板运算。

### Jinja 模板助手 {#jinja-template-helpers}

使用 `url(path)` 或 `vendor_asset(namespace, path)` 生成链接，并用 `vite(...)`、`vite_react_refresh()`、`csp_nonce()` 和 `head()` 输出页面资源与元数据。

在启动会话的 Web 路由中，`session(key)`、`csrf_token()` 和 `csrf_field()` 使用该请求的会话。`old(key, fallback)` 优先读取 `with_input(...)` 显式传入的值，其次读取会话闪存。`error(field)` 返回首条验证消息，使用 `error(field, form="login")` 读取具名错误包。

直接回填表单用 `view("form", ()).with_input(&request)`，重定向后回填用 `Redirect::back().with_input(&request)`。两者都读取已解析的输入快照，并过滤密码字段和配置的排除项。若正文尚未加载，先调用 `request.load_input().await?`。手工过滤的映射请从 `view.with_input(map)` 迁移到 `view.with_input_map(map)`。

自定义引擎从 `template.data_layers().request["errors"]` 读取默认表单字段，从 `form_errors` 读取全部表单。请将 `errors.default.email` 改为 `errors.email`。请求显式提供的数据优先于会话错误。邮件渲染不继承请求会话。

可以直接遍历 `errors.email` 或 `form_errors.login.email`。缺少字段时返回空列表，缺少表单时返回空错误映射。读取不存在的键不会改变计数或遍历顺序。

MiniJinja 的 `old("items.0.code")` 和类型化 `Session::old` 逐层读取对象和数组。名为 `items.0.code` 的扁平键不能覆盖嵌套值。视图中缺少该路径时，`old()` 先查会话，再使用默认值。

HTML 视图会转义普通值，`with_html(...)` 绑定的可信 HTML 会直接渲染。纯文本邮件视图按原文输出值。使用 `view(...).fragment("summary")` 可单独渲染具名块。

### 格式化日期、JavaScript 和属性 {#jinja-formatting-helpers}

`date` 过滤器接收 ISO 时间戳、本地日期时间、日期和 Unix 秒值。可传入 strftime 格式和可选的 IANA 时区，例如 `created_at|date("%H:%M", tz="America/Chicago")`。相对日期用 `for_humans`，简写用 `compact_for_humans`。

使用 `value|js` 将数据编码成可用于脚本或引号包裹属性的 JavaScript 表达式。对应的 Rust 函数是 `openrust::view::js(value)`。使用 `attributes(props).merge(class=["button", {"active": active}])` 合并属性和条件类名。属性包支持 `only`、`except`、`has` 和 `get`。

在生产模式下，MiniJinja 按应用、文件扩展名和输出格式复用已编译的模板。调试模式会在下一次渲染时读取模板改动。每次渲染使用各自的会话、旧输入和视图数据。可通过 `with_views` 为其他扩展名注册 `openrust::view::MiniJinja::new()`。

### 把视图渲染为 HTML {#rendering-a-view-as-html}

在应用作用域内调用 `render()` 获取 `Html`。渲染借用视图，因此还可复用或克隆它。模板需要异步的请求或授权助手时，直接返回 `View`。

```rust
use openrust::{
    http::{Html, HttpError},
    view::view,
};

async fn receipt_total() -> Result<Html, HttpError> {
    let receipt = view("receipt", ())
        .with("title", "Income & expenses")
        .fragment("total");

    Ok(receipt.render()?)
}
```

## 向视图传递数据

用 `with` 传递数据。[Blade 模板](./blade.md)可以通过 `$name` 读取该值。

```rust
use openrust::{routing::RoutingError, support::facades::Route, view::view};

fn register() -> Result<(), RoutingError> {
    Route::get("/hello", || view("greeting", ()).with("name", "James"))?;
    Ok(())
}
```

### 原生视图值 {#native-view-values}

视图数据使用 `ViewData`，它是按插入顺序排列的 `ViewValue` 映射。数值经过数组、包含视图、布局、匿名和类组件及已注册指令回调时，保留 `INF`、`-INF`、`NAN` 和负零。已有的 `serde_json::Value` 输入用 `.into()` 转换；先经 JSON 编码变为 null 的数值无法恢复。

```rust
use openrust::view::{ViewData, ViewValue};

let mut data = ViewData::new();
data.insert("number".into(), f64::INFINITY.into());
data.insert("items".into(), vec![f64::NAN, -0.0].into());
data.insert("profile".into(), serde_json::json!({"name": "James"}).into());
let value = ViewValue::Object(data);
assert!(value.to_json().is_err());
```

`ViewValue::to_json()` 和 Serde 序列化会递归拒绝非有限数。在 JSON 边界处理返回的 `Result`；普通 Blade 回显不经 JSON 编码，可以渲染同一个值。

## 与所有视图共享数据

使用应用构建器的 `with_views` 共享数据和登记模板目录。扩展可在 Provider 注册时通过 `registrar.views()` 声明默认值。应用声明优先于 Provider 默认值，包括延迟加载的 Provider 注册的默认值，单个视图传入的数据优先于共享值。

```rust
builder.with_views(|views, config| {
    views
        .share("app_name", config.get("app.name"))
        .namespace("reports", "resources/reports");
})
```

命名空间会从应用根目录下的 `resources/reports` 查找 `reports::summary`。启用 `minijinja` feature 时，可以用 `views.minijinja(|env| { ... })` 添加过滤器和函数。MiniJinja 先执行套件的环境回调，再执行应用的环境回调。延迟 Provider 注册回调后也遵循该顺序。

### 自定义引擎与嵌入视图 {#custom-engines-embedded-views}

实现 `openrust::view::Engine`，并在 `with_views` 或 `registrar.views()` 中调用 `views.engine("md", Markdown)`。使用 `template.source()?` 读取模板并返回 `Html`。视图名称省略扩展名时，查找器按注册顺序的倒序尝试。使用 `reports::monthly/summary.md` 这样的路径指定扩展名。

使用 `views.namespace("reports", openrust::embed!("resources/reports"))` 将目录编译进二进制文件。`resources/views/vendor/reports` 中的文件优先。应用启用调试模式且原目录存在时，实时读取原目录。启用 MiniJinja 时，嵌入的 HTML 可以按命名空间名称引用其他模板。

### 自定义引擎的数据与错误 {#custom-engine-context}

用 `template.data()` 读取合并值。`template.data_layers()` 分别提供应用默认值、请求数据、视图数据和可信 HTML，后一层覆盖前一层。请求存在会话时，可用 `template.session()` 读取。引擎可通过 `template.old_input()` 读取显式传入的旧输入，通过 `template.is_plain_text()` 识别纯文本邮件。生成 Markdown 邮件的文本版本时，可通过 `template.format()` 获取输出格式。

返回 `TemplateError::new(message, template.path()).line(number).contents(template.source()?)`，开发环境的错误页会显示失败行。源码可以来自嵌入模板。

## 视图组合器

在服务提供者的 `boot` 方法中注册组合器。它会在匹配的视图渲染前执行，视图名称可使用 `*` 通配符。需要在创建视图时执行回调，可以使用 `View::creator`。

```rust
use openrust::{support::facades::View, view::ViewResult};

fn configure_views() -> ViewResult<()> {
    View::share("site", "Example Site")?;
    View::composer("dashboard", |view| {
        view.data_mut().insert("title".into(), "Dashboard".into());
        Ok(())
    })
}
```

## 视图契约 {#view-contracts}

使用 `View::contract()` 取得当前应用的视图工厂，也可以从容器解析 `dyn contracts::view::Factory`。视图保留所属工厂，更新数据后可以再次渲染。`make` 和 `file` 的视图数据优先于合并数据。

```rust
use openrust::view::{ViewData, ViewResult};

fn render_card(factory: &dyn openrust::contracts::view::Factory) -> ViewResult<String> {
    let mut view = factory.make("contract_card", ViewData::new(), ViewData::new())?;
    view.with("title", "<card>".into());
    view.render()
}
```

使用 `file` 时，文件须位于已配置的视图目录内。相对路径按应用视图目录顺序查找。`add_namespace` 和 `replace_namespace` 管理命名空间目录。工厂的 creator 和 composer 支持一组视图名或通配模式。显式文件支持 `.blade.html`、`.html` 或 `.css`。

Engine 契约要求显式提供视图根目录，用于限定文件读取范围。契约渲染是同步的。在异步处理器中，可将直接渲染交给阻塞线程，或返回视图并由框架渲染。

## 优化视图

Blade 模板在首次使用时编译。源文件变化后，Blade 编译器会在 `view.compiled` 中重新生成编译产物，默认目录为 `storage/framework/views`。可以通过 Artisan 预编译视图或清理编译产物。

```sh
./artisan view:cache
./artisan view:clear
```
## 条件与集合渲染

`View::render_when` 条件为真才渲染，`render_unless` 相反。`render_each(view, data, iterator, empty)` 接收键值对，把键暴露为 `key`、值暴露为指定迭代变量，再拼接各项结果。空集合渲染空视图，或直接返回 `raw|` 后的文本。子视图继承共享数据，不自动继承父视图的局部变量。`get_shared` 返回拥有所有权的快照。启动阶段的 `share` 值作为默认值；请求或队列作用域内的修改只影响该作用域，显式视图数据覆盖共享同名键。
