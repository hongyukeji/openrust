# CMS 内容模型与栏目

启用 `cms` 可以在后台定义内容模型、管理网站栏目。模块登记管理资源和迁移。访客网页和公开内容 API 需要由应用另行提供。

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

同一账号内的模型标识、同一模型内的字段标识分别唯一。标识以小写英文字母开头，只能用小写英文字母、数字和下划线，最多 48 个字符。不能使用 `id`、`owner_id`、`revision` 等保留键。每个模型最多添加 100 个字段，支持文本 `text`、整数 `integer` 和日期时间 `datetime`。

用 `GET /cms-models/7` 读取有序字段。向 `PATCH /cms-models/7` 发送 `{"title":"Updates","versions":{"7":1}}` 可更改模型名称，请换成实际编号和当前版本。省略 `attributes` 保留所有字段。调整顺序、修改显示名称或追加字段时，提交完整数组并保留已有字段的编号。保存后不能修改标识、改型、删除字段或模型。422 标明输入错误，409 时先刷新再编辑。

## 新建与移动 {#sections}

按需授予 `cms.section.view_any`、`view`、`create`、`update` 和 `delete`，每项均以 `cms.section.` 开头。每个账号只能管理自己的栏目。向 `POST /cms-sections` 提交以下内容。名称必填，最多 100 个字符。简介可留空，最多 500 个字符。

```json
{"title":"News","parent_id":0,"description":"Press releases"}
```

`parent_id` 为 0 表示顶级。用新建记录的编号作为上级即可添加子栏目。用 `GET /cms-sections?tree=1` 查看树。向 `PATCH /cms-sections/7` 提交 `{"parent_id":2,"versions":{"7":1}}` 移动分支，请替换为实际编号和当前版本。不能挂到自身、后代或其他账号的栏目下。先移动或删除子栏目再删除父栏目。

## 同级排序 {#ordering}

按[树形资源](admin.md#category-tree)的排序方式调整同一上级下的栏目。调用 `POST /cms-sections/reorder` 时，传入 `parent`、按目标顺序排列的全部同级 `ids` 和每个编号的 `versions`。遇到 409 时重新读取，确认变更后再操作。
