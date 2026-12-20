# 論壇

依[模組安裝步驟](modules.md#installation)執行 `./artisan install:forum`，重新編譯、遷移並授權。管理頁面為 `/admin/forum-topics`。下文的後台路徑相對於[工作階段 API](admin.md#api) 前綴 `/api/admin/v1`。

作者透過 `POST /forum-topics` 建立自己的草稿，提供 `title`、`content` 和類型 `kind`，例如 `discussion`。編輯時提交目前[版本號](admin.md#record-version)。論壇使用版本號偵測並行修改。

## 版面與版主 {#boards}

在 `forum-boards` 維護版面樹。把 `forum.board.assign` 和 `forum.board.remove` 分配給版面管理員。版主需要明確的版面授權和 `forum.moderation.view_any`，父版授權不傳遞給子版。作者使用 `forum.topic.post`，攜帶 `board_id` 和草稿版本發佈。已關閉版面拒絕新主題。發佈後不能透過編輯或刪除草稿繞過版主管理。在 `forum-moderation` 分別授予 `lock`、`unlock`、`move`。移動時需同時具備來源和目標版面權限，移動後保留鎖定狀態。勾選了無權操作的主題會整批復原。

## 主題回覆 {#replies}

網頁介面 `GET /forum/topics/{topic}/replies?after=0` 與 `POST /forum/topics/{topic}/replies` 共用應用程式工作階段。訪客可讀公開版，會員可讀會員版並攜帶 CSRF 權杖回覆。提交 `content`、穩定的 `request_id`（16 至 64 個小寫英文字母、數字或連字號）和選填的 `quoted_floor`。首次寫入回傳 201，同一作者在同一主題重複相同請求回傳 200 和原樓層，重用識別碼但更換內容回傳 409。每次最多讀取 30 筆可見回覆，使用最後一個樓層號繼續。版主依實際授權版面使用 `forum.reply.hide` 和 `forum.reply.show_reply` 隱藏或恢復回覆，隱藏後保留樓層號。
