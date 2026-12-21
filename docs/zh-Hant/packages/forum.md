# 論壇

依[模組安裝步驟](modules.md#installation)執行 `./artisan install:forum`，重新編譯、遷移並授權。管理頁面為 `/admin/forum-topics`。下文的後台路徑相對於[工作階段 API](admin.md#api) 前綴 `/api/admin/v1`。

作者透過 `POST /forum-topics` 建立自己的草稿，提供 `title`、`content` 和類型 `kind`，例如 `discussion`。編輯時提交目前[版本號](admin.md#record-version)。論壇使用版本號偵測並行修改。

## 版面與版主 {#boards}

在 `forum-boards` 維護版面樹。把 `forum.board.assign` 和 `forum.board.remove` 分配給版面管理員。版主需要明確的版面授權和 `forum.moderation.view_any`，父版授權不傳遞給子版。作者使用 `forum.topic.post`，攜帶 `board_id` 和草稿版本發佈。已關閉版面拒絕新主題。發佈後不能透過編輯或刪除草稿繞過版主管理。在 `forum-moderation` 分別授予 `lock`、`unlock`、`move`。移動時需同時具備來源和目標版面權限，移動後保留鎖定狀態。勾選了無權操作的主題會整批復原。

授予 `forum.board.view_any` 和 `forum.board.fields.moderator_ids.read` 後，可以在版面管理中按現任版主篩選。`GET /forum-boards/options/moderator_ids?filter=1&search=Lee` 回傳候選。用 `GET /forum-boards?related[moderator_ids]=2` 查看直接分配給成員 2 的版面。加上 `tree=1` 後，`data` 保留完整可見目錄，`matched_ids` 只含直接符合的編號。上層版面用於定位，不代表該成員擁有上層版面權限。請透過分配和移除動作變更版主。

## 瀏覽版塊與主題 {#reading}

升級既有論壇後先執行 `./artisan module:migrate Forum --force`，既有版塊預設不鎖定。開啟 `/forum` 瀏覽分區，進入 `/forum/boards/{board}` 查看子版和主題，在 `/forum/topics/{topic}` 閱讀正文與回覆。無需 JavaScript。子版按排序值與編號每頁 30 個，主題每頁 20 則，置頂在前，各組按編號倒序，回覆按樓層每頁 30 則。使用頁面上的換頁連結繼續。

訪客只能閱讀整條路徑皆為 `public` 的內容。路徑中包含 `members` 時需要登入，任何一級為 `closed` 時網頁與回覆介面皆回傳 404。移動版塊會改變存取範圍。版主授權仍以實際版塊為準。

在版塊編輯頁開啟 `locked` 後可繼續閱讀，向本版發文、移入主題或新增回覆會回傳 409。子版單獨設定。解除版塊鎖定不會解鎖單獨鎖定的主題。

## 關注與收藏主題 {#marks}

重新編譯後執行 `./artisan module:migrate Forum --force`。登入成員可在主題頁關注討論或收藏主題，在 `/forum/marks/follow` 查看我的關注，在 `/forum/marks/bookmark` 查看我的收藏。取消收藏不影響關注。

向 `POST /forum/topics/{topic}/marks/{kind}` 提交帶 CSRF 權杖的工作階段表單，`kind` 取 `follow` 或 `bookmark`。`enabled` 傳 `1` 新增，傳 `0` 取消，重複提交保持相同狀態。成功後回到主題。個人清單依新增順序倒排，每頁檢查 20 筆記錄，目前不可見的主題會隱藏。空頁仍可沿下一頁連結繼續。合併主題時，兩類記錄隨主題轉移到目標，重複項只保留一筆。

## 提及與通知 {#inbox}

在主題內文或回覆中輸入作者旁的成員識別碼，例如 `@#2`，用空格與文字分開。系統辨識前十個不同的正整數成員編號。作者不會收到自己的提醒。同一則回覆既提及了你又來自你關注的主題時，只收到一則通知。單獨收藏不會收到提醒。

內容首次可見時儲存通知。待審、駁回和重複請求不會傳送提醒。編輯和恢復已隱藏回覆也不會重複通知。通知不複製發文內容。開啟 `/forum/inbox?unread=1` 查看未讀通知。點選連結時重新檢查存取權限。標為已讀會同步更新[後台收件匣](admin.md)裡的同一筆 `forum.interaction` 記錄。

## 傳送私訊 {#direct}

官方 `forum` 預設透過 `admin-api` 包含聊天室。執行 `./artisan migrate --force` 建立聊天室資料表。要即時接收訊息，請設定 [Reverb](reverb.md)。登入成員可以在其他作者的主題或回覆旁點選「傳送私訊」。自訂宿主未載入聊天室時，論壇不顯示私訊入口。

在對話中點選「封鎖私訊」，雙方就不能再互發新訊息，既有記錄仍可查看。只有設定封鎖的人能解除自己的封鎖。公共房間的存取權限不變。

聊天室使用目前的工作階段和 CSRF 權杖。向 `POST /chat/blocks/{id}` 提交 `{"blocked":true}` 或 `{"blocked":false}`。向 `POST /chat/messages/direct/{id}` 提交內文 `body`，重試同一則訊息時沿用 `request_id`。識別碼由 16～64 個 ASCII 小寫字母、數字或連字號組成。重複提交原訊息回傳 200 和原記錄，更換收件者或內文沿用同一識別碼回傳 409。私人頻道只提示重新整理。瀏覽器重新連線後重新取得歷史，依訊息編號去重。

## 主題回覆 {#replies}

網頁介面 `GET /forum/topics/{topic}/replies?after=0` 與 `POST /forum/topics/{topic}/replies` 共用應用程式工作階段。訪客可讀公開版，會員可讀會員版並攜帶 CSRF 權杖回覆。提交 `content`、穩定的 `request_id`（16 至 64 個小寫英文字母、數字或連字號）和選填的 `quoted_floor`。首次寫入回傳 201，同一作者在同一主題重複相同請求回傳 200 和原樓層，重用識別碼但更換內容回傳 409。每次最多讀取 30 筆可見回覆，使用最後一個樓層號繼續。版主依實際授權版面使用 `forum.reply.hide` 和 `forum.reply.show_reply` 隱藏或恢復回覆，隱藏後保留樓層號。

## 檢舉與處理 {#reports}

更新後執行 `./artisan module:migrate Forum --force`。登入會員在主題或樓層展開「檢舉」，提交 1～500 字的理由。表單向 `POST /forum/topics/{topic}/reports/{floor}` 提交 CSRF 權杖和 `reason`。樓層 0 代表主題。首次提交保留當時的內文與版塊。對同一物件重複提交相同理由不會新增紀錄，更改理由回傳 409。不能檢舉自己的內容或看不到的樓層。

在 `/admin/forum-reports` 使用理由搜尋，按檢舉時的版塊、主題或進度篩選。版主需要目前版塊授權、`forum.report.view_any` 和 `forum.report.view`，檢舉人和原作者不能處理自己的案件。移動主題後由新版塊的版主負責。

按職責分配 `forum.report.accept`、`refer`、`dismiss`、`close_topic`、`close_reply`（後四項也使用 `forum.report.` 前綴）。受理後轉處置，或在結案前駁回。每步提交目前版本和 `decision`。鎖文結案另需 `forum.moderation` 的列表、查看和鎖文權限，隱藏回覆結案另需 `forum.reply` 的列表、查看和隱藏權限。目標版本改變時結案回傳 409，請複核後處理。結案保留處理人、說明、結果和時間。

## 置頂、精華與搜尋 {#highlights}

版主工作台 `/admin/forum-moderation` 可按作者、鎖文狀態、置頂和精華篩選。向有本版權限的版主分別授予 `forum.moderation.pin`、`forum.moderation.feature`。選擇主題後設定相應開關，支援批次操作。呼叫動作 API 時傳入 `enabled` 布林值和目前紀錄版本。重複設定相同狀態或版本過期回傳 409。

版塊內搜尋會查詢標題、內文和可見樓層，支援中文和最多 100 個字元的字面子字串。`%` 和 `_` 按一般字元比對。勾選「精華」可進一步縮小結果。例如 `/forum/boards/7?search=入門&featured=1`。使用頁面連結換頁可保留篩選條件。

## 合併主題與修復統計 {#merge}

更新後執行 `./artisan module:migrate Forum --force`。在版主工作台對來源主題執行 `merge`，傳入來源版本、目標編號 `target_id` 和目標版本 `target_version`。操作需要兩個版塊的版主授權、`forum.moderation.merge`、移動及查看主題、列表及查看回覆和查看檢舉列表權限。合併前請確認目標受眾。將會員版內容合併至公開版會讓訪客看到移入的可見內容。

來源標題和內文成為目標中的一層回覆，後續樓層、引用、隱藏狀態和作者隨之保留。舊網頁連結在目標可讀時重新導向，存取受限回傳 404。合併無法從工作台復原。若目標鎖定、來源有未結案檢舉、版本過期或同一作者的回覆請求識別碼衝突，回傳 409。已有合併紀錄時，直接回復舊連結遷移會失敗，以免遺失對應關係。

授予 `forum.moderation.recount` 後可執行 `recount` 重建已分配樓層和最後一層的回覆時間。隱藏樓層繼續占號。版內搜尋直接讀取目前資料，合併後搜尋原文會找到目標主題。

## 編輯回覆與查看歷史 {#edits}

升級後執行 `./artisan module:migrate Forum --force`。在允許回覆的主題中，作者可展開自己可見樓層下的「編輯回覆」。表單向 `POST /forum/topics/{topic}/replies/{floor}/edit` 提交 CSRF 權杖、目前的 `version` 和 1～20000 字的 `content`。儲存後回到原樓層。遇到版本衝突會回傳 409，請重新整理後再核對內文。鎖定後禁止編輯，其他帳號或隱藏樓層回傳 404。

在版主工作台的回覆管理詳情中，可按時間軸查看最近十次編輯前的內文。主題移版後，歷史存取權隨版塊授權變化。公開頁面與回覆列表只展示目前內容。原發佈請求重試時仍須攜帶最初的內文和引用，重試不會覆蓋編輯結果。

## 主題與回覆附件 {#attachments}

發文者可在主題草稿中從自己的媒體庫選取最多 8 個檔案。選取需要 `admin.media.view`，直接上傳還需 `admin.media.upload`。發佈前請確認看板範圍。公開看板的訪客也能下載，移至公開看板會擴大可讀範圍。

送出回覆時可附帶 `"attachment_ids": [12, 23]`，編號須屬於本人且不能重複。重試要保留原附件集合，更換附件回傳 409。回覆清單的 `attachments` 只提供編號與名稱。編輯內文會保留原附件。

點選主題或樓層下方的檔名即可下載。下載網址為 `GET /forum/topics/{topic}/files/{floor}/{media}`，主題用 0 樓。每次下載都會核對目前看板和上層看板。回覆隱藏後不能下載，還原後重新依權限開放。合併後請使用目標主題對應樓層的新連結。已關聯的檔案無法直接從媒體庫刪除。

## 版面先審後發 {#review}

執行 `./artisan module:migrate Forum --force` 後，在接受投稿的版面開啟「先審後發」。此設定預設關閉，只對目前版面生效。新主題、新回覆及修改內文的回覆會進入待審核。開啟時已發佈的內容仍可見，關閉時不會自動放行待審核內容。

在版主工作台或回覆管理中篩選「待審核」。將版主指派給目前版面，並分別授予所需的 `forum.moderation.approve`、`forum.moderation.reject`、`forum.reply.approve` 或 `forum.reply.reject` 權限。版主不能審核自己的內容。審核操作需要目前版本，遇到 409 請重新整理並核對最新內容。

待審核和已拒絕的內容無法在前台閱讀、搜尋或下載附件。待審核回覆會占用樓層，回應在 `floor` 之外傳回 `state: "pending"`。編輯已發佈的回覆會暫時隱藏該樓層，再次通過才可見。無法透過還原隱藏回覆略過審核。

## 發文限流與防垃圾訊息 {#posting}

在應用環境中設定下列參數。如需自訂設定，執行 `./artisan vendor:publish --tag=forum-config` 後編輯 `config/forum.rs`。修改 Rust 設定後重新編譯，更新設定快取並重新啟動 HTTP 和 Worker 程序。

- `FORUM_POSTS_PER_MINUTE` 預設每個帳號每分鐘 60 次，跨版面共用，設為 0 關閉。送出主題、新增回覆或實際修改回覆內文都會占用額度。超額回傳 429，原回覆請求重試不重複扣減。預留額度後寫入資料庫失敗仍可能占用本次額度。
- `FORUM_MAX_LINKS` 預設 8。標題與內文合計出現的 `http://`、`https://` 超過上限時轉入[人工審核](#review)。設為 0 時只要包含這些連結就送審。
- `FORUM_REVIEW_TERMS` 預設為空。用英文逗號分隔最多 100 個字面關鍵詞，每個最多 256 位元組。比對忽略大小寫，即使版面允許直接發佈，符合條件仍須審核。

限流使用框架設定的快取。多副本需要共用支援原子鎖的儲存空間。預留額度時快取出錯回傳 503，清空計數會重設額度。

## 非同步執行版主決定 {#queued-review}

主題管理 `forum-moderation` 和回覆管理 `forum-replies` 都支援 Admin 的批次動作 `approve` 和 `reject`。例如，向 `POST /api/admin/v1/forum-moderation/bulk/approve/batches` 提交 `{"ids":[11,12],"versions":{"11":2,"12":3}}`。加入佇列的是版主作出的決定，不會將內容傳送給第三方。

請設定非同步佇列並執行批次遷移。使用資料庫佇列時啟動 `./artisan queue:work database --queue=default`。同步連線呼叫此端點會回傳 503。收到 202 表示已排入佇列，在相同路徑末尾加上 `/{batch}`，用 GET 查詢結果。Worker 重新檢查目前權限、版面、待審狀態與版本。已有決定、權限撤銷或內文修改都會使整批失敗。請先重新整理並複核目前內容，再作出新決定。

## 送審待發佈文字 {#screening}

根應用啟用 Forum 時會透過後台 API 引入[內容審核](./content-moderation.md)。配置支援文字的預設驅動，重新編譯並執行 `./artisan module:migrate Forum --force`。在版主工作台或回覆管理中確認記錄編號和版本。僅在允許向該驅動提供原文時執行命令。主題傳送標題與正文，回覆只傳送正文。附件不在送審範圍內。

```sh
./artisan forum:screen topic 11 2
./artisan forum:screen reply 35 1
```

命令等待驅動回傳。版主可在「機審建議」查看建議通過、需複核或建議拒絕，仍由版主[決定是否公開](#review)。人工決定會清除建議。版本不符、已有建議或人工已處理時命令失敗，重新讀取最新狀態再決定下一步。驅動失敗或只檢查了部分文字時不會憑放行結果發佈內容。並行呼叫可能重複產生供應商費用，同一版本最多保留一條建議。

## 版面處分與申訴 {#appeals}

執行 `./artisan module:migrate Forum --force`。版主在[檢舉處理](#reports)中選取因違規鎖定主題或隱藏回覆的已結案記錄，選擇「禁言」或「封禁」，填寫成員可見的理由和 1 至 525600 分鐘的期限。除版面授權和檢舉查看權限外，分別授予 `forum.report.mute` 或 `forum.report.ban`，以及 `forum.appeal.view_any` 和 `forum.appeal.view`。記錄版本變化、原內容已恢復、同案重複處分或該帳號在本版已有有效處分時，請重新核對記錄。

- 禁言期間，成員仍可閱讀和檢舉，不能在該版發佈主題、回覆或修改回覆。
- 封禁還會限制該帳號存取本版主題、搜尋、回覆和附件。其他版面不受影響。公開版面仍允許登出的訪客閱讀。
- 成員登入後可從論壇首頁進入 `/forum/appeals`，查看自己的處分和 UTC 截止時間。有效期內可提交一次申訴，最多 1000 個字元。覆核期間原限制繼續生效。

在「違規與申訴」按成員、版面、類型、處理進度或截止時間（Unix 秒）篩選。用 `forum.appeal.release` 提前解除限制，用 `forum.appeal.uphold` 維持決定。已申訴的記錄必須由同版另一位版主覆核。填寫處理說明並提交目前版本。過時版本回傳 409。到期後下次存取自動恢復，無需 Worker。處理進度保留歷史決定。解除或到期不會自動解鎖主題或恢復隱藏的回覆。

## 復原審核與論壇資料 {#recovery}

審核 Worker 中斷時，先查看批次狀態。資料庫佇列的保留期由 `DB_QUEUE_RETRY_AFTER` 控制，設定應長於 Worker 逾時。重新啟動 Worker，等待過期任務被處理。審核只自動嘗試一次。若批次已失敗，核對實際發佈結果、操作記錄、待審版本和版主權限。確認尚未執行且原決定仍有效後，用 `./artisan queue:retry-batch <批次編號>` 重試原批次。已生效或無法確定時，先對帳，避免再次提交。

主題和回覆的可見性由資料庫決定。前台回應帶有 `no-store`。反向代理應保留該設定，切勿跨成員重用頁面或附件。發文頻率計數獨立存在快取中。

1. 暫停所有寫入和排程，等執行中的任務完成後停止 Worker。記錄應用程式版本，妥善保管金鑰和設定，備份整個網站資料庫及同一時間點的私人檔案。預設本機檔案在 `storage/app/private`。使用物件儲存時保留對應版本。只匯出 `forum_*` 資料表會遺失使用者、授權、通知、媒體參照等關聯資料。
2. SQLite 可用 `VACUUM INTO` 建立新副本，MySQL 的 InnoDB 資料庫用 `mysqldump --single-transaction --quick --hex-blob`，PostgreSQL 用 `pg_dump -Fc`。將副本存放在網站公開目錄外，限制讀取。還原到新的空資料庫和獨立檔案目錄。SQLite 執行 `PRAGMA integrity_check`，MySQL 用 `mysql` 匯入，PostgreSQL 用 `pg_restore --single-transaction`。保留原資料庫和原檔案。
3. 在獨立環境啟動同版應用程式，隔離快取、佇列與對外傳送。核對遷移記錄、權限、樓層順序、參照和附件位元組。分別以訪客和成員下載私人附件。缺檔或越權時暫停切換。通過後一起切換資料庫與檔案設定並重新啟動程序。恢復寫入前可切回原站。若新站已接收寫入，先停寫並核對增量，再決定如何回復。
