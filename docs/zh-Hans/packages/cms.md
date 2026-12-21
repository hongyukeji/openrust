# CMS 模型、草稿与栏目

启用 `cms` 可以在后台定义内容模型、维护栏目、编写并审核草稿。按需开启已发布内容的只读接口。需要新闻列表或单页时，可单独[开启网页](#site)。

## 安装 {#installation}

按[模块安装步骤](modules.md#installation)执行 `./artisan install:cms`，重编并迁移。需要内置界面时再安装 Admin。进入 `/admin/cms-sections`。已有应用可用 `./artisan module:migrate Cms --force` 运行该模块的迁移。通过[会话接口](admin.md#api)访问时，以下路径相对 `/api/admin/v1`。

## 定义内容模型 {#models}

进入 `/admin/cms-models`，或向 `POST /cms-models` 提交以下内容。按需授予 `cms.model.view_any`、`cms.model.view`、`cms.model.create` 和 `cms.model.update`。每个账号只能管理自己的模型。定义模型时不会为每种内容单独建表。

```json
{
  "handle": "news",
  "title": "News",
  "attributes": [
    {"handle": "title", "label": "Title", "kind": "text"},
    {"handle": "weight", "label": "Weight", "kind": "integer"},
    {"handle": "starts", "label": "Starts", "kind": "datetime"}
  ]
}
```

同一账号内的模型标识、同一模型内的字段标识分别唯一。标识以小写英文字母开头，只能用小写英文字母、数字和下划线，最多 48 个字符。不能使用 `id`、`owner_id`、`revision` 等保留键。每个模型最多添加 100 个字段，支持文本 `text`、整数 `integer`、日期时间 `datetime` 和[已登记的自定义类型](#custom-fields)。

用 `GET /cms-models/7` 读取有序字段。向 `PATCH /cms-models/7` 发送 `{"title":"Updates","versions":{"7":1}}` 可更改模型名称，请换成实际编号和当前版本。省略 `attributes` 保留所有字段。调整顺序、修改显示名称或追加字段时，提交完整数组并保留已有字段的编号。保存后不能修改标识、改型、删除字段或模型。422 标明输入错误，409 时先刷新再编辑。

## 注册自定义字段 {#custom-fields}

运行 `./artisan module:migrate Cms --force`。在宿主 Provider 的 `boot` 方法登记类型。每个应用有独立的注册表。以下示例只接受六位半角数字，公开摘要仅显示最后两位。

```rust
fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
    Box::pin(async move {
        use module_cms::extensions::{FieldType, Registry};

        struct Ticket;
        impl FieldType for Ticket {
            fn validate(&self, value: &str) -> bool {
                value.len() == 6 && value.bytes().all(|b| b.is_ascii_digit())
            }

            fn public_value(&self, value: &str) -> Option<String> {
                Some(format!("****{}", value.get(4..)?))
            }
        }

        app.make::<Registry>().await?.register_field("ticket", Ticket)?;
        Ok(())
    })
}
```

在模型编辑器中选择「自定义」，字段标识填 `serial`，自定义类型标识填 `ticket`。对应的 `attributes` 行为 `{"handle":"serial","label":"Ticket","kind":"custom","extension":"ticket"}`。草稿填写 `{"handle":"serial","field_value":"123456"}`。值不合法时返回 422。审核发布后，公开接口的 `data.fields.serial` 为 `****56`，请按纯文本显示。

类型标识以小写英文字母开头，仅含小写英文字母、数字或下划线，最长 32 个字符。不能使用内置类型名。版式会直接使用原值，自定义字段不能占用 `email`、`phone`、`address`、`location`、`opens_at`、`closes_at` 或 `public_spec_` 前缀。重复登记会失败。覆盖已有类型使用 `replace_field`。回调应避免副作用。省略 `public_value` 时字段保持私有。摘要最多 4000 个字符，不能包含 NUL。

修改 Provider 后重新编译并重启所有进程。移除登记会隐藏摘要，并阻止保存该模型的草稿，原值保留。重新登记相同标识后恢复已审核的摘要。要更改摘要，请另存草稿并重新审核发布。

## 草稿钩子与修订事件 {#draft-hooks}

从 `module_cms::extensions` 导入 `Registry`、`DraftHook`、`DraftField`、`Draft` 和 `RevisionSaved`。在 [Provider](#custom-fields) 中用 `app.make::<Registry>().await?.register_hook("editorial", 10, policy)?` 登记实现了 `DraftHook` 的对象。标识必须唯一。顺序值小的先执行，值相同时按标识升序执行。

- `normalize(&self, editor_id: i64, field: DraftField, value: &mut String)` 只处理提交的标题或正文。通过 `DraftField::Title` 和 `DraftField::Content` 区分字段。处理后的文本仍需通过表单校验。
- `validate(&self, draft: &Draft<'_>)` 在同一事务内核对整份修订的标题、正文、编号、编辑者、版本和恢复来源。局部更新也会检查保留的文本。两种方法均返回 `Result<(), openrust::http::HttpError>`。遇到错误即停止，已写入的行随事务回滚。不要在钩子中调用外部服务。

新建、更新、恢复和送审在提交后派发 `openrust::event::Event<RevisionSaved>`。载荷只含 `entry_id`、`revision`、`editor_id` 和 `restored_from`。使用[队列监听器](../digging-deeper/events.md)，为业务表的内容编号与修订号建立联合唯一约束。消费者可能在落库后、确认前退出，重试时应复用相同标识。监听失败不会撤销已提交内容。提交与入队之间若进程退出，需按修订记录对账补处理。

## 配置字段规则 {#rules}

在模型的字段行中设置规则，或向 `POST /cms-models` 发送以下定义。正文和标题另外填写。

```json
{
  "handle": "brief",
  "title": "Brief",
  "attributes": [
    {"handle": "headline", "label": "Headline", "kind": "text", "is_required": true, "max_length": 3},
    {"handle": "source", "label": "Source", "kind": "text", "required_with": "rank"},
    {"handle": "rank", "label": "Rank", "kind": "integer"}
  ]
}
```

- `is_required` 要求每份草稿都提供这个字段。`max_length` 仅限文本，按 Unicode 字符计数，取值为 1 到 4000。
- `required_with` 填同一模型中另一个字段的标识。只要填写了 `rank`，包括字符串 `"0"`，就必须提供 `source`。该选项与无条件必填互斥。
- 保存模型时传入 `attributes` 会整组更新，请一并提交要保留的规则。收紧规则不会改写已存修订。下一次保存草稿时会按新规则验证全部值，即使只改了标题。

缺少整行时，`errors.attributes` 会列出要补的字段标识。文本过长时，`errors["attributes.1.field_value"]` 这类路径指向具体行。修正后可以继续用原版本提交。

## 保存内容草稿 {#drafts}

打开 `/admin/cms-entries`，选择自己的内容模型并填写标题和正文。每个账号只能管理自己的草稿。按需授予 `cms.entry.view_any`、`cms.entry.view`、`cms.entry.create` 和 `cms.entry.update`。选择模型时还需要 `cms.model.view_any`。将示例中的 7 换成上方模型的实际 ID，向 `POST /cms-entries` 提交。

```json
{
  "model_id": 7,
  "title": "Updates",
  "content": "Newsroom",
  "attributes": [
    {"handle": "weight", "field_value": "3"},
    {"handle": "starts", "field_value": "2026-12-20T23:00:00Z"}
  ]
}
```

每行使用模型中的字段标识，值按字符串提交。整数须在 64 位有符号范围内，时间使用精确到秒的 UTC 格式。未定义的标识、重复行或类型错误返回 422，例如 `errors["attributes.0.field_value"]` 指向第一行的值。

草稿保存后不能更换模型。假设草稿 ID 为 12，当前版本为 1，向 `PATCH /cms-entries/12` 提交 `{"content":"Revised","versions":{"12":1}}`。省略 `attributes` 时保留原值，传入数组时按整组替换，保留的行带上原 ID。遇到 409 请重新读取并比对改动。

每次保存都记录当时的模型定义和字段值。使用 `GET /cms-entries/12?blocks=1` 查看最近 20 次草稿版本和对应的模型版本。保存草稿不会公开内容。

## 关联栏目和其他内容 {#relations}

在草稿编辑器中可选择一个栏目和一篇关联内容。例如，案例可以引用一篇产品介绍。选择器只显示当前账号有权查看的记录。栏目需要 `cms.section.view_any`，内容需要 `cms.entry.view_any`。

假设案例 12 当前为第 2 版，栏目编号为 4，产品介绍编号为 9。向 `PATCH /cms-entries/12` 提交以下内容。

```json
{"section_id":4,"related_id":9,"versions":{"12":2}}
```

通过 `GET /cms-entries/12` 读取编号和 `related` 中的名称。通过 `GET /cms-entries?related[related_id]=9` 反查引用该产品的内容，通过 `GET /cms-entries?related[section_id]=4` 查看该栏目下的草稿。

省略关联字段会保留原值，显式传入 `null` 可解除。内容不能直接或间接引用自身。删除仍有关联内容的栏目会返回 409，请先移出内容。

## 恢复草稿 {#restore}

草稿可通过 `attachment_ids` 选择最多 8 个自己的私有附件。快照只记录媒体编号。若文件已经解除引用并删除，恢复会失败。请另行备份私有文件。

打开已保存的草稿，先保存或放弃未提交的修改，再点「恢复草稿」并输入同一篇草稿较早的版本号。除草稿读写权限外，还需 `cms.entry.restore`、`cms.model.view_any`、`cms.section.view_any`、`cms.entry.view_any` 和 `admin.media.view`。

例如，将草稿 12 的第 1 版恢复为第 3 版，提交时当前版本为 2。

```http
POST /cms-entries/12/actions/restore
Content-Type: application/json

{"source_revision":1,"versions":{"12":2}}
```

恢复会按当前模型重新校验标题、正文和字段，重新检查栏目、关联内容及附件。成功后新增修订，时间线中的 `← #1` 表示来源。旧版本保持不变。缺少授权返回 403，来源不属于当前账号及草稿的历史版本返回 404，版本冲突或快照不完整返回 409，引用失效或校验失败返回 422。

## 审核与发布 {#review}

作者在草稿列表点「提交审核」。每次送审都会保存一份新修订。一篇内容同时只能有一个待审核版本，等待期间可以继续改稿。审核人打开 `/admin/cms-reviews` 查看送审时的标题和正文，可填写理由退回，或直接发布。作者在草稿详情查看结果，修改后重新提交。审核人不能审核自己的稿件。

在草稿编辑权限基础上，作者还需 `cms.entry.submit`，并能查看模型、栏目、关联内容和媒体。审核人需要 `cms.review.view_any`、`cms.review.view`，按职责授予 `cms.review.reject`、`cms.review.publish` 和 `cms.review.withdraw`。审核列表包含其他作者的送审记录，请只授权可信审核人。

例如，草稿 12 的当前版本为 3。先送审，再从审核列表读取审核记录的 `id` 和 `review_version`。示例假定它们是 25 和 1。发布和退回只选一个。退回需提供 1 至 500 个字符的理由。撤稿使用最新审核版本。版本冲突返回 409，请刷新后重新核对。

| HTTP | JSON |
| --- | --- |
| `POST /cms-entries/12/actions/submit` | `{"versions":{"12":3}}` |
| `GET /cms-reviews` | — |
| `POST /cms-reviews/25/actions/reject` | `{"versions":{"25":1},"reason":"Check the date"}` |
| `POST /cms-reviews/25/actions/publish` | `{"versions":{"25":1}}` |
| `POST /cms-reviews/25/actions/withdraw` | `{"versions":{"25":2}}` |

默认关闭公开接口。显式设置 `CMS_PUBLIC_API=true`，使用配置缓存时重新运行 `./artisan config:cache` 并重启常驻进程。访客通过 `GET /api/v1/cms/entries/12` 读取 `data` 中的 `id`、`revision`、`title`、`content` 和 `published_at`。请按纯文本展示正文。改稿或再次送审期间仍返回上次发布的版本，下一次发布会替换它。未发布或已撤稿返回 404。[招聘版式](#jobs)另提供公开的 `job` 对象。[已审核的字段摘要](#custom-fields)位于 `data.fields`。其他自定义字段、附件、作者和审核信息保持私有。

v1 内容详情按已识别的用户 ID 或访客 IP 独立限流，最多可连续请求 60 次，每秒恢复 1 次。收到 429 时，请按 `Retry-After` 等待后重试。网站、博客和管理接口不占用此额度。多副本要共用默认缓存存储和键前缀。

## 创建和发布译文 {#languages}

创建原稿时选定 `content_locale`，可选 `zh-Hans`、`zh-Hant` 或 `en`。不分语言的内容可留空。语言和原稿关联在创建后固定。内容语言与网站界面语言分别设置。

为同一作者的英文原稿 12 创建简中译文时，在同一模型下新建草稿，选择「译自」并填写译文。以下为管理接口 `POST /cms-entries` 示例，请替换模型和原稿编号。

```json
{"model_id":3,"translation_of":12,"content_locale":"zh-Hans","title":"发布说明","content":"本次更新内容","url_slug":"release-cn"}
```

单页译文要填写独立的 `page_slug`。每种语言只能有一份译文，新增译文时始终选择原稿。每份内容分别[审核](#review)、[预约](#schedule)、[恢复](#restore)和撤稿。详情页只链接当前公开的语言版本，缺译时不展示草稿。撤下原稿后，其他已发布的译文仍能直接访问。

## 通过公开 API 读取内容 {#reader}

启用 [CMS_PUBLIC_API](#review) 后可独立提供内容，无需启用网页。以下请求按栏目、语言和当前短名读取已发布摘要，筛选条件均可省略。

```http
GET /api/v1/cms/entries?section=4&content_locale=zh-Hans&slug=release-cn&page=1
```

`data` 每页最多 20 项，按发布时间和编号倒序排列。`meta` 包含 `page`、`per_page`、`total`、`total_pages`。用列表中的编号请求 `GET /api/v1/cms/entries/12`。有语言的内容另返回 `locale` 和 `translations`，每项包含可访问的编号与语言。筛选请用 `content_locale`，`locale` 留给界面语言。

前端用纯文本显示标题和正文。筛选无效时修正参数再请求，撤稿后详情返回 404，应移除旧内容并重新加载列表。跨站客户端使用不带凭据的 GET，按[跨域配置](../the-basics/routing.md)允许前端来源。

## 定时发布 {#schedule}

在「内容审核」中选择预约或改期。预约人同时需要 `cms.review.schedule` 和 `cms.review.publish`，取消需要 `cms.review.cancel`。预约期间作者可以编辑草稿，不能再次送审。取消后该版本回到待审核状态。

提交未来的 UTC 整秒时间。改期沿用同一接口，每次操作都使用最新的 `review_version`。例如下列请求先预约审核记录 25，再取消。

| HTTP | JSON |
| --- | --- |
| `POST /cms-reviews/25/actions/schedule` | `{"versions":{"25":1},"publish_at":"2099-04-05T12:22:00Z"}` |
| `POST /cms-reviews/25/actions/cancel` | `{"versions":{"25":2}}` |

部署时先运行应用和 CMS 迁移，确保审核、队列及通知表可用。每分钟运行一次 `./artisan schedule:run`。使用数据库队列时设置 `QUEUE_CONNECTION=database`，并在另一进程持续运行下列命令。Web、调度器和 Worker 使用相同代码、配置及共享数据库。更新后重启常驻进程。

```sh
./artisan queue:work database --memory=256
```

到期后，调度器把审核编号和版本交给队列。Worker 重新核对预约人的权限、状态和时间。改期或取消后旧任务失效。成功发布和作者的站内通知一起提交。队列丢失任务时，后续调度仍可从数据库发现预约。若持续处于预约状态，请核对审核权限、调度日志、队列和通知表。

## 发布新闻和单页 {#site}

迁移后在 `.env` 中设置 `CMS_WEB=true`。网页和 `CMS_PUBLIC_API` 默认关闭，可分别启用。如果应用已发布 `config/cms.rs`，请先核对是否读取 `web` 开关。使用配置缓存时重新运行 `./artisan config:cache`，然后重启常驻进程。

- **新闻** 创建草稿时留空 `page_slug`，选择栏目并[提交审核](#review)。发布后访问 `/cms`、`/cms/sections/4` 和 `/cms/entries/12`，将 4、12 换成实际栏目和内容编号。每页 20 条，按发布时间倒序，使用 `?page=2` 翻页。无公开新闻的栏目返回 404。
- **单页** 创建草稿时填写 `"page_slug":"about-us"`，发布后访问 `/cms/pages/about-us`。单页不进新闻列表。标识全站唯一，最多 80 个字符，使用小写英文字母、数字和分段间的单个连字符。保存后不能更改标识或在新闻与单页间转换。重复标识返回 422，并发写入冲突可能返回 409。
- **栏目版式** 在栏目中选择列表（默认）或卡片。通过接口修改时传入 `{"layout":"cards","versions":{"4":1}}`，替换编号和版本。仅接受 `list`、`cards` 两个版式名，不能提交模板路径。草稿换栏目后，访客仍看到上次发布的版本。待审、预约或在线修订引用的栏目不能删除。早于栏目快照迁移的内容需要新建修订再发布，才会出现在对应栏目。

网页仅展示已发布修订，正文按纯文本转义。宿主可在 `resources/views/vendor/cms/page.blade.html` 单独覆盖单页，例如写入以下内容。移除覆盖后恢复内置视图。列表、卡片和新闻详情分别使用 `index.blade.html`、`cards.blade.html` 和 `article.blade.html`。

```html
<main>Host override {{ $title }}</main>
```

## 在单页复用图文区块 {#blocks}

运行 `./artisan module:migrate Cms --force` 后，在内容编辑器按展示顺序添加「页面区块」，或向 `POST /cms-entries` 提交以下内容。把模型编号换成自己的模型，把 `42` 换成自己已发布的非单页内容编号。每页最多 100 块，`heading` 最多 160 字符，`text` 最多 4,000 字符。

```json
{
  "model_id": 3,
  "page_slug": "highlights",
  "title": "Highlights",
  "content": "New releases",
  "page_blocks": [
    {"block_kind": "heading", "block_input": "Collection"},
    {"block_kind": "feature", "block_input": "42"},
    {"block_kind": "text", "block_input": "Available this week"}
  ]
}
```

审核发布后，打开 `/cms/pages/highlights`。多个页面可复用同一个 `feature`。卡片显示来源当前公开版本的标题、正文前 320 个字符和最多两张图库图片。保存来源草稿不会改变卡片。重新发布后卡片随之更新，撤稿或到期后自动隐藏。单页不能引用其他单页或自己。错误的引用会阻止保存或发布。启用[公开 API](#reader) 后，详情的 `data.blocks` 只包含可展示的区块，没有可用区块时省略该字段。

要增加一种区块，在宿主 Provider 的 `boot` 方法登记。下面的示例只接受一个内部编号，公开页面显示等级。

```rust
fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
    Box::pin(async move {
        use module_cms::extensions::{BlockType, Registry};

        struct Badge;
        impl BlockType for Badge {
            fn project(&self, input: &str) -> Option<String> {
                (input == "private-42").then(|| "Gold tier".to_owned())
            }
        }

        app.make::<Registry>().await?.register_block("badge", Badge)?;
        Ok(())
    })
}
```

使用 `{"block_kind":"badge","block_input":"private-42"}`。类型命名遵循[自定义字段](#custom-fields)的标识规则，保留 `heading`、`text`、`feature`。覆盖已有登记用 `replace_block`。在保存事务中调用 `project`，请避免外部副作用。返回 `None`、空白、含尖括号或控制字符的字符串、超过 4,000 字符的结果都会使保存失败。公开端只读取审核通过的摘要，按纯文本呈现。撤销登记并重编、重启后，该类型在公开端隐藏，草稿参数仍保留。

### 调整顺序并预览草稿 {#page-preview}

在内容编辑器中拖动区块左侧的手柄，或聚焦手柄，按空格拿起区块，用方向键移动，再按空格放下。窄屏可用上移、下移按钮。保存后重新打开检查顺序。接口更新时提交完整的 `page_blocks` 数组，已有行保留 `id`，新行省略 `id`。其他人已修改内容时会返回 409，请重新读取最新版本后再保存。

[启用网站](#site)后，先保存草稿，再打开单页详情。复制「预览地址」中的路径，在当前浏览器的同一站点打开。独立客户端从 `GET /cms-entries/{id}?blocks=1` 的 `blocks` 中读取该文本。预览使用当前主题和已保存的修订，引用卡片只显示已发布内容。预览只对仍有查看权限的作者开放，五分钟内有效。修订变更后请重新获取地址。

## 在单页投放定时横幅 {#placements}

运行 `./artisan module:migrate Cms --force`。打开「广告位」，从自己的媒体中勾选授权公开的图片。每张横幅都要填写已选图片编号、替代文字、站内路径或 HTTPS 地址和 UTC 起止时间。也可以用后台会话向 `POST /cms-placements` 提交以下内容。把两处 15 换成自己的媒体编号。

```json
{
  "handle": "hero",
  "title": "Highlights",
  "visible": true,
  "image_ids": [15],
  "banners": [
    {
      "image_id": 15,
      "alt_text": "Spring collection",
      "destination": "/cms/pages/spring",
      "starts_at": "2027-03-01T00:00:00Z",
      "ends_at": "2027-04-01T00:00:00Z"
    }
  ]
}
```

在同一作者的单页区块中加入 `{"block_kind":"placement","block_input":"hero"}`，提交审核并发布。标识在作者名下唯一，创建后不能修改。只给可信运营人员分配相应的 `cms.placement.*` 权限。修改广告位后，所有引用它的页面从下次请求起采用新内容，无须再次审核单页。

每个位置最多按编辑顺序投放十张横幅，精确到秒，包含开始时间，不含结束时间。关闭投放或到期后，图片地址也拒绝新请求。页面只提供缩放后的 PNG。空位置自动隐藏，单张显示为图片链接，多张可用方向键切换和按钮暂停。鼠标移入或焦点进入时停止播放。开启减少动态效果后默认暂停，禁用脚本仍可阅读所有有效链接。

## 收集留言、咨询和报名 {#forms}

运行 `./artisan module:migrate Cms --force`，启用 `CMS_WEB=true`。创建访客专用模型，添加标识为 `note` 的必填文本字段。在「访客表单」里选择该模型和「在线留言」。也可以用有权限的后台会话向 `POST /cms-forms` 提交以下内容，把 8 换成模型编号。

```json
{
  "title": "Feedback",
  "model_id": 8,
  "kind": "message",
  "visible": true
}
```

用返回的表单编号打开 `/cms/forms/{id}`。页面向同一地址提交会话 CSRF 令牌、表单版本、回执令牌和 `answers[note]` 等字段。使用 HTTPS，避免共享缓存。每张表单的同一回执令牌只受理一次，提交入口每分钟限制十次请求，回执不回显答案。只向访客开放确实需要填写的字段。

| 用途 | 设置与行为 |
|---|---|
| `message` 留言、`custom` 自定义 | 开放提交时，每次保存都会固定字段名称、类型、长度和联动必填规则。修改模型后重新保存开放的表单即可发布。历史收件保留提交时的定义。 |
| `inquiry` 产品咨询 | 把 `product_id` 设为本人已发布的产品。提交时重新核对来源，产品撤稿后停止接收新咨询。 |
| `signup` 报名 | 设置正整数名额 `capacity` 和 UTC 截止时间 `deadline`，如 `2027-03-01T00:00:00Z`。额满或到达截止时刻即停止接收，增加名额会保留原有报名。 |

用途创建后不能修改。旧版本和重复回执返回 409。版本过期时刷新页面再填写。网络中断后请先核实原单是否入库。回执仅防止同一次请求重复入库，同一个人仍可另填新表。

给运营人员分配相应的 `cms.form.*` 和 `cms.submission.*` 权限。「表单收件箱」列表不展示答案，打开详情或请求 `GET /cms-submissions/{id}?blocks=1` 才能读取。只有所有者能分派咨询。选择同部门、账号有效且有收件箱权限的客服。分派与站内信一起提交，通知失败后可在原单重新分派，客服调离该部门后失去读取权限。

## 切换网站主题 {#themes}

完成模块迁移并[启用公开网页](#site)后，在「网站主题」中选择「切换主题」。刊物主题使用单栏新闻列表，工作室主题使用响应式网格。切换也会更新单页和新闻详情。

调用管理接口时，先通过 `GET /cms-themes/1` 获取当前版本号，再向 `POST /cms-themes/1/actions/activate` 提交以下内容。将版本值 1 替换为读取到的版本号。

```json
{"theme":"studio","versions":{"1":1}}
```

仅向站点管理员授予 `cms.theme.activate`。切回刊物时，使用最新版本号和 `journal`。无权操作返回 403。版本冲突返回 409，刷新后重试。返回 422 时原主题仍生效，请检查主题名称和模板能否正常渲染。

如需定制工作室主题，在 `resources/views/vendor/cms/themes/studio.blade.html` 中提供独立的样式块。自定义页面需保留 `cms::head` 引用。切换前把模板部署到每个实例，使用预编译视图时同步重建。下次网页请求会从数据库读取当前主题。

## 备份与恢复 CMS 站点 {#site-recovery}

在应用暂停写入、后台任务暂停的窗口，备份数据库、私有文件磁盘、站点配置和主题覆盖。应用加密密钥由部署的密钥管理设施保存。数据库备份包含媒体引用，引用的文件存放在实际配置的私有磁盘。

1. 恢复到空数据库和独立应用实例。使用与备份对应的应用版本和数据库引擎。按引擎选用 SQLite 自带的备份工具、`mysqldump` 与 `mysql`、或 `pg_dump` 与 `pg_restore`。恢复前先核对备份摘要。
2. 按原路径恢复私有文件，恢复配置及 `resources/views/vendor/cms` 下的模板覆盖。从密钥管理设施加载原应用密钥，为恢复实例重建配置和缓存。
3. 检查已发布页面及译文、修订历史、下载文件、草稿和作者权限。用访客和独立审核员账号复核。确认引用文件存在且迁移账本与备份一致。在恢复实例再次执行 `./artisan module:migrate Cms --force` 检查记录，再恢复定时调度和常驻 Worker。

只需要找回一篇内容的旧版本时，使用[恢复草稿](#restore)。该操作会生成可重新送审的草稿。

## 自定义网址与搜索摘要 {#seo}

启用[公开网页](#site)后，在新闻或单页草稿中填写以下可选字段，审核发布后生效。

- `url_slug` 例如 `team`，公开地址为 `/cms/team`。最多 80 个小写英文字母或数字，分段间可用单个连字符。不要填写完整网址、路径或保留名（如 `pages`、`entries`）。地址冲突返回 422，并发占用可能返回 409。
- `seo_title` 最多 160 个字符，留空使用标题。`seo_description` 最多 320 个字符，留空使用正文前 320 个字符。覆盖详情模板时在 `<head>` 中保留 `{!! head() !!}`，以输出转义后的标题、描述和规范链接。

将 `APP_URL` 设为站点公开地址。发布后默认路径和历史短名会通过一次 301 跳到当前地址。清空短名并重新发布可恢复默认路径。已发布的短名保留给原内容。撤稿后各地址均返回 404。

将 `/cms/sitemap.xml` 提交给搜索引擎。站点地图只列出当前公开的规范地址，每份最多 1,000 条，超过后入口返回分片索引。

## 发布联系方式 {#contact}

[定义模型](#models)时添加标识为 `email`、`phone`、`address` 的文本字段。创建单页，选择“公开联系方式”版式。以下为 `POST /cms-entries` 示例，请替换实际模型编号。

```json
{
  "model_id": 7,
  "page_slug": "contact",
  "page_layout": "contact",
  "title": "Contact",
  "content": "Office hours 09:00–17:00",
  "attributes": [
    {"handle":"email","field_value":"help+web@example.test"},
    {"handle":"phone","field_value":"+12025550123"},
    {"handle":"address","field_value":"10 Main Street"}
  ]
}
```

至少填写一项。邮箱限单个地址，不带查询参数。电话使用 3 至 15 位数字，开头可用 `+`。地址限一行，最多 500 个字符。请直接输入值，无需填写协议前缀。其他自定义字段保持私有。

保存后在草稿详情和送审修订中核对公开联系方式预览。审核通过后打开 `/cms/pages/contact`。内置模板生成 `mailto:` 和 `tel:` 链接，地址按纯文本转义。公开只读接口不返回联系方式。覆盖过单页模板的应用需要核对自定义模板的显示。切回 `standard` 并重新发布即可从页面移除联系方式。

## 展示产品与关联案例 {#catalog}

开启 `CMS_WEB=true`。产品支持规格、详情与图库。给模型添加文本字段 `public_spec_size`，标签填「尺寸」。内容版式选产品，单页标识留空。以 `public_spec_` 开头且后缀非空的字段会按送审时的标签和顺序公开，至少填一项。内部字段不要使用此前缀。图库选择本人 1 至 8 张图片，不能与私有附件重叠。

`POST /cms-entries`

```json
{
  "model_id": 3,
  "page_layout": "product",
  "title": "North",
  "content": "Oak chair",
  "gallery_ids": [21, 22],
  "attributes": [{ "handle": "public_spec_size", "field_value": "65 cm" }]
}
```

在作者和审核人详情核对公开规格和图片，发布后从文章页查看。图库只输出按比例处理的 PNG，原图文件名和其他属性不会展示。公开只读 API 不列出规格、图库和关联链接。以下案例示例假设已发布的产品编号为 36。选择同一作者的产品，保存和发布案例时都会核对该产品是否已发布。

`POST /cms-entries`

```json
{
  "model_id": 3,
  "page_layout": "case",
  "title": "Reading room",
  "content": "A quiet space",
  "related_id": 36
}
```

案例页显示当前公开的产品标题和链接。产品草稿的修改不会提前展示。产品撤稿或换成其他版式后，案例保留，链接隐藏，无需逐篇更新。产品重新发布后链接恢复。

## 发布招聘信息 {#jobs}

执行 `./artisan module:migrate Cms --force`。在模型里添加文本字段 `location` 和日期时间字段 `opens_at`、`closes_at`。用标题填写岗位，正文说明职责，内容版式选择公开招聘，单页标识留空。工作地区限一行、最多 160 个字符。以下请求使用模型 3，时间按 UTC 填写。

`POST /cms-entries`

```json
{
  "model_id": 3,
  "page_layout": "job",
  "title": "Designer",
  "content": "Design new sites",
  "attributes": [
    { "handle": "location", "field_value": "Shanghai" },
    { "handle": "opens_at", "field_value": "2030-07-01T00:00:00Z" },
    { "handle": "closes_at", "field_value": "2030-07-31T16:00:00Z" }
  ]
}
```

工作地区和起止时间会在作者与审核人的详情中预览。审核发布后，从开放时刻起，岗位出现在网站列表及所属栏目中。到达截止时刻立即隐藏，详情页和公开接口均返回 404。两个时间必须精确到秒且截止晚于开放。有效期内，公开接口的 `data.job` 只包含以上三个字段。请勿让反向代理缓存这些响应。

## 发布下载文件 {#downloads}

开启 `CMS_WEB=true`。作者在[媒体库](./admin.md)上传文件，在内容里选择公开下载，单页标识留空。选择本人 1 至 8 个文件放入 `download_ids`。内部资料放入 `attachment_ids`。两组不能重叠。以下示例使用模型 3 和作者自己的文件编号。

`POST /cms-entries`

```json
{
  "model_id": 3,
  "page_layout": "download",
  "title": "Release notes",
  "content": "Documentation",
  "download_ids": [21],
  "attachment_ids": [22]
}
```

作者和审核人在详情预览中核对文件名和编号。审核通过后，访客从文章页下载。地址 `/cms/entries/{entry}/revisions/{revision}/downloads/{file}` 只接受当前公开修订中获批的编号。公开 API 不列出文件。修改草稿不改变已发布的下载，仍被线上引用的文件删除时返回 409。撤稿或换版后旧地址返回 404。恢复历史修订需要保留原件并重新审核。已下载的副本无法撤回。

## 页头与页脚导航 {#navigation}

先[发布内容](#review)并[启用网页](#site)。在 `/admin/cms-header` 和 `/admin/cms-footer` 分别管理两棵树。按需授予 `cms.header.*` 和 `cms.footer.*` 下的具体操作权限。选择内容还需要 `cms.entry.view_any`。允许修改导航就能直接改变网站链接，建议只授予站点编辑。

例如先向 `POST /cms-header` 发送 `{"title":"公司","visible":true}` 创建分组。再向同一接口提交下面的链接，把 7 换成分组编号，12 换成自己当前已发布的内容编号。页脚用 `POST /cms-footer` 单独创建，不能跨区域指定上级。

```json
{"title":"About","parent_id":7,"entry_id":12,"visible":true}
```

目标只能选站内内容。框架用命名路由生成单页或文章地址。没有可见链接的分组自动隐藏。隐藏父项或撤下父项指向的内容会隐藏整个分支。按[同级排序](#ordering)提交完整的同级编号和版本，分别使用 `/cms-header/reorder` 和 `/cms-footer/reorder`。切换分组时可用键盘 Enter 或空格。

## 聚合其他模块的公开内容 {#public-sources}

启用 `CMS_WEB=true` 后，CMS 首页展示已启用的公开来源。博客按发布时间列出最新文章，论坛按回复数列出公开主题，点击可进入原模块。文章撤稿或版块权限变化后，下一次访问即可看到结果。

启用 `CMS_PUBLIC_API=true` 后，可用 `GET /api/v1/cms/sources/blog` 或 `GET /api/v1/cms/sources/forum` 取得最多 20 条摘要。响应包含编号、标题、摘要、规范路径和来源记录的发布时间。停用或未知的来源返回 404。博客自己的公开 API 由独立配置控制。

应用或模块可在 Provider 中向 `openrust_admin::PublicContentSources` 登记 `PublicContentSource`。为来源选用唯一名称，让读取函数沿用该模块的匿名访问权限，并返回同源规范路径。CMS 通过应用容器调用这些公开投影。

## 新建与移动 {#sections}

按需授予 `cms.section.view_any`、`view`、`create`、`update` 和 `delete`，每项均以 `cms.section.` 开头。每个账号只能管理自己的栏目。向 `POST /cms-sections` 提交以下内容。名称必填，最多 100 个字符。简介可留空，最多 500 个字符。

```json
{"title":"News","parent_id":0,"description":"Press releases"}
```

`parent_id` 为 0 表示顶级。用新建记录的编号作为上级即可添加子栏目。用 `GET /cms-sections?tree=1` 查看树。向 `PATCH /cms-sections/7` 提交 `{"parent_id":2,"versions":{"7":1}}` 移动分支，请替换为实际编号和当前版本。不能挂到自身、后代或其他账号的栏目下。先移动或删除子栏目再删除父栏目。

## 同级排序 {#ordering}

按[树形资源](admin.md#category-tree)的排序方式调整同一上级下的栏目。调用 `POST /cms-sections/reorder` 时，传入 `parent`、按目标顺序排列的全部同级 `ids` 和每个编号的 `versions`。遇到 409 时重新读取，确认变更后再操作。
