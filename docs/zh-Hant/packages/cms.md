# CMS 欄目管理

啟用 `cms` 可在後台維護分層的網站欄目。模組只登記管理資源與遷移。訪客網頁和公開內容 API 需要由應用程式另行提供。

## 安裝 {#installation}

依[模組安裝步驟](modules.md#installation)執行 `./artisan install:cms`，重新編譯並遷移。需要內建介面時再安裝 Admin。進入 `/admin/cms-sections`。已有應用程式可用 `./artisan module:migrate Cms --force` 執行該模組的遷移。透過[工作階段介面](admin.md#api)存取時，以下路徑相對於 `/api/admin/v1`。

## 新增與移動 {#sections}

按需授予 `cms.section.view_any`、`view`、`create`、`update` 與 `delete`，每項均以 `cms.section.` 開頭。每個帳號只能管理自己的欄目。向 `POST /cms-sections` 提交以下內容。名稱必填，最多 100 個字元。簡介可留空，最多 500 個字元。

```json
{"title":"News","parent_id":0,"description":"Press releases"}
```

`parent_id` 為 0 表示頂層。用新增記錄的編號作為上層即可新增子欄目。用 `GET /cms-sections?tree=1` 檢視樹狀結構。向 `PATCH /cms-sections/7` 提交 `{"parent_id":2,"versions":{"7":1}}` 移動分支，請換成實際編號和目前版本。不能移至自身、後代或其他帳號的欄目下。先移動或刪除子欄目再刪除父欄目。

## 同層排序 {#ordering}

依[樹狀資源](admin.md#category-tree)的排序方式調整同一上層下的欄目。呼叫 `POST /cms-sections/reorder` 時，傳入 `parent`、依目標順序排列的全部同層 `ids` 與每個編號的 `versions`。遇到 409 時重新讀取，確認變更後再操作。
