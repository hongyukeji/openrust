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
- [根工作区](../../../Cargo.toml)、[模块说明](../../../docs/zh-Hans/packages/modules.md)、[博客装配](../../../modules/blog/src/providers/mod.rs)、[论坛装配](../../../modules/forum/src/providers/mod.rs)、[Admin 资源](../../../vendor/openrust-admin/src/resources/mod.rs)、[管理路由](../../../vendor/openrust-admin/src/routes/mod.rs)、[安装模式](../../../tests/acceptance/tests/admin_modes.rs)与[双客户端](../../../tests/acceptance/tests/admin_relations.rs)已经有可复用入口。初查 `modules/` 无 CMS。当前 `admin-api` 还会引入多种驱动，纯 API 只表明不带内置界面。保持根默认关闭，分别记普通依赖、启动访问和功能开关，不能以工作区成员数替代。

## 落地决策与依赖 {#boundary}

- **CMS-00 / P0**。保持 `vendor/openrust-admin` 为官方可选扩展。CMS 跟随 Blog 和 Forum 的 `modules/<name>` 目录，包名 `module-cms`，根 feature `cms` 选择 `admin-api` 与 `dep:module-cms`，需要内置 UI 时再加 `admin`。独立安装指三个业务模块彼此独立。复用 `module:install/enable/disable/list/migrate`，不在应用层写条件分支或新增平行安装器。默认无业务模块。各模块保留迁移前缀与表前缀、配置、三语、权限和命名路由。CMS 使用 `cms.*`、`cms_*`、后台 `cms-*`，门户和 API 预留 `/cms`、`/api/cms/v1`，不接管首页或全局 fallback。
- **共享机制**。Admin 负责 Resource、Form、Table、Page、认证授权、组织、菜单、媒体、审计、动作和 OpenAPI。CMS 对模型声明做白名单解释，复用表单验证和关系候选，不允许运行时提交 SQL、Rust 或 Blade。字段定义持久化为有修订的结构，常用过滤列、归属、语言、URL 与上线版本可索引。发布修订不可变，草稿指针与已发布指针分离，按语言在事务内做版本检查。启用跨模块复用前先用第二个真实消费者验证。分类标签、版本、审核、SEO 的业务规则先留在所属模块。
- **模型和字段**。参考 [Statamic 蓝图](https://statamic.dev/content-modeling/blueprints)的有序字段与独立标识，以及 [Wagtail 结构变更](https://docs.wagtail.org/en/stable/advanced_topics/streamfield_migrations.html)对重命名和存量内容的处理。复用 Admin 的 `Resource`、`HasMany` 和版本锁，定义只写 `cms_models`、`cms_model_fields`。模型标识按所有者唯一，字段标识和位置按模型唯一。已保存的标识、类型和字段编号固定，可改显示名、换位和追加。见[模型实测](../audits/cms.md#models)。
- **定时发布**。沿用博客预约中的 Admin `ScheduledAction`，复用框架调度、类型化唯一任务和数据库通知。到期记录按编号每页 100 条读取。队列只带审核编号和版本，任务被丢弃后数据库保留预约。2 分钟唯一锁用于减少重复任务，最终由数据库行锁、状态、审核版本和同事务的通知保证一致性。见[并发、中断与恢复](../audits/cms.md#schedule)。
- **审核发布**。对照 [Statamic 的工作副本和线上版本](https://statamic.dev/revisions) 与 [Wagtail 审核工作流](https://github.com/wagtail/wagtail/blob/main/wagtail/models/workflows.py)。复用 Admin 资源动作、状态、权限和乐观版本控制，借鉴博客独立审核资源的边界。审核状态保存在送审修订，作者继续编辑不改线上快照。只在明确开启时通过白名单返回公开字段，跨模块没有强制依赖。参见[审核实测](../audits/cms.md#review)。
- **版本恢复**。对照 [Wagtail 修订](https://docs.wagtail.org/en/stable/reference/models.html#revision) 和 [WordPress 的恢复过程](https://developer.wordpress.org/reference/functions/wp_restore_post_revision/)。复用 Admin 编辑动作和主子表写事务，从同账号同草稿的历史记录重建输入，重新核对当前权限、模型、关联和媒体编号，新增带来源的修订。历史不覆盖，不自动发布，不引入新依赖。参见[恢复实测](../audits/cms.md#restore)。
- **内容关联**。参照 [Statamic Entries](https://statamic.dev/fieldtypes/entries) 的记录选择方式，采用 Admin `RelationSelect` 和 `Link::BelongsTo`，保持账号范围、权限和分页筛选。每条草稿有一个可空栏目和一个可空的内容引用。两者可反向筛选，不生成镜像记录或额外关系表。相反引用先协调同账号的锁顺序。当前不提供任意多值关系建模，公开投影仍随发布验收。见[关联实测](../audits/cms.md#links)。
- **字段规则**。参考 [Statamic 6 校验](https://statamic.dev/content-modeling/validation)的字段定义与 [Wagtail 嵌套错误](https://docs.wagtail.org/en/stable/advanced_topics/streamfield_validation.html)。核对固定框架 `e67594d1f` 的 `docs/validation.md`、`crates/http/src/validation/rules.rs` 和 `tests/validation_classic.rs`。本仓运行期字段复用 `RuleSet`、`Rule::required_with`、`Rule::max_length` 和 `Validator`。只接受布尔开关、字符上限和模型内的来源标识，禁止写入任意规则表达式。按提交值判定，不递归填值。见[规则验收](../audits/cms.md#rules)。
- **内容草稿**。核对 [Wagtail 8.1.1 Revision](https://docs.wagtail.org/en/stable/reference/models.html#revision) 的可序列化内容和[文章修订](https://developer.wordpress.org/reference/functions/wp_save_post_revision/)的历史边界。复用博客版本时间线、Admin 的关联选择、主子表和事务回调。每次成功保存都生成修订，连同模型有序字段和显示名一并封存，不依赖之后的定义。保留私有编辑与公开发布的边界，不增加第三方依赖。见[草稿实测](../audits/cms.md#drafts)。
- **跨模块消费**。Blog 管理创作投稿，Forum 管理讨论、版主和可见性。CMS 聚合只调用启用模块登记的公开内容投影，来源返回公开标识、标题、摘要、规范链接和发布时间，分别测试最新文章与热门主题。由宿主或模块 Provider 在启动时登记，使用框架容器，模块停用则不显示该源。拒绝重复键，不跨模块直接查询私表，不回退到管理 API。未登记、已撤稿、越权、链接失效、来源停用和重新安装均需回归。 已通过[公开来源聚合、停用和恢复](../audits/cms.md#public-sources)。来源通过 Admin 的公开投影注册表登记，CMS 不引用业务模块的类型，也不直接读取其表。
- **扩展点**。通过 Admin 的字段、动作、详情和表单钩子以及 CMS 模块的字段与区块注册点扩展。请求依次执行权限与范围、输入验证、事务内再验和持久化、提交后事件；失败回滚，外部副作用通过现有 Queue、通知与幂等处理。定时任务复用框架调度，文件放 Storage，缓存与队列驱动独立，Redis 缺失不能丢失发布状态。搜索按需使用框架和 Scout。无可选服务凭据时验证本地基础路径。
- **CMS-00 验收**。默认、单开三种、两两组合三种、同时开启三种，各在有无内置 UI 下核对普通依赖树、编译、实际 `module:list`、`route:list`、迁移清单、菜单、会话/API 和授权范围。实际安装、停用、重编、重装保留配置、内容与应用定制，关闭后不得访问对应表、注册处理器或开放旧路由。数据库用隔离 SQLite、MySQL、PostgreSQL。对工作进程按需补充退出重启、并发及撤权。不能用路由清单代替 HTTP 请求。
- **优先顺序**。P0 与 Admin R1/R2、开发者扩展验收并行核对。P1 同步推进[博客](blog.md)、[论坛](forum.md)与内容建模、栏目、发布及页面，P2 深化区块、主题、语言及运营。优先级仅控制顺序。菜单、占位页、空接口、单独示例或未消费的扩展声明不能判为完成。

### 已发布内容与单页

核对固定框架的视图查找与本仓 `view/file_view_finder.rs`、`package_assets.rs` 后，沿用包命名空间及宿主优先的查找方式。参考 [Zola 的栏目和单页视图](https://www.getzola.org/documentation/templates/overview/)、[WordPress 的模板层级](https://developer.wordpress.org/themes/templates/template-hierarchy/) 与 [Statamic 的视图](https://statamic.dev/views)。只采用分层选择方式，复用 Blade 和现有修订表，未复制外部代码或引入模板引擎。栏目只能选择登记名，数据库不保存可执行模板。单页共享草稿、审核、定时与恢复操作，以创建时确定的唯一标识关联已发布版本。访客网页与公开接口分别显式开启。见[前台验收](../audits/cms.md#site)。栏目面包屑、主题切换、完整页面预览和跨功能联验继续独立跟踪。

[Wagtail 8.1.1 预览契约](https://docs.wagtail.org/en/stable/reference/models.html#previewablemixin)与 [Statamic 6 预览](https://statamic.dev/control-panel/live-preview)都区分编辑中的内容和已发布内容。联系方式沿用草稿与审核详情的授权范围，在两个详情区块分别展示对应修订的公开值。[链接规则](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/a)采用固定的电话和邮箱协议，不接受任意链接。复用模型文本字段、框架邮箱校验、Admin 详情区块与 Blade，仅新增一列可选版式，无第三方依赖。见[实测](../audits/cms.md#contact)。

### 招聘开放与截止

参考 [Statamic 6 集合日期行为](https://statamic.dev/content-modeling/collections)、[Wagtail 页面源码](https://github.com/wagtail/wagtail/blob/main/wagtail/models/pages.py)及 [Google 职位过期指引](https://developers.google.com/search/docs/appearance/structured-data/job-posting#remove-job-postings)。本仓复用已验证的自定义字段、审核修订、UTC 时间与查询条件分组。沿用框架数据库和模板，未引入第三方依赖。每份修订记录独立的起止秒数，在访客查询分页前过滤，普通修订两列留空。审核状态和访客可见时间彼此独立，不引入额外调度或重复发布流程。只公开明确选择招聘版式的地点和时间。岗位申请表和搜索引擎结构化数据不属于此项。

### 下载的授权与撤回

核对 [Wagtail 8.1 文档交付](https://docs.wagtail.org/en/stable/advanced_topics/documents/storing_and_serving.html)、[主线读取入口](https://github.com/wagtail/wagtail/blob/main/wagtail/documents/views/serve.py)、[Statamic 6.x 资产](https://github.com/statamic/cms/blob/6.x/src/Assets/Asset.php)和 [OWASP 文件上传建议](https://cheatsheetseries.owasp.org/cheatsheets/File_Upload_Cheat_Sheet.html)。借鉴按访问权限取文件，复用 Admin 私有磁盘、媒体引用、框架流式附件与 CMS 发布事务。草稿内部资料与公开选择分开，发布只保留通过审核的文件引用。每次下载核对当前修订、归属和引用，支持撤稿。无需第三方库、新表或永久公开 URL。已下载副本不可撤回。

### 产品规格、图库和案例引用

对照 [Statamic 6 资产](https://statamic.dev/fieldtypes/assets)、[内容选择](https://statamic.dev/fieldtypes/entries)、[Wagtail 8.1.1 模板图片](https://docs.wagtail.org/en/stable/topics/images.html)及 [Bakery 示例的内容模型](https://github.com/wagtail/bakerydemo/blob/main/bakerydemo/breads/models.py)。示例用于核对结构，不作为生产规模证据。采用有范围的媒体选择与图片衍生输出。沿用 Admin 关联、私有磁盘、图像解码限制、CMS 字段定义与修订，原文件不直接作为图库响应，不添加新库、表或交易功能。产品只公开显式标记的规格，案例引用同一作者的已发布产品，公开页面实时核对关联的目标版式与可见性。

### 页头与页脚的数据边界

对照 [Statamic 6 导航](https://statamic.dev/tags/nav)、[导航结构](https://github.com/statamic/cms/blob/6.x/src/Structures/Nav.php)、[Wagtail Bakery 的公开内容筛选](https://github.com/wagtail/bakerydemo/blob/main/bakerydemo/base/templatetags/navigation_tags.py)和 [W3C 折叠导航交互](https://www.w3.org/WAI/ARIA/apg/patterns/disclosure/examples/disclosure-navigation/)。示例用于核对交互和筛选。沿用 Admin 的 Tree、范围、选择、版本及权限，复用 CMS 已发布修订与开放窗口。一个导航表允许单独编排站点两个区域，避免为相同内容复制修订。授权编辑的导航调整立即生效。只允许站内目标，前台批量复核，原生 details 和 summary 实现键盘展开，无新增前端依赖。见[导航实测](../audits/cms.md#navigation)。

## 十四项完整版本验收 {#acceptance}

每项须对表内所有子功能分别关联源码与断言、候选提交、命令及退出码、用户角色、操作前后持久化、正常与失败路径、浏览器或独立客户端、实际消费者、未验范围。下列目录相对 `modules/cms/src`，资源、语言、数据库和测试相对模块根，均为目标位置。已核实证据见[专项账本](../audits/cms.md)。未通过的子项逐项保留在[待办](../todo.md#cms)。

| 编号和功能 | 顺序与联验参考 | 实现入口 | 必验操作与结果 | 失败与权限 |
|---|---|---|---|---|
| CMS-01 内容模型 | P1，联验 00 | `admin/resources/models、services/models` | 建新闻和自定义模型，增改字段、关联和验证规则，独立客户端按实际定义录入并读回。模型修订与内容绑定。 | 拒重名、非法类型、越权关联和破坏已有值的修改，验证回滚及原版本读取。 |
| CMS-02 栏目管理 | P1，联验 01、09 | `admin/resources/sections` 与 Admin 的 `Tree` | 建任意深度父子栏目，移动、同级排序，分派权限和独立模板。前台面包屑与后台树重启后一致。 | 拒自指、成环、跨权限拖动或删除有子项栏目，直接访问仍鉴权。 |
| CMS-03 内容管理 | P1，联验 01、02、11 | `admin/resources/entries、services/publication` | 新闻、产品、案例、招聘、下载分别建稿、编辑、审核和发布。核对分页检索、栏目归属、前台与 API 内容、下载文件。 | 拒错模型、无权修改、抢写和未发布附件下载，撤下后两个副本都不可读。 |
| CMS-04 单页管理 | P1，联验 01、09、11 | `admin/resources/entries、http/controllers/site` | 独立维护关于我们、联系方式、服务协议，预览修订，发布固定路径后跨进程读回。 | 拒重复或保留路径、越权覆盖和过期预览，编辑草稿不改线上版本。 |
| CMS-05 页面搭建 | P2，联验 04、09、14 | `admin/resources/entries、services/composition` | 复用区块到两个单页，拖拽及键盘排序，保存后重开，预览与发布页核对身份、顺序和内容。 | 非法块和越权引用定位到行，拒绝循环嵌套与超限提交，不改原序。 |
| CMS-06 导航管理 | P1，联验 02、04 | `admin/resources/navigation、resources/views` | 配置多级导航，分别渲染页头、页脚，排序、发布及隐藏后检查桌面和移动端。 | 拒循环、危险地址和越权编辑，目标下线或模块停用后链接不可越权显示。 |
| CMS-07 广告管理 | P2，联验 05、11 | `admin/resources/placements、services/delivery` | 建广告位并投放 Banner、轮播图，验证排序、起止时刻、替换、撤销与多副本缓存。 | 拒非法时段、危险跳转、未授权素材和越权修改，过期与未开始均不展示。 |
| CMS-08 表单管理 | P2，联验 01、14 | `admin/resources/forms、http/controllers/forms、services/forms` | 分别提交留言、咨询、报名和自定义表单。核对动态验证、回执、持久化、后台按权查看与通知。 | 拒伪造字段、过期定义、重复提交和超频。验证隐私脱敏、跨账号拒读与通知失败恢复。 |
| CMS-09 模板管理 | P1/P2，联验 00 | `providers、resources/views、services/themes` | Blade 列表、详情、单页，应用覆盖模块视图，启用第二主题后切回，验证视图缓存和发布资源。 | 拒未注册主题、模板路径穿越、数据库提交的可执行内容与越权切换，失败仍使用先前有效主题。 |
| CMS-10 SEO | P1，联验 02、04、11 | `services/urls、http/sitemap` | 保存自定义 URL 与元信息，查看页面源码和 Sitemap，改址后旧地址 301 到新地址，核对缓存和语言。 | 拒冲突、重定向环、外站目标与无权变更，草稿、撤稿及预览地址不进入站点地图。 |
| CMS-11 内容工作流 | P1，联验 01、00 | `services/publication、providers、database/migrations` | 作者存草稿并提审，审核人拒绝、再审、定时发布、撤回和版本恢复。核对修订快照、审计、定时器、Worker 和真实公开读取。 | 拒越权、旧修订和重复执行，杀进程重启、双副本争用、通知重试不能重复发布或通知。 |
| CMS-12 国际化 | P2，联验 03、04、10、11 | `services/locales、lang、repositories/versions` | 同一内容独立创建不同语言版本，分别审核、定时、恢复和撤回，核对 URL、元信息、导航与 API。 | 缺译、过期修订、跨语言越权或错误语言不得泄露草稿，单语言改动不影响其他版本。 |
| CMS-13 Headless CMS | P1，联验 01、02、05、10、11、12 | `routes/api、http、repositories/published` | 独立前端只依赖公开 API，按栏目、语言、URL 获取列表、详情及区块，核对分页、缓存更新与 Blade 一致性。 | 拒错参数和内部字段，验证匿名不可读草稿、私有附件、归档及已撤内容，不依赖后台会话。 |
| CMS-14 二次开发 | P1/P2，联验 00、01 | `providers、admin、services、tests/consumer` | 隔离宿主新增自定义字段和区块，注册校验钩子、事件监听、扩展接口并完成真实页面渲染及 API 读回。 | 拒重复注册和不可信输出。核对钩子顺序、回滚不发事件、提交后幂等、停用再装和定制保留。 |

## 独立功能清单 {#items}

下列稳定编号用于[逐条待办](../todo.md#cms)和[同编号证据](../audits/cms.md#items)。每行的开发前置仅作编码顺序；00A 指已确定的模块边界和可编译宿主。00B 指完整安装与开关矩阵。联验编号表示对应父项的实际相关路径，双向联验不构成编译依赖。公开聚合还须与 Blog、Forum 各自启用和关闭联验。上文大项是联验范围概要，以下列开发前置为准。每项均须验证该角色的授权和另一无权主体直接请求被拒，写后换进程读回，拒绝后数据库、文件、缓存和消息无错误变动。以 UI、API、Worker、扩展消费者等实际入口为准。子项、00B 与适用横向检查全部通过才能关闭父项。

| 编号 | 原表子功能 | 顺序 | 开发前置 | 联验 | 目标入口 | 角色、输入与通过标准 |
|---|---|---|---|---|---|---|
| CMS-01.01 | 自定义模型 | P1 | 00A | 02 03 08 11 13 14 | `admin/resources/models、repositories/models` | 站点管理员建立 news 和 case 两个模型，重启后可分别使用。重复键和非管理员写入被拒。 |
| CMS-01.02 | 字段 | P1 | 01.01 | 02 03 08 11 13 14 | `admin/resources/models、services/models` | 建模员增加标题、整数和时间字段，独立客户端读回类型与顺序。拒保留键和误删在用字段。 |
| CMS-01.03 | 关联 | P1 | 01.02 02.01 11.01 | 03 08 13 14 | `services/relations` | 编辑关联获准的案例和栏目，双向查回所选 ID。拒越权编号、循环与悬空引用。 |
| CMS-01.04 | 验证规则 | P1 | 01.02 11.01 | 02 03 08 13 14 | `services/validation` | 建模员设置必填、长度及联动规则。浏览器和 API 同一无效输入定位同一字段且无半条记录。 |
| CMS-02.01 | 无限级栏目 | P1 | 00A | 03 05 06 09 10 12 13 | `admin/resources/sections` | 编辑建立根、子、孙栏目并移动子树，重开保留父链。拒自指、挂至子孙和删除非空父项，深树见 PERF。 |
| CMS-02.02 | 排序 | P1 | 02.01 | 03 05 06 09 10 12 13 | `admin/resources/sections` | 编辑拖动和键盘重排同级栏目，刷新顺序和版本一致。拒跨父、缺项与旧版本，整组不变。 |
| CMS-02.03 | 权限 | P1 | 02.01 | 03 05 06 09 10 12 13 | `admin/resources/sections` | 管理员分授浏览、增改、删除和归属范围。撤权后旧标签、直达、选项和另一进程均不可操作。 |
| CMS-02.04 | 独立模板 | P1 | 02.01 09.01 | 03 05 06 09 10 12 13 | `admin/resources/sections、services/site` | 编辑为两个栏目指定不同已注册视图，前台分别渲染，拒无效模板名、路径穿越和越权切换。 |
| CMS-03.01 | 新闻 | P1 | 01.04 02.01 09.01 11.02 | 02 05 08 10 11 12 13 | `admin/resources/entries、repositories/site` | 作者创建两条新闻并指定栏目，审核后列表和详情按发布时间一致。未审内容对访客不可见。 |
| CMS-03.02 | 产品 | P1 | 01.04 11.01 | 02 05 08 10 11 12 13 | `services/catalog、services/assets、resources/views/article.blade.html` | 编辑维护产品规格、图库和详情，访客只见已发布产品。拒非授权媒体，不涉及交易订单。 |
| CMS-03.03 | 案例 | P1 | 01.03 03.02 11.01 | 02 05 08 10 11 12 13 | `services/catalog、services/site、resources/views/article.blade.html` | 编辑录入案例并引用产品，前台展示可见关联。产品撤下后不泄露旧链接。 |
| CMS-03.04 | 招聘 | P1 | 01.04 11.01 | 02 05 08 10 11 12 13 | `services/vacancy、repositories/reviews、resources/views/article.blade.html` | 编辑保存岗位、地区和截止日，访客查看有效岗位。错误区间拒写，过期状态在缓存后仍准确。 |
| CMS-03.05 | 下载等 | P1 | 01.04 11.01 | 02 05 08 10 11 12 13 | `services/assets、admin/resources/entries、resources/views/article.blade.html` | 编辑上传附件并发布下载项，访客下载核对字节摘要。拒越界文件、撤稿后旧下载地址及未发布附件。 |
| CMS-04.01 | 关于我们 | P1 | 09.01 11.02 | 05 06 09 10 11 12 13 | `admin/resources/entries、services/site` | 编辑创建关于我们并发布，固定路径跨进程读回。拒重复路径，更新草稿不改在线页。 |
| CMS-04.02 | 联系方式 | P1 | 04.01 01.04 | 05 06 09 10 11 12 13 | `services/contact、admin/resources/entries、resources/views/page.blade.html` | 编辑维护联系方式并预览，线上核对展示与链接。拒危险链接、未授权地址修改与注入。 |
| CMS-04.03 | 服务协议 | P1 | 04.01 11.04 | 05 06 09 10 11 12 13 | `services/versions、services/publication` | 法务编辑发布新版服务协议，原版可追溯。拒过期修订覆盖，回退后正文与版本一致。 |
| CMS-05.01 | 可复用区块 | P2 | 04.01 14.05 | 03 04 07 09 12 13 14 | `admin/resources/entries、services/composition` | 设计师将同一图文块放入两个页面，复用更新遵守发布版本。拒未知块、循环引用和超限嵌套。 |
| CMS-05.02 | 拖拽排序 | P2 | 05.01 | 03 04 07 09 12 13 14 | `admin/resources/entries、openrust-admin/resources/js/children.tsx` | 编辑鼠标拖拽及键盘调整顺序，保存重开核对块 ID 与顺序。取消不写入，旧版重排冲突。 |
| CMS-05.03 | 页面预览 | P2 | 05.01 | 03 04 07 09 12 13 14 | `http/controllers/site、services/versions` | 编辑预览未发布页面，对比桌面和窄屏实际结果。拒过期或越权预览地址，访客缓存无草稿。 |
| CMS-06.01 | 多级导航 | P1 | 02.01 04.01 | 02 04 09 10 12 13 | `admin/resources/navigation、services/navigation` | 编辑建三级导航，移动节点后前台顺序持久化。拒成环、未获准目标和危险协议。 |
| CMS-06.02 | 页头 | P1 | 06.01 | 02 04 09 10 12 13 | `resources/views/header` | 编辑绑定页头导航，访客展开二级并直达，移动端键盘可用。撤下目标后页头不再链接。 |
| CMS-06.03 | 页脚 | P1 | 06.01 | 02 04 09 10 12 13 | `resources/views/footer` | 编辑单独发布页脚分组和协议链接，核对页头未改变。失效链接被隐藏，拒跨区改写。 |
| CMS-07.01 | Banner | P2 | 07.03 | 05 09 11 12 13 | `admin/resources/placements、services/delivery` | 运营绑定图、替代文本与目标地址。前台核对响应式展示，拒私有图和危险链接。 |
| CMS-07.02 | 轮播图 | P2 | 07.01 | 05 09 11 12 13 | `views/carousel` | 运营排序三张图，访客键盘切换、暂停和窄屏查看。无效项不展示，单项可读。 |
| CMS-07.03 | 广告位 | P2 | 05.01 | 05 09 11 12 13 | `admin/resources/placements` | 运营创建不同位置并绑定页面，核对各自素材和无素材状态。拒重复标识和跨站修改。 |
| CMS-07.04 | 定时投放 | P2 | 07.03 11.03 | 05 09 11 12 13 | `services/delivery` | 运营设定起止时间，前后台跨边界读回，双副本重复调度不重复投放。拒反向时段。 |
| CMS-08.01 | 在线留言 | P2 | 08.04 | 01 03 04 11 12 14 | `http/controllers/forms、services/forms` | 访客留言，客服在获准收件箱查回。拒重复和超频提交，陌生账号不可读。 |
| CMS-08.02 | 咨询 | P2 | 08.04 | 01 03 04 11 12 14 | `http/controllers/forms、services/forms` | 访客带产品来源咨询，客服分派与通知可追踪。拒伪造来源，通知失败重试不丢单。 |
| CMS-08.03 | 报名 | P2 | 08.04 | 01 03 04 11 12 14 | `http/controllers/forms、services/forms` | 访客提交报名表，授权人员核对名额和结果。截止后拒收，并发最后一席不能超额。 |
| CMS-08.04 | 自定义表单 | P2 | 01.04 14.05 | 01 03 04 11 12 14 | `admin/resources/forms` | 建模员增添字段与必填条件后发布表单，提交保存定义版本。拒未知键、旧定义和非法值。 |
| CMS-09.01 | Blade 模板 | P1 | 00A 11.02 | 02 04 05 06 07 10 12 | `providers、resources/views` | 开发者登记列表、详情与单页 Blade 文件，渲染时转义用户内容。拒模板路径输入及数据库可执行模板。 |
| CMS-09.02 | 主题切换 | P2 | 09.01 | 02 04 05 06 07 10 12 | `services/themes` | 站点管理员在两套主题间切换，资源和缓存同步。缺失文件或预检失败保留旧主题。 |
| CMS-09.03 | 模板覆盖 | P1 | 09.01 | 02 04 05 06 07 10 12 | `providers、resources/views` | 宿主开发者覆盖单个视图，重装后保持定制，其余视图沿用包默认。移除覆盖后回落正确。 |
| CMS-10.01 | 自定义 URL | P1 | 04.01 | 02 03 04 06 11 12 13 | `services/urls` | 编辑设置自定义 URL，按规范化路径查询唯一已发布内容。拒保留路径、重复和歧义编码。 |
| CMS-10.02 | 元信息 | P1 | 09.01 11.01 | 02 03 04 06 11 12 13 | `http/controllers/site、views/article、page` | 编辑设置标题、描述和规范地址，访客检查源码转义与回落。草稿元信息不外泄。 |
| CMS-10.03 | Sitemap | P1 | 10.01 11.02 | 02 03 04 06 11 12 13 | `http/controllers/sitemap、repositories/urls` | 爬虫拉取并解析 Sitemap，核对分页、域名与已发布 URL。撤稿和私有内容不出现。 |
| CMS-10.04 | 301 跳转 | P1 | 10.01 | 02 03 04 06 11 12 13 | `http/controllers/site、services/urls` | 编辑改址后旧地址一次 301 到新地址，直接路由正常。拒外站、环和多跳链。 |
| CMS-11.01 | 草稿 | P1 | 01.02 | 01 03 04 05 07 10 12 13 14 | `admin/resources/entries、services/versions、repositories/entries` | 作者保存草稿和新修订，重启后版本递增。旧标签修改冲突，匿名和其他作者不可读。 |
| CMS-11.02 | 审核 | P1 | 11.01 | 01 03 04 05 07 10 12 13 14 | `services/publication` | 审核人退回附理由，作者重提后通过，核对审计及公开快照。拒自审和重复批准。 |
| CMS-11.03 | 定时发布 | P1 | 11.02 | 01 03 04 05 07 10 12 13 14 | `providers/schedule` | 编辑预约、改期和撤销，运行两个调度及独立 Worker，核对最终版本与一次通知。旧任务和中断重试不覆盖。 |
| CMS-11.04 | 版本恢复 | P1 | 11.01 01.03 01.04 | 01 03 04 05 07 10 12 13 14 | `services/versions` | 编辑恢复指定版本为新草稿，核对引用、附件与原历史。拒跨内容恢复和权限已失效的引用。 |
| CMS-12.01 | 多语言内容 | P2 | 11.01 | 02 03 04 05 06 09 10 11 13 | `services/locales` | 译者为同一条目创建简中、繁中与英文，按语言读取和切换。未知语言拒写，未发布译文不参与回落。 |
| CMS-12.02 | 独立语言版本 | P2 | 12.01 11.02 | 02 03 04 05 06 09 10 11 13 | `repositories/locales、services/versions` | 译者分别审核、定时、恢复及撤下译文，核对独立修订号。语言权限与缓存互不串用。 |
| CMS-13.01 | API 内容输出 | P1 | 11.02 | 01 02 03 04 05 06 07 09 10 11 12 14 | `routes/mod、http/controllers/entries` | 匿名按栏目、语言、URL 获取规范分页和详情，与公开页一致。非法筛选拒绝，无管理字段和私有文件。 |
| CMS-13.02 | 前后端分离 | P1 | 13.01 | 01 02 03 04 05 06 07 09 10 11 12 14 | `tests/sections/headless、tests/admin/cms_reader.mjs` | 前端开发者从独立站点使用公开契约渲染栏目与详情，不依赖后台 Schema。验证跨域、失败恢复及撤稿后失效。 |
| CMS-14.01 | 自定义字段 | P1 | 01.02 14.05 | 01 05 08 09 11 13 | `extensions、services/{validation,publication}` | 宿主模块登记自定义字段，验证显示、校验、保存和 API 投影。重复标识失败，停用不丢原值。 |
| CMS-14.02 | 区块 | P2 | 05.01 14.05 | 01 05 08 09 11 13 | `extensions/blocks、services/composition` | 宿主模块登记自定义区块，在真实页面插入和渲染。非法输出被拒，停用不泄露原始配置。 |
| CMS-14.03 | 事件 | P1 | 11.01 14.05 | 01 05 08 09 11 13 | `extensions、services/versions` | 外部监听器记录内容修订事件。事务回滚无事件，双 Worker 重试仅产生一次业务效果。 |
| CMS-14.04 | 钩子 | P1 | 11.01 14.05 | 01 05 08 09 11 13 | `extensions/hooks、admin/resources/entries` | 外部钩子规范化、复验和拒绝写入，核对事务顺序。失败无残留，提交后失败可恢复。 |
| CMS-14.05 | 扩展接口 | P1 | 00A | 01 05 08 09 11 13 | `providers、extensions` | 独立扩展按公开导入路径接入 CMS，复查注册、启动、覆盖和停用。重复标识拒绝，移除后原配置仍保留。 |

### 公开地址与搜索展示 {#seo}

复核 [Google 规范网址](https://developers.google.com/search/docs/crawling-indexing/consolidate-duplicate-urls)、[站点地图](https://developers.google.com/search/docs/crawling-indexing/sitemaps/build-sitemap)和 [Wagtail 的改址中间件](https://github.com/wagtail/wagtail/blob/main/wagtail/contrib/redirects/middleware.py)。同一内容只有一个公开规范地址。仅存已发布短名和内容编号，不接受任意跳转目标。每次按有效修订重新解析，避免多跳。站点地图走同一地址生成函数，不扫描完整快照。复用框架命名路由、Head、审批事务和已锁定的 quick-xml，无新增外部服务。见[四项独立验收](../audits/cms.md#seo)。语言版本和前后端分离的联验另列。

### 网站主题 {#themes}

对照 [WordPress 切换前检查](https://developer.wordpress.org/reference/functions/switch_theme/)和 [Zola 主题覆盖](https://www.getzola.org/documentation/themes/installing-and-using-themes/)，沿用 Blade 嵌入视图、应用优先覆盖、Admin 动作授权和版本事务。固定主题标识映射到内置样式模板，禁止由请求指定任意模板路径。站点记录使用专用主键 1，无需强制启用 Settings 扩展。切换时先渲染目标样式，失败保留原版本。公开页直接从主库读取，内联样式随页面更新，无外部资产缓存，未引入主题引擎。见[三库与浏览器验收](../audits/cms.md#themes)。多副本混合部署与站点完整恢复继续联验。

### 独立译稿和接口读者 {#languages}

复核 [Wagtail 8.1.1 译组实现](https://github.com/wagtail/wagtail/blob/v8.1.1/wagtail/models/i18n.py)和 [Google 语言版本链接](https://developers.google.com/search/docs/specialty/international/localized-versions)。内容语言允许简中、繁中和英文，原稿编号与译文语言的唯一索引防止重复。原稿语言不得重用，译文不能再充当原稿。保留同一作者、模型和页面类型的约束。各自使用现有修订、权限和预约。公开切换只读取通过审核且在时段内的版本，Head 和导航共用同一组地址。内容语言和界面语言分开。

列表使用现有框架 API 信封、PageMeta、路由限流与 CORS，按公开修订筛选栏目，避免以草稿的归属替换线上内容。仅做摘要投影，与详情共用限流桶。独立消费方只需浏览器原生 fetch，不依赖后台包。见[三库、调度和跨域验收](../audits/cms.md#languages)。区块、表单、广告与跨模块聚合另行联验。

### 单页及扩展区块 {#blocks}

参考 [Wagtail 8.1.1 StreamField](https://docs.wagtail.org/en/stable/topics/streamfield.html)、[StreamBlock 源码](https://github.com/wagtail/wagtail/blob/v8.1.1/wagtail/blocks/stream_block.py)及 [Filament 5 Builder](https://filamentphp.com/docs/5.x/forms/builder)。复用 Admin 的有序 HasMany、行级错误与外层版本事务。按类型校验并以单页为聚合边界，不引入额外编辑框架、任意模板执行或无限递归。来源限定同作者已公开的非单页修订。图库取前两张，用现有受控媒体路由，摘要随公开版本变化。

`Registry::register_block(key, block)` 和 `replace_block(key, block)` 返回 `Result<(), RegistrationError>`，重复注册、覆盖不存在项、非法或保留标识均失败。在保存事务内同步调用 `BlockType::project(&self, input: &str) -> Option<String>`，先校验子项与引用再进入保存后的修订事件流程。拒绝输出导致回滚，扩展本身不执行外部副作用。审核员可查看公开摘要。访客按当前注册表过滤已审核投影，不重新运行外部逻辑。原始输入只供授权编辑和版本恢复。

### 区块排序和草稿预览 {#page-preview}

复核 [Wagtail 8.1.1 页面预览](https://github.com/wagtail/wagtail/blob/v8.1.1/wagtail/admin/views/pages/preview.py)、[Strapi 5 的草稿读取与预览](https://docs.strapi.io/cms/features/preview)。预览与公开查询分离，复用页面呈现和权限体系。采用本仓现成的相对签名地址、应用时钟、Admin 会话与查看权限，查询同时限制作者、单页及当前修订，无第二套令牌、预览存储或前端构建。重排复用 Admin 的主子表控件和乐观锁。见[三库与浏览器](../audits/cms.md#page-preview)。[CMS-05 与广告位的三库联验](../audits/cms.md#preview-placements)已通过，整体交付按发布矩阵验收。

### 广告位与定时展示 {#placements}

对照 [WAI 轮播交互](https://www.w3.org/WAI/ARIA/apg/patterns/carousel/)、[暂停与恢复](https://www.w3.org/WAI/tutorials/carousels/animations/) 和 [Bootstrap 5.3.8 的轮播实现](https://github.com/twbs/bootstrap/blob/v5.3.8/js/src/carousel.js)。本模块只需顺序切换，无拖动或动画需求。用原生按钮和链接，按页面需要加载一份脚本，不引入 UI 框架或轮播运行依赖。授权和发布由 Admin 的主子表、媒体选择器、引用保护及 PNG 派生图负责。由 CMS 表达位置和时段，复用已有 http 解析地址。公开页面按所有者和标识批量取回，投放由版位管理人员独立控制。按请求读取时钟，无额外定时任务或每实例发布记录。见[三库与浏览器](../audits/cms.md#placements)。跨主题、独立域名、翻译页面和整体验收另计。

### 访客表单、收件与客服 {#forms}

复核 [Wagtail 8.1.1 表单模型](https://github.com/wagtail/wagtail/blob/v8.1.1/wagtail/contrib/forms/models.py) 与 [动态字段](https://github.com/wagtail/wagtail/blob/v8.1.1/wagtail/contrib/forms/forms.py)。沿用定义与提交分开存储的边界。复用本模块的字段与内容校验器、Admin 资源、组织查询和同库站内信，框架负责会话、CSRF、限流与事务。表单只开放预先发布的模型字段，收件保存当次定义，不因后续模型调整而变更。重试标识与表单编号共同唯一，报名先取得表单写锁再检查名额。客服分派是单独的授权动作，通知失败只回滚分派，允许原修订重试。收件严格区分列表与详情，不向站内信传递访客答案。没有外发邮件或新增前端运行依赖。见[验收](../audits/cms.md#forms)。

## 横向验收条件 {#quality}

### 生产案例与专项调研 {#research-more}

2026-12-20 对照前文版本、源码、许可与发行时间。以下为设计输入，不是本项目性能结论。

- [剑桥大学医院内容团队案例](https://wagtail.org/blog/cuh-foundation/)提到改造前主站有 22,000 多个页面、图片和文档，存在分散站点和异构技术。采用按来源清点、可重复导入、旧链接核对和分角色维护。这是原站混合资产量，不是改造后的文章行数。[Wagtail 案例目录](https://wagtail.org/showcase/)披露 NHS 每月超过 4,500 万次访问。不能从访问量推算并发、机器配置或本项目吞吐。两例均为公开案例材料，未获取独立压测报告。Bakery 和 LaunchPad 仅作消费者示例。
- **SEO** 对照 Google 的[站点地图](https://developers.google.com/search/docs/crawling-indexing/sitemaps/build-sitemap)、[语言版本](https://developers.google.com/search/docs/specialty/international/localized-versions)和[重定向](https://developers.google.com/search/docs/crawling-indexing/301-redirects)，以及 Wagtail 8.1.1 的[地图生成器](https://github.com/wagtail/wagtail/blob/v8.1.1/wagtail/contrib/sitemaps/sitemap_generator.py)和[中间件](https://github.com/wagtail/wagtail/blob/v8.1.1/wagtail/contrib/redirects/middleware.py)。仅列权威域名下公开规范 URL，按协议限制分片，旧链接重定向不能覆盖业务路由或私有挂载。复用框架路由、URL、流式响应及 XML 转义。
- **多语言** 对照 [Wagtail 语言模型](https://github.com/wagtail/wagtail/blob/v8.1.1/wagtail/models/i18n.py)与[多语言文档](https://docs.wagtail.org/en/stable/advanced_topics/i18n.html)。业务内容使用译组与语言唯一键，不复用界面翻译表保存正文。先过滤发布和访问范围再构造替代链接，每种语言独立缓存。
- **动态表单** 核对 [FormBuilder](https://github.com/wagtail/wagtail/blob/v8.1.1/wagtail/contrib/forms/forms.py)、[提交模型](https://github.com/wagtail/wagtail/blob/v8.1.1/wagtail/contrib/forms/models.py)与[文档](https://docs.wagtail.org/en/stable/reference/contrib/forms/)。复用框架验证、限流、CSRF、存储及队列。表单按不可变定义版本校验，保存提交和通知结果分开，对敏感字段做读取授权。
- **主题** 核对 WordPress 7.0 [模板查找](https://github.com/WordPress/wordpress-develop/blob/7.0/src/wp-includes/template.php#L784)、[子主题文档](https://developer.wordpress.org/themes/advanced-topics/child-themes/)和[GPL 许可](https://github.com/WordPress/wordpress-develop/blob/7.0/src/license.txt)。该仓库 2026-12-19 有维护活动。复用 Blade 名称空间和包覆盖，按宿主覆盖、启用主题、内置默认的顺序解析已注册视图。禁止数据库执行模板和远程上传脚本。借鉴回落机制，不引入 PHP 依赖。
- **页面搭建** 采用前文 StreamField、[结构块](https://github.com/wagtail/wagtail/blob/v8.1.1/wagtail/blocks/struct_block.py)与 Filament Builder 的稳定块身份、类型白名单、字段级报错和可排序操作。复用 Admin 子项编辑与排序，CMS 负责块版本和渲染。避免逐块 SQL。以上 Wagtail 源码均按同一 BSD-3-Clause 发布版核实，文档随版本变化，行为以固定源码为准。当前不引入新的构建链或富文本依赖。

### CMS-PERF 性能与一致性

[三库基线及可复跑命令](../audits/cms.md#performance-baseline)已记录列表、深树、区块、缓存、争用和独立 Worker 恢复。

使用独占构建守卫，同一候选、相同 release 参数和数据库镜像。记录 CPU、可用内存、系统、Rust、驱动、索引、连接池、响应字节以及后台负载。SQLite 验正确性，MySQL 8.4 和 PostgreSQL 18 分别对照同环境前一通过版本。固定随机种子 20261220，10 次预热后每轮 100 次，三轮取各轮 p95 中位数，记录失败率、SQL 条数和执行计划。首个有效实现作为冻结基线 B，后续超过 B 的 1.20 倍须复测调查；20% 是本项目拟定的回归预算，尚无基线或环境变化时不得判定性能通过。结构性约束单验，不能用延迟掩盖 N+1 或授权错误。

| 场景 | 数据、测量和通过阈值 |
|---|---|
| 列表 | 100,000 条内容、3 种语言、1,000 栏目。监听同一账号 10/50 条分页请求，排除固定认证后比较查询。按总数、页、栏目、作者、标签、媒体各一组，目标 ≤6，增页不增查询。记录 EXPLAIN，检查范围索引。 |
| 深树 | 10,000 个节点、单链 128 层，其余分散为同级。迭代读取与移树，拒末端回指根，零死循环、越界或部分写。父链校验批量取父映射，深度从 8 到 128 不得按层发查询。复查当前 Tree 全表锁成本与不同所有者的等待。 |
| 区块 | 同页从 1 到 100 块，重复使用 10 项媒体及 5 篇文章。用内容、媒体、文章三组批取，公开渲染数据查询 ≤3，块数增长不加查询。核对顺序、转义和响应体。 |
| 缓存 | 2 个应用副本、两种语言，预热后连续 100 次更新或撤下。以事务提交为界，第二副本后续直读不得返回撤销内容，缓存丢失后结果一致。异步重建单列延迟，旧版本不能覆盖。 |
| 并发与发布 | 两副本各 16 个并发客户端，100 个相同初始版本争用组。每组恰一成功，其余明确冲突，零 5xx。双调度与两个 Worker 重领同一批 100 条到期任务，中途强杀一个，恢复后每项一个公开版本、一次业务通知，漏发与重复均为 0。 |

### CMS-SAFE 数据保护与恢复

仅在隔离实例创建自定义字段、三语页面、历史稿、附件、模板覆盖和权限样本。备份数据库、私有文件及宿主配置，保存记录计数、关联集合、摘要、修订和公开响应。恢复到空实例，重建缓存并核对权限、内容和摘要，绝不对用户数据做恢复演练。破坏副本文件、缺附件、错误密钥、过期编辑、字段改型和删除在用字段均需验证失败可见、原站可读、恢复可重跑。新主题缺视图需回滚且保留宿主覆盖，历史版本恢复生成新草稿，不覆盖原修订。迁移、恢复后对三库验证孤儿记录、跨语言权限与并行发布。

[三库隔离恢复](../audits/cms.md#site-recovery)通过原生备份、损坏副本拒绝、同一备份重跑、私有文件与配置、跨语言权限、主题失败保护、历史修订及恢复后双副本发布。异地主机及正式发布另验。

### CMS-EXT 二次开发契约

已核对 [Admin 资源](../../../vendor/openrust-admin/src/resources/mod.rs)和[事务写入](../../../vendor/openrust-admin/src/resources/write.rs)。既有导入 `openrust_admin::{Resource, Field, Change, Operation}`、`openrust::database::query::Values`、`openrust::http::HttpError`、`serde_json::Value`。实际顺序如下。

1. `scope(&Value, Operation) -> Result<Builder<'static>, HttpError>` 限定主体与操作，列表、详情、候选、写入分别校验。已授权输入先经 `before_validate(&Value, Operation, &'static Field, &mut Value) -> Result<(), HttpError>`，规范化仍须过规则，预检阶段不产生副作用。
2. 创建路径 `creating(&Value, Values) -> Result<Values, HttpError>` 仅填服务端初值。事务内 `before_save(&Value, Option<i64>, &Value)` 与 `after_write(&Change)` 返回 `impl Future<Output = Result<(), HttpError>> + Send`，任何错误整批回滚。可靠副作用在事务内持久化。
3. 最外层提交后 `after_commit(Change) -> impl Future<Output = ()> + Send`，失败不能逆转已提交内容。使用现有队列按版本幂等处理，不依赖进程内状态。

### 自定义字段和注册表 {#field-types}

本批复查 [Statamic Fieldtype](https://github.com/statamic/cms/blob/5.x/src/Fields/Fieldtype.php) 的输入处理与输出转换、[Wagtail Block](https://github.com/wagtail/wagtail/blob/main/wagtail/blocks/base.py) 的校验边界及 Rust [inventory](https://docs.rs/inventory/latest/inventory/) 的进程级登记机制。沿用框架的应用容器、Admin 主子表、校验、事务与修订。字段在同一进程内也要随应用单独装配，采用 Provider 显式注册，未引入全局收集器、外部运行时或新依赖。仅借鉴接口分工，未移植实现。

- `module_cms::extensions::{Registry, FieldType, RegistrationError}`。CMS 在 register 绑定实例，宿主在 boot 通过 `app.make::<Registry>().await?` 获取。按 Provider 顺序调用 `register_field(&self, key: &str, field: impl FieldType)`，显式覆盖用 `replace_field`，均返回 `Result<(), RegistrationError>`。无效、重复、覆盖不存在的键均失败。字段查询返回独立引用，回调在锁外执行。
- `FieldType: Send + Sync + 'static`，`validate(&self, value: &str) -> bool` 后调用 `public_value(&self, value: &str) -> Option<String>`，默认不公开。在事务内执行，不应产生外部副作用。拒绝时按子表行返回 422 并回滚。公开摘要随版本存储，审核后仅返回仍装配的类型已获批准的文本，避免由当前实现重算未审核值。保留原始值供有权限的作者修订，预设版式读取原值的键不允许自定义类型占用。对应[独立宿主验收](../audits/cms.md#field-types)。

- 参考 [Wagtail 的钩子顺序](https://github.com/wagtail/wagtail/blob/main/wagtail/hooks.py) 与 [Statamic 内容事件](https://statamic.dev/extending/events)，`Registry::register_hook(&self, key: &str, order: i32, hook: impl DraftHook) -> Result<(), RegistrationError>` 仅登记唯一键。按 order 和 key 排序，先在资源授权后逐个处理标题与正文，`normalize(&self, editor_id: i64, field: DraftField, value: &mut String)`，再经原表单规则验证。保存事务内在关联、版式和属性验证后，对完整文本执行 `validate(&self, draft: &Draft<'_>)`。两者均返回 `Result<(), HttpError>`，第一个错误即终止。回调不在注册表写锁内执行。
- 复用 `Db::after_commit`、`openrust::event` 和框架队列。只有成功提交的修订产生 `module_cms::extensions::RevisionSaved`，事件包含 entry_id、revision、editor_id 和 restored_from。按内容编号、修订号幂等处理。监听器报错进入框架错误报告，不能反转已提交事务。异步入队失败或提交后立即退出时仍需按修订记录对账，不能承诺跨库和队列原子交付。语言版本由 CMS-12 管理，事件消费者以内容编号与修订号识别单一语言记录。

[三库外部消费者联验](../audits/cms.md#extension-consumers)通过字段与区块联合装配、各语言独立发布、失败回滚、Worker 重领和重新登记。与其他业务模块组合的消费见 [CMS-00](../audits/cms.md#public-sources)。

区块在宿主 Provider 的 boot 阶段通过 `module_cms::extensions::{Registry, BlockType}` 注册。见[区块契约](#blocks)与[独立消费者验收](../audits/cms.md#blocks)。
