# Admin 管理后台

在应用根目录运行 `./artisan install:admin`，然后运行 `cargo build --locked`、`./artisan migrate`、`./artisan admin:user --create`。已有用户可用 `./artisan admin:user 42` 授权，替换为实际用户编号。重启后访问 `/admin`。独立前端可在安装时加 `--api-only`，使用同一套服务端能力。

业务模块的生成、安装和停用见[模块化开发](../../docs/zh-Hans/packages/modules.md)。框架驱动和官方扩展随预设编译，外部服务按需配置。普通资源使用 [Resource](src/resources/mod.rs) 同时提供页面和 API。详见[开发指南](../../docs/zh-Hans/packages/admin.md)。

## 从哪里开始读

- [入口](src/lib.rs)：包发现调用 `openrust_admin::package_providers()`，由 [AdminServiceProvider](src/providers/mod.rs) 统一装配后台和资源框架。
- [品牌设置](src/features/system/brand.rs)：使用 `SettingsPage` 声明可编辑字段。未安装设置服务时跳过该分组。
- [菜单](src/panel/menus.rs)、[团队与角色](src/features/access/role_api.rs)、[组织](src/features/access/organization_api.rs)、[运维](src/features/runtime/operations.rs)：从面板接口获取当前用户可见的资源和能力，每个操作独立鉴权。
- [通用资源接口](src/resources/mod.rs)：业务模块依赖 `openrust-admin`，由 `openrust_admin::register_resource!` 登记。新增业务无需改后台路由或 React 入口。参考[CMS](../../modules/cms/src/admin/resources/mod.rs)、[博客](../../modules/blog/src/admin/resources/mod.rs)和[论坛](../../modules/forum/src/admin/resources/mod.rs)。
- [前端源码](resources/js/)和[嵌入制品](resources/assets/)同属此扩展。修改前端时在 `resources/js` 运行 `npm ci`、`npm run build`，一并提交生成文件。部署只需编译后制品。纯 API 模式不注册界面路由和静态资源。
