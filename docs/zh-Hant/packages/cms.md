# CMS 模型、草稿與欄目

啟用 `cms` 可在後台定義內容模型、儲存草稿和管理網站欄目。模組登記管理資源與遷移。訪客網頁和公開內容 API 需要由應用程式另行提供。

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

## 設定欄位規則 {#rules}

在模型的欄位列中設定規則，或向 `POST /cms-models` 傳送以下定義。正文和標題另外填寫。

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

- `is_required` 要求每份草稿都提供該欄位。`max_length` 僅限文字，依 Unicode 字元計數，取值為 1 到 4000。
- `required_with` 填同一模型中另一個欄位的識別碼。只要填寫了 `rank`，包括字串 `"0"`，就必須提供 `source`。該選項與無條件必填互斥。
- 儲存模型時傳入 `attributes` 會整組更新，請一併提交要保留的規則。收緊規則不會改寫已存修訂。下一次儲存草稿時會依新規則驗證全部值，即使只改了標題。

缺少整列時，`errors.attributes` 會列出要補的欄位識別碼。文字過長時，`errors["attributes.1.field_value"]` 這類路徑指向具體列。修正後可繼續用原版本提交。

## 儲存內容草稿 {#drafts}

開啟 `/admin/cms-entries`，選擇自己的內容模型並填寫標題和正文。每個帳號只能管理自己的草稿。按需授予 `cms.entry.view_any`、`cms.entry.view`、`cms.entry.create` 和 `cms.entry.update`。選擇模型時還需要 `cms.model.view_any`。將範例中的 7 換成上方模型的實際 ID，向 `POST /cms-entries` 提交。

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

每列使用模型中的欄位識別碼，值以字串提交。整數須在 64 位元有號範圍內，時間使用精確到秒的 UTC 格式。未定義的識別碼、重複列或型別錯誤會回傳 422，例如 `errors["attributes.0.field_value"]` 指向第一列的值。

草稿儲存後不能更換模型。假設草稿 ID 為 12，目前版本為 1，向 `PATCH /cms-entries/12` 提交 `{"content":"Revised","versions":{"12":1}}`。省略 `attributes` 時保留原值，傳入陣列時會整組替換，保留的列帶上原 ID。遇到 409 請重新讀取並比對變更。

每次儲存都記錄當時的模型定義和欄位值。使用 `GET /cms-entries/12?blocks=1` 查看最近 20 次草稿版本和對應的模型版本。儲存草稿不會公開內容。

## 關聯欄目和其他內容 {#relations}

在草稿編輯器中可選擇一個欄目和一篇關聯內容。例如，案例可以引用一篇產品介紹。選擇器只顯示目前帳號有權查看的記錄。欄目需要 `cms.section.view_any`，內容需要 `cms.entry.view_any`。

假設案例 12 目前為第 2 版，欄目編號為 4，產品介紹編號為 9。向 `PATCH /cms-entries/12` 提交以下內容。

```json
{"section_id":4,"related_id":9,"versions":{"12":2}}
```

透過 `GET /cms-entries/12` 讀取編號和 `related` 中的名稱。透過 `GET /cms-entries?related[related_id]=9` 反查引用該產品的內容，透過 `GET /cms-entries?related[section_id]=4` 查看該欄目下的草稿。

省略關聯欄位會保留原值，明確傳入 `null` 可解除。內容不能直接或間接引用自身。刪除仍有關聯內容的欄目會回傳 409，請先移出內容。

## 還原草稿 {#restore}

草稿可透過 `attachment_ids` 選擇最多 8 個自己的私有附件。快照只記錄媒體編號。若檔案已解除引用並刪除，還原會失敗。請另行備份私有檔案。

開啟已儲存的草稿，先儲存或放棄尚未提交的變更，再按「還原草稿」並輸入同一篇草稿較早的版本號。除草稿讀寫權限外，還需 `cms.entry.restore`、`cms.model.view_any`、`cms.section.view_any`、`cms.entry.view_any` 和 `admin.media.view`。

例如，將草稿 12 的第 1 版還原為第 3 版，提交時目前版本為 2。

```http
POST /cms-entries/12/actions/restore
Content-Type: application/json

{"source_revision":1,"versions":{"12":2}}
```

還原時會依目前模型重新驗證標題、正文和欄位，重新檢查欄目、關聯內容及附件。成功後新增修訂，時間軸上的 `← #1` 表示來源。舊版本保持不變。缺少授權回傳 403，來源不屬於目前帳號及草稿的歷史版本回傳 404，版本衝突或快照不完整回傳 409，引用失效或驗證失敗回傳 422。

## 新增與移動 {#sections}

按需授予 `cms.section.view_any`、`view`、`create`、`update` 與 `delete`，每項均以 `cms.section.` 開頭。每個帳號只能管理自己的欄目。向 `POST /cms-sections` 提交以下內容。名稱必填，最多 100 個字元。簡介可留空，最多 500 個字元。

```json
{"title":"News","parent_id":0,"description":"Press releases"}
```

`parent_id` 為 0 表示頂層。用新增記錄的編號作為上層即可新增子欄目。用 `GET /cms-sections?tree=1` 檢視樹狀結構。向 `PATCH /cms-sections/7` 提交 `{"parent_id":2,"versions":{"7":1}}` 移動分支，請換成實際編號和目前版本。不能移至自身、後代或其他帳號的欄目下。先移動或刪除子欄目再刪除父欄目。

## 同層排序 {#ordering}

依[樹狀資源](admin.md#category-tree)的排序方式調整同一上層下的欄目。呼叫 `POST /cms-sections/reorder` 時，傳入 `parent`、依目標順序排列的全部同層 `ids` 與每個編號的 `versions`。遇到 409 時重新讀取，確認變更後再操作。
