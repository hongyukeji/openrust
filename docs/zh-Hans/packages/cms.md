# CMS 栏目管理

启用 `cms` 可以在后台维护有层级的网站栏目。模块只登记管理资源和迁移。访客网页和公开内容 API 需要由应用另行提供。

## 安装 {#installation}

按[模块安装步骤](modules.md#installation)执行 `./artisan install:cms`，重编并迁移。需要内置界面时再安装 Admin。进入 `/admin/cms-sections`。已有应用可用 `./artisan module:migrate Cms --force` 运行该模块的迁移。通过[会话接口](admin.md#api)访问时，以下路径相对 `/api/admin/v1`。

## 新建与移动 {#sections}

按需授予 `cms.section.view_any`、`view`、`create`、`update` 和 `delete`，每项均以 `cms.section.` 开头。每个账号只能管理自己的栏目。向 `POST /cms-sections` 提交以下内容。名称必填，最多 100 个字符。简介可留空，最多 500 个字符。

```json
{"title":"News","parent_id":0,"description":"Press releases"}
```

`parent_id` 为 0 表示顶级。用新建记录的编号作为上级即可添加子栏目。用 `GET /cms-sections?tree=1` 查看树。向 `PATCH /cms-sections/7` 提交 `{"parent_id":2,"versions":{"7":1}}` 移动分支，请替换为实际编号和当前版本。不能挂到自身、后代或其他账号的栏目下。先移动或删除子栏目再删除父栏目。

## 同级排序 {#ordering}

按[树形资源](admin.md#category-tree)的排序方式调整同一上级下的栏目。调用 `POST /cms-sections/reorder` 时，传入 `parent`、按目标顺序排列的全部同级 `ids` 和每个编号的 `versions`。遇到 409 时重新读取，确认变更后再操作。
