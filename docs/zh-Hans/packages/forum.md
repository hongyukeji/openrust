# 论坛

按[模块安装步骤](modules.md#installation)执行 `./artisan install:forum`，重新编译、迁移并授权。管理页面为 `/admin/forum-topics`。下文的后台路径相对[会话 API](admin.md#api) 前缀 `/api/admin/v1`。

作者通过 `POST /forum-topics` 创建自己的草稿，提供 `title`、`content` 和类型 `kind`，例如 `discussion`。编辑时提交当前[版本号](admin.md#record-version)。论坛使用版本号检测并发修改。

## 版块和版主 {#boards}

在 `forum-boards` 维护版块树。把 `forum.board.assign` 和 `forum.board.remove` 分配给版块管理员。版主需要明确的版块授权和 `forum.moderation.view_any`，父版授权不传递给子版。作者使用 `forum.topic.post`，携带 `board_id` 和草稿版本发帖。已关闭版块拒绝新帖。发帖后不能通过编辑或删除草稿绕过版主管理。在 `forum-moderation` 分别授予 `lock`、`unlock`、`move`。移动时需同时具备来源和目标版块权限，移动后保留锁定状态。勾选了无权操作的主题会整批回滚。

授予 `forum.board.view_any` 和 `forum.board.fields.moderator_ids.read` 后，可以在版块管理中按在任版主筛选。`GET /forum-boards/options/moderator_ids?filter=1&search=Lee` 返回候选。用 `GET /forum-boards?related[moderator_ids]=2` 查看直接分配给成员 2 的版块。添加 `tree=1` 后，`data` 保留完整可见目录，`matched_ids` 只含直接匹配的编号。上级版块用于定位，不表示该成员拥有上级版块权限。请通过分配和移除动作变更版主。

## 浏览版块与主题 {#reading}

升级已有论坛后先执行 `./artisan module:migrate Forum --force`，既有版块默认不锁定。打开 `/forum` 浏览分区，进入 `/forum/boards/{board}` 查看子版和主题，在 `/forum/topics/{topic}` 阅读正文和回复。无需 JavaScript。子版按排序值和编号每页 30 个，主题每页 20 条，置顶在前，各组按编号倒序，回复按楼层每页 30 条。使用页面上的翻页链接继续。

访客只能阅读整条路径均为 `public` 的内容。路径中包含 `members` 时需要登录，任何一级为 `closed` 时网页和回复接口均返回 404。移动版块会改变访问范围。版主授权仍以实际版块为准。

在版块编辑页开启 `locked` 后可继续阅读，向本版发帖、移入主题或添加新回复返回 409。子版单独设置。解锁版块不会解锁单独锁定的主题。

## 关注与收藏主题 {#marks}

重新编译后运行 `./artisan module:migrate Forum --force`。登录成员可在主题页关注讨论或收藏主题，在 `/forum/marks/follow` 查看我的关注，在 `/forum/marks/bookmark` 查看我的收藏。取消收藏不影响关注。

向 `POST /forum/topics/{topic}/marks/{kind}` 提交带 CSRF 令牌的会话表单，`kind` 取 `follow` 或 `bookmark`。`enabled` 传 `1` 添加，传 `0` 取消，重复提交保持相同状态。成功后回到主题。个人列表按添加顺序倒排，每页检查 20 条记录，当前不可见的主题会隐藏。空页仍可沿下一页链接继续。合并主题时，两类记录随主题转移到目标，重复项只保留一条。

## 提及与通知 {#inbox}

在主题正文或回复中输入作者旁的成员标识，例如 `@#2`，用空格与文字分开。系统识别前十个不同的正整数成员编号。作者不会收到自己的提醒。同一条回复既提及了你又来自你关注的主题时，只收到一条通知。单独收藏不会收到提醒。

内容首次可见时保存通知。待审、驳回和重复请求不会发送提醒。编辑和恢复已隐藏回复也不会重复通知。通知不复制发帖正文。打开 `/forum/inbox?unread=1` 查看未读通知。点击链接时重新检查访问权限。标为已读会同步更新[后台收件箱](admin.md)里的同一条 `forum.interaction` 记录。

## 发送私信 {#direct}

官方 `forum` 预设通过 `admin-api` 包含聊天室。运行 `./artisan migrate --force` 创建聊天室表。要实时接收消息，请配置 [Reverb](reverb.md)。登录成员可以在其他作者的主题或回复旁点击「发私信」。自定义宿主未装配聊天室时，论坛不显示私信入口。

在会话中点击「屏蔽私信」，双方就不能再互发新消息，已有记录仍可查看。只有设置屏蔽的人能解除自己的屏蔽。公共房间的访问权限不变。

聊天室使用当前会话和 CSRF 令牌。向 `POST /chat/blocks/{id}` 提交 `{"blocked":true}` 或 `{"blocked":false}`。向 `POST /chat/messages/direct/{id}` 提交正文 `body`，重试同一条消息时沿用 `request_id`。标识由 16～64 个 ASCII 小写字母、数字或连字符组成。重复提交原消息返回 200 和原记录，换收件人或正文沿用同一标识返回 409。私有频道只提示刷新。浏览器重连后重新拉取历史，按消息编号去重。

## 主题回复 {#replies}

网页接口 `GET /forum/topics/{topic}/replies?after=0` 和 `POST /forum/topics/{topic}/replies` 共用应用会话。访客可读公开版，会员可读会员版并携带 CSRF 令牌回复。提交 `content`、稳定的 `request_id`（16 至 64 个小写英文字母、数字或连字符）和可选的 `quoted_floor`。首次写入返回 201，同一作者在同一主题重复相同请求返回 200 和原楼层，复用标识但更换内容返回 409。每次最多读取 30 条可见回复，使用最后一个楼层号继续。版主按实际授权版块使用 `forum.reply.hide` 和 `forum.reply.show_reply` 隐藏或恢复回复，隐藏后保留楼层号。

## 举报与处理 {#reports}

更新后执行 `./artisan module:migrate Forum --force`。登录会员在主题或楼层展开“举报”，提交 1～500 字的理由。表单向 `POST /forum/topics/{topic}/reports/{floor}` 提交 CSRF 令牌和 `reason`。楼层 0 代表主题。首次提交保留当时的正文和版块。对同一对象重复提交相同理由不会新增记录，更改理由返回 409。不能举报自己的内容或看不到的楼层。

在 `/admin/forum-reports` 使用理由搜索，按举报时的版块、主题或进度筛选。版主需要当前版块授权、`forum.report.view_any` 和 `forum.report.view`，举报人和原作者不能处理自己的案件。迁版后由新版块的版主负责。

按职责分配 `forum.report.accept`、`refer`、`dismiss`、`close_topic`、`close_reply`（后四项也使用 `forum.report.` 前缀）。受理后转处置，或在结案前驳回。每步提交当前版本和 `decision`。锁帖结案另需 `forum.moderation` 的列表、查看和锁帖权限，隐藏回复结案另需 `forum.reply` 的列表、查看和隐藏权限。目标版本变化时结案返回 409，请复核后处理。结案保留处理人、说明、结果和时间。

## 置顶、精华与搜索 {#highlights}

版主工作台 `/admin/forum-moderation` 可按作者、锁帖状态、置顶和精华筛选。向有本版权限的版主分别授予 `forum.moderation.pin`、`forum.moderation.feature`。选择主题后设置相应开关，支持批量操作。调用动作 API 时传入 `enabled` 布尔值和当前记录版本。重复设置同一状态或版本过期返回 409。

版块内搜索会查询标题、正文和可见楼层，支持中文和最多 100 个字符的字面子串。`%` 和 `_` 按普通字符匹配。勾选“精华”可进一步缩小结果。例如 `/forum/boards/7?search=入门&featured=1`。跟随页面链接翻页可保留筛选条件。

## 合并主题与修复统计 {#merge}

更新后运行 `./artisan module:migrate Forum --force`。在版主工作台对来源主题执行 `merge`，传入来源版本、目标编号 `target_id` 和目标版本 `target_version`。操作需要两个版块的版主授权、`forum.moderation.merge`、移动及查看主题、列表及查看回复和查看举报列表权限。合并前请确认目标受众。把会员版内容合并到公开版会让访客看到迁入的可见内容。

来源标题和正文成为目标中的一层回复，后续楼层、引用、隐藏状态和作者随之保留。旧网页链接在目标可读时跳转，访问受限返回 404。合并无法从工作台撤销。若目标锁定、来源有未结案举报、版本过期或同一作者的回复请求标识冲突，返回 409。已有合并记录时，直接回滚旧链接迁移会失败，以免丢失映射。

授予 `forum.moderation.recount` 后可运行 `recount` 重建已分配楼层和最后一层的回复时间。隐藏楼层继续占号。版内搜索直接读取当前数据，合并后搜索原文会找到目标主题。

## 编辑回复与查看历史 {#edits}

升级后运行 `./artisan module:migrate Forum --force`。在允许回复的主题中，作者可以展开自己可见楼层下的“编辑回复”。表单向 `POST /forum/topics/{topic}/replies/{floor}/edit` 提交 CSRF 令牌、当前 `version` 和 1～20000 字的 `content`。保存后回到原楼层。遇到版本冲突会返回 409，请刷新后再核对正文。锁定后禁止编辑，其他账号或隐藏楼层返回 404。

在版主工作台的回复管理详情中，可按时间线查看最近十次编辑前的正文。主题移版后，历史访问权随版块授权变化。公开页面和回复列表只展示当前内容。原发布请求重试仍须携带最初的正文和引用，重试不会覆盖编辑结果。

## 主题和回复附件 {#attachments}

发帖人在主题草稿中从本人媒体库选取最多 8 个文件。选择需要 `admin.media.view`，直接上传还需 `admin.media.upload`。发布前请确认版块范围。公开版块的访客也能下载，转到公开版块会扩大可读范围。

提交回复时可附带 `"attachment_ids": [12, 23]`，编号必须属于本人且不重复。请求重试要保留原附件集合，更换附件返回 409。回复列表的 `attachments` 只提供编号和名称。编辑正文保留原附件。

点击主题或楼层下的文件名下载。下载地址为 `GET /forum/topics/{topic}/files/{floor}/{media}`，主题用 0 楼。每次下载都会核对当前版块和上级版块。回复隐藏后不能下载，恢复后重新按权限开放。合并后请使用目标主题对应楼层的新链接。已关联的文件不能直接从媒体库删除。

## 版块先审后发 {#review}

执行 `./artisan module:migrate Forum --force` 后，在接收投稿的版块开启「先审后发」。默认关闭，只对当前版块生效。新主题、新回复及改动正文的回复进入待审核。开启时已发布的内容保持可见，关闭时不会自动放行待审核内容。

在版主工作台或回复管理中筛选「待审核」。把版主分配给当前版块，并分别授予所需的 `forum.moderation.approve`、`forum.moderation.reject`、`forum.reply.approve` 或 `forum.reply.reject` 权限。版主不能审核自己的内容。审核操作需要当前版本，遇到 409 请刷新并核对最新内容。

待审核和已拒绝的内容不能在前台阅读、搜索或下载附件。待审核回复会占用楼层，响应在 `floor` 外返回 `state: "pending"`。编辑已发布的回复会暂时隐藏该楼层，重新通过后才可见。不能通过恢复隐藏回复绕过审核。

## 发帖限流与反垃圾 {#posting}

在应用环境中设置以下参数。如需定制配置，执行 `./artisan vendor:publish --tag=forum-config` 后编辑 `config/forum.rs`。修改 Rust 配置后重新编译，刷新配置缓存并重启 HTTP 和 Worker 进程。

- `FORUM_POSTS_PER_MINUTE` 默认每个账号每分钟 60 次，跨版块共用，设为 0 关闭。提交主题、新增回复、实际修改回复正文都会占用额度。超额返回 429，原回复请求幂等重试不重复扣减。额度预留后写库失败仍可能占用本次额度。
- `FORUM_MAX_LINKS` 默认 8。标题与正文合计出现的 `http://`、`https://` 超过上限时转入[人工审核](#review)。设为 0 时只要包含这些链接就转审。
- `FORUM_REVIEW_TERMS` 默认为空。用英文逗号分隔最多 100 个字面关键词，每个最多 256 字节。匹配忽略大小写，即使版块允许直接发布，命中后仍须审核。

限流使用框架配置的缓存。多副本需要共用支持原子锁的存储。预留额度时缓存出错返回 503，清空计数会重置额度。

## 异步执行版主决定 {#queued-review}

主题管理 `forum-moderation` 和回复管理 `forum-replies` 都支持 Admin 的批量动作 `approve` 和 `reject`。例如，向 `POST /api/admin/v1/forum-moderation/bulk/approve/batches` 提交 `{"ids":[11,12],"versions":{"11":2,"12":3}}`。入队的是版主作出的决定，不会把内容发送给第三方。

请配置异步队列并运行批次迁移。使用数据库队列时启动 `./artisan queue:work database --queue=default`。同步连接调用此接口返回 503。返回 202 表示已排队，在同一路径末尾加上 `/{batch}`，用 GET 查询结果。Worker 重新检查当前权限、版块、待审状态与版本。有人已作出决定、权限撤销或正文修改，都会使整批失败。请先刷新并复核当前内容，再作出新决定。

## 送审待发布文本 {#screening}

根应用启用 Forum 时会通过后台 API 引入[内容审核](./content-moderation.md)。配置支持文本的默认驱动，重新编译并执行 `./artisan module:migrate Forum --force`。在版主工作台或回复管理中确认记录编号和版本。仅在允许向该驱动提供原文时执行命令。主题发送标题与正文，回复只发送正文。附件不在送审范围内。

```sh
./artisan forum:screen topic 11 2
./artisan forum:screen reply 35 1
```

命令等待驱动返回。版主可在「机审建议」查看建议通过、需复核或建议拒绝，仍由版主[决定是否公开](#review)。人工决定会清除建议。版本不符、已有建议或人工已处理时命令失败，重新读取最新状态再决定下一步。驱动失败或只检查了部分文本时不会凭放行结果发布内容。并发调用可能重复产生供应商费用，同一版本最多保留一条建议。

## 版块处分与申诉 {#appeals}

执行 `./artisan module:migrate Forum --force`。版主在[举报处理](#reports)中选中因违规锁帖或隐藏回复的已结案记录，选择「禁言」或「封禁」，填写成员可见的理由和 1 至 525600 分钟的期限。除版块授权和举报查看权限外，分别授予 `forum.report.mute` 或 `forum.report.ban`，以及 `forum.appeal.view_any` 和 `forum.appeal.view`。记录版本变化、原内容已恢复、同案重复处分或该账号在本版已有有效处分时，请重新核对记录。

- 禁言期间，成员仍可阅读和举报，不能在该版发布主题、回复或修改回复。
- 封禁还会限制该账号访问本版主题、搜索、回复和附件。其他版块不受影响。公开版块仍允许退出登录的访客阅读。
- 成员登录后可从论坛首页进入 `/forum/appeals`，查看自己的处分和 UTC 截止时间。有效期内可提交一次申诉，最多 1000 个字符。复核期间原限制继续生效。

在「违规与申诉」按成员、版块、类型、处理进度或截止时间（Unix 秒）筛选。用 `forum.appeal.release` 提前解除限制，用 `forum.appeal.uphold` 维持决定。已申诉的记录必须由同版另一位版主复核。填写处理说明并提交当前版本。过时版本返回 409。到期后下次访问自动恢复，无需 Worker。处理进度保留历史决定。解除或到期不会自动解锁主题或恢复隐藏的回复。

## 恢复审核与论坛数据 {#recovery}

审核 Worker 中断时，先查看批次状态。数据库队列的保留期由 `DB_QUEUE_RETRY_AFTER` 控制，设置应长于 Worker 超时。重新启动 Worker，等待过期任务被处理。审核只自动尝试一次。若批次已失败，核对实际发布结果、操作记录、待审版本和版主权限。确认尚未执行且原决定仍有效后，用 `./artisan queue:retry-batch <批次编号>` 重试原批次。已生效或无法确定时，先对账，避免再次提交。

主题和回复的可见性由数据库决定。前台响应带有 `no-store`。反向代理应保留该设置，切勿跨成员复用页面或附件。发帖频率计数独立存在缓存中。

1. 暂停所有写入和定时任务，等在途任务完成后停止 Worker。记录应用版本，妥善保管密钥和配置，备份整个站点数据库及同一时点的私有文件。默认本地文件在 `storage/app/private`。使用对象存储时保留对应版本。仅导出 `forum_*` 表会丢失用户、授权、通知、媒体引用等关联数据。
2. SQLite 可用 `VACUUM INTO` 生成新副本，MySQL 的 InnoDB 库用 `mysqldump --single-transaction --quick --hex-blob`，PostgreSQL 用 `pg_dump -Fc`。将副本保存在站点公开目录外，限制读取。恢复到新的空库和独立文件目录。SQLite 运行 `PRAGMA integrity_check`，MySQL 用 `mysql` 导入，PostgreSQL 用 `pg_restore --single-transaction`。保留原库和原文件。
3. 在独立环境启动同版应用，隔离缓存、队列与外部发送。核对迁移记录、权限、楼层顺序、引用和附件字节。分别以访客和成员下载私有附件。缺文件或越权时暂停切换。通过后统一切换数据库与文件配置并重启进程。恢复写入前可切回原站。若新站已接收写入，先停写并核对增量，再决定如何回退。
