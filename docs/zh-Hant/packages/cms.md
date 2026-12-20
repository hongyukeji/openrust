# CMS 內容模型與欄目

啟用 `cms` 可在後台定義內容模型、管理網站欄目。模組登記管理資源與遷移。訪客網頁和公開內容 API 需要由應用程式另行提供。

## 安裝 {#installation}

依[模組安裝步驟](modules.md#installation)執行 `./artisan install:cms`，重新編譯並遷移。需要內建介面時再安裝 Admin。進入 `/admin/cms-sections`。已有應用程式可用 `./artisan module:migrate Cms --force` 執行該模組的遷移。透過[工作階段介面](admin.md#api)存取時，以下路徑相對於 `/api/admin/v1`。

## 定義內容模型 {#models}

進入 `/admin/cms-models`，或向 `POST /cms-models` 提交以下內容。按需授予 `cms.model.view_any`、`cms.model.view`、`cms.model.create` 和 `cms.model.update`。每個帳號只能管理自己的模型。定義模型時不會為每種內容單獨建立資料表。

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

同一帳號內的模型識別碼、同一模型內的欄位識別碼分別唯一。識別碼以小寫英文字母開頭，只能用小寫英文字母、數字和底線，最多 48 個字元。不能使用 `id`、`owner_id`、`revision` 等保留鍵。每個模型最多新增 100 個欄位，支援文字 `text`、整數 `integer` 和日期時間 `datetime`。

用 `GET /cms-models/7` 讀取依序排列的欄位。向 `PATCH /cms-models/7` 傳送 `{"title":"Updates","versions":{"7":1}}` 可更改模型名稱，請換成實際編號與目前版本。省略 `attributes` 保留所有欄位。調整順序、修改顯示名稱或新增欄位時，提交完整陣列並保留既有欄位的編號。儲存後不能變更識別碼、改型、刪除欄位或模型。422 標明輸入錯誤，409 時先重新整理再編輯。

## 新增與移動 {#sections}

按需授予 `cms.section.view_any`、`view`、`create`、`update` 與 `delete`，每項均以 `cms.section.` 開頭。每個帳號只能管理自己的欄目。向 `POST /cms-sections` 提交以下內容。名稱必填，最多 100 個字元。簡介可留空，最多 500 個字元。

```json
{"title":"News","parent_id":0,"description":"Press releases"}
```

`parent_id` 為 0 表示頂層。用新增記錄的編號作為上層即可新增子欄目。用 `GET /cms-sections?tree=1` 檢視樹狀結構。向 `PATCH /cms-sections/7` 提交 `{"parent_id":2,"versions":{"7":1}}` 移動分支，請換成實際編號和目前版本。不能移至自身、後代或其他帳號的欄目下。先移動或刪除子欄目再刪除父欄目。

## 同層排序 {#ordering}

依[樹狀資源](admin.md#category-tree)的排序方式調整同一上層下的欄目。呼叫 `POST /cms-sections/reorder` 時，傳入 `parent`、依目標順序排列的全部同層 `ids` 與每個編號的 `versions`。遇到 409 時重新讀取，確認變更後再操作。
