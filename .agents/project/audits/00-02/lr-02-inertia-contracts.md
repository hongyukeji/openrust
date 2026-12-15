# LR-02 Inertia 公开契约

基线为固定 Laravel Rust 框架 7837d40d8508957fd0e48a25d0087c851095fcc9 的 `src/inertia.rs`、`crates/http/src/inertia/mod.rs`、`docs/inertia.md`、`docs/head.md` 及测试 API。协议包从固定的 0.1.1／0.1.0 派生，见 [验收记录](lr-02-http-testing.md)。此表按可调用入口分别记录实现和消费者，避免把协议包的内部能力视为已装配。

| 固定入口 | 本地入口与状态 |
| --- | --- |
| `Config`、`Middleware::version/configure`、`middleware`、`Adapter` | 可选功能连接现有 Web 中间件、应用配置、Vite 版本和会话。默认关闭功能的二进制已验。生产版本固定，调试清单重载与过期 409 已通过真实二进制和根视图。 |
| `Middleware::root_view`、`RootPage::{page,head,body,ssr,view_data,view}` | 默认 Blade、视图自定义数据、首屏和部分重载的 Head 标签、SSR 对接与回退已验。异步桥接沿用原生 Blade 请求作用域，已通过真实 `@csrf`、查询和旧输入验收。自定义根模板的页对象、HTML、Head、SSR 标志和自定义视图数据通过实际内核消费者。 |
| `render/share/flash`、`Page::with/with_view_data/flash/without_ssr` | 页面 HTML、JSON、共享和可选属性、闪存、页面级停用 SSR 已验。已修复公开自由函数 flash 的序列化失败传播；方法链保留固定协议的签名及失败处理。状态、响应头、BigInt、视图数据、页面闪存、历史设置及停用 SSR 已通过原生 HTTP 消费者。 |
| `location/clear_history/encrypt_history/preserve_fragment` | 外部跳转的 302／409、PUT 到 GET 的 303、历史和 URL 片段会话回传、页面级历史设置优先、一次性闪存和过期 419 的自定义回跳均已实测。浏览器历史的真正加密由前端客户端负责。 |
| `Inertia`、`Request::inertia`、类型化处理器参数、`Middleware::error_page` | 异常组件、类型化参数和自定义异常渲染器已通过内核和 TCP，见专项。 |
| `ValidationErrors`、默认与具名错误、`Config::all_errors` | 原生验证错误回跳、命名、多个错误、版本冲突后保留及一次性会话回传已验；请求句柄的显式错误入口见专项。 |
| `AssertablePage`、`assert_inertia`、`assert_head`、局部及延迟重载 | 首屏、JSON、配置的 Head 属性、组件文件存在性以及同应用会话自动重载已验。范围断言、集合断言、一次性闪存与具名延迟分组已验。 |
| `IntoProp/IntoProps`、`PageObject`、`Prop/Props`、`props!` | 已接固定协议类型，基础 props、共享属性和可选属性通过应用、命令和实际 HTTP。真实 HTTP 另验了嵌套合并路径、匹配键、一次性属性的自定义键／有效期／强制刷新，以及具名延迟分组。 |
| `always/deep_merge/defer/lazy/live/merge/null/once/optional/scroll/scroll_with/try_lazy`、`ProvidesScrollMetadata/ScrollMetadata` | `defer/optional` 已验，lazy Head 已验。常驻、一次性缓存、合并、深度合并、显式空值和局部属性选择已验。滚动分页、三个原生分页器与游标异常已验。实时属性已通过频道元数据、真实广播与局部重载验收。 |
| `ChannelType/LiveChannel/LiveListener`、`on/on_channel` | 原生事件、公共／私有／成员频道元数据、运行时别名、无频道拒绝和限频参数已验。真实 Reverb 公共频道的事件帧与页面元数据匹配并完成局部重载。固定名称使用显式 BroadcastName，原因是原生 Event 未提供固定上游派生宏的静态事件名。官方 Inertia 3.11.0 与 Echo 的公共频道浏览器组合已验。私有与成员频道的原生鉴权 HTTP 已回归，官方客户端认证组合随 LR-04／LR-05。 |
| `ShouldBroadcast::broadcast_props` | 已接实时推送，原事件载荷、点路径、空值回退、直接派发、SQLite 队列／Artisan、错误和关闭功能均已验。官方浏览器客户端无需请求便应用新值，`EventContext::to_others` 排除发起连接。 |
| `IntoResponse`（协议 `Response` 和应用 `Page`） | 状态、头部和渲染组合已通过协议层和真实二进制 HTTP，见 [验收证据](lr-02-http-testing.md#inertia-页面参与通用响应组合)。 |
| `Router::inertia`、Web 后备错误页、应用模板 | 后备错误页见异常专项。直接页面 GET／HEAD、路径动作和路由缓存已验。应用骨架仍由开发者选用。 |

## 交付边界

固定框架 Rust 公开入口按表完成消费者验收。官方 Inertia React 3.11.0 已通过公共频道更新和重载，私有／成员频道的官方浏览器认证组合归 LR-04／LR-05。客户端选择、Vue／Svelte 应用资产、浏览器网络安全策略和 Web Crypto 环境属于应用及发布组合；当前框架不附带前端工程。macOS 验收与 REL-V01 的 Linux 和 Windows 复核分开记录。

## 应用骨架的 Inertia 装配

从 `3a2f72492` 接续。固定 Laravel Rust v0.3.0 在骨架直接向 Web 组注册 Inertia 中间件，从框架依赖获得 Inertia 能力。OpenRust 骨架在依赖声明中启用该能力，框架仍提供 `inertia` feature 给其他消费者。首页和 Web 后备错误页面沿用 `INERTIA_HOME`，默认首页使用 Blade。框架同时负责启用 OpenTelemetry 时加载默认配置，以及选择源码构建与独立发布的应用根目录。 [固定骨架启动入口](https://github.com/laravel/rust/blob/fbfe5334914f8dcb3808d6ca4233a80dc5bbc2a2/src/app.rs) · [固定框架 feature](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/Cargo.toml#L79)

- macOS arm64、Rust 1.100.0。骨架源码检查两项通过；Cargo metadata 与依赖树确认应用默认引入 Inertia、正向转发独立部署和 OpenTelemetry feature，单独解析框架时可排除 Inertia。应用 HTTP 测试在编译框架时停止。使用 Git 归档的 `3a2f72492` 源码显式启用原有 `inertia`，两轮构建的 94 条编译错误标题逐项一致，例如 Artisan 的 `command_binary` 可见性、路由的未定义变量和数据库输入的泛型生命周期错误。HTTP 与独立部署的实际运行仍待复验。验收日志见 `target/tmp/application-feature-baseline/`。
- 三语正文、导航和命令入口静态检查通过。完整站点构建在三语缓存章节的已有重复锚点 `typed-cache-values` 处失败。在隔离文档目录临时去重后，站点构建及 `/`、`/docs/` 下三语前端页面共六项浏览器检查通过。全站浏览器导航检查另有跳转超时。源码仓库的缓存文档保留原状。验收日志见 `target/tmp/application-wiring-docs/`。
