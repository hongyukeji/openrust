# 部落格

依[模組安裝步驟](modules.md#installation)執行 `./artisan install:blog`，重新編譯、遷移並授權。管理頁面為 `/admin/blog-articles`。下文的後台路徑相對於[工作階段 API](admin.md#api) 前綴 `/api/admin/v1`。

## 草稿與修訂 {#drafts}

作者只能操作自己的草稿。更新第一版時向 `PATCH /blog-articles/7` 提交 `{"title":"新聞","versions":{"7":1}}`。後續操作使用新的[版本號](admin.md#record-version)。

啟用部落格後執行 `./artisan module:migrate Blog --force` 建立 `blog_article_revisions`。透過後台新增與儲存草稿時，同一交易會保存標題、摘要、內文、編輯者和時間。既有文章從下次儲存起累積歷史。詳細資料 `?blocks=1` 按版本由新到舊列出編號、時間和還原來源，每頁最多 20 筆。選擇「載入更多」可繼續檢視。API 傳回 `next_block_cursor` 時，用它請求同一筆記錄的 `?blocks=1&block_cursor=傳回值`。若期間有新版本，後台會重新載入第一頁。只有永久刪除文章才會一併刪除這些修訂。

例如，目前版本為 3，在清單點「還原草稿」，填寫來源版本 1。API 可向 `POST /blog-articles/7/actions/restore` 傳送 `{"source_revision":1,"versions":{"7":3}}`。還原成功產生第 4 版，保留第 2、3 版，作者不變。來源必須是本文章已儲存的更早版本。目前版本過期會傳回 409。請同時授予角色 `blog.article.restore` 和 `blog.article.update`，並允許編輯完整表單。既有角色需另行核對新增的操作權限。

### 暫存與還原文字 {#autosave}

在獨立的新增或編輯頁修改標題、摘要或內文，停止輸入約 900 毫秒後，後台會把改過的文字暫存到應用程式快取。暫存不提交文章、不增加版本，也不保存分類、附件或標籤。若另一位編輯先儲存，提交會回傳 409。等到頁面提示文字已暫存，在同一分頁重新整理，核對新版本後選擇「還原文字」或「捨棄暫存」。還原只會填回修改過的欄位，確認後仍須儲存。儲存成功會清除暫存。

暫存最多保留 24 小時。關閉分頁、清空快取或快取遭淘汰都可能導致無法還原。看到暫存無法使用時請先複製文字。多副本部署需要共用快取。

### 標籤維護與合併 {#tags}

執行 `./artisan module:migrate Blog --force` 後，在 `/admin/blog-tags` 按名稱搜尋、按啟用狀態篩選。識別碼 `slug` 在同一作者內唯一，可以留空，填寫時限 80 個小寫英文字母、數字、底線或連字號。說明最多 500 字。新標籤預設啟用。有關聯時不能直接停用或刪除，停用項不能再選入草稿。

有 `blog.article.view_any` 和 `blog.article.view` 的標籤檢視者可在詳細資料檢視本人可見的文章數、編號和標題，按頁載入。合併還要求 `blog.tag.view_any`、`blog.tag.view`、`blog.tag.update`、`blog.tag.merge` 和 `blog.article.update`。在來源標籤上選擇「合併標籤」，填入已啟用的目標編號和版本。

```http
POST /api/admin/v1/blog-tags/7/actions/merge
Content-Type: application/json

{"target_id":8,"target_revision":3,"versions":{"7":2}}
```

成功後來源停用，目標版本遞增，已經同時關聯兩者的文章只保留目標。每篇受影響草稿新增一個修訂，已發佈標籤快照保持原樣。版本過期、待審、預約中或有不可修改的引用時，整批回滾。重新啟用來源不會自動恢復舊關聯。

### 批次移動分類 {#move-category}

先授予作者 `blog.article.move_category`、`blog.article.update` 和完整表單的讀寫權限，包含分類、標籤等關聯的檢視權限。在草稿清單勾選文章，從已選記錄選單選擇「移動分類」，展開分類樹選擇目標。

`POST /blog-articles/bulk/move_category`

```json
{"ids":[7,9],"versions":{"7":3,"9":1},"category_id":12}
```

兩篇文章各增加一個版本，保留原作者、標籤、引用和內文。版本衝突或待審回傳 409，其他作者的草稿回傳 404，無效目標分類回傳 422。任一篇失敗，整批回滾。

## 送審與發布 {#review}

作者需要完整表單編輯權限、`blog.article.update` 和 `blog.article.submit`。儲存後向 `POST /blog-articles/7/actions/submit` 提交 `{"versions":{"7":3}}`，送審內文保存在當次修訂中。待審期間不能改稿、還原歷史或刪除。

向審核人授予 `blog.review.view_any`、`blog.review.view` 和 `blog.review.reject`。透過 `GET /blog-reviews` 和 `GET /blog-reviews/81` 檢視送審記錄，作者不能審核自己的稿件。退回時向 `POST /blog-reviews/81/actions/reject` 傳送 `{"versions":{"81":1},"reason":"請複核末段"}`，使用審核記錄編號和 `review_version`。批次退回用 `POST /blog-reviews/bulk/reject`，另傳 `ids` 和所有對應版本，任一項失敗則整批回滾。作者在草稿詳情檢視退回原因，修改並儲存後才能重新送審。

發佈與撤稿分別授權 `blog.review.publish` 和 `blog.review.withdraw`。向 `POST /blog-reviews/81/actions/publish` 提交 `{"versions":{"81":1}}` 發佈待審修訂。撤稿時使用最新 `review_version` 請求 `POST /blog-reviews/81/actions/withdraw`。批次操作按審核記錄編號傳入對應版本，任一衝突整批取消。刪除已發佈文章前先撤稿。

## 預約與通知 {#schedule}

授予 `blog.review.schedule` 和 `blog.review.publish` 後，在審核詳情中選擇「預約或改期」。向 `POST /blog-reviews/81/actions/schedule` 提交 `{"versions":{"81":1},"publish_at":"2030-04-19T07:30:00Z"}`。提交未來的 UTC 時間。改期使用最新審核版本。授予 `blog.review.cancel` 的編輯可向同一筆記錄的 `actions/cancel` 提交版本，回到待審。預約期間作者不能改稿，訪客繼續看到上個正式版本。

部署時執行 `./artisan module:migrate Blog --force`，每分鐘執行 `./artisan schedule:run`。`blog.publish` 複核原審核人的帳號、發佈權限、記錄範圍和版本。權限不足時保留預約並報錯，恢復權限後下一輪會再次嘗試。要阻止後續發佈請取消預約。模組可使用 `openrust_admin::ScheduledAction` 的 `capture` 和 `execute` 複用無參數、帶版本的非編輯動作。預約上下文只存入伺服器端受保護欄位，禁止從請求讀取。

退回、發佈或撤稿時，送審人收到一則 `blog.review` 站內訊息。只列出文章和版本編號，審核意見在有權查看的詳情中讀取。審核動作和訊息在同一資料庫交易中提交，預約、改期和重複執行不額外發信。

退回、發佈或撤稿也可以[交給 Worker](admin.md#queued-actions)。使用審核人工作階段，向 `POST /blog-reviews/bulk/reject/batches` 提交 `{"ids":[81,82],"versions":{"81":1,"82":1},"reason":"請補充來源"}`。發佈和撤稿將 `reject` 換成 `publish`、`withdraw` 並省略 `reason`。編號和版本來自送審記錄。任一篇已被處理或超出審核範圍，整批不生效。作者按篇收到審核訊息，提交人按批次收到回執。

## 訪客網頁與唯讀 API {#public}

唯讀 API 預設關閉。設定 `BLOG_PUBLIC_API=true` 並重新整理設定快取即可開啟。執行 `./artisan vendor:publish --tag=blog-config` 可自訂 `blog.public_api`，不影響訪客網頁和後台審核。

v1 清單與詳情按用戶端共用額度，最多可連續請求 60 次，每秒恢復 1 次。框架按已識別的使用者 ID 計數，訪客按用戶端 IP 計數。收到 429 時，請按 `Retry-After` 等待後重試。部落格網頁、CMS 和管理介面不占用此額度。多副本要共用預設快取儲存與鍵前綴。

訪客可瀏覽 `/blog`、`/blog/7`，預設 API 前綴下可請求 `/api/v1/articles?page=1`、`/api/v1/articles/7`。每頁顯示 20 篇摘要。改稿與重新送審期間保留目前公開版本，發佈替換稿後原版本歸檔。撤稿後從清單移除，網頁和 API 詳情都回傳 404。公開回應使用 `no-store`，不含審核意見、帳號編號或私人附件。

送審時記錄分類與標籤名稱。編輯可用 `?blocks=1` 檢查送審時的名稱。公開清單與詳情回傳可為空的 `category` 及名稱陣列 `tags`。之後改名不會影響已送審或已發佈的文章。如需上線新名稱，請儲存新版本並重新送審。

### 永久連結、譯文和訂閱來源 {#permalinks}

在 `.env` 中將 `APP_URL` 設為網站的公開網址。已發布文章使用 `/blog/7` 這類固定網址。修改標題不會改變網址。詳情頁透過 [Head](head.md) 輸出標準網址和 `BlogPosting` 結構化資料，忽略搜尋、語言和留言定位參數。

如需保留舊短名或關聯已翻譯的文章，可在 `.env` 中設定以下兩項。變更後更新設定快取並重新啟動常駐程序。

```dotenv
BLOG_ALIASES='{"first-post":7}'
BLOG_TRANSLATIONS='[{"en":7,"zh-Hans":8}]'
```

- 文章 7 公開時，`/blog/first-post` 會以 301 重新導向至 `/blog/7`。短名最長 160 個字元，可用英文字母、數字、連字號和底線，至少含一個字母。不能指定外部網址。
- 每組以 2～64 個標準語言標籤指向不同文章，每篇只能出現一次。至少兩篇公開時，頁面才會為本組公開版本互相輸出 `hreflang`，包含目前頁面。請自行撰寫並分別發布譯文。
- 將 `/blog/sitemap.xml` 提交給搜尋引擎。超過 1,000 篇時回傳索引，每頁 1,000 篇，最多 50,000 頁。RSS 2.0 訂閱網址為 `/blog/feed.xml`，包含最近發布的 20 篇文章及可用摘要。

這些入口直接讀取已發布修訂並回傳 `Cache-Control: no-store`。撤稿後原網址和舊短名均回傳 404，網站地圖、譯文連結和訂閱來源也移除該文章。無法撤回外部閱讀器已下載的副本。

### 搜尋已發佈文章 {#search}

在 `/blog` 輸入關鍵字，或請求 `/blog?search=相機&page=1`。啟用公開 API 後，`/api/v1/articles?search=相機&page=1` 使用相同的篩選和分頁。搜尋標題、摘要與內文中的連續文字，依發佈時間倒序排列。空白關鍵字清除篩選，`%` 和 `_` 按字面比對。超過 100 個字元或傳入陣列會回傳 422。

查詢使用主資料庫中目前公開的修訂，清單只回傳摘要欄位。尚未發佈的修改不會出現在結果中，撤稿後再次請求就看不到該篇文章。無須額外的索引服務。大型網站應依實際文章及併發量評估子字串查詢的成本。

### 收藏與按讚 {#reactions}

啟用部落格後執行 `./artisan module:migrate Blog --force` 建立 `blog_reactions`。已用應用程式預設工作階段登入的讀者可以在文章頁收藏、按讚或取消，訪客只看到讚數。前往 `/blog/reading/bookmarks` 可分頁查看及搜尋自己的收藏。撤稿後文章會從收藏清單消失。

自訂網頁可向 `POST /blog/7/reactions` 送出含 CSRF 權杖的表單。`kind` 使用 `bookmark` 或 `like`，`enabled` 使用 `1` 新增、`0` 取消。帳號取自工作階段。重複請求不會切換狀態，成功回傳 303 並重新導向文章，未公開的文章回傳 404。此網頁功能不依賴唯讀 API。

### 留言與回覆 {#comments}

執行 `./artisan module:migrate Blog --force` 建立 `blog_comments`。已登入的讀者可在公開文章頁留言或回覆。送出的文字先進入待審核清單。每則最多 4000 個字元，回覆樹最多 16 層。訪客只能看到已通過且上層均可見的留言，每頁 30 則。隱藏上層會一併隱藏下層並更新公開數量。恢復上層時，個別隱藏的下層仍不可見。

在後台開啟 `/admin/blog-comments`，按文章、使用者或狀態篩選。授予 `blog.comment.view_any` 及所需的 `view`、`approve`、`reject`、`reply`、`hide`、`show_comment` 權限，均使用 `blog.comment.` 前綴。駁回時須填寫理由。後台回覆也需審核，不能自行通過或駁回自己的留言。

自訂表單向 `POST /blog/7/comments` 送出 CSRF 權杖、`content` 及由 32 個英文字母與數字組成的 `request_id`。回覆另傳 `parent_id`。同一帳號在同一文章重試時沿用識別碼，不區分大小寫。更換內容或上層留言卻沿用識別碼會回傳 409。

### 處理留言檢舉 {#reports}

執行 `./artisan module:migrate Blog --force` 建立 `blog_comment_reports`。已登入的讀者可檢舉他人可見的留言。理由限 500 個字元。同一帳號對同一留言只保留首次檢舉，重複送出不會重開已結案的紀錄。

在 `/admin/blog-comment-reports` 查看檢舉。檢舉人及留言作者看不到這筆檢舉。授予審核人員 `blog.report.view_any`、`blog.report.view`、`blog.comment.view_any` 和 `blog.comment.view`，再依需求授予 `blog.report.dismiss`（駁回）或 `blog.report.uphold` 與 `blog.comment.hide`（採納並隱藏）。處理時填寫說明。採納會隱藏留言及其下層回覆，駁回不改變留言。

### 訂閱回覆與查看通知 {#notifications}

登入後在文章頁選擇「訂閱」。這篇文章下有人直接回覆你，或你是文章作者且有新留言時，留言首次通過審核會送出一則站內通知。兩種身分重疊只通知一次。自己的發言、隱藏後恢復的內容不會觸發新提醒。選擇「取消訂閱」停止後續提醒。

前往 `/blog/reading/notifications` 查看自己的通知並標記為已讀。這裡只顯示文章及留言編號。按一下連結可前往留言所在頁，已隱藏或撤稿的內容回傳 404。讀者不需要後台存取權。具備後台權限時，兩處共用已讀狀態。

## 備份文章與匯入草稿 {#archive}

在受信任的命令列環境操作。先遷移模組，再將作者 1 的文章 7 備份到私人目錄中的新檔案。最後一行示範在已有相同關聯資料的目標網站還原。

```sh
./artisan module:migrate Blog --force
./artisan blog:backup 7 /private/backups/7.json --author=1
./artisan blog:import /private/backups/7.json --author=1
```

備份儲存目前文字、參考資料及分類、標籤、封面和附件的關聯編號。檔案上限為 2 MiB，不會覆寫既有檔案。私人檔案本體需另行備份。跨站時先在目標網站準備分類、標籤和媒體，並核對或替換 `draft` 內的編號。以下範例將來源作者 72 對應至本站帳號 1。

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

- 必填 `--author`。目標帳號需有後台存取及文章列表權限。備份另需檢視、匯出及讀取各關聯的權限。匯入另需匯入、建立及所用關聯的權限。預設要求檔案作者與目標帳號相同。僅在明確對應時傳入 `--from-author`。
- `slug` 沿用[舊短名](#permalinks)規則，匯入時字母限小寫。原稿沒有舊短名時備份使用 `article-7` 這類預設值。請先檢查目標網站的短名及 `BLOG_ALIASES`。重複匯入、資源回收筒佔用短名、附件不屬於目標作者或子項無效時，匯入失敗且不會留下部分資料。
- 每次成功匯入都新增一篇草稿及首版修訂，保留既有資料。核對並通過審核後，舊網址才會 301 重新導向。匯入範圍不含歷史修訂、審核紀錄、留言和帳號憑證。
