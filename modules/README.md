# 用独立模块扩展 OpenRust Admin

`modules/` 存放博客、论坛等业务模块。后台和资源开发框架由官方扩展 [openrust-admin](../vendor/openrust-admin/README.md) 提供。运行 `./artisan install:admin`、重新编译、迁移并授权后，即可在业务模块中使用 Resource、Page、表单、权限、会话、OpenAPI 和生成器。`make:module` 自动写入 `openrust-admin` 依赖；Rust 中使用 `openrust_admin`。

`blog/` 和 `forum/` 均可单独启用。博客演示作者隔离与摘要，论坛演示类型筛选和选项校验。当前提供管理端资源，公开站点和审核流程仍在开发。

## 运行示例

在已配置应用密钥和数据库的新应用根目录中运行。以下命令使用同一组 feature，避免迁移和运行时加载不同模块。

```sh
cargo run --locked --features admin,blog,forum -- artisan migrate
cargo run --locked --features admin,blog,forum -- artisan admin:user --create
cargo run --locked --features admin,blog,forum
```

已有账号可将 `admin:user --create` 换成 `admin:user 42`，使用实际用户 ID。访问 `/admin/blog-articles` 或 `/admin/forum-topics`，创建记录后用同一身份请求 `/api/admin/v1/blog-articles` 或 `/api/admin/v1/forum-topics`。去掉 `admin` 可仅编译 API；去掉 `blog` 或 `forum` 可停用对应模块，原表保留。

## 从博客模块创建自己的资源

1. 在宿主根运行 `./artisan make:module Catalog`，生成 `modules/catalog`、`module-catalog` 可选依赖和 `catalog` 特性。运行 `cargo tree --features catalog` 更新锁文件。`./artisan module:enable Catalog --dry-run` 可预览，去掉 `--dry-run` 才会预检并写入默认特性。`module:install` 同样启用本地模块。重新编译后用 `./artisan module:list` 对比清单与当前制品。
2. 参照 [迁移](blog/database/migrations/2026_12_18_010000_create_blog_articles.rs) 为商品建立独立表。重新命名时间戳文件和表，在模块的 `database/migrations/` 下声明迁移。[Provider](blog/src/providers/mod.rs) 按文件名自动发现，新增或移除文件后重新编译即可。
3. 参照 [文章资源](blog/src/admin/resources/articles.rs) 设置 `PATH = "catalog-products"`、`ABILITY = "catalog.product"`、显示名称和字段。`scope` 必须限制数据范围，`creating` 从登录身份取得归属。需要枚举时参考 [主题类型](forum/src/admin/resources/topics.rs) 的 `options` 和 `filterable`。
4. 以 `admin,catalog` 重跑迁移、授权和启动。检查列表、创建、编辑、删除，再使用另一账号验证无权读取原记录。管理界面和 CRUD 由 Resource 生成；公开访问另行定义路由和数据范围。

更多说明见 [Admin 开发指南](../docs/zh-Hans/packages/admin.md)。

`make:model Product --module=Catalog` 与 `make:controller ProductController --module=Catalog` 分别写入 `src/models`、`src/http/controllers`。模块控制器不支持同时生成宿主关联模型或请求。在新模块的 `src/lib.rs` 声明生成的子模块：

```rust
pub mod models { pub mod product; }
pub mod http { pub mod controllers { pub mod product_controller; } }
```

默认模块模型只声明 `id`。补充业务字段、可写列表和迁移，编译后以 `./artisan model:show Product --module=Catalog --json` 核对表名。用 `./artisan make:admin-resource Product --module=Catalog --generate` 从已迁移表生成并登记资源。手写资源和生成器二选一，避免重复登记。检查 `scope`、`creating` 及可写字段后再授权。

可用 `module:migrate Catalog` 仅运行已登记在 `modules/catalog/database/migrations` 下的迁移，用 `module:seed Catalog` 调用该包的 `#[openrust::database::seeder(default)]` 函数。首次安装应先运行全局 `migrate` 以满足表依赖。先以 `module:disable Catalog --dry-run` 查看计划，停止各副本、生产者、调度器及 Worker 后用 `module:disable Catalog --offline` 通过停用预检，保留表和模块源码。启停均需重新编译并重启常驻进程。
