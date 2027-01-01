# 控制器

## 简介 {#introduction}

控制器把相关的 HTTP 动作组织在同一个 Rust 类型中。例如，团队控制器可以定义查看和更新团队的动作。应用控制器放在 `app/http/controllers`，这也是 `artisan make:controller` 的默认输出目录。为每个动作注册相应路由。

## 定义与注册控制器 {#writing-controllers}

### 基础控制器 {#basic-controllers}

在应用服务提供者中绑定控制器。将类型化方法交给 `ControllerDispatcher::new`，再把分发器传给路由。处理请求时，分发器从当前应用容器解析控制器。

下面的示例绑定 `TeamController`，并注册一个读取嵌套输入的控制器方法。

```rust
use std::sync::Arc;

use openrust::{
    contracts::{container::Container as _, foundation::Application as _},
    foundation::Application,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{ControllerDispatcher, RoutingError},
    support::{ProviderResult, ServiceProvider, facades::Route},
};

struct TeamController;

impl TeamController {
    fn show<'a>(&'a self, request: &'a mut Request) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let team = request.input(Some("team.name")).await?;
            Response::json(StatusCode::OK, team)
        })
    }
}

struct TeamProvider;

impl ServiceProvider for TeamProvider {
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            app.container().bind::<TeamController, _>(|_| Ok(Arc::new(TeamController)))?;
            Ok(())
        })
    }
}

fn register() -> Result<(), RoutingError> {
    Route::post("/team", ControllerDispatcher::new(TeamController::show))?;
    Ok(())
}
```

将 `Box::new(TeamProvider)` 加入应用服务提供者，并将 `register` 设为 Web 路由注册回调。

### 单动作控制器 {#single-action-controllers}

通过 Artisan 生成只负责一个动作的控制器。

```sh
./artisan make:controller ProvisionServer --invokable
```

生成的类型实现 `InvokableController`。用 `ControllerDispatcher::<ProvisionServer>::invokable()` 注册路由，并在应用容器中绑定控制器。分发器调用 `invoke`，可接受实现 `Responsable` 的响应类型。

```rust
Route::post("/server", ControllerDispatcher::<ProvisionServer>::invokable())?;
```

生成的固有方法 `invoke` 承载应用动作。以前发布过的自定义单动作模板可实现该 trait 并委托给已有方法。

## 控制器中间件 {#controller-middleware}

实现 `HasMiddleware` 可在控制器内声明路由中间件。名称通过当前应用的别名和组解析。用 `only`、`except` 按动作筛选，也可用 `from_fn` 添加内联异步中间件。

```rust
use openrust::routing::{ControllerMiddleware, HasMiddleware};

impl HasMiddleware for PhotosController {
    fn middleware() -> Vec<ControllerMiddleware> {
        vec![
            ControllerMiddleware::named("auth"),
            ControllerMiddleware::named("audit").only(&["index"]),
            ControllerMiddleware::named("verified").except(&["store"]),
            ControllerMiddleware::from_fn(|request, next| {
                Box::pin(async move { Ok(next.run(request).await) })
            }),
        ]
    }
}
```

注册类型化分发器时指定动作名，Rust 用这个名称筛选声明。资源描述符可调用 `with_controller_middleware()`，框架会使用资源动作名。控制器中间件接在路由与路由组之后，仍参与正常的路由排除和优先级处理。

```rust
Route::get(
    "/photos",
    ControllerDispatcher::new(PhotosController::index).with_middleware("index"),
)?;
```

### 中间件属性 {#middleware-attributes}

在固有 `impl` 上方加 `#[controller]`。在控制器上用 `#[middleware("auth", only = ["show"])]`，也可在动作上用 `#[middleware(["audit", "log"])]` 或内联闭包。先应用控制器声明，再应用动作声明。`#[without_middleware("audit")]` 按路由别名排除中间件。`#[controller(base = BaseController)]` 可复用基础控制器的声明。

### 授权属性 {#authorization-attributes}

在动作上加 `#[authorize("create", PolicyTarget::of::<Comment>(), "post")]`。字符串参数指定路由参数，其余表达式提供类型化值。策略按声明顺序接收参数。

直接注册动作时用 `ControllerDispatcher::new(CommentController::store).with_middleware("store")`。注册资源控制器时用 `with_controller_middleware()`。

## 资源控制器

用 `Route::resource("photos", controller)` 或 `Route::api_resource("photos", controller)` 注册约定路由。创建 `ResourceController` 时，用 `.action(ResourceAction::Index, PhotosController::index)` 这样的类型化方法指针提供所选动作。路由名采用 `photos.index`、`photos.show` 等框架约定，集合和成员的 URL 同样遵循该约定。API 资源默认省略创建和编辑表单路由，也可用 `only` 显式选择这些动作。

注册时可链式调用 `only`、`except`、`names` 等资源配置方法。资源在语句结束时注册。用 `.register()?` 可显式完成注册，并在该处传播注册错误。

用 `only`、`except` 选择动作，用 `names` 覆盖路由名，用 `parameters` 覆盖参数名。`albums.photos` 这样的点号资源会生成嵌套路径。`shallow` 保留嵌套集合路径，并将成员路由注册到 `photos/{photo}`。`scoped` 设置绑定字段，`configure` 可为单条路由接入中间件或类型化绑定。

批量注册时，用 `ResourceRegistration::new` 传入每个资源名和类型化控制器描述符。同一批可以混用不同控制器类型，框架按数组顺序注册。

```rust
Route::resources([
    ResourceRegistration::new("photos", photos()),
    ResourceRegistration::new("posts", posts()),
])?;
```

### 注册资源处理器 {#handler-resources}

用 `resource!(blog_posts)` 注册处理器模块已定义的常规动作。用 `resource!(blog_posts::{index, show})` 指定动作并保留列出的顺序。路由回调的 Router 参数命名为 `route`。嵌套模块生成嵌套路径，模块名里的下划线在 URL 中转换为连字符。

```rust
use openrust::routing::{Resource, Router, RoutingError, resource};

mod blog_posts {
    pub async fn index() -> &'static str { "Blog posts" }
    pub async fn show() -> &'static str { "Blog post" }
}

async fn archived() -> &'static str { "Archived posts" }

fn routes(route: &mut Router) -> Result<(), RoutingError> {
    resource!(blog_posts::{index, show});
    route.resource("archive", Resource::new().index(archived)).register()?;
    Ok(())
}
```

处理器名称不采用动作约定时，可构建 `Resource` 并传给 `route.resource()`。返回的 `ResourceRoutes` 支持 `except`、`single`、`shallow`、`parameters`、资源级模型绑定和中间件。返回值离开作用域时登记路由。需要立即处理配置错误时，调用 `register()`。

### 部分资源路由 {#restful-partial-resource-routes}

用 `only` 选择动作，或用 `except` 排除指定动作。为最终保留的动作提供处理器。

```rust
Route::resource(
    "partial/photos",
    controller.only(&[ResourceAction::Index, ResourceAction::Show]),
)?;
```

### 嵌套资源 {#restful-nested-resources}

用点号表示嵌套关系。项目笔记的成员路径为 `/projects/{project}/notes/{note}`。

```rust
Route::resource("projects.notes", controller)?;
```

### 浅层嵌套 {#shallow-nesting}

当子资源标识足以定位成员时，用 `shallow`。集合路由保留父路径，成员路由使用 `/comments/{comment}`。

```rust
Route::resource("photos.comments", controller)?.shallow();
```

### 命名资源路由 {#restful-naming-resource-routes}

用 `names` 设置整组路由名称覆盖。用 `name` 更改一个动作的名称并保留其他覆盖。

```rust
Route::resource(
    "titles/photos",
    controller
        .names(&[(ResourceAction::Create, "photos.build")])
        .name(ResourceAction::Show, "photos.exhibit"),
)?;
```

### 命名资源路由参数 {#restful-naming-resource-route-parameters}

用 `parameters` 设置整组参数别名。用 `parameter` 更改一个资源的别名并保留其他别名。

```rust
Route::resource(
    "custom/accounts.users",
    controller
        .parameters(&[("accounts", "tenant"), ("users", "admin_user")])
        .parameter("users", "operator"),
)?;
```

### 本地化资源 URI {#restful-localizing-resource-uris}

注册资源前调用 `Route::set_resource_verbs(&[("create", "new"), ("edit", "change")])?`。随后注册的普通资源和单例资源会使用这些 URI 路径段。路由名称和控制器动作仍用 `create` 和 `edit`。用 `Route::resource_verbs()` 读取当前映射，更新会与当前设置合并。

### 补充资源路由 {#restful-supplementing-resource-controllers}

可为资源单独注册一个字面路径。同一 HTTP 方法及域名组内，`/photos/popular` 始终优先于 `/photos/{photo}`，与两条路由的声明顺序无关。

```rust
Route::get("/photos/popular", popular)?;
Route::resource("photos", controller)?;
```

### 限定嵌套资源的模型绑定 {#scoping-nested-resources}

用 `scope_bindings()` 确保嵌套模型属于已绑定的父模型，使用默认路由键时也受约束。`scoped(&[])` 同样启用作用域，并清空资源的字段覆盖。为每个参数注册对应的模型类型。

```rust
Route::resource("accounts.posts", controller)?
    .scope_bindings()
    .register()?;
```

### 限定资源路由的模型绑定 {#restful-scoping-resource-routes}

用参数名和字段名组成的键值对覆盖绑定字段。未指定字段的嵌套模型继续使用自身默认路由键，并受父模型约束。再次调用 `scoped` 会替换字段列表。

```rust
Route::resource("accounts.posts.notes", controller.scoped(&[("post", "slug")]))?;
```

`without_scoped_bindings()` 关闭该资源所有动作的父子约束，并保留 `{post:slug}` 等已配置字段。资源上最后一次启用或关闭作用域的设置覆盖路由组设置。单个动作可在 `configure` 中单独设置。

在父模型的 `NamedRelations` 中注册类型化关系，例如用 `nested` 注册 `HasMany`，或用 `morph_to` 注册 `MorphTo`。启用作用域绑定时，OpenRust 将子参数名转为小驼峰并取复数。例如 `{post:slug}` 使用父模型的 `posts` 关系，并按 `slug` 查找子模型。自定义解析可在子模型实现 `resolve_child_route_binding`。在 `configure` 中调用 `without_scoped_bindings()` 可关闭一条路由的父子作用域。

### 自定义模型未命中的行为 {#customizing-missing-model-behavior}

用 `missing` 处理查看、编辑、更新或删除路由中未找到的模型。回调在模型绑定阶段运行。列表、创建表单和保存保留默认处理，嵌套资源找不到父模型时也一样。

```rust
use openrust::{
    http::{HttpError, HttpFuture, Request, Response},
    routing::ResourceController,
    support::facades::Redirect,
};

fn with_missing_item<C>(controller: ResourceController<C>) -> ResourceController<C> {
    controller.missing(missing_item)
}

fn missing_item(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        Ok(Redirect::route("items.index", &[], Default::default())?.into())
    })
}
```

### 软删除模型 {#soft-deleted-models}

用 `with_trashed()` 允许查看、编辑和更新绑定软删除模型。用 `with_trashed_for` 指定动作，例如允许删除动作绑定软删除模型。空列表采用默认动作。普通资源和 API 资源都支持这两个入口。

```rust
use openrust::routing::{ResourceAction, ResourceController};

fn show_trashed<C>(controller: ResourceController<C>) -> ResourceController<C> {
    controller.with_trashed_for(&[ResourceAction::Show])
}
```

用 `Route::soft_deletable_resources` 为整批资源应用默认的软删除动作集合。各控制器描述符仍须注册对应的模型类型。

```rust
Route::soft_deletable_resources([
    ResourceRegistration::new("archive/photos", photos()),
    ResourceRegistration::new("archive/posts", posts()),
])?;
```

### 指定资源模型 {#specifying-the-resource-model}

传入 `--model=Photo`，生成的成员动作会从路由读取类型化的 `Photo`。注册资源时，对对应路由的 `photo` 参数配置模型绑定。缺少模型时，生成器可调用 `make:model` 创建。

```sh
./artisan make:controller PhotoController --model=Photo --resource
```

嵌套资源使用 `--parent=Album`，生成的动作从 `album` 路由参数读取类型化的父模型。在父 Rust 模块中声明模型和控制器文件。

### 生成表单请求 {#generating-form-requests}

指定模型并传入 `--requests` 可生成 `StorePhotoRequest` 和 `UpdatePhotoRequest`。声明两个请求模块，并用 `ResourceController::action_with_form_request` 注册生成的存储与更新动作。在生成的表单请求中编辑授权和校验规则。

```sh
./artisan make:controller PhotoFormController --model=Photo --resource --requests
```

嵌套模板继续使用普通请求参数，并生成表单请求文件供应用使用。已有请求文件会保留，使用 `--force` 重新生成控制器时也是如此。

### API 资源路由 {#api-resource-routes}

用 `Route::api_resources` 批量注册 API 控制器，默认省略创建和编辑表单。用 `./artisan make:controller PhotoController --api` 生成 API 控制器动作。

```rust
Route::api_resources([
    ResourceRegistration::new("api/photos", photos()),
    ResourceRegistration::new("api/posts", posts()),
])?;
```

### 单例资源控制器 {#singleton-resource-controllers}

用 `Route::singletons` 或 `Route::api_singletons` 批量注册。每项用 `ResourceRegistration::new(name, controller)` 构造，按传入顺序注册并应用各控制器的生命周期选项。

用 `Route::singleton("profile", controller)` 在固定 URL 上注册单个资源。默认的查看、编辑和更新动作对应 `GET /profile`、`GET /profile/edit` 和 `PUT/PATCH /profile`。也可用 `only` 显式选择已启用的动作。

`albums.thumbnail` 这样的嵌套单例使用父资源参数和固定的子路径。启用 `shallow` 后，查看与保存仍使用嵌套路径，编辑、更新和删除使用独立的子路径。

#### 可创建的单例资源 {#creatable-singleton-resources}

`Route::singleton("albums.thumbnail", controller.creatable())` 还会注册 `GET /albums/{album}/thumbnail/create`、`POST /albums/{album}/thumbnail` 和 `DELETE /albums/{album}/thumbnail`。若只需在默认动作上增加删除，用 `Route::singleton("avatar", controller.destroyable())`。

#### API 单例资源 {#api-singleton-resources}

`Route::api_singleton("api/profile", controller)` 注册查看和更新。`Route::api_singleton("api/albums.thumbnail", controller.creatable())` 还会注册保存和删除。两组默认 API 动作均省略创建和编辑表单页。

### 资源控制器的中间件 {#middleware-and-resource-controllers}

用 `middleware` 为所有动作设置路由中间件，用 `middleware_for` 为指定动作设置额外中间件。再次设置同一动作会替换该动作的专用列表。参数使用已经注册的中间件名或组名。

```rust
Route::resource(
    "articles",
    controller
        .middleware(&["audit", "editor"])
        .middleware_for(&[ResourceAction::Show, ResourceAction::Update], &["log"])
        .without_middleware_for(&[ResourceAction::Show], &["editor"]),
)?;
```

用 `without_middleware_for` 从指定动作移除中间件，用 `without_middleware` 从所有动作移除中间件。普通、API 和单例资源均可使用这些方法，全局中间件仍会执行。

为处理器资源添加多个中间件时，可传入元组或 `MiddlewareGroup::new().with(...)`。单条路由和路由组也接受这两种写法。用 `middleware_for` 设置单个动作的限制，用 `without_middleware_for::<T>` 从指定动作排除该类型，包括继承的路由中间件。

```rust
use openrust::{
    http::{MiddlewareGroup, middleware::LimitBody},
    routing::{Action, Resource, Router, RoutingError},
};

fn routes(route: &mut Router, articles: Resource) -> Result<(), RoutingError> {
    route.resource("articles", articles)
        .middleware(MiddlewareGroup::new().with(("auth", LimitBody::megabytes(1))))
        .middleware_for(Action::Update, LimitBody::megabytes(2))
        .register()
}
```

## 控制器依赖注入 {#dependency-injection-and-controllers}

### 构造函数注入 {#constructor-injection}

在控制器的容器绑定中解析构造函数依赖。请求到达时，分派器通过该绑定构造控制器。

### 方法注入 {#method-injection}

用 `ControllerDispatcher::with_dependency(TeamController::update)` 注册带依赖的类型化动作。动作接收 `&mut Request`，以及从当前应用容器解析的 `Arc<D>`。使用 `request.route("id")` 读取命名路由参数。

动作在 `&mut Request` 之后接收 `(Arc<TeamRepository>, Arc<AuditLog>)` 等依赖元组时，用 `ControllerDispatcher::with_dependencies(TeamController::update)` 注册。通过资源控制器注册动作时，用 `ResourceController::action_with_dependencies`。应用容器在当前请求作用域按声明顺序解析元组，解析失败时中止分派。每个元组最多八项，可以嵌套。
