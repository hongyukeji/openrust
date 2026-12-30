# 测试入门

`try_create()` 在启动前预检显式环境配置和 `refresh_database()`。无效的显式环境配置可能返回 `StartupError::Env`。为启动回调加载配置失败时返回 `StartupError::ConfigurationFailed`。在非 `testing` 环境刷新数据库返回 `StartupError::RefreshDatabase`。`create()` 执行相同检查，构造失败时会 panic。继承进程环境且无需提前加载配置时，应用在 `boot()` 加载配置，允许 Artisan 选择环境。

应用在服务提供者和 `booted` 回调执行后检查搜索、队列和工作流的最终配置。回调中的配置修改会用于启动校验。缺少驱动时分别返回 `StartupError::Search`、`StartupError::Queue` 或 `StartupError::Workflow`。搜索配置使用对象。配置中的引擎名必须是非空字符串，前缀为字符串，队列开关为布尔值。启动时使用与任务派发相同的时长解析规则检查 `search.debounce_for` 和 `search.max_wait`。

## 运行测试 {#running-tests}

集成测试放在应用的 `tests/` 或对应 crate 下。使用已提交的锁文件运行工作区测试。

通过 Artisan 运行应用测试，或通过 Cargo 运行所有工作区成员的测试。使用 Artisan 时，可在测试过滤名之前传入 Cargo 选项，并在过滤名之后用 `--` 传入 Rust 测试运行器选项。遇到与 Artisan 同名的 Cargo 选项时，在 `test` 后立即加一个 `--`，例如透传 Cargo 的 `--help`。

```sh
./artisan test --locked --test feature artisan_inspire_prints_an_attributed_quote -- --exact
cargo +1.99.0 test --workspace --locked
```

Artisan 从应用根目录运行 Cargo，实时输出结果并返回 Cargo 的退出状态。优先使用环境中的 `CARGO` 可执行文件，未设置时从可执行文件搜索路径调用 `cargo`。

## 并行测试 {#parallel-tests}

```sh
./artisan test --parallel --processes=4 --locked --test feature
./artisan test --parallel --processes=2 --test feature health -- --exact
./artisan test --parallel --test feature -- --list
```

Cargo 统一构建测试产物，原生运行器列举匹配的 libtest 用例，每个用例在独立子进程执行，`--processes` 限制同时运行的子进程数。每个子进程取得独立字符串 `TEST_TOKEN`。用例失败时命令返回 1，Ctrl+C 返回 130；列举不会执行用例。支持过滤名、`--exact`、`--skip name`、`--ignored`、`--include-ignored`、`--nocapture` 和 `--show-output`，不支持的运行器选项明确报错。普通 `artisan test` 继续透传 Cargo。

在测试 Provider 的 boot 方法内注册钩子，此时已进入所属应用的门面上下文：

```rust
use openrust::{
    contracts::foundation::Application as _,
    support::facades::ParallelTesting,
    testing::ParallelTestError,
};

pub fn register_parallel_hooks() -> Result<(), ParallelTestError> {
    ParallelTesting::set_up_process(|app, token| Box::pin(async move {
        app.config()?.set("testing.token", token)?;
        Ok(())
    }))
}
```

`set_up_test_case`／`tear_down_test_case` 回调接收真实可变 `TestApp`；进程与数据库钩子接收真实应用和 token。`set_up_test_database_before_migrating`、`set_up_test_database` 分别在受管 MySQL 夹具首次迁移准备前后执行；重复重置不重复触发。回调或迁移失败后，重试不会把已有数据库重新当作新建。

生成的功能测试使用 `TestApp::run_parallel_test`。已有功能测试可用它包装测试正文，以执行用例钩子；原生并行子进程还会自动执行进程钩子。正文返回错误或 panic 后仍执行清理。自定义运行器可用 `ParallelTesting::run_process`，也可显式调用六个 `call_*_callbacks` 入口；不要为原生子进程再包一层进程生命周期。

`option`、`token` 保留 false 与字符串的区别。`resolve_options_using(Some(Arc::new(...)))`、`resolve_token_using` 设置所属应用的解析回调，传 None 恢复创建服务时的进程环境快照；解析错误向上传播。原生回调接收具类型应用／夹具参数，其他依赖通过应用解析。回调在注册锁外执行，可重入注册。

默认应用服务在用例回调前，把全局缓存前缀设为 `原前缀 + test_<token>_`；`--without-cache` 保留原配置。存储驱动仍遵循原规则：驱动级前缀优先，文件缓存路径不变，设置前已解析的仓储保留旧前缀，需要时显式 purge。字符串前缀重复设置时保留最初的基值；显式 null 遵循固定的重新捕获行为，通常使用字符串前缀。

启用 `view.compiled` 时，进程创建 `原路径/test_<token>`。设置同时更新配置与已解析的 View／Blade 编译器，先前创建的视图实例也使用新目录。进程正常结束只清理当前 token 子目录，保留父目录和其他 token。缺失或停用的编译路径保持原状；显式 null 在配置更新后可重新捕获。用于路径的自定义 token 若含分隔符或保留字符，会在文件操作前报错。

应用绑定默认启用这些隔离行为。独立构造的 `testing::ParallelTesting::new` 只提供生命周期服务；自定义替换需要标准隔离时，构造后调用 `with_default_isolation()`。

当前适配为每个用例独立进程，并非跨用例常驻工作进程；现有受管 MySQL 夹具仍各自创建和清理数据库。数据库测试策略的自动接线、取消时的异步钩子／数据库回收及 Linux／Windows 原生进程验收仍单列待补，不能凭生命周期入口认定这些能力已提供。

用例结束时仅执行已注册的清理回调，不再重新设置缓存前缀或编译视图路径；清理回调可以读取测试正文修改后的配置。

### 可复用的并行测试数据库

在 `run_parallel_test` 前调用 `TestApp::with_parallel_database()` 声明用例使用数据库。并行子进程将默认连接切换到 `<原库名>_test_<token>`；已有测试库会复用，默认保留。不存在时创建，再依次执行两种数据库钩子，复用时不重复执行。SQLite `:memory:` 保持原样。已有受管 MySQL 夹具自行拥有独立数据库，不能叠加这两种归属模式。

```sh
./artisan test --parallel --recreate-databases --drop-databases --test feature
./artisan test --parallel --without-databases --test feature
```

`--recreate-databases` 在进程准备时删除对应 token 测试库；`--drop-databases` 在进程正常清理时删除。`--without-databases` 禁用切库、建库和上述两个删除选项。这些操作保留原库。URL、读／写候选及 PostgreSQL 直连端点都会使用对应测试库，凭据和其他连接选项保持原配置。

此标记声明数据库依赖，不自动选择迁移或重置策略。在 `run_parallel_test` 正文中通过 `test.artisan(["migrate", "--force"]).await.assert_successful()` 执行所需迁移；SQLite、MySQL、PostgreSQL 均支持显式迁移与重复迁移。各数据库测试策略的自动迁移、事务及重置接线仍待补齐，不能假定受管 MySQL 重置助手已支持可复用数据库。

## 测试环境 {#test-environment}

Artisan 给 Cargo 子进程设置 `APP_ENV=testing`。应用用该环境启动时优先读取 `.env.testing`，缺失时读取 `.env`。进程环境与所选文件均未定义 `CACHE_STORE` 或 `SESSION_DRIVER` 时，引导器分别补上 `array`。数据库测试配置应放在测试环境里。修改环境配置前，可用 `./artisan config:clear` 清除应用的配置缓存。

## 创建测试应用

用 `TestApp` 创建具有独立临时根目录和服务容器的应用。启动前可在 `test.root()` 下准备测试文件。回调接收常规应用 Builder，可以注册本次测试所需的 Provider、路由和配置。

```rust
use openrust::{contracts::foundation::Application as _, testing::TestApp};

#[tokio::test]
async fn boots_a_test_application() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut test = TestApp::create(|builder| builder)?;
    std::fs::write(test.root().join("fixture.txt"), "test data")?;
    test.boot().await?;
    assert_eq!(test.app().config()?.get("app.env"), Some("testing".into()));
    Ok(())
}
```

`boot` 执行应用引导，无需绑定端口。默认配置使用 `testing` 环境，自定义配置加载器提供自己的设置。夹具离开作用域时清理其临时目录。测试辅助工具不修改进程环境和工作目录。

在首次 `boot`、HTTP 请求或 Artisan 命令前，把 `.env.testing` 写入 `test.root()`。配置加载器可以从环境参数中读取当前夹具的值，收到的 `APP_ENV` 为 `testing`。夹具忽略从进程继承的 `APP_CONFIG_CACHE`、`APP_PACKAGES_CACHE`、`APP_ROUTES_CACHE` 和 `APP_EVENTS_CACHE` 路径。需要为夹具指定自定义路由缓存时，在它的 `.env.testing` 中设置 `APP_ROUTES_CACHE`。

## 测试属性宏 {#test-attribute}

用 `#[openrust::test]` 声明同步或异步测试。无参数的测试可独立运行。通过 `app = 工厂路径` 启动测试应用，并在该应用的容器作用域中运行测试。即使测试不接收参数，显式指定工厂也会建立应用作用域。工厂为每个测试返回独立的 `Application`。

```rust
use openrust::{Application, testing::MakesHttpRequests};

#[openrust::test]
async fn checks_rust_values() {
    assert_eq!("42".parse::<u32>().unwrap(), 42);
}

fn test_application() -> Application {
    Application::configure_at(std::env::temp_dir())
        .with_config(|_, _| {
            Ok([("app".into(), serde_json::json!({"locale": "en"}))].into())
        })
        .with_route_files(openrust::foundation::configuration::Routing::default().health("/up"))
        .create()
}

#[openrust::test(app = test_application)]
async fn health_check(app: Application) {
    app.get("/up").await.assert_ok();
}
```

应用骨架已提供 `app::testing::create`，接收 `Application` 的测试可以省略工厂参数。默认工厂复用应用装配，为每个应用提供独立的 SQLite 内存数据库。工厂在启动时运行已注册的迁移，并在每个应用测试结束后回滚写入。可调用 `app::testing::configure()` 定制工厂。仅提供二进制目标的项目仍可使用显式工厂。

```rust
use openrust::{Application, testing::MakesHttpRequests};

#[openrust::test]
async fn health_check(app: Application) {
    app.get("/up").await.assert_ok();
}
```

### 配置测试应用工厂 {#application-test-environment}

`for_testing` 以指定目录为应用根，优先读取 `.env.testing`，该文件缺失时读取 `.env`。进程环境优先于文件。缺少的配置使用本地测试默认值，例如内存缓存和会话、同步队列。密钥为空时为当前应用生成独立密钥。

```rust
use openrust::{Application, foundation::configuration::Routing, support::facades::Config};
use openrust::testing::MakesHttpRequests;

fn test_application() -> Application {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    Application::configure_at(root.clone())
        .for_testing(&root)
        .with_env("APP_NAME", "Billing")
        .with_config(|_, env| {
            Ok([("app".into(), serde_json::json!({
                "name": env.get_utf8("APP_NAME")?,
                "env": env.get_utf8("APP_ENV")?,
                "locale": "en",
            }))].into())
        })
        .with_route_files(Routing::default().health("/up"))
        .create()
}

#[openrust::test(app = test_application)]
async fn configured_application(app: Application) {
    assert_eq!(Config::string("app.name").unwrap(), "Billing");
    assert_eq!(Config::string("app.env").unwrap(), "testing");
    app.get("/up").await.assert_ok();
}
```

`with_env` 和 `with_envs` 只覆盖当前应用的值，并优先于已读取的值。`replace_env(Env::from_iter(...))` 从显式提供的值开始。这些构建器选项直接加载配置，避免旧的配置缓存覆盖测试值。内存缓存和会话使用 `array`，丢弃广播使用 `null`。

### 可复现的测试数据 {#test-faker-seed}

应用测试属性宏根据完整测试名称初始化 Faker 的随机种子。输入与调用顺序相同时，重复运行同一测试会产生相同的随机序列。每个应用和语言使用各自的生成器。夹具需要独立于测试名称的固定序列时，在 Faker 实例上调用 `reseed`。

```rust
use openrust::{Application, database::eloquent::factories::fake};

#[openrust::test]
fn same_seed_repeats_the_sequence(_app: Application) {
    let faker = fake(Some("en")).unwrap();
    faker.reseed(42);
    let first = faker.uuid();
    faker.reseed(42);
    assert_eq!(faker.uuid(), first);
}
```

## 创建测试 {#creating-tests}

Artisan 把功能测试写入 `tests/feature/`，把单元测试写入 `tests/unit/`。生成的功能测试引导临时应用并检查健康路由，单元测试使用 Rust 标准测试入口。

```sh
./artisan make:test HealthTest
./artisan make:test GreetingTest --unit
```

在 `tests/feature/main.rs` 声明 `mod health_test;`，在 `tests/unit/main.rs` 声明 `mod greeting_test;`，让 Cargo 发现测试文件。嵌套名称也需要声明各级模块。然后运行指定测试。

```sh
cargo +1.99.0 test --locked --test feature test_health_test
cargo +1.99.0 test --locked --test unit test_greeting_test
```

需要访问应用私有模块的库内测试放在 `tests/unit/`，在 `tests/unit/mod.rs` 声明。根目录的 `lib.rs` 仅在测试时引入该模块。运行 `cargo test --locked -p openrust --lib` 执行这些测试。不要在独立的 `tests/unit/main.rs` 中重复声明它们。

使用 `-f` 或 `--force` 覆盖已有测试文件。在应用根目录添加 `stubs/test.rs.stub` 或 `stubs/test.unit.rs.stub` 可自定义模板。生成器把 `{{test}}` 替换为 Rust 测试函数名。
