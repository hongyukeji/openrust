# OpenRust Admin 官方可选扩展计划

2026-12-18 用户现场验收未通过，重新打开 ADMIN-01～10。历史接口测试和部署记录不能代替完整产品验收。安装步骤与公开接口见[开发指南](../../../docs/zh-Hans/packages/admin.md)，各平台修订、复跑命令与未验范围见[验收记录](../audits/admin.md)。

### 现场验收整改

用户最新确认的复用顺序：先核对 [Ant Design Pro 官方后台](https://github.com/ant-design/ant-design-pro)对应页面、[布局配置](https://github.com/ant-design/ant-design-pro/blob/master/config/defaultSettings.ts)及[列表实现](https://github.com/ant-design/ant-design-pro/blob/master/src/pages/table-list/index.tsx)，优先直接使用 Pro Components 与 Ant Design 的布局、列表、表单、详情、主题令牌，减少逐页手写。对照现有 Vite、同源资源、动态权限菜单、18 语、RTL、移动和 API-only 契约验证兼容性。整体 ProLayout 替换仍需实测折叠、三种导航与标签栏。

**每次接续必读[对话承诺与交付核对表](admin-contract.md)**。按编号核查开发者接口、开箱默认能力、宿主示例、可选集成和最终验收。下表是页面摘要，不是全部范围；不得以历史技术验收关闭遗漏项。

**产品基线以[原始菜单树、线框图、视觉规范和功能优先级](admin-design.md)为准。** 此前技术计划遗漏了聊天记录中的具体布局和菜单要求。现场再次未通过，不能按现有接口数量或两轮增量修补关闭。已登记的功能须提供实际入口和完整操作；不以占位路由、硬编码数字或空页面充数。宿主可选功能区分授权、启用与未实现状态。

第三轮已在验收站恢复八组导航及列表线框，见[逐页核对结果](../audits/admin.md)。页面名称不代表业务验收通过。下一项优先补管理员管理的账号操作与限制，再验证发布动作与作者通知联动、批量失败回滚。下面以完整场景验收为勾选条件。

| 原稿分组 | 本轮可操作范围 | 仍需交付或复验 |
| --- | --- | --- |
| 工作台 | 控制台、数据概览、本人最近操作；验收宿主登记个人待办 | 通用待办、真实空库场景、消息失败恢复 |
| 内容管理 | 验收宿主的文章、分类、标签和简报 | 分类标签与文章关联、发布通知、批量回滚 |
| 用户与权限 | 成员建号及初始授权、姓名与可选用户名和手机号编辑、角色分配、后台访问启禁、角色准入状态和组合筛选、账号创建时间及排序、角色与权限矩阵、菜单树、部门岗位及任职 | 重置密码、会话撤销、菜单图标与隐藏、派生项独立排序 |
| 系统管理 | 系统设置、文件管理、消息通知 | 参数配置、可维护字典、公告及目录管理 |
| 日志审计 | 登录日志、操作日志与本人筛选 | 安全事件、设备、IP 和脱敏变更对比 |
| 系统监控 | 系统信息、配置及路由缓存状态 | 在线用户、队列、失败任务与定时任务 |
| 开发工具 | 路由查看、扩展查看；已有 Artisan 生成器 | 界面生成流程、授权的接口调试 |
| 右上角账号菜单 | 个人资料、修改密码、验证当前密码后退出其他设备、界面偏好、退出登录 | 设备列表与逐台撤销、双因素设置、宿主改密流程实机联调 |

- [ ] 登录与全局布局：账号登录、品牌、桌面折叠、移动抽屉、菜单检索、面包屑、标签返回、个人菜单与主题。
- [ ] 工作台：真实授权统计、状态分布、常用操作、未读消息、最近操作和统计下钻。验证不同角色和空数据。
- [ ] 资源：搜索、分页、列设置、固定操作、批量反馈、Markdown 编辑预览、字段提示和详情。验证导入、审核与通知。
- [ ] 组织和权限：角色、成员、可读权限分组、任职、菜单编辑与数据范围。核查角色变更后旧页面拒绝。
- [ ] 通用模块：登录与操作日志筛选、附件预览、消息、设置、自定义页面和监控授权入口。
- [ ] 交付：在实际站点逐页检查桌面、移动、深色、RTL、空白和错误状态，复测升级和双模式。展示可复现结果，待用户确认后才能关闭。

## 开工评审与里程碑

首版通过安装、升级、停用和重装验证。下文保留各阶段设计目标，实际接口与依赖版本以开发指南及包清单为准。

| 里程碑 | 阶段 | 交付目标 |
| --- | --- | --- |
| 一、技术原型 | ADMIN-00 | 手写文章资源，验证内置后台、独立客户端与纯 API 部署。 |
| 二、首个可用版本 | ADMIN-01～05 | 完成安装、登录、角色与菜单、资源管理、CRUD 生成器、OpenAPI 导出和 TypeScript 客户端联调。 |
| 三、通用管理系统 | ADMIN-06～09 | 增加设置、媒体、操作与登录日志、仪表盘、通知、Excel 导入导出、部门岗位、数据权限、字典、自定义页面与组件、主题及已启用扩展的管理入口。 |
| 四、正式发布验收 | ADMIN-10 | 汇总跨平台、三库、浏览器、认证、国际化、安装升级、部署与性能证据，以及博客和论坛的实际使用反馈。 |

开发时按[项目规范](../conventions.md)对照固定上游、主线实现和成熟项目，沿用 Laravel 命名、目录和 Artisan 习惯。优先复用现有类型与服务，以真实业务需求决定新增抽象。资源、验证和权限各维护一份定义，业务源码由应用持有。每阶段记录实现范围、复跑命令、实测结果、未验项和后续任务。

## 首版技术决策

| 决策 | 选定方案 | 用什么验证 |
| --- | --- | --- |
| 开发者如何定义资源 | 一个 Rust `Resource` 定义 `grid()`、`form()`、`detail()`，独立操作交给 `Action` | 文章的筛选、关联作者、编辑和审核发布能否共用定义，普通页面是否无需手写前端 |
| 后台如何交付 | 官方预构建 React、TypeScript 和 Ant Design 资源，随包嵌入。高级定制再引入前端构建 | 无 Node 的宿主安装后能否登录使用，是否与 Blade、Inertia 和已有 Vite 入口共存 |
| 管理员身份 | 首版复用应用用户与 Session，单独检查 `admin.access`。独立管理员模型与 Guard 留给后续需求 | 用户登录后默认无后台权限，撤销角色后旧会话不能继续执行受限动作 |
| 首版包含什么 | 单面板、工作台、管理员、角色、权限、菜单、个人中心和资源管理 | 全新应用完成从安装到授权编辑的流程，停用和重装保留用户定制 |
| 权限与数据范围 | 角色分配能力，Gate 和 Policy 判定操作，资源查询限定可见记录 | 编辑不能通过详情、关联选择、导出或批量动作访问越权记录 |

选择依据依次为普通业务的开发成本、与主线的兼容性、组件维护状况及国内后台操作习惯。采用 Filament 的资源组织方式和 Laravel Admin 的方法名，列表、编辑和详情各保留一个入口。使用 React 19 和 TypeScript 复用仓库已有的 Vite 工具链。直接组合 Ant Design 6 与 Pro Components 3 的布局、表格、表单和详情组件，避免维护两套资源定义和路由。前端库的属性与版本差异由包内适配层处理。

### 开发者和用户看到的首版

- **安装与页面**。`admin` 是官方可选功能。后台使用独立的 React 入口，直接访问或刷新 `/admin/articles` 都由包路由返回页面，前台 Blade 和可选 Inertia 继续使用各自入口。包资源预构建，定制 React 组件或重建发布资产才需要 Node。
- **交互**。采用可折叠侧栏、面包屑、多标签页和个人菜单。列表支持条件搜索、重置、排序、分页、列显隐和批量操作。简短编辑使用抽屉，文章正文使用独立页面。筛选和页码写入 URL，返回列表时保留位置。手机使用收起的导航与单页表单。
- **资源契约**。生成器只登记一个 `ArticleResource`。普通操作沿用 `index`、`create`、`store`、`show`、`edit`、`update`、`destroy`，发布使用独立 `Action` 和 `article.publish` 权限。客户端只提交登记过的字段和操作标识，服务端解析为受限查询和类型化处理器。首版协议只承载字段、选项、校验提示、分页和允许的操作。
- **数据与授权**。默认使用 `users`。资源注册表定义有效权限和菜单入口，数据库持久化角色分配及菜单偏好。删除资源后，旧授权和旧菜单不能恢复已撤销的能力。权限按请求解析，资源查询先限定可见范围，再做筛选、统计和分页。后台入口、记录操作和批量操作分别校验。
- **首版交付**。ADMIN-00 至 05 覆盖标准管理后台与 CRUD 生成器。ADMIN-06 至 09 按阶段追加通用模块。每次对外交付都执行 ADMIN-10 中适用的检查。设置、审计等可选模块沿用宿主已启用的服务。

### 前后端分离与管理 API

采用 API 优先的资源设计。一个显式登记的 Rust `Resource` 同时提供管理数据接口和可选的界面描述。内置 React 后台和独立客户端使用同一组 HTTP 接口、业务服务、查询范围、验证与授权。安装时提供含界面的默认模式和仅 API 模式，后者不编入后台前端资产，也不注册 `/admin` 页面。两种模式均提供认证接入、当前用户、可用菜单和授权能力查询。

示例采用默认 API 前缀 `/api`，后台分组为 `/admin/v1`。遵循应用的 API 前缀配置。安装时检查路由冲突。

| 请求 | 服务端契约 |
| --- | --- |
| `GET /api/admin/v1/me`、`GET /api/admin/v1/menus` | 返回当前身份、可用能力及可见菜单，独立前端可自行设计导航。 |
| `GET /api/admin/v1/articles` | 受权范围内的分页列表。声明允许的搜索、筛选、排序字段和每页上限，先授权再计算总数。 |
| `POST /api/admin/v1/articles` | 校验新增字段并创建，成功返回 201。 |
| `GET /api/admin/v1/articles/{article}` | 返回单条授权记录的可读字段。 |
| `PATCH /api/admin/v1/articles/{article}`、`DELETE /api/admin/v1/articles/{article}` | 分别校验可写字段和操作权限。发布等状态转换只能通过对应动作执行。 |
| `POST /api/admin/v1/articles/{article}/actions/publish` | 仅注册明确声明的动作，检查发布权限并复用业务服务。 |
| `GET /api/admin/v1/schemas/articles` | 可选的页面描述。按权限返回列、表单和操作提示。普通数据接口独立可用。 |

- **一次定义**。资源注册时装配通用处理器及路由。字段显式区分可读、可写、可查询和界面展示，默认拒绝未声明字段及操作。`grid()`、`form()`、`detail()` 引用同一组字段，在外部客户端可以省略页面定制。模型不自动暴露。已有业务接口可以复用其服务、策略和投影，公开站点另设只读等访问范围。
- **返回与联调**。沿用 [ApiResult](../../../docs/zh-Hans/the-basics/responses.md#business-responses) 及 [API 资源](../../../docs/zh-Hans/eloquent/resources.md) 的 `data`、`links`、`meta` 和字段 `errors`。接口始终返回 JSON 或约定的空响应。未认证返回 401，权限不足返回 403，隐藏或不存在的记录返回 404，校验失败返回 422。由同一份资源契约导出 OpenAPI，提供生成 TypeScript 客户端的示例。界面描述版本单独演进。
- **认证**。同源默认 Web Session 加 CSRF。分开部署的第一方 SPA 优先用同源反向代理，也可按 [Sanctum SPA](../../../docs/zh-Hans/packages/sanctum.md#spa-authentication) 配置可信域、带凭据的 CORS、CSRF Cookie 和会话登录。移动端及服务调用可选 Sanctum Bearer 凭据。令牌能力只能收窄用户权限，所有入口均检查 `admin.access` 和具体策略。仅 API 模式也需可用的 JSON 登录、登出流程，支持接入宿主认证。
- **联调验收**。ADMIN-00 用内置界面和一个不依赖后台组件的独立 HTTP 客户端操作同一篇文章，验证两端读取彼此的修改。仅 API 模式验证无后台页面及资产、无须调用 Schema，覆盖 CSRF、过期或撤销凭据、跨用户访问、越权写入发布状态和分页总数隔离。ADMIN-05 从导出的 OpenAPI 生成客户端复跑。

### 网站前台和小程序

面向访客的接口由应用显式启用。以博客为例，应用声明公开字段和已发布文章的查询范围后，复用列表、详情处理器和分页逻辑，提供 `GET /api/v1/articles` 和 `GET /api/v1/articles/{article}`。公开路由独立于后台准入，默认关闭写入和管理动作。公开字段单独列出，后台新增列不会扩大公开响应。BLOG-01 验证草稿不计入总数、直接访问返回 404、撤稿后不再可见。公开接口的复用能力随博客场景验证。

### ADMIN-00 原型任务与验收清单

- [x] ADMIN-00.01 核对固定上游、框架公开契约、相邻扩展及回归测试，列出复用入口和缺口。
- [x] ADMIN-00.02 建立 `vendor/openrust-admin/` 扩展骨架，验证包发现、Provider 和真实 HTTP 路由。
- [x] ADMIN-00.03 比较默认、完整后台、纯 API 三种编译组合。默认应用无后台专属依赖，纯 API 制品无后台页面和前端资产。
- [x] ADMIN-00.04 用手写 `ArticleResource` 验证字段类型、读写与查询白名单、验证规则及独立发布动作。
- [x] ADMIN-00.05 用真实 HTTP 验证文章增删改查、搜索、筛选、排序、分页、字段错误和越权写入拒绝。
- [x] ADMIN-00.06 验证登录与退出、CSRF、作者隔离、编辑审核、撤权后旧会话以及失效凭据。按下文场景核对响应和数据库结果。
- [x] ADMIN-00.07 用 Vite 构建 React、Ant Design 和 Pro Components 原型，在浏览器核对组件、样式及宿主入口共存。
- [x] ADMIN-00.08 完成列表、详情、新增和编辑页面，验证校验回显、正文保留及审核后状态刷新。
- [x] ADMIN-00.09 内置后台和独立 HTTP 客户端互读修改结果。独立客户端无需读取页面描述，在纯 API 模式复跑数据与授权用例。
- [x] ADMIN-00.10 验证预构建资源嵌入、无 Node 宿主运行、深层链接刷新、资产更新、停用重装及独立制品搬迁。
- [x] ADMIN-00.11 依据实测确定兼容版本和公开接口方向，记录构建与复跑命令、依赖增量、编译耗时、查询表现、资产及制品大小和应用代码量。

### ADMIN-00 验收故事

在装有 Rust 工具链、没有 Node 的干净宿主中启用扩展，先用手写的文章资源夹具验证页面和权限。ADMIN-05 再用生成器产物复跑相同场景。首位管理员给作者分配本人草稿权限，给编辑分配审核权限。作者能保存草稿，空标题能回到对应字段并保留正文。第二位作者通过列表、直接 URL 和修改请求都无法取得该草稿。编辑发布后页面展示新状态，撤销发布权后，旧标签页再次提交应被拒绝且数据不变。验证刷新深层链接、资产缓存更新、停用重装和独立程序搬迁，记录依赖增量、静态资源大小以及为文章业务编写的 Rust 和前端代码量。

## 调研与复用依据

2026-12-17 至 18 查询 GitHub 仓库、源码和发布记录。版本仅作调研快照，原型阶段锁定兼容版本，核对许可证、依赖和构建产物。

| 资料 | 可借鉴的设计及取舍 |
| --- | --- |
| [Laravel Admin 控制器](https://github.com/z-song/laravel-admin/blob/master/src/Controllers/AdminController.php)及[资源操作](https://github.com/z-song/laravel-admin/blob/master/src/Controllers/HasResourceActions.php) | 以列表、表单和详情为开发入口。查询到的最新 Release 为 v1.8.19，主要借鉴使用习惯。 |
| [Dcat Admin 控制器](https://github.com/jqhph/dcat-admin/blob/2.0/src/Http/Controllers/AdminController.php) | 沿用资源操作，重点参考抽屉、弹窗、行内编辑、关联选择和批量操作。查询到的最新 Release 为 2.2.3-beta。 |
| [Filament 5.x Resource](https://github.com/filamentphp/filament/blob/5.x/packages/panels/src/Resources/Resource.php)、[Orchid](https://github.com/orchidsoftware/platform)、[MoonShine](https://github.com/moonshine-software/moonshine) | 参考资源、页面、关联管理和组件边界。Filament 查询版本 v5.12.6。避免同时维护两套表格和表单 API。 |
| [Owl Admin](https://github.com/slowlyo/owl-admin)、[AMIS](https://github.com/baidu/amis) | 参考服务端描述页面的方式。Owl Admin 的 README 说明锁定 AMIS 6.13.0。首版只覆盖实际使用的组件，控制协议规模。 |
| [Ant Design Pro](https://github.com/ant-design/ant-design-pro)、[Pro Components](https://github.com/ant-design/pro-components)、[抽屉表单示例](https://github.com/ant-design/pro-components/blob/master/demos/form/schema-form/schema-drawer.tsx) | 采用 ProTable、ProForm、ProDescriptions、ProLayout。示例使用 BetaSchemaForm，封装在前端内部。对照 [React 依赖](../../../resources/js/package.json)中的 19.3.0 验证 antd 6.7.4 和 Pro Components 3.0.0，声明的依赖范围仅是初筛。 |
| [Vue Vben Admin](https://github.com/vbenjs/vue-vben-admin)、[纯后台模板](https://github.com/pure-admin/vue-pure-admin)、[Soybean Admin](https://github.com/soybeanjs/soybean-admin)、[若依增强版](https://github.com/dromara/RuoYi-Vue-Plus) | 借鉴侧边栏、标签页、表格密度、列设置、数据字典、部门与数据范围。首版集中维护一套前端。 |
| [React Admin](https://github.com/marmelab/react-admin)、[Refine](https://github.com/refinedev/refine) | 参考数据适配、分页和错误处理。资源注册和授权由 Rust 统一维护。 |
| [Spatie Permission](https://github.com/spatie/laravel-permission)、[固定上游的策略测试](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/authorization.rs)、[OpenRust 授权](../../../docs/zh-Hans/security/authorization.md) | 借鉴角色授权模型，复用类型化策略及请求校验。资源操作应接受同一套服务端授权检查。 |

## 开发与安装体验

通过 `./artisan install:admin` 启用 `vendor/openrust-admin/`，由包发现加载 `AdminServiceProvider`。复用[官方扩展安装器、包迁移和资源发布](../../../docs/zh-Hans/digging-deeper/packages.md)。安装器预检依赖、路由前缀和文件冲突，引导重编、迁移和创建首位管理员。用 `./artisan admin:user` 交互创建或授权已有用户，默认入口 `/admin`，不设置通用密码。通过 `vendor:publish` 按需发布配置、视图或资产，重装保留定制。

通过 `./artisan make:admin-resource Article --generate` 读取已编译模型及 Schema，在 `app/admin/resources/article_resource.rs` 生成可编辑源码，登记 Rust 模块和资源。自动排除密码、令牌、密钥，写入字段单独列出。关联路径和不确定类型交给开发者确认。应用还可按需添加 `app/admin/` 下的 `pages`、`actions`、`widgets`、`filters`。

当前生成器支持默认连接、自增 `id` 的顶层模型。自定义全局范围和软删除需显式实现。生成文章资源已通过双模式 HTTP CRUD 和关闭扩展后重编。补入只读作者关联、本人范围和批量发布后，两种模式均通过四账号 HTTP 和独立 TypeScript 客户端验收。已用生成产物验证编辑旧标签页撤权拒绝和恢复发布，用论坛夹具验证版块隔离和批量锁帖，详见[验收记录](../audits/admin.md)。完整博客和论坛应用验收分别归入对应应用计划。

| 文章资源入口 | 预期行为 |
| --- | --- |
| `grid()` | 标题搜索、作者关联、状态筛选、排序和分页，白名单限制可查询字段。批量发布按记录授权。 |
| `form()` | 标题必填且限制长度，正文支持 Markdown，状态按允许的转换保存。后端验证器返回字段错误并保留输入。 |
| `detail()` | 显示文章与作者信息，只加载可见字段，复用详情授权。 |
| `Action` | 发布操作有独立策略和确认提示，调用应用服务处理事务、审计及提交后的通知。 |

## 实现边界

- **页面与交互**。Rust 提供版本化的有限 JSON 描述，前端按标识选择已注册组件。查询、校验、授权、事务和回调留在后端。普通 CRUD 走同源 Session 与 CSRF。自定义页面应能复用布局和登录态。前端原型验证多标签页、面包屑、侧栏、搜索、列设置、明暗主题、键盘及手机布局。
- **资产与部署**。利用 `openrust::embed!` 和[包资产测试](../../../vendor/openrust-framework/tests/package_assets.rs)验证 `/vendor/admin/`、子路径、应用覆盖和内容哈希。预编译资源随版本分发，记录构建依赖和许可。运行时本地提供字体、图标和脚本。普通使用免 Node，Rust 源码和功能选择变更仍需重编。
- **权限与存储**。首版以 `admin_roles`、`admin_role_users`、`admin_role_permissions`、`admin_menus` 四张表为起点。角色权限关联保存注册表中的稳定能力标识，权限管理页从注册表列出可分配项。移除或更名权限时通过升级迁移清理或映射旧授权，并验证多副本撤权。首版支持本人范围与自定义查询，部门范围后续扩展。
- **通用能力**。复用 Storage、Lang、Validation、Queue、[Settings](../../../docs/zh-Hans/packages/settings.md) 和 [Activitylog](../../../docs/zh-Hans/packages/activitylog.md)。明确哪些是必需依赖，未启用的可选功能不注册入口。审计排除凭据。目标覆盖 18 种运行时语言和阿语 RTL，开发者文档保持三语。

## 实施顺序与退出条件

ADMIN-03～05 的资源列表可从网址恢复搜索、筛选、排序和页码。长文本与窄屏表单独立打开，已验证保存后返回、跨作者拒绝和旧表单撤权。ADMIN-09 已完成跨修订升级后的宿主定制复验。ADMIN-10 已记录三平台双模式制品、依赖和构建耗时。内置页面接入 18 语，阿语 RTL 与键盘操作通过 Firefox 桌面和 WebKit、Chromium 手机模拟验收。未使用实体手机，博客和论坛使用隔离业务夹具。

ADMIN-06 的操作审计已接入可选 Activitylog，包含后台直接登录、退出和写请求结果、独立查看权限、游标分页与操作日志页面。宿主登录管线、业务事务内的审计和提交后通知仍由相应业务接入。应用设置已通过 `SettingsPage` 接入可选 Settings，逐组授权并检查旧表单冲突。私有附件使用 `local` 磁盘和 `admin_media` 表，按操作和文件归属授权。消息中心由应用显式登记，复用数据库通知并按接收者隔离。工作台通过 `DASHBOARD_COUNT` 显式开启资源统计，沿用列表权限和数据范围。

ADMIN-07 已验证 Excel 导入回滚、导出范围和独立数据库 Worker 故障重试。ADMIN-10 已在 macOS 验证 SQLite、MySQL 和 PostgreSQL 的迁移回滚、重装、附件操作与双进程撤权，详见[验收记录](../audits/admin.md)。ADMIN-08 已实现部门岗位、跨部门兼任与 `organization::same_department` 查询范围。固定数据字典用 `Field::options` 统一显示、筛选、校验和 OpenAPI 枚举，修改后随应用重新编译。ADMIN-09 已验证自定义页面、同源组件和主题配置，工作台按已启用扩展的授权结果显示 Horizon、Pulse 和 Telescope 入口。

| 编号 | 范围 | 可核验结果 |
| --- | --- | --- |
| ADMIN-00 | 文章管理原型 | 完成内置后台、仅 API 模式和独立客户端验收，记录兼容版本、构建命令和运行证据。实测发现的限制在本计划中记录并处理。 |
| ADMIN-01～02 | 安装、工作台、管理员、角色权限和菜单 | 首装、停用、重装可复验。关闭时无后台路由、专属表访问或默认依赖泄漏。验证跨账号隔离与权限撤销。 |
| ADMIN-03～05 | 资源、表格、表单、详情、操作和生成器 | 生成的 Rust 文件能编译，已有文件受保护。用[博客](blog.md)验证关联及发布，用[论坛](forum.md)验证版块范围和批量操作。 |
| ADMIN-06～07 | 设置、媒体、审计、消息、仪表盘和导入导出 | 验证附件授权、操作审计、队列重试及导出数据范围。`admin-excel` 随后台按需启用，使用 calamine 0.40 流式读单元格和 rust_xlsxwriter 0.106 写 XLSX。同步导入限 100 行，导出限 1000 行，复用新增和列表的数据范围及独立权限。 |
| ADMIN-08～09 | 部门岗位、数据字典、主题与自定义组件 | 通过 `Page`、`register_page!`、`Block` 和同源 Web Components 定制页面，`admin` 配置提供标题与主色。验证部门范围及升级后定制保留。监控模块复用已启用扩展。 |
| ADMIN-10 | 发布验收 | 在 Windows、Linux、macOS 记录验证结果。覆盖 SQLite、MySQL、PostgreSQL 迁移与回滚，完整后台和纯 API 模式的真实 HTTP 与权限隔离，桌面与手机浏览器、18 语和 RTL、三语文档、安装升级与停用、独立制品运行。对比默认依赖、编译时间与运行性能，记录博客和论坛验证结果及未验范围。 |

博客和论坛业务表、模型、策略及示例数据由各应用维护。首个原型可以使用隔离夹具，各应用独立排期。
