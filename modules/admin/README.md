# Admin 管理后台

宿主通过 `./artisan install:admin` 安装完整后台，或用 `--api-only` 只安装 API。重新编译、迁移并授权的步骤见[开发指南](../../docs/zh-Hans/packages/admin.md)。

## 从哪里开始读

- [入口](src/lib.rs)：包发现只调用 `module_admin::package_providers()`。先加载开发框架的注册表、会话、Gate 和命令，再装配产品路由、迁移、品牌和可选静态资源。宿主无需手工注册 Provider。
- [品牌设置](src/brand.rs)：使用 `SettingsPage` 声明可编辑字段。未安装设置服务时跳过该分组。
- [菜单](src/menus.rs)、[团队与角色](src/role_api.rs)、[组织](src/organization.rs)、[运维](src/operations.rs)：从面板接口获取当前用户可见的资源和能力，每个操作独立鉴权。
- [通用资源接口](../../vendor/openrust-admin/src/resource.rs)：业务模块依赖 `openrust-admin`，由 `register_resource!` 登记。新增业务无需改后台路由或 React 入口。参考[博客](../blog/src/lib.rs)和[论坛](../forum/src/lib.rs)。
- [前端源码](resources/js/)和[嵌入制品](resources/assets/)同属产品模块。修改前端时在 `resources/js` 运行 `npm ci`、`npm run build`，一并提交生成文件。部署只需编译后制品。纯 API 模式不注册界面路由和静态资源。

## 从旧版升级

同步根清单、锁文件、`vendor/openrust-admin`、框架和 `modules/`。不要再从旧的 `vendor/openrust-admin/resources` 发布资源。迁移的文件名和表名沿用旧版，正常运行 `migrate` 即可；不要回滚重建。原有业务的 `openrust_admin::Resource`、页面宏及 API 路径沿用原名。直接手工组装测试宿主时用 `module_admin::package_providers()` 替代原核心 Provider 列表，并按所选功能加载设置及活动日志服务。
