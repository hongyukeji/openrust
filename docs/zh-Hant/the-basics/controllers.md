# 控制器

## 簡介 {#introduction}

控制器把相關的 HTTP 動作組織在同一個 Rust 型別中。例如，團隊控制器可以定義檢視及更新團隊的動作。應用程式控制器放在 `app/http/controllers`，這也是 `artisan make:controller` 的預設輸出目錄。為每個動作註冊對應路由。

## 定義與註冊控制器 {#writing-controllers}

### 基礎控制器 {#basic-controllers}

在應用程式的服務提供者中綁定控制器。將具型別的方法交給 `ControllerDispatcher::new`，再把分派器傳給路由。處理請求時，分派器從目前應用程式的容器解析控制器。

以下範例綁定 `TeamController`，並註冊一個讀取巢狀輸入的控制器方法。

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

將 `Box::new(TeamProvider)` 加入應用程式服務提供者，並將 `register` 設為 Web 路由註冊回呼。

### 單動作控制器 {#single-action-controllers}

透過 Artisan 產生只負責一個動作的控制器。

```sh
./artisan make:controller ProvisionServer --invokable
```

產生的型別實作 `InvokableController`。用 `ControllerDispatcher::<ProvisionServer>::invokable()` 註冊路由，並在應用程式容器中繫結控制器。分派器呼叫 `invoke`，可接受實作 `Responsable` 的回應型別。

```rust
Route::post("/server", ControllerDispatcher::<ProvisionServer>::invokable())?;
```

產生的固有方法 `invoke` 承載應用程式動作。先前發布的自訂單動作範本可實作該 trait 並委派給既有方法。

## 控制器中介層 {#controller-middleware}

實作 `HasMiddleware` 可在控制器內宣告路由中介層。名稱透過目前應用程式的別名和群組解析。用 `only`、`except` 依動作篩選，也可用 `from_fn` 加入內嵌非同步中介層。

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

註冊型別化分派器時指定動作名稱，Rust 用這個名稱篩選宣告。資源描述元可呼叫 `with_controller_middleware()`，框架會使用資源動作名稱。控制器中介層接在路由與路由群組之後，仍參與正常的路由排除和優先順序處理。

```rust
Route::get(
    "/photos",
    ControllerDispatcher::new(PhotosController::index).with_middleware("index"),
)?;
```

### 中介層屬性 {#middleware-attributes}

在固有 `impl` 上方加上 `#[controller]`。在控制器上用 `#[middleware("auth", only = ["show"])]`，亦可在動作上用 `#[middleware(["audit", "log"])]` 或內聯閉包。先套用控制器宣告，再套用動作宣告。`#[without_middleware("audit")]` 依路由別名排除中介層。`#[controller(base = BaseController)]` 可重用基礎控制器的宣告。

### 授權屬性 {#authorization-attributes}

在動作上加上 `#[authorize("create", PolicyTarget::of::<Comment>(), "post")]`。字串參數指定路由參數，其餘運算式提供型別化值。策略依宣告順序接收參數。

直接註冊動作時使用 `ControllerDispatcher::new(CommentController::store).with_middleware("store")`。註冊資源控制器時使用 `with_controller_middleware()`。

## 資源控制器

使用 `Route::resource("photos", controller)` 或 `Route::api_resource("photos", controller)` 註冊慣例路由。建立 `ResourceController` 時，用 `.action(ResourceAction::Index, PhotosController::index)` 這類型別化方法指標提供所選動作。路由名稱採用 `photos.index`、`photos.show` 等框架慣例，集合及成員的 URL 也依同樣慣例。API 資源預設省略建立和編輯表單路由，也可用 `only` 明確選取這些動作。

註冊時可鏈式呼叫 `only`、`except`、`names` 等資源設定方法。資源會在陳述式結束時註冊。用 `.register()?` 可明確完成註冊，並在該處傳遞註冊錯誤。

使用 `only`、`except` 選取動作，透過 `names` 覆寫路由名稱，透過 `parameters` 覆寫參數名稱。`albums.photos` 這類點號資源會產生巢狀路徑。`shallow` 保留巢狀集合路徑，並將成員路由註冊於 `photos/{photo}`。`scoped` 設定繫結欄位，`configure` 可為個別路由加入中介層或型別化繫結。

批次註冊時，用 `ResourceRegistration::new` 傳入每個資源名稱和型別化控制器描述元。同一批可混用不同控制器型別，框架依陣列順序註冊。

```rust
Route::resources([
    ResourceRegistration::new("photos", photos()),
    ResourceRegistration::new("posts", posts()),
])?;
```

### 註冊資源處理器 {#handler-resources}

用 `resource!(blog_posts)` 註冊處理器模組已定義的常規動作。用 `resource!(blog_posts::{index, show})` 指定動作並保留列出的順序。路由回呼的 Router 參數命名為 `route`。巢狀模組產生巢狀路徑，模組名稱中的底線在 URL 中轉換為連字號。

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

處理器名稱不採用動作慣例時，可建構 `Resource` 並傳給 `route.resource()`。回傳的 `ResourceRoutes` 支援 `except`、`single`、`shallow`、`parameters`、資源層級模型繫結和中介軟體。回傳值離開作用域時登記路由。需要立即處理設定錯誤時，呼叫 `register()`。

### 部分資源路由 {#restful-partial-resource-routes}

用 `only` 選取動作，或用 `except` 排除指定動作。請為最後保留的動作提供處理器。

```rust
Route::resource(
    "partial/photos",
    controller.only(&[ResourceAction::Index, ResourceAction::Show]),
)?;
```

### 巢狀資源 {#restful-nested-resources}

用點號表示巢狀關係。專案筆記的成員路徑為 `/projects/{project}/notes/{note}`。

```rust
Route::resource("projects.notes", controller)?;
```

### 淺層巢狀 {#shallow-nesting}

當子資源識別碼足以定位成員時，用 `shallow`。集合路由保留父路徑，成員路由使用 `/comments/{comment}`。

```rust
Route::resource("photos.comments", controller)?.shallow();
```

### 命名資源路由 {#restful-naming-resource-routes}

用 `names` 設定整組路由名稱覆寫。用 `name` 更改一個動作的名稱並保留其他覆寫。

```rust
Route::resource(
    "titles/photos",
    controller
        .names(&[(ResourceAction::Create, "photos.build")])
        .name(ResourceAction::Show, "photos.exhibit"),
)?;
```

### 命名資源路由參數 {#restful-naming-resource-route-parameters}

用 `parameters` 設定整組參數別名。用 `parameter` 更改一個資源的別名並保留其他別名。

```rust
Route::resource(
    "custom/accounts.users",
    controller
        .parameters(&[("accounts", "tenant"), ("users", "admin_user")])
        .parameter("users", "operator"),
)?;
```

### 本地化資源 URI {#restful-localizing-resource-uris}

註冊資源前呼叫 `Route::set_resource_verbs(&[("create", "new"), ("edit", "change")])?`。隨後註冊的一般資源與單例資源會使用這些 URI 路徑區段。路由名稱和控制器動作仍用 `create` 和 `edit`。用 `Route::resource_verbs()` 讀取目前的對應設定，更新會與目前設定合併。

### 補充資源路由 {#restful-supplementing-resource-controllers}

可為資源單獨註冊一個字面路徑。同一 HTTP 方法及網域群組內，`/photos/popular` 一律優先於 `/photos/{photo}`，與兩條路由的宣告順序無關。

```rust
Route::get("/photos/popular", popular)?;
Route::resource("photos", controller)?;
```

### 限制巢狀資源的模型繫結 {#scoping-nested-resources}

用 `scope_bindings()` 確保巢狀模型隸屬於已繫結的父模型，使用預設路由鍵時也受約束。`scoped(&[])` 同樣啟用作用範圍，並清除資源的欄位覆寫。請為每個參數註冊對應的模型型別。

```rust
Route::resource("accounts.posts", controller)?
    .scope_bindings()
    .register()?;
```

### 限制資源路由的模型繫結 {#restful-scoping-resource-routes}

使用參數名稱和欄位名稱組成的鍵值對覆寫繫結欄位。未指定欄位的巢狀模型繼續使用預設路由鍵，並受父模型約束。再次呼叫 `scoped` 會取代欄位清單。

```rust
Route::resource("accounts.posts.notes", controller.scoped(&[("post", "slug")]))?;
```

`without_scoped_bindings()` 關閉該資源所有動作的父子約束，並保留 `{post:slug}` 等已設定欄位。資源上最後一次啟用或關閉作用範圍的設定會覆寫路由群組設定。單一動作可在 `configure` 中個別設定。

在父模型的 `NamedRelations` 中註冊型別化關聯，例如用 `nested` 註冊 `HasMany`，或用 `morph_to` 註冊 `MorphTo`。啟用範圍繫結時，OpenRust 將子參數名稱轉為小駝峰並取複數。例如 `{post:slug}` 使用父模型的 `posts` 關聯，並依 `slug` 查詢子模型。自訂解析可在子模型實作 `resolve_child_route_binding`。在 `configure` 中呼叫 `without_scoped_bindings()` 可關閉單一路由的父子範圍。

### 自訂找不到模型時的行為 {#customizing-missing-model-behavior}

用 `missing` 處理檢視、編輯、更新或刪除路由中找不到的模型。回呼在模型繫結階段執行。清單、建立表單與儲存保留預設處理，巢狀資源找不到父模型時也一樣。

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

### 軟刪除模型 {#soft-deleted-models}

用 `with_trashed()` 允許檢視、編輯與更新繫結軟刪除模型。用 `with_trashed_for` 指定動作，例如允許刪除動作繫結軟刪除模型。空清單採用預設動作。一般資源和 API 資源都支援這兩個入口。

```rust
use openrust::routing::{ResourceAction, ResourceController};

fn show_trashed<C>(controller: ResourceController<C>) -> ResourceController<C> {
    controller.with_trashed_for(&[ResourceAction::Show])
}
```

用 `Route::soft_deletable_resources` 為整批資源套用預設的軟刪除動作集合。各控制器描述元仍須註冊對應的模型型別。

```rust
Route::soft_deletable_resources([
    ResourceRegistration::new("archive/photos", photos()),
    ResourceRegistration::new("archive/posts", posts()),
])?;
```

### 指定資源模型 {#specifying-the-resource-model}

傳入 `--model=Photo`，產生的成員動作會從路由讀取型別化的 `Photo`。註冊資源時，請在對應路由的 `photo` 參數設定模型繫結。缺少模型時，產生器可呼叫 `make:model` 建立。

```sh
./artisan make:controller PhotoController --model=Photo --resource
```

巢狀資源使用 `--parent=Album`，產生的動作從 `album` 路由參數讀取型別化的父模型。在父 Rust 模組中宣告模型和控制器檔案。

### 產生表單請求 {#generating-form-requests}

指定模型並傳入 `--requests` 可產生 `StorePhotoRequest` 和 `UpdatePhotoRequest`。宣告兩個請求模組，並用 `ResourceController::action_with_form_request` 註冊產生的儲存與更新動作。在產生的表單請求中編輯授權及驗證規則。

```sh
./artisan make:controller PhotoFormController --model=Photo --resource --requests
```

巢狀範本繼續使用一般請求參數，並產生表單請求檔案供應用程式使用。既有請求檔案會保留，使用 `--force` 重新產生控制器時也一樣。

### API 資源路由 {#api-resource-routes}

用 `Route::api_resources` 批次註冊 API 控制器，預設省略建立與編輯表單。用 `./artisan make:controller PhotoController --api` 產生 API 控制器動作。

```rust
Route::api_resources([
    ResourceRegistration::new("api/photos", photos()),
    ResourceRegistration::new("api/posts", posts()),
])?;
```

### 單例資源控制器 {#singleton-resource-controllers}

用 `Route::singletons` 或 `Route::api_singletons` 批次註冊。每項用 `ResourceRegistration::new(name, controller)` 建構，按傳入順序註冊並套用各控制器的生命週期選項。

用 `Route::singleton("profile", controller)` 在固定 URL 註冊單一資源。預設的檢視、編輯與更新動作對應 `GET /profile`、`GET /profile/edit` 和 `PUT/PATCH /profile`。也可用 `only` 明確選取已啟用的動作。

`albums.thumbnail` 這類巢狀單例使用父資源參數及固定的子路徑。啟用 `shallow` 後，檢視與儲存仍採用巢狀路徑，編輯、更新與刪除採用獨立的子路徑。

#### 可建立的單例資源 {#creatable-singleton-resources}

`Route::singleton("albums.thumbnail", controller.creatable())` 還會註冊 `GET /albums/{album}/thumbnail/create`、`POST /albums/{album}/thumbnail` 和 `DELETE /albums/{album}/thumbnail`。若只需在預設動作上加入刪除，用 `Route::singleton("avatar", controller.destroyable())`。

#### API 單例資源 {#api-singleton-resources}

`Route::api_singleton("api/profile", controller)` 註冊檢視和更新。`Route::api_singleton("api/albums.thumbnail", controller.creatable())` 還會註冊儲存和刪除。兩組預設 API 動作均省略建立和編輯表單頁。

### 資源控制器的中介層 {#middleware-and-resource-controllers}

用 `middleware` 為所有動作設定路由中介層，用 `middleware_for` 為指定動作設定額外中介層。再次設定同一動作會取代該動作的專用清單。參數使用已註冊的中介層名稱或群組名稱。

```rust
Route::resource(
    "articles",
    controller
        .middleware(&["audit", "editor"])
        .middleware_for(&[ResourceAction::Show, ResourceAction::Update], &["log"])
        .without_middleware_for(&[ResourceAction::Show], &["editor"]),
)?;
```

用 `without_middleware_for` 從指定動作移除中介層，用 `without_middleware` 從所有動作移除中介層。一般、API 和單例資源均可使用這些方法，全域中介層仍會執行。

為處理器資源加入多個中介層時，可傳入元組或 `MiddlewareGroup::new().with(...)`。單一路由和路由群組也接受這兩種寫法。用 `middleware_for` 設定單一動作的限制，用 `without_middleware_for::<T>` 從指定動作排除該型別，包括繼承的路由中介層。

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

## 控制器依賴注入 {#dependency-injection-and-controllers}

### 建構函式注入 {#constructor-injection}

在控制器的容器綁定中解析建構函式依賴。請求抵達時，分派器透過該綁定建構控制器。

### 方法注入 {#method-injection}

用 `ControllerDispatcher::with_dependency(TeamController::update)` 註冊帶有依賴的型別化動作。動作接收 `&mut Request`，以及從目前應用程式容器解析的 `Arc<D>`。使用 `request.route("id")` 讀取具名路由參數。

動作在 `&mut Request` 之後接收 `(Arc<TeamRepository>, Arc<AuditLog>)` 等相依服務元組時，用 `ControllerDispatcher::with_dependencies(TeamController::update)` 註冊。透過資源控制器註冊動作時，用 `ResourceController::action_with_dependencies`。應用程式容器在目前的請求範圍依宣告順序解析元組，解析失敗時中止分派。每個元組最多八項，可以巢狀組合。
