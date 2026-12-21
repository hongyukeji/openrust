# OpenRust Admin 对话承诺与交付核对表

2026-12-18 以 `d801a5b9f` 为核查起点。属于[专项计划](admin.md)的验收条件，和[原稿](admin-design.md)、[实测记录](../audits/admin.md)一起使用。旧记录中“已记录”“已规划”“首版通过”不能直接转成完成。下文按功能去重，保留来源、取舍、实际差距和要跑的场景。

## 原始决定及变更

来源是本项目 `openrust · api · framework` 对话的消息序号。核对用户原文与助手可见答复，未把自动化重复提示当新需求。

| 序号 | 对交付的约束 |
| --- | --- |
| 2677、2827、2890、3003 | 开箱即用，兼顾 Laravel Admin 和国内交互；调研成熟方案，由开发者体验决定选型，Admin、博客、论坛分开立项。 |
| 2750、2783、2792、2801、2810 | 早期组件清单、命令、视觉参数、个人中心、数据范围、企业功能、仪表盘及业务验证。冲突项以后续定稿为准，不能仅保留最后一张菜单树。 |
| 2828、2854、2864、2873、2882 | 补足设置清单、媒体库、审计字段、菜单属性、扩展集成、开发者组件和案例。2882 的功能树和文章线框、2783 的管理员线框见原稿。 |
| 2993、3086 | 选择官方可选包、React 19、TypeScript、Ant Design 6、Pro Components 3、Vite、类型化资源和有限 JSON；复用宿主 users，角色关系四张起始表。早期独立管理员表、其他渲染技术与多套控制器方案不并行实现。 |
| 3096、3237、3247 | 明确要求前后端分离无需重写接口，认可 API First。完整、纯 API、混合客户端共用查询、验证、授权、动作和审计。公开网站只显式复用字段白名单和公开查询范围。 |
| 3272、3284、3337、3347 | 最终四里程碑、原型 11 项和 13 个验收场景，要求完整存档并持续开发。00～05 是第一里程碑后的首个可用范围，不是整个交付终点。 |
| 27096、27584、28235、30225 | 持续提供可验收站，保留操作数据；支持邮箱、用户名、手机号。两次拒收，不能用技术原型和截图替代逐页业务验收。 |
| 32173、32301、32721、33004 | 账号四项收至头像，语言默认跟随系统，重新按完整对话核查。个人中心不再单列于侧栏。早期加宽要求已被下项修订。 |
| 后续用户复验，见 `de5e7b9ea`、`bcf9cb0a2` | 18px 间距过大。优先复用 Ant Design Pro 官方示例和代码。现为 Menu 主题令牌 16px 图标/8px 间距、ProTable、ModalForm；整体导航仍由 `app.tsx` 的 Layout/Menu 组合，不能当作已换用 ProLayout。 |

### 现场复核与最新修订

2026-12-19 续查同一 OpenCode 会话。下文旧状态按当时版本追溯，最新基线见[本轮方案](admin.md#本轮交付目标)。较晚的明确选择优先，不恢复演示凭据、已撤掉的菜单或开发自动化。

| 用户消息序号 | 复核后的要求与验收入口 |
|---|---|
| 35082、35112、36595、38049、39083、39345、40133 | 优先官方后台样例，切页不闪旧页，遮挡、截字和重复菜单逐项复验。个人操作集中到头像与铃铛 |
| 41129、41546、42393、42750、42929、51494 | 待办可编辑正文。用户管理覆盖普通用户，最新要求去掉表格左上标题。组织、部门、岗位联动，分类支持多级 |
| 43828、44056、44118、44350～45492、49196、50874 | 按七部分产品规格交付完整后台，安装即获框架开发能力。队列、调度等复用已有模块。博客和论坛是独立业务示例 |
| 46446、46457 → 78578、106442 | 后续明确统一至 `vendor/openrust-admin`，取消 `modules/admin` 双入口，业务模块保留 `modules/blog` 和 `modules/forum` |
| 52056、52475、53059、69244、70090、70644 | 完整导航用于检验功能，取消额外“全部菜单”。复验展开后的标题、切页、头像菜单图文对齐与紧凑间距 |
| 70962、71148、71352、72337 | 安装时有真实默认组织，授权不能随名称变化。开发样例可重建 |
| 73786、73981、74300、74343、101512 | 用户名、手机、邮箱可独选或组合，邮箱非必选。短信、邮件验证码独立控制，新密码默认至少六位。复验宿主接管和无可用凭据的保护 |
| 101512、101786、101884、102954 | 去掉表单左下刷新、通用权限中的冗余品牌、侧栏底部重复名称和欢迎栏业务新增按钮，保留工作台刷新 |
| 本轮 | 三包采用统一模块结构，提供二次开发接口和钩子。允许重整未发布方案和数据基线，用户已于 2026-12-19 确认开工，按批验收 |

## 容易被合并遗漏的要求

下表与[主计划](admin.md#当前交付清单)同属验收范围。原文中的 API 拼写、菜单归组和候选库是设计参考；要验证相应能力，定稿已有替代入口时不重复造一套。每项须能从代码或验收记录反查，历史消息序号不是完成凭证。

| 对话及章节 | 归属 | 恢复的细项与验证方式 |
| --- | --- | --- |
| 2750 §8、2810 §8、2854 §5 | 02.01、10.03 | 普通用户列表、资料、分组、状态、登录记录与在线会话。`roles/members` 是授权目录，不能直接代替业务用户管理。用两种身份验证分组和后台准入互不越权。 |
| 2783 §7、2801 §8、2854 §4、2864 §4 | 01.03、03.01 | 关闭右侧标签、最近访问与收藏分别检查；验证加载进度、平板、滚动位置、列顺序与宽度、快速创建和局部刷新。[双击行、触屏与键盘详情](../audits/admin.md#record-grid)已在博客和论坛复验，实机仍随 R7。管理员原稿的批量、导出和分页不能用文章表格演示代替。 |
| 2750 §11、2783 §8、2864 §7 | 03.01、07.01 | 列逐类检验 ID、文本与省略、数字、布尔、徽标、标签、开关、日期/时间/日期时间、图片/头像/文件、金额/百分比/进度、关联/枚举/字典、链接/复制/编辑、自定义与展开。Widget 补列表、进度、快捷链接、自定义、折线/柱状/饼图。单一内置页可显示不等于资源开发者可声明。 |
| 2792 §8～9、2801 §9、2873 §8 | 03.02、04.02 | 补穿梭框 Transfer、评分 Rate、TimeRange、DateTimeRange、MultipleFile、只读 Display、图片裁剪、表格选择器、主从子表和多态关系；分别验证读回、校验、拒绝非法值与授权。地区数据、编辑器和图标库核对维护状态及许可。 |
| 2810 §5～6、2828 §6、2864 §6～7 | 03.03、04.03、05.01 | 字段注释与长度、默认搜索、类型安全、表单初始值、保存后跳转、独立工具表单、动作参数、事务、队列执行与完成通知。用批量移动分类测部分越权，重试不得重复执行。 |
| 2750 §13、2873 §13、3237 §7 | 01.01、05.02 | `admin:install` 的初始化职责归 `install:admin`；`admin:password` 与 `admin:reset-password` 是同一恢复需求，须有实际命令和失败回归。`admin:permissions` 对照注册表同步和旧授权清理。`admin:openapi` 当前输出到标准输出，不假定自动创建 `openapi/admin.json`。 |
| 2783 §6、2828 §8、2854 §5、2864 §5 | 06.01、06.03、07.02、09.03 | 补异常记录、通知设置、消息模板与发送记录、应用覆盖译文编辑、功能开关和第三方服务配置。可选集成分别核对 Scout 搜索、内容审核、Socialite 登录、Passport 客户端、Sanctum 令牌、Pay 支付、Billing 订阅、Reverb 消息、Webhook 收发。 |
| 2792 §5、2801 §13、2854 §5、3237 §5～8 | API.01～05、10.01 | 状态码逐项验证 200/201/204、401/403/404、409 冲突、422 字段错误、429 限流、500 异常脱敏；分页沿用实际 `page/per_page/total/total_pages`。配置与路由缓存前后、独立制品和 Docker 分别验证。界面生成工具仅展示受控预览与可复现命令。 |

## 验收规则

**全框架覆盖（用户追加要求）**：贯穿 ADMIN-00～10，按[核心模块与官方包矩阵](admin-product.md#framework-coverage)逐项追踪。框架新增能力同步评估 Admin；默认通用功能、扩展管理操作、只读诊断和底层复用各自提供证据。原 09.03 的选装指启用条件，不代表可以省略管理集成。

2026-12-18 评审稿映射：00、01 → [安装与布局](admin-product.md#scope)及 L/W；02、08 → U 和 S07～08；03、04 → [通用资源](admin-product.md#framework)及 B；05、API.01～06 → T01、T04～05 和[接口契约](admin-product.md#api)；06、07 → P、W、S、J；09 → M、T；10 → [R7 终验](admin-product.md#acceptance)。页面编号见[逐页规格](admin-product.md#pages)。这是需求追踪关系，不更新下列实现状态。

每个编号单独核验。**已有**指有实现及历史证据，仍须进入最终版本复验；**部分**指明确存在缺口；**缺**指未找到可交付路径；**待验**指现有证据不足。测试站资源属于宿主，不能计作扩展安装即得的模块。未启用、无权限、未实现必须区分。每次交付在验收记录写入编号、版本、命令、用户可操作路径、失败行为、未验范围。只有实际消费者和目标组合通过才可销项。

### 第一里程碑：原型与共用协议

| 编号 | 核查结果与验收条件 |
| --- | --- |
| 00.01～11 | 已有原型证据。逐项沿用[原型任务](admin.md#admin-00-原型任务与验收清单)：复用核查、骨架、双编译、字段、CRUD、隔离、前端、文章页面、独立客户端、嵌入、版本锁定。复跑未启用依赖、真实 HTTP、纯 API 无页面资产、登录退出、增查改删、搜索筛选排序分页、字段错误、作者隔离、编辑发布、撤权、两端互读、免 Node、独立制品。 |
| API.01 | 已有 `resource.rs` 显式登记、`grid/form/detail`、白名单、CRUD、`search/filter/sort/page/per_page`、`ApiResult` 和独立 Schema。[字段白名单、排序分页及错误](../audits/admin.md#fields-and-customization)与[博客与论坛跨进程双客户端往返](../audits/admin.md#two-clients)已验。[第三方扩展客户端历史验证](../audits/admin.md#shop-clients)已验。 |
| API.02 | 部分。`session.rs`、`lib.rs` 用 Web Session、CSRF、Gate。同源客户端与[跨子域第一方会话、可信来源和 CORS](../audits/admin.md#admin-spa)已验。[资源个人令牌、权限交集、过期及撤销](../audits/admin.md#resource-token)已验。队列批次仍限会话入口。已验[博客不同主体及撤权](../audits/admin.md#blog-token)，触屏浏览器使用 Chromium 模拟，实体手机留待 R7。 |
| API.03 | [独立客户端组织任职、站点设置、审计及健康检查](../audits/admin.md#settings-contract)通过。3237 的示例与实际路径对照：`users` 目前仅 `roles/members` 目录，`permissions` 提供当前授权目录和失效授权预览，`departments/positions` 位于 `organization` 下，`files` 为 `media`，登录和操作日志共用 `audit`，设置、消息、角色、菜单和 `dashboard/dictionaries` 已有。独立客户端须能完成所有通用操作。[独立客户端菜单快照和页面目录](../audits/admin.md#typed-navigation)、[角色授权客户端](../audits/admin.md#typed-roles)、[分组成员转移](../audits/admin.md#group-client)和[组织及动态字典](../audits/admin.md#typed-dictionaries)已验，[博客和论坛详情及编辑链接、撤权和筛选恢复](../audits/admin.md#resource-links)已验。继续核对其余内置页面的派生入口及独立客户端。 |
| API.04 | 部分。单行动作为 `/{id}/actions/{action}`，批量为 `/bulk/{action}`，导入导出为 `/import`、`/export`，不照抄示例别名。[批量拒审](../audits/admin.md#typed-errors)、[批量删除及范围隔离](../audits/admin.md#bulk-delete)、[启停](../audits/admin.md#member-client)与[带参数批量动作回滚](../audits/admin.md#batch-edit-rollback)已验。[博客批量审核、失败后人工重试、回执修正与重复通知保护](../audits/admin.md#review-retry)已验。其余资源的特殊动作、异步文件任务按各自合同联验。 |
| API.05 | [独立编辑页、登录轮换与撤权联验](../audits/admin.md#independent-editor)通过。[两种认证模式的跨版本比对](../audits/admin.md#contract-diff)通过。[令牌和会话导出及设置组权限](../audits/admin.md#settings-contract)通过。[会话客户端失败项与批次读写](../audits/admin.md#typed-jobs)已验。`openapi.rs` 导出登记资源，[独立客户端登录、授权、退出和宿主接管](../audits/admin.md#typed-session)已验。[生成客户端上传下载与清理](../audits/admin.md#typed-media)已验。[字段错误、冲突与批量退回](../audits/admin.md#typed-errors)已验。[收件箱、个人记录与审计](../audits/admin.md#typed-inbox)已验。[生成客户端后台发布、回执与撤稿](../audits/admin.md#review-retry)已验。后续仍需逐项复核其他内置模块、其余批量动作和文档调试入口。扩展专用契约随接入项核对，跨平台和完整发布矩阵由 R7 验收。Swagger UI、Scalar、Apifox、Orval 等为候选工具，不要求全部捆绑。 |
| API.06 | [独立启用、字段及可见性已验](../audits/admin.md#blog-visitor)。按 [博客](blog.md) 独立启用 `/api/v1/articles` 列表、详情，复用服务及投影。未发布、撤回、未授权字段、缓存与总数隔离；公开路由默认无管理写操作。[访客接口版本、开关组合及限流](../audits/admin.md#public-throttle)通过。 |

### 第二里程碑：安装、账号、界面与开发者能力

| 编号 | 核查结果与验收条件 |
| --- | --- |
| 01.01 | 已有 `install:admin`、`--api-only`、`admin:user`、迁移、包发现及资产。复验子路径、冲突预检和无通用密码。[停用、依赖拒绝与重装保留修改](../audits/admin.md#admin-reinstall)已验。[四个发布标签、应用覆盖及纯 API 边界](../audits/admin.md#admin-publish)已验。 |
| 01.02 | 部分。[图形验证和语音](../audits/admin.md#image-code)已验。[登录环境提醒](../audits/admin.md#login-change)已验。[宿主登录与找回入口](../audits/admin.md#host-recovery)已验。[登录与撤权恢复](../audits/admin.md#signin-recovery)已验。多标识登录、失败限流、宿主 Fortify 挑战、退出和普通用户 403 有证据。[宿主双因素管理及确认](../audits/admin.md#factor-management)已验，继续核对全局安全设置与宿主策略。 |
| 01.03 | 部分。[读取故障、验证码与设备](../audits/admin.md#read-recovery)已验。原稿的 220/64、56、40、16～24、6～8、蓝色、三种布局、菜单搜索、面包屑、主题、RTL 已有。新增标签栏与面包屑开关、全屏、收藏、最近访问、关闭右侧、局部刷新、会话页面内切换恢复查询位置。[工作区导航和加载进度](../audits/admin.md#workspace-progress)已验。[整页刷新后恢复其他资源标签](../audits/admin.md#tab-restoration)已验。[共享浏览器双账号的外观隔离与重置](../audits/admin.md#account-appearance)已验。[桌面与窄屏暗色全页](../audits/admin.md#dark-pages)已验。继续复核可选水印、品牌 Logo、版权及真机审批。 |
| 02.01 | 部分。[成员详情与标识编辑](../audits/admin.md#member-detail)已验。[重置、批量启禁和授权导出](../audits/admin.md#login-change)已验。`MemberDirectory` 已支持标准宿主邮箱建号及初始角色、姓名、授权可见标识、分组、授撤角色、禁用恢复、创建日期及组合筛选、分页、精确账号查询、跨页启禁与独立授权的勾选导出。`admin.member_fields` 可选维护用户名和手机号。重置密码、私有头像、部门岗位、最近登录时间/IP、数据库会话设备和强退见[验收记录](../audits/admin.md)。[多标识建号](../audits/admin.md#member-identifiers)已验，[普通前台账号在授权前后的标识可见性和撤权](../audits/admin.md#member-client)已验，继续核对委派管理员边界。 |
| 02.02 | 部分。[成员授权、末位管理员和撤权](../audits/admin.md#role-ownership)已验。角色管理、权限矩阵、成员授权、旧页面撤权已有。对后台、菜单、按钮、资源、记录 Policy、字段与数据范围分别测直接 API；敏感字段脱敏及查看授权，最后管理员保护。 |
| 02.03 | 部分。[多级菜单](../audits/admin.md#personal-navigation)已验，支持资源自动发现、改名、排序、路径校验和分支保护。图标、语言标签、显隐、停用和额外显示权限已验。[命名路由、外链、拖动与重装](../audits/admin.md#menu-links)已验。[派生页独立编排、六级分组和撤权](../audits/admin.md#menu-pages)已验。隐藏不能代替鉴权。 |
| 03.01 | 部分。已有文本、整数、布尔、枚举、Markdown、[邮箱、网址、链接和复制](../audits/admin.md#field-formats)。[日期和时间投影](../audits/admin.md#temporal-controls)已验。[精确小数、固定币种和百分比](../audits/admin.md#decimal-controls)已验。[百分比进度条](../audits/admin.md#typed-editors)已验。[行内开关](../audits/admin.md#inline-switch)已验。[按权限批量读取的单图列](../audits/admin.md#grid-thumbnail)已验。[列表与详情自定义格式、字段撤权](../audits/admin.md#resource-display)已验。[同级拖动排序和并发冲突](../audits/admin.md#record-history)已验。[行展开与关联预览](../audits/admin.md#row-preview)、[行内编辑](../audits/admin.md#inline-edit)、[拖宽、键盘调整、重置和列宽记忆](../audits/admin.md#column-widths)已验。 |
| 03.02 | 部分。[同日时段、末级地区、手机号与证件字段授权](../audits/admin.md#action-lifecycle)已验。[只写业务密码](../audits/admin.md#resource-password)已验。[创建时固定的隐藏字段](../audits/admin.md#hidden-field)已验。[受限富文本](../audits/admin.md#rich-text)已验，验证码按需启用。[单图、多图、头像和文件](../audits/admin.md#resource-media)与[树选、级联、图标与穿梭框](../audits/admin.md#option-hierarchy)已验。[编辑只读摘要](../audits/admin.md#edit-summary)已验。[标签、固定多选与有序键值](../audits/admin.md#collection-fields)、[动态文本数组](../audits/admin.md#repeater)已验。[成对日期与 UTC 时间点](../audits/admin.md#linked-periods)已验。[颜色与品牌设置](../audits/admin.md#color-input)已验。[整数滑块、星级评分、代码和 JSON](../audits/admin.md#typed-editors)已验。[Decimal、Money 和 Percent](../audits/admin.md#decimal-controls)已验。[Radio、Checkbox 及默认控件](../audits/admin.md#choice-controls)已验。[按单个条件显示、隐藏值约束和局部更新](../audits/admin.md#conditional-display)已验。[一条规则多个匹配值](../audits/admin.md#conditional-values)已验。[多个来源任一命中及局部验证](../audits/admin.md#child-detail)已验，[Chromium 中文候选输入保护](../audits/admin.md#ime-edit)已验，[布尔和整数联动](../audits/admin.md#typed-conditions)已验。[日期、时刻和 UTC 主子表输入与三个浏览器时区](../audits/admin.md#temporal-controls)已验。[独立工具表单、用户时区换算及夏令时](../audits/admin.md#tool-notices)已验。[预约与改期](../audits/admin.md#blog-schedule)已验，系统输入法仍需实机核对。 |
| 03.03 | 部分。[分区、响应式分栏、折叠和全屏编辑](../audits/admin.md#resource-layout)、[抽屉连续增改及详情深链](../audits/admin.md#editor-navigation)已验。[Tabs、Steps、Divider、抽屉取消和浏览器后退](../audits/admin.md#form-flow)已验，独立页离开提示依赖浏览器。[子项详情关联表格与窄屏逐行展示](../audits/admin.md#child-detail)已验。[JSON 缩进和代码只读展示](../audits/admin.md#typed-editors)已验。[详情时间线与文章历史](../audits/admin.md#column-groups)、[详情分区与授权投影](../audits/admin.md#detail-sections)已验。[图片预览与附件下载](../audits/admin.md#resource-media)已验。[操作历史及撤权](../audits/admin.md#record-history)已验。 |
| 04.01 | 部分。[抽屉快速创建与局部刷新](../audits/admin.md#quick-create)已验。单字段搜索、枚举等值、网址恢复已有。[跨页勾选与重置](../audits/admin.md#resource-layout)、[删除恢复与永久删除授权](../audits/admin.md#resource-trash)已验。[浏览器保存筛选及末页回退](../audits/admin.md#action-states)已验。[多列关键词](../audits/admin.md#column-search)已验，[整数区间](../audits/admin.md#integer-ranges)已验，[日期区间](../audits/admin.md#temporal-controls)已验，[逐列关键词交集](../audits/admin.md#individual-search)已验，[逐列并集与交集、组合条件恢复](../audits/admin.md#column-groups)已验。 |
| 04.02 | 部分。[双模块多态子项、嵌套编辑与独立客户端](../audits/admin.md#typed-morph)已验。[BelongsTo、BelongsToMany 授权选择及事务写入](../audits/admin.md#relation-selects)、[HasMany 嵌套编辑、关联类型隔离及逐行联动](../audits/admin.md#child-rows)已验。[子表类型精确匹配、列表和导出搜索范围](../audits/admin.md#column-search)已验，[多级分类浏览和跨层检索](../audits/admin.md#tree-lookup)已验。[整单并发和跨进程消费者](../audits/admin.md#two-clients)已验。[子项拖动与键盘排序](../audits/admin.md#child-drag)、[超限与唯一位置换位](../audits/admin.md#child-limits)已验。[写历史失败的整单回滚及拒绝未声明嵌套项](../audits/admin.md#choice-controls)已验，[第三方模块复用博客标签和反向引用冲突](../audits/admin.md#cross-module-select)已验。[表格选择、重试和跨页勾选](../audits/admin.md#relation-picker)已验，[只读作者展示及权限回归](../audits/admin.md#resource-author)已验。[按可见分类和标签筛选](../audits/admin.md#relation-filters)已验。[本人媒体绑定、软删保留和删除释放](../audits/admin.md#resource-media)已验。[第三方非标准列与关联筛选](../audits/admin.md#shop-generator)已验。[远程联动、单侧 PATCH 和切换清空](../audits/admin.md#dependent-options)已验。[跨作者审核](../audits/admin.md#blog-submission)及[组织范围变更](../audits/admin.md#member-transfer)已验。 |
| 04.03 | 部分。[单条动作跨页授权](../audits/admin.md#action-destination)已验。[博客后台批量取消、失败隔离和重试](../audits/admin.md#typed-jobs)已验。[动作状态、详情与批量](../audits/admin.md#action-states)已验，包含重复发布和非法批次回滚。[编辑表单动作、图标及确认文案](../audits/admin.md#action-display)已验。[编辑动作的初值、取消重开和联动必填](../audits/admin.md#typed-editors)已验。[工具栏批量说明、参数及第二条失败回滚](../audits/admin.md#batch-edit-rollback)已验。[动作参数放弃保护](../audits/admin.md#edit-summary)已验。[事务内动作钩子与提交后通知](../audits/admin.md#action-lifecycle)已验。[框架队列与批次回执](../audits/admin.md#action-batches)已验。[批次结果通知和本人全部已读](../audits/admin.md#tool-notices)已验。[预检失败清单和下载时撤权](../audits/admin.md#sheet-report)已验。[后台导入进程中断](../audits/admin.md#sheet-reserve)已验数据库队列，异步导出和结果授权在 S15 继续。 |
| 05.01 | 部分。`make:admin-resource Article --generate` 已验[模型生成、字段排除、预览与定制保护](../audits/admin.md#generator-preview)。[三库宿主定制保护](../audits/admin.md#fields-and-customization)与[单列自增主键及拒绝写入](../audits/admin.md#generator-keys)已验。[生成搜索列与排除保护](../audits/admin.md#generated-search)已验。[普通与复合外键默认只读](../audits/admin.md#foreign-columns)已验。关联显式声明。[自定义软删、全局作用域及非默认连接的拒绝路径](../audits/admin.md#generator-boundaries)已验。[复制命令、下载和生产隔离](../audits/admin.md#generator-delivery)已验。早期 `make:admin-controller` 由资源方案替代。 |
| 05.02 | 部分。[页面、区块与动作生成](../audits/admin.md#component-generators)已验。[内置管理员密码恢复](../audits/admin.md#admin-recovery)已验。[停用管理后台及纯 API](../audits/admin.md#admin-reinstall)已验。[本地可视化生成预览与下载](../audits/admin.md#shop-generator)已验。建号以定稿 `admin:user` 为准。 |

### 第三里程碑：通用管理和可选集成

| 编号 | 核查结果与验收条件 |
| --- | --- |
| 06.01 | 部分。`SettingsPage` 支持宿主分组、授权、并发冲突，[网站设置和后台品牌](../audits/admin.md#workbench-r5)已联验。[登录、维护与参数页](../audits/admin.md#security-r5)已验。[上传选盘及消息渠道联验](../audits/admin.md#channels-r5)通过，外部厂商凭据及真实网络另验。 |
| 06.02 | 部分。`media.rs` 已有私有上传、预览、下载、文件夹、搜索、多选、拖放批量、裁剪缩略图、引用状态、共用选择器、临时链接和批删。[本地和 S3 兼容磁盘](../../../docs/zh-Hans/packages/admin.md#media-disks)可切换，历史附件及清理任务沿用原盘。继续验证独立业务封面引用、大图并发和外部服务商。 |
| 06.03 | 已验范围见各专项。[直接与宿主登录、会话关联、请求标识、目标与脱敏变更对比、筛选、导出授权和保留策略](../audits/admin.md#session-audit)已验。[事件关联与处置](../audits/admin.md#risk-review)已验。[Telescope 异常分组、堆栈授权与处理](../audits/admin.md#exception-groups)已验。 |
| 06.04 | 部分。[本人资料、宿主验证与改密](../audits/admin.md#profile-verification)已验。[读取故障、验证码与设备](../audits/admin.md#read-recovery)已验。本人入口优先收至右上角：头像菜单含资料、密码、宿主登记的个人待办、[按登录人限定的最近操作](../audits/admin.md#personal-navigation)、偏好和退出；铃铛打开本人收件箱。内置改密页支持验证本人密码后退出其他设备，三库双进程验证当前会话保留及旧会话拒绝。已验私有头像、数据库设备列表及逐台撤销，另见[双因素设置、停用与恢复码](../audits/admin.md#factor-management)。管理员对他人强退另见 02.01。 |
| 07.01 | 部分。`overview.tsx` 已有真实计数、按资源与字段切换的环形/条形图、快捷菜单、最近操作和未读。已验按权限筛选下钻、清除旧筛选、独立重试、未读标记。[版本、最近登录、独立重试、任职和日期筛选、趋势与排行、空态和新站引导](../audits/admin.md#workbench-r5)已验。[工作台公告](../audits/admin.md#targeted-announcements)已验。补可登记 Widget、扩展、队列摘要和表格联验。 |
| 07.02 | 部分。[团队派发和个人隔离](../audits/admin.md#team-assignments)已验。[本人来源与偏好](../audits/admin.md#table-preferences)已验。[个人待办和账号隔离](../audits/admin.md#personal-tasks)已验。个人待办默认迁移 `admin_todos`，兼容显式登记 `PersonalTodos` 使用宿主表。支持标题、多行 Markdown 内容、预览、详情、优先级、状态、本人读写范围、工作台快捷添加、完成与重开。[按账号过滤消息、模块跳转和断线补读](../audits/admin.md#notification-filter)已验。[部门与全站公告、名单及有效期、撤回](../audits/admin.md#targeted-announcements)已验。[消息模板、版本和本人试发](../audits/admin.md#message-templates)已验。[触达预览、确认、计划取消、明细与重试](../audits/admin.md#message-delivery)已验。工作台按需查询和轮询。发布通知、实时推送及消息默认安装接入另验。 |
| 07.03 | 部分。[同步 XLSX、UTF-8 CSV、模板与逐行预检](../audits/admin.md#resource-csv)有记录上限。[博客后台导入、个人回执和重试](../audits/admin.md#sheet-worker)及[失败清单](../audits/admin.md#sheet-report)已验。[导入进程中断恢复](../audits/admin.md#sheet-reserve)已验。[后台导出、下载授权与本人跨资源任务筛选](../audits/admin.md#queued-exports)已验。 |
| 08.01 | 部分。[组织任职与撤权保护](../audits/admin.md#role-ownership)已验。已有组织 → 部门 → 岗位分层目录、兼任、同部门查询。同名部门按组织区分。[下级、指定部门、调岗与另一进程旧链接](../audits/admin.md#member-transfer)已验，[展开、联动和五项范围验收](../audits/admin.md#assignment-linkage)通过，继续核对组合角色下的关联与批量。 |
| 08.02 | [动态字典类型、条目和独立客户端](../audits/admin.md#typed-dictionaries)已验。保留 `Field::options` 的业务值约束，支持颜色、排序、分别启停、多语和筛选表单复用，逐请求查询。 |
| 09.01 | 部分。[资源插槽及宿主替换](../audits/admin.md#resource-hooks)已验。`Page`、结构化块与同源 Web Component 已有。[同源输入框和页面组件注册](../audits/admin.md#host-controls)已验。[应用翻译、主题与品牌覆盖](../audits/admin.md#quick-create)已验。补构建定制和升级保留；不执行数据库任意脚本。 |
| 09.02 | 部分。`inspection.rs` 有系统信息、配置/路由缓存、路由和扩展清单。[成员会话及批量强退](../audits/admin.md#member-revocation)已验。[队列心跳与失败操作审计](../audits/admin.md#worker-polls)已验。[批次翻页与关联导入](../audits/admin.md#batch-progress)已验。[队列目标与失败任务查询](../audits/admin.md#queue-destinations)已验。[调度历史与互斥触发](../audits/admin.md#schedule-locks)已验。[任务筛选、缓存范围与系统诊断](../audits/admin.md#cache-scopes)已验。[服务健康与授权监控](../audits/admin.md#service-health)已验。[结构浏览与生成器联动](../audits/admin.md#schema-generator)已验。[路由、文档与调试](../audits/admin.md#developer-tools)已验。Horizon/Pulse/Telescope 仅在启用且授权后显示，不能以外链代替基础功能。 |
| 09.03 | [扩展清单与运行时开关](../audits/admin.md#extension-switches)已验。按需接入。2864 列出的 Scout、内容审核、Socialite、Passport、Sanctum、Pay、Billing、Reverb、Webhook 等需在对应扩展启用时核对入口、权限、依赖和停用；不是默认打包全部服务。多面板、多租户、通用工作流、拖拽页面设计为 2750 明列 P2，保留独立后续范围，不替代当前审核场景。 |

### 第四里程碑：发布门槛

| 编号 | 核查结果与验收条件 |
| --- | --- |
| 10.01 | 待验最终版本。SQLite、MySQL、PostgreSQL，Windows、Linux、macOS；完整/纯 API、默认依赖、安装/停用/重装/升级/回滚、独立制品与子路径；记录编译时间、制品、静态体积、查询次数和运行性能。历史矩阵不自动覆盖新提交。 |
| 10.02 | 待验最终版本。真实 HTTP 与多进程会话、越权、CSRF、旧页撤权、失效凭据、错误和并发；浏览器桌面/移动、键盘/触屏、18 语言、RTL、三语指南、空态重试及原稿逐页比对。 |
| 10.03 | 部分。2854、2882、3272 要求实际文章、树形分类、防循环、标签、评论、用户、论坛版块、主题与审核。覆盖封面、多图、富文本、Markdown、一对多、多对多、草稿、拒审、发布、撤回、软删恢复、审计、跨版批量和通知。验收站与夹具已有部分覆盖；[博客](blog.md)、[论坛](forum.md)仍按独立应用计划实施，不能用样例声明生产验收完成。 |
