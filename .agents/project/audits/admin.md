# OpenRust Admin 验收记录

对应[专项计划](../plans/admin.md)。2026-12-18 在 macOS 上从 `dc6d97e79` 起步。以下命令从仓库根目录通过 `python3 -B tests/build_guard.py --workflow admin-core --` 执行，前端和格式检查使用独立工作流 `admin-ui` 和 `admin-format`。

## ADMIN-00 文章原型

对照固定上游授权测试、本仓 `authorization.rs`、`package_assets.rs`、Settings 和 Pulse 的包发现及 Provider。使用 `register_services` 的 `routing().api(...)` 继承 API 路由组和宿主前缀，使用 `routing().assets(...)` 提供嵌入资产。API 通过 Web 会话和 CSRF 中间件，准入和单个能力通过 Gate，应用按操作提供限定范围的查询。框架尚需扩展的部分包括业务资源登记、字段与动作映射、后台角色分配、管理页面及生成工具。

| 实测入口 | 结果 |
| --- | --- |
| `cargo tree --locked -p openrust -e normal` 及分别启用 `admin-api`、`admin`，用 `-e features -i openrust-admin` 复核 | 默认无后台依赖。纯 API 未启用 `ui`，完整模式启用。 |
| `cargo run -q --locked -p openrust --features admin -- artisan route:list --path=admin`，替换为 `admin-api` 复跑 | 初始宿主发现 `admin.home`、`admin.resource` 和 `admin.api.me`，纯 API 只发现身份接口。文章仅在测试应用注册。 |
| `cargo test --locked -p openrust-admin --test access` 及追加 `--no-default-features` | 两种模式各通过 3 项。含自定义 API 前缀、访客 401、普通用户 403、页面和资产开关、SQLite 写入回读、跨作者 404、受限分页、非法排序、CSRF 403、发布动作和撤权。身份由隔离请求守卫提供。 |
| `npm --prefix vendor/openrust-admin/resources/js run build` | Node 24.20.0、React 19.3.0、Ant Design 6.7.4、Pro Components 3.0.0。类型检查及 Vite 构建通过。首轮入口约 891 KB，gzip 后约 283 KB。记录了分包大小及 `use client` 指令警告。 |
| `cargo run -q --locked -p openrust -- artisan install:admin --api-only --dry-run` | 返回将启用 `admin-api`。 |

设置 `ADMIN_PREVIEW_PORT=18745`，手动运行 `cargo test -p openrust-admin --locked --test access browser_preview -- --ignored --nocapture`。浏览器打开 `http://127.0.0.1:18745/admin/articles`，显示种子记录。空标题被拒绝并保留正文，补齐标题后创建成功。独立 HTTP 客户端读取 `/service/admin/v1/articles/2`，PATCH 修改标题后浏览器刷新可见，控制台无错误。预览服务由本次操作手动停止，SIGTERM 只表示结束监听。发现 Pro Components 3 的查询字段需用 `search` 控制，已修正并重建。该手动夹具使用临时 SQLite 和固定身份，仅监听回环地址。

继续验证登录退出、真实会话撤权、无 Node 干净部署、资产更新、重装、三库、浏览器筛选与更多类型。当前原型使用整数主键、标量字段和应用提供的查询，尚未冻结公开接口。
