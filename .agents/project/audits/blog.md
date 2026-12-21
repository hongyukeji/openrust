# Blog 验收记录

当前发布候选的[三库业务复验](admin.md#r7-candidate-recheck)已通过，正式发布仍按 R7 矩阵验收。

[逐项核验](#items) · [四模块进度](../todo.md#module-progress) · [R4 组合与安装器](admin.md#module-r4)


## 独立操作验收索引 {#items}

[子项及联验条件](../plans/blog.md#items) · [四模块进度](../todo.md#module-progress)。版本列指向对应批次的验收记录，可能是验证基线。原记录保留命令、夹具、结果与未验范围。仅认领记录明确覆盖的操作，不把单项通过外推到整页。新增结果记录源码版本、角色和输入、命令与退出码、拒绝结果、持久化及跨进程证据，未验项不能勾选。

复跑从仓库根用 `./scripts/check --workflow blog-acceptance --source target/tmp/blog-acceptance/src --` 加具体命令。先在隔离源码 `cargo build --locked --features admin,blog,forum`，纯 API 用 `blog,forum`。主要入口为 `python3 -B modules/blog/tests/reviews.py <应用> <驱动>` 与 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_reviews`。三库分别用隔离 SQLite 与 `scripts/fixtures/` 的 MySQL、PostgreSQL 临时容器。附加选项、环境和历史测试路径按证据链接核对。功能通过只摘录已有成功记录，本次索引校验没有重跑全部历史功能。

### [BLOG-01 B01 · 文章管理](../plans/blog.md#blog-01-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| BLOG-01.01 | 草稿版本竞争 | 功能通过 | [`f6aeaaca2` 实测](admin.md#module-versions) |
| BLOG-01.02 | 跨作者草稿隔离 | 功能通过 | [`c83a29a12` 实测](admin.md#blog-submission) |
| BLOG-01.03 | 预览草稿 | 功能通过 | [`fec16149c` 实测](admin.md#blog-bulk-category) |
| BLOG-01.04 | 作者归属 | 功能通过 | [`7d8913000` 实测](admin.md#resource-author) |
| BLOG-01.05 | 关联分类与标签快照 | 功能通过 | [`1e9768631` 实测](admin.md#blog-labels) |
| BLOG-01.06 | 批量移类 | 功能通过 | [`fec16149c` 实测](admin.md#blog-bulk-category) |
| BLOG-01.07 | 送审 | 功能通过 | [`c83a29a12` 实测](admin.md#blog-submission) |

### [BLOG-01 B02 · 审核中心](../plans/blog.md#blog-01-08)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| BLOG-01.08 | 审核拒绝与原因 | 功能通过 | [`c83a29a12` 实测](admin.md#blog-submission) |
| BLOG-01.09 | 修改重提 | 功能通过 | [`c83a29a12` 实测](admin.md#blog-submission) |
| BLOG-01.10 | 即时发布与撤稿 | 功能通过 | [`1e9768631` 实测](admin.md#blog-publication) |
| BLOG-01.11 | 跨作者批审及重试 | 功能通过 | [`6fb1d0870` 实测](admin.md#review-retry) |
| BLOG-01.12 | 审核站内信 | 功能通过 | [`1e9768631` 实测](admin.md#blog-notices) |

### [BLOG-01 B04 · 分类管理](../plans/blog.md#blog-01-13)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| BLOG-01.13 | 分类树维护 | 功能通过 | [`3048c229c` 实测](admin.md#resource-tree) |
| BLOG-01.14 | 多级路径与搜索 | 功能通过 | [`c3068a54a` 实测](admin.md#tree-lookup) |
| BLOG-01.15 | 搜索保留祖先 | 功能通过 | [`fec16149c` 实测](admin.md#blog-bulk-category) |
| BLOG-01.16 | 移动与防环 | 功能通过 | [`3048c229c` 实测](admin.md#resource-tree) |
| BLOG-01.17 | 非叶与被引用保护 | 功能通过 | [`fec16149c` 实测](admin.md#blog-bulk-category) |

### [BLOG-01 B05 · 标签管理](../plans/blog.md#blog-01-18)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| BLOG-01.18 | 标签维护与引用 | 功能通过 | [`21b13129d` 实测](admin.md#blog-tags) |
| BLOG-01.19 | 合并去重与回滚 | 功能通过 | [`21b13129d` 实测](admin.md#blog-tags) |

### [BLOG-01 前台](../plans/blog.md#blog-01-20)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| BLOG-01.20 | 公开列表和详情 | 功能通过 | [`1e9768631` 实测](admin.md#blog-visitor) |
| BLOG-01.21 | 独立网页阅读 | 功能通过 | [`fec16149c` 实测](admin.md#blog-bulk-category) |
| BLOG-01.22 | 公开版本隔离 | 功能通过 | [`1e9768631` 实测](admin.md#blog-publication) |
| BLOG-01.23 | 撤稿清搜索与缓存 | 功能通过 | [`d734b8b3d` 实测](admin.md#blog-search) |

### [BLOG-02 B01 · 文章管理](../plans/blog.md#blog-02-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| BLOG-02.01 | 图片封面及权限 | 功能通过 | [`d734b8b3d` 实测](admin.md#blog-search) |
| BLOG-02.02 | 附件下载保护 | 功能通过 | [`d734b8b3d` 实测](admin.md#blog-search) |
| BLOG-02.03 | 历史窗口读取 | 功能通过 | [`c4062f1bf` 实测](admin.md#blog-history) |
| BLOG-02.04 | 历史分页 | 功能通过 | [`ec553d266` 实测](admin.md#blog-history-pages) |
| BLOG-02.05 | 恢复旧版本 | 功能通过 | [`c4062f1bf` 实测](admin.md#blog-history) |
| BLOG-02.06 | 自动保存及冲突保稿 | 功能通过 | [`01873b2e6` 实测](admin.md#blog-autosave) |
| BLOG-02.07 | 软删除与恢复 | 功能通过 | [`766dcf0e2` 实测](admin.md#resource-trash) |
| BLOG-02.08 | 永久删除 | 功能通过 | [`766dcf0e2` 实测](admin.md#resource-trash) |

### [BLOG-02 B02 · 审核中心](../plans/blog.md#blog-02-09)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| BLOG-02.09 | 预约及改期 | 功能通过 | [`1e9768631` 实测](admin.md#blog-schedule) |
| BLOG-02.10 | 取消预约 | 功能通过 | [`1e9768631` 实测](admin.md#blog-schedule) |
| BLOG-02.11 | 双副本到期发布 | 功能通过 | [`1e9768631` 实测](admin.md#blog-schedule) |
| BLOG-02.12 | 通知不重复 | 功能通过 | [`d734b8b3d` 实测](admin.md#blog-search) |

### [BLOG-03 B03 · 评论管理](../plans/blog.md#blog-03-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| BLOG-03.01 | 评论和回复树 | 功能通过 | [`568289e75` 实测](admin.md#blog-comments) |
| BLOG-03.02 | 举报与处置 | 功能通过 | [`f437d8d18` 实测](admin.md#blog-reports) |
| BLOG-03.03 | 审核及驳回 | 功能通过 | [`568289e75` 实测](admin.md#blog-comments) |
| BLOG-03.04 | 隐藏恢复与公开计数 | 功能通过 | [`568289e75` 实测](admin.md#blog-comments) |

### [BLOG-03 前台](../plans/blog.md#blog-03-05)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| BLOG-03.05 | 收藏 | 功能通过 | [`b900431b7` 实测](admin.md#blog-reactions) |
| BLOG-03.06 | 点赞 | 功能通过 | [`b900431b7` 实测](admin.md#blog-reactions) |
| BLOG-03.07 | 订阅偏好 | 功能通过 | [`bd6cf2468` 实测](admin.md#blog-inbox) |
| BLOG-03.08 | 中文检索与私有隔离 | 功能通过 | [`d734b8b3d` 实测](admin.md#blog-search) |
| BLOG-03.09 | 互动通知幂等 | 功能通过 | [`bd6cf2468` 实测](admin.md#blog-inbox) |

### [BLOG-04 前台](../plans/blog.md#blog-04-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| BLOG-04.01 | 永久链接与404 | 功能通过 | [`f209581cb` 实测](admin.md#blog-permalinks) |
| BLOG-04.02 | 旧址301 | 功能通过 | [`f209581cb` 实测](admin.md#blog-permalinks) |
| BLOG-04.03 | 规范链接 | 功能通过 | [`f209581cb` 实测](admin.md#blog-permalinks) |
| BLOG-04.04 | 结构化数据 | 功能通过 | [`f209581cb` 实测](admin.md#blog-permalinks) |
| BLOG-04.05 | 站点地图 | 功能通过 | [`f209581cb` 实测](admin.md#blog-permalinks) |
| BLOG-04.06 | 订阅源 | 功能通过 | [`f209581cb` 实测](admin.md#blog-permalinks) |
| BLOG-04.07 | 多语替代链接 | 功能通过 | [`f209581cb` 实测](admin.md#blog-permalinks) |
| BLOG-04.08 | 撤稿缓存失效 | 功能通过 | [`f209581cb` 实测](admin.md#blog-permalinks) |

### [BLOG-05 运营](../plans/blog.md#blog-05-01)

| 子项 | 操作 | 状态 | 证据或缺口 |
| --- | --- | --- | --- |
| BLOG-05.01 | 作者文章迁入 | 功能通过 | [`f21ca4cbc` 实测](admin.md#blog-archives) |
| BLOG-05.02 | 媒体引用迁入 | 功能通过 | [`f21ca4cbc` 实测](admin.md#blog-archives) |
| BLOG-05.03 | 历史链接迁入 | 功能通过 | [`f21ca4cbc` 实测](admin.md#blog-archives) |
| BLOG-05.04 | 内容备份 | 功能通过 | [`f21ca4cbc` 实测](admin.md#blog-archives) |
| BLOG-05.05 | 恢复及失败保护 | 功能通过 | [`f21ca4cbc` 实测](admin.md#blog-archives) |
