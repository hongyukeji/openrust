# 用独立模块扩展 OpenRust Admin

两个示例均可单独启用。博客演示作者隔离与摘要，论坛演示类型筛选和选项校验。当前提供管理端资源，公开站点和审核流程仍在开发。

## 运行示例

在已配置应用密钥和数据库的新应用根目录中运行。以下命令使用同一组 feature，避免迁移和运行时加载不同模块。

```sh
cargo run --locked --features admin,blog,forum -- artisan migrate
cargo run --locked --features admin,blog,forum -- artisan admin:user --create
cargo run --locked --features admin,blog,forum
```

已有账号可将 `admin:user --create` 换成 `admin:user 42`，使用实际用户 ID。访问 `/admin/blog-articles` 或 `/admin/forum-topics`，创建记录后用同一身份请求 `/api/admin/v1/blog-articles` 或 `/api/admin/v1/forum-topics`。去掉 `admin` 可仅编译 API；去掉 `blog` 或 `forum` 可停用对应模块，原表保留。

## 从博客模块创建自己的资源

1. 复制 `blog/` 为 `catalog/`，将清单包名改为 `module-catalog`，保留 `package.metadata.openrust.discovery`。在根 `Cargo.toml` 的 `[dependencies]` 增加 `module-catalog = { path = "modules/catalog", optional = true }`，在 `[features]` 增加 `catalog = ["admin-api", "dep:module-catalog"]`。运行 `cargo tree --features catalog` 更新锁文件。
2. 参照 [迁移](blog/database/migrations/2026_12_18_010000_create_blog_articles.rs) 为商品建立独立表。更换时间戳、文件名、`MigrationEntry` 路径、创建和回滚的表名。同步修改 [Provider](blog/src/lib.rs) 的模块路径和资源登记。
3. 参照 [文章资源](blog/src/articles.rs) 设置 `PATH = "catalog-products"`、`ABILITY = "catalog.product"`、显示名称和字段。`scope` 必须限制数据范围，`creating` 从登录身份取得归属。需要枚举时参考 [主题类型](forum/src/topics.rs) 的 `options` 和 `filterable`。
4. 以 `admin,catalog` 重跑迁移、授权和启动。检查列表、创建、编辑、删除，再使用另一账号验证无权读取原记录。管理界面和 CRUD 由 Resource 生成；公开访问另行定义路由和数据范围。

更多说明见 [Admin 开发指南](../docs/zh-Hans/packages/admin.md)。
