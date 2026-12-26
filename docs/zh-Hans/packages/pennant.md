# Pennant

Pennant 会从所有应用迁移组查找 `feature::table!()`，各组总共只能声明一次。类型化存储配置错误会在启动时返回 `StartupError::Features`。

## 安装 {#installation}

在应用 Cargo.toml 中启用 `pennant` feature。通过 `./artisan` 运行时，将 `"pennant"` 加入 `[features].default` 并保留已有功能。包发现自动加载 `PennantServiceProvider`，默认应用无需追加 Provider 注册。

## 配置 {#configuration}

默认存储为 `database`，通过 `PENNANT_STORE` 选择；`array` 仅在当前生命周期保存状态。数据库默认表为 `features`，特性名称与作用域构成唯一键。需要定制时发布配置：

```sh
./artisan vendor:publish --tag=pennant-config
./artisan migrate
```

配置归属扩展包。发布的 Rust 配置需要接入编译型配置加载器并重新构建；仅发布不会执行新的 Rust 文件。命中配置缓存时使用缓存值，跳过包环境读取。Provider 登记默认表迁移，启动时不查询数据库。使用自定义表或连接时，由应用提供匹配的迁移。

## 定义特性 {#defining-features}

在 Pennant 启动后的应用 Provider 中登记定义。解析器接收拥有所有权的 `Scope`，返回 JSON 值；`define_value` 定义常量。定义在应用内共享，解析值归属于当前 HTTP 请求、Artisan 调用或队列任务。

```rust
let store = app.make::<openrust_pennant::FeatureManager>().await?.store(None)?;
store.define_value("new-api", serde_json::json!(true))?;
store.define("theme", std::sync::Arc::new(|scope| Box::pin(async move {
    Ok(serde_json::json!(if scope == openrust_pennant::Scope::Null { "default" } else { "blue" }))
})))?;
```

## 判断特性 {#checking-features}

只有 JSON `false` 表示关闭。`null`、零、空字符串和数组均为开启。未知特性返回 false 并发出 `UnknownFeatureResolved`，不会持久化此回退值。`all_are_active` 要求每个作用域的全部特性开启；`some_are_active` 要求每个作用域至少有一个匹配特性。

两个操作并发解析同一特性和作用域时，双方使用先保存的值。后续仍可通过显式激活替换该值。

```rust
let user = store.r#for("user-42");
let enabled = user.active("new-api").await?;
let theme = user.value("theme").await?;
user.load_missing(&["new-api", "theme"]).await?;
let both = user.all_are_active(&["new-api", "theme"]).await?;
```

## 作用域 {#scopes}

使用 `for` 显式选择作用域，`Scope::from_model` 转换 Eloquent 模型，`globally` 选择单一全局作用域。全局与匿名作用域彼此独立。模型默认以具体 Rust 类和主键标识；`use_morph_map(true)` 将类部分切换为配置的 morph 别名。`FeatureScopeSerializeable` 配合 `Scope::from_serializable` 自定义序列化；`FeatureScopeable` 配合 `for_scopeable` 按所选 store 转换标识。

默认作用域读取原生认证已解析的身份。使用懒加载 guard 时，先调用 `Feature::for_request(request).await?` 再判断，或先运行认证中间件。`EnsureFeaturesAreActive` 会主动解析默认 guard。非 HTTP 场景请显式指定作用域，或配置 `FeatureManager::resolve_scope_using`。

## 类型化特性 {#typed-flags}

启用 `pennant` 后，用 `openrust::feature::flag` 声明类型化特性。使用 `&Scope` 接收已识别的作用域，使用 `Option<&Scope>` 处理游客，省略作用域参数可声明应用级特性。自定义作用域通过 `HasFeatures` 提供稳定的 `ScopeKey`。实现了 `Authenticatable` 的类型会用用户标识生成作用域键。

```rust
use openrust::feature::{self, flag};

#[flag(name = "checkout-preview")]
fn checkout_preview() -> bool {
    false
}

async fn preview_enabled() -> openrust::Result<bool> {
    feature::active(checkout_preview).await
}
```

特性返回 `bool` 或表示丰富值的 `Option<T>`，可以使用异步函数和 `openrust::Result`。默认函数执行时解析 `Inject<T>` 和 `Section<T>`。使用 `before = function` 为每次检查提供临时覆盖。选择 `array` 存储时，类型化特性值保存在应用实例的内存中。


在应用上下文中使用 `feature::fake(flag, value)` 或 `feature::fake_using(flag, |scope| ...)`。替身在该应用实例中优先于 `before` 和存储值。`feature::load(flag, scopes)` 批量读取尚需查询的作用域，将结果保留在当前请求或任务上下文中。下一次进入上下文时重新读取存储。

并发首次解析类型化特性时，同一作用域内先写入的有效值优先。如果存储的 JSON 格式错误或不再匹配特性类型，类型化检查可以重新解析并写入替代值。数据库存储在写连接上核对当前值，仅更新本次读到的失效值。如果另一个请求在修复期间写入有效值，本次检查会采用该值。修复成功时记录警告。

使用 `feature::find(name)` 查找编译期特性，或通过 `scope.features().find(name).await?` 同时查找当前存储声明的特性。`feature::defined()` 按存储名列出编译期特性，`scope.features().all().await?` 读取当前作用域的值。按名获得特性后，可用 `is_for::<Scope>()` 核对作用域，用 `is_rich()` 判断是否接收丰富值。`feature::everyone()` 批量更新或清除各作用域已保存的值，首次遇到的作用域仍通过解析器取值。

导入 `openrust::prelude::*` 后，用户模型、`Option<User>` 和 `Option<&User>` 均可调用 `.features()`。通过名称查找特性并调用 `activate_with` 时，无效的 JSON 值会返回 HTTP 422，存储保留原值。

逐步发布时，在带作用域的特性解析器中调用 `openrust::lottery::Lottery::odds(1, 10).draw()`。首次结果按作用域保存，后续检查继续使用，直到清除该值。应用级抽样测试控制影响新的解析。

## 类型化特性存储 {#typed-feature-stores}

类型化特性解析注入服务失败时，诊断会包含特性名称。服务返回的应用错误保留 HTTP 状态码和响应头。解析失败时不会保存特性值，下次检查可以重试。

使用 `Section<openrust::config::features::Features>` 读取实际配置，其中包含 `store`、`connection` 和 `table`。存储枚举 `Store` 区分 `Memory`、`Database` 和 `Custom(name)`。特性解析器可以将此配置段作为注入参数。存储名称重复会导致启动失败，错误会列出两处 Rust 声明。

用 `FEATURE_STORE=memory` 选择应用实例内的内存存储，用 `FEATURE_STORE=database` 选择数据库存储。`DB_FEATURE_CONNECTION` 选择数据库连接，`DB_FEATURE_TABLE` 默认为 `features`。自定义表或连接需要部署相应迁移。省略 `FEATURE_STORE` 和数据库设置时，既有应用可以继续用 `PENNANT_STORE` 选择类型化特性的存储。

在 `testing` 环境中，应用未指定存储时，类型化特性默认使用内存。显式存储配置优先。

要由应用管理标准特性表，在 `database/migrations/` 的 Rust 迁移中写入 `openrust::feature::table!();`，然后执行 `./artisan migrate`。该宏创建 `features` 表和 `(name, scope)` 唯一索引，并支持回滚。如果包迁移已经建表，原迁移记录继续覆盖该表。

实现 `openrust::feature::FeatureStore`，以特性名和 `ScopeKey` 为键读写 JSON 文本。在 `with_services` 内通过 `services.features().extend("remote", factory)` 注册工厂，再设置 `FEATURE_STORE=remote`。驱动名称不区分大小写。选中的工厂接收应用容器，启动时执行一次。工厂返回错误会使应用启动失败。

通过 `FeatureStore::defined_for` 返回存储自行定义的名称。作用域的 `find` 和 `all` 会包含这些特性，缺少存储值时读取为未启用。显式启用会写入存储。`feature::everyone()` 可更新已有记录或跨作用域清除值。

## 路由要求启用类型化特性 {#require-feature}

使用 `.middleware(...)` 将 `RequireFeature::new(checkout_preview)` 加到路由。中间件可检查全局特性，也可解析当前用户并检查用户作用域的特性。参数为 `&User` 的特性对游客视为未启用，参数为 `Option<&User>` 的特性可以定义游客的结果。路由需要多项特性时可以挂载多个中间件实例。

特性未启用时默认返回 HTTP 400，调试响应会包含特性的存储名称。使用 `RequireFeature::new(checkout_preview).otherwise(upgrade)` 可运行备用路由处理器，它可以读取原请求的参数和注入服务。团队等其他作用域由应用中间件解析，再调用 `scope.features().active(flag).await?`。

## 与 Blade 共享特性 {#share-features}

将 `openrust::feature::ShareFeatures::<User>::new()` 加到路由或 Web 中间件组。每个请求会批量读取当前用户或游客的特性以及全局特性。同一请求后续的类型化检查会复用已加载的存储值。

自定义 `FeatureStore::get_many` 每次收到按字典序排列且去重后的特性名称。同名外部特性仍会按各自的作用域键读取。

```blade
@if(feature('checkout-preview'))
    <a href="/checkout">试用新版结账</a>
@endif
```

`feature(name)` 在特性未启用时返回 `false`，启用时返回其 JSON 值。请使用特性的存储名称。路由缺少 `ShareFeatures`、特性未知或特性属于其他类型的作用域时，模板会报告渲染错误。

## 类式特性 {#feature-classes}

实现 `FeatureDefinition`，用 `define_class` 登记异步工厂。工厂可以解析容器依赖。`name` 指定自定义名称；`accepts_null_scope` 显式替代 PHP 参数反射。`before` 返回非空结果时覆盖已存储值，但不会持久化覆盖值。已有缓存优先；`flush_cache` 后重新运行钩子。`before` 返回 `None` 时交由驱动处理。

```rust
use openrust_pennant::{FeatureDefinition, FeatureFuture, Scope};
use serde_json::Value;
use std::sync::Arc;

struct NewApi;
impl FeatureDefinition for NewApi {
    fn name() -> &'static str { "new-api" }
    fn resolve<'a>(&'a self, _scope: &'a Scope) -> FeatureFuture<'a, Value> {
        Box::pin(async { Ok(Value::Bool(true)) })
    }
}
// Application Provider:
store.define_class(|| Box::pin(async { Ok(Arc::new(NewApi)) }))?;
```

Rust 模块和工厂在编译时注册，不提供 PHP 运行时类扫描、反射和宏。枚举通过明确的字符串表示传入。工厂延迟执行，定义特性不会解析依赖。

`store.discover` 接收编译后的注册函数。通过 `store.instance::<NewApi>().await?` 取得类型明确的类实例，调用应用自定义方法。`is_valid_for_scope` 控制 `all` 与 `load_all` 包含哪些定义。Eloquent 模型导入 `openrust_pennant::concerns::HasFeatures` 后可调用 `features(store)`。`define_lottery` 复用原生 `Lottery`，与其他定义一样保存首次解析结果。

## 修改状态 {#updating-values}

激活操作写入所选作用域。`activate_for_everyone` 更新已存储作用域；首次遇到的新作用域仍使用解析器。`forget` 删除状态，使其重新解析。`flush_cache` 会清除 array 驱动已解析状态，数据库驱动保留持久值。

```rust
user.activate("new-api").await?;
user.activate_with_value(&["theme"], serde_json::json!("green")).await?;
user.deactivate("new-api").await?;
user.forget(&["theme"]).await?;
store.activate_for_everyone("new-api", serde_json::json!(true)).await?;
```

## 中间件 {#middleware}

在原生路由组中用 `Arc::new(...)` 添加 `EnsureFeaturesAreActive::using(["new-api"])`。特性关闭时返回 HTTP 400。`when_inactive` 接收当前中间件实例的异步响应回调。按路由需要配置认证／会话中间件。

## 命令 {#commands}

`pennant:feature` 在 `app/features` 创建 Rust 类；请声明其模块并在 Provider 注册工厂。`stubs/feature.rs.stub` 可覆盖模板。除非传入 `--force`，已有文件会保留。清理命令删除存储值并保留定义；`pennant:clear` 是 `pennant:purge` 的别名。部署后通过 `./main artisan` 执行。

运行 `./artisan feature:purge` 清理当前类型化特性存储中的值。传入存储名称可清理指定特性。重复传入 `--except=name` 可保留各指定特性，使用 `--except-defined` 可保留代码声明的全部特性。使用 `FEATURE_STORE=memory` 时，每个进程各自持有特性值。

```sh
./artisan pennant:feature NewApi
./artisan pennant:purge new-api theme
./artisan pennant:purge --except=new-api --except=theme
./artisan pennant:purge --except-registered --store=database
./artisan pennant:clear
```

## 自定义驱动与事件 {#drivers-and-events}

通过 `FeatureManager::extend` 为配置驱动登记创建器，实现包含批量读取的原生 `Driver` 契约。`stored` 是可选能力，默认报告不支持；提供批量写入实现后才启用 `supports_set_all`，否则逐项写入并在每项后发出事件。创建器不得递归解析自身 store。事件使用原生 Dispatcher：`FeatureResolved`、`FeatureRetrieved`、`UnknownFeatureResolved`、`UnexpectedNullScopeEncountered`、`FeatureUpdated`、`FeatureUpdatedForAllScopes`、`FeatureDeleted`、`FeaturesPurged` 和 `AllFeaturesPurged`。缓存命中同样发出读取事件；监听失败向调用方传播。
