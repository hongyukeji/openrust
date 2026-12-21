# Forum 验收记录

当前发布候选的[三库业务复验](admin.md#r7-candidate-recheck)已通过，正式发布仍按 R7 矩阵验收。

[逐项核验](#items) · [四模块进度](../todo.md#module-progress) · [R4 组合与安装器](admin.md#module-r4)


## 独立操作验收索引 {#items}

[子项及联验条件](../plans/forum.md#items) · [四模块进度](../todo.md#module-progress)。版本列指向对应批次的验收记录，可能是验证基线。原记录保留命令、夹具、结果与未验范围。仅认领记录明确覆盖的操作，不把单项通过外推到整页。新增结果记录源码版本、角色和输入、命令与退出码、拒绝结果、持久化及跨进程证据，未验项不能勾选。

复跑从仓库根用 `./scripts/check --workflow forum-acceptance --source target/tmp/forum-acceptance/src --` 加具体命令。先在隔离源码 `cargo build --locked --features admin,blog,forum`，纯 API 用 `blog,forum`。当前入口为 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test forum_moderation -- --test-threads=1 --nocapture`。三库分别用隔离 SQLite 与 `scripts/fixtures/` 的 MySQL、PostgreSQL 临时容器。附加选项、环境和历史测试路径按证据链接核对。功能通过只摘录已有成功记录，本次索引校验没有重跑全部历史功能。

### [FORUM-01 B06 · 版块管理](../plans/forum.md#forum-01-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| FORUM-01.01 | 分区和层级版块 | 功能通过 | [`0c33cd1c7` 实测](admin.md#forum-directory) |
| FORUM-01.02 | 授权版块隔离 | 功能通过 | [`00b14577c` 实测](admin.md#forum-moderation) |
| FORUM-01.03 | 子版和移动授权 | 功能通过 | [`0c33cd1c7` 实测](admin.md#forum-directory) |
| FORUM-01.04 | 版块锁定 | 功能通过 | [`0c33cd1c7` 实测](admin.md#forum-directory) |

B06 横向联验通过[按版主筛选与写权限隔离](admin.md#forum-board-filter)，不重复计入子项。

### [FORUM-01 B07 · 主题管理](../plans/forum.md#forum-01-05)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| FORUM-01.05 | 主题草稿并发 | 功能通过 | [`f6aeaaca2` 实测](admin.md#module-versions) |
| FORUM-01.06 | 发帖与草稿保护 | 功能通过 | [`00b14577c` 实测](admin.md#forum-moderation) |
| FORUM-01.07 | 锁帖拒写 | 功能通过 | [`905da28f9` 实测](admin.md#forum-replies) |
| FORUM-01.08 | 跨版批量授权 | 功能通过 | [`00b14577c` 实测](admin.md#forum-moderation) |

### [FORUM-01 B08 · 回复管理](../plans/forum.md#forum-01-09)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| FORUM-01.09 | 楼层并发唯一 | 功能通过 | [`905da28f9` 实测](admin.md#forum-replies) |
| FORUM-01.10 | 重复请求冲突 | 功能通过 | [`905da28f9` 实测](admin.md#forum-replies) |
| FORUM-01.11 | 按楼层分页 | 功能通过 | [`905da28f9` 实测](admin.md#forum-replies) |

### [FORUM-01 B09 · 举报处理](../plans/forum.md#forum-01-12)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| FORUM-01.12 | 举报提交去重 | 功能通过 | [`b7f46c11d` 实测](admin.md#forum-reports) |
| FORUM-01.13 | 受理与驳回 | 功能通过 | [`b7f46c11d` 实测](admin.md#forum-reports) |
| FORUM-01.14 | 转处置 | 功能通过 | [`b7f46c11d` 实测](admin.md#forum-reports) |
| FORUM-01.15 | 结案与处罚追踪 | 功能通过 | [`b7f46c11d` 实测](admin.md#forum-reports) |

### [FORUM-01 前台](../plans/forum.md#forum-01-16)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| FORUM-01.16 | 主题网页与权限 | 功能通过 | [`0c33cd1c7` 实测](admin.md#forum-directory) |
| FORUM-01.17 | 公开接口及楼层可见性 | 功能通过 | [`905da28f9` 实测](admin.md#forum-replies) |

### [FORUM-02 B07 · 主题管理](../plans/forum.md#forum-02-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| FORUM-02.01 | 置顶 | 功能通过 | [`02e0f903c` 实测](admin.md#forum-highlights) |
| FORUM-02.02 | 精华 | 功能通过 | [`02e0f903c` 实测](admin.md#forum-highlights) |
| FORUM-02.03 | 跨版移动 | 功能通过 | [`00b14577c` 实测](admin.md#forum-moderation) |
| FORUM-02.04 | 合并及旧链接 | 功能通过 | [`5bfff41bf` 实测](admin.md#forum-merge) |
| FORUM-02.05 | 计数索引重建 | 功能通过 | [`5bfff41bf` 实测](admin.md#forum-merge) |
| FORUM-02.06 | 主题审核 | 功能通过 | [`3c5ced784` 实测](admin.md#forum-review) |

### [FORUM-02 B08 · 回复管理](../plans/forum.md#forum-02-07)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| FORUM-02.07 | 引用与上下文 | 功能通过 | [`905da28f9` 实测](admin.md#forum-replies) |
| FORUM-02.08 | 隐藏和恢复 | 功能通过 | [`905da28f9` 实测](admin.md#forum-replies) |
| FORUM-02.09 | 楼层审核 | 功能通过 | [`3c5ced784` 实测](admin.md#forum-review) |
| FORUM-02.10 | 编辑历史与版本冲突 | 功能通过 | [`eeb45152b` 实测](admin.md#forum-edits) |

### [FORUM-02 前台](../plans/forum.md#forum-02-11)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| FORUM-02.11 | 附件与迁版后鉴权 | 功能通过 | [`cc7ae1a9d` 实测](admin.md#forum-files) |
| FORUM-02.12 | 中文搜索与过滤 | 功能通过 | [`02e0f903c` 实测](admin.md#forum-highlights) |

### [FORUM-03 B07 · 主题管理](../plans/forum.md#forum-03-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| FORUM-03.01 | 发帖限流 | 功能通过 | [`3d9dc7ad3` 实测](admin.md#forum-review) |
| FORUM-03.02 | 反垃圾策略 | 功能通过 | [`3d9dc7ad3` 实测](admin.md#forum-review) |
| FORUM-03.03 | 异步审核与人工冲突 | 功能通过 | [`fd4d00c9d` 实测](admin.md#forum-screening) |

### [FORUM-03 B10 · 违规与申诉](../plans/forum.md#forum-03-04)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| FORUM-03.04 | 禁言 | 功能通过 | [`181d94074` 实测](admin.md#forum-appeals) |
| FORUM-03.05 | 封禁 | 功能通过 | [`181d94074` 实测](admin.md#forum-appeals) |
| FORUM-03.06 | 解除与自动到期 | 功能通过 | [`181d94074` 实测](admin.md#forum-appeals) |
| FORUM-03.07 | 申诉复核 | 功能通过 | [`181d94074` 实测](admin.md#forum-appeals) |
| FORUM-03.08 | 防越版与重复处罚 | 功能通过 | [`181d94074` 实测](admin.md#forum-appeals) |

### [FORUM-04 前台](../plans/forum.md#forum-04-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| FORUM-04.01 | 提及 | 功能通过 | [`91b0098aa` 实测](admin.md#forum-inbox) |
| FORUM-04.02 | 关注 | 功能通过 | [`91b0098aa` 实测](admin.md#forum-inbox) |
| FORUM-04.03 | 收藏 | 功能通过 | [`91b0098aa` 实测](admin.md#forum-inbox) |
| FORUM-04.04 | 未读通知 | 功能通过 | [`91b0098aa` 实测](admin.md#forum-inbox) |
| FORUM-04.05 | 私信与屏蔽 | 功能通过 | [`11069c42b` 实测](admin.md#forum-direct) |
| FORUM-04.06 | 实时私有频道 | 功能通过 | [`11069c42b` 实测](admin.md#forum-direct) |
| FORUM-04.07 | 断线补偿和去重 | 功能通过 | [`11069c42b` 实测](admin.md#forum-direct) |

### [FORUM-05 运行](../plans/forum.md#forum-05-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| FORUM-05.01 | 热点主题并发容量 | 功能通过 | [`9af918a77` 实测](admin.md#forum-recovery) |
| FORUM-05.02 | Worker重启恢复 | 功能通过 | [`9af918a77` 实测](admin.md#forum-recovery) |
| FORUM-05.03 | 缓存失效 | 功能通过 | [`9af918a77` 实测](admin.md#forum-recovery) |
| FORUM-05.04 | 备份 | 功能通过 | [`9af918a77` 实测](admin.md#forum-recovery) |
| FORUM-05.05 | 还原与回退 | 功能通过 | [`9af918a77` 实测](admin.md#forum-recovery) |
