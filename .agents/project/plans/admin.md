# OpenRust Admin 官方可选扩展计划

2026-12-18 登记，待详细设计。已确定的方向是为开发者提供开箱即用的通用管理后台，主要参考 Laravel Admin，照顾国内开发者的使用习惯。下文的技术选型、命令、数据表和交付批次均为建议，尚未实现。排期见[项目待办](../todo.md)。

## 下一轮优先讨论

| 决策 | 推荐起点 | 用什么验证 |
| --- | --- | --- |
| 开发者如何定义资源 | 一个 Rust `Resource` 定义 `grid()`、`form()`、`detail()`，独立操作交给 `Action` | 文章的筛选、关联作者、编辑和审核发布能否共用定义，普通页面是否无需手写前端 |
| 后台如何交付 | 官方预构建 React、TypeScript 和 Ant Design 资源，随包嵌入。高级定制再引入前端构建 | 无 Node 的宿主安装后能否登录使用，是否与 Blade、Inertia 和已有 Vite 入口共存 |
| 管理员身份 | 首版复用应用用户与 Session，单独检查后台准入。独立管理员模型与 Guard 作为候选 | 用户登录后默认无后台权限，撤销角色后旧会话不能继续执行受限动作 |
| 首版包含什么 | 单面板、工作台、管理员、角色、权限、菜单、个人中心和资源管理 | 全新应用完成从安装到授权编辑的流程，停用和重装保留用户定制 |
| 权限与数据范围 | 角色分配能力，Gate 和 Policy 判定操作，资源查询限定可见记录 | 编辑不能通过详情、关联选择、导出或批量动作访问越权记录 |

## 调研与复用依据

2026-12-17 至 18 查询 GitHub 仓库、源码和发布记录。版本仅作调研快照，原型阶段再锁定兼容版本，核对许可证、依赖和构建产物。

| 资料 | 可借鉴的设计及取舍 |
| --- | --- |
| [Laravel Admin 控制器](https://github.com/z-song/laravel-admin/blob/master/src/Controllers/AdminController.php)及[资源操作](https://github.com/z-song/laravel-admin/blob/master/src/Controllers/HasResourceActions.php) | 以列表、表单和详情为开发入口。查询到的最新 Release 为 v1.8.19，主要借鉴使用习惯。 |
| [Dcat Admin 控制器](https://github.com/jqhph/dcat-admin/blob/2.0/src/Http/Controllers/AdminController.php) | 沿用资源操作，重点参考抽屉、弹窗、行内编辑、关联选择和批量操作。查询到的最新 Release 为 2.2.3-beta。 |
| [Filament 5.x Resource](https://github.com/filamentphp/filament/blob/5.x/packages/panels/src/Resources/Resource.php)、[Orchid](https://github.com/orchidsoftware/platform)、[MoonShine](https://github.com/moonshine-software/moonshine) | 参考资源、页面、关联管理和组件边界。Filament 查询版本 v5.12.6。避免同时维护两套表格和表单 API。 |
| [Owl Admin](https://github.com/slowlyo/owl-admin)、[AMIS](https://github.com/baidu/amis) | 参考服务端描述页面的方式。Owl Admin 的 README 说明锁定 AMIS 6.13.0。首版只覆盖实际使用的组件，控制协议规模。 |
| [Ant Design Pro](https://github.com/ant-design/ant-design-pro)、[Pro Components](https://github.com/ant-design/pro-components)、[抽屉表单示例](https://github.com/ant-design/pro-components/blob/master/demos/form/schema-form/schema-drawer.tsx) | 直接评估 ProTable、ProForm、ProDescriptions、ProLayout。示例使用 BetaSchemaForm，封装在前端内部。对照 [React 依赖](../../../resources/js/package.json)中的 19.3.0 验证 antd 6.7.4 和 Pro Components 3.0.0，声明的依赖范围仅是初筛。 |
| [Vue Vben Admin](https://github.com/vbenjs/vue-vben-admin)、[纯后台模板](https://github.com/pure-admin/vue-pure-admin)、[Soybean Admin](https://github.com/soybeanjs/soybean-admin)、[若依增强版](https://github.com/dromara/RuoYi-Vue-Plus) | 借鉴侧边栏、标签页、表格密度、列设置、数据字典、部门与数据范围。首版集中维护一套前端。 |
| [React Admin](https://github.com/marmelab/react-admin)、[Refine](https://github.com/refinedev/refine) | 参考数据适配、分页和错误处理。原型阶段比较引入完整前端资源框架与直接使用组件的工作量。 |
| [Spatie Permission](https://github.com/spatie/laravel-permission)、[固定上游的策略测试](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/authorization.rs)、[OpenRust 授权](../../../docs/zh-Hans/security/authorization.md) | 借鉴角色授权模型，复用类型化策略及请求校验。资源操作应接受同一套服务端授权检查。 |

## 开发与安装体验

建议通过 `./artisan install:admin` 启用 `vendor/openrust-admin/`，由包发现加载 `AdminServiceProvider`。复用[官方扩展安装器、包迁移和资源发布](../../../docs/zh-Hans/digging-deeper/packages.md)。安装器预检依赖、路由前缀和文件冲突，引导重编、迁移和创建首位管理员。拟用 `./artisan admin:user` 交互创建或授权已有用户，默认入口 `/admin`，不设置通用密码。通过 `vendor:publish` 按需发布配置、视图或资产，重装保留定制。

以 `./artisan make:admin-resource Article --generate` 为拟议入口。生成器读取模型及 Schema，在 `app/admin/resources/article_resource.rs` 生成可编辑源码，登记 Rust 模块和资源。自动排除密码、令牌、密钥，写入字段单独列出。关联路径和不确定类型交给开发者确认。应用还可按需添加 `app/admin/` 下的 `pages`、`actions`、`widgets`、`filters`。

| 文章资源入口 | 预期行为 |
| --- | --- |
| `grid()` | 标题搜索、作者关联、状态筛选、排序和分页，白名单限制可查询字段。批量发布按记录授权。 |
| `form()` | 标题必填且限制长度，正文支持 Markdown，状态按允许的转换保存。后端验证器返回字段错误并保留输入。 |
| `detail()` | 显示文章与作者信息，只加载可见字段，复用详情授权。 |
| `Action` | 发布操作有独立策略和确认提示，调用应用服务处理事务、审计及提交后的通知。 |

## 实现边界

- **页面与交互**。Rust 提供版本化的有限 JSON 描述，前端按标识选择已注册组件。查询、校验、授权、事务和回调留在后端。普通 CRUD 走同源 Session 与 CSRF。自定义页面应能复用布局和登录态。前端原型验证多标签页、面包屑、侧栏、搜索、列设置、明暗主题、键盘及手机布局。
- **资产与部署**。利用 `openrust::embed!` 和[包资产测试](../../../vendor/openrust-framework/tests/package_assets.rs)验证 `/vendor/admin/`、子路径、应用覆盖和内容哈希。预编译资源随版本分发，记录构建依赖和许可。运行时本地提供字体、图标和脚本。普通使用免 Node，Rust 源码和功能选择变更仍需重编。
- **权限与存储**。建议复用 `users`，评估 `admin_roles`、`admin_permissions`、`admin_role_users`、`admin_role_permissions`、`admin_menus` 五张表。讨论代码资源与可编辑菜单的同步、权限撤销及多副本缓存失效。菜单控制展示，服务端对每个请求授权。首版支持本人范围与自定义查询，部门范围后续扩展。
- **通用能力**。复用 Storage、Lang、Validation、Queue、[Settings](../../../docs/zh-Hans/packages/settings.md) 和 [Activitylog](../../../docs/zh-Hans/packages/activitylog.md)。明确哪些是必需依赖，未启用的可选功能不注册入口。审计排除凭据。目标覆盖 18 种运行时语言和阿语 RTL，开发者文档保持三语。

## 建议实施顺序与退出条件

| 编号 | 范围 | 可核验结果 |
| --- | --- | --- |
| ADMIN-00 | 文章管理原型 | 在干净宿主中验证无 Node 使用、授权列表、表单校验、发布及失败路径。记录依赖体积、定制成本与交付方法后再确定选型。 |
| ADMIN-01～02 | 安装、工作台、管理员、角色权限和菜单 | 首装、停用、重装可复验。关闭时无后台路由、专属表访问或默认依赖泄漏。验证跨账号隔离与权限撤销。 |
| ADMIN-03～05 | 资源、表格、表单、详情、操作和生成器 | 生成的 Rust 文件能编译，已有文件受保护。用[博客](blog.md)验证关联及发布，用[论坛](forum.md)验证版块范围和批量操作。 |
| ADMIN-06～07 | 设置、媒体、审计、消息、仪表盘和导入导出 | 验证附件授权、操作审计、队列重试及导出数据范围。 |
| ADMIN-08～09 | 部门岗位、数据字典、主题与自定义组件 | 按实际需求排期，验证部门范围及升级后定制保留。监控模块复用已启用扩展。 |
| ADMIN-10 | 发布验收 | SQLite、MySQL、PostgreSQL 迁移与回滚，真实 HTTP、桌面与手机浏览器、翻译、独立制品、升级及三语文档。 |

博客和论坛业务表、模型、策略及示例数据由各应用维护。首个原型可以使用隔离夹具，各应用独立排期。
