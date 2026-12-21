# 博客业务模块计划

[独立子项与验收条件](#items) · [四模块进度](../todo.md#module-progress)

2026-12-19 已开工。[并发编辑](../audits/admin.md#module-versions)已在三库通过。`modules/blog` 已有 `blog-articles` 本人草稿管理与[修订及恢复](../audits/admin.md#blog-history)，[跨作者送审](../audits/admin.md#blog-submission)、[批量审核和人工重试](../audits/admin.md#review-retry)、[定时发布及撤稿](../audits/admin.md#blog-schedule)、[访客 API](../audits/admin.md#blog-visitor)与[审核通知](../audits/admin.md#blog-notices)已验。按[统一模块结构](admin.md#目录和装配)与[Ghost 和 WordPress 对照](admin-product.md#benchmarks)重构，BLOG-01～05 共 57 项独立功能通过，详见[逐项证据](../audits/blog.md)和[迁入、媒体与恢复边界](../audits/admin.md#blog-archives)。[R4 组合和安装器联验](../audits/admin.md#module-r4)通过。

以多作者博客为目标，作为 [OpenRust Admin](admin.md) 的首个业务验证场景。参考 [WordPress](https://wordpress.org/)、[Ghost](https://ghost.org/) 和 [Typecho](https://typecho.org/) 的编辑与发布体验。见[项目计划](../plan.md)和[待办](../todo.md)。

## 模块交付

- 由 Blog Provider 提供包配置、命名空间视图、迁移、公开 Web/API、B01～05 与待审核 Widget。代码按 `src/admin/resources`、`src/policies`、`src/services` 和 `src/repositories` 分工，测试放 `modules/blog/tests`。业务权限不能由前台账号身份直接获得。
- 第一条验收路径为作者保存草稿 → 送审 → 编辑退回并说明 → 修改重提 → 预约并改期 → 到期发布 → 访客阅读 → 撤稿。核对历史版本、标签、评论、媒体、搜索和缓存。访客只读已发布版本，作者继续编辑不提前改变线上文章。
- 使用通用树、关系、表单钩子和提交后事件，避免在 Admin 识别文章表名或文章状态。编辑授权须有明确范围，不能沿用仅限本人草稿的查询方式。用论坛版块和主题交叉验证树形目录、关联和权限范围。

## 优先交付

| 编号 | 业务范围 | 验收场景 |
| --- | --- | --- |
| BLOG-01 | 作者、编辑和访客，文章、分类、标签、草稿、审核发布及撤稿 | 作者只能修改授权草稿，编辑可发布。访客只能读取已发布内容。撤稿后详情、列表、缓存和搜索均遵循可见性。 |
| BLOG-02 | 图片与附件、版本历史、自动保存、定时发布、回收站 | 附件与文章权限一致。并发编辑提示冲突，版本可恢复，重复执行发布任务不会重复通知。 |
| BLOG-03 | 评论与回复、举报、收藏、点赞、订阅和搜索 | 校验评论审核、重复互动、通知偏好和中文检索。私有内容不通过摘要或搜索泄漏。 |
| BLOG-04 | 永久链接、历史重定向、Canonical、结构化数据、站点地图和订阅源 | 实测服务端 HTML、301、404 和撤稿后的缓存失效。多语言页面再验证 `hreflang`。 |
| BLOG-05 | 内容迁移、备份恢复和运营功能 | 用实际样本核对文章、作者、媒体及历史链接。统计、会员与付费文章按业务需求另排。 |

## 落地建议

前台优先 Blade，后台使用文章、分类和标签资源。先复用[安全 Markdown 渲染](../../../docs/zh-Hans/digging-deeper/strings.md#markdown-and-inflection)，富文本编辑器另评估 Tiptap、粘贴清洗和服务端 HTML 过滤。搜索先验证[数据库与搜索扩展](../../../docs/zh-Hans/digging-deeper/search.md)，再根据中文分词和排序需求选择引擎。

文章状态转换、版本写入及作者数据库消息在事务内完成，批次结果回执在队列记录结果后发送。外部通知、索引与缓存应在提交后处理。用文章关联作者、标签多选、封面上传、审核动作及软删除验证 Admin 的实际开发体验。记录自定义代码量和框架缺口。

与[论坛](forum.md)共用宿主身份、媒体和通知接口，各自拥有业务数据、权限、路由与迁移。博客单开、纯 API、两模块共存与停用论坛后均应可用。

## 可独立核验的操作 {#items}

以 [Blog 账本](../audits/blog.md#items)和[进度总览](../todo.md#module-progress)为准。编号不随排序变化。入口相对 `modules/blog/src/`，未完成项给出预计接入位置。开发前置按子项列出，联验指必须一起运行的消费路径，不引入额外安装依赖。P0 先建设骨架与通用操作，P1 按业务和运维顺序推进。页面号对应[原始字段、筛选与操作规则](admin-product.md#pages)，原任务号保留旧验收入口。业务模块只在实际使用通用能力时验收集成，不要求安装其他业务模块。网页任务与同名 API 分开按界面操作及独立客户端调用验证，通用组件与应用分别验框架契约和业务消费。

每行只验该操作，按对应分组的输入与预期执行。用有权用户提交正常值，刷新并从另一进程核对记录或资源。换成无权用户、失效凭据和越界参数复测，拒绝请求不得泄漏或改变数据。写操作再检查重复请求、过期版本和回滚。异步操作停启独立 Worker，核对任务、业务表和副作用次数。界面检查成功、空态、失败恢复和窄屏。接口保留状态码、响应和独立客户端证据。未测路径必须留在账本。

### BLOG-01 B01 · 文章管理 {#blog-01-01}

核对 标题、摘要、正文、封面、多图、作者、分类、标签、版本、发布时间。筛选或分区为 关键词、作者、分类树、标签、状态、日期、回收站。新建、预览、自动保存、送审、历史恢复、批量移类、软删/恢复/永久删除。作者仅改获准稿件，冲突保留草稿。

| 子项 | 操作 | 优先级 | 状态 | 来源 | 阶段 | 开发前置 | 联验 | 入口 | 执行角色 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| BLOG-01.01 | 草稿版本竞争 | P1 | 功能通过 | BLOG-01 B01 | R4 | ADM-MODULE.01 | B01～05、API.06 | `admin/resources/articles.rs` | 作者 |
| BLOG-01.02 | 跨作者草稿隔离 | P1 | 功能通过 | BLOG-01 B01 | R4 | BLOG-01.01 | B01～05、API.06 | `admin/resources/articles.rs` | 作者 |
| BLOG-01.03 | 预览草稿 | P1 | 功能通过 | BLOG-01 B01 | R4 | BLOG-01.01 | B01～05、API.06 | `admin/resources/articles.rs` | 作者 |
| BLOG-01.04 | 作者归属 | P1 | 功能通过 | BLOG-01 B01 | R4 | BLOG-01.01 | B01～05、API.06 | `admin/resources/articles.rs` | 作者 |
| BLOG-01.05 | 关联分类与标签快照 | P1 | 功能通过 | BLOG-01 B01 | R4 | BLOG-01.01 BLOG-01.13 | B01～05、API.06 | `admin/resources/articles.rs` | 作者 |
| BLOG-01.06 | 批量移类 | P1 | 功能通过 | BLOG-01 B01 | R4 | BLOG-01.01 BLOG-01.13 | B01～05、API.06 | `admin/resources/articles.rs` | 作者 |
| BLOG-01.07 | 送审 | P1 | 功能通过 | BLOG-01 B01 | R4 | BLOG-01.01 | B01～05、API.06 | `admin/resources/articles.rs` | 作者 |

### BLOG-01 B02 · 审核中心 {#blog-01-08}

核对 稿件、送审人、版本差异、原因、历史。筛选或分区为 待审、已拒、已发布、已撤、审核人。拒审必填原因、重提、立即/定时发布、撤稿、批审。旧版本拒绝，成功只通知一次。

| 子项 | 操作 | 优先级 | 状态 | 来源 | 阶段 | 开发前置 | 联验 | 入口 | 执行角色 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| BLOG-01.08 | 审核拒绝与原因 | P1 | 功能通过 | BLOG-01 B02 | R4 | BLOG-01.07 | B01～05、API.06 | `admin/resources/reviews.rs` | 编辑 |
| BLOG-01.09 | 修改重提 | P1 | 功能通过 | BLOG-01 B02 | R4 | BLOG-01.07 | B01～05、API.06 | `admin/resources/reviews.rs` | 编辑 |
| BLOG-01.10 | 即时发布与撤稿 | P1 | 功能通过 | BLOG-01 B02 | R4 | BLOG-01.07 | B01～05、API.06 | `admin/resources/reviews.rs` | 编辑 |
| BLOG-01.11 | 跨作者批审及重试 | P1 | 功能通过 | BLOG-01 B02 | R4 | BLOG-01.07 | B01～05、API.06 | `admin/resources/reviews.rs` | 编辑 |
| BLOG-01.12 | 审核站内信 | P1 | 功能通过 | BLOG-01 B02 | R4 | BLOG-01.07 | B01～05、API.06 | `admin/resources/reviews.rs` | 编辑 |

### BLOG-01 B04 · 分类管理 {#blog-01-13}

核对 分类名、上级、说明、状态、排序、引用数。筛选或分区为 名称、状态、树分支。新增子级、展开、移动、回到顶级。搜索保留祖先，禁止成环、删除非叶或遗留悬空引用。

| 子项 | 操作 | 优先级 | 状态 | 来源 | 阶段 | 开发前置 | 联验 | 入口 | 执行角色 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| BLOG-01.13 | 分类树维护 | P1 | 功能通过 | BLOG-01 B04 | R4 | ADM-MODULE.01 | B01～05、API.06 | `admin/resources/categories.rs` | 编辑 |
| BLOG-01.14 | 多级路径与搜索 | P1 | 功能通过 | BLOG-01 B04 | R4 | ADM-MODULE.01 | B01～05、API.06 | `admin/resources/categories.rs` | 编辑 |
| BLOG-01.15 | 搜索保留祖先 | P1 | 功能通过 | BLOG-01 B04 | R4 | ADM-MODULE.01 | B01～05、API.06 | `admin/resources/categories.rs` | 编辑 |
| BLOG-01.16 | 移动与防环 | P1 | 功能通过 | BLOG-01 B04 | R4 | ADM-MODULE.01 | B01～05、API.06 | `admin/resources/categories.rs` | 编辑 |
| BLOG-01.17 | 非叶与被引用保护 | P1 | 功能通过 | BLOG-01 B04 | R4 | ADM-MODULE.01 | B01～05、API.06 | `admin/resources/categories.rs` | 编辑 |

### BLOG-01 B05 · 标签管理 {#blog-01-18}

核对 标签名、标识、说明、状态、文章数。筛选或分区为 名称、启停。维护、合并、查看引用。合并去重且关联写入失败回滚。

| 子项 | 操作 | 优先级 | 状态 | 来源 | 阶段 | 开发前置 | 联验 | 入口 | 执行角色 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| BLOG-01.18 | 标签维护与引用 | P1 | 功能通过 | BLOG-01 B05 | R4 | ADM-MODULE.01 BLOG-02.04 | B01、B05、API.06 | `admin/resources/tags.rs`、`services/tags.rs`、`repositories/tags.rs` | 编辑 |
| BLOG-01.19 | 合并去重与回滚 | P1 | 功能通过 | BLOG-01 B05 | R4 | BLOG-01.10 BLOG-01.18 | B01、B02、B05、API.06 | `admin/resources/tags.rs`、`services/tags.rs`、`repositories/tags.rs` | 编辑 |

### BLOG-01 前台 {#blog-01-20}

作者只能修改授权草稿，编辑可发布。访客只能读取已发布内容。撤稿后详情、列表、缓存和搜索均遵循可见性。

| 子项 | 操作 | 优先级 | 状态 | 来源 | 阶段 | 开发前置 | 联验 | 入口 | 执行角色 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| BLOG-01.20 | 公开列表和详情 | P1 | 功能通过 | BLOG-01 前台 | R4 | BLOG-01.10 | B01～05、API.06 | `routes/` | 访客 |
| BLOG-01.21 | 独立网页阅读 | P1 | 功能通过 | BLOG-01 前台 | R4 | BLOG-01.10 | B01～05、API.06 | `routes/` | 访客 |
| BLOG-01.22 | 公开版本隔离 | P1 | 功能通过 | BLOG-01 前台 | R4 | BLOG-01.10 | B01～05、API.06 | `routes/` | 访客 |
| BLOG-01.23 | 撤稿清搜索与缓存 | P1 | 功能通过 | BLOG-01 前台 | R4 | BLOG-01.10 BLOG-03.08 | B01～05、API.06 | `http/controllers/articles.rs`、`repositories/publications.rs` | 访客 |

### BLOG-02 B01 · 文章管理 {#blog-02-01}

核对 标题、摘要、正文、封面、多图、作者、分类、标签、版本、发布时间。筛选或分区为 关键词、作者、分类树、标签、状态、日期、回收站。新建、预览、自动保存、送审、历史恢复、批量移类、软删/恢复/永久删除。作者仅改获准稿件，冲突保留草稿。

| 子项 | 操作 | 优先级 | 状态 | 来源 | 阶段 | 开发前置 | 联验 | 入口 | 执行角色 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| BLOG-02.01 | 图片封面及权限 | P1 | 功能通过 | BLOG-02 B01 | R4 | BLOG-01.01 | B01、S09、M05 | `admin/resources/articles.rs` | 作者 |
| BLOG-02.02 | 附件下载保护 | P1 | 功能通过 | BLOG-02 B01 | R4 | BLOG-01.01 | B01、S09、M05 | `admin/resources/articles.rs` | 作者 |
| BLOG-02.03 | 历史窗口读取 | P1 | 功能通过 | BLOG-02 B01 | R4 | BLOG-01.01 | B01、S09、M05 | `admin/resources/articles.rs` | 作者 |
| BLOG-02.04 | 历史分页 | P1 | 功能通过 | BLOG-02 B01 | R4 | BLOG-02.03 | B01、Admin 详情、双副本 | `admin/resources/articles.rs`、`services/revisions.rs`、`repositories/revisions.rs` | 作者 |
| BLOG-02.05 | 恢复旧版本 | P1 | 功能通过 | BLOG-02 B01 | R4 | BLOG-01.01 | B01、S09、M05 | `admin/resources/articles.rs` | 作者 |
| BLOG-02.06 | 自动保存及冲突保稿 | P1 | 功能通过 | BLOG-02 B01 | R4 | BLOG-01.01 | B01、缓存、双副本 | `admin/resources/articles.rs`、Admin `resources/autosave.rs`、`resources/js/autosave.tsx` | 作者 |
| BLOG-02.07 | 软删除与恢复 | P1 | 功能通过 | BLOG-02 B01 | R4 | BLOG-01.01 | B01、S09、M05 | `admin/resources/articles.rs` | 作者 |
| BLOG-02.08 | 永久删除 | P1 | 功能通过 | BLOG-02 B01 | R4 | BLOG-01.01 | B01、S09、M05 | `admin/resources/articles.rs` | 作者 |

### BLOG-02 B02 · 审核中心 {#blog-02-09}

核对 稿件、送审人、版本差异、原因、历史。筛选或分区为 待审、已拒、已发布、已撤、审核人。拒审必填原因、重提、立即/定时发布、撤稿、批审。旧版本拒绝，成功只通知一次。

| 子项 | 操作 | 优先级 | 状态 | 来源 | 阶段 | 开发前置 | 联验 | 入口 | 执行角色 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| BLOG-02.09 | 预约及改期 | P1 | 功能通过 | BLOG-02 B02 | R4 | BLOG-01.10 | B01、S09、M05 | `services/publications.rs` | 编辑 |
| BLOG-02.10 | 取消预约 | P1 | 功能通过 | BLOG-02 B02 | R4 | BLOG-01.10 | B01、S09、M05 | `services/publications.rs` | 编辑 |
| BLOG-02.11 | 双副本到期发布 | P1 | 功能通过 | BLOG-02 B02 | R4 | BLOG-01.10 | B01、S09、M05 | `services/publications.rs` | 编辑 |
| BLOG-02.12 | 通知不重复 | P1 | 功能通过 | BLOG-02 B02 | R4 | BLOG-01.10 | B01、S09、M05 | `services/outcomes.rs`、`services/reviews.rs` | 编辑 |

### BLOG-03 B03 · 评论管理 {#blog-03-01}

核对 评论、文章、用户、父回复、举报、时间。筛选或分区为 文章、用户、状态。回复、通过、驳回、隐藏、恢复。维护回复树和公开计数。

| 子项 | 操作 | 优先级 | 状态 | 来源 | 阶段 | 开发前置 | 联验 | 入口 | 执行角色 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| BLOG-03.01 | 评论和回复树 | P1 | 功能通过 | BLOG-03 B03 | R4 | BLOG-01.10 | B03、会话、双副本、授权 | `http/controllers/comments.rs`、`admin/resources/comments.rs`、`services/comments.rs`、`repositories/comments.rs` | 评论员 |
| BLOG-03.02 | 举报与处置 | P1 | 功能通过 | BLOG-03 B03 | R4 | BLOG-03.04 | B03、会话、双副本、授权 | `http/controllers/comments.rs`、`admin/resources/reports.rs`、`services/reports.rs`、`repositories/reports.rs` | 评论员 |
| BLOG-03.03 | 审核及驳回 | P1 | 功能通过 | BLOG-03 B03 | R4 | BLOG-01.10 | B03、会话、双副本、授权 | `http/controllers/comments.rs`、`admin/resources/comments.rs`、`services/comments.rs`、`repositories/comments.rs` | 评论员 |
| BLOG-03.04 | 隐藏恢复与公开计数 | P1 | 功能通过 | BLOG-03 B03 | R4 | BLOG-01.10 | B03、会话、双副本、授权 | `http/controllers/comments.rs`、`admin/resources/comments.rs`、`services/comments.rs`、`repositories/comments.rs` | 评论员 |

### BLOG-03 前台 {#blog-03-05}

校验评论审核、重复互动、通知偏好和中文检索。私有内容不通过摘要或搜索泄漏。

| 子项 | 操作 | 优先级 | 状态 | 来源 | 阶段 | 开发前置 | 联验 | 入口 | 执行角色 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| BLOG-03.05 | 收藏 | P1 | 功能通过 | BLOG-03 前台 | R4 | BLOG-01.10 | 会话、双副本、检索与撤稿 | `http/controllers/reactions.rs`、`services/reactions.rs`、`repositories/reactions.rs` | 读者 |
| BLOG-03.06 | 点赞 | P1 | 功能通过 | BLOG-03 前台 | R4 | BLOG-01.10 | 会话、双副本、检索与撤稿 | `http/controllers/reactions.rs`、`services/reactions.rs`、`repositories/reactions.rs` | 读者 |
| BLOG-03.07 | 订阅偏好 | P1 | 功能通过 | BLOG-03 前台 | R4 | BLOG-03.01 BLOG-03.05 | P07、双副本、会话 | `http/controllers/inbox.rs`、`services/inbox.rs`、`repositories/inbox.rs` | 读者 |
| BLOG-03.08 | 中文检索与私有隔离 | P1 | 功能通过 | BLOG-03 前台 | R4 | BLOG-01.10 | B03、P07、搜索 | `http/controllers/articles.rs`、`repositories/publications.rs` | 读者 |
| BLOG-03.09 | 互动通知幂等 | P1 | 功能通过 | BLOG-03 前台 | R4 | BLOG-03.07 BLOG-03.03 | P07、双副本、会话 | `http/controllers/inbox.rs`、`services/inbox.rs`、`repositories/inbox.rs` | 读者 |

### BLOG-04 前台 {#blog-04-01}

实测服务端 HTML、301、404 和撤稿后的缓存失效。多语言页面再验证 `hreflang`。

| 子项 | 操作 | 优先级 | 状态 | 来源 | 阶段 | 开发前置 | 联验 | 入口 | 执行角色 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| BLOG-04.01 | 永久链接与404 | P1 | 功能通过 | BLOG-04 前台 | R4 | BLOG-01.10 | 双副本、发布、撤稿、缓存 | `services/links.rs` | 访客 |
| BLOG-04.02 | 旧址301 | P1 | 功能通过 | BLOG-04 前台 | R4 | BLOG-04.01 | 双副本、发布、撤稿、缓存 | `services/links.rs` | 访客 |
| BLOG-04.03 | 规范链接 | P1 | 功能通过 | BLOG-04 前台 | R4 | BLOG-04.01 | 双副本、发布、撤稿、缓存 | `services/links.rs` | 访客 |
| BLOG-04.04 | 结构化数据 | P1 | 功能通过 | BLOG-04 前台 | R4 | BLOG-04.03 | 双副本、发布、撤稿、缓存 | `services/links.rs` | 访客 |
| BLOG-04.05 | 站点地图 | P1 | 功能通过 | BLOG-04 前台 | R4 | BLOG-04.01 | 双副本、发布、撤稿、缓存 | `http/controllers/syndication.rs` | 访客 |
| BLOG-04.06 | 订阅源 | P1 | 功能通过 | BLOG-04 前台 | R4 | BLOG-04.01 | 双副本、发布、撤稿、缓存 | `http/controllers/syndication.rs` | 访客 |
| BLOG-04.07 | 多语替代链接 | P1 | 功能通过 | BLOG-04 前台 | R4 | BLOG-04.03 | 双副本、发布、撤稿、缓存 | `services/links.rs` | 访客 |
| BLOG-04.08 | 撤稿缓存失效 | P1 | 功能通过 | BLOG-04 前台 | R4 | BLOG-04.02 BLOG-04.05 BLOG-04.06 BLOG-04.07 | 双副本、发布、撤稿、缓存 | `services/links.rs` | 访客 |

### BLOG-05 运营 {#blog-05-01}

用实际样本核对文章、作者、媒体及历史链接。统计、会员与付费文章按业务需求另排。

| 子项 | 操作 | 优先级 | 状态 | 来源 | 阶段 | 开发前置 | 联验 | 入口 | 执行角色 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| BLOG-05.01 | 作者文章迁入 | P1 | 功能通过 | BLOG-05 运营 | R4 | BLOG-01.01 | 01～04、S09、权限与三库恢复 | `console/mod.rs`、`services/archive.rs` | 站长 |
| BLOG-05.02 | 媒体引用迁入 | P1 | 功能通过 | BLOG-05 运营 | R4 | BLOG-05.01 | 01～04、S09、权限与三库恢复 | `console/mod.rs`、`services/archive.rs` | 站长 |
| BLOG-05.03 | 历史链接迁入 | P1 | 功能通过 | BLOG-05 运营 | R4 | BLOG-05.01 BLOG-04.02 | 01～04、S09、权限与三库恢复 | `console/mod.rs`、`services/archive.rs` | 站长 |
| BLOG-05.04 | 内容备份 | P1 | 功能通过 | BLOG-05 运营 | R4 | BLOG-05.02 BLOG-05.03 | 01～04、S09、权限与三库恢复 | `console/mod.rs`、`services/archive.rs` | 站长 |
| BLOG-05.05 | 恢复及失败保护 | P1 | 功能通过 | BLOG-05 运营 | R4 | BLOG-05.04 | 01～04、S09、权限与三库恢复 | `console/mod.rs`、`services/archive.rs` | 站长 |
