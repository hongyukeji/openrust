# 博客

按[模块安装步骤](modules.md#installation)执行 `./artisan install:blog`，重新编译、迁移并授权。管理页面为 `/admin/blog-articles`。下文的后台路径相对[会话 API](admin.md#api) 前缀 `/api/admin/v1`。

## 草稿与修订 {#drafts}

作者只能操作自己的草稿。更新第一版时向 `PATCH /blog-articles/7` 提交 `{"title":"新闻","versions":{"7":1}}`。后续操作使用新的[版本号](admin.md#record-version)。

启用博客后执行 `./artisan module:migrate Blog --force` 创建 `blog_article_revisions`。通过后台新增和保存草稿时，同一事务会保存标题、摘要、正文、编辑者和时间。已有文章从下一次保存开始积累历史。详情 `?blocks=1` 按版本从新到旧列出编号、时间和恢复来源，每页最多 20 条。选择“加载更多”可继续查看。API 返回 `next_block_cursor` 时，用它请求同一记录的 `?blocks=1&block_cursor=返回值`。若期间有新版本，后台会重新加载第一页。只有永久删除文章才会同时删除这些修订。

例如，当前版本为 3，在列表点“恢复草稿”，填写来源版本 1。API 可向 `POST /blog-articles/7/actions/restore` 发送 `{"source_revision":1,"versions":{"7":3}}`。恢复成功生成第 4 版，保留第 2、3 版，作者不变。来源必须是本文章已保存的更早版本。当前版本过期返回 409。给角色同时授予 `blog.article.restore` 和 `blog.article.update`，并允许编辑整张表单。已有角色要单独核对新增的动作权限。

### 暂存与恢复文字 {#autosave}

在独立的新建或编辑页修改标题、摘要或正文，停止输入约 900 毫秒后，后台把改过的文字暂存到应用缓存。暂存不提交文章、不增加版本，也不保存分类、附件或标签。若另一位编辑先保存，提交返回 409。等到页面提示文字已暂存，在同一标签页刷新，核对新版本后选择“恢复文字”或“丢弃暂存”。恢复仅填回修改过的字段，确认后仍需保存。保存成功会清除暂存。

暂存最多保留 24 小时。关闭标签页、清空缓存或缓存被淘汰都可能导致无法恢复。看到暂存不可用时请先复制文字。多副本部署需要共享缓存。

### 标签维护与合并 {#tags}

执行 `./artisan module:migrate Blog --force` 后，在 `/admin/blog-tags` 按名称搜索、按启停状态筛选。标识 `slug` 在同一作者内唯一，可以留空，填写时限 80 个小写英文字母、数字、下划线或短横线。说明最多 500 字。新标签默认启用。有关联时不能直接停用或删除，停用项不能再选入草稿。

有 `blog.article.view_any` 和 `blog.article.view` 的标签查看者可在详情查看本人可见的文章数、编号和标题，按页加载。合并还要求 `blog.tag.view_any`、`blog.tag.view`、`blog.tag.update`、`blog.tag.merge` 和 `blog.article.update`。在来源标签上选择“合并标签”，填入已启用的目标编号和版本。

```http
POST /api/admin/v1/blog-tags/7/actions/merge
Content-Type: application/json

{"target_id":8,"target_revision":3,"versions":{"7":2}}
```

成功后来源停用，目标版本递增，已经同时关联两者的文章只保留目标。每篇受影响草稿新增一个修订，已发布标签快照保持原样。版本过期、待审、预约中或有不可修改的引用时，整批回滚。重新启用来源不会自动恢复旧关联。

### 批量移动分类 {#move-category}

先为作者授予 `blog.article.move_category`、`blog.article.update` 和完整表单的读写权限，包括分类、标签等关联的查看权限。在草稿列表勾选文章，从已选记录菜单选择“移动分类”，展开分类树选择目标。

`POST /blog-articles/bulk/move_category`

```json
{"ids":[7,9],"versions":{"7":3,"9":1},"category_id":12}
```

两篇文章各增加一个版本，保留原作者、标签、引用和正文。版本冲突或待审返回 409，其他作者的草稿返回 404，无效目标分类返回 422。任意一篇失败，整批回滚。

## 送审与发布 {#review}

作者需要完整表单编辑权限、`blog.article.update` 和 `blog.article.submit`。保存后向 `POST /blog-articles/7/actions/submit` 提交 `{"versions":{"7":3}}`，送审正文保存在当次修订中。待审期间不能改稿、恢复历史或删除。

向审核人授予 `blog.review.view_any`、`blog.review.view` 和 `blog.review.reject`。通过 `GET /blog-reviews` 和 `GET /blog-reviews/81` 查看送审记录，作者不能审核自己的稿件。退回时向 `POST /blog-reviews/81/actions/reject` 发送 `{"versions":{"81":1},"reason":"请复核末段"}`，使用审核记录编号和 `review_version`。批量退回用 `POST /blog-reviews/bulk/reject`，另传 `ids` 和所有对应版本，任一项失败则整批回滚。作者在草稿详情查看退回原因，修改并保存后才能重提。

发布与撤稿分别授权 `blog.review.publish` 和 `blog.review.withdraw`。向 `POST /blog-reviews/81/actions/publish` 提交 `{"versions":{"81":1}}` 发布待审修订。撤稿时使用最新 `review_version` 请求 `POST /blog-reviews/81/actions/withdraw`。批量操作按审核记录编号传入对应版本，任一冲突整批取消。删除已发布文章前先撤稿。

## 预约与通知 {#schedule}

授予 `blog.review.schedule` 和 `blog.review.publish` 后，在审核详情中选择「预约或改期」。对 `POST /blog-reviews/81/actions/schedule` 提交 `{"versions":{"81":1},"publish_at":"2030-04-19T07:30:00Z"}`。提交未来的 UTC 时间。改期使用最新审核版本。授予 `blog.review.cancel` 的编辑可向同一记录的 `actions/cancel` 提交版本，回到待审。预约期间作者不能改稿，访客继续看到上个正式版本。

部署时执行 `./artisan module:migrate Blog --force`，每分钟运行 `./artisan schedule:run`。`blog.publish` 复核原审核人的账号、发布权限、记录范围和版本。权限不足时保留预约并报错，恢复权限后下一轮会再次尝试。要阻止后续发布请取消预约。模块可使用 `openrust_admin::ScheduledAction` 的 `capture` 和 `execute` 复用无参数、带版本的非编辑动作。预约上下文只存入服务端受保护字段，禁止从请求读取。

退回、发布或撤稿时，送审人收到一条 `blog.review` 站内信。只列出文章和版本编号，审核意见在有权查看的详情中读取。审核动作和消息在同一数据库事务中提交，预约、改期和重复执行不额外发信。

退回、发布或撤稿也可以[交给 Worker](admin.md#queued-actions)。使用审核人会话，向 `POST /blog-reviews/bulk/reject/batches` 提交 `{"ids":[81,82],"versions":{"81":1,"82":1},"reason":"请补充来源"}`。发布和撤稿将 `reject` 换成 `publish`、`withdraw` 并省略 `reason`。编号和版本来自送审记录。任一篇已被处理或超出审核范围，整批不生效。作者按篇收到审核消息，提交人按批次收到回执。

## 访客网页与只读 API {#public}

只读 API 默认关闭。设置 `BLOG_PUBLIC_API=true` 并刷新配置缓存即可开启。运行 `./artisan vendor:publish --tag=blog-config` 可定制 `blog.public_api`，不影响访客网页和后台审核。

v1 列表与详情按客户端共用额度，最多可连续请求 60 次，每秒恢复 1 次。框架按已识别的用户 ID 计数，访客按客户端 IP 计数。收到 429 时，请按 `Retry-After` 等待后重试。博客网页、CMS 和管理接口不占用此额度。多副本要共用默认缓存存储和键前缀。

访客可访问 `/blog`、`/blog/7`，默认 API 前缀下可请求 `/api/v1/articles?page=1`、`/api/v1/articles/7`。每页展示 20 篇摘要。改稿和重新送审期间保留当前公开版本，发布替换稿后原版本归档。撤稿后从列表移除，网页和 API 详情都返回 404。公开响应使用 `no-store`，不含审核意见、账号编号或私有附件。

送审时记录分类和标签名称。编辑可用 `?blocks=1` 检查送审时的名称。公开列表和详情返回可为空的 `category` 及名称数组 `tags`。之后改名不会影响已送审或已发布的文章。如需上线新名称，请保存新版本并重新送审。

### 永久链接、译文和订阅源 {#permalinks}

在 `.env` 中将 `APP_URL` 设为站点的公开地址。已发布文章使用 `/blog/7` 这样的固定地址。改标题不会更改地址。详情页通过 [Head](head.md) 输出规范链接和 `BlogPosting` 结构化数据，忽略搜索、语言与评论定位参数。

如需保留旧短名或关联已翻译的文章，可在 `.env` 中设置以下两项。更改后刷新配置缓存并重启常驻进程。

```dotenv
BLOG_ALIASES='{"first-post":7}'
BLOG_TRANSLATIONS='[{"en":7,"zh-Hans":8}]'
```

- 文章 7 公开时，`/blog/first-post` 以 301 跳转到 `/blog/7`。短名最长 160 个字符，可用英文字母、数字、连字符和下划线，至少含一个字母。不能指定外部 URL。
- 每组用 2～64 个规范语言标签指向不同文章，每篇只能出现一次。至少两篇公开时，页面才会为本组公开版本互相输出 `hreflang`，含当前页。需自行撰写并分别发布译文。
- 将 `/blog/sitemap.xml` 提交给搜索引擎。超过 1,000 篇时返回索引，每页 1,000 篇，最多 50,000 页。RSS 2.0 订阅地址为 `/blog/feed.xml`，包含最近发布的 20 篇文章及可用摘要。

这些入口直接读取已发布修订并返回 `Cache-Control: no-store`。撤稿后原地址和旧短名均返回 404，站点地图、译文链接和订阅源也移除该文章。外部阅读器已下载的副本无法撤回。

### 搜索已发布文章 {#search}

在 `/blog` 输入关键词，或请求 `/blog?search=相机&page=1`。启用公开 API 后，`/api/v1/articles?search=相机&page=1` 使用相同的筛选和分页。搜索标题、摘要和正文中的连续文字，按发布时间倒序排列。空白关键词清除筛选，`%` 和 `_` 按字面匹配。超过 100 个字符或传入数组返回 422。

查询使用主库中当前公开的修订，列表只返回摘要字段。未发布的改稿不会进入结果，撤稿后再次请求即不可见。无需单独建索引服务。大站点应按实际语料和并发量评估子串查询成本。

### 收藏与点赞 {#reactions}

启用博客后运行 `./artisan module:migrate Blog --force` 创建 `blog_reactions`。已用应用默认会话登录的读者可以在文章页收藏、点赞或取消，访客只看到点赞总数。访问 `/blog/reading/bookmarks` 可分页查看和搜索自己的收藏。撤稿后文章从收藏列表消失。

自定义网页可向 `POST /blog/7/reactions` 提交带 CSRF 令牌的表单。`kind` 用 `bookmark` 或 `like`，`enabled` 用 `1` 添加、`0` 取消。账号取自会话。重复请求不切换状态，成功返回 303 并跳转到文章，未公开的文章返回 404。该网页功能不依赖只读 API。

### 评论与回复 {#comments}

运行 `./artisan module:migrate Blog --force` 创建 `blog_comments`。登录读者可在公开文章页评论或回复。提交的文字先进入待审核列表。每条最多 4000 个字符，回复树最多 16 层。访客只能看到已通过且上级均可见的评论，每页 30 条。隐藏上级会同时隐藏下级并更新公开计数。恢复上级时，单独隐藏的下级仍不可见。

在后台打开 `/admin/blog-comments`，按文章、用户或状态筛选。授予 `blog.comment.view_any` 和所需的 `view`、`approve`、`reject`、`reply`、`hide`、`show_comment` 权限，均使用 `blog.comment.` 前缀。驳回须填写理由。后台回复也要审核，不能自行通过或驳回自己的评论。

自定义表单向 `POST /blog/7/comments` 提交 CSRF 令牌、`content` 及 32 位英文字母与数字组成的 `request_id`。回复再传 `parent_id`。同一账号在同一文章重试时复用原标识，不区分大小写。换内容或父评论复用标识会返回 409。

### 处理评论举报 {#reports}

执行 `./artisan module:migrate Blog --force` 创建 `blog_comment_reports`。登录读者可举报他人可见的评论。理由限 500 个字符。同一账号对同一评论只保留首次举报，重复提交不会重开已结案的记录。

在 `/admin/blog-comment-reports` 查看举报。举报人和评论作者看不到这条举报。给审核员授予 `blog.report.view_any`、`blog.report.view`、`blog.comment.view_any` 和 `blog.comment.view`，再按需授予 `blog.report.dismiss`（驳回）或 `blog.report.uphold` 与 `blog.comment.hide`（采纳并隐藏）。处置时填写说明。采纳会隐藏评论及其子回复，驳回不改变评论。

### 订阅回复和查看通知 {#notifications}

登录后在文章页选择“订阅”。这篇文章下有人直接回复你，或你是文章作者且有新评论时，评论首次通过审核会发一条站内通知。两种身份重合只通知一次。自己的发言、隐藏后恢复的内容不触发新提醒。选择“取消订阅”停止后续提醒。

访问 `/blog/reading/notifications` 查看自己的通知并标为已读。这里仅显示文章和评论编号。点击链接可定位到评论所在页，已隐藏或撤稿的内容返回 404。读者不需要后台访问权限。具备后台权限时，两处共享已读状态。

## 备份文章和迁入草稿 {#archive}

在可信的命令行环境中操作。先迁移模块，再把作者 1 的编号为 7 的文章备份到私有目录中的新文件。最后一条命令演示如何在已有相同关联数据的目标站恢复。

```sh
./artisan module:migrate Blog --force
./artisan blog:backup 7 /private/backups/7.json --author=1
./artisan blog:import /private/backups/7.json --author=1
```

备份保存当前文字、参考资料及分类、标签、封面和附件的关联编号。文件大小上限为 2 MiB，已有文件不会被覆盖。私有文件本体需另行备份。跨站时先在目标站准备分类、标签和媒体，并核对或替换 `draft` 内的编号。以下示例将来源作者 72 映射到本站账号 1。

```json
{
  "version": 1,
  "author": 72,
  "slug": "previous-post",
  "draft": {
    "title": "First post",
    "content": "Hello",
    "cover_id": 1,
    "attachment_ids": [2]
  }
}
```

```sh
./artisan blog:import /private/backups/previous.json --author=1 --from-author=72
```

- `--author` 必填。目标账号需有后台访问和文章列表权限，备份另需查看、导出以及读取各关联的权限，迁入另需导入、创建和所用关联的权限。默认要求文件作者与目标账号相同。仅在明确映射时传入 `--from-author`。
- `slug` 使用[旧短名](#permalinks)的规则，迁入时字母限小写。原稿没有旧短名时备份使用 `article-7` 这样的默认值。先检查目标站的短名和 `BLOG_ALIASES`。重复迁入、回收站占用短名、附件不属于目标作者或子项无效时，迁入失败且不写入半篇稿件。
- 每次成功迁入都会新增一篇草稿及首版修订，保留现有数据。核对并送审后，旧地址才会 301 跳转。迁入范围不含历史修订、审核记录、评论和账号凭据。
