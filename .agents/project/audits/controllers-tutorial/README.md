# 控制器教程逐节对账

固定上游文档和框架版本见[锚点清单](section-map.json)。已有控制器、路由和响应验收保存在[04-02](../04-02/README.md)。清单中的待复核条目保留已有证据，逐节核对完成后更新状态。

## 89. 模型和表单请求生成

用 PHP 8.5.12 实际运行固定生成器，对照普通模型、模型和表单请求、嵌套 API、嵌套单例四种形态。夹具仅替换终端提示组件。嵌套模板仍使用普通请求参数，即使命令另外生成表单请求文件。

原生命令提供 `--model`、`--parent` 和 `--requests`，复用模型、表单请求生成器和模板发布。Rust 显式注册控制器动作、绑定模型参数并声明表单请求处理器。生成的动作包含 501 占位，留待应用填入业务实现。现有请求文件在控制器强制重建时保留。

实际 Artisan 发布并修改模板，再生成并编译控制器和请求类型。SQLite 上 9 次真实 HTTP 覆盖普通及嵌套模型、未命中 404、创建和更新验证的 422，以及有效请求到达生成动作的 501。另验 82 项回归、255 个三语 Artisan 示例、12 组控制器浏览器检查、格式和隔离仓严格 Clippy。详见[验收记录](accepted-model-generation.json)。

## 91. 资源模型回退和软删除

固定 PHP 8.5.12 直接执行 Router 与 ResourceRegistrar，核对 19 条普通、嵌套和 API 资源路由的回退与软删除选项。资源级 missing 只应用于成员动作。with_trashed 默认覆盖 show、edit、update，with_trashed_for 可以指定动作，传空列表仍采用默认值。

Rust 复用现有 SubstituteBindings、Route::missing 和 Route::with_trashed，资源描述符把设置应用到各个实际路由。与普通路由一样，显式类型注册负责绑定模型。资源成员命中缺失回调时，实际生成指向命名列表路由的 302。嵌套集合找不到父模型保持 404。软删除、显式动作列表及 GET／PUT／PATCH／DELETE 接入 SQLite 和 MySQL 8.4.13，实际 route:cache 后各 12 次 HTTP 通过。两个数据库均为临时夹具，MySQL 容器已删除。

三语正文的 6 个 Rust 示例直接提取、编译并接到实际 HTTP 路由，验证 9 次请求。5 个路由目标 12 项回归、独立 Artisan route:list 和 inspire、实际 /up 与 SIGTERM、三语构建和 12 组浏览器、格式及隔离仓严格 Clippy 通过。详见[验收记录](accepted-resource-model-binding.json)。

## 92. 批量注册资源

用固定 PHP Router 执行普通、API 和软删除三类批量入口。真实 Router 和实际 Artisan route:list 的 38 条方法、路径、名称与控制器动作全部对账。Rust 使用 ResourceRegistration 为不同的控制器类型保留类型化描述，在同一批次中按序注册。后续条目注册失败时保留此前成功条目，失败条目未插入残缺动作。

实际 TCP 逐条访问 38 条路由并确认进入各自控制器。SQLite 与 MySQL 8.4.13 分别运行 8 次批量软删除资源请求，核对默认 show、edit、update 可绑定且 destroy 返回 404。正式三语的 9 段示例直接提取到实际应用中运行，另通过 114 次 TCP 请求。站点构建、12 组浏览器、格式和隔离仓严格 Clippy 通过。见[验收记录](accepted-resource-batches.json)。

## 93. 资源动作中间件

固定 PHP Router 复验普通、API、单例和 API 单例的 11 条路径。Rust 直接使用资源描述符的 middleware、middleware_for、without_middleware 和 without_middleware_for。复用原有路由中间件解析器。逐动作重复配置覆盖该动作的旧值，晚设通用中间件追加到已配置动作，过滤路由中间件后仍执行全局中间件。

实际 HTTP 验证 11 个执行序列与固定注册器一致。实际 Artisan route:list 查看生效的中间件，独立二进制也通过列表和 inspire。三语正文直接提取并实际运行各 2 次请求。浏览器、路由和中间件生命周期回归、格式和隔离仓严格 Clippy 通过。见[验收记录](accepted-resource-middleware.json)。

## 94. 控制器声明式中间件

固定 PHP Router 执行 HasMiddleware 静态声明、动作过滤、组与路由合并、闭包和排除。Rust 在控制器分发器上指定动作名，资源描述符使用约定的动作名，两个公开入口共享同一过滤器。编译后保留实际中间件实例，与路由中间件交同一管线解析。只有全局中间件在路由排除范围外。

真实 TCP 核对普通控制器和资源动作共 6 条执行顺序，包含空 only、only 和 except 交集、同名中间件去重、内联闭包、路由级排除。三语正文的 6 个 Rust 片段套入正式公开入口，执行 3 次真实请求。实际 Artisan、56 项路由／请求及生命周期回归、三语站点、12 组浏览器、格式和隔离仓严格 Clippy 通过。其余控制器属性和授权另按对应锚点跟踪。见[验收记录](accepted-controller-middleware.json)。

## 95. 嵌套资源绑定作用域

固定 PHP 8.5.12 直接使用上游 Router 和 ImplicitRouteBinding，对照 10 个请求路径。Rust 将调用 scoped 与字段覆盖分开处理。空列表仍启用父子约束，未指定的子字段采用模型默认值，重复声明替换字段列表，单路由显式关闭继续生效。

旧实现实际允许错误父模型的请求返回 200。修复后 SQLite 和 MySQL 8.4.13 各 10 次固定对照通过，覆盖普通绑定、空选项、两级关系、替换字段、跨父子拒绝及退出作用域。三语正文的 6 个 Rust 片段直接提取，在真实 SQLite HTTP 中执行对应的 15 次请求。应用内实际 route:cache、独立 Artisan、浏览器、格式和隔离仓严格 Clippy 通过。见[验收记录](accepted-nested-scopes.json)。

教程的关系名推断仍待独立接通。目前使用已有的类型化关系回调，测试明确声明父子关系。

## 96. 资源动作选取、命名和补充路由

直接运行固定 PHP Router 得到 23 条路由以及 5 条实际匹配。原生对照发现重复 names 和 parameters 保留旧映射，先在未修复的实际 Router 上复现，再使整组设置覆盖旧值。单独的 name 和 parameter 保留其他条目。动作选择、点号嵌套、浅层路径与成员匹配继续复用注册器。

Rust Router 与实际 Artisan route:list 的 23 条方法、路径、名称和动作一致。5 次真实 HTTP 验证补充路由登记先后、父子参数名和浅层成员。三语正文 18 个片段直接提取成路由并发出 18 次真实 HTTP，9 项外围回归、独立 Artisan、三语站点、12 组浏览器、格式和隔离仓严格 Clippy 通过。见[验收记录](accepted-resource-route-options.json)。

## 97. 单动作控制器

固定框架通过 Route Facade 注册单动作类型，由容器构造并分派给唯一动作。Rust 的 InvokableController 承诺同一入口，ControllerDispatcher::invokable 注册时只需要类型。运行仍由同一容器和请求管线完成。生成模板保留既有固有 invoke 方法，同时生成 trait 实现。应用自定义模板可以单独实现 trait。

实际 Artisan 发布模板并生成两份源码。隔离应用编译真实生成产物，响应 200 与固定源码值一致，默认脚手架返回 501，手写控制器返回类型化 302。实际 Artisan route:list 展示单动作类标识。三语命令和路由代码直接提取执行，另通过 9 次真实请求；47 项回归、站点构建、12 组浏览器和格式通过。首次严格 Clippy 受 32 GB 守卫停止，清理后重新完整通过。见[验收记录](accepted-invokable-controller.json)。
## Windows 批量单例接续（2026-11-27）

在 `4140038ae8402813d2e28b069480fbf51a7cc57e` 上从固定 Laravel Router 的 `singletons`／`apiSingletons` 和 ResourceRegistrar 重建。旧版分支未找到对应 Rust 入口。本批为 Router 和 Route Facade 提供 snake_case 入口，沿用既有 `ResourceRegistration` 的类型擦除与逐项配置，以及按输入顺序注册和首错返回的约定。[固定 Router](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Routing/Router.php#L380-L443) · [固定 ResourceRegistrar](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Routing/ResourceRegistrar.php#L127-L183)

Windows x64、Rust 1.95.0 的隔离快照经构建守卫执行 `cargo +1.95.0 test --locked -p openrust-framework --test controller_resource_registration`，6 项通过。覆盖异构控制器、默认与可创建动作、API 表单过滤、注册作用域和首错、真实 TCP 与应用的 `route:list --json`。三语站点构建及 Controllers 专项浏览器 12 组通过。同一测试目标的严格 Clippy 通过。工作区级 `cargo fmt` 遇到 Windows 错误 206，本批改动文件的 `rustfmt --check` 通过。资源 URI 动词另批接续。
## 本地化资源 URI（Windows，2026-11-27）

按固定 Router 与 ResourceRegistrar 核对默认 `create`／`edit`、部分更新合并，以及普通资源和单例的路径生成。Rust 将读写表达为 `resource_verbs` 和 `set_resource_verbs`，映射归当前 Router，Facade 从登记作用域访问。验收覆盖跨 Router 隔离、更新前后登记顺序、路径与路由名、真实 TCP 请求及 `route:list --json`。[固定上游入口](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Routing/Router.php#L1318-L1327)

以 `1f6d1b33a` 为基线，在 Windows x64 和 Rust 1.95.0 上通过 `cargo test --locked -p openrust-framework --test controller_resource_registration`（7 项）、同目标严格 Clippy、改动文件格式检查及三语站点构建和专项浏览器检查（12 组）。
## 控制器依赖注入（Windows，2026-11-27）

以 `46017290a` 为基线，核对控制器容器绑定、当前请求和命名路由参数。新增 `ControllerDispatcher::with_dependency`，在请求作用域中解析方法所声明的单个类型化服务。真实 TCP 用例同一次请求经过构造函数依赖、异步动作依赖与命名参数，应用的 `route:list --json` 同时覆盖已登记路由。多服务动作签名及依赖失败行为继续单列。[固定教程](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/controllers.md#dependency-injection-and-controllers)

Windows x64、Rust 1.95.0 的 `controller_resource_registration` 7 项、同目标严格 Clippy、改动文件格式检查、三语站点构建与浏览器 12 组通过。
## 基础控制器（Windows，2026-11-27）

将三语教程的 `TeamController`、容器绑定和 `ControllerDispatcher::new` 登记放入真实 TCP 夹具，向 `POST /team` 发送 JSON 并校验嵌套的 `team.name` 返回值。另执行实际应用的 `route:list --json`。以 `919ce389a` 为基线，Windows x64、Rust 1.95.0 的 `controller_resource_registration` 7 项、同目标严格 Clippy、三语站点构建和浏览器检查 12 组通过。

## 单例资源控制器（Windows，2026-11-27）

以 `4ef5fea9a` 为基线补齐普通单例、可创建或可删除单例及 API 单例的三语章节。使用项目已有 Router 和 Facade 入口。真实 TCP 验证 14 个成功请求与 6 个 404／405 请求，涵盖固定 URL、父级占位符、创建和删除动作及 API 表单过滤。实际 Artisan `route:list --json` 核对五组共 19 条路由及其名称。[固定教程](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/controllers.md#singleton-resource-controllers)

Windows x64、Rust 1.95.0 的 `cargo test --locked -p openrust-framework --test controller_resource_registration -- --nocapture`（7 项）、同目标严格 Clippy、改动文件格式检查、三语站点构建及 Controllers 专项浏览器检查（12 组）通过。输出位于 `target/tmp/controllers-win/singleton-tutorial-*.log`。

## 动作多服务注入（Windows，2026-11-27）

以 `a098f24af` 为基线。固定教程的动作可同时接收请求、服务和路由参数。借鉴 Axum 的元组解析，`ControllerDispatcher::with_dependencies` 和 `ResourceController::action_with_dependencies` 在当前请求作用域依序解析服务。每个元组支持最多八项与嵌套组合。查询 `origin/v0.x` 未发现独立的控制器分派模块。[固定教程](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/controllers.md#method-injection) · [Axum 元组解析](https://github.com/tokio-rs/axum/blob/axum-v0.8.4/axum-core/src/extract/tuple.rs)

真实 TCP 的 PUT 和资源 PATCH 同时验证构造依赖、同步与异步动作依赖、请求正文与命名参数。缺少服务时返回 500，后续服务与动作均未执行。实际 Artisan 路由表包含两个登记入口。Windows x64、Rust 1.95.0 上控制器相关目标 9 项、MySQL 8.4.13 的 Precognition 回归 8 项、这三个目标的严格 Clippy、改动文件格式、三语构建和 12 组浏览器检查通过。Precognition 的官方前端夹具在该命令中有 1 项标记为忽略。验收日志为 `target/tmp/controllers-win/multi-injection-*.log`。

## 控制器简介（Windows，2026-11-27）

以 `cb5f85884` 为基线补齐三语简介，说明如何按 Rust 类型组织相关 HTTP 动作，以及应用的默认控制器目录。Windows x64、Rust 1.95.0 的独立 Artisan 测试 `controller_generator::actual_artisan_publishes_and_uses_controller_templates` 验证 `make:controller` 将控制器生成到 `app/http/controllers`，三语站点构建及 12 组浏览器检查通过。首次运行误带隔离的 Tinker 动态库探测配置，恢复仓库的原始 Cargo 清单后复验通过。日志位于 `target/tmp/controllers-win/controller-introduction-*.log`。[固定教程](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/controllers.md#introduction)

## 控制器策略参数（Windows，2026-11-27）

以 `2b412d813` 为基线，控制器中间件可直接接受配置好的 `Authorize`。新增 `with_route_parameter` 按调用顺序追加路由参数，让 Gate 先接收模型类型标记，再接收已绑定的父模型。实际控制器 HTTP 在 SQLite、MySQL 8.4.13 与 PostgreSQL 18.7 分别通过允许、403 拒绝与 404 缺失绑定的用例。同目标严格 Clippy 和改动文件格式检查通过，日志位于 `target/tmp/controllers-win/controller-policy-*.log`。授权属性语法继续列为待办。

## 默认嵌套关系（Windows，2026-11-27）

以 `f9da8a99d` 为基线。作用域绑定将子路由参数转换为小驼峰复数，再到父模型的 `NamedRelations` 中查找同名关系。复用现有 `HasMany::resolve_route_binding`，按实际父记录的关系、连接和作用域查询，保留子模型的显式覆盖。未注册关系或关联模型类型不符时终止解析。其他关系类型的默认入口继续单列。[固定框架](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Model.php#L2412-L2435)

Windows x64 与 Rust 1.95.0 上 `eloquent_route_binding` 的 SQLite 和 MySQL 8.4.13 真 HTTP 分别通过，覆盖同父／跨父、命名参数、自定义字段、软删除、关闭作用域、三级绑定和 Artisan 路由表。同目标严格 Clippy、逐文件格式检查、三语构建与 12 组浏览器检查通过，日志位于 `target/tmp/controllers-win/named-binding-*.log`。

## 透过关系的作用域绑定（Windows，2026-11-27）

以 `a538096dc` 为基线，为 `HasManyThrough` 与 `HasOneThrough` 复用带中间表关联、父级约束及中间模型软删除过滤的查询。通过下划线路由参数推断小驼峰关系名，使用自定义 `uuid` 字段选择返回模型。Windows x64、Rust 1.95.0 的 SQLite 和 MySQL 8.4.13 实际 HTTP 覆盖正确父级、跨父级 404 和已软删除中间模型 404。严格 Clippy 及改动文件格式检查通过，日志在 `target/tmp/controllers-win/through-binding-*.log`。

## 中间表关系的作用域绑定（Windows，2026-11-27）

以 `3fe401d19` 为基线，`BelongsToMany` 与 `MorphToMany` 通过已有中间表查询选择绑定记录，在模型 retrieved 事件之前水合中间表。Windows x64、Rust 1.95.0 的 SQLite 和 MySQL 8.4.13 真实 HTTP 验证自定义 `slug`、中间表加载以及跨父级、错误类型和已软删除模型的 404。相关目标严格 Clippy 与改动文件格式检查通过，日志在 `target/tmp/controllers-win/pivot-binding-*.log`。

## 直接与多态命名关系（Windows，2026-11-27）

以 `26cb152de` 为基线补齐 `HasOne`、`BelongsTo`、`MorphOne` 和 `MorphMany` 的命名路由绑定。关系查询保留外键、当前父模型连接、单一选择条件和多态类型限制。SQLite 和 MySQL 8.4.13 真实 HTTP 验证自定义字段、正确父级、跨父级、空外键和错误多态类型。Windows x64、Rust 1.95.0 的同目标严格 Clippy 与逐文件格式检查通过，日志在 `target/tmp/controllers-win/typed-binding-*.log`。动态 `MorphTo` 关系等待单独核对。

## 动态 MorphTo 的作用域绑定（Windows，2026-11-27）

以 `bcb4e4fc7` 为基线接通 `NamedRelations::morph_to`。根据父模型的类型标记选择目标，在限定外键的查询上应用自定义路由字段。SQLite 与 MySQL 8.4.13 的真实 HTTP 覆盖正确目标、错误字段、空外键和不同目标类型。Windows x64、Rust 1.95.0 的严格 Clippy、逐文件格式检查、三语构建和浏览器检查 12 组通过，见 `target/tmp/controllers-win/morph-binding-*.log`。

## 控制器中间件排除声明（Windows，2026-11-27）

以 `3e18b7433` 为基线，`ControllerMiddleware::without` 可按动作筛选排除项。普通控制器与资源控制器均复用路由中间件排除流程。真实 HTTP 验证控制器动作可排除组内中间件，且全局中间件仍执行。Artisan 路由表、`controller_resource_middleware` 2 项、同目标严格 Clippy 和逐文件格式检查通过。属性语法继续单列，日志在 `target/tmp/controllers-win/controller-exclusions-*.log`。

## 控制器属性（Windows，2026-11-27）

以 `b3a31c0e8` 为基线，Rust `#[controller]` 过程宏收集控制器 impl 与各动作的 `middleware`、`without_middleware` 和 `authorize` 声明。复用现有控制器声明、路由管线及 Gate，支持别名、内联闭包、动作过滤和基础控制器声明。直接路由通过 `with_middleware` 选择动作，资源路由通过 `with_controller_middleware` 应用。排除参数使用项目的路由别名。[固定教程](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/controllers.md#middleware-attributes) · [Rust 过程宏](https://doc.rust-lang.org/reference/procedural-macros.html#attribute-macros)

Windows x64、Rust 1.95.0 的 `controller_resource_middleware` 2 项验证真实 HTTP 顺序、继承的排除项、全局中间件及 Artisan 路由表。授权属性通过 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 的实际允许、403 与绑定 404。相关测试目标与宏包严格 Clippy、逐文件格式检查、三语构建和浏览器检查 12 组通过。日志位于 `target/tmp/controllers-win/controller-attrs-*.log`。
