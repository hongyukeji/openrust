# CMS 内容管理与门户建站

2026-12-20 用户采纳并授权开工。先执行[调研](#research)，再按[模块边界](#boundary)与[完整验收表](#acceptance)实施。原提案中的所有子项均为正式要求，不因优先级、实现先后或复用其他模块而删减。

## 原提案存档

以下为侧对话转交原文。原提案的时间描述只反映转交前状态。

**我建议增加 CMS，而且非常值得做。** 可以将 OpenRust 的官方业务模块确定为 Admin + CMS + Blog + Forum。

我核对了现有开发计划，目前尚未单独规划 CMS。

## 一、模块定位

| 模块 | 目录 | 核心职责 | 参考项目 |
|---|---|---|---|
| Admin | `vendor/openrust-admin` | 后台管理与二次开发框架 | Filament、Laravel Nova |
| CMS | `modules/cms` | 内容管理与企业门户建站 | Statamic、Wagtail、Strapi |
| Blog | `modules/blog` | 博客、自媒体、文章创作 | WordPress、Ghost、Typecho |
| Forum | `modules/forum` | 社区、论坛、用户互动 | Discourse、Flarum |

三个业务模块均支持独立安装、独立启用、组合使用。

## 二、CMS 应该具备哪些功能

| 功能 | 具体能力 |
|---|---|
| 内容模型 | 自定义模型、字段、关联、验证规则 |
| 栏目管理 | 无限级栏目、排序、权限、独立模板 |
| 内容管理 | 新闻、产品、案例、招聘、下载等 |
| 单页管理 | 关于我们、联系方式、服务协议 |
| 页面搭建 | 可复用区块、拖拽排序、页面预览 |
| 导航管理 | 多级导航、页头、页脚 |
| 广告管理 | Banner、轮播图、广告位、定时投放 |
| 表单管理 | 在线留言、咨询、报名、自定义表单 |
| 模板管理 | Blade 模板、主题切换、模板覆盖 |
| SEO | 自定义 URL、元信息、Sitemap、301 跳转 |
| 内容工作流 | 草稿、审核、定时发布、版本恢复 |
| 国际化 | 多语言内容、独立语言版本 |
| Headless CMS | API 内容输出、前后端分离 |
| 二次开发 | 自定义字段、区块、事件、钩子、扩展接口 |

内容模型可以借鉴 [Statamic](https://statamic.dev/content-modeling/collections)，页面区块可以借鉴 [Wagtail StreamField](https://docs.wagtail.org/en/stable/topics/streamfield.html)。

## 三、避免重复造轮子

这是增加 CMS 后最需要注意的地方。

```text
OpenRust Framework
│
├── Admin 后台开发框架
│   ├── Resource / Form / Table
│   ├── 权限与组织管理
│   ├── 媒体管理
│   ├── 操作审计
│   └── 扩展机制与钩子
│
└── Modules
    ├── CMS       企业建站与内容管理
    ├── Blog      博客与文章创作
    └── Forum     社区与论坛
```

建议将内容版本、审核发布、SEO、分类标签等确实存在共性的能力提取为可复用组件，按需使用。

- Blog 不强制依赖 CMS。
- Forum 不强制依赖 Blog 或 CMS。
- CMS 可以聚合 Blog 文章和 Forum 热门主题。
- 队列、缓存、文件存储、搜索、通知统一复用框架能力。
- 默认应用骨架保持轻量。

## 四、开发优先级

| 优先级 | 开发任务 |
|---|---|
| P0 | 完善 Admin 核心能力及扩展机制 |
| P0 | 确定 CMS、Blog、Forum 共用能力与模块边界 |
| P1 | 完成 Blog、Forum 已有开发计划 |
| P1 | 开发 CMS 内容模型、栏目、单页、模板及发布体系 |
| P2 | 页面搭建、主题生态、多语言及高级运营能力 |

**建议现在就把 CMS 纳入正式开发规划，提前确定架构边界。** 这样可以减少将来重构 Blog 和 Admin 的成本。

最终开发者使用 OpenRust，就能够快速搭建企业官网、资讯门户、个人博客、社区论坛以及定制化管理系统。

> 转交前的历史状态（原文末句）
>
> 目前仅做方案分析，尚未转交主对话，也未修改代码。

## P0 调研与采用依据 {#research}

2026-12-20 在 `95d452003` 及 `main` 复查。按下列用户原文执行，先联网调研，再设计和实现。后续引入新组件前重复许可、维护、接口及成本核对。

> 在设计和实现方案前，优先联网调研 GitHub 热门开源项目及相关技术生态，核实是否已有成熟、稳定且经过实践验证的解决方案。优先复用现有框架能力和优质开源组件，合理借鉴优秀项目的架构设计与最佳实践，严格遵循本项目的开发规范、命名约定、目录结构及使用习惯。在保证功能完整性、可维护性、可扩展性和性能的前提下，保持实现简洁、易用，避免重复造轮子、过度设计和引入不必要的依赖。

通过 GitHub Releases 最新稳定版、仓库归档状态、对应 tag 下的实现和许可核验。以下项目当次均未归档。日期为发行日期（UTC）。只读参考，不移植源码，不增加对应运行时。没有用关注数推断质量或性能。

| 参考与版本 | 核对内容与实际应用 | 采用与约束 |
|---|---|---|
| [Statamic v6.45.0](https://github.com/statamic/cms/releases/tag/v6.45.0) 12-18 | [集合](https://statamic.dev/content-modeling/collections)、[蓝图](https://statamic.dev/content-modeling/blueprints)、[字段和标识检查](https://github.com/statamic/cms/blob/v6.45.0/src/Fields/Blueprint.php)、[测试](https://github.com/statamic/cms/blob/v6.45.0/tests/Fields/BlueprintTest.php) | 内容归集合，字段声明由模型版本管理。自定义[许可](https://github.com/statamic/cms/blob/v6.45.0/LICENSE.md)涉及生产部署，保留设计思路，避免 PHP 与文件索引体系。 |
| [Wagtail v8.1.1](https://github.com/wagtail/wagtail/releases/tag/v8.1.1) 12-07 | [StreamField](https://docs.wagtail.org/en/stable/topics/streamfield.html)、[逐块校验](https://github.com/wagtail/wagtail/blob/v8.1.1/wagtail/blocks/stream_block.py)、[保留区块身份的测试](https://github.com/wagtail/wagtail/blob/v8.1.1/wagtail/tests/test_blocks.py#L3908)、[Bakery 演示站](https://github.com/wagtail/bakerydemo/blob/main/bakerydemo/base/models.py) | 保留稳定 ID、类型、顺序、值和逐块错误，限制数量与嵌套成本。[BSD-3-Clause](https://github.com/wagtail/wagtail/blob/v8.1.1/LICENSE)，避免引入 Django。 |
| [Strapi v5.67.0](https://github.com/strapi/strapi/releases/tag/v5.67.0) 12-16 | [文档服务事务](https://github.com/strapi/strapi/blob/v5.67.0/packages/core/core/src/services/document-service/repository.ts)、[发布流程](https://docs.strapi.io/cms/features/draft-and-publish)、[LaunchPad 页面模型](https://github.com/strapi/LaunchPad/blob/main/strapi/src/api/page/content-types/page/schema.json) | 草稿和线上快照分离，发布、撤下与语言独立。[社区 MIT 与企业版分开许可](https://github.com/strapi/strapi/blob/v5.67.0/LICENSE)。不引入第二套 Node 服务、API 或账户库。 |
| [Filament v5.12.7](https://github.com/filamentphp/filament/releases/tag/v5.12.7) 12-18 | [Builder 组件](https://github.com/filamentphp/filament/blob/v5.12.7/packages/forms/src/Components/Builder.php)、[官方用法](https://filamentphp.com/docs/5.x/forms/builder) | 复用 Admin 表单和拖排交互，区块注册与页面数据分离。[MIT](https://github.com/filamentphp/filament/blob/v5.12.7/LICENSE.md)，无需 Livewire。 |
| [Laravel Modules v13.6.1](https://github.com/nWidart/laravel-modules/releases/tag/v13.6.1) 12-12 | [Module 启停](https://github.com/nWidart/laravel-modules/blob/v13.6.1/src/Module.php)与[服务注册](https://github.com/nWidart/laravel-modules/blob/v13.6.1/src/LaravelModulesServiceProvider.php) | 沿用模块自有目录和 Provider。复用现有 Cargo 发现及 Artisan，无需运行时扫描和额外状态文件。[MIT](https://github.com/nWidart/laravel-modules/blob/v13.6.1/LICENSE.md)。 |
| [Zola v0.23.6](https://github.com/getzola/zola/releases/tag/v0.23.6) 09-12 | [Rust 栏目解析](https://github.com/getzola/zola/blob/v0.23.6/components/content/src/section.rs)、[栏目模板](https://www.getzola.org/documentation/content/section/) | 借鉴栏目模板分层。全站静态重建不能直接提供在线授权和实时撤稿。[EUPL-1.2](https://github.com/getzola/zola/blob/v0.23.6/LICENSE)，不引入第二套渲染器。 |

示例站为实际代码样例，未测这些产品的生产吞吐。首批只用工作区的框架、Admin 和已有 JSON 支持，无新增第三方运行依赖。依赖实测按普通依赖树与锁文件比较，后续核对指标含列表查询次数、区块批量读取、深树遍历、首屏资源体积、缓存失效和两副本发布延迟。

### 固定基线和本地入口

- [Laravel Rust 框架 v0.3.0 包文档](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/packages.md)、[服务注册](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/foundation/providers.rs)、[视图覆盖测试](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/vendor.rs#L144)、[应用入口](https://github.com/laravel/rust/blob/fbfe5334914f8dcb3808d6ca4233a80dc5bbc2a2/src/lib.rs)和[欢迎页测试](https://github.com/laravel/rust/blob/fbfe5334914f8dcb3808d6ca4233a80dc5bbc2a2/tests/welcome.rs)已取固定源码复核。上游使用 Registrar 注册、异步启动。此处沿用本仓 `ServiceProvider::config/register/boot` 与 `package_providers`，不将项目扩展声明为上游同名 API。
- [根工作区](../../../Cargo.toml)、[模块说明](../../../modules/README.md)、[博客装配](../../../modules/blog/src/providers/mod.rs)、[论坛装配](../../../modules/forum/src/providers/mod.rs)、[Admin 资源](../../../vendor/openrust-admin/src/resources/mod.rs)、[管理路由](../../../vendor/openrust-admin/src/routes/mod.rs)、[安装模式](../../../tests/admin/modes.py)与[双客户端](../../../tests/admin/relations.py)已经有可复用入口。初查 `modules/` 无 CMS。当前 `admin-api` 还会引入多种驱动，纯 API 只表明不带内置界面。保持根默认关闭，分别记普通依赖、启动访问和功能开关，不能以工作区成员数替代。

## 落地决策与依赖 {#boundary}

- **CMS-00 / P0**。保持 `vendor/openrust-admin` 为官方可选扩展。CMS 跟随 Blog 和 Forum 的 `modules/<name>` 目录，包名 `module-cms`，根 feature `cms` 选择 `admin-api` 与 `dep:module-cms`，需要内置 UI 时再加 `admin`。独立安装指三个业务模块彼此独立。复用 `module:install/enable/disable/list/migrate`，不在应用层写条件分支或新增平行安装器。默认无业务模块。各模块保留迁移前缀与表前缀、配置、三语、权限和命名路由。CMS 使用 `cms.*`、`cms_*`、后台 `cms-*`，门户和 API 预留 `/cms`、`/api/cms/v1`，不接管首页或全局 fallback。
- **共享机制**。Admin 负责 Resource、Form、Table、Page、认证授权、组织、菜单、媒体、审计、动作和 OpenAPI。CMS 对模型声明做白名单解释，复用表单验证和关系候选，不允许运行时提交 SQL、Rust 或 Blade。字段定义持久化为有修订的结构，常用过滤列、归属、语言、URL 与上线版本可索引。发布修订不可变，草稿指针与已发布指针分离，按语言在事务内做版本检查。启用跨模块复用前先用第二个真实消费者验证。分类标签、版本、审核、SEO 的业务规则先留在所属模块。
- **跨模块消费**。Blog 管理创作投稿，Forum 管理讨论、版主和可见性。CMS 聚合只调用启用模块登记的公开内容投影，来源返回公开标识、标题、摘要、规范链接和发布时间，分别测试最新文章与热门主题。由宿主或模块 Provider 在启动时登记，使用框架容器，模块停用则不显示该源。拒绝重复键，不跨模块直接查询私表，不回退到管理 API。未登记、已撤稿、越权、链接失效、来源停用和重新安装均需回归。
- **扩展点**。通过 Admin 的字段、动作、详情和表单钩子以及 CMS 模块的字段与区块注册点扩展。请求依次执行权限与范围、输入验证、事务内再验和持久化、提交后事件；失败回滚，外部副作用通过现有 Queue、通知与幂等处理。定时任务复用框架调度，文件放 Storage，缓存与队列驱动独立，Redis 缺失不能丢失发布状态。搜索按需使用框架和 Scout。无可选服务凭据时验证本地基础路径。
- **CMS-00 验收**。默认、单开三种、两两组合三种、同时开启三种，各在有无内置 UI 下核对普通依赖树、编译、实际 `module:list`、`route:list`、迁移清单、菜单、会话/API 和授权范围。实际安装、停用、重编、重装保留配置、内容与应用定制，关闭后不得访问对应表、注册处理器或开放旧路由。数据库用隔离 SQLite、MySQL、PostgreSQL。对工作进程按需补充退出重启、并发及撤权。不能用路由清单代替 HTTP 请求。
- **优先顺序**。P0 与 Admin R1/R2、开发者扩展验收并行核对。P1 同步推进[博客](blog.md)、[论坛](forum.md)与内容建模、栏目、发布及页面，P2 深化区块、主题、语言及运营。优先级仅控制顺序。菜单、占位页、空接口、单独示例或未消费的扩展声明不能判为完成。

## 十四项完整版本验收 {#acceptance}

每项须对表内所有子功能分别关联源码与断言、候选提交、命令及退出码、用户角色、操作前后持久化、正常与失败路径、浏览器或独立客户端、实际消费者、未验范围。下列目录相对 `modules/cms/src`，资源、语言、数据库和测试相对模块根，均为目标位置。已核实证据见[专项账本](../audits/cms.md)。未通过的子项逐项保留在[待办](../todo.md#cms)。

| 编号和功能 | 顺序与前置编号 | 实现入口 | 必验操作与结果 | 失败与权限 |
|---|---|---|---|---|
| CMS-01 内容模型 | P1，依赖 00 | `admin/resources/models、services/fields` | 建新闻和自定义模型，增改字段、关联和验证规则，独立客户端按实际定义录入并读回。模型修订与内容绑定。 | 拒重名、非法类型、越权关联和破坏已有值的修改，验证回滚及原版本读取。 |
| CMS-02 栏目管理 | P1，依赖 01 | `admin/resources/sections、repositories/sections` | 建任意深度父子栏目，移动、同级排序，分派权限和独立模板。前台面包屑与后台树重启后一致。 | 拒自指、成环、跨权限拖动或删除有子项栏目，直接访问仍鉴权。 |
| CMS-03 内容管理 | P1，依赖 01、02、11 | `admin/resources/entries、services/publication` | 新闻、产品、案例、招聘、下载分别建稿、编辑、审核和发布。核对分页检索、栏目归属、前台与 API 内容、下载文件。 | 拒错模型、无权修改、抢写和未发布附件下载，撤下后两个副本都不可读。 |
| CMS-04 单页管理 | P1，依赖 01、09、11 | `admin/resources/pages、http/pages` | 独立维护关于我们、联系方式、服务协议，预览修订，发布固定路径后跨进程读回。 | 拒重复或保留路径、越权覆盖和过期预览，编辑草稿不改线上版本。 |
| CMS-05 页面搭建 | P2，依赖 04、09、14 | `admin/blocks、services/composition` | 复用区块到两个单页，拖拽及键盘排序，保存后重开，预览与发布页核对身份、顺序和内容。 | 非法块和越权引用定位到行，拒绝循环嵌套与超限提交，不改原序。 |
| CMS-06 导航管理 | P1，依赖 02、04 | `admin/resources/navigation、resources/views` | 配置多级导航，分别渲染页头、页脚，排序、发布及隐藏后检查桌面和移动端。 | 拒循环、危险地址和越权编辑，目标下线或模块停用后链接不可越权显示。 |
| CMS-07 广告管理 | P2，依赖 05、11 | `admin/resources/placements、services/delivery` | 建广告位并投放 Banner、轮播图，验证排序、起止时刻、替换、撤销与多副本缓存。 | 拒非法时段、危险跳转、未授权素材和越权修改，过期与未开始均不展示。 |
| CMS-08 表单管理 | P2，依赖 01、14 | `admin/resources/forms、http/submissions` | 分别提交留言、咨询、报名和自定义表单。核对动态验证、回执、持久化、后台按权查看与通知。 | 拒伪造字段、过期定义、重复提交和超频。验证隐私脱敏、跨账号拒读与通知失败恢复。 |
| CMS-09 模板管理 | P1/P2，依赖 00 | `providers、resources/views、services/themes` | Blade 列表、详情、单页，应用覆盖模块视图，启用第二主题后切回，验证视图缓存和发布资源。 | 拒未注册主题、模板路径穿越、数据库提交的可执行内容与越权切换，失败仍使用先前有效主题。 |
| CMS-10 SEO | P1，依赖 02、04、11 | `services/urls、http/sitemap` | 保存自定义 URL 与元信息，查看页面源码和 Sitemap，改址后旧地址 301 到新地址，核对缓存和语言。 | 拒冲突、重定向环、外站目标与无权变更，草稿、撤稿及预览地址不进入站点地图。 |
| CMS-11 内容工作流 | P1，依赖 01、00 | `services/publication、providers、database/migrations` | 作者存草稿并提审，审核人拒绝、再审、定时发布、撤回和版本恢复。核对修订快照、审计、定时器、Worker 和真实公开读取。 | 拒越权、旧修订和重复执行，杀进程重启、双副本争用、通知重试不能重复发布或通知。 |
| CMS-12 国际化 | P2，依赖 03、04、10、11 | `services/locales、lang、repositories/versions` | 同一内容独立创建不同语言版本，分别审核、定时、恢复和撤回，核对 URL、元信息、导航与 API。 | 缺译、过期修订、跨语言越权或错误语言不得泄露草稿，单语言改动不影响其他版本。 |
| CMS-13 Headless CMS | P1，依赖 01、11 | `routes/api、http、repositories/published` | 独立前端只依赖公开 API，按栏目、语言、URL 获取列表、详情及区块，核对分页、缓存更新与 Blade 一致性。 | 拒错参数和内部字段，验证匿名不可读草稿、私有附件、归档及已撤内容，不依赖后台会话。 |
| CMS-14 二次开发 | P1/P2，依赖 00、01 | `providers、admin、services、tests/consumer` | 隔离宿主新增自定义字段和区块，注册校验钩子、事件监听、扩展接口并完成真实页面渲染及 API 读回。 | 拒重复注册和不可信输出。核对钩子顺序、回滚不发事件、提交后幂等、停用再装和定制保留。 |
