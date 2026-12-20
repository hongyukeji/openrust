# 博客业务模块计划

2026-12-19 已开工。[并发编辑](../audits/admin.md#module-versions)已在三库通过。`modules/blog` 已有 `blog-articles` 本人草稿管理与[修订及恢复](../audits/admin.md#blog-history)，[跨作者送审](../audits/admin.md#blog-submission)、[批量审核和人工重试](../audits/admin.md#review-retry)、[定时发布及撤稿](../audits/admin.md#blog-schedule)、[访客 API](../audits/admin.md#blog-visitor)与[审核通知](../audits/admin.md#blog-notices)已验。按[统一模块结构](admin.md#目录和装配)与[Ghost 和 WordPress 对照](admin-product.md#benchmarks)重构，BLOG-01～05 均需真实验收。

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
