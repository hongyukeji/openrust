# CMS 模型、草稿與欄目

啟用 `cms` 可在後台定義內容模型、維護欄目、撰寫並審核草稿。按需開啟已發佈內容的唯讀介面。需要新聞列表或單頁時，可單獨[開啟網頁](#site)。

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

同一帳號內的模型識別碼、同一模型內的欄位識別碼分別唯一。識別碼以小寫英文字母開頭，只能用小寫英文字母、數字和底線，最多 48 個字元。不能使用 `id`、`owner_id`、`revision` 等保留鍵。每個模型最多新增 100 個欄位，支援文字 `text`、整數 `integer`、日期時間 `datetime` 和[已註冊的自訂類型](#custom-fields)。

用 `GET /cms-models/7` 讀取依序排列的欄位。向 `PATCH /cms-models/7` 傳送 `{"title":"Updates","versions":{"7":1}}` 可更改模型名稱，請換成實際編號與目前版本。省略 `attributes` 保留所有欄位。調整順序、修改顯示名稱或新增欄位時，提交完整陣列並保留既有欄位的編號。儲存後不能變更識別碼、改型、刪除欄位或模型。422 標明輸入錯誤，409 時先重新整理再編輯。

## 註冊自訂欄位 {#custom-fields}

執行 `./artisan module:migrate Cms --force`。在宿主 Provider 的 `boot` 方法註冊類型。每個應用程式都有獨立的註冊表。以下範例只接受六位半形數字，公開摘要僅顯示最後兩位。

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

在模型編輯器中選擇「自訂」，欄位識別碼填 `serial`，自訂類型識別碼填 `ticket`。對應的 `attributes` 列為 `{"handle":"serial","label":"Ticket","kind":"custom","extension":"ticket"}`。草稿填寫 `{"handle":"serial","field_value":"123456"}`。值不合法時回傳 422。審核發佈後，公開介面的 `data.fields.serial` 為 `****56`，請以純文字顯示。

類型識別碼以小寫英文字母開頭，僅含小寫英文字母、數字或底線，最長 32 個字元。不能使用內建類型名稱。版面會直接使用原值，自訂欄位不能佔用 `email`、`phone`、`address`、`location`、`opens_at`、`closes_at` 或 `public_spec_` 前綴。重複註冊會失敗。覆寫已有類型使用 `replace_field`。回呼應避免副作用。省略 `public_value` 時欄位保持私有。摘要最多 4000 個字元，不能包含 NUL。

修改 Provider 後重新編譯並重新啟動所有程序。移除註冊會隱藏摘要，並阻止儲存該模型的草稿，原值保留。重新註冊相同識別碼後恢復已審核的摘要。要變更摘要，請另存草稿並重新審核發佈。

## 草稿鉤子與修訂事件 {#draft-hooks}

從 `module_cms::extensions` 匯入 `Registry`、`DraftHook`、`DraftField`、`Draft` 和 `RevisionSaved`。在 [Provider](#custom-fields) 中用 `app.make::<Registry>().await?.register_hook("editorial", 10, policy)?` 註冊實作 `DraftHook` 的物件。識別碼必須唯一。順序值小的先執行，值相同時按識別碼升冪執行。

- `normalize(&self, editor_id: i64, field: DraftField, value: &mut String)` 只處理提交的標題或正文。透過 `DraftField::Title` 和 `DraftField::Content` 區分欄位。處理後的文字仍須通過表單驗證。
- `validate(&self, draft: &Draft<'_>)` 在同一交易內核對整份修訂的標題、正文、編號、編輯者、版本及還原來源。局部更新也會檢查保留的文字。兩種方法均回傳 `Result<(), openrust::http::HttpError>`。遇到錯誤即停止，已寫入的資料列會隨交易回復。不要在鉤子中呼叫外部服務。

新增、更新、還原和送審在提交後派送 `openrust::event::Event<RevisionSaved>`。酬載只含 `entry_id`、`revision`、`editor_id` 和 `restored_from`。使用[佇列監聽器](../digging-deeper/events.md)，為業務表的內容編號與修訂號建立複合唯一約束。消費端可能在寫入後、確認前結束，重試時應沿用相同識別碼。監聽失敗不會撤銷已提交內容。提交與入列之間若程序結束，需依修訂記錄核對並補處理。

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

## 審核與發佈 {#review}

作者在草稿清單按「提交審核」。每次送審都會儲存一份新修訂。一篇內容同時只能有一個待審核版本，等待期間可以繼續改稿。審核人開啟 `/admin/cms-reviews` 查看送審時的標題和正文，可填寫理由退回，或直接發佈。作者在草稿詳情查看結果，修改後重新提交。審核人不能審核自己的稿件。

除草稿編輯權限外，作者還需 `cms.entry.submit`，並能查看模型、欄目、關聯內容和媒體。審核人需要 `cms.review.view_any`、`cms.review.view`，依職責授予 `cms.review.reject`、`cms.review.publish` 和 `cms.review.withdraw`。審核清單包含其他作者的送審記錄，請只授權可信任的審核人。

例如，草稿 12 的目前版本為 3。先送審，再從審核清單讀取審核記錄的 `id` 與 `review_version`。範例假定它們是 25 和 1。發佈和退回只選一個。退回需提供 1 至 500 個字元的理由。撤稿使用最新審核版本。版本衝突回傳 409，請重新整理後再核對。

| HTTP | JSON |
| --- | --- |
| `POST /cms-entries/12/actions/submit` | `{"versions":{"12":3}}` |
| `GET /cms-reviews` | — |
| `POST /cms-reviews/25/actions/reject` | `{"versions":{"25":1},"reason":"Check the date"}` |
| `POST /cms-reviews/25/actions/publish` | `{"versions":{"25":1}}` |
| `POST /cms-reviews/25/actions/withdraw` | `{"versions":{"25":2}}` |

預設關閉公開介面。明確設定 `CMS_PUBLIC_API=true`，使用設定快取時重新執行 `./artisan config:cache` 並重新啟動常駐程序。訪客透過 `GET /api/v1/cms/entries/12` 讀取 `data` 中的 `id`、`revision`、`title`、`content` 和 `published_at`。請以純文字顯示正文。改稿或再次送審期間仍回傳上次發佈的版本，下一次發佈會替換它。未發佈或已撤稿回傳 404。[徵才版式](#jobs)另提供公開的 `job` 物件。[已審核的欄位摘要](#custom-fields)位於 `data.fields`。其他自訂欄位、附件、作者和審核資訊保持私有。

v1 內容詳情按已識別的使用者 ID 或訪客 IP 獨立限流，最多可連續請求 60 次，每秒恢復 1 次。收到 429 時，請按 `Retry-After` 等待後重試。網站、部落格和管理介面不占用此額度。多副本要共用預設快取儲存與鍵前綴。

## 建立和發佈譯文 {#languages}

建立原稿時選定 `content_locale`，可選 `zh-Hans`、`zh-Hant` 或 `en`。不分語言的內容可留空。語言和原稿關聯在建立後固定。內容語言與網站介面語言分別設定。

為同一作者的英文原稿 12 建立簡中譯文時，在相同模型下新增草稿，選擇「譯自」並填寫譯文。以下為管理介面 `POST /cms-entries` 範例，請替換模型和原稿編號。

```json
{"model_id":3,"translation_of":12,"content_locale":"zh-Hans","title":"发布说明","content":"本次更新内容","url_slug":"release-cn"}
```

單頁譯文要填寫獨立的 `page_slug`。每種語言只能有一份譯文，新增譯文時一律選擇原稿。每份內容分別[審核](#review)、[預約](#schedule)、[還原](#restore)和撤稿。詳情頁只連結目前公開的語言版本，缺譯時不顯示草稿。撤下原稿後，其他已發佈的譯文仍能直接存取。

## 透過公開 API 讀取內容 {#reader}

啟用 [CMS_PUBLIC_API](#review) 後可獨立提供內容，無需啟用網頁。以下請求按欄目、語言和目前短名讀取已發佈摘要，篩選條件均可省略。

```http
GET /api/v1/cms/entries?section=4&content_locale=zh-Hans&slug=release-cn&page=1
```

`data` 每頁最多 20 筆，依發佈時間和編號遞減排序。`meta` 包含 `page`、`per_page`、`total`、`total_pages`。用清單中的編號請求 `GET /api/v1/cms/entries/12`。有語言的內容另回傳 `locale` 和 `translations`，每筆包含可存取的編號與語言。篩選請用 `content_locale`，`locale` 留給介面語言。

前端以純文字顯示標題和正文。篩選無效時修正參數再請求，撤稿後詳情回傳 404，應移除舊內容並重新載入清單。跨站用戶端使用不帶憑證的 GET，依[跨來源設定](../the-basics/routing.md)允許前端來源。

## 定時發佈 {#schedule}

在「內容審核」中選擇預約或改期。預約人同時需要 `cms.review.schedule` 和 `cms.review.publish`，取消需要 `cms.review.cancel`。預約期間作者可以編輯草稿，不能再次送審。取消後該版本回到待審核狀態。

提交未來的 UTC 整秒時間。改期沿用同一介面，每次操作都使用最新的 `review_version`。例如下列請求先預約審核記錄 25，再取消。

| HTTP | JSON |
| --- | --- |
| `POST /cms-reviews/25/actions/schedule` | `{"versions":{"25":1},"publish_at":"2099-04-05T12:22:00Z"}` |
| `POST /cms-reviews/25/actions/cancel` | `{"versions":{"25":2}}` |

部署時先執行應用程式與 CMS 遷移，確保審核、佇列和通知資料表可用。每分鐘執行一次 `./artisan schedule:run`。使用資料庫佇列時設定 `QUEUE_CONNECTION=database`，並在另一程序持續執行下列命令。Web、排程器和 Worker 使用相同程式碼、設定及共用資料庫。更新後重新啟動常駐程序。

```sh
./artisan queue:work database --memory=256
```

到期後，排程器將審核編號和版本交給佇列。Worker 重新核對預約人的權限、狀態和時間。改期或取消後舊任務失效。成功發佈與作者的站內通知一起提交。佇列遺失任務時，後續排程仍可從資料庫找到預約。若持續處於預約狀態，請核對審核權限、排程紀錄、佇列和通知資料表。

## 發佈新聞和單頁 {#site}

遷移後在 `.env` 中設定 `CMS_WEB=true`。網頁和 `CMS_PUBLIC_API` 預設關閉，可分別啟用。如果應用程式已發佈 `config/cms.rs`，請先確認是否讀取 `web` 開關。使用設定快取時重新執行 `./artisan config:cache`，然後重新啟動常駐程序。

- **新聞** 建立草稿時留空 `page_slug`，選擇欄目並[提交審核](#review)。發佈後造訪 `/cms`、`/cms/sections/4` 和 `/cms/entries/12`，將 4、12 換成實際欄目和內容編號。每頁 20 筆，依發佈時間倒序，使用 `?page=2` 翻頁。無公開新聞的欄目回傳 404。
- **單頁** 建立草稿時填寫 `"page_slug":"about-us"`，發佈後造訪 `/cms/pages/about-us`。單頁不進新聞列表。識別碼全站唯一，最多 80 個字元，使用小寫英文字母、數字和分段間的單個連字號。儲存後不能更改識別碼或在新聞與單頁間轉換。重複識別碼回傳 422，並行寫入衝突可能回傳 409。
- **欄目版面** 在欄目中選擇列表（預設）或卡片。透過介面修改時傳入 `{"layout":"cards","versions":{"4":1}}`，替換編號和版本。僅接受 `list`、`cards` 兩個版面名稱，不能提交範本路徑。草稿換欄目後，訪客仍看到上次發佈的版本。待審、預約或線上修訂引用的欄目不能刪除。早於欄目快照遷移的內容需要建立新修訂再發佈，才會出現在對應欄目。

網頁僅顯示已發佈修訂，正文以純文字跳脫。宿主可在 `resources/views/vendor/cms/page.blade.html` 單獨覆寫單頁，例如寫入以下內容。移除覆寫後恢復內建檢視。列表、卡片和新聞詳情分別使用 `index.blade.html`、`cards.blade.html` 和 `article.blade.html`。

```html
<main>Host override {{ $title }}</main>
```

## 在單頁重用圖文區塊 {#blocks}

執行 `./artisan module:migrate Cms --force` 後，在內容編輯器依顯示順序新增「頁面區塊」，或向 `POST /cms-entries` 提交以下內容。請換成自己的模型編號，並將 `42` 改為自己已發佈的非單頁內容編號。每頁最多 100 個區塊，`heading` 最多 160 個字元，`text` 最多 4,000 個字元。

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

審核發佈後，開啟 `/cms/pages/highlights`。多個頁面可重用同一個 `feature`。卡片顯示來源目前公開版本的標題、內文前 320 個字元和最多兩張圖庫圖片。儲存來源草稿不會改變卡片。重新發佈後卡片隨之更新，撤稿或到期後自動隱藏。單頁不能引用其他單頁或自己。錯誤的引用會阻止儲存或發佈。啟用[公開 API](#reader) 後，詳情的 `data.blocks` 只包含可顯示的區塊，沒有可用區塊時省略該欄位。

若要新增區塊類型，請在宿主 Provider 的 `boot` 方法註冊。以下範例只接受一個內部編號，公開頁面顯示等級。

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

使用 `{"block_kind":"badge","block_input":"private-42"}`。類型命名遵循[自訂欄位](#custom-fields)的識別碼規則，保留 `heading`、`text`、`feature`。覆寫現有註冊請用 `replace_block`。儲存交易中會呼叫 `project`，請避免外部副作用。傳回 `None`、空白、包含角括號或控制字元的字串、超過 4,000 個字元的結果都會使儲存失敗。公開端只讀取審核通過的摘要，以純文字呈現。移除註冊並重新編譯、啟動後，該類型在公開端隱藏，草稿參數仍保留。

### 調整順序並預覽草稿 {#page-preview}

在內容編輯器中拖曳區塊左側的把手，或將焦點移至把手，按空白鍵拿起區塊，用方向鍵移動，再按空白鍵放下。窄螢幕可用上移、下移按鈕。儲存後重新開啟檢查順序。透過 API 更新時請提交完整的 `page_blocks` 陣列，已有資料列保留 `id`，新列省略 `id`。其他人已修改內容時會傳回 409，請重新讀取最新版本後再儲存。

[啟用網站](#site)後，先儲存草稿，再開啟單頁詳情。複製「預覽網址」的路徑，在目前瀏覽器的同一站點開啟。獨立用戶端可從 `GET /cms-entries/{id}?blocks=1` 的 `blocks` 中讀取該文字。預覽使用目前的主題和已儲存的修訂，引用卡片只顯示已發佈內容。預覽只對仍有檢視權限的作者開放，五分鐘內有效。修訂變更後請重新取得網址。

## 在單頁投放定時橫幅 {#placements}

執行 `./artisan module:migrate Cms --force`。開啟「廣告位」，從自己的媒體勾選授權公開的圖片。每張橫幅都要填寫已選圖片編號、替代文字、站內路徑或 HTTPS 網址和 UTC 起訖時間。也可以用後台工作階段向 `POST /cms-placements` 提交以下內容。把兩處 15 換成自己的媒體編號。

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

在同一作者的單頁區塊中加入 `{"block_kind":"placement","block_input":"hero"}`，提交審核並發佈。識別碼在作者名下唯一，建立後不能修改。只給可信的營運人員指派相應的 `cms.placement.*` 權限。修改廣告位後，所有引用它的頁面從下次請求起採用新內容，無須再次審核單頁。

每個位置最多按編輯順序投放十張橫幅，精確到秒，包含開始時間，不含結束時間。關閉投放或到期後，圖片網址也會拒絕新請求。頁面只提供縮放後的 PNG。空位置自動隱藏，單張顯示為圖片連結，多張可用方向鍵切換和按鈕暫停。滑鼠移入或焦點進入時停止播放。開啟減少動態效果後預設暫停，停用指令碼仍可閱讀所有有效連結。

## 收集留言、諮詢與報名 {#forms}

執行 `./artisan module:migrate Cms --force`，啟用 `CMS_WEB=true`。建立訪客專用模型，新增識別碼為 `note` 的必填文字欄位。在「訪客表單」選擇該模型和「線上留言」。也可以用有權限的後台工作階段向 `POST /cms-forms` 提交以下內容，將 8 換成模型編號。

```json
{
  "title": "Feedback",
  "model_id": 8,
  "kind": "message",
  "visible": true
}
```

用傳回的表單編號開啟 `/cms/forms/{id}`。頁面向同一網址提交工作階段 CSRF 權杖、表單版本、回條權杖和 `answers[note]` 等欄位。使用 HTTPS，避免共用快取。每張表單的同一回條權杖只受理一次，提交入口每分鐘限制十次請求，回條不顯示答案。只向訪客開放確實需要填寫的欄位。

| 用途 | 設定與行為 |
|---|---|
| `message` 留言、`custom` 自訂 | 開放提交時，每次儲存都會固定欄位名稱、類型、長度與連動必填規則。修改模型後重新儲存開放的表單即可發佈。歷史收件保留提交時的定義。 |
| `inquiry` 產品諮詢 | 將 `product_id` 設為本人已發佈的產品。提交時重新核對來源，產品撤稿後停止接收新諮詢。 |
| `signup` 報名 | 設定正整數名額 `capacity` 和 UTC 截止時間 `deadline`，例如 `2027-03-01T00:00:00Z`。額滿或到達截止時刻即停止接收，增加名額會保留原有報名。 |

用途建立後不能修改。舊版本和重複回條傳回 409。版本過期時重新整理頁面再填寫。網路中斷後請先確認原單是否已儲存。回條僅防止同一次請求重複寫入，同一個人仍可另填新表。

給營運人員指派相應的 `cms.form.*` 與 `cms.submission.*` 權限。「表單收件匣」清單不顯示答案，開啟詳細資料或請求 `GET /cms-submissions/{id}?blocks=1` 才能讀取。只有擁有者能分派諮詢。選擇同部門、帳號有效且有收件匣權限的客服。分派與站內訊息一起提交，通知失敗後可在原單重新分派，客服調離該部門後失去讀取權限。

## 切換網站主題 {#themes}

完成模組遷移並[啟用公開網頁](#site)後，在「網站主題」中選擇「切換主題」。刊物主題使用單欄新聞清單，工作室主題使用響應式網格。切換也會更新單頁和新聞詳情。

呼叫管理介面時，先透過 `GET /cms-themes/1` 取得目前版本號，再向 `POST /cms-themes/1/actions/activate` 提交以下內容。將版本值 1 換成讀取到的版本號。

```json
{"theme":"studio","versions":{"1":1}}
```

僅向網站管理員授予 `cms.theme.activate`。切回刊物時，使用最新版本號和 `journal`。無權操作回傳 403。版本衝突回傳 409，重新整理後再試。回傳 422 時原主題仍生效，請檢查主題名稱和範本能否正常轉譯。

如需自訂工作室主題，在 `resources/views/vendor/cms/themes/studio.blade.html` 提供獨立的樣式區塊。自訂頁面需保留 `cms::head` 引用。切換前將範本部署到每個執行個體，使用預先編譯的檢視時同步重建。下次網頁請求會從資料庫讀取目前主題。

## 備份與還原 CMS 網站 {#site-recovery}

在應用程式暫停寫入、背景工作暫停的時段，備份資料庫、私有檔案磁碟、網站設定與主題覆寫。應用程式加密金鑰由部署環境的金鑰管理設施保存。資料庫備份包含媒體參照，實際檔案儲存在設定的私有磁碟。

1. 還原至空白資料庫和獨立應用程式執行個體。使用與備份相符的應用程式版本和資料庫引擎。依引擎選用 SQLite 的備份工具、`mysqldump` 與 `mysql`、或 `pg_dump` 與 `pg_restore`。還原前先核對備份摘要。
2. 依原路徑還原私有檔案，還原設定及 `resources/views/vendor/cms` 下的範本覆寫。從金鑰管理設施載入原應用程式金鑰，為還原執行個體重建設定和快取。
3. 檢查已發佈頁面及譯文、修訂記錄、下載檔案、草稿與作者權限。使用訪客與獨立審核員帳號複核。確認參照的檔案存在且遷移帳本與備份一致。在還原執行個體再次執行 `./artisan module:migrate Cms --force` 檢查記錄，然後恢復排程及常駐 Worker。

只需要取回一篇內容的舊版本時，使用[還原草稿](#restore)。此操作會建立可重新送審的草稿。

## 自訂網址與搜尋摘要 {#seo}

啟用[公開網頁](#site)後，在新聞或單頁草稿中填寫以下選填欄位，審核發佈後生效。

- `url_slug` 例如 `team`，公開網址為 `/cms/team`。最多 80 個小寫英文字母或數字，分段間可用單一連字號。請勿填入完整網址、路徑或保留名稱（例如 `pages`、`entries`）。網址衝突回傳 422，同時佔用可能回傳 409。
- `seo_title` 最多 160 個字元，留空使用標題。`seo_description` 最多 320 個字元，留空使用正文前 320 個字元。覆寫詳情範本時在 `<head>` 中保留 `{!! head() !!}`，以輸出經跳脫的標題、描述和標準連結。

將 `APP_URL` 設為網站公開網址。發佈後預設路徑和歷史短名會透過一次 301 導向目前網址。清空短名並重新發佈可恢復預設路徑。已發佈的短名保留給原內容。撤稿後各網址均回傳 404。

將 `/cms/sitemap.xml` 提交給搜尋引擎。網站地圖只列出目前公開的標準網址，每份最多 1,000 筆，超過後入口回傳網站地圖索引。

## 發佈聯絡方式 {#contact}

[定義模型](#models)時新增識別碼為 `email`、`phone`、`address` 的文字欄位。建立單頁，選擇「公開聯絡方式」版面。以下為 `POST /cms-entries` 範例，請替換實際模型編號。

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

至少填寫一項。電子郵件限單個地址，不帶查詢參數。電話使用 3 至 15 位數字，開頭可用 `+`。地址限一行，最多 500 個字元。請直接輸入值，無需填寫通訊協定前綴。其他自訂欄位保持私有。

儲存後在草稿詳情和送審修訂中核對公開聯絡方式預覽。審核通過後開啟 `/cms/pages/contact`。內建範本產生 `mailto:` 和 `tel:` 連結，地址以純文字跳脫。公開唯讀介面不回傳聯絡方式。覆寫過單頁範本的應用程式需要核對自訂範本的顯示。切回 `standard` 並重新發佈即可從頁面移除聯絡方式。

## 展示產品與關聯案例 {#catalog}

開啟 `CMS_WEB=true`。產品支援規格、詳細說明與圖庫。替模型新增文字欄位 `public_spec_size`，標籤填「尺寸」。內容版式選擇產品，單頁識別碼留空。以 `public_spec_` 開頭且後綴非空的欄位會依送審時的標籤和順序公開，至少填一項。內部欄位不要使用此前綴。圖庫選擇自己的 1 至 8 張圖片，不能與私人附件重疊。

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

在作者與審核者的詳細資料中核對公開規格和圖片，發佈後從文章頁查看。圖庫只輸出按比例處理的 PNG，原圖檔名和其他屬性不會顯示。公開唯讀 API 不列出規格、圖庫和關聯連結。以下案例假設已發佈的產品編號為 36。選取同一作者的產品，儲存和發佈案例時都會確認該產品是否已發佈。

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

案例頁顯示目前公開的產品標題與連結。產品草稿的變更不會提前顯示。產品撤稿或改用其他版式後，案例保留，連結隱藏，無須逐篇更新。產品重新發佈後連結恢復。

## 發佈徵才資訊 {#jobs}

執行 `./artisan module:migrate Cms --force`。在模型裡新增文字欄位 `location` 和日期時間欄位 `opens_at`、`closes_at`。以標題填寫職務，正文說明職責，內容版式選擇公開徵才，單頁識別碼留空。工作地區限一行、最多 160 個字元。以下請求使用模型 3，時間以 UTC 填寫。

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

工作地區和起訖時間會在作者與審核人的詳細資料中預覽。審核發佈後，從開放時刻起，職缺顯示於網站清單及所屬欄目中。到達截止時刻立即隱藏，詳細頁和公開介面均回傳 404。兩個時間必須精確到秒且截止晚於開放。有效期內，公開介面的 `data.job` 只包含以上三個欄位。請勿讓反向代理快取這些回應。

## 發佈下載檔案 {#downloads}

開啟 `CMS_WEB=true`。作者在[媒體庫](./admin.md)上傳檔案，在內容中選擇公開下載，單頁識別碼留空。選擇自己的 1 至 8 個檔案放入 `download_ids`。內部資料放入 `attachment_ids`。兩組不能重疊。以下範例使用模型 3 和作者自己的檔案編號。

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

作者與審核者在詳細資料預覽中核對檔名和編號。審核通過後，訪客從文章頁下載。網址 `/cms/entries/{entry}/revisions/{revision}/downloads/{file}` 只接受目前公開修訂中核准的編號。公開 API 不列出檔案。修改草稿不影響已發佈的下載，刪除仍被線上引用的檔案會回傳 409。撤稿或換版後舊網址回傳 404。還原歷史修訂需要保留原檔並重新審核。已下載的副本無法撤回。

## 頁首與頁尾導覽 {#navigation}

先[發佈內容](#review)並[啟用網頁](#site)。在 `/admin/cms-header` 和 `/admin/cms-footer` 分別管理兩棵樹。按需授予 `cms.header.*` 和 `cms.footer.*` 下的個別操作權限。選取內容還需要 `cms.entry.view_any`。修改導覽可直接變更網站連結，建議只授權網站編輯。

例如先向 `POST /cms-header` 傳送 `{"title":"公司","visible":true}` 建立群組。再向同一介面提交以下連結，將 7 換成群組編號，12 換成自己目前已發佈的內容編號。頁尾用 `POST /cms-footer` 單獨建立，不能跨區指定上層。

```json
{"title":"About","parent_id":7,"entry_id":12,"visible":true}
```

目標只能選站內內容。框架用具名路由產生單頁或文章網址。沒有可見連結的群組自動隱藏。隱藏父項或撤下父項指向的內容會隱藏整個分支。依[同層排序](#ordering)提交完整的同層編號與版本，分別使用 `/cms-header/reorder` 和 `/cms-footer/reorder`。切換群組可按 Enter 或空白鍵。

## 彙整其他模組的公開內容 {#public-sources}

啟用 `CMS_WEB=true` 後，CMS 首頁會顯示已啟用的公開來源。部落格按發佈時間列出最新文章，論壇按回覆數列出公開主題，點選即可進入原模組。文章撤稿或版區權限變更後，下一次存取即可看到結果。

啟用 `CMS_PUBLIC_API=true` 後，可用 `GET /api/v1/cms/sources/blog` 或 `GET /api/v1/cms/sources/forum` 取得最多 20 筆摘要。回應包含編號、標題、摘要、標準路徑及來源記錄的發佈時間。停用或未知的來源會傳回 404。部落格自己的公開 API 由獨立設定控制。

應用程式或模組可在 Provider 中向 `openrust_admin::PublicContentSources` 登記 `PublicContentSource`。替來源選用唯一名稱，讓讀取函式沿用該模組的匿名存取權限，並傳回同源標準路徑。CMS 會透過應用程式容器呼叫這些公開投影。

## 新增與移動 {#sections}

按需授予 `cms.section.view_any`、`view`、`create`、`update` 與 `delete`，每項均以 `cms.section.` 開頭。每個帳號只能管理自己的欄目。向 `POST /cms-sections` 提交以下內容。名稱必填，最多 100 個字元。簡介可留空，最多 500 個字元。

```json
{"title":"News","parent_id":0,"description":"Press releases"}
```

`parent_id` 為 0 表示頂層。用新增記錄的編號作為上層即可新增子欄目。用 `GET /cms-sections?tree=1` 檢視樹狀結構。向 `PATCH /cms-sections/7` 提交 `{"parent_id":2,"versions":{"7":1}}` 移動分支，請換成實際編號和目前版本。不能移至自身、後代或其他帳號的欄目下。先移動或刪除子欄目再刪除父欄目。

## 同層排序 {#ordering}

依[樹狀資源](admin.md#category-tree)的排序方式調整同一上層下的欄目。呼叫 `POST /cms-sections/reorder` 時，傳入 `parent`、依目標順序排列的全部同層 `ids` 與每個編號的 `versions`。遇到 409 時重新讀取，確認變更後再操作。
