# 论坛业务模块计划

[独立子项与验收条件](#items) · [四模块进度](../todo.md#module-progress)

2026-12-19 已开工。[并发编辑](../audits/admin.md#module-versions)已在三库通过。`modules/forum` 已验[版块授权、跨版移动和锁帖](../audits/admin.md#forum-moderation)，已验[并发回复、引用及隐藏](../audits/admin.md#forum-replies)、[分区阅读与版块锁定](../audits/admin.md#forum-directory)及[举报处置](../audits/admin.md#forum-reports)。[版内搜索、置顶与精华](../audits/admin.md#forum-highlights)通过，[合并与楼层统计](../audits/admin.md#forum-merge)通过，[回复编辑与历史](../audits/admin.md#forum-edits)通过，[附件](../audits/admin.md#forum-files)通过，[主题与楼层审核](../audits/admin.md#forum-review)通过。[发帖保护](../audits/admin.md#forum-posting)通过。[异步版主决定](../audits/admin.md#forum-review-queue)通过，[机审建议与人工决定冲突](../audits/admin.md#forum-screening)通过，[版块处分与申诉](../audits/admin.md#forum-appeals)通过，[B06 按版主筛选](../audits/admin.md#forum-board-filter)通过，[关注和通知](../audits/admin.md#forum-inbox)通过，[私信与实时消息](../audits/admin.md#forum-direct)通过，[运行与恢复](../audits/admin.md#forum-recovery)通过，[R4 单开、共存和重装](../audits/admin.md#module-r4)通过。按[统一模块结构](admin.md#目录和装配)与[Discourse 和 Flarum 对照](admin-product.md#benchmarks)重构，FORUM-01～05 独立功能 49/49 通过，详见[逐项证据](../audits/forum.md)。

## 模块交付

- 由 Forum Provider 注册本模块视图、配置、路由、迁移、B06～10 及待处置 Widget。`src/admin/resources` 只声明页面与动作。`src/policies` 判定版块和对象，`src/services` 负责事务，`src/repositories` 限定公开查询，测试放 `modules/forum/tests`。
- 第一条验收路径为会员发帖 → 并发回复和引用 → 举报 → 版主跨版移动 → 锁帖 → 处罚 → 申诉复核。逐步验证访客、作者、两个版主和复核人能看到什么，拒绝越权的移动、附件访问及过期回调。
- 用版块树、批量锁帖和消息通知验证同一组扩展点。回复提交后再更新搜索与通知，重复请求、撤权和 Worker 重启不产生重复楼层或越权提醒。

## 优先交付

| 编号 | 业务范围 | 验收场景 |
| --- | --- | --- |
| FORUM-01 | 分区版块、主题、楼层回复、版主授权、举报和处置 | 两个版块的版主相互隔离。并发回复楼层唯一，重复提交可识别，锁帖后拒绝写入，举报处置可追溯。 |
| FORUM-02 | 引用、编辑历史、置顶、精华、移动、合并、附件和搜索 | 验证主题移动后的访问权限、附件链接、计数、最后回复、旧链接与搜索索引。 |
| FORUM-03 | 发帖限流、反垃圾、内容审核、禁言、封禁及申诉 | 版主只能处置授权版块。人工复审与异步回调冲突时保留有效决定，旧回调不能覆盖新版内容。 |
| FORUM-04 | 提及、关注、收藏、未读通知、私信与实时消息 | 验证私有频道授权、断线恢复、消息去重和用户屏蔽。投票、最佳答案、积分及勋章按需安排。 |
| FORUM-05 | 运行与恢复 | 验证热点主题并发、Worker 重启、缓存失效和备份恢复。依据真实业务负载确定容量目标。 |

## 落地建议

使用独立的版块、主题和帖子模型。事务内维护回复和主题计数，数据库唯一约束保护楼层。通知和索引在提交后派发，重试使用稳定的业务标识。前台优先 Blade，实时交互按需接入 [Reverb](../../../docs/zh-Hans/packages/reverb.md)。[内容审核扩展](../../../docs/zh-Hans/packages/content-moderation.md)负责供应商接入，社区处置规则、申诉和人工审核由应用负责。

用版块树、主题筛选、批量锁帖和跨版移动验证 [OpenRust Admin](admin.md)。验证列表、详情、导出、关联选择和直接提交请求使用一致的数据权限。跨版移动同时校验来源与目标版块。记录越权拒绝后数据库、通知及审计的实际结果。

与[博客](blog.md)共用宿主身份、媒体和通知接口，论坛独立持有楼层、版主范围、锁帖和申诉记录。论坛单开、纯 API、两模块共存与停用博客后均应可用。

## 可独立核验的操作 {#items}

以 [Forum 账本](../audits/forum.md#items)和[进度总览](../todo.md#module-progress)为准。编号不随排序变化。入口相对 `modules/forum/src/`，未完成项给出预计接入位置。开发前置按子项列出，联验指必须一起运行的消费路径，不引入额外安装依赖。P0 先建设骨架与通用操作，P1 按业务和运维顺序推进。页面号对应[原始字段、筛选与操作规则](admin-product.md#pages)，原任务号保留旧验收入口。业务模块只在实际使用通用能力时验收集成，不要求安装其他业务模块。网页任务与同名 API 分开按界面操作及独立客户端调用验证，通用组件与应用分别验框架契约和业务消费。

每行只验该操作，按对应分组的输入与预期执行。用有权用户提交正常值，刷新并从另一进程核对记录或资源。换成无权用户、失效凭据和越界参数复测，拒绝请求不得泄漏或改变数据。写操作再检查重复请求、过期版本和回滚。异步操作停启独立 Worker，核对任务、业务表和副作用次数。界面检查成功、空态、失败恢复和窄屏。接口保留状态码、响应和独立客户端证据。未测路径必须留在账本。

### FORUM-01 B06 · 版块管理 {#forum-01-01}

核对 分区、版块、上级、版主、可见范围、排序。筛选或分区为 分区、版主、状态。维护、授权、移动、锁定。子版与附件按实际版块授权。

| 子项 | 操作 | 优先级 | 状态 | 来源 | 阶段 | 开发前置 | 联验 | 入口 | 执行角色 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| FORUM-01.01 | 分区和层级版块 | P1 | 功能通过 | FORUM-01 B06 | R4 | ADM-MODULE.01 | B06～09、授权 | `admin/resources/boards.rs`、`services/directory.rs` | 版主 |
| FORUM-01.02 | 授权版块隔离 | P1 | 功能通过 | FORUM-01 B06 | R4 | FORUM-01.01 | B06～09、授权 | `admin/resources/boards.rs` | 版主 |
| FORUM-01.03 | 子版和移动授权 | P1 | 功能通过 | FORUM-01 B06 | R4 | FORUM-01.01 | B06～09、授权 | `admin/resources/boards.rs`、`services/directory.rs` | 版主 |
| FORUM-01.04 | 版块锁定 | P1 | 功能通过 | FORUM-01 B06 | R4 | FORUM-01.01 | B06～09、授权 | `admin/resources/boards.rs`、`services/directory.rs` | 版主 |

### FORUM-01 B07 · 主题管理 {#forum-01-05}

核对 标题、版块、作者、回复数、最后活动、状态。筛选或分区为 版块、作者、置顶、锁定、时间。置顶、精华、锁帖、移动、合并、审核。跨版批量逐条校验，重新核对计数与索引。

| 子项 | 操作 | 优先级 | 状态 | 来源 | 阶段 | 开发前置 | 联验 | 入口 | 执行角色 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| FORUM-01.05 | 主题草稿并发 | P1 | 功能通过 | FORUM-01 B07 | R4 | FORUM-01.01 | B06～09、授权 | `admin/resources/topics.rs` | 成员 |
| FORUM-01.06 | 发帖与草稿保护 | P1 | 功能通过 | FORUM-01 B07 | R4 | FORUM-01.01 | B06～09、授权 | `admin/resources/topics.rs` | 成员 |
| FORUM-01.07 | 锁帖拒写 | P1 | 功能通过 | FORUM-01 B07 | R4 | FORUM-01.01 | B06～09、授权 | `admin/resources/topics.rs` | 成员 |
| FORUM-01.08 | 跨版批量授权 | P1 | 功能通过 | FORUM-01 B07 | R4 | FORUM-01.01 | B06～09、授权 | `admin/resources/topics.rs` | 成员 |

### FORUM-01 B08 · 回复管理 {#forum-01-09}

核对 楼层、回复、引用、作者、附件、编辑历史。筛选或分区为 主题、用户、状态。查看上下文、隐藏、恢复、审核。锁帖拒绝新回复，保留引用关系。

| 子项 | 操作 | 优先级 | 状态 | 来源 | 阶段 | 开发前置 | 联验 | 入口 | 执行角色 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| FORUM-01.09 | 楼层并发唯一 | P1 | 功能通过 | FORUM-01 B08 | R4 | FORUM-01.06 | B06～09、授权 | `services/replies.rs` | 成员 |
| FORUM-01.10 | 重复请求冲突 | P1 | 功能通过 | FORUM-01 B08 | R4 | FORUM-01.06 | B06～09、授权 | `services/replies.rs` | 成员 |
| FORUM-01.11 | 按楼层分页 | P1 | 功能通过 | FORUM-01 B08 | R4 | FORUM-01.06 | B06～09、授权 | `services/replies.rs` | 成员 |

### FORUM-01 B09 · 举报处理 {#forum-01-12}

核对 举报对象、证据、原因、提交人、处理人。筛选或分区为 版块、原因、进度。受理、驳回、转处置、结案。版主仅处理授权版块，重复提交不重复处罚。

| 子项 | 操作 | 优先级 | 状态 | 来源 | 阶段 | 开发前置 | 联验 | 入口 | 执行角色 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| FORUM-01.12 | 举报提交去重 | P1 | 功能通过 | FORUM-01 B09 | R4 | FORUM-01.09 FORUM-01.16 | B06～09、授权、双副本迁版 | `services/reports.rs`、`admin/resources/reports.rs` | 会员 |
| FORUM-01.13 | 受理与驳回 | P1 | 功能通过 | FORUM-01 B09 | R4 | FORUM-01.12 | B06～09、授权、双副本迁版 | `services/reports.rs`、`admin/resources/reports.rs` | 版主 |
| FORUM-01.14 | 转处置 | P1 | 功能通过 | FORUM-01 B09 | R4 | FORUM-01.13 | B06～09、授权、双副本迁版 | `services/reports.rs`、`admin/resources/reports.rs` | 版主 |
| FORUM-01.15 | 结案与处罚追踪 | P1 | 功能通过 | FORUM-01 B09 | R4 | FORUM-01.14 | B06～09、授权、双副本迁版 | `services/reports.rs`、`admin/resources/reports.rs` | 版主 |

### FORUM-01 前台 {#forum-01-16}

两个版块的版主相互隔离。并发回复楼层唯一，重复提交可识别，锁帖后拒绝写入，举报处置可追溯。

| 子项 | 操作 | 优先级 | 状态 | 来源 | 阶段 | 开发前置 | 联验 | 入口 | 执行角色 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| FORUM-01.16 | 主题网页与权限 | P1 | 功能通过 | FORUM-01 前台 | R4 | FORUM-01.06 | B06～09、授权 | `http/controllers/topics.rs`、`services/directory.rs` | 访客 |
| FORUM-01.17 | 公开接口及楼层可见性 | P1 | 功能通过 | FORUM-01 前台 | R4 | FORUM-01.06 | B06～09、授权 | `routes/` | 访客 |

### FORUM-02 B07 · 主题管理 {#forum-02-01}

核对 标题、版块、作者、回复数、最后活动、状态。筛选或分区为 版块、作者、置顶、锁定、时间。置顶、精华、锁帖、移动、合并、审核。跨版批量逐条校验，重新核对计数与索引。

| 子项 | 操作 | 优先级 | 状态 | 来源 | 阶段 | 开发前置 | 联验 | 入口 | 执行角色 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| FORUM-02.01 | 置顶 | P1 | 功能通过 | FORUM-02 B07 | R4 | FORUM-01.06 | B06～08、S09 | `admin/resources/moderation.rs` | 版主 |
| FORUM-02.02 | 精华 | P1 | 功能通过 | FORUM-02 B07 | R4 | FORUM-01.06 | B06～08、S09 | `admin/resources/moderation.rs` | 版主 |
| FORUM-02.03 | 跨版移动 | P1 | 功能通过 | FORUM-02 B07 | R4 | FORUM-01.06 | B06～08、S09 | `admin/resources/moderation.rs` | 版主 |
| FORUM-02.04 | 合并及旧链接 | P1 | 功能通过 | FORUM-02 B07 | R4 | FORUM-01.09 FORUM-02.03 | B06～09、S09 和目标权限 | `services/merge.rs`、`repositories/merge.rs` | 版主 |
| FORUM-02.05 | 计数索引重建 | P1 | 功能通过 | FORUM-02 B07 | R4 | FORUM-01.09 FORUM-02.03 | B06～09、S09 和目标权限 | `services/merge.rs`、`repositories/merge.rs` | 版主 |
| FORUM-02.06 | 主题审核 | P1 | 功能通过 | FORUM-02 B07 | R4 | FORUM-01.06 FORUM-01.09 | B06～08、人工复核与版本冲突 | `admin/resources/moderation.rs` | 版主 |

### FORUM-02 B08 · 回复管理 {#forum-02-07}

核对 楼层、回复、引用、作者、附件、编辑历史。筛选或分区为 主题、用户、状态。查看上下文、隐藏、恢复、审核。锁帖拒绝新回复，保留引用关系。

| 子项 | 操作 | 优先级 | 状态 | 来源 | 阶段 | 开发前置 | 联验 | 入口 | 执行角色 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| FORUM-02.07 | 引用与上下文 | P1 | 功能通过 | FORUM-02 B08 | R4 | FORUM-01.06 | B06～08、S09 | `services/replies.rs` | 版主 |
| FORUM-02.08 | 隐藏和恢复 | P1 | 功能通过 | FORUM-02 B08 | R4 | FORUM-01.06 | B06～08、S09 | `services/replies.rs` | 版主 |
| FORUM-02.09 | 楼层审核 | P1 | 功能通过 | FORUM-02 B08 | R4 | FORUM-01.06 FORUM-01.09 | B06～08、人工复核与版本冲突 | `services/replies.rs` | 版主 |
| FORUM-02.10 | 编辑历史与版本冲突 | P1 | 功能通过 | FORUM-02 B08 | R4 | FORUM-01.09 FORUM-01.16 | B06～08、迁版和撤权 | `services/replies.rs`、`admin/resources/replies.rs` | 作者、版主 |

### FORUM-02 前台 {#forum-02-11}

验证主题移动后的访问权限、附件链接、计数、最后回复、旧链接与搜索索引。

| 子项 | 操作 | 优先级 | 状态 | 来源 | 阶段 | 开发前置 | 联验 | 入口 | 执行角色 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| FORUM-02.11 | 附件与迁版后鉴权 | P1 | 功能通过 | FORUM-02 前台 | R4 | FORUM-01.06 FORUM-01.09 | B06～08、媒体、隐藏与合并 | `services/attachments.rs`、`admin/resources/topics.rs` | 作者、版主、会员和访客 |
| FORUM-02.12 | 中文搜索与过滤 | P1 | 功能通过 | FORUM-02 前台 | R4 | FORUM-01.16 FORUM-02.02 | B06～08、S09 | `repositories/directory.rs`、`http/controllers/topics.rs` | 访客、成员 |

### FORUM-03 B07 · 主题管理 {#forum-03-01}

核对 标题、版块、作者、回复数、最后活动、状态。筛选或分区为 版块、作者、置顶、锁定、时间。置顶、精华、锁帖、移动、合并、审核。跨版批量逐条校验，重新核对计数与索引。

| 子项 | 操作 | 优先级 | 状态 | 来源 | 阶段 | 开发前置 | 联验 | 入口 | 执行角色 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| FORUM-03.01 | 发帖限流 | P1 | 功能通过 | FORUM-03 B07 | R4 | FORUM-02.06 FORUM-02.09 | 共享缓存、重复请求和人工复核 | `services/posting.rs` | 成员 |
| FORUM-03.02 | 反垃圾策略 | P1 | 功能通过 | FORUM-03 B07 | R4 | FORUM-02.06 FORUM-02.09 | 共享缓存、重复请求和人工复核 | `services/posting.rs` | 成员 |
| FORUM-03.03 | 异步审核与人工冲突 | P1 | 功能通过 | FORUM-03 B07 | R4 | FORUM-02.06 FORUM-02.09 | B09、B10、M04、独立 Worker、内容审核消费者 | `admin/resources/{moderation,replies}.rs`、`services/screening.rs` | 版主、复核人 |

### FORUM-03 B10 · 违规与申诉 {#forum-03-04}

核对 违规记录、处罚范围、期限、申诉材料、复核结果。筛选或分区为 用户、类型、有效期。禁言、封禁、解除、复核申诉。到期恢复，异步旧结果不能覆盖新决定。

| 子项 | 操作 | 优先级 | 状态 | 来源 | 阶段 | 开发前置 | 联验 | 入口 | 执行角色 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| FORUM-03.04 | 禁言 | P1 | 功能通过 | FORUM-03 B10 | R4 | FORUM-01.15 | B09、B10、成员申诉、两节点 | `services/sanctions.rs`、`admin/resources/sanctions.rs`、`http/controllers/appeals.rs` | 成员、版主、复核人 |
| FORUM-03.05 | 封禁 | P1 | 功能通过 | FORUM-03 B10 | R4 | FORUM-01.15 | B09、B10、成员申诉、两节点 | `services/sanctions.rs`、`admin/resources/sanctions.rs`、`http/controllers/appeals.rs` | 成员、版主、复核人 |
| FORUM-03.06 | 解除与自动到期 | P1 | 功能通过 | FORUM-03 B10 | R4 | FORUM-03.04 FORUM-03.05 | B09、B10、成员申诉、两节点 | `services/sanctions.rs`、`admin/resources/sanctions.rs`、`http/controllers/appeals.rs` | 成员、版主、复核人 |
| FORUM-03.07 | 申诉复核 | P1 | 功能通过 | FORUM-03 B10 | R4 | FORUM-03.06 | B09、B10、成员申诉、两节点 | `services/sanctions.rs`、`admin/resources/sanctions.rs`、`http/controllers/appeals.rs` | 成员、版主、复核人 |
| FORUM-03.08 | 防越版与重复处罚 | P1 | 功能通过 | FORUM-03 B10 | R4 | FORUM-03.04 FORUM-03.05 | B09、B10、成员申诉、两节点 | `services/sanctions.rs`、`admin/resources/sanctions.rs`、`http/controllers/appeals.rs` | 成员、版主、复核人 |

### FORUM-04 前台 {#forum-04-01}

验证私有频道授权、断线恢复、消息去重和用户屏蔽。投票、最佳答案、积分及勋章按需安排。

| 子项 | 操作 | 优先级 | 状态 | 来源 | 阶段 | 开发前置 | 联验 | 入口 | 执行角色 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| FORUM-04.01 | 提及 | P1 | 功能通过 | FORUM-04 前台 | R4 | FORUM-03.01 FORUM-03.02 | P07、版块处分、合并、双副本 | `services/inbox.rs`、`http/controllers/inbox.rs` | 成员 |
| FORUM-04.02 | 关注 | P1 | 功能通过 | FORUM-04 前台 | R4 | FORUM-01.06 | P07、版块处分、合并、双副本 | `services/marks.rs`、`http/controllers/marks.rs` | 成员 |
| FORUM-04.03 | 收藏 | P1 | 功能通过 | FORUM-04 前台 | R4 | FORUM-01.06 | P07、版块处分、合并、双副本 | `services/marks.rs`、`http/controllers/marks.rs` | 成员 |
| FORUM-04.04 | 未读通知 | P1 | 功能通过 | FORUM-04 前台 | R4 | FORUM-04.01 FORUM-04.02 | P07、版块处分、合并、双副本 | `services/inbox.rs`、`http/controllers/inbox.rs` | 成员 |
| FORUM-04.05 | 私信与屏蔽 | P1 | 功能通过 | FORUM-04 前台 | R4 | FORUM-01.06 | 可选 Chat、Reverb、双副本 | `vendor/openrust-chat/src/direct.rs`、`modules/forum/tests/direct.mjs` | 成员 |
| FORUM-04.06 | 实时私有频道 | P1 | 功能通过 | FORUM-04 前台 | R4 | FORUM-04.05 | 可选 Chat、Reverb、双副本 | `vendor/openrust-chat/src/lib.rs`、`modules/forum/tests/direct.mjs` | 成员 |
| FORUM-04.07 | 断线补偿和去重 | P1 | 功能通过 | FORUM-04 前台 | R4 | FORUM-04.06 | 可选 Chat、Reverb、双副本 | `vendor/openrust-chat/resources/views/chat.blade.html`、`modules/forum/tests/direct.mjs` | 成员 |

### FORUM-05 运行 {#forum-05-01}

验证热点主题并发、Worker 重启、缓存失效和备份恢复。依据真实业务负载确定容量目标。

| 子项 | 操作 | 优先级 | 状态 | 来源 | 阶段 | 开发前置 | 联验 | 入口 | 执行角色 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| FORUM-05.01 | 热点主题并发容量 | P1 | 功能通过 | FORUM-05 运行 | R4 | FORUM-01.09 | 01～04、双副本、三库 | `tests/acceptance/tests/forum/capacity.rs` | 运维 |
| FORUM-05.02 | Worker重启恢复 | P1 | 功能通过 | FORUM-05 运行 | R4 | FORUM-03.03 | 01～04、双副本、三库 | `tests/acceptance/tests/forum/review_queue.rs` | 运维 |
| FORUM-05.03 | 缓存失效 | P1 | 功能通过 | FORUM-05 运行 | R4 | FORUM-01.06 FORUM-01.09 | 01～04、双副本、三库 | `tests/acceptance/tests/forum/capacity.rs` | 运维 |
| FORUM-05.04 | 备份 | P1 | 功能通过 | FORUM-05 运行 | R4 | FORUM-02.11 | 01～04、双副本、三库 | `tests/acceptance/tests/forum/continuity.rs` | 运维 |
| FORUM-05.05 | 还原与回退 | P1 | 功能通过 | FORUM-05 运行 | R4 | FORUM-05.04 | 01～04、双副本、三库 | `tests/acceptance/tests/forum/continuity.rs` | 运维 |
