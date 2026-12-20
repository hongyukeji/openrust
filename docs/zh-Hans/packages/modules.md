# 模块化开发

把独立业务放在 `modules/<name>/`，让每个包维护自己的资源和迁移。[CMS](cms.md)、[博客](blog.md)和[论坛](forum.md)可以单独启用或组合使用。它们带入 `admin-api`。要使用内置界面，请另行启用 [Admin](admin.md#installation)。

## 启用与授权 {#installation}

在已配置应用密钥和数据库的应用根目录运行。以下示例将博客、论坛和界面加入默认构建。只需一个模块时仅执行相应安装命令。Windows 使用 `.\artisan.bat`。

```sh
./artisan install:admin
./artisan install:blog
./artisan install:forum
cargo build --locked
./artisan module:list
./artisan migrate
./artisan admin:user --create
cargo run --locked
```

已有账号可将创建命令换成 `./artisan admin:user 42`，用实际用户编号替换 42。该命令会更新共享管理员角色。以同一账号登录后访问 `/admin/blog-articles`、`/admin/forum-topics`，新建记录并通过[会话 API](admin.md#api) 读取。管理接口默认以 `/api/admin/v1` 开头。授权其他角色时按资源分配最小权限。

临时试用可执行 `cargo run --locked --features admin,blog,forum`。请确保迁移、授权和启动启用了同一组功能。直接使用 `./artisan` 时，在根 `Cargo.toml` 的 `[features].default` 中保留所需特性和已有功能。

## 创建模块 {#create}

以本地模块 Catalog 为例。生成器创建 `modules/catalog/`，在根清单登记可选依赖 `module-catalog` 和特性 `catalog`。模块包已声明 `openrust-admin`，在 Rust 中导入 `openrust_admin`。

```sh
./artisan make:module Catalog
cargo tree --features catalog
./artisan module:enable Catalog --dry-run
./artisan module:install Catalog
cargo build --locked
./artisan module:list
```

`cargo tree` 更新锁文件。去掉 `--dry-run` 的 `module:enable` 与 `module:install` 都会预检后启用本地模块，任选其一。用 `module:list` 比较清单和当前二进制。每次变更都要重新编译并重启常驻进程。

## 发现、迁移与填充 {#providers}

`src/lib.rs` 导出 `package_providers()`。在 `src/providers/mod.rs` 按博客的写法登记迁移。每个文件提供父模块可见的 `Definition`。按文件名排序，使用独立的时间戳、表名和模块前缀。生成的 `build.rs` 跟踪目录，增删文件后重新编译。

```rust
openrust::db::migrations!(fn migrations = "database/migrations", prefix = "modules/blog");
```

首次先执行全局 `./artisan migrate`。在源码宿主中，`./artisan module:migrate Catalog` 只运行已登记在 `modules/catalog/database/migrations/` 下的迁移。`./artisan module:seed Catalog` 需要包中定义 `#[openrust::database::seeder(default)]` 函数。

## 模型、控制器与服务 {#code}

```sh
./artisan make:model Product --module=Catalog
./artisan make:controller ProductController --module=Catalog
```

命令分别写入 `src/models` 和 `src/http/controllers`。模块控制器不能同时生成宿主关联模型或请求。新模块在 `src/lib.rs` 中声明子模块，已有模块将声明并入原有文件。

```rust
pub mod models { pub mod product; }
pub mod http { pub mod controllers { pub mod product_controller; } }
```

生成的模型只含 `id`。补齐字段、可写列表和迁移。编译后用 `./artisan model:show Product --module=Catalog --json` 核对表名。按论坛的回复路由组织控制器，把跨记录业务放在 `src/services/`，例如博客的 `reviews::publish_due`。

## 路由、配置和资源 {#resources}

按照 `modules/blog/src/providers/mod.rs` 的顺序接入应用。

1. 在 `config` 中通过 `merge_startup_config` 合并模块配置，使用独立键名。在 `register` 中通过 `app.register_services` 登记 `routing().web(...)` 和按配置启用的 `routing().api(...)`。为访客单独限定可见数据。

2. 用 `views().namespace("blog", openrust::embed!("resources/views"))` 登记内嵌模板。在 `boot` 中通过 `publishes` 发布指定配置文件，使用 `load_bundled_translations_from` 加载 `lang/<locale>/admin.json`。资源的 `TRANSLATIONS` 对应 `blog::admin.articles`。修改内嵌文件后重新编译。

## 后台集成与跨模块协作 {#admin}

迁移后执行 `./artisan make:admin-resource Product --module=Catalog --generate` [生成资源](admin.md#generate)。手写时只登记一次 `register_resource!`。参照 `modules/blog/src/admin/resources/articles.rs` 设置唯一的 `PATH`、`ABILITY`、名称及字段。在 `scope` 限定数据范围，通过 `creating` 从会话取得归属。枚举选项和筛选见 `modules/forum/src/admin/resources/topics.rs`。检查可写字段与[写入钩子](admin.md#write-hooks)，授权后用两个账号核对增删改查和越权拒绝。

模块之间通过公开类型和服务协作。若直接[复用另一模块的资源](admin.md#cross-module-select)，显式声明包依赖，在宿主同时启用两个模块并检查权限。可选集成放在组合方，避免互相依赖。

若只需在另一个模块完成写入后刷新本地状态，订阅[资源变更事件](admin.md#write-hooks)。只依赖 Admin 的事件类型，按路径过滤。未启用发布方时不会收到相关事件。

## 停用与恢复 {#disable}

用 `./artisan module:disable Catalog --dry-run` 检查依赖。先停止生产者、调度器，处理完积压和在途任务，停掉所有副本及 Worker，再执行 `./artisan module:disable Catalog --offline`。保留源码和表。重新启用后核对已存数据。每次切换都要重编、重启并检查 `module:list`。
