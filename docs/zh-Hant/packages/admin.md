# 管理後台與管理 API

`vendor/openrust-admin` 同時提供管理後台、Rust 資源開發框架、遷移與管理 API。完整模式提供 `/admin`，介面資源嵌入程式。使用獨立前端時，純 API 模式提供相同的資料與授權介面。目前使用應用程式的 `users` 資料表、整數主鍵與 Web 工作階段。

業務模組的建立、組合安裝與停用見[模組化開發](modules.md)。

## 啟用與授權 {#installation}

在應用程式根目錄執行以下命令。只需要 API 時，將第一行換成 `./artisan install:admin --api-only`。Windows 使用 `artisan.bat`。請將 `42` 換成現有使用者編號。

```sh
./artisan install:admin
cargo build --locked
./artisan migrate
./artisan admin:user 42
```

兩種模式都編譯框架驅動和官方擴充套件，包含設定、稽核、站內訊息、Excel 和資源產生器。快取、佇列和儲存沿用應用程式設定。使用外部服務時再設定連線和憑證，宿主登入路由仍由宿主發布。

後台預設關閉 Telescope 請求收集，避免向業務佇列寫入診斷工作。需要收集時設定 `TELESCOPE_ENABLED=true`，更新設定快取並重新啟動常駐程序。應用程式明確設定優先。

Cargo 套件名稱為 `openrust-admin`，Rust 中使用 `openrust_admin`。

重新啟動應用程式後，使用該帳號的電子郵件與密碼登入。遷移會建立 `admin_roles`、`admin_role_users`、`admin_role_permissions`、`admin_menus` 和 `admin_media`。`admin:user` 將使用者加入內建管理員角色，並將目前註冊的能力授予這個共用角色。新增資源後再次執行命令，會影響所有內建管理員。應用程式定義的 Gate 仍會生效。

新應用程式還沒有使用者時，將最後一行換成 `./artisan admin:user --create`。依提示輸入姓名、電子郵件和密碼，再確認建立。密碼預設至少 6 個字元，最多 72 位元組。建立使用者和授予管理角色在同一交易中完成。已註冊的電子郵件請使用原使用者編號授權。

在終端機執行 `./artisan admin:user` 可依提示輸入現有使用者編號並確認授權。自動化部署時使用 `./artisan admin:user 42 --no-interaction`，省略編號會失敗。

### 停用與原位重新安裝 {#disable-reinstall}

用 `./artisan install:list` 比對清單和目前的執行檔。完整後台用 `./artisan uninstall:admin --dry-run` 預覽，單獨安裝的純 API 用 `./artisan uninstall:admin --api-only --dry-run`。部落格、論壇和完整後台都依賴 `admin-api`。若要完全停用 API，先逐一停用依賴它的功能。僅停用 `admin` 時，如果還有依賴方，管理 API 仍然可用。

等候待處理工作全部完成，停止所有應用程式副本、產生工作的一方、排程器和 Worker 後才能確認 `--offline`。使用其他佇列連線時按[擴充套件管理說明](../digging-deeper/packages.md)補齊。完整後台執行 `./artisan uninstall:admin --offline --no-interaction`，純 API 另加 `--api-only`。執行 `cargo build --locked`，核對 `install:list` 後重新啟動服務。角色指派、遷移紀錄、資料和已發布檔案均保留。部署時另行移除不再需要的公開檔案。

恢復時用原安裝命令重新啟用，重新編譯並執行待處理的遷移。已有管理員保留原角色，新增能力按需核對授權。

### 管理員忘記密碼怎麼辦？ {#password-recovery}

具應用程式終端機權限的維護人員可執行 `./artisan admin:reset-password 42`，將 42 換成未停用的內建管理員使用者編號。輸入兩次新密碼後確認，預設取消。輸入不回顯，遵循後台密碼原則、最多 72 位元組且須與原密碼不同。指令拒絕從參數、管線或非互動模式接收密碼。

成功後請重新登入。原有本機工作階段在下一次請求時失效，記住登入權杖和此信箱在預設資料表中的待用重設連結一併撤銷。若連結已被領取、帳號或密碼在確認前變更，先核對狀態再重試。啟用活動日誌時，檢查 `admin.console.password.reset`。稽核寫入失敗會另行提示，已提交的密碼仍然生效。

使用宿主驗證（例如 Fortify）、自訂密碼重設服務或外部身分來源的網站請走對應的復原流程。此指令不處理外部權杖。

### 發布自訂檔案 {#publish-overrides}

安裝後可直接使用內建介面。需要自訂時才發布對應檔案。執行 `./artisan vendor:publish --tag=admin-config` 產生 `config/admin.rs`。在 `config/mod.rs` 宣告 `mod admin;`，回傳設定對照表前加入 `values.insert("admin".into(), admin::load(env)?);`。已有 `admin` 設定時手動合併，避免覆寫自訂內容。重新建置並更新設定快取。

系統品牌設定會覆蓋應用程式預設值，個人主色優先於系統主色。清除個人偏好後恢復系統主色。若只需修改部落格文章的英文標題標籤，在 `lang/vendor/blog/en/admin.json` 中寫入 `{"articles":{"fields":{"title":"Editorial headline"}}}`。其他欄位仍使用模組翻譯，其他語言不受影響。

`./artisan vendor:publish --tag=admin-lang` 將伺服器端分類譯文發布到應用程式語言目錄下的 `vendor/admin`。語言目錄須位於應用程式內。瀏覽器介面用語隨前端檔案提供。

介面模式下，`admin-views` 標籤發布 `resources/views/vendor/admin/app.blade.html`。自訂 Blade 外殼時保留變數跳脫、掛載節點、資料屬性和指令碼。`admin-assets` 將已編譯的介面發布到公開目錄下的 `vendor/admin`，同名檔案優先於內建資源。重複發布會保留已有檔案，升級後請比對自訂內容並整組更新資源。純 API 模式不發布外殼和前端資源。從介面模式切換時，先核對自訂內容，再從部署目錄移除不再需要的公開檔案。

## 介面語言 {#language}

內建管理頁面會跟隨框架選定的請求語言，包括角色、任職、設定、附件、訊息和操作日誌，支援 18 種內建語言。使用預設語言協商設定時，開啟 `/admin?locale=ar` 可預覽從右至左的版面。後台內部導覽會保留明確選取的語言。應用程式定義的資源、欄位、動作和自訂選單名稱依原文顯示。應用程式資料和伺服器傳回的訊息可能使用其他語言。

為資源宣告 `Resource::TRANSLATIONS`，例如 `blog::admin.articles`。在模組 Provider 中透過 `load_bundled_translations_from` 註冊語言檔。以 `articles` 為前綴，`label` 表示選單名稱，`fields.title` 表示標題欄位名稱，`options.kind.question` 表示一個選項。選單和 HTTP Schema 依請求語言顯示，已自訂的選單名稱和儲存的字典優先，缺少譯文時保留宣告的文案。透過後台網址明確選取語言後，內建用戶端讀取選單、Schema 等管理 API 時沿用該語言。CMS、部落格與論壇內建英文、簡體中文與繁體中文。切換語言不改變欄位鍵和送出的值。

## 使用者名稱、手機號碼或電子郵件登入 {#login-fields}

直接開啟包含篩選條件的後台連結，登入後會回到有權存取的頁面。工作階段失效時，後台會提示重新登入，不會自動重送未儲存的請求。權限變更後，重新載入選單會移除已無權存取的分頁。帳號失去後台存取權時，重新整理頁面會傳回 HTTP 403，仍可返回網站首頁或登出後切換帳號。

預設使用者資料表只有電子郵件可用於登入。若應用程式已有唯一的 `users.username` 和 `users.phone` 文字欄位，在 `config/mod.rs` 的 `admin` 設定中加入 `"login_fields": ["email", "username", "phone"]`，重新編譯並更新設定快取。只加入已存在且由應用程式管理的登入欄位。手機號碼按儲存格式比對，仍需密碼。可修改的顯示名稱 `name` 不用於登入。

若要允許內建管理員維護登入識別資料，請在相同設定中明確加入 `"member_fields": ["username", "phone"]`。只可維護 `login_fields` 同時啟用的使用者名稱與手機號碼。若應用程式使用手機驗證或找回密碼，請由應用程式維護該欄位。`GET /roles/members` 的 `data.member_fields` 列出可寫欄位。新增或修改成員時隨 `name` 提交，省略保留原值。使用者名稱為 1～64 個字元，以字母（含漢字）或底線開頭，後續還可用數字、點和連字號；手機號碼為 7～15 位數字，可帶前導 `+`。與其他帳號的登入識別資料衝突時傳回 409。

建立帳號時一律要填寫宿主信箱，並須符合目前的登入政策。查看 `GET /roles/members` 的 `data.initial_identifiers`。值為 `null` 時信箱即可用來登入，非空陣列如 `["username","phone"]` 表示還須至少填寫其中一項。空陣列表示應先在宿主系統建立帳號，再分配角色。提交時以最新政策為準，舊表單收到 422 時請重新整理清單核對所需資料。

直接登入時，`GET /session` 的 `data.login_fields` 列出可用識別方式。向 `POST /login` 提交 `{"login":"admin","password":"…"}`，只有啟用電子郵件登入時才可沿用 `email` 和 `password`。若同一輸入符合多個使用者，登入會回傳 401。同一帳號的三種登入方式共用密碼錯誤次數限制。

**內建登入圖形驗證**

在註冊與安全中啟用 `login_captcha`，預設關閉。啟用後，密碼登入和傳送簡訊或電子郵件驗證碼前都要先完成五位數字驗證。可以換圖或聽語音。提交已收到的簡訊或電子郵件驗證碼時無須再次答題。宿主接管登入時由宿主決定驗證流程。圖形驗證是輔助措施，請保留登入限流與適用的雙因素驗證。

獨立用戶端先讀 `GET /session`。當 `data.login_captcha` 為真，使用同一工作階段與 CSRF 權杖向 `POST /login/captcha` 傳送 `{}`。顯示 `data.image`（PNG）並提供 `data.audio`（WAV）播放入口。在 `POST /login` 的密碼請求或 `POST /login/code` 的發碼請求中，`captcha_id` 傳 `data.id`，`captcha` 傳五位字串，保留開頭的零。有效期 120 秒，換圖使原題失效。每題只能提交一次，答錯或過期回傳 422，登入失敗後重新取圖。多副本請共用工作階段和支援原子新增的快取。

`admin` 內建 [captcha-rs](https://github.com/samirdjelal/captcha-rs) 算繪器。純 API 可用 `cargo build --locked --features admin-api,openrust-admin/captcha` 啟用，或向容器繫結 `dyn openrust_admin::security::LoginCaptcha`。自訂 `generate()` 在線程池執行，回傳 `Result<CaptchaPrompt, HttpError>`。同模組的 `CaptchaPrompt` 包含僅供伺服器使用的 `answer`、PNG 與 WAV 的 Base64 資料 URI。請勿把答案寫入日誌或媒體中繼資料。

## 使用 Fortify 登入 {#fortify}

後台預設透過 `admin-api` 編譯 Fortify。新專案尚未註冊宿主驗證時，後台仍使用內建登入。要接管登入，請依照 [Fortify 安裝指南](fortify.md) 執行 `./artisan fortify:install`，檢查宿主的電子郵件驗證和檢視設定，重新編譯、執行遷移並重新啟動應用程式。宿主接管後，`POST /api/admin/v1/login` 回傳 404。請先確認宿主帳號可以登入且已獲後台授權。

如需關閉通行密鑰，從 `config/fortify.rs` 的 `features` 移除 `passkeys`，重新建置、更新設定快取並重新啟動程序。密碼和雙因素登入仍由宿主管理。保留原憑證、應用程式金鑰、使用者識別金鑰與 RP ID，重新啟用時沿用原設定。後台仍依賴 Fortify 時，`uninstall:fortify` 會列出相依鏈。

宿主同時註冊 `login.store` 與 `password.request` 時，訪客在密碼登入框下可點選**忘記密碼？**，進入宿主的密碼重設頁面。入口遵循宿主路由前綴。關閉宿主檢視、未註冊重設頁面或正在進行雙因素驗證時，後台隱藏該連結。獨立用戶端可從 `GET /session` 的 `data.host_methods.forgot_password` 讀取可用路徑，請勿自行組合網址。

啟用 Fortify 後，後台使用宿主的登入流程。已開啟雙因素驗證的使用者輸入密碼後，再輸入動態驗證碼，或選擇使用復原碼。每組復原碼只能成功使用一次。

獨立前端先讀取 `GET /session`。當 `login` 有值時，向該同源網址提交電子郵件和密碼。若回應中 `data.two_factor` 為 `true`，重新讀取工作階段，向 `challenge` 網址提交 `code` 或 `recovery_code`。每次提交都使用最新的 `csrf_token` 設定 `X-CSRF-TOKEN`。驗證成功傳回 204，再讀取工作階段，確認 `allowed` 為 `true` 後進入後台。

啟用 [Fortify 通行密鑰](fortify.md#passkeys)，執行遷移，設定後台的精確 Origin 與 RP ID。在 HTTPS 或 localhost 下，從頭像選單進入「修改密碼」，填寫通行密鑰名稱、確認目前密碼並依裝置提示操作。登出後選擇「使用通行密鑰登入」。註冊入口依賴宿主的密碼修改與確認路由。憑證由宿主儲存，後台在登入後重新核對 `allowed`。

獨立用戶端讀取 `GET /session`：宿主路由齊全時，訪客使用 `host_methods.passkey`，獲准使用者使用 `host_methods.register`。將 `options` 與 `submit` 傳給官方 Passkeys 用戶端，註冊前先向 `confirm` 提交目前密碼。宿主認證請求攜帶 `X-OpenRust-Admin: 1` 以記錄後台操作稽核。第三方登入使用 `host_methods.providers` 中的連結，須設定 `user.socialite.providers` 並註冊宿主命名路由 `user.providers.redirect`。回呼、二次驗證與最終跳轉由宿主管理。

入口僅在獲准成員的 `GET /session` 提供 `host_methods.two_factor` 時可見，使用已開啟 `confirmPassword` 的 [Fortify](fortify.md) 網頁路由。在個人資料的「雙因素驗證」區驗證目前密碼，用驗證器新增密鑰並輸入動態驗證碼。中斷後可重新驗證密碼繼續設定。請離線保存八個一次性復原碼。關閉面板、離開頁面或等待兩分鐘後，頁面會清除顯示的內容。重新產生會立即作廢全部舊碼，也可在此停用雙因素驗證。

請完整使用回傳的第三方登入連結，保留 `from_admin=1`。它僅用於關聯發起登入的工作階段。啟用 Activitylog 後，回呼成功且具備後台權限時記錄 `admin.api.login`，操作為 `socialite`，狀態為實際重新導向狀態碼。第三方身分本身不授予後台權限。專用後台可將 `fortify.redirects.login` 設為 `/admin`，這會影響宿主所有登入的重新導向目標。

登入重新導向後，若網站從 `user.socialite.providers` 移除該提供者，停用期間抵達的相符回呼會遭拒並消耗這次授權流程。恢復提供者後，請從登入頁重新發起授權。原帳號與綁定會保留，後台仍會檢查目前權限。

## 接入宿主 OIDC 登入 {#oidc}

先依 [OIDC](oidc.md) 設定提供者並實作宿主的固定登入與回呼路由。以 `work` 為例，將兩個 GET 路由分別命名為 `oidc.work.redirect` 和 `oidc.work.callback`，在 `config/admin.rs` 中設定 `"oidc_providers": ["work"]`。回呼路徑須與提供者登記的 `redirect` 路徑一致。宿主負責驗證回呼，只憑已驗證的簽發者與主體尋找既有綁定。登入成功後仍須具備 `admin.access` 且未被停權。

設定為 `null` 以外的值（包括空陣列）表示由宿主接管。即使沒有可用的提供者，也不會重新開放內建密碼、驗證碼登入或密碼修改。設為 `null` 表示取消 OIDC 接管，既有 Fortify 或 `login.store` 仍然生效。若只使用 OIDC，登入頁只提供可用的第三方入口。與宿主密碼登入並用時，保留宿主的 `login.store`。登入連結沿用 `from_admin=1`，啟用 Activitylog 後可用 `oidc` 篩選成功的後台登入。

後台清單只控制入口顯示。停用身分提供者時，還要在宿主關閉對應的登入和回呼路由。更新設定快取並重新啟動常駐服務。

## 角色與選單 {#roles}

在「使用者管理」中依姓名或使用者編號查找帳號，點選「編輯」逐項新增或移除角色。入口沿用角色選單的群組，直接網址是 `/admin/roles?tab=members`。清單顯示除自己外的應用程式使用者，包括尚未具有後台角色的使用者。只顯示你有權指派的角色，空白不代表對方沒有其他權限。

有組織資料時，寬螢幕左側顯示組織樹。搜尋部門會保留上層路徑，點選節點篩選成員，點「全部」清除任職條件。窄螢幕從篩選區選擇任職。切換螢幕寬度或重新整理頁面會保留選擇，成員可見範圍和分頁由伺服器控制。

手機上點擊篩選按鈕即可展開或收合狀態、角色、群組和可用的任職與日期條件。收合後保留條件，按鈕會顯示生效的條件數。點擊重設清除條件。獨立編輯頁的儲存與返回清單按鈕在捲動時保留在頁面底部。

「使用者分組」與使用者管理共用 `admin.users.manage`。執行 `./artisan migrate` 後，向 `POST /roles/groups` 提交 `{"name":"編輯部","code":"editors","enabled":true}`，可附加 `description`。識別碼僅接受 1～64 位英文字母、數字、底線或短橫線，統一儲存為小寫。用 `GET /roles/groups` 查看人數，向 `/roles/groups/{record}` 傳送 `PUT` 更新或 `DELETE` 刪除空組。查詢組內成員與候選人用 `GET /roles/groups/{record}/members` 與 `GET /roles/groups/{record}/candidates`，支援 `search`、`page` 和 `per_page`。向成員位址傳送 `PUT` 加入或 `DELETE` 移出，本文 `{"ids":[1,2]}`，每批最多 100 個不重複的使用者編號，整批成功或回滾。停用後只可移出。分組不授予角色或後台存取權。

用 `GET /roles/groups?member_id=2` 查詢成員所屬分組，人數仍為各組總人數。向 `POST /roles/groups/{record}/transfer/{destination}` 提交 `{"ids":[1,2]}` 可整批遷移成員。來源組可停用，目標必須是另一個啟用組。成員已移出、已在目標組或目標已停用時回傳 409，整批回滾。稽核記錄來源 `record`、目標 `destination` 和遷移成功的 `ids`。

`GET /roles/groups?search=edit&enabled=1&member_id=2&page=1&per_page=20` 可依名稱或識別碼、啟停和成員組合篩選。`enabled` 為 `1` 或 `0`，搜尋中的 `%` 和 `_` 按字面比對。提供 `page` 或 `per_page` 時依編號遞減分頁並傳回 `meta`，每頁預設 20、最多 100；兩者均省略時傳回全部相符項目。

編輯分組時，`PUT /roles/groups/{record}` 可附帶 `original` 物件，包含開啟表單時的 `name`、`code`、`description` 和 `enabled`。後台表單自動提交這四項。若已有其他人修改，傳回 409，保留草稿。核對最新內容後重新開啟表單。

獨立用戶端編輯分組或角色資料範圍時，請保留原始快照。兩位管理員基於同一快照同時提交不同修改時，先儲存的修改生效，另一方收到 409。請重新讀取最新設定並核對差異後再提交。使用 `custom:group` 時，移出分組後再次存取舊連結會重新核對範圍；無其他適用授權時，清單不再顯示該筆資料，詳情、更新和刪除均傳回 404。

在「使用者管理」依分組、姓名或編號、角色和狀態組合篩選，按「編輯」即可加入或移出分組。停用分組仍可篩選和移出，不可加入。分組不會授予後台角色，但可能改變共享分組規則允許存取的記錄。

`GET /roles/members?group_id=3` 和 `POST /roles/members/lookup?group_id=3` 均支援依分組篩選。傳入 `0` 只回傳未加入任何分組的使用者，省略則回傳全部可見使用者。回應的 `data.groups` 提供分組編號、名稱、識別碼和啟用狀態，`data.items[].group_ids` 列出該使用者的全部分組。

產生的用戶端從 `GET /roles/members` 的 `data.items` 取得成員，從 `meta` 取得分頁資訊。登入識別資料是選用欄位。未指派角色的前台帳號可能只顯示姓名，不傳回電子郵件。`POST /roles/members/lookup` 精確查詢只傳回操作者可維護的帳號。授予或撤銷角色後，重新讀取目錄和已選成員。建立帳號時從 `initial_roles` 選取初始角色，傳送額外登入識別資料前先檢查 `member_fields`。

產生的用戶端包含分組管理與成員移轉介面。從 `data` 讀取分組陣列，先檢查 `meta` 是否存在再使用分頁。編輯時，請從提交內容及 `original` 快照中排除唯讀的 `id` 和 `members`。

同時具有 `admin.organization.manage` 時，可在使用者管理選取組織、部門（含同組織下級）或職位，並展開編輯抽屜中的任職面板分配和移除職位。任職變更沿用 `PUT` 或 `DELETE /organization/members/{user}/{department}/{position}`，會影響依部門授權的資源。

例如 `GET /roles/members?assignment=departments:5&group_id=3` 依部門和分組交叉篩選。`assignment` 也可為 `companies:1` 或 `positions:7`。每個帳號只計一次，`data.items[].assignments` 列出其全部任職，依 `data.organization` 解析名稱。沒有組織管理權限時目錄回傳 `organization: null`，省略任職欄位，嘗試依任職篩選回傳 403。

資源可宣告 `const OWNER_COLUMN: Option<&'static str> = Some("author_id");`。該欄須為唯讀的宿主使用者編號，新增和匯入時由伺服器填入目前使用者。先執行 `./artisan migrate`。具有 `admin.roles.manage` 的內建管理員可在「資料權限」依一般角色、資源、讀寫分別設定。`GET /roles/scopes` 傳回已登記資源、角色、部門及規則；向 `PUT /roles/{role}/scopes` 提交 `{"resource":"blog-articles","operation":"read","mode":"selected","departments":[3]}`。`operation` 為 `read` 或 `write`；`mode` 可選 `all`、`department_tree`、`selected`（指定部門）、`own`（本人）、`department`（同部門，無任職為空）或 `inherit`（刪除此限制），非指定模式傳空陣列。多角色取符合規則的聯集，無符合規則時沿用業務規則。規則始終與 `Resource::scope` 取交集。`GET /roles/scopes/preview/{user}?resource=blog-articles&operation=read` 僅預覽角色規則允許的擁有者，不授予業務存取權。

在資料權限點選「選擇核驗使用者」，依姓名或編號搜尋，也可直接輸入使用者 ID。`GET /roles/scopes/users?search=2&page=1` 需要 `admin.roles.manage` 和內建管理員身分。結果只含編號及姓名，包括本人與無後台存取權的帳號。選取使用者僅指定核驗對象，不切換身分；更換對象後需重新預覽。

在「預覽已儲存範圍」中選取擁有者任職組織，或依姓名、使用者編號搜尋。`GET /roles/scopes/preview/1?resource=blog-articles&operation=read&organization_id=3&search=Reader` 只列出規則允許且在組織 3 內任一部門任職的相符擁有者。同一人多職只計一次；省略 `organization_id` 時也能看到沒有任職的擁有者。篩選不改寫規則，也不影響實際記錄統計。

選取「直屬部門（不含下級）」可進一步核對任職。`department_id=5` 僅符合在部門 5 直接任職的擁有者；與 `organization_id=3` 同時傳入時，部門 5 必須屬於組織 3。切換組織會清空部門選擇。篩選不修改已儲存的規則，也不影響「核驗記錄數」的結果。

點選「擁有者分組」選擇已啟用分組，或在預覽請求加上 `group_id=7`。除範圍管理權限外還需 `admin.users.manage`，可透過 `GET /roles/scopes` 的 `can_filter_groups` 判斷。分組不存在或已停用時不符合任何人。勾選「僅主職」（`primary=1`）時，[主職](#organization)必須同時符合選取的組織與直屬部門，僅在該部門兼任的使用者不會入選。兩項篩選都只縮小已儲存的範圍。

在具有 `OWNER_COLUMN` 的 `Resource` 實作中登記業務範圍。例如，部落格草稿與論壇主題使用以下宣告：

```rust
const OWNER_SCOPES: &'static [openrust_admin::organization::OwnerScope] =
    &[openrust_admin::organization::SHARED_GROUP];
```

`GET /roles/scopes` 在 `custom` 下依資源回傳規則識別碼與標籤。`custom:group` 只符合與目前使用者共享至少一個啟用分組的成員。無啟用分組時該規則不符合任何人。移出成員或停用分組後，下一次請求立即生效。分組不授予後台存取權、角色或操作權限；部落格與論壇仍只限本人作品。

切換到自訂規則或替換它時必須提交 `original`，例如首次設定提交 `{"resource":"blog-articles","operation":"read","mode":"custom:group","departments":[],"original":{"mode":"inherit","departments":[]}}`。未登記的模式回傳 422；規則下線後已儲存的該分支不再符合，管理員可依原快照改選其他規則。

開發自有規則時，為 `OwnerScope` 提供唯一的 `mode`（`custom:` 加 1～9 個小寫英文字母、數字或底線）、`label` 和 `owners`。回呼接收使用者編號和 `read` 或 `write`，回傳只選取一欄使用者編號的查詢建構器。框架建構查詢時會走訪已登記規則，回呼應只建構子查詢，不執行讀寫。

在已儲存範圍的擁有者清單上方按「核驗記錄數」，或向 `POST /roles/scopes/effective/2` 提交 `{"resource":"blog-articles","operation":"read"}`。此操作需要內建管理員、`admin.roles.manage` 及資源 `view_any` 權限。透過宿主使用者提供者與 Gate 檢查目標帳號，結合停用狀態、角色範圍與資源本身的查詢統計記錄，不切換登入使用者。稽核記錄操作者、目標使用者及資源。

`access` 表示後台存取權。`counts` 在 `read` 下回傳 `view_any`、`view`，在 `write` 下回傳 `update`、`delete`。`null` 表示目標無權限，0 表示已授權但無符合記錄；資源不支援或操作者未獲授權的操作省略。統計不含新增、動作及寫入時的額外業務驗證。

`department_tree`（本部門及下級）從使用者目前的所有任職部門向下展開，限同一組織，調職和分支移動後重新查詢即生效。無任職時此規則不符合任何人。`GET /roles/scopes` 的 `department_tree` 表示驅動程式是否支援（SQL Server 不支援）。`selected` 僅含明確勾選的部門。`all` 明確允許資源自身範圍內的全部擁有者，在多角色聯集中覆蓋其他角色限制；`inherit` 則只移除目前規則。兩者都不會繞過資源授權。儲存時建議附上 `"original":{"mode":"selected","departments":[3]}`（無規則時用 `inherit` 和空陣列）；若模式或部門集合已變更則回傳 409，重新整理核對後再儲存。

內建「網站設定」使用獨立的 `website` 群組，與自訂 `site` 群組共存。升級後用 `./artisan admin:user 1` 為指定內建管理員同步權限（將 `1` 換為實際使用者編號）。`GET /settings/website` 需要 `admin.settings.website.view`，`PATCH` 另需 `admin.settings.website.update`。將上次回應的 `data.values` 完整物件放入 `original`，變更欄位放入 `values`；過期回傳 409。圖示與 Logo 也接受本站公開圖片路徑，例如 `/images/icon.png`。重新整理後，站名與圖示用於 HTML 的 `application-name` 與 `icon`。宿主可透過 `openrust_settings::Settings<openrust_admin::Website>` 讀取公開資料；時區、語言等資訊由宿主按需使用，不改寫程序設定。

執行 `./artisan migrate` 後，可在網站設定的 Logo、圖示及後台外觀的 Logo、登入背景中選擇或上傳圖片。未設定後台 Logo 時使用網站 Logo。選擇後先預覽，儲存後訪客才可讀取圖片。上傳需要 `admin.media.upload`；綁定需要 `admin.media.view` 和該設定群組的檢視、更新權限。沒有 `admin.media.manage_all` 時僅可綁定自己的附件。

用戶端從 `GET /media?type=image&search=logo` 讀取圖片與 `references`。從 `GET /settings/{group}` 的 `public_images` 選取目標欄位，依原快照協定提交，例如 `values` 為 `{"logo":"media:42"}`。只支援 PNG、JPEG 與 WebP。透過設定 API 維護引用，避免直接改寫儲存。公開網址為 API 前綴下的 `/branding/42`，原下載介面仍須登入。引用未解除時刪除回傳 409；清空、替換或還原預設值解除最後一個公開引用後，公開網址回傳 404。

網站設定與後台外觀均支援還原應用程式預設值。「撤銷變更」只捨棄表單草稿；「還原預設值」確認後清除目前頁面欄位的持久化覆寫，重新整理後即可看到預設品牌與圖示。讀取 `GET /settings/{group}` 的 `data.resettable`，為真且具有該組檢視與更新權限時，向 `POST /settings/{group}/reset` 僅提交 `original`（完整 `data.values`）。欄位已鎖定或快照過期回傳 409。自訂 `SettingsPage` 預設關閉此功能，可宣告 `const RESETTABLE: bool = true;`，僅還原 `FIELDS` 列出的欄位。

「參數設定」依原群組權限顯示已登記欄位，可切換群組、依名稱或鍵搜尋及依覆寫狀態篩選。若要公開預設值，在 `SettingsPage` 宣告 `const PARAMETER_SCOPE: Option<&'static str> = Some("網站公開資料");` 說明影響範圍。只對允許檢視預設值的欄位啟用，不要登記憑證。`GET /settings/{group}` 回傳 `scope`、`revision` 和 `parameters`，每個參數包含 `default`、`overridden`、`locked`。明確儲存預設值仍算覆寫。

將回應的 `values` 作為完整 `original`，一併回傳原 `revision`（包括 `null`）。修改時 `PATCH /settings/{group}` 另附 `values`，例如 `{"attempts":3}`。群組同時啟用 `RESETTABLE` 後，向 `POST /settings/ui_security/reset/attempts` 只傳送 `original` 和 `revision` 即可單獨還原該項。寫入仍需檢視及更新權限；鎖定或版本過期回傳 409，重新載入後再編輯。

在「註冊與安全」管理後台內建登入的失敗次數與限流視窗，以及新密碼的最小長度。升級後按上文同步管理員權限。`GET /settings/ui_security` 需要 `admin.settings.ui_security.view`，修改與還原還需 `admin.settings.ui_security.update`。PATCH 時提交完整 `original` 和 `values`，例如 `{"password_min":16,"attempts":3,"decay_seconds":120}`。長度允許 6～32 個字元（仍有 72 位元組上限），失敗次數 2～5 次，視窗 60～900 秒。預設值為 6、5、60。

在「註冊與安全」勾選使用者名稱、手機號碼、電子郵件中的一項或多項。三種識別方式支援七種非空組合，登入頁共用一個輸入框。手機號碼搭配密碼使用。關閉電子郵件登入不會移除帳號信箱。未設定 `admin.login_fields` 或清單為空時預設僅電子郵件；明確設定 `["username","phone"]` 時不再自動加入電子郵件。升級時若需保留電子郵件登入，請加入 `email`。

`GET /settings/ui_security` 回傳部署允許的 `context.configured_fields`。提交 `values` 例如 `{"login_mode":"username_phone"}`；可選 `username`、`phone`、`email`、`username_phone`、`email_username`、`email_phone`、`email_username_phone`，預設 `configured` 跟隨部署。生效方式取所選項與部署設定的交集；無可用方式時儲存回傳 422。變更從下次登入生效，請先確認管理員已綁定對應欄位。若後續部署移除所有已選方式，須還原設定，不會自動開放電子郵件。`context.host_login` 為真時由宿主管理登入。

在「郵件與簡訊」啟用後台郵件，並儲存寄件信箱及名稱。部署者使用 `ADMIN_MAILER` 或 `admin.mailer` 選擇具名郵件器，預設為 `smtp`。使用 SES 或 SESv2 時，啟用對應功能並指向[該傳輸方式的郵件器設定](../digging-deeper/mail.md)。端點與憑證由部署環境管理，變更後重新整理設定快取並重啟。後台管道預設關閉，寄件人初始值取自 `mail.from`。

`GET /settings/ui_mail` 需要 `admin.settings.ui_mail.view`，儲存、還原及試寄還需要 `admin.settings.ui_mail.update`。依設定協定提交 `values`，例如 `{"enabled":true,"from_address":"team@example.test","from_name":"Editorial"}`。試寄時向 `POST /settings/ui_mail/send-test` 只傳 `revision`，使用已儲存設定與目前登入者的信箱。每人每分鐘最多 3 次請求。204 表示所設定的郵件服務已受理。是否送達請檢查收件匣。409 表示未啟用或版本過期，502 或 503 表示投遞或設定失敗，429 表示限流。業務模組依賴啟用 `settings` 的 `openrust-admin` 後可呼叫 `openrust_admin::send_admin_mail(to, subject, body).await?` 傳送純文字郵件。

`password_min` 和 `password_composition` 見[密碼與免密登入](#login-methods)。內建 Guard 依帳號和 IP 限流，達到上限繼續登入回傳 429；原路由限流仍生效。本人變更密碼、逐台登出和登出其他裝置共用每個帳號每分鐘 5 次的額度，建立成員獨立限制為每分鐘 10 次。Fortify 或宿主登入、改密及前台註冊由對應服務管理。

`GET /roles/members?search=10&page=1` 需要 `admin.users.manage`。`data.roles` 是可指派角色，`data.items` 預設每頁 20 人（`per_page` 可設為 1～100，超出範圍傳回 422），包含 `id`、`name` 和 `role_ids`。向 `/roles/{role}/users/{user}` 傳送 `PUT` 新增角色，傳送 `DELETE` 移除角色。每次操作重新檢查授權，成功回傳 204。移除使用者最後一個授予 `admin.access` 的角色後，舊頁面再次請求受保護的介面也會收到 403。

`data.has_created_at=true` 時，可在使用者管理依建立日期篩選。例如 `GET /roles/members?created_from=2024-02-01&created_through=2024-02-29` 包含首尾兩天，依資料庫儲存的日期計算。起迄日期均可單獨使用，篩選時略過建立時間為空的帳號。精確識別碼查詢也支援相同參數。缺少時間欄位、日期無效或起日晚於迄日傳回 422。

依姓名或使用者編號搜尋時使用 `GET /roles/members?search=10`。當 `data.manage_accounts` 為 `true` 時，還可切換為帳號查詢。向 `POST /roles/members/lookup?status=granted` 提交 JSON `{"login":"member@example.test"}` 與 CSRF 標頭，精確比對電子郵件或 `data.member_fields` 中的識別欄位。只搜尋本人可維護的成員，沿用清單的角色、狀態、排序與分頁規則。介面不把識別值寫入網址，重新整理後需再次輸入。

成員清單支援組合篩選。`GET /roles/members?status=granted&role=2` 在分頁前依狀態與可指派的角色編號篩選。`status` 可為 `granted`（角色授予 `admin.access`）、`unassigned`（角色未授予存取權）或 `suspended`（已停用，優先於角色）。每筆記錄傳回同名欄位。清單反映後台角色授權，實際請求仍由應用程式的 Gate 決定。

若 `users` 資料表有 `created_at` 欄位，成員清單傳回 `data.has_created_at: true`，可用 `sort=created_at` 或 `sort=-created_at` 依建立時間遞增或遞減排序。時間為空的帳號排在末尾，相同時間依編號遞增排序。`admin:user --create` 和後台新增成員時以資料庫目前時間填入既有的 `created_at` 和 `updated_at` 欄位。

使用標準 `users` 工作階段時，內建管理員可在「使用者管理」新增成員。先建立包含 `admin.access` 的一般角色。目錄的 `data.manage_accounts` 表示是否允許維護帳號，`data.initial_roles` 列出可選的初始角色編號。向 `POST /roles/members` 提交 `name`、`email`、`password`、`password_confirmation` 和整數 `role_id`。密碼預設至少 6 個字元、不超過 72 位元組。建帳與授權一起提交，成功傳回 201 和 `data.id`，電子郵件重複傳回 409。向 `PATCH /roles/members/{user}` 提交 `name` 修改成員姓名，成功傳回 204。應用程式接管登入、變更密碼或資料更新時，請透過應用程式維護帳號。

在「使用者管理」中選擇成員並點選「編輯」。`can_suspend` 為 `true` 時，可向 `/roles/members/{user}/suspension` 傳送 `PUT` 停用後台存取，傳送 `DELETE` 恢復，成功均傳回 204。只有具備成員管理權限的內建管理員可操作，不能停用自己或其他內建管理員。`suspended` 為 `true` 時，新的後台登入和既有工作階段存取後台均傳回 403。角色和前台工作階段保留，恢復後仍須符合原有權限。

在成員清單跨頁勾選帳號，確認編號後批次停用或恢復後台存取。向 `/roles/members/suspensions` 傳送 `PUT`（停用）或 `DELETE`（恢復），JSON 請求內容為 `{"ids":[7,9]}`。一次提交 1～100 個不重複的正整數。成功傳回 204，重複操作結果相同。包含本人或其他內建管理員時傳回 403，目標不存在傳回 404，格式錯誤傳回 422，失敗時整批不生效。恢復只解除停用，不授予角色。

具備 `admin.users.manage` 和 `admin.users.export` 的成員可跨頁勾選並匯出。升級後可執行 `./artisan admin:user 1` 同步內建管理員權限（請將 1 換成既有管理員編號）。向 `POST /roles/members/export` 提交 `{"ids":[7,9]}` 與 CSRF 標頭，最多 100 個不重複的正整數。本人或內建管理員傳回 403，缺少目標傳回 404。`members.xlsx` 僅含編號、姓名、可指派的角色名稱及存取狀態，角色以換行分隔。

在角色管理頁建立角色，為需要登入後台的使用者選取 `admin.access`，再勾選需要的資源權限。開啟成員抽屜，依姓名或使用者編號搜尋，核對編號後確認加入。移除成員後，下次請求會重新檢查權限。移除所有成員後才能刪除角色。內建管理員角色由命令管理。

`GET /roles/{role}/candidates` 傳回可加入的使用者編號和姓名，排除自己與現有成員。此介面和 `GET /roles/{role}/users` 皆相對於管理 API 前綴，需要 `admin.users.manage`，支援 `page` 和 `search`。與成員清單和 `GET /organization/users` 共用 `per_page` 範圍及預設值。數字精確比對編號，其他輸入依姓名搜尋。

選單設定可變更名稱、順序與群組層級。使用者只看得到具有檢視權限的項目。尚未註冊業務資源時，工作台只顯示使用者有權存取的內建項目。

只負責分配成員的使用者需要 `admin.access` 和 `admin.users.manage`。他們可以從「使用者管理」進入，或透過 `GET /assignable-roles` 取得可分配角色的編號和名稱。操作者必須擁有角色包含的全部權限。內建管理員角色不在清單中。建立、編輯和刪除角色另需 `admin.roles.manage`。

### 依任職選擇分組成員 {#group-assignments}

開啟分組的成員名單或「加入成員」。同時具備 `admin.users.manage` 和 `admin.organization.manage` 時，可結合姓名或使用者編號與組織、部門（含下級）或職位篩選。跨頁最多勾選 100 人，變更篩選或切換名單會清除勾選。遷移時可依名稱或識別碼搜尋啟用的目標分組。

例如 `GET /roles/groups/{record}/members?assignment=departments:5&search=Lee` 或 `/roles/groups/{record}/candidates?assignment=positions:7&page=1`。`companies:1` 表示組織。多職使用者只計算一次，篩選項目無效傳回 422。沒有組織權限時應省略 `assignment`，傳入將傳回 403。篩選只改變名單，分組變更不授予角色，但可能影響使用 `custom:group` 的資源範圍。

### 解除下線資源的資料範圍參照 {#retired-scopes}

如果角色已無成員卻仍有資料範圍參照，在「資料權限」展開「未登記資源的資料範圍」。`GET /roles/scopes` 的 `retired` 列出目前節點未登記擁有者範圍的資源、角色、讀寫操作、原規則和指定部門。停用模組時保留原規則，重新啟用後繼續生效。只有確認所有節點都已永久下線該資源時才按「解除參照」。

具備 `admin.roles.manage` 的內建管理員可向 `DELETE /roles/{role}/scopes/retired` 傳送 `{"resource":"old-reports","operation":"read","original":{"mode":"selected","departments":[5]}}`。成功傳回 204，交易僅刪除符合的範圍和部門參照，記錄 `admin.api.scopes.retired`。角色仍有成員、資源已恢復、快照已過期或重複提交均傳回 409。內建角色不能修改。若只有自訂規則下線，仍在原資源下選擇替代規則。

### 維護與複製角色 {#role-details}

在「角色管理」依名稱、識別碼或內建／自訂篩選。開啟角色可檢視成員數、說明和授權，儲存前確認新增和撤銷的能力。角色識別碼留空時顯示 `role-{id}`。自訂識別碼全站唯一，去除首尾空白並轉小寫，限 1～64 個英文字母、數字、連字號或底線。`administrator` 與 `role-` 前綴保留。說明最多 500 個字元。回滾 `000024` 遷移會刪除自訂識別碼和說明，請先備份。

`GET /roles?kind=custom&search=review` 傳回符合的角色，`kind` 也可設為 `builtin`。從回應取出 `name`、`code`、`description`、`abilities` 作為 `original`。編輯時向 `PUT /roles/{role}` 提交新名稱、能力、識別碼和說明及 `original`；省略識別碼或說明則保留原值。過期快照或名稱、識別碼衝突傳回 409。

按「複製角色」並填寫新名稱，或向 `POST /roles/{role}/copy` 提交 `name`、選填的 `code` 和 `description` 以及 `original`。伺服器複製來源角色的目前能力、讀寫資料範圍和指定部門，不複製成員，傳回 201 和 `data.id`。複製有資料範圍的角色還須是內建管理員。內建角色及超出本人授權的角色不可複製。稽核事件 `admin.api.roles.copy` 記錄來源角色與新編號。先移除所有成員並把所有資料範圍恢復為繼承，再刪除角色。

權限矩陣可依資源、操作名稱或能力鍵篩選。「已授權」保留至少一個符合角色擁有的能力，「未授權」保留至少一個符合角色缺少的能力。只檢視單一角色時，可先輸入完整識別碼並核對符合的角色。

### 同步權限目錄 {#permission-sync}

安裝或升級模組後，在權限矩陣按「同步能力」，或呼叫 `GET /permissions`。需要 `admin.roles.manage`。`abilities` 和 `permission_labels` 來自本節點程式碼登記和本人的 Gate 授權。同步只重新載入目錄，一般角色不會自動取得新能力。開啟可編輯角色，儲存前依新增或撤銷篩選變更。

內建管理員還可檢視 `stale`，其中列出有未登記授權的自訂角色，且其餘已登記授權都在本人可分配範圍內。若模組只是暫時停用，保留授權即可。確認**所有節點**都永久移除了所列能力後，才在該角色下按「清理授權」。獨立用戶端向 `POST /roles/{role}/permissions/sync` 原樣提交該項的 `name`、`original` 和 `inactive`。交易中重新核對角色、完整授權和本節點未登記能力；快照變更傳回 409，應重新檢視目錄。成功傳回 `data.removed`，僅清理該角色列出的全部未登記授權，記錄 `admin.api.permissions.sync` 稽核事件。`permissions` 是保留的資源路徑。

### 限制資源欄位的讀寫 {#field-access}

在 `impl Resource` 中用 `const PROTECTED_FIELDS: &'static [&'static str] = &["summary"];` 保護已宣告的摘要欄位。主鍵 `id` 不能隱藏。假設 `ABILITY` 是 `blog.article`，權限矩陣會登記 `blog.article.fields.summary.read`；欄位在表單中時還會登記 `blog.article.fields.summary.write`。升級既有資源後，依需求為角色授權。只授予寫入權限無法讀取或寫入欄位，資源操作權限和記錄範圍仍然生效。

編輯頁和抽屜在表單上方顯示唯讀摘要，包含目前帳號可讀、但不在可寫表單中的詳細欄位。例如編輯文章時可以看到作者和版本。這些值沒有同名輸入框，修訂號只透過版本檢查參數提交。由伺服器賦值的欄位可在 `creating()` 中設定。敏感欄位應從 `FIELDS` 中省略或使用欄位權限保護。修改動作參數後關閉抽屜會要求確認，取消可保留輸入，確認後放棄。

沒有讀取權限時，介面定義、清單、詳細資料、關聯投影和 Excel 匯出均省略該欄位，使用它搜尋、篩選或排序傳回 422。沒有寫入權限時，表單省略該欄位，直接提交（含 `null`）或匯入該欄位傳回 403；必填欄位不可寫入時禁止建立和匯入，仍可修改其他獲准欄位。靜態 OpenAPI 的 `x-admin-read` 和 `x-admin-write` 標明所需能力。執行時以 `GET /schemas/{resource}` 為準。業務自訂動作及獨立介面需自行確認相關欄位授權。

### 重設成員密碼 {#member-password}

在「使用者管理」編輯有角色的成員，展開「重設成員密碼」。核對姓名與編號，輸入**操作者本人的目前密碼**，再輸入並確認成員的新密碼。只有同時擁有 `admin.users.manage` 和 `admin.users.reset_password` 的內建管理員可操作。不能重設自己、其他內建管理員或沒有後台角色的帳號。宿主接管登入或帳號維護時，請使用宿主的憑證管理流程。

成員的所有角色都必須在操作者可分配的範圍內。獨立用戶端先讀取 `GET /roles/members/7/password` 傳回的 `revision` 與新密碼規則，再用同一工作階段和 CSRF 權杖向同一路徑傳送 `PUT`，提交 `revision`、`current_password`、`password` 和 `password_confirmation`。密碼驗證失敗傳回 422，版本變更傳回 409，請重新讀取後確認。此操作與本人改密及裝置強制登出共用速率限制。

成功傳回 204，清除記住登入憑證，舊後台工作階段在下次請求時失效。獨立 API 權杖須另行撤銷。依 `admin.api.members.password.reset` 查詢操作者、目標編號與結果。

### 檢視和強制登出成員裝置 {#member-devices}

使用內建改密入口和 `SESSION_DRIVER=database` 時，在「使用者管理」編輯成員並展開「成員登入裝置」。檢視需要 `admin.users.manage` 和 `admin.sessions.view`，強制登出另需 `admin.sessions.revoke`。升級後用 `./artisan admin:user 1` 為現有內建管理員同步能力（替換為實際管理員編號）。本人請用[個人中心](#profile)，不能在此管理其他內建管理員。

可在清單依最近 5、15 或 60 分鐘的活動篩選。批次強制登出只處理篩選結果中前 100 台可撤銷裝置，操作前請重新整理清單並核對數量。最近活動時間不能證明成員仍在線。

`GET /roles/members/7/devices` 依最近活動時間回傳網站工作階段，包含 IP、瀏覽器識別字串和 Unix 秒數。非資料庫驅動程式回傳 `listed=false` 和空清單。唯讀使用者和多 Guard 共用的工作階段沒有 `device` 操作識別碼。向相同路徑傳送 `DELETE`，附 CSRF 權杖和 `{"devices":["清單傳回的識別碼"],"current_password":"操作者本人的密碼"}`。每次提交 1–100 個不同識別碼，須使用讀取清單的同一工作階段。逐台核驗並刪除，`revoked` 是成功數，`changed` 是執行時已變更的數量。目標失效或識別碼不符回傳 404 時請重新整理清單。密碼或格式錯誤回傳 422。此操作與本人改密共用密碼複核限流。

強制登出會結束所選裝置的前後台網站工作階段，保留載入清單後新登入的裝置、獨立 API 權杖及記住登入憑證。依 `admin.api.members.devices.destroy` 查看操作者、目標使用者和結果。要阻止再次進入後台，請停用該成員的後台存取權。

### 進入和退出維護模式 {#maintenance-mode}

在「註冊與安全」查看[框架維護模式](../getting-started/configuration.md#maintenance-mode)。切換需要 `admin.settings.ui_security.view`、`admin.settings.ui_security.update` 和 `admin.maintenance.control`。升級後先核對授權。確認伺服器上可執行 `./artisan up`，然後在「開始維護」輸入自己的目前密碼。操作影響整個網站，佇列與排程沿用框架維護規則。

`GET /maintenance` 回傳驅動、狀態及能否操作。向 `POST /maintenance/prepare` 提交 `current_password`，保留工作階段與 HttpOnly 通行 Cookie。60 秒內用原工作階段向 `POST /maintenance` 提交傳回的 `ticket`。兩步都需 CSRF 權杖。未帶回通行 Cookie、票據失效或狀態衝突會回傳 409。成功回傳 204，一般請求回傳 503，框架排除路徑仍可存取。

保留操作瀏覽器，按「結束維護」，或向 `DELETE /maintenance` 提交最新狀態中的 `operation`。通行 Cookie 僅供本次維護使用，最長 12 小時，不代替登入或授權。若瀏覽器、權限或登入憑證無法使用，請在同一部署執行 `./artisan up`。後台不會接管命令列啟動的維護。依 `admin.api.maintenance.down` 與 `admin.api.maintenance.up` 查詢操作記錄。

後台支援 `file` 與 `cache` 維護驅動。預設快取與所選維護快取須使用 `file`、`database` 或 `redis`，多節點須共用工作階段、維護狀態與快取鎖。行程內儲存無法透過獨立的 `./artisan up` 恢復，因此只顯示狀態。請勿在切換過程中同時透過命令列改寫維護狀態。

### 關閉或恢復公開註冊 {#public-registration}

在「註冊與安全」關閉「允許宿主開放註冊」，可暫停 [Fortify](fortify.md) 的網頁註冊、使用者套件 API 註冊和首次第三方登入建帳。已綁定的第三方身分仍可登入，管理員仍可建立成員。新註冊使用者不會自動取得後台權限。預設允許宿主依部署設定開放註冊；未啟用註冊功能時，開啟開關不會發布路由。

用 `GET /settings/ui_security` 查看 `context.registration_routes` 中偵測到的具名路由。以傳回的 `values` 作為 `original`，附上 `revision`、CSRF 權杖和 `values: {"allow_registration": false}`，向同一路徑傳送 `PATCH`。成功回傳 204，舊版本回傳 409。向 `POST /settings/ui_security/reset/allow_registration` 提交最新快照即可恢復預設。依 `admin.api.settings.ui_security.update` 查看變更記錄。

此開關使用訪客 Gate `fortify.registration`。如宿主已自行定義該 Gate，宿主負責加上 `openrust_admin::security::current().await?.allow_registration` 判斷。獨立註冊控制器也須自行接入。舊站已發布的登入範本可能仍顯示註冊連結，更新範本後即可隱藏；伺服器仍會拒絕已開啟的表單。

### 密碼與免密登入 {#login-methods}

在「註冊與安全」設定內建登入的最長工作階段。`session_minutes` 預設 `0`，僅遵守宿主工作階段規則；設為 `5`–`1440` 時，從本裝置登入起計時，持續操作也不會延長。宿主的 `SESSION_LIFETIME` 仍限制閒置時間。升級前已登入的工作階段從首次獲准存取後台開始計時。縮短期限沿用原起點，因此儲存者也可能需要重新登入。Fortify 或 `login.store` 接管時使用宿主規則。

到期後，下次受保護的後台請求回傳 401，寫入操作不會執行。`GET /session` 回傳未登入狀態和新的 CSRF 權杖。此操作結束目前裝置預設 Guard 的網站登入，保留其他 Guard 和其他裝置。操作記錄可依 `admin.api.session.expired` 篩選。重新登入後重新計時。

多程序部署時，管理頁讀取及提交前、內建登入驗證、密碼寫入與後台郵件傳送會透過[設定擴充套件](settings.md)的 `refresh()` 讀取已儲存的策略。各程序應連線到同一設定資料庫。提交成功後，新請求無須等待定期核對；策略重新整理失敗時請求會失敗，不會依舊策略放行。已在執行的請求不會被追溯取消。

在「註冊與安全」設定新密碼字元要求。`password_composition` 可選 `length`（預設，僅限制長度）、`alphanumeric`（字母和數字）、`mixed`（大小寫字母和數字）或 `strong`（另須符號）。例如向 `PATCH /settings/ui_security` 提交最新的 `original`、`revision`，並將 `values` 設為 `{"password_min":16,"password_composition":"strong"}`。獨立用戶端從 `GET /me` 讀取這兩項，在提交前提示使用者。

建立成員、`PUT /me/password` 本人變更密碼及 `./artisan admin:user --create` 共用框架的[密碼策略](../the-basics/validation.md#native-password-policy)，最多 72 個 UTF-8 位元組。未滿足字元要求時，HTTP 回傳 422，錯誤位於 `password` 欄位。現有密碼繼續有效，宿主接管的變更密碼表單使用宿主策略。

儲存或還原安全設定時，目前操作者必須保留至少一個可用入口。系統依[登入識別欄位設定](#login-fields)及實際登入使用的查詢檢查帳號。例如，甲的手機號碼與乙的使用者名稱相同，同時啟用兩種識別欄位時，該號碼無法唯一識別甲。若甲沒有其他可用識別欄位或驗證碼收件地址，變更回傳 422，原設定繼續生效。可以先補綁識別欄位，或只啟用沒有衝突的方式。檢查不會嘗試密碼或傳送驗證碼。[宿主接管登入](#fortify)時由宿主決定帳號存取權。

儲存僅驗證碼登入的策略時，後台會檢查目前操作者在已啟用通道中是否至少有一個格式有效且唯一綁定的收件地址。缺少、格式錯誤或多人共用的地址不能作為唯一登入方式。回傳 422 時原設定繼續生效。這項檢查不會傳送訊息，切換前請在獨立瀏覽器工作階段實測收碼。

「註冊與安全」的 `password_login`、`sms_code` 與 `email_code` 分別控制密碼、簡訊驗證碼與郵件驗證碼登入。預設僅啟用密碼，`login_mode` 只限制密碼識別欄位。可複選，單一方式隱藏切換頁籤。請先為管理員綁定唯一且可信的收件地址並實測收碼，再關閉密碼登入。驗證碼是獨立登入憑證，不是密碼後的第二因素。宿主接管時沿用宿主認證流程。

請先在「郵件與簡訊」啟用並測試後台郵件。停用或還原郵件設定前先關閉郵件驗證碼登入。簡訊登入要求 `admin.login_fields` 包含 `phone`，帳號儲存帶 `+` 與國碼的唯一完整號碼。先[設定並測試簡訊](#sms-channel)，再啟用簡訊驗證碼登入。

獨立用戶端讀取 `GET /session` 的 `login_methods`。攜帶相同工作階段與 CSRF，向 `POST /login/code` 提交 `{"method":"email_code","login":"admin@example.test"}`。204 僅表示請求已處理，不透露帳號是否存在。向 `POST /login` 提交相同欄位及六位字串 `code`，保留前導零。簡訊改用 `sms_code` 與手機號碼。成功後更新工作階段權杖。驗證碼限定原工作階段，驗證時重新檢查綁定、後台權限與停用狀態。啟用圖形驗證後，發碼還要附上 `captcha_id` 與 `captcha`。驗證六位碼時只提交 `method`、`login` 與 `code`。

`code_ttl` 預設 300 秒（60–600），`code_interval` 預設 60 秒（30 至有效期），`code_daily` 預設每個地址 24 小時 10 次（1–20），`code_attempts` 預設單碼 5 次（1–5）。多執行個體須共用快取與工作階段。限流回傳 429，傳送失敗不會核發有效驗證碼。

### 設定並測試簡訊 {#sms-channel}

在主機設定[簡訊擴充套件](../digging-deeper/sms.md)，各節點使用相同的具名設定及共用快取。升級後授予負責簡訊的角色 `admin.settings.ui_sms.view`，修改、還原及測試還需要 `admin.settings.ui_sms.update`。進入「郵件與簡訊 → SMS」，選擇服務商設定並啟用、儲存。預設沿用非 `log` 的主機通道及 `admin.sms_template`，主機預設使用日誌時後台簡訊關閉。修改或還原前，先保留其他登入方式並關閉簡訊登入。

`GET /settings/ui_sms` 的 `data.context.profiles` 只列出設定名稱和驅動名稱。向相同路徑 PATCH `original`（即 `data.values`）、`revision` 及 `values`，例如 `{"enabled":true,"profile":"telnyx","sender":"","template":""}`。文字通道留空 `template`；具名範本傳入 `code`，騰訊雲傳入一個位置參數。僅在驅動支援逐則指定傳送方時填寫 `sender`，阿里雲、騰訊雲等簽名由主機設定。端點和金鑰僅設定在主機。

向 `POST /settings/ui_sms/send-test` 僅提交最新 `revision`，每分鐘最多請求 3 次。使用已儲存的設定和目前帳號唯一綁定的 `users.phone`，測試碼不能用於登入。204 僅代表服務商已受理；409 表示版本衝突或通道關閉，422 表示輸入或綁定號碼無效，429 表示限流，502 或 503 表示未確認受理或設定不可用。儲存不驗證實際投遞，請在啟用登入前測試目標地區的號碼。

## 頁面導覽與主題 {#navigation}

後台無法載入資源定義時，頁面會標出失敗的資源與 HTTP 狀態。排查服務故障時，可用回應中的請求編號（`X-Request-Id`）查找日誌。連結失效時可返回工作台，有站內瀏覽記錄時也可返回上頁。網路或服務恢復後，按一下**重試**重新讀取目前的資源定義，後台不會重複提交表單。

在部落格標籤或論壇看板清單中按下建立。送出空白表單時，抽屜會標出必填欄位。儲存成功後會依目前的篩選條件重新整理清單。新紀錄只有符合篩選條件才會顯示。

右上角鈴鐺開啟個人訊息，頭像選單提供個人資料、修改密碼、本人最近操作、介面偏好與登出。入口依可用功能和權限顯示。宿主可在 `admin` 設定中加入 `"personal_pages": ["todos"]`，將已登記的個人待辦放入頭像選單。`GET /menus` 僅對可見的個人入口標記 `personal: true`，位置由宿主決定。此設定不授權，也不限制資料範圍；請在資源中依目前使用者限制查詢和寫入。

多人共用瀏覽器時，佈景主題、強調色、側欄樣式與摺疊狀態、版面配置、分頁列和麵包屑依後台路徑與帳號分別儲存。在個人介面偏好中還原預設值後，重新套用網站顏色與版面配置，不會變更網站設定或其他帳號的偏好。瀏覽器停用儲存時，變更僅在目前頁面生效。

在選單管理的樹狀清單中拖曳群組或資源調整順序。選取資源後也可用上下箭頭排序，編輯名稱和群組後儲存。清空群組會恢復預設分類。權限管理、職位管理等子頁面跟隨對應資源。個人中心的介面偏好支援側邊、頂部和混合配置。分頁右側的選單可固定目前頁面或關閉其他未固定的分頁。

選取資源後先填寫群組，再依序輸入子目錄，每一層按 Enter 確認。例如設定 `"group":"營運","subgroups":["內容","文章"]` 後，入口會出現在「營運 → 內容 → 文章」。同一路徑下名稱不能重複。不同分支可有同名目錄。目錄出現在第一個可見成員的位置，空目錄不顯示。預設的 `GET /menus` 回傳資源入口。後台使用 `GET /menus?pages=1` 依目前權限獨立同步使用者管理、使用者群組和權限管理等頁面。移動或隱藏 `@members` 不會改變 `@groups` 和 `roles` 的位置或權限。移到自訂目錄後仍可透過原頁面編號開啟。儲存時只更新送出的資源，其他角色專用的目錄仍然保留。

標準頁面目錄的 B03 開啟部落格留言審核，J03 開啟安全事件，J04 開啟例外記錄，M01 開啟成員工作階段。進入成員工作階段後選擇成員，即可查看其裝置。各入口沿用資源和操作本身的權限。產生管理資源、資料庫結構、API 文件和 API 主控台只在本機環境開放。

執行 `./artisan migrate` 後，選單設定還可以選圖示、依語言改名、隱藏或停用入口，並新增一項已登記的顯示權限。`options` 範例為 `{"labels":{"en":"Library"},"icon":"tags","ability":"admin.media.view"}`。未翻譯的名稱沿用預設值。`hidden` 與 `disabled` 都會將入口移出一般選單，停用時保留自訂內容。選單管理者可在編輯樹裡找回入口並清空選項。不可隱藏選單設定本身。請在目標介面設定真正的存取權限，知道網址的獲准使用者仍可存取。回復該遷移前請先清空顯示選項。

依名稱、群組、資源鍵、類型或啟停狀態篩選選單。清空篩選後可拖曳排序。切換語言可預覽譯名。儲存時仍提交完整草稿。使用 `PUT /menus` 時，將本次編輯的項目依 `GET /menus` 的原順序放入 `original`，編輯後的副本放入 `items`，兩組資源鍵須相同。遇到 409 時先核對保留的草稿，再載入最新選單。

在 `config/admin.rs` 回傳的設定中登記連結。每項使用一個不超過 95 個字元的穩定鍵，只含英文字母、數字、連字號或底線。將範例網址換成你信任的目標。

```json
{
    "menu_links": {
        "site": { "label": "Visit site", "route": "home" },
        "docs": { "label": "Reference", "url": "https://docs.example.test/manual", "ability": "admin.media.view" }
    }
}
```

每項只填免參數的命名路由 `route` 或完整的 HTTPS 網址 `url`。外部連結使用網域名稱，不含使用者憑證或連接埠。設定變更後重新編譯，使用設定快取時重建快取，重新啟動常駐程序。選單管理員在「新增連結」中選取目標、儲存，再從導覽列開啟新分頁。移除連結會刪除該項的選單設定，宿主登記仍在，可重新新增。已移除的路由或無權檢視的連結不會顯示。選填的 `ability` 限制入口可見性，目標頁面仍須自行驗證權限。

用戶端用 `link:docs` 這樣的資源鍵識別連結。保留伺服器回傳的 `href` 和原始快照，將 `items` 對應項目的 `unplaced` 設為 `false` 新增，設為 `true` 移除。竄改目標或未提交快照會回傳 422。

按 `Ctrl+K` 或 `⌘K` 搜尋已授權的選單，用上下方向鍵選取，按 Enter 開啟。按星號加入或移除收藏，最近瀏覽最多保留八個頁面。收藏與最近瀏覽依帳號及後台路徑儲存在本機，只記錄選單鍵。點選頭像查看個人中心或登出。`GET /me` 的 `permission_labels` 以目前帳號的權限名稱為鍵，提供已登記資源、頁面和設定群組的名稱及自訂操作標籤。

在頭像選單的「介面偏好」中選擇資源表格密度、分頁列與麵包屑。表格工具列的密度選擇會同步至這項偏好，下次開啟部落格文章或論壇主題時沿用。偏好依瀏覽器、後台路徑與帳號分別儲存。選擇「還原預設」會恢復標準密度、分頁列與麵包屑，網站品牌設定維持原樣。

長文字支援 Markdown 編輯與預覽，儲存的是原文。選取文字後可用工具列加粗。預覽和詳情支援表格，連結在新分頁開啟。外部圖片只顯示替代文字，不請求圖片，也不轉譯原始 HTML。`GET /schemas/articles` 的 `data.form` 沿用新增操作的 OpenAPI 物件定義，可讀取 `required` 和 `properties.title.maxLength` 顯示欄位提示。最終驗證由伺服器執行。

資源清單會將搜尋詞、篩選條件、排序、頁碼和每頁筆數保存在網址中。例如，支援依狀態篩選和依標題排序的文章清單可以開啟 `/admin/articles?filter[status]=draft&sort=-title&page=2&per_page=10`。重新開啟連結時，伺服器仍會檢查目前帳號的權限和資料範圍。

使用列表 API 的等值篩選時，整數欄位傳整數，布林欄位傳 `true`、`false`、`1` 或 `0`。例如 `GET /forum-boards?filter[parent_id]=7&filter[locked]=true` 查詢上級為 7 的鎖定版塊。無效值回傳 422。

以部落格文章為例，用 `/admin/blog-articles?record=12` 開啟詳細資料，用 `?edit=12` 編輯，用 `?edit=new` 新增。一個連結只能指定一個操作，編號須為不帶前導零的十進位正整數，最大為 `9007199254740991`。重複、衝突、編號無效或缺少相應操作權限時，頁面保留清單查詢條件，移除無效目標。

包含長文字欄位的表單和手機窄螢幕表單使用獨立頁面。點選「記錄清單」放棄尚未儲存的修改。儲存成功後會回到原清單並保留查詢條件。桌面短表單使用抽屜。

後台頁面請求超過 180 毫秒時，頂部會顯示載入列。並行請求全部結束後載入列消失，它不代表匯入、匯出等背景工作的完成比例。

頁首的麵包屑顯示目前的群組和頁面。透過頁籤切換最近瀏覽的頁面，關閉目前的頁籤會返回其他已開啟的頁面或工作台。頁籤依帳號儲存在目前的瀏覽器分頁中，重新整理後只保留有權限的選單。分頁選單可局部重新整理、關閉右側未固定的分頁。切換頁籤時，瀏覽器會在目前的工作階段依後台路徑和帳號儲存資源清單的搜尋詞、篩選、排序、分頁、回收站狀態及捲動位置。重新整理頁面後切回其他頁籤仍可還原，關閉頁籤即清除。不會將表單草稿、詳情編號或精確帳號查詢寫入頁籤儲存空間。停用工作階段儲存空間時，切換狀態僅在目前頁面有效。介面偏好可隱藏分頁列與麵包屑。首次開啟時主題跟隨系統，手動選取的深色或淺色模式會儲存在本機瀏覽器中。

## 自訂頁面、元件與佈景主題 {#pages}

將頁面放在應用程式自己的 Rust 模組中，並從父模組引入。註冊後重新編譯，授予 `admin.access` 和 `admin.pages.briefing.view`。開啟 `/admin/briefing`，或透過 `GET /schemas/briefing` 讀取 `data.blocks`。頁面讀取業務資料時，在 `blocks` 內檢查業務權限和資料範圍。

```rust
use openrust::http::{HttpError, HttpFuture, Request};
use openrust_admin::{Block, Page};

struct Briefing;
impl Page for Briefing {
    const PATH: &'static str = "briefing";
    const LABEL: &'static str = "編輯簡報";
    const MENU_GROUP: Option<&'static str> = Some("編輯部");
    const DASHBOARD_ORDER: Option<u16> = Some(10);
    fn blocks(request: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
        Box::pin(async move {
            let (id, _) = openrust::auth::user_id(request).await?
                .ok_or_else(openrust::auth::unauthenticated)?;
            Ok(vec![Block::Details {
                title: "目前帳號".into(),
                items: vec![("使用者編號".into(), id.to_string())],
            }])
        })
    }
}
openrust_admin::register_page!(Briefing);
```

在 `Page` 或 `Resource` 上用 `MENU_GROUP` 指定初始群組。管理員儲存的選單位置優先，包括明確取消分組。`Page::DASHBOARD_ORDER` 讓同一組頁面區塊也顯示在工作台，數值小的在前，同值按路徑排序。省略時只顯示獨立頁面。各組區塊獨立呼叫既有的頁面介面並檢查權限，某一組失敗不影響其他內容。修改選單提交資料不能授權或增加工作台區塊。

內建 `Text`、`Statistic` 和 `Details` 分別顯示純文字、統計值和鍵值清單。在 `config/mod.rs` 的 `load` 回傳前加入 `values.insert("admin".into(), serde_json::json!({"title":"編輯部","primary":"#00796b","components":"/admin-components.js"}));`，重新編譯並更新設定快取。三個設定項目均可省略。主色使用六位十六進位，元件模組使用同源絕對路徑。

需要自訂顯示時，在上面的陣列中加入 `Block::Component { title: "編輯".into(), name: "admin-editor", data: serde_json::json!({"id": id}) }`。讓應用程式在 `/admin-components.js` 提供以下 JavaScript 模組。頁面只在使用自訂元件時載入模組，連接元素前將資料寫入 `data` 屬性。

```js
customElements.define('admin-editor', class extends HTMLElement {
    connectedCallback() { this.textContent = `編輯帳號 ${this.data.id}` }
})
```

### 自訂文字輸入 {#custom-inputs}

將以下程式碼加入同一個同源模組。資源中使用 `Field::new("title", "Title").component("admin-headline").writable("required|string|max:160")`。元素名稱以 `admin-` 開頭，後接小寫英文字母、數字或連字號。控制項在連接前接收 `value` 和 `disabled`，使用者編輯後從元素發出冒泡的 `input` 事件。原生輸入框的事件已冒泡，無須再次派發。

僅適用於含 `string` 規則的可寫文字欄位，不能綁定固定選項、字典、主鍵或密碼。資源表單與子表共用控制項。載入失敗時顯示警告並退回文字框，伺服器繼續執行權限和欄位規則。獨立用戶端從表單屬性的 `x-admin-control.component` 讀取名稱，仍以字串提交。

```js
customElements.define('admin-headline', class extends HTMLElement {
    input = document.createElement('input')
    get value() { return this.input.value }
    set value(text) { if (text !== this.value) this.input.value = text }
    set disabled(flag) { this.input.disabled = flag }
    connectedCallback() {
        this.input.setAttribute('aria-label', this.getAttribute('aria-label'))
        this.input.placeholder = 'Headline'
        this.replaceChildren(this.input)
    }
})
```

### 獨立工具表單 {#tool-forms}

無需建立模型或遷移。把本例放在應用程式或模組已引入的頁面檔案中。檢視權 `admin.pages.estimate.view` 與提交權 `admin.pages.estimate.submit` 需分別授予。只有檢視權時僅顯示靜態區塊。提交至 `POST /pages/estimate/submit`，回傳區塊陣列。變更輸入後清除舊結果，驗證失敗時保留其他輸入。請求沿用登入工作階段與 CSRF 保護。回呼只使用驗證後的參數，涉及特定物件時仍需自行授權。

```rust
use openrust::http::{HttpError, HttpFuture, Request};
use openrust_admin::{Block, Field, FieldType, Page, ToolForm};

struct Estimate;

impl Page for Estimate {
    const PATH: &'static str = "estimate";
    const LABEL: &'static str = "用量估算";
    const FORM: Option<ToolForm> = Some(ToolForm {
        fields: &[
            Field::new("units", "數量")
                .kind(FieldType::Integer)
                .writable("required|integer|min:1|max:100"),
            Field::new("note", "說明")
                .writable("required_if:units,100|nullable|string|max:40"),
        ],
        handle: |_, values| Box::pin(async move {
            let units = values["units"].as_i64().ok_or_else(|| openrust::abort(422))?;
            Ok(vec![Block::Statistic {
                title: "預計用量".into(),
                value: (units * 5).to_string(),
            }])
        }),
    });

    fn blocks(_: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
        Box::pin(async { Ok(Vec::new()) })
    }
}

openrust_admin::register_page!(Estimate);
```

## 在資源頁面插入區塊 {#resource-slots}

在 `impl Resource` 中實作以下方法，即可在新增表單底部加入說明。其他位置預設留空。`Header` 與 `Toolbar` 顯示在清單上方及工具列，`Edit` 和 `Detail` 分別用於編輯表單與詳細資料。當前帳號沒有對應操作權限時，伺服器會省略相應區塊，編輯還需詳細資料權限。

區塊屬於整個資源，隨 `GET /schemas/{resource}` 傳回，適合說明文字、統計和上文的同源元件。只提供當前帳號可以看到的內容。請勿在此讀取特定記錄的私密欄位，存取記錄仍須使用已授權的詳細資料介面。

```rust
fn blocks(
    slot: openrust_admin::ResourceSlot,
    _actor: &serde_json::Value,
) -> Vec<openrust_admin::Block> {
    match slot {
        openrust_admin::ResourceSlot::Create => vec![openrust_admin::Block::Text {
            title: "Catalog".into(),
            body: "Check the parent before saving.".into(),
        }],
        _ => Vec::new(),
    }
}
```

要為單筆記錄補充內容，可實作 `async fn record_blocks(actor: &Value, record: &Value) -> Result<Vec<Block>, HttpError>`。詳細資料頁會附加 `?blocks=1`。伺服器核對記錄歸屬、篩選可讀欄位與關聯後才呼叫鉤子，在 `data` 同層傳回 `blocks`，預設為空陣列。未傳參數時略過鉤子並省略 `blocks`。鉤子中額外查詢的資料仍需個別授權。

用 `Block::Timeline { title, items }` 顯示版本或操作記錄。每一項是兩個字串組成的元組，分別表示事件與說明。介面依傳入順序顯示純文字。部落格按版本由新到舊分批查詢目前文章，每頁最多 20 筆，顯示版本號、還原來源與儲存時間。歷史正文、摘要與編輯者不會隨時間線傳回。

有大量記錄時改用 `record_block_page(actor, record, cursor)`。前兩個參數同 `record_blocks`，第三個是 `Option<openrust::pagination::Cursor>`。非同步傳回 `Result<(Vec<Block>, Option<String>), HttpError>`，末頁的游標為 `None`。每次都按目前權限與記錄限制查詢範圍，游標只用於定位。見[部落格修訂](blog.md#drafts)。

要在獨立編輯頁加入[文字暫存](blog.md#autosave)，請在有版本欄的資源宣告 `const AUTOSAVE_FIELDS: &'static [&'static str] = &["title", "summary"];`。只列出允許暫存的一般文字或多行文字欄位，預設關閉。

可用 `Resource::BLOCK_ABILITIES` 宣告檢視記錄區塊所需的附加權限。`Resource::action_abilities(action)` 指定動作依賴的既有權限，動作清單、執行和佇列消費均會檢查。`Resource::selectable(query)` 用於在已授權的關聯查詢上附加條件，候選、已選值和寫入驗證共用。見[部落格標籤](blog.md#tags)。

### 從宿主擴充資源插槽 {#resource-hooks}

啟用部落格後，將以下宣告放在應用程式已載入的模組中。第一項附加說明，第二項由宿主取代這段說明，最後只呼叫第二個回呼。論壇可用 `module_forum::TopicResource`。引用資源的模組應宣告對應相依性。

每個資源和插槽分開排序。先呼叫資源的 `blocks`，再執行附加項，最後執行明確指定的取代項。同階段依優先順序由小到大，再按名稱字典序執行。用 `.replace("default")` 取代目前插槽的全部預設區塊。名稱重複、重複取代、找不到目標或嘗試取代另一個取代項都會導致啟動失敗。回呼只收到目前帳號，只有插槽獲准時才會呼叫。變更註冊後請重新編譯並重新啟動。

```rust
use module_blog::ArticleResource;
use openrust_admin::{Block, ResourceHook, ResourceSlot, register_resource_hook};

register_resource_hook!(ResourceHook::new::<ArticleResource>(
    ResourceSlot::Header,
    "editor.check",
    |actor| vec![Block::Text {
        title: "Editorial".into(),
        body: format!("Editor {actor}"),
    }],
).priority(10));

register_resource_hook!(ResourceHook::new::<ArticleResource>(
    ResourceSlot::Header,
    "site.check",
    |actor| vec![Block::Text {
        title: "Editorial".into(),
        body: format!("Site editor {actor}"),
    }],
).replace("editor.check"));
```

## 欄位字典 {#options}

用 `./artisan admin:openapi` 產生工作階段用戶端。四個字典操作使用 `/dashboard/dictionaries` 和 `/dashboard/dictionaries/{record}`。遇到 409 時重新取得項目，比對變更後再儲存。請確認代理會轉送 DELETE 的 JSON 請求本文。個人權杖不能管理字典。

升級後執行 `./artisan migrate`，用 `./artisan admin:user 42` 為指定管理員同步 `admin.dictionaries.manage`。在「系統管理 → 資料字典 → 字典類型」點選已登記的 `todo_priority`，填寫名稱並儲存，進入項目調整標籤、顏色、啟停與順序。重新開啟待辦表單或篩選即可查看變更。停用項目仍可顯示及篩選，不能作為新值提交；編輯舊紀錄時省略未變的停用欄位。

在 `impl Resource` 中宣告 `const DICTIONARIES: &'static [(&'static str, &'static str)] = &[("kind", "forum_kind")];`，綁定可寫文字欄位。若欄位有固定 `options`，建立類型時自動載入所有鍵，後台不能增刪業務鍵。無固定選項時請先建立類型與項目，否則沒有可寫選項。已綁定項目只能停用，不能刪除。每次請求讀取資料庫，無須清除快取。

字典變更後，在綁定該字典的資源清單點選工具列的重新整理按鈕。清單保留目前篩選，並重新讀取標籤和停用狀態。欄位定義讀取失敗時，點選重試即可重新載入。

`GET /dashboard/dictionaries` 回傳 `items` 和欄位引用 `bindings`。向同一路徑 POST `{"code":"channels","label":"管道","enabled":true,"entries":[{"value":"web","label":"網頁","enabled":true}]}` 建立類型。對 `/{id}` 子路徑 PUT 時提交去掉 `id` 的完整物件，包含 `revision` 和排好序的 `entries`（最多 500 項）；DELETE 傳 `{"revision":1}`。舊版本、重名、刪除非空或被引用類型回傳 409。獨立用戶端從資源 Schema 的 `options`、`disabled_options`、`colors` 讀取顯示資訊，從 `form.properties` 的 `enum` 讀取可寫值。靜態 OpenAPI 標記 `x-admin-dictionary`。

在 `FIELDS` 使用 `Field::new("kind", "分類").options(&[("news", "新聞"), ("guide", "指南")]).filterable().writable("required|string")` 宣告固定選項。多個資源可引用同一常數切片。僅一般文字欄位支援字典，鍵必須唯一，鍵和顯示名稱都不能為空。修改後重新編譯。

清單與詳情顯示名稱，遇到舊值時顯示原值。表單、篩選與 Excel 匯入使用儲存鍵，例如 `news`。無效寫入傳回 422 和 `errors.kind`。獨立用戶端可讀取 Schema 的 `fields[].options`，或從 OpenAPI 寫入欄位與篩選參數讀取 `enum` 和 `x-enum-labels`。

## 組織、部門、職位與資料範圍 {#organization}

執行 `./artisan admin:openapi` 匯出 `/organization` 下的 14 個工作階段操作。使用目錄中的數字 ID 區分同名部門。請求 `GET /organization/users` 時傳入 `with_assignments=1` 讀取任職。調職使用 PATCH `/organization/members/{user}/{department}/{position}`，路徑填寫原任職，JSON 中傳入目標 `organization`、`department` 和 `position`。遇到 409 時重新整理目錄。

升級後執行 `./artisan migrate`，既有組織預設沒有負責人。擁有 `admin.organization.manage` 的管理員可以在「組織管理」點選成員人數，依姓名或使用者編號搜尋，並從該組織任一層級的部門成員中選擇負責人。任命不授予角色或後台存取權。兼任多個部門或職位的成員只計算一次。

`GET /organization` 的 `companies` 回傳 `members`、`leader_id` 和 `leader_name`。用 `GET /organization/companies/2/members?search=7&page=1&per_page=20` 讀取候選人，向 `PUT /organization/companies/2/leader` 提交 `{"original":0,"leader_id":7}` 任命使用者 7。交接時將 `original` 設為現任編號，解除時將 `leader_id` 設為 0。非本組織成員回傳 422；現任已變更、向停用組織任命或移除負責人在本組織的最後一項任職回傳 409。其他組織的任職不計入。可在操作記錄依 `admin.api.organization.company_leader` 查詢交接。

職位管理可依名稱或編碼搜尋。執行 `./artisan migrate` 後，既有職位和新增時省略編碼的職位顯示 `pos-職位編號`，任職關係不變。向 `/organization/positions` POST `{"name":"編輯","department_id":3,"code":"desk_editor"}` 可指定編碼。不同部門可使用相同職位名稱，編碼全站唯一，包括已停用職位。編碼限 1～64 個英文字母、數字、底線或連字號，去除首尾空格並儲存為小寫。`pos-` 前綴保留給系統。格式錯誤回傳 422，重名或編碼衝突回傳 409。

向 `/organization/positions/7` PUT `{"name":"主編"}` 保留原編碼，傳 `"code":null` 恢復自動編碼。任職仍依職位編號關聯，改編碼不授予角色。跨部門調動職位前須先調整衝突任職，否則名稱和編碼都不會儲存。回復職位編碼遷移前請備份自訂編碼。

部門名稱只需在同一組織的同一上級下唯一。例如「華東 / 支援組」和「華南 / 支援組」可同時存在。頂層部門共用上級 `0`，停用的部門仍占用名稱。新增、改名或移動時若與同層重名，介面會回傳 409，原記錄保持不變。可依名稱篩選，核對完整路徑後再查看直屬成員。

跨組織移動前，先移走子部門、調整成員任職並解除角色對該部門的指定資料範圍，否則回傳 409。成功移動後可在操作記錄中依 `admin.api.organization.rename` 查詢 `move_department` 和部門編號。回復到舊版前，請先處理同一組織內不同分支的重名；仍有衝突時回復會停止，保留記錄和同層唯一限制。

多層部門升級先執行 `./artisan migrate`，原部門保持頂層。向 `/organization/departments` POST `{"name":"平台組","organization_id":1,"parent_id":2}` 建立子部門。向 `/organization/departments/3` PUT `{"name":"平台組","parent_id":0}` 移回頂層；改名時省略 `parent_id` 保持原層級。上級必須屬於同一組織，不允許掛到自身或後代。存在下級時無法刪除或跨組織移動。任職使用完整部門路徑，同部門權限仍按直接任職判斷。

安裝並執行遷移後，`admin_organizations` 有一個啟用的預設組織。新安裝的組織名稱為「默认组织」，編碼為 `default`，不建立範例部門或職位。可在組織管理直接改名。單一組織時，新增部門和指派任職自動選取該組織；新增其他組織後可手動選擇。建立部門時省略 `organization_id` 使用目前預設組織，編輯時省略則保留原歸屬。

`GET /organization` 的 `companies` 傳回 `is_default` 和穩定的 `code`；請以 `is_default` 判斷目前預設組織。具有 `admin.organization.manage` 時，向 `PUT /organization/companies/2/default` 提交 `{"original":1}`，其中 1 是目前預設組織編號。目標已停用、原值過期、停用或刪除目前預設組織均傳回 409。切換會記錄稽核，不轉移部門、職位和任職，也不授予角色或擴大資料權限。

升級時若有未歸屬部門，會建立獨立預設組織，避免併入既有公司；否則優先使用編號最小的已啟用組織。未綁定部門的舊職位透過 `shared_organization_id` 在原組織內共用，保留任職編號。新職位應指定部門。綁定共用職位前請先調整其他部門的任職。回滾保留組織和部門歸屬；請先備份以便還原預設選擇與共用範圍。

向 `/organization/companies` POST `{"name":"某某公司"}`，用傳回的 `data.id` 作為 `/organization/departments` 的 `organization_id`，再用部門編號作為 `/organization/positions` 的 `department_id`。三步均提供 `name`。不同組織可有同名部門。職位與部門不符傳回 422，刪除仍有下級的組織傳回 409。回復遷移前先消除跨上級重名並備份歸屬關係。

### 多層分類 {#category-tree}

在宿主 `categories` 表準備自動遞增 `id`、`name`（80 字元）、`description`（500 字元）、`status`（`enabled` 或 `disabled`）及預設為 0 的整數 `parent_id`。舊分類會成為頂層。以 `openrust_admin::register_resource!(openrust_admin::Categories);` 取代同路徑登記，授予所需的 `category.*` 權限。清單可展開、搜尋及新增子分類。

`GET /categories?tree=1` 按編號傳回完整目錄，依 `parent_id` 組樹。一般清單仍分頁。向 `/categories/7` PATCH `{"parent_id":2}` 移動分支，傳 0 回到頂層。不存在的上層、自身及後代傳回 422，刪除有子分類的節點傳回 409。

[CMS 欄目](cms.md)重用樹狀編輯器。在對應的 `Resource` 實作中加入以下宣告，依序傳入與 `scope` 相同的資料表名稱、父鍵、標題欄。清單和詳細資料都要包含這兩個可讀欄位。父鍵為可寫、非空、預設為 0 的整數，標題為文字。若啟用搜尋，依標題搜尋。兩欄皆不可設為受保護欄位。介面透過 `tree.parent` 和 `tree.label` 讀取欄位名稱。只能選取可見的上層，若有不可見子項也不能刪除。寫入時依 ID 順序鎖定目錄，大型目錄應先評估鎖定競爭。

```rust
const TREE: Option<openrust_admin::Tree> =
    Some(openrust_admin::Tree::new("cms_sections", "parent_id", "title").sortable("position"));
```

若需同層排序，請在資料表中增加專用整數欄位 `position`，預設值可設為 `1000000`。請勿在 `FIELDS` 中宣告這個欄位。資源需啟用版本欄位，再於 `Tree::new(...)` 後呼叫 `.sortable("position")`。已安裝部落格的應用請執行 `./artisan module:migrate Blog --force` 新增順序欄位。點選樹狀表格的「拖曳排序」，拖曳節點或使用上下箭頭，確認後才會儲存。

`POST /blog-categories/reorder` 需要清單和更新權限。用 `{"parent":5,"ids":[8,6],"versions":{"6":1,"8":2}}` 提交該上層下的所有同層節點，最上層用 0，最多 100 個。用 `?tree=1` 讀回。節點集合或版本發生變化時傳回 409，請重新整理後重試。排序不改變上層。

### 成員任職與資料範圍

執行 `./artisan migrate` 後，在「成員任職」依姓名或編號搜尋，也可在組織樹選擇組織、部門（含下屬部門）或職位。獨立用戶端可用 `GET /organization/users?with_assignments=1&assignment=departments:2&page=1`。將篩選值換成 `companies:1` 或 `positions:3` 可依組織或職位查詢。結果排除本人，依使用者分頁，每人列出全部任職；省略 `with_assignments` 時只回傳編號和姓名。

在任職列點選「設為主職」。一人最多一項主職，其他任職顯示為兼任。新舊任職預設不指定主職，調職保留主職標記，解除該任職後不會自動指定其他職位。所有任職仍參與部門權限計算。需要 `admin.organization.manage`，不能操作本人。向 `PUT /organization/users/7/primary` 提交 `{"original":null,"primary":{"department":2,"position":3}}`。切換時 `original` 傳入目前主職的部門和職位編號；取消時 `primary` 傳入 `null`。`original` 已過期或目標任職不存在回傳 409。`GET /organization?user=7` 的 `assignments[].primary` 是布林值；操作記錄依 `admin.api.organization.primary` 查詢。

在「使用者管理」或「成員任職」中，點選現有任職旁的「調職」，選擇目標組織、部門和職位，核對變更前後的完整路徑再確認。調職只取代所選任職。其他兼任和角色保留，後續請求依新任職計算部門資料範圍。若需要兼任，請用「指派職位」。

獨立用戶端向 `PATCH /organization/members/7/2/3` 提交 `{"organization":1,"department":4,"position":5}`，將使用者 7 在部門 2 的職位 3 調到組織 1、部門 4 的職位 5。需要 `admin.organization.manage`，禁止為自己調職。成功回傳 204，原任職和目標任職在同一交易內變更。職位不符或原地調職回傳 422；原任職已移除、目標已兼任、組織歸屬變更、目標停用或會使負責人失去必要任職時回傳 409，操作不會部分生效。請重新讀取 `GET /organization?user=7` 後再決定是否重試。稽核事件 `admin.api.organization.transfer` 的 `department`、`position` 為原任職，成功時 `ids` 依序為目標組織、部門、職位編號。

升級後執行 `./artisan migrate` 建立 `admin_departments`、`admin_positions` 和 `admin_assignments`，再用 `./artisan admin:user 42` 同步管理員權限。將 `42` 換成實際管理員編號。`admin.organization.manage` 允許管理所有部門、職位及其他使用者的任職。它能改變業務資料的可見範圍，只授予可信任的組織管理員。

新增部門和職位，再依姓名或編號尋找成員。一人可以跨部門兼任多個職位。`GET /organization?user=7` 傳回目錄和該使用者的任職。向 `/organization/members/7/2/3` 傳送 `PUT` 或 `DELETE`，即可新增或解除使用者 7 在部門 2 的職位 3。無法自行指派或解除任職，刪除仍有人任職的部門或職位會傳回 409。

在部門管理依組織和名稱篩選，搜尋子部門會顯示完整路徑。在職位管理還可限定所屬部門。點選「直屬成員」人數查看名單。`GET /organization` 的部門和職位包含 `members`，僅統計直接任職的不同使用者，不含下級部門。同一使用者在該部門兼任多職只計一次。`GET /organization/departments/2/members` 和 `GET /organization/positions/3/members` 需要 `admin.organization.manage`，支援 `search`（姓名或使用者編號）、`page` 和 `per_page`。唯讀名單包括本人，僅傳回編號和姓名。

升級後執行 `./artisan migrate`。部門的 `sort_order` 為 0～999999 的整數，越小越靠前，同值依名稱和編號排列。舊部門預設為 0，更新時省略則保留原值。

在部門列點選「設為負責人」，從直屬成員中選擇。`GET /organization` 傳回 `leader_id` 和 `leader_name`。向 `PUT /organization/departments/2/leader` 提交 `{"original":0,"leader_id":7}`，`original` 是目前負責人編號，0 代表未指定。解除時傳 `{"original":7,"leader_id":0}`。需要 `admin.organization.manage`，非直屬成員傳回 422，負責人已變更或移除其最後一個直屬職位傳回 409。負責人身分不授予角色或資料權限。

部門預設啟用。依部門狀態篩選時，清單顯示相符部門的完整路徑。向 `PUT /organization/departments/2/status` 提交 `{"enabled":false}` 停用，提交 `true` 可恢復。需要 `admin.organization.manage`。仍有下級部門、負責人、任職或指定部門資料權限引用時傳回 409，請先完成遷移和交接。停用後保留職位定義，禁止新增下級、綁定職位或分配成員。`GET /roles/scopes` 不列出已停用部門，直接提交其編號傳回 404。

組織和職位也支援依狀態篩選。升級後執行 `./artisan migrate`，原記錄預設啟用。使用 `admin.organization.manage` 向 `PUT /organization/companies/1/status` 或 `PUT /organization/positions/3/status` 提交 `{"enabled":false}` 停用，改為 `true` 恢復。組織仍有部門（含已停用部門）或職位仍有任職時傳回 409。停用後無法向該組織新增或遷入部門，也無法向該職位分配人員。操作保留原編號，不修改角色或資料範圍。

在 `Resource::scope` 使用 `openrust_admin::organization::same_department(Db::table("reports")?, "owner_id", actor)`，只查詢擁有者與目前使用者至少共有一個部門的報表。未任職時結果為空。職位不授予操作權限，新增時仍須在 `creating` 設定可信任的擁有者並驗證任職資格。

## Excel 和 CSV 匯入匯出 {#excel}

資源清單可以選擇「匯出 CSV」，也可在匯出網址加上 `format=csv`。省略格式時仍回傳 XLSX。CSV 使用帶 UTF-8 BOM 的逗號分隔檔，文字以雙引號包圍。以公式標記開頭的文字會加上單引號，避免試算表直接計算。部分軟體會在重新儲存時移除保護。需要精確保留文字時請使用 XLSX。

向同一個匯入網址提交副檔名為 `.csv` 的 UTF-8 檔案，可帶 BOM。首列為可寫入欄位名稱，最多 2 MiB、100 筆紀錄，欄數必須一致。包含逗號、換行或引號的欄位用雙引號包圍，內部雙引號寫兩次。空白儲存格視為未提供。整數用十進位，布林值用 `true`、`false`、`1` 或 `0`，集合用 JSON 陣列。匯入沿用資源驗證及整批交易。此處僅說明同步資源交換，成員目錄仍使用 XLSX。

部落格匯入草稿需同時授予 `blog.article.create` 和 `blog.article.import`。論壇主題只開放匯出。以下網址相對於後台 API 前綴。

1. 請求 `POST /blog-articles/import/template?format=csv` 下載僅含可寫欄名的範本。省略查詢參數可下載 XLSX。列表匯出可能包含唯讀欄位，匯入請使用表單欄名。
2. 將檔案作為 multipart 欄位 `file` 提交到 `POST /blog-articles/import/preview`，查看記錄數 `data.total` 和失敗清單 `data.failures`。每項只提供邏輯記錄序號 `row`（從 2 開始）和欄名清單 `fields`（可能為空）。檔案結構錯誤回傳 422。預檢準備資料但不寫入草稿，驗證鉤子應避免副作用。
3. 核對後將檔案再次提交到 `POST /blog-articles/import`。各步都核驗兩項權限。提交時會重新驗證上傳內容，關聯檢查、寫入鉤子或資料庫約束仍可能拒絕整批寫入。成功後每篇草稿從第 1 版開始。

預檢有錯誤時，按「下載錯誤清單」選擇 CSV 或 XLSX。獨立用戶端可將同一檔案再次以 `file` 提交到 `POST /blog-articles/import/failures?format=csv`。省略格式時傳回 XLSX。伺服器重新檢查建立與匯入權限、欄位存取權及檔案內容，僅輸出 `row` 和 `fields` 兩欄。邏輯記錄中的換行不另計一列。沒有錯誤時只有欄名。清單不含儲存格原值，也不寫入草稿。

**在背景匯入部落格草稿**

設定可讓 Worker 直接處理的佇列，例如 `QUEUE_CONNECTION=database`。Web 和 Worker 必須使用相同的資料庫和共用的私有上傳磁碟。執行 `./artisan migrate --force` 建立回執表 `admin_transfers` 及佇列批次資料表，再啟動 `./artisan queue:work`。請重新啟動既有常駐程序。同步佇列仍可直接匯入，無法提交背景工作。

在文章清單選擇檔案，預檢通過後勾選「背景執行」。開啟「匯入記錄」查看個人進度、取消排程中的工作，或在修正權限與資料限制後重試。Worker 會重新驗證帳號、權限、檔案摘要和每筆記錄。整份檔案在同一交易中建立草稿，任一列失敗即全部復原。背景執行沿用同步匯入的檔案和筆數限制。

工作階段用戶端須具備檢視清單、匯入與建立權限。將 `file` 上傳至 `POST /blog-articles/import/queue`，202 傳回 `id`、`batch` 和 `attempt`。透過 `GET /blog-articles/transfers` 每次讀取最多 25 筆個人記錄，下一頁傳入 `before=最後一筆編號`。將目前的嘗試編號（例如 `{"attempt":1}`）提交至 `POST /blog-articles/transfers/{id}/cancel` 或 `/retry`。取消傳回 204，重試傳回 202 並更新嘗試編號。收到 409 時先重新整理記錄。所有寫入操作都要附上 CSRF 權杖。

背景工作最多允許領取三次。Worker 意外退出後，佇列可在租約到期後重新投遞。接手的 Worker 會先核對回執，不會再次建立已完成的草稿。權限、檔案或資料驗證失敗時需要人工處理。

成功後刪除來源檔案。失敗的檔案自首次提交起可保留 24 小時，重試不延長期限。定時執行 `./artisan admin:transfers:prune` 清除過期檔案並保留回執。自訂資源需同時將 `IMPORT` 和 `QUEUED_IMPORT` 設為 `true`，使用與回執相同的資料庫連線，表單不可包含密碼欄位。

### 背景匯出與下載結果

在資源列表篩選後選擇背景匯出 CSV 或 XLSX，再開啟「匯入匯出任務」。這裡僅顯示本人仍有權限檢視的任務，可依資源路徑、方向、狀態和提交時間篩選。等待中的任務可以取消，失敗後可在保留期內重試。請啟動佇列 Worker，並讓所有應用程式副本與 Worker 存取同一私有儲存空間。

例如，請求 `POST /blog-articles/export/queue?format=csv&search=Alpha`，從 `GET /transfers?resource=blog-articles&direction=export` 取得回執，再透過 `POST /blog-articles/exports/{id}/download` 下載。每頁最多 25 筆，下一頁用 `before` 指定上一頁最後一個 ID。Worker 依執行時的資料與權限匯出，最多 1000 列。執行與下載均需列表與匯出權限。下載時重新核對可見欄位與篩選結果，變動時回傳 409，請重新匯出。結果自提交起保留 24 小時，逾期回傳 410。清理命令也會刪除過期結果，已完成的回執仍保留。

使用 `admin,blog,forum` 建置並執行 `./artisan migrate`。部落格需同時授予 `blog.article.view_any` 和 `blog.article.export`，論壇需同時授予 `forum.topic.view_any` 和 `forum.topic.export`。既有管理員可用 `./artisan admin:user 1` 同步權限（將 `1` 換成管理員編號）。在草稿或主題清單按「匯出 Excel」，或攜帶 CSRF 權杖和清單查詢參數請求 `POST /blog-articles/export`、`POST /forum-topics/export`。每次下載重新核對作者和讀取範圍。活頁簿只含清單欄位，不包含正文和作者編號。啟用匯出不會開放匯入。

完整和純 API 安裝均已包含 Excel。在資源的 `impl Resource` 中依需要加入 `const EXPORT: bool = true;` 或 `const IMPORT: bool = true;`，重新編譯並授予對應權限。兩個介面均需傳送 CSRF 權杖。

以文章為例，`POST /articles/export?filter[status]=draft&sort=-title` 需要 `article.view_any` 和 `article.export`。回應是 XLSX 檔案。匯出沿用清單的資料範圍、搜尋、篩選、排序和 `grid()` 欄位，忽略分頁。超過 1000 筆時傳回 422，請縮小範圍。數字以文字寫入，以保留長編號。

`POST /articles/import` 需要 `article.create` 和 `article.import`。提交 `multipart/form-data` 的 `file` 欄位，使用不超過 2 MiB 的單工作表 XLSX，解壓縮後最多 8 MiB。首列從 A1 開始連續填寫 `form()` 的欄位名稱，例如 `title` 和 `content`，後續最多 100 筆。請勿包含公式、唯讀欄位或空白列。空表單不提供匯入。每筆沿用新增驗證和 `creating`，整批在同一交易內新增，成功傳回 201 和 `data.ids`。

## 工作台統計 {#dashboard}

資料概覽中的操作分析使用目前帳號可讀的稽核記錄。依本地日期、本人或目前任職篩選，選擇事件排行、每日趨勢或來源，點選一列展開明細。時間依瀏覽器時區計算，結束日期包含當天。記錄依編號遞減每次載入 20 筆，比例、趨勢與明細僅針對已載入的記錄，點選「載入更多」繼續。重設會清除篩選並重新讀取。沒有記錄的日期不補零。

`GET /audit` 需要 `admin.audit.view`。用 `module=login` 篩選來源。依目前任職篩選另需 `admin.organization.manage`，提供 `assignment=companies:1`、`departments:2` 或 `positions:3`。範圍超過 1000 人時回傳 422，請縮小範圍。調職後歷史操作依新歸屬查詢。

在「操作日誌」開啟寫入紀錄，可查看請求編號、HTTP 狀態和已記錄的目標。成功修改具有版本號的資源後，可以比較新舊版本號。移入資源回收筒與還原也會顯示刪除狀態變化。表單只列出提交過的可見列表欄位名稱，不儲存內文與密碼值。失敗請求保留狀態，不記錄已提交的變更。

啟用 Excel 後，同時授予 `admin.audit.view` 和 `admin.audit.export` 才能匯出目前篩選頁。`POST /audit/export` 沿用 `GET /audit` 的篩選參數和游標，每次最多匯出 20 筆 CSV 紀錄，不含 IP、工作階段關聯編號與請求內文。透過 [Activitylog](./activitylog.md) 管理保留期限。例如 `./artisan activitylog:clean admin --days=90` 會刪除超過 90 天的後台日誌，執行前請確認保留要求。

在稽核頁開啟「安全事件」。具有 `admin.audit.view` 的安全人員可篩選拒絕存取、工作階段撤銷、密碼重設及權限變更。`GET /audit/risks?risk=reset&severity=high&state=open` 依編號遞減傳回最多 20 筆，以 `before` 繼續翻頁。核對原請求、操作者、目標與時間後再處理警示。

同時具有 `admin.audit.respond` 時，向 `POST /audit/risks/{record}` 提交 `{"result":"acknowledged"}` 確認事件，再以 `verified`、`contained` 或 `false_positive` 記錄已查證正常、風險已控制或誤報。確認和處置各自新增記錄，保留原始事件。收到 409 時請重新整理並核對處理人。處置結果用於稽核，實際強制登出或調整權限仍須執行對應操作。

啟用 Admin 與 [Pail](../the-basics/logging.md#tailing-log-messages-using-pail) 後，用 `openrust_admin::register_page!` 在應用程式中註冊 `openrust_admin::LogEvents`，並向維運帳號授予 `admin.pages.log-events.view`。執行 `./artisan pail` 時，「執行記錄」最多顯示最近活動擷取中的 20 筆完整紀錄，包含時間、等級、來源和有效的請求編號。記錄本文與上下文保留在擷取中。沒有活動擷取時，頁面會說明目前狀態。

啟用 [Pulse](./pulse.md) 後，工作臺會向通過 Pulse 授權的帳號顯示入口。開放指標存取前請設定 Pulse 的授權規則。

宿主編譯了 OpenTelemetry 或 [New Relic](./new-relic.md) 後，可註冊 `openrust_admin::TelemetryStatus`，並向維運帳號授予 `admin.pages.telemetry-status.view`。「遙測狀態」顯示 OpenTelemetry 是否已設定追蹤匯出及目前程序的 New Relic 出口計數。送達結果請在收集端核對。可用框架產生的回應 `X-Request-Id` 尋找追蹤中的 `openrust.request.id` 屬性。用戶端提供的請求編號保留在原請求流程中，指標維度不包含請求編號。

啟用 [AI SDK](../ai/ai-sdk.md) 後，可註冊 `openrust_admin::AiProviders` 並向維運帳號授予 `admin.pages.ai-providers.view`。頁面透過宿主的 AI 管理器解析具名文字模型，啟用 Bedrock 時也會顯示對應模型。業務呼叫繼續走應用程式既有的 HTTP 或佇列入口。

啟用 [AI 閘道](../ai/ai-sdk.md#model-gateway) 後，可註冊 `openrust_admin::AiGatewayStatus` 並授予 `admin.pages.ai-gateway.view`。頁面顯示模型別名和上游順序、分組限額，以及最近 20 次嘗試的狀態和 Token 用量。用量記錄、輸出配額、預算和計費按實際啟用狀態顯示。閘道設定和憑證繼續由宿主管理。

啟用 [Webhook Client](./webhook-client.md) 或 [Webhook Server](./webhook-server.md) 後，用 `openrust_admin::register_page!` 註冊對應頁面。在應用程式實作 `WebhookScope`，指定記錄範圍和資料庫連線。`INBOUND_PROFILES` 決定接收設定摘要顯示哪些設定，`OUTBOUND_ENDPOINTS` 指定可暫停及恢復的端點。

- `WebhookReceipts<S>` 顯示已驗證請求的耗盡記錄和處理嘗試。
- `WebhookDeliveries<S>` 顯示失敗投遞、結果待核對的嘗試及已記錄的 HTTP 狀態碼。
- `WebhookEndpoints<S>` 按頁面顯示的修訂編號暫停或恢復端點。收到 409 時先重新整理頁面再重試。

授予 `admin.pages.<page>.view` 可開啟頁面，授予 `admin.pages.<page>.submit` 可使用表單。預設頁名為 `webhook-receipts`、`webhook-deliveries` 和 `webhook-endpoints`。申請人工重播時填寫原因，由應用程式的重播策略授權，操作者來自登入帳號。獲准的重播由既有派送或恢復排程及佇列 Worker 處理。結果不明時先向接收方核對，再決定是否申請重播。頁面僅顯示中繼資料，本文、目標 URL 和簽章金鑰留在原有儲存中。

啟用[支付擴充](./pay.md)後，可登記 `PayOrders<S>`，按業務記錄對帳、查詢退款或提交已核准的退款。應用程式透過 `PayScope` 驗證權限，並從業務記錄取得商家、預期訂單金額和具有穩定編號的已核准退款。表單使用這些伺服器端資料。金額衝突回傳 409。渠道結果不明時，按原業務編號查詢退款狀態。訂單與退款是否完成，以實際金額及狀態為準。

啟用 [Cashier](./billing.md) 後，可登記 `CashierBilling<S>`，查看指定業務主體的訂閱和指定帳單。應用程式透過 `CashierScope` 檢查歸屬並提供計費設定和主體鍵。授權後可以向渠道核對已知訂閱，並更新回呼使用的同一份訂閱記錄。帳單金額以貨幣最小單位顯示。頁面僅顯示維運所需欄位，支付憑證和帳單下載網址留在原有系統中。

按需使用 `openrust_admin::register_page!` 註冊頁面。授予 `admin.pages.pay-orders.view` 或 `admin.pages.cashier-billing.view` 可存取頁面，相應的 `.submit` 權限用於提交表單。每次表單提交亦會執行應用程式在範圍鉤子內定義的訂單、退款和客戶權限檢查。支付及訂閱回呼繼續使用既有驗簽處理器。

啟用 [Web3](./web3.md) 後，可註冊 `Web3Status<S>`，透過 `Web3Scope` 指定允許探測的具名連線。表單沿用框架的連線管理器核對鏈 ID，結果顯示預期鏈 ID 和探測狀態。

啟用 [gRPC](../digging-deeper/grpc.md) 後，實作 `GrpcScope` 並註冊 `GrpcStatus<S>`。每項 `GrpcCheck` 指定具名客戶端和提供標準健康檢查的服務。請求沿用應用程式的客戶端攔截器和 TLS 設定，頁面回報可服務、無法使用、拒絕授權或逾時狀態。

`VanityStatus` 顯示 `evm:wallet:vanity` 的登記狀態。`TinkerStatus` 顯示 `tinker` 的登記狀態，並可透過 Tinker 既有的 Artisan 介面執行固定的 `inspire` 檢查。交互工具仍透過終端機使用。

按需使用 `openrust_admin::register_page!` 註冊頁面。授予 `admin.pages.<page>.view` 可開啟頁面，授予 `.submit` 可執行檢查。預設頁名為 `web3-status`、`grpc-status`、`evm-wallet-vanity` 和 `tinker-status`。

編譯 [Inertia](../getting-started/frontend.md) 或 [MiniJinja](../the-basics/views.md#jinja-route-links) 後，可註冊 `RenderingStatus<S>` 查看前端資源和視圖狀態。`RenderingScope::INERTIA_ENTRY` 指向應用程式的 Vite 入口，`RenderingScope::JINJA_VIEW` 指向接受空視圖資料的專用診斷範本。頁面顯示預設首頁和 SSR 設定、Vite 入口解析及範本呈現結果。頁面僅顯示呈現狀態，範本輸出仍由應用程式自己的視圖提供。

授權 `admin.pages.rendering-status.view` 後可查看頁面。Admin 隨套件提供的資源可與宿主前端同時使用。部署獨立製品並啟用 Inertia 首頁時，隨製品提供應用程式的 Vite 製品及 Inertia 根視圖。

啟用 Telescope、Activitylog 並設定 `TELESCOPE_ENABLED=true` 後，在稽核頁開啟「例外記錄」。讀取摘要需要 `admin.audit.view` 和 `admin.exceptions.view`。關閉收集時清單傳回 `enabled: false`。啟用收集會儲存診斷資訊，請先設定存取控制及清理週期。

`GET /audit/exceptions?module=blog&class=PublishError` 依例外群組傳回篩選範圍內的次數、首末時間及最新樣本。`created_from` 和 `created_before` 使用 Unix 秒，包含起點、不含終點。以 `before` 繼續翻頁。`context.module`、`context.request_id` 和 `context.environment` 來自收集時的上下文，缺少時留空。

另授予 `admin.exceptions.trace` 後可透過 `GET /audit/exceptions/{incident}/trace` 檢視檔名、行號及最多 50 筆堆疊函式資訊。系統不會傳回絕對路徑、參數或原始例外訊息。另授予 `admin.exceptions.resolve` 後可向 `POST /audit/exceptions/{incident}/resolve` 提交最新樣本編號標記處理。收到 409 時請重新整理，確認是否已處理或出現新樣本。

首次開啟工作台時，開站指引會列出有權存取的網站設定和使用者管理入口。關閉後，目前的瀏覽器會依後台路徑和帳號記住選擇。快捷入口優先顯示收藏。最近登入使用本人活動記錄，不需要全站稽核權限。具備 `admin.system.view` 權限時，`GET /dashboard` 也會回傳 `data.versions.framework` 和 `data.versions.admin`。版本連結指向系統資訊頁。

資源計數、媒體、組織和最近操作分別載入。某項失敗時可單獨重試，其他卡片仍可使用。頂部重新整理會重新讀取各項資料。個人待辦只統計本人記錄，可從待辦卡片的「分配給我」進入團隊任務。

工作台和資料概覽可以切換已啟用統計的資源。選取清單中具有 1～6 個選項的可篩選欄位，用環形圖或長條圖查看分布。瀏覽器依後台路徑與帳號記住資源、欄位和圖形偏好。每個選項透過一次清單請求取得總數。百分比依各選項的計數總和計算，不含未分類的記錄。點選圖例進入對應篩選結果，點選總數則開啟未篩選的清單。

點選未讀數進入只顯示未讀訊息的收件匣，或直接在工作台用勾選按鈕標為已讀。訊息讀取失敗時可單獨重試；圖表請求失敗不影響處理訊息。

系統監控和開發工具分別檢查以下唯讀權限。`GET /dashboard/system` 需要 `admin.system.view`，傳回版本、作業系統、架構、路由與套件數量、設定及路由快取狀態。`GET /dashboard/routes` 需要 `admin.routes.view`，只列出 HTTP 方法和路徑範本。`GET /dashboard/packages` 需要 `admin.packages.view`，傳回應用程式探索到的套件名稱及版本。獨立前端從 `GET /me` 的 `abilities` 判斷是否顯示這些入口。

服務健康頁每次重新整理時都會重新檢測資料庫、快取和佇列。同步佇列顯示 `unconfigured`，獨立服務存取失敗顯示 `error`，超過 3 秒顯示 `timeout`。目前頁面保留最近一小時內最多 60 組樣本，可按服務、狀態和時段篩選回應時間。離開頁面後清空。監控連結只顯示已註冊且授權的入口，擴充套件頁面仍獨立驗證權限。

系統資訊頁顯示應用程式版本、環境類別、建置時是否啟用偵錯斷言、系統版本及運行時間。複製診斷資訊僅包含這些欄位、框架與後台版本、架構、路由數和擴充套件數。未識別的環境歸為 `custom`，應用程式版本只接受數字開頭且最多 64 個字元的公開識別碼。擴充套件明細仍需獨立授權。

快取狀態頁透過 `GET /dashboard/cache` 檢測預設儲存區，顯示名稱、狀態、耗時和設定、路由快取狀態。儲存區未提供命中率時顯示「未收集」。在宿主 `admin` 設定中指定 `"cache_scopes": {"front-page": "blog:articles:front"}`，將公開別名關聯至一個精確的邏輯鍵。別名由 1 至 64 個英文字母、數字、連字號或底線組成。請勿填入儲存前綴或萬用字元。共用儲存區的應用程式應設定獨立的 `CACHE_PREFIX`，修改後重新產生設定快取並重新啟動常駐程序。

儲存區別名與設定中的驅動程式名稱不同時，頁面會同時顯示兩者。獨立用戶端可讀取 `data.configured_driver`，沒有對應驅動程式設定時為 `null`。使用 DynamoDB 時，依照[快取指南](../digging-deeper/cache.md)設定快取資料表和連線。探測只讀取快取鍵，不會將快取資料表登記為 SQL 資源。狀態為 `error` 或 `timeout` 時，檢查資料表名稱、讀取權限和網路。

預設沒有已登記範圍。檢視需要 `admin.system.view`。失效操作還需要 `admin.cache.invalidate`，確認後送出 `POST /dashboard/cache/front-page/invalidate`，請求主體為 `{}`。重複操作回傳 204，未登記回傳 404，附帶自訂鍵或其他參數回傳 422。只移除登記的快取項目，保留其他應用程式的快取、設定快取和路由快取。啟用操作稽核時記錄公開別名。

在 `"cache_locks": {"feed": "blog:feed:lock"}` 中單獨登記唯讀鎖。點選別名呼叫 `GET /dashboard/cache/feed/lock`，成功時只回傳是否持鎖。鎖與可失效的資料項目必須使用不同的鍵。

同時啟用後台和 `horizon`、`pulse` 或 `telescope` 時，`GET /dashboard` 的 `data.links` 提供工作台監控入口，每項含 `name` 和 `url`。後台檢查具名路由及對應擴充套件的授權回呼，檢查失敗時隱藏入口。開啟連結時目標頁面仍會執行自己的中介層。請設定同源監控路徑，並讓授權回呼能在後台請求中判斷目前使用者。

在資源的 `impl Resource` 中加入 `const DASHBOARD_COUNT: bool = true;`，工作台就會顯示該資源的記錄數。點選卡片進入清單。`GET /dashboard` 的 `data.counts` 以資源路徑為鍵。每個啟用統計且擁有 `view_any` 權限的資源執行一次計數查詢，沿用 `Operation::Index` 的資料範圍，不附加頁面篩選條件。

如果目前資源沒有可繪製的統計欄位且記錄數為零，工作台會依目前 Schema 的建立權限顯示新增入口，點選直接開啟獨立編輯頁。唯讀帳號仍可開啟清單。樹狀資源和個人待辦沿用各自的建立入口。

## 個人待辦 {#personal-todos}

完整和純 API 安裝都會自動登記個人待辦。執行 `./artisan migrate` 建立 `admin_todos`，用 `./artisan admin:user 1` 為實際管理員編號更新權限。工作台支援快速新增、查看詳情、完成與重新開啟；從頭像進入完整清單。`GET /menus` 的 `personal_tasks: true` 表示該入口支援待辦卡片。設定 `admin.personal_todos` 為 `false` 可關閉自動登記。透過巨集明確登記的同路徑資源或頁面優先。

若要沿用宿主待辦，準備 `todos` 表：自增主鍵 `id`、整數 `owner_id`、`title`（160 字元）、允許空值的長文字 `content` 和字串 `priority`、`status`。已有僅含標題的待辦表可追加允許空值的 `content` 欄。使用整數使用者編號，在應用模組頂層登記 `openrust_admin::register_resource!(openrust_admin::PersonalTodos);`，按需授予 `todo.view_any`、`todo.view`、`todo.create`、`todo.update`、`todo.delete`。已有同路徑資源時，請在原資源新增欄位，不要重複登記。

從頭像選單進入待辦，新增或編輯時可以寫最多 20,000 字元的 Markdown 內容並預覽。清單只顯示摘要欄位，查看詳情可讀正文。向 `POST /todos` 傳送 `{"title":"複核選題","content":"- [ ] 確認日期","priority":"urgent","status":"pending"}`。優先順序可選 `normal`、`urgent`，狀態可選 `pending`、`done`。`PATCH /todos/1` 省略 `content` 會保留原文，傳 `null` 可清空。歸屬由伺服器設定，查詢、統計和寫入僅限本人。

使用 `GET /todos?filter[priority]=urgent&filter[status]=pending` 查看自己的緊急待處理項目，`search` 依標題搜尋。在工作台勾選後，項目會移至「已完成」，切換到該清單取消勾選即可重新開啟。即使兩個帳號的角色相同，也不能讀取、修改或刪除彼此的待辦，直接存取他人的編號會回傳 404。

## 系統公告 {#announcements}

在訊息與協作中開啟系統公告。授予 `admin.announcements.manage` 可管理本人撰寫的公告，預設只能選擇自己任職的部門。追加 `admin.announcements.all` 才可選擇其他部門或全站。僅有全站範圍權限不能管理公告。

1. 透過 `GET /announcements/departments` 選擇部門。向 `POST /announcements` 儲存草稿，例如 `{"title":"編輯提醒","content":"請核對封面","department_id":1,"pinned":true,"starts_at":0,"expires_at":2051222400}`。內文以純文字顯示。時間使用 Unix 秒，開始時間填零表示發佈後立即顯示。截止時間必填。全站使用部門編號零。
2. 在 `GET /announcements` 查看自己的草稿與歷史。可按 `status`（`draft`、`published`、`withdrawn`）和生效時間 `from`（含）、`until`（不含）篩選。修改時向 `PATCH /announcements/1` 提交 `action=edit`、目前 `revision` 和完整的 `draft` 物件。
3. `GET /announcements/1/audience` 傳回有後台准入且未停用的去重人數及最多十個樣本。向同一公告的 PATCH 介面提交 `{"action":"publish","revision":1,"count":3}`，使用實際預覽值。空受眾禁止發佈。修訂或人數變化回傳 409，請重新整理並預覽。實際名單在發佈交易中確定，同人數的人員變動以發佈時為準。
4. 成員從工作台或 `GET /me/announcements` 閱讀。發佈後新增成員不會補收，部門公告還要求目前在該部門任職。置頂優先，截止後不可見。工作台每 30 秒內重新整理，也可手動重新整理。用 `{"action":"withdraw","revision":2}` 撤回，下次讀取即隱藏，作者保留歷史。撤回無法收回已讀內容。

## 訊息範本 {#message-templates}

給營運角色授予 `admin.messages.manage` 後，開啟訊息範本。每位作者按範本鍵、語言和渠道分別儲存。語言標記按小寫比較，`en` 和 `EN` 不能在同一渠道重複建立。標題和內文只替換宣告的純文字變數，參數中的大括號不會再次展開。

1. 向 `POST /message-templates` 提交 `{"code":"review","locale":"zh-Hant","channel":"database","draft":{"title":"審核提醒","body":"請檢查 {{issue}}","variables":["issue"]}}`。變數名以小寫字母開頭，後面可用小寫字母、數字和底線，最多 64 個字元，最多 32 個不同變數。不使用變數時傳空陣列。
2. 向 `POST /message-templates/1/preview` 提交 `{"revision":1,"values":{"issue":"第十五期"}}`。漏傳、多傳、空值、標題換行或使用未宣告變數均回傳 422。確認後向同一範本的 `/test` 提交同樣的資料，僅發給本人，每分鐘最多三次。站內信可從收件匣查看。郵件和簡訊試發需要對應渠道已啟用並具備該渠道設定的查看、修改權限。簡訊需綁定唯一號碼和純文字渠道，不能借用登入驗證碼範本。真實外部渠道可能收費。
3. 透過 `GET /message-templates` 按 `locale`、`channel`（`database`、`mail`、`sms`）、`enabled`（0 或 1）篩選。向 `PATCH /message-templates/1` 傳送 `{"action":"publish","revision":1}` 儲存並啟用新版本。編輯用 `action=edit`、完整的 `draft` 和目前修訂號，啟停用 `action=enable` 和布林值 `enabled`。修改草稿不改已發佈版本，舊修訂衝突回傳 409。用 `GET /message-templates/1/versions` 查看歷史。

## 訊息派送和傳送記錄 {#deliveries}

僅將 `admin.messages.dispatch` 授予可向全站後台帳號傳送訊息的人員。先按[訊息範本](#message-templates)發佈自己的範本，設定非同步佇列並執行 [Worker](../digging-deeper/queues.md)。試傳和正式傳送外部訊息均可能收費，渠道設定需額外授權。

1. 在「傳送訊息」中選擇已發佈的語言版本，填寫變數，依帳號、部門或角色選人。部門按直接任職比對。預覽僅計算可登入後台的不重複帳號，每批 1 至 100 人。時間留空會立即入列，也可按瀏覽器本地時間預約未來 30 天內傳送。
2. 核對人數、內容及渠道，可先試傳給自己。五分鐘內確認，同一確認單重複提交只回傳原批次。名單或發佈版本變更時重新預覽。確認後編輯範本不改已確認的內容。
3. 在「傳送記錄」依建立時間、範本鍵和狀態篩選自己的記錄。排程到期前可整批取消。執行時重新檢查傳送權限、收件人範圍和範本啟停。只有明確未送出的失敗項可逐筆重試。提交中或結果不明時應核對渠道回執，請勿重建相同批次。已受理不代表收件人已閱讀。

介面以 `/api/admin/v1` 為前綴。向 `POST /deliveries/preview` 提交下例，向 `POST /deliveries/test` 試傳或 `POST /deliveries` 確認時只提交回應中的 `{"ticket":"…"}`。請勿記錄確認單或丟棄解密所需的應用程式金鑰。

```json
{"template":1,"version":1,"values":{"issue":"15"},"audience":{"users":[2],"roles":[3]},"scheduled_at":0}
```

## 團隊待辦 {#team-tasks}

執行 `./artisan migrate` 建立 `admin_team_tasks`。透過組織管理讓派發人和負責人在同一部門任職，雙方都要能進入後台。授予主管角色 `admin.tasks.dispatch`。管理員可用 `./artisan admin:user 1` 更新管理權限，請把 1 換成實際編號。

在「團隊待辦」選擇「我派發的」，依姓名尋找同部門成員，填寫標題、內文、優先順序及本地截止時間。主管只能查看自己派發的紀錄，可依負責人、狀態和逾期篩選。成員在「分配給我」依派發人篩選並提交結果。改派後原負責人失去存取權。雙方不再同部門時保留紀錄，雙方都無法繼續存取。團隊派發不會授予個人待辦的存取權。

獨立用戶端請使用以下工作階段介面。寫入請求需要 CSRF 權杖。

- `GET /team-tasks/members?name=Lin` 搜尋人選。向 `POST /team-tasks` 提交 `{"title":"複核文章","content":"檢查引用","assignee_id":3,"priority":"urgent","due_at":2145916800}`。期限使用未來的 Unix 秒，優先順序為 `normal` 或 `urgent`。
- `GET /team-tasks?assignee_id=3` 查看本人派發項目，`GET /me/team-tasks?issuer_id=2` 查看分配給本人的項目。支援 `page` 和 `status`（`pending`、`done`、`revoked`、`overdue`）。
- 主管向 `PATCH /team-tasks/1` 提交 `{"action":"reassign","assignee_id":4,"revision":1}`。催辦和撤銷使用 `remind`、`revoke`，省略負責人。派發、改派和催辦提交後會嘗試傳送不含任務內容的站內提醒，提醒傳送失敗不撤銷已儲存的任務。
- 負責人向 `PATCH /me/team-tasks/1` 提交 `{"action":"complete","revision":2,"result":"引用已確認"}`。只有待處理項目能操作。版本過期或狀態衝突回傳 409，重新整理後再決定如何處理。

## 訊息中心 {#notifications}

啟用後台登入稽核後，成功登入時會與該帳號上一次成功登入比較。若兩次皆可辨識的網路位址或裝置平台發生變化，本人會在收件匣收到 `admin.login.changed`。可透過 `GET /notifications?type=admin.login.changed` 查看。首次登入、密碼錯誤或仍在等待雙因素驗證時不提醒。通知不含原始位址、瀏覽器識別資訊或憑證。切換行動網路也可能觸發提醒，登入環境僅用於提示，不參與授權。

兩種安裝模式都自動提供個人收件匣。`./artisan migrate` 沿用既有的[資料庫通知](../digging-deeper/notifications.md)遷移或 `notifications` 資料表，缺少時自動建表。回復後台遷移會保留這張共用資料表。

讓通知的 `via` 傳回 `database` 通道，在 `to_database` 的 `DatabaseMessage.data` 中提供字串 `title` 和 `body`。匯入 `use openrust::notifications::Notifiable;`，在請求或工作中呼叫 `openrust_admin::AdminRecipient(user_id).notify(&notice).await?`。`user_id` 為使用者的 `i64` 編號。

業務模組可用 `AdminRecipient(user_id).route()` 取得框架的 `DatabaseRoute`，與後台共用同一份站內信。請只從已驗證的工作階段取得收件人，查詢與標記已讀都要限制通知類型。可參考[部落格訂閱](blog.md#notifications)。

執行 `./artisan admin:openapi` 產生工作階段用戶端契約，包含收件匣和三項已讀狀態操作。啟用 Activitylog 後也包含 `GET /me/activity` 和 `GET /audit`。訊息篩選使用 UTC 日期，活動記錄篩選使用 Unix 秒，記錄時間回傳毫秒。個人記錄不接受帳號參數，全域稽核需要 `admin.audit.view`。個人權杖契約不包含以上操作。

`GET /notifications?page=1` 每頁列出本人的 20 筆後台訊息，附加 `&unread=1` 只看未讀。向 `/notifications/{uuid}/read` 傳送 `PUT` 標為已讀，傳送 `DELETE` 恢復未讀。兩者均傳回 204。

可組合查詢 `GET /notifications?type=admin.bulk&created_from=2026-12-01&created_through=2026-12-31`。日期按 UTC 計算，含首尾兩天。點標題查看全文和可選的 `sender` 文字。通知資料可帶已登記的 `resource` 鍵，例如 `blog-articles`。清單依目前帳號的權限傳回資源鍵，詳細資料只連到目前選單可達的模組，目標介面再次檢查權限。不會直接開啟訊息提供的網址。瀏覽器恢復連線後會更新未讀數和已開啟的收件匣。全部已讀涵蓋本人的全部訊息，包含篩選範圍以外的訊息。

在訊息中心點選「全部標為已讀」，或向 `PUT /notifications/read` 傳送空物件。操作涵蓋本人所有分頁中的後台未讀訊息，重複請求仍回傳 204。其他接收人與宿主應用程式的訊息不受影響。

## 附件管理 {#media}

### 使用個人頭像 {#avatar}

在頭像選單的「個人資料」中按「更換頭像」，選取自己上傳的圖片。需要 `admin.media.view`，上傳和裁剪另需 `admin.media.upload`。裁剪會產生 PNG 副本。確認預覽再儲存，頂欄與使用者管理將顯示新頭像。移除只解除引用，原圖和裁剪副本仍保留在媒體庫。宿主管理個人資料時，此入口唯讀。

`GET /me/profile` 與使用者目錄在已設定時傳回 `avatar_id`。向 `PUT /me/avatar` 提交 CSRF 權杖與 `{"original":null,"media_id":7}`，更換或移除時將 `original` 設為原編號，移除用 `media_id:null`。舊快照傳回 409。本人或有 `admin.users.manage` 的使用者透過 `GET /avatars/{user}/{record}` 讀取目前頭像的 PNG 縮圖。未登入、無權限或已替換的舊連結無法讀取。頭像引用不會公開發佈原檔，使用中的檔案不能刪除。依 `admin.api.avatar.update` 查詢操作記錄。

升級後執行 `./artisan migrate` 建立 `admin_media`，使用 `./artisan admin:user 1` 同步內建管理員權限，將 `1` 換成實際管理員編號。附件預設寫入 `local` 磁碟的 `storage/app/private/admin/media`。請保持此目錄私有，多副本部署需共用此目錄。

授予 `admin.media.view` 後，可用 `GET /media?page=1` 每頁列出 20 筆附件，用 `GET /media/{id}` 下載。`admin.media.upload` 允許向 `POST /media` 提交 `multipart/form-data` 的 `file` 欄位，預設支援不超過 5 MiB 的 JPEG、PNG、WebP 和 PDF，成功傳回 201 和 `data.id`。`admin.media.delete` 允許呼叫 `DELETE /media/{id}`，成功傳回 204。預設只能操作自己的附件，另授予 `admin.media.manage_all` 可跨帳號操作。

媒體庫支援依檔名、圖片或 PDF、上傳者編號及引用狀態組合篩選。例：`GET /media?page=1&search=logo&type=image&user_id=2&usage=used`。`type` 接受 `image` 或 `pdf`，`usage` 接受 `used` 或 `unused`，`user_id` 為正整數。先依檔案權限限制範圍，再計算分頁總數。引用狀態只計入後台登記的媒體引用，未引用不代表其他業務沒有使用。選取或拖放 1～20 個檔案即可上傳。後台逐一呼叫原上傳介面並顯示結果，重試只提交失敗項目。每個檔案分別驗證權限、格式、大小及目標目錄。

執行 `./artisan migrate` 後，新上傳附件儲存 `uploaded_at`（Unix 秒）。圖片的 `width` 和 `height` 是檔頭記錄的像素尺寸，不依 EXIF 方向旋轉。舊記錄缺少的中繼資料、PDF 及無法辨識的圖片尺寸回傳 `null`。媒體庫依瀏覽器本地日期篩選，包含選取的起迄日。API 可單獨或組合傳入 `uploaded_from`（含）與 `uploaded_before`（不含），單位為 Unix 秒。例如 `GET /media?uploaded_from=1767225600&uploaded_before=1767312000` 查詢 UTC 2026 年 1 月 1 日的上傳記錄。有日期條件時排除未知時間，區間為空或倒置回傳 422。

媒體庫和圖片選擇器透過 `GET /media/{id}/thumbnail` 按需產生最長邊 192 像素的 PNG，保持比例且不放大。需要 `admin.media.view` 和原檔案存取權。按縮圖檢視原圖。

在媒體庫選擇「轉換下載」，或請求 `GET /media/{id}/convert/{format}`。清單的 `conversions` 會列出每個附件可選的副檔名。JPEG、PNG 和 WebP 圖片支援 `jpg`、`png` 和 `webp`，編入 AVIF 時還可選 `avif`。轉換沿用原檔存取權，每分鐘最多請求 10 次。下載副本不會覆寫原檔、建立附件或放寬上傳格式。未啟用的格式和不可見的檔案回傳 404，非圖片或無法處理的內容回傳 422。

按「裁剪」，拖曳選區或輸入像素座標，再按「另存為 PNG」。獨立用戶端向 `POST /media/{id}/crop` 傳送 `{"x":10,"y":20,"width":160,"height":90}`。原點是依 EXIF 方向擺正後的原圖左上角。另需 `admin.media.upload`，且須允許 PNG 並符合上傳大小限制。成功回傳 201 和 `data.id`，副本歸目前使用者，位於未歸檔目錄，不繼承原圖引用。兩種操作均使用框架 `image` 驅動，輸入上限為 5 MiB、單邊 8192 像素、總計 1600 萬像素，宿主可進一步收緊。無法解碼、超限、非圖片或選區越界回傳 422。

執行 `./artisan migrate` 後，可勾選檔案批次刪除。`DELETE /media` 接受 `{"ids":[1,2]}`，要求 1～100 個不重複的正整數。批次刪除與清理均需要 `admin.media.view` 和 `admin.media.delete`。範圍外或缺少的檔案回傳 404，仍有後台引用時回傳 409，整批保留。

單筆與批次刪除先在交易內移除附件並登記磁碟清理，再刪除實際檔案。204 表示清理完成；202 的 `data.pending` 列出尚未清理的編號，此時附件已不可下載。修復儲存問題後在媒體庫按「重試清理」，或用 `GET /media/cleanup` 取得目前可處理的前 100 個編號，向 `POST /media/cleanup` 提交 `{"ids":[2]}`。重試不接受儲存路徑。

執行 `./artisan migrate` 後，舊附件歸入「未歸檔」。媒體庫目錄是依擁有者區分的單層分類。移動不會修改儲存路徑、擁有者、下載位址或已發佈的圖片。選取目錄後上傳可直接歸檔至自己的目錄；勾選一項或多項後用「移動至」重新歸檔。

`GET /media/folders` 列出可見目錄。`POST /media/folders` 和 `PUT /media/folders/{id}` 提交 `{"name":"Editorial"}` 新增及重新命名。同一擁有者不可重名。`DELETE /media/folders/{id}` 只允許刪除空目錄，否則回傳 409。`GET /media?folder_id=3` 篩選目錄，`POST /media?folder_id=3` 上傳到本人的目錄。省略編號時清單顯示全部可見附件，上傳預設未歸檔。

向 `POST /media/folders/3/move` 提交 `{"ids":[1,2]}`，每次 1～100 個不重複編號，目標 `0` 表示未歸檔。目錄操作需要 `admin.media.view`；新增、重新命名與移動另需 `admin.media.upload`，刪除另需 `admin.media.delete`。`admin.media.manage_all` 可整理他人檔案，但即使管理員也只能移至同一擁有者的目錄。編號不存在、越權或跨擁有者歸檔回傳 404，整批不生效。

在檔案列按「臨時連結」，選取有效期後產生並複製。獨立用戶端向 `POST /media/{id}/link` 提交 `{"minutes":15}`（整數 1～60）。回應 `data.url` 為本站相對簽章位址，`data.expires_at` 為 Unix 秒。請依原樣存取該位址。連結不提供匿名存取：產生與下載均要求登入、`admin.media.view` 及目前檔案可見性。簽章無效或過期回傳 403，檔案刪除或超出存取範圍回傳 404。移動目錄不改變連結。

### 切換附件儲存磁碟 {#media-disks}

媒體庫的「磁碟」欄顯示附件所屬磁碟。`GET /media?disk=s3&type=image` 可依磁碟組合篩選；`disk` 只允許 `local` 或 `s3`。仍依目前帳號的媒體權限傳回結果，不公開實際儲存路徑。

「上傳與儲存」可為新上傳和裁剪副本選擇 `local` 或 `s3`。使用 S3 相容私有儲存桶前，在每個節點設定宿主的 `filesystems.disks.s3`，包括 `AWS_BUCKET`、`AWS_DEFAULT_REGION` 和憑證。依服務商要求設定 `AWS_ENDPOINT`、`AWS_USE_PATH_STYLE_ENDPOINT`。憑證由宿主管理，後台不接收或傳回金鑰。請在物件儲存端禁止匿名存取；讀寫測試不檢查儲存桶政策。

`GET /settings/ui_uploads` 需要 `admin.settings.ui_uploads.view`。測試、儲存和還原還需 `admin.settings.ui_uploads.update`。以完整 `original` 與 `values`（例如 `{"disk":"s3","directory":"news","max_kib":1024,"pdf":false}`）呼叫 `POST /settings/ui_uploads/test`。測試寫入、讀取並刪除暫存檔，成功回傳 204，不儲存草稿。以相同請求內容 `PATCH /settings/ui_uploads` 儲存；儲存及還原時都會重新測試，失敗回傳 503 並保留舊設定。

升級時舊附件和待清理工作歸入 `local`。切換後，下載、頭像、縮圖、品牌圖片和清理仍使用各檔案的原始磁碟。請保留原磁碟的目錄、儲存桶及存取權限。清理失敗傳回 202，恢復存取後依原編號重試。回復磁碟遷移前先切回本機磁碟，移轉或刪除遠端附件並完成待處理的清理工作。

目錄名稱限 1～48 位英文字母、數字、短橫線或底線。檔案寫入 `admin/{directory}/{user}`，不移動歷史檔案。上限為 1～5120 KiB，`jpeg`、`png`、`webp`、`pdf` 至少啟用一種。具有上傳權限的用戶端用 `GET /media/policy` 取得 `extensions` 與 `max_kib`。

## 應用程式設定 {#settings}

應用程式的 `admin` 和 `admin-api` 預設啟用 `settings`。`GET /settings/ui_brand` 需要 `admin.settings.ui_brand.view`；PATCH 另需 `admin.settings.ui_brand.update`。修改後台名稱 `title` 和品牌色 `primary`（`#RRGGBB`）後重新整理生效，個人選色優先。

在「後台外觀」選擇桌面預設版面配置 `layout`：`side`（預設側邊選單）、`top`（頂部選單）或 `mixed`（混合配置）。`watermark` 預設關閉，設為 `true` 後，登入工作區會重複顯示目前帳號編號，登入頁不顯示編號。浮水印只是視覺提示，不限制截圖或匯出。儲存後重新整理頁面生效，窄螢幕仍使用抽屜導覽。頭像選單的個人配置依瀏覽器、後台路徑和帳號儲存；選擇「跟隨全站」可清除覆寫，之後繼續跟隨管理員的調整。

預覽會顯示品牌色在淺色與深色面板上的文字對比度。低於 4.5:1 時，頁籤文字使用調整後的顏色，已儲存的品牌色不變。

要增加業務設定，依照[資料庫設定](settings.md)宣告並註冊 `SiteSettings`，再於同一模組加入以下程式碼。

```rust
use openrust_admin::{Field, FieldType, SettingsPage};

impl SettingsPage for SiteSettings {
    const LABEL: &'static str = "網站設定";
    const FIELDS: &'static [Field] = &[
        Field::new("title", "網站名稱").writable("required|string|max:30"),
        Field::new("registration_enabled", "開放註冊")
            .kind(FieldType::Boolean)
            .writable("required|boolean"),
    ];
}

openrust_admin::register_settings!(SiteSettings);
```

重新編譯並遷移後，授予角色 `admin.settings.site.view` 查看設定，另授予 `admin.settings.site.update` 允許儲存。只登記允許管理的文字、整數和布林欄位。登記加密欄位會導致啟動失敗。

`GET /settings` 列出可見設定群組。讀取 `GET /settings/site` 後，將完整的 `data.values` 作為 `original`，把變更放入 `values`，向 `PATCH /settings/site` 提交。成功傳回 204。設定已變更或鎖定時傳回 409，重新載入並核對後再儲存。驗證失敗傳回 422。

## 操作日誌 {#audit}

啟用 Activitylog 後，頭像選單裡的「最近操作」透過 `GET /me/activity` 讀取本人紀錄。`GET /me` 的 `personal_activity` 標明此入口是否可用。一般後台成員不需要全站稽核權限。伺服器固定登入者，傳入 `actor` 回傳 422。可用 `?module=blog-articles&status=200` 按模組和結果篩選，時間與分頁參數同操作日誌。詳細資料只在目前選單可見時連回模組，開啟時重新檢查權限。裝置平台由用戶端自報，僅供參考，不儲存完整瀏覽器識別字串。舊紀錄缺少平台或模組時不推斷，按模組篩選時僅回傳已標記的紀錄。

在「登入日誌」依帳號、時間、HTTP 狀態及登入管道篩選。可查詢直接登入與從後台發起的宿主登入。例如 `GET /audit?event=admin.api.login&channel=password`。成功登入後開啟詳細資料，選擇「同一工作階段」，查看這次登入關聯的操作與登出。全域稽核介面接受 `session_ref`，這是每次登入獨立產生的隨機關聯編號，無法用於登入。個人動態不公開也不接受此編號。未識別帳號的失敗嘗試不關聯工作階段。

`GET /audit?event=admin.api.login&actor=1` 按事件名稱和操作人編號篩選。兩個參數皆可省略，翻頁時保留篩選條件。登入失敗未識別操作人時，按編號查詢不會傳回該紀錄。

登入記錄和操作記錄支援依本地日期、HTTP 狀態碼和操作人組合篩選。例如 `GET /audit?event=admin.api.login&status=429&created_from=1767225600&created_before=1767312000` 查詢 UTC 2026 年 1 月 1 日的登入限流記錄。時間參數為 Unix 秒，含起點、不含終點，均可單獨傳入。`status` 為 100～599 的整數。翻頁時保留篩選參數並傳 `before` 記錄編號。

同時具有 `admin.users.manage` 和 `admin.audit.view` 時，使用者管理顯示最近一次後台直接登入的時間和 IP。編輯使用者後展開登入記錄可分頁查看該帳號的登入歷史。`GET /roles/members` 的 `data.items[].last_login` 包含 `created_at`（Unix 毫秒）和 `ip`。無記錄時為 `null`，無稽核權限時省略此欄位。資料來自 Activitylog 保留的登入事件，不代表目前上線狀態。

登入稽核的 `ip` 來自框架 `Request::get_client_ip()`，遵循宿主可信代理設定；舊記錄或缺少連線位址時為 `null`。失敗事件仍保留狀態和來源位址，不依提交的識別碼關聯使用者。宿主登入和 Fortify 登入不經過此入口。

應用程式的 `admin` 和 `admin-api` 預設啟用 [Activitylog](activitylog.md)，重新編譯後執行 `./artisan migrate`。為需要查看日誌的角色授予 `admin.audit.view`。已有管理員可再次執行 `./artisan admin:user 1` 同步新增權限，將 `1` 換成實際使用者編號。

後台將經過稽核中介層的寫入請求記錄到 `admin` 日誌群組，包括後台直接登入、登出和業務動作。日誌儲存路由名稱、回應狀態、已驗證的使用者編號和可用的目標編號，略過請求本文。宿主登入流程由應用程式記錄。稽核寫入失敗時框架回報例外，保留原請求結果。

在「操作日誌」頁面查看，或呼叫 `GET /audit`。`data.items` 依編號遞減順序傳回最多 20 筆記錄，`created_at` 使用 Unix 毫秒時間戳記。若 `data.next` 為 `42`，下一次請求 `GET /audit?before=42`。`null` 表示已到末頁。

## 佇列與排程 {#operations}

使用 SQS 時，佇列頁面讀取所選佇列的近似訊息數。具備權限的操作員可依原佇列重試失敗工作，並暫停及恢復 OpenRust Worker。連線設定請見[佇列驅動](../digging-deeper/queues.md)。啟用 Horizon 後，通過宿主 Horizon 授權的成員才會看到面板入口。依實際部署的應用程式記憶體設定主程序及 Worker 上限。Redis 快取可以與佇列共用服務，各應用程式應使用獨立前綴，後台依登記的精確鍵執行失效。

系統監控使用 `GET /dashboard/queue` 和 `GET /dashboard/schedule`，分別需要 `admin.queue.view` 和 `admin.schedule.view`。附加 `/pause` 或 `/resume` 傳送 POST，另需同組 `.control` 權限及 CSRF 權杖。同步連線無獨立 Worker。排程暫停影響除 `even_when_paused()` 外的所有任務。

使用 `?connection=database&queue=mail&minutes=60` 選擇 Worker 輪詢發現的佇列，或在 `admin.queues` 預先登記 `[["database","mail"]]`。暫停與恢復傳同一對參數。趨勢顯示近 15 或 60 分鐘的處理及失敗事件，空值表示未收集到事件。`POST /dashboard/queue/restart` 需要 `admin.workers.restart` 和檢視權，通知所有連線的 Worker 完成目前作業後退出，需由程序管理器重新啟動。

執行 `./artisan admin:openapi` 匯出失敗任務與批次管理介面。用戶端使用管理工作階段，寫入時帶上 `X-CSRF-TOKEN`。這些全域操作只出現在工作階段契約中。檢視權限為 `admin.failures.view`、`admin.batches.view`。執行操作還需要同組對應權限。

| 操作 | 請求 | 使用方式 |
| --- | --- | --- |
| 失敗任務 | `GET /dashboard/failures?page=1` | 每頁最多 50 筆。以 `data.more` 判斷是否繼續讀取 |
| 重試或刪除失敗項 | `POST /dashboard/failures/retry` 或 `POST /dashboard/failures/delete` | 提交 `{"ids":["job-id"]}`，使用 1 至 50 個不重複的字串編號，逐項核對 `data.items` |
| 批次 | `GET /dashboard/batches` | 每頁最多 50 筆，下一頁用 `before` 傳上一頁末筆編號 |
| 取消批次 | `POST /dashboard/batches/{batch}/cancel` | 成功回傳 204。已完成或已取消回傳 409 |
| 重試批次失敗項 | `POST /dashboard/batches/{batch}/retry` | 沒有可重試任務回傳 409。結果 `queued` 僅表示已入列 |

從佇列監控進入失敗任務或批次時，頁面會帶上選取的連線和佇列。查詢在分頁前執行。「篩選本頁」只在已載入的結果中查找。批次查詢必須同時填寫 `connection` 和 `queue`，或同時留空。未明確指定投遞目標的批次依目前預設連線和對應連線的預設佇列歸類。

失敗任務支援依 `connection`、`queue`、`job` 精確比對，可分別使用。介面起訖日期依瀏覽器本機日曆計算，包含選取的結束日。API 使用 Unix 秒，包含 `failed_from`，不包含 `failed_before`。例如 `GET /dashboard/failures?connection=database&queue=default&job=blog.review`。

批次的 `progress` 依已處理數量計算。追蹤成員狀態時，`succeeded` 僅統計成功任務，跳過的任務不計入成功。未追蹤時該欄位為 `null`。匯入提交人可以用任務中心的 `batch` 對照批次清單的 `id`。檢視批次的權限不授予讀取他人匯入紀錄的權限。

`failed` 記錄歷史失敗次數，`retryable` 表示目前還可重試的任務數。重試成功後前者仍可能大於零。後台批次審核在 Worker 開始處理前已取消時會跳過執行，原提交者收到取消回執。取消不會復原已執行的作業。

需要手動觸發的任務可寫成 `schedule.command("inspire").hourly().allow_manual_run();`。先執行遷移。`POST /dashboard/schedule/{task}/run` 僅接受空物件，需要檢視權和 `admin.schedule.run`，仍檢查環境、維護、暫停、篩選器及互斥鎖。`GET /dashboard/schedule/{task}/history` 檢視近 30 天的結果、耗時和去識別化失敗原因。`GET /dashboard/system` 使用 `admin.system.view`，取樣 CPU、記憶體、儲存目錄所在磁碟及資料庫、快取、佇列的探測結果。

工作清單可按名稱和最近一次結果篩選。沒有近期紀錄的工作會顯示為暫無紀錄。

排程清單中的 `last` 只顯示近 30 天的最後一次執行。歷史頁依紀錄編號遞減排序，每頁最多 50 筆。將上一頁最後一筆的正整數編號作為 `before` 繼續讀取。互斥或策略阻止執行時回傳 409。手動觸發不會更新排程器心跳。

佇列的 `paused` 表示實際暫停狀態，`global_paused` 和 `queue_paused` 分別表示全域與本佇列標記。恢復本佇列不會解除全域暫停。`sizes.oldest_pending_seconds` 是最早待領取任務自建立以來的秒數，沒有任務或驅動不支援時為空。

開啟自動重新整理後，可見頁面每 15 秒更新。`heartbeat` 記錄常駐 Worker 最近一次進入輪詢的時間（60 秒內為近期）或 `schedule:run` 最近完成時間（150 秒內為近期）、結束碼和耗時。結束碼屬於排程命令，不能代表每項任務的結果。記錄在預設快取保留 24 小時；Web、Worker 和排程程序需要共用快取和命名空間。`--once` 不產生常駐輪詢記錄。長任務或長輪詢可能讓記錄過期，近期活動也不能證明程序此刻在線。

`./artisan schedule:list --status-json` 顯示暫停狀態和排程時間，省略命令參數。各處理程序須共用快取及命名空間。暫停狀態不代表程序在線，仍需部署 `queue:work` 和 `schedule:work` 或定時執行 `schedule:run`。

## 業務模組 {#business-modules}

按需安裝業務模組。使用指南見[CMS 模型、草稿與欄目](cms.md)、[部落格](blog.md)、[論壇](forum.md)。

### 動作表單與權限 {#action-forms}

每次開啟動作表單，都按新增記錄與子項的規則填入初始值。`.initial_option("local")` 選取可用選項，`.checkbox()` 初始為 `false`。取消後不會保留剛才的輸入。`.only_when_required()` 隱藏已填寫的欄位時，送出的值變為 `null`。直接呼叫 API 要自行傳入必填參數，包括必填核取方塊的 `false`。

開發模組時，將改寫完整表單的動作名稱列入 `Resource::EDIT_ACTIONS`。除了動作授權，框架還會核對更新權限、更新範圍和可寫表單欄位的讀寫授權。模組負責動作內的業務驗證和修訂寫入。動作及其參數使用模組翻譯前綴下的 `actions.restore.label` 和 `actions.restore.fields.source_revision`。

## 個人中心 {#profile}

點選右上角頭像，分別選擇「個人資料」或「修改密碼」。登入後讀取 `GET /session` 的 `data.password_update`。值為 `me/password` 時，向管理 API 的 `PUT /me/password` 提交 `current_password`、`password` 和 `password_confirmation`。新密碼須與目前密碼不同，預設至少 6 個字元且不超過 72 位元組。成功傳回 204，目前工作階段失效，請重新登入。若傳回以 `/` 開頭的同源路徑，請使用應用程式的 `user-password.update` 路由並遵循其驗證流程。值為空時隱藏修改密碼入口。

裝置管理沿用[內建登入設定](#login-methods)。逐台登出使用[依條件刪除資料庫工作階段](../the-basics/session.md#conditional-session-removal)，批次登出使用[使其他裝置的工作階段失效](../security/authentication.md#invalidating-sessions-on-other-devices)。

使用原生資料庫工作階段時，可從頭像選單的「登入裝置」逐台登出。在目標卡片點「登出此裝置」，輸入目前帳號密碼確認。目前裝置及其他未選取的裝置保持登入。與其他 Guard 共用的工作階段不提供單獨登出按鈕。

獨立用戶端從 `GET /me/devices` 讀取目標項目的 `device`，向 `DELETE /me/devices` 提交 `{"device":"傳回的裝置識別碼","current_password":"…"}` 和 CSRF 權杖。識別碼只對取得清單的目前工作階段有效，不是工作階段 ID。成功回傳 204，密碼或格式錯誤回傳 422，目標已失效、識別碼不符或不支援逐台登出時回傳 404。遇到 404 請重新整理清單。此操作結束選取的資料庫工作階段，不撤銷獨立 API 權杖或宿主簽發的記住登入憑證。

使用內建改密入口時，點右上角頭像 → 登入裝置。`GET /me/devices` 僅傳回本人資訊，`items` 首項是目前請求的 IP 和瀏覽器識別字串（`agent`）。原生資料庫工作階段下 `listed=true`，其餘記錄依最近活動時間 `last_activity`（Unix 秒）遞減排列，逐筆驗證 Guard 身分及憑證指紋。其他驅動程式 `listed=false`，只能查看目前裝置，仍可登出其他裝置。瀏覽器識別字串由用戶端提供，不能作為身分憑證。

使用內建改密入口時，可在同一頁選擇「登出其他裝置」。向 `DELETE /me/other-sessions` 提交 JSON `{"current_password":"…"}`，密碼錯誤傳回 422，成功傳回 204 並保留目前工作階段。後台透過 `auth.session` 拒絕舊憑證指紋。使用預設骨架的 `with_auth` 工作階段設定，或在登入前啟用 `auth.session_fingerprint_on_login`，以涵蓋登入後尚未造訪後台的裝置。此操作不撤銷 API 權杖，也不保證實際刪除工作階段檔案。

從頁首開啟個人中心，查看本人的編號、姓名、電子郵件、角色和目前權限。預設 `users` 工作階段可透過 `GET /me/profile` 讀取資料，透過 `GET /me` 查詢有效權限。`editable` 為 `true` 時，可向 `PATCH /me/profile` 提交 `{"name":"林編輯"}`，成功傳回 204。姓名最多 100 個字元。啟用 Fortify 或註冊 `user-profile-information.update` 路由後，後台僅供檢視，請透過應用程式修改。

個人資料只顯示自己已設定的登入識別欄位。將 `username`、`phone` 加入 `admin.login_fields` 前請準備對應的使用者資料表欄位。`PATCH /me/profile` 只允許更新姓名。若資料由宿主管理且提供 `user.profile` 頁面，可由回應中的 `profile_url` 前往修改。

使用者模型提供目前信箱的驗證狀態時，`email_verified` 表示此信箱是否已驗證。啟用使用者套件的信箱驗證後，在宿主頁面更換信箱，回到個人資料即可由 `verification_url` 進入驗證頁面。請點選寄到新信箱的連結，舊信箱的連結無法完成驗證。驗證後重新開啟個人資料，確認新信箱已驗證。沒有對應頁面時省略連結。

## 唯讀檢視資料表結構 {#schema-browser}

僅在 `APP_ENV=local` 下向具有 `admin.schema.view` 權限的成員開放。在應用的 `config/admin.rs` 原有設定加入 `schema_tables`，預設沒有可瀏覽的資料表。只登記允許開發者查看欄位名稱、預設值、註解、索引及外鍵的資料表。避免登記含有敏感預設值或註解的資料表。

```json
{
    "schema_tables": {
        "blog": { "table": "blog_articles" },
        "tags": { "connection": "pgsql", "table": "blog_tags" }
    }
}
```

開啟「資料表結構」，依連線與資料表名稱選取目標，在欄位框內篩選欄名。介面 `GET dashboard/schema` 列出登記項目，`GET dashboard/schema/blog` 傳回結構。兩者都使用管理 API 前綴，不接受 SQL、連線或資料表名稱查詢參數，不傳回業務資料列。外鍵目標未在同一連線登記時隱藏參照表。變更登記後重新產生既有的設定快取並重啟常駐程序。

在預設連線的登記項目中填寫實際存在的模型名 `model` 及選填的模組名 `module`，具有 `admin.generator.view` 權限的開發者即可帶入[產生器](#generate)。跳轉只預填表單，預覽仍依實際模型驗證，需要手動執行命令才會寫入原始碼。

## 產生管理資源 {#generate}

指定 `--module` 時，產生器把模組名和模型名轉為蛇形命名，再用句點連接成權限前綴。例如 `Blog` 和 `Forum` 中的 `Report` 分別得到 `blog.report` 和 `forum.report`。應用程式自己的模型仍只用模型名。資源路徑預設採用資料表名稱，兩個模組也需要不同的路徑。若對應相同的資料表，請手寫資源並分別限制可見資料。

資源與頁面共用路徑空間。請勿佔用後台內建路徑，例如 `branding`、`avatars`、`maintenance` 和 `pages`。兩個資源不能共用 `ABILITY`。註冊衝突時，請先修正宣告和對應授權，再重新編譯並重新啟動服務。

假設 `app/models/article.rs` 已宣告 `Article`，應用程式已編譯並完成遷移。先用 `./artisan model:show Article --json` 核對模型，再執行 `./artisan make:admin-resource Article --generate`。命令在 `app/admin/resources/article_resource.rs` 建立 `ArticleResource`，登記模組和資源。已有檔案會保留。省略 `--generate` 時只產生編號欄位。

在第三方模組中，先編譯 Product 模型並執行 Shop 遷移，再執行 `./artisan make:admin-resource Product --module=Shop --generate`。編輯 `modules/shop/src/admin/resources/product_resource.rs`，讓 `scope` 依擁有者篩選並宣告 `OWNER_COLUMN`。透過 `before_validate` 去掉商品名頭尾空白，用 `before_save` 拒絕負庫存。在模組中註冊帶有 `DASHBOARD_ORDER` 的 `Page`，庫存提醒計數沿用清單的擁有者範圍，提醒頁面單獨授權。重新編譯並重新啟動應用程式。重複產生時會拒絕覆寫自訂檔案。

產生器支援預設連線、使用自動遞增 `id` 的頂層模型。有全域作用域或軟刪除的模型需要手寫資源。產生器比對模型和資料表結構，略過隱藏欄位、常見憑證和無法辨識的型別。可寫欄位來自 `fillable`，以 `_id` 結尾的欄位、資料庫外鍵（含複合外鍵的每一欄）和狀態預設唯讀。未宣告約束的關聯請手動核對，依授權範圍設定關聯選擇。檢查 `FIELDS` 和驗證規則，依業務調整 `scope()` 和 `creating()`。產生的 `scope()` 預設回傳 403。實作業務範圍後再授權。若確實允許有對應操作權限的帳號存取整張資料表，可在產生時明確加上 `--global`。空表單會關閉新增和更新，刪除權限單獨控制。

產生前可執行 `./artisan model:show Article --json`。如果 `connection` 或 `deleted_at` 有值，或 `global_scopes` 不為空，請手寫 `Resource::scope`，確認查詢連線、資料列範圍和已刪除記錄的處理方式。預覽和 `--global` 同樣拒絕自動產生，現有檔案保持不變。

重新編譯後，執行 `./artisan admin:openapi` 檢查 `/articles`，再為角色分配所需的 `article.*` 權限。產生的檔案透過 `openrust_admin::register_resource!` 登記一次。停用後台後，應用程式會略過該模組。

先用 `./artisan make:admin-resource Article --generate --exclude=author_id,status --dry-run` 核對即將登記的檔案和候選原始碼。`--exclude` 可以重複，不能排除主鍵或傳入不存在的欄位。適合顯示的簡短欄位註解會作為標籤，可空欄位允許傳 `null`。

在本機開發環境啟用 Admin，設定 `APP_ENV=local` 並授予 `admin.generator.view`。進入「開發工具 → CRUD 產生器」，輸入頂層模型名稱，可選填業務模組名稱，然後預覽。需要已編譯的模型、遷移完成的資料表和本機原始碼。核對可產生的欄位、預設連線與資料表名稱、具名關聯、權限前綴、待登記檔案和首處差異行。調整排除欄位或搜尋欄後重新預覽。清空搜尋欄會關閉搜尋。

瀏覽器可以下載候選 `.rs` 檔案或複製 CLI 命令。預覽不會寫入原始碼目錄，也不會回傳已有自訂程式碼。僅下載檔案不會登記模組。建議先在複製的命令加上 `--dry-run` 核對，再於本機執行。授予業務權限前請補齊授權範圍與關聯邏輯。網頁不提供 `--global`，離開 `local` 環境後預覽介面無法使用。純 API 模式在後台 API 前綴下，攜帶登入工作階段與 CSRF 權杖向 `dashboard/generator` 傳送 POST 請求，本文如 `{"model":"Article","exclude":["status"],"search":["title"]}`。命令列用 `./artisan make:admin-resource Article --generate --dry-run --json` 取得結構化預覽。

使用 `--generate` 時，產生器預設搜尋保留下來的 `title` 和 `name` 文字欄位。用 `--search=title,content` 替換預設欄位，或用 `--no-search` 關閉搜尋。`--search` 可重複傳入。重複欄位、隱藏欄位、排除欄位、未產生的欄位和非文字欄位會在寫入檔案前報錯。自訂 `grid()` 時同步核對 `SEARCH`，所有搜尋欄位都要包含在表格中。

`--generate` 和 `--global` 都會檢查實際表結構。主鍵必須是單欄自增整數 `id`。複合主鍵不能僅憑其中的 `id` 定位一筆記錄，開放單筆操作前請單獨設計唯一記錄識別碼。兩個選項都不傳時產生預設拒絕存取的骨架，需要自行實作 `scope`。

移除 `--dry-run` 才會寫入。若目標已存在，預覽會指出內容相同或首次差異所在行，不輸出原檔。實際產生時拒絕覆蓋，請將需要的欄位手動合併到自訂資源。

### 產生頁面、工作台區塊與動作 {#generate-components}

應用程式和業務模組都可以使用以下指令。使用單一 PascalCase 名稱，可加上或省略結尾的 Page、Widget、Action。

```sh
./artisan make:admin-page Warehouse
./artisan make:admin-widget Restock --module=Shop
./artisan make:admin-action Approve --module=Shop --dry-run
```

第一條在應用程式的 `app/admin/pages/` 產生頁面。模組的頁面、區塊與動作分別放在 `modules/shop/src/admin/{pages,widgets,actions}/`。頁面和區塊共用 `Page::blocks`。依目前請求限定資料範圍，編譯後分別授予 `admin.pages.warehouse-page.view` 和 `admin.pages.restock-widget.view`。區塊預設順序為 100，可調整 `DASHBOARD_ORDER`。

預覽無衝突後移除 `--dry-run`。動作範本預設拒絕執行。實作業務邏輯後，在 Shop 的目標資源中明確加入以下動作，保留其他現有動作。重新編譯並視需要授予該資源的 `approve` 權限。應用程式內的路徑從 `crate::app::admin` 開始。

```rust
const ACTIONS: &'static [openrust_admin::Action] = &[
    crate::admin::actions::approve_action::ACTION,
];
```

### 資源寫入掛鉤 {#write-hooks}

在 `impl Resource` 中只實作需要的步驟。一般新增、局部更新和 Excel 匯入先檢查表單欄位及權限，再依表單順序將這次提交的欄位逐一交給 `before_validate`。只能修改目前的值，修改後仍須通過規則和字典驗證。例如部落格會去掉標題兩端空白。

```rust
fn before_validate(_: &Value, _: Operation, field: &'static Field, value: &mut Value) -> Result<(), HttpError> {
    if field.name == "title" && let Some(title) = value.as_str() {
        *value = Value::String(title.trim().to_owned());
    }
    Ok(())
}
```

寫入使用資源連線的交易。新增時 `creating` 可補上伺服器初始值，框架最後設定擁有者。非同步 `before_save(actor, id, input)` 收到唯讀的已驗證輸入，新增時編號為 `None`。修改與刪除會在範圍內重新查詢並鎖定記錄。非同步 `before_delete(actor, id)` 可以拒絕刪除。

若多筆記錄需要協調加鎖順序，可實作非同步 `Resource::before_update_lock(actor, input)`。單筆更新時，它在交易內接收已驗證的輸入，先於目標列鎖和版本檢查。此時尚未確認目標記錄的權限，請只鎖定目前帳號範圍內的共用資源。回傳錯誤會回滾，新增、刪除和未提供更新內容的動作會略過此鉤子。參見 [CMS 關聯](cms.md#relations)。

同步編輯動作可在非同步 `Resource::action_patch(actor, id, action, parameters)` 中從目前帳號可讀的不可變快照建立更新欄位。交易前回傳 `Ok(Some(json))` 會沿用欄位驗證和更新鎖。通過範圍、版本檢查和 `before_action` 後，在動作處理器之前儲存關聯和子列。處理器出錯會一起回滾。預設 `Ok(None)` 沿用動作自己的處理邏輯。樹狀資源不支援回傳更新欄位。參見 [CMS 草稿還原](cms.md#restore)。

同步批次編輯同時宣告 `EDIT_ACTIONS` 和 `BULK_ACTIONS`。框架依主鍵順序逐筆取得更新欄位，在同一筆交易中儲存。回呼只建立資料，避免在交易前傳送通知。 [批次移動分類](blog.md#move-category)

覆寫 `Resource::insert_error(error: openrust::database::DatabaseError) -> openrust::http::HttpError` 可轉換主表插入失敗時的資料庫錯誤。預設保留原錯誤。CMS 模型在並行建立觸發唯一限制時回傳 409。該掛鉤不攔截驗證、更新或子表寫入，交易仍會回滾，包括同次匯入的前面各列。請勿向用戶端回傳資料庫錯誤原文。

非同步 `after_write(&Change, &mut openrust::database::Transaction)` 在交易內執行，可用同一連線寫入修訂或可靠任務記錄。回傳錯誤時整次寫入回滾，包括同次匯入的其他記錄。最外層交易成功提交後，非同步 `after_commit(Change)` 依寫入順序執行。透過 `openrust_admin::Change` 讀取 `actor`、`id` 和 `operation`。這個掛鉤適合本機重新整理，程序中斷後不會自動補跑。樹狀資源使用相同的寫入掛鉤。自訂動作由框架另外開啟交易。

模組可在 Provider 的 `boot` 中使用 `openrust::support::facades::Event::listen` 訂閱 `openrust_admin::ResourceChanged::NAME`，傳入監聽器和 `openrust::events::Delivery::Sync`。在監聽器中以 `event.downcast_ref::<openrust_admin::ResourceChanged>()` 取出事件。先用 `resource` 比對資源路徑（例如 `blog-articles`），再讀取 `change.actor`、`change.id` 和 `change.operation`。重新查詢業務資料時仍須檢查權限。

每筆變更的 `after_commit` 完成後才派發事件。交易回滾時不派發。監聽器回傳錯誤時框架會回報例外，已提交的請求仍然成功。程序中斷後不會補發，耗時操作會延長請求。必須可靠執行的任務請在交易內記錄，並讓消費者支援冪等重試。

單筆和批次操作也會呼叫寫入鉤子。所有目標通過範圍、狀態與版本檢查後，Admin 依編號順序呼叫 `before_action(actor, id, action, values)`，傳入已驗證的參數。任一筆拒絕時，所有處理器都不會啟動。每筆處理器成功後，交易內的 `after_write` 收到 `Operation::Action(name)`。後續寫入失敗時整批回滾，`after_commit` 不會執行。提交成功後，回呼依寫入順序執行。

請勿在驗證或交易鉤子內觸發外部副作用。同一份修訂只記錄一次。例如部落格的 `restore` 在處理器中儲存來源版本，通用修訂鉤子會略過這個動作。

在資源中實作 `Resource::display`，可為清單和詳情中的可讀欄位自訂純文字。回呼只收到欄位定義和該欄位的非空值。傳回 `None` 沿用內建格式。回應保留原欄位，將自訂文字放入 `$display`。儲存時請省略這個唯讀屬性。搜尋、排序、編輯及匯出仍用原值。請勿在逐列回呼中查詢資料庫。

```rust
fn display(field: &openrust_admin::Field, value: &serde_json::Value) -> Option<String> {
    (field.name == "pieces").then(|| format!("× {value}"))
}
```

啟用 Activitylog 後，詳情請求加 `?blocks=1` 可同時讀取業務區塊及最近操作。只有能檢視目前記錄且擁有 `admin.audit.view` 的帳號才會收到 `history`。依時間由新到舊傳回最多 20 筆成功請求，顯示事件、時間、操作者編號、狀態及選用的動作名稱。批次操作共用一筆日誌，不顯示同批其他編號。HTTP 202 只表示已提交，執行結果請查批次回條。失敗嘗試請檢視操作日誌。

### 在受信任的程序中遷移資源 {#owned-transfer}

`openrust_admin::transfer::export_owned::<R>(actor, id).await` 依指定帳號讀取本人的可再次建立表單，排除紀錄編號及子項編號。需要宣告歸屬、啟用匯出並具備完整讀取範圍。`openrust_admin::transfer::import_owned::<R>(tx, actor, data).await` 回傳新增編號，沿用資源匯入與建立權限、表單驗證、關聯寫入及交易掛鉤。請在資源連線的 `tx.scope` 中呼叫，失敗時回滾，成功後提交。只允許受信任的命令或作業指定帳號，不能直接使用外部請求提供的身分。可參考[部落格匯入](blog.md#archive)。

### 在資源交易內登記任務 {#durable-resource-jobs}

在資源的 `impl Resource` 中借用目前交易，把文章編號交給同一資料庫的佇列。保留既有鉤子中的修訂記錄等邏輯。業務寫入與任務一起提交，任一步失敗都會回滾。

```rust
async fn after_write(
    change: &openrust_admin::Change,
    tx: &mut openrust::database::Transaction,
) -> Result<(), openrust::http::HttpError> {
    use openrust::{queue::{DispatchOptions, Payload}, support::facades::Queue};

    if change.operation == openrust_admin::Operation::Create {
        Queue::manager()?
            .dispatch_in_database_transaction(
                Payload::new("articles.index", change.id)?,
                DispatchOptions {
                    connection: Some("database".into()),
                    queue: Some("indexing".into()),
                    ..Default::default()
                },
                tx,
            )
            .await?;
    }
    Ok(())
}
```

在 Provider 的 `boot` 中用 `Queue::register` 註冊名為 `articles.index` 的處理器。用 `./artisan queue:work database --queue=indexing` 消費。處理器應複核文章狀態，按業務鍵冪等寫入。失敗後用 `./artisan queue:failed` 查看記錄，排除原因再執行 `./artisan queue:retry <uuid>`。此方法要求資料庫佇列與業務表使用相同連線，傳入其他驅動會報錯。跨資料庫或外部佇列請使用[交易寄件匣](../digging-deeper/queues.md#transactional-outbox)。

## 顯示關聯欄位 {#relations}

部落格草稿和論壇主題使用這項唯讀關聯。清單、詳情和匯出顯示有權查看的作者姓名。新增與更新時傳入 `author` 或 `author_id` 都會回傳 422。使用者改名後，下次讀取即顯示新姓名，文章和主題的版本號保持不變。

要在列表和詳細資料中顯示作者姓名，將 `FIELDS` 中的 `author_id` 換成 `Field::new("author", "作者")`，然後在 `impl Resource` 中宣告關聯。以下範例只允許查看自己的姓名。

```rust
const BELONGS_TO: &'static [openrust_admin::BelongsTo] = &[openrust_admin::BelongsTo {
    field: "author",
    foreign_key: "author_id",
    display: "name",
    scope: |actor| Ok(Db::table("users")?.r#where("id", "=", actor.as_i64().ok_or_else(|| openrust::abort(403))?)),
}];
```

每個關聯按頁收集整數外鍵，去除重複值後查詢一次。作者不存在或不可見時，`author` 為 `null`，文章仍會顯示。關聯欄位唯讀，不支援搜尋、排序或篩選。依應用程式權限調整關聯的 `scope`。

## 依權限選取分類和標籤 {#relation-selects}

執行 `./artisan module:migrate Blog --force` 後，授予作者檢視部落格分類和標籤清單的權限。先在對應選單建立分類與標籤，再開啟草稿。分類可分層管理，文章選取一個分類，標籤可搜尋並複選。以下程式位於 `modules/blog/src/admin/resources/articles.rs` 的 `Resource` 實作內。

```rust
const SELECTS: &'static [openrust_admin::RelationSelect] = &[
    openrust_admin::RelationSelect::new::<super::categories::Categories>(
        "category_id", "分類", "name", openrust_admin::Link::BelongsTo,
    ).filterable(),
    openrust_admin::RelationSelect::new::<super::tags::Tags>(
        "tag_ids", "標籤", "name",
        openrust_admin::Link::BelongsToMany {
            table: "blog_article_tag", parent: "article_id", related: "tag_id", max: 12,
        },
    ).filterable(),
    openrust_admin::RelationSelect::media(
        "cover_id", "封面", openrust_admin::MediaKind::Image, 1,
    ).thumbnail(),
    openrust_admin::RelationSelect::media(
        "attachment_ids", "附件", openrust_admin::MediaKind::File, 8,
    ),
];
```

對單圖或頭像呼叫 `.thumbnail()`，在一般分頁清單和資源回收筒預覽。每欄批次讀取本頁引用和自己可見的媒體。沒有權限或圖片時省略編號。檔案、多選和樹狀表格不支援此選項。

兩個單選關聯連動時，先登記上層，再對第二個 `BelongsTo` 選擇器呼叫 `.depends_on("category_id", "parent_id")`。目前記錄的兩個關聯欄位使用允許空值的整數編號。第二個參數是候選資源清單中公開的整數欄位。例如先選分類，再只列出該分類的直接子類。下層候選介面傳 `?source=42`，搜尋、分頁、表格選擇與按編號查找都受相同條件約束。表單更換上層會清空下層。

寫入交易內重新核對配對關係。PATCH 可只傳一個欄位，但最後的組合必須有效。改上層時，可傳 `null` 清空下層，或同時傳入相符的下層。目前支援一層連動，下層不可單獨作為清單篩選。用戶端不能指定欄位名稱。

用 `RelationSelect::media` 關聯媒體庫中的圖片 `MediaKind::Image`、圓形單頭像 `Avatar` 或檔案 `File`。上例中，API 用一個編號或 `null` 表示 `cover_id`，用最多八個不重複的編號表示 `attachment_ids`，按編號升冪回傳。上限為 1 時單選，2 至 100 時多選。關聯儲存在媒體參照表中，文章表無需新增欄位。資源路徑與欄位名稱合計最多 76 個字元，使用後請保持穩定。

發佈檔案時，在儲存交易中使用 `RelationSelect::media_snapshot::<R>` 記錄作者的檔案編號和名稱。審核時鎖定內容，在同一交易中用 `sync_publication::<R>` 同步線上引用，撤稿傳入空集合。公開控制器須先驗證內容可見性、目前修訂與核准的檔案編號，再以原作者編號呼叫 `download_published::<R>`。參見 [CMS 下載](./cms.md#downloads)。

[論壇附件](./forum.md#attachments)直接使用目前的紀錄。自訂寫入時，先授權業務操作和媒體選取，再於新增紀錄的同一交易內呼叫檔案選擇器的 `attach_files::<R>`。將已授權的紀錄與作者編號配對後傳給 `linked_files::<R>`，每次最多 100 筆紀錄。下載時重新檢查業務權限後呼叫 `download_linked::<R>`。有獨立草稿和已發佈版本的資源仍應使用發佈快照。

圖庫使用 `MediaKind::Image`，透過 `RelationSelect::published_image::<R>` 回傳最長邊不超過 1024 像素的 PNG。圖庫與檔案下載分開授權，同樣需要先驗證公開修訂。參見 [CMS 產品圖庫](./cms.md#catalog)。

授予 `admin.media.view` 後可選用本人的檔案。新增上傳還需要 `admin.media.upload`。上傳後檔案立即進入私有媒體庫，取消草稿也會保留。儲存草稿時在同一交易內更新參照，移入資源回收筒仍保留參照。解除關聯或永久刪除草稿只釋放相關參照，檔案仍在媒體庫中。僅由草稿參照的圖片無法透過公開品牌網址存取。若選用已公開的品牌圖片，它仍然公開。

目標資源宣告 `Tree` 後，分類選擇器會逐層載入。`GET /blog-articles/options/category_id?parent=0` 取得根節點，將 `parent` 換成有權查看的分類編號即可取得下一層。點名稱選取分類，點右側箭頭展開下層，透過路徑返回上層。`has_children` 僅計可見子項。輸入關鍵字可跨層搜尋。獨立用戶端省略 `parent` 時仍是平面分頁，指定時 `search` 只篩選當層。父項不存在或不可見回傳 404，向一般標籤傳入 `parent` 回傳 422。

獨立用戶端可用 `GET /blog-articles/options/tag_ids?search=Rust&page=1&per_page=20` 讀取 `data` 的 `id`、`label` 和 `meta` 分頁。編輯選項需要文章清單及新增或更新權限。詳細資料的 `related` 會列出已選名稱。若缺少目標清單權限或已選項超出可見範圍，會省略整組編號與名稱，編輯時不要補空值。

為非樹狀表格的關聯選擇器呼叫 `.filterable()`，每個關聯可依一個目標編號篩選。用 `GET /blog-articles?related[category_id]=2&related[tag_ids]=5` 查找直接屬於分類 2 且含標籤 5 的文章。清單、回收站和匯出同時套用兩項條件和目前帳號的資料範圍。目標不存在或不可見時沒有符合的記錄。未開放、不可讀的關聯或不合法的編號回傳 422。篩選選項使用 `GET /blog-articles/options/tag_ids?filter=1&id=5`，省略 `id` 可分頁瀏覽。需要有兩個資源的清單權限和關聯讀取權限，無需授予編輯權限。

當多對多關係只能由獨立的業務動作維護時，用 `.filter_only()` 取代 `.filterable()`。它只提供候選和篩選條件。一般表單不能寫入這項關係，刪除主記錄也不會自動解除關聯，業務模組需要自行處理關聯限制。樹狀清單保留完整可見目錄，透過回應中的 `matched_ids` 標記直接符合的節點，客戶端在篩選結果中補齊上層。見[按版主篩選](forum.md#boards)。

向 `PATCH /blog-articles/7` 送出 `{"versions":{"7":3},"category_id":2,"tag_ids":[5,9]}`。省略保留原值，`null` 解除分類，`[]` 清空標籤。標籤以集合儲存，重複、超出上限或不可見的編號回傳 422，缺少權限回傳 403。刪除分類或標籤前須先解除關聯。還原內文版本會保留目前關聯。

擴充時為父資源宣告版本欄位，目標資源使用未受保護的文字清單欄位。外鍵允許空值。中介表僅含兩個正整數鍵，需組合唯一約束與反向索引。寫入須共用資料庫連線，只同步差集。包含價格等欄位的明細請用[有序子表](#child-rows)。

點選選擇框旁的**從表格選取**，可以對照名稱和編號，跨層搜尋或跨頁選取。對話框顯示已選數量與上限。取消會捨棄本次選擇，確認後只回填表單，儲存記錄才會寫入關聯。載入失敗可在原處重試。

### 在其他模組重用資源 {#cross-module-select}

要在 Shop 重用部落格標籤，在 `modules/shop/Cargo.toml` 的 `[dependencies]` 中加入 `module-blog = { path = "../blog" }`。根清單的 `shop` 功能保留 `"admin-api"` 和 `"dep:module-shop"`，加入 `"blog"`。部落格無須依賴商城。在商品資源中使用 `RelationSelect::new::<module_blog::TagResource>`，欄位名稱為 `tag_ids`，顯示欄為 `name`，關聯類型為 `Link::BelongsToMany`。選擇器沿用部落格的作者範圍與 `blog.tag.view_any` 權限，標籤資源只由部落格註冊一次。

先遷移商品和標籤，再由 Shop 建立 `shop_product_tag`。用 `product_id` 和 `tag_id` 分別參照 `products.id` 和 `blog_tags.id`。啟用即時檢查的外鍵，禁止串聯刪除，建立組合唯一約束與反向索引。刪除仍被商品參照的標籤會傳回 409，請先解除關聯再重試。刪除商品只移除相應關聯，保留標籤。實體刪除失敗時，同一交易中的子項和關聯清理一併回復。

## 多欄搜尋 {#column-search}

在 `impl Resource` 中設定 `const SEARCH: &'static [&'static str] = &["title", "summary"];`。預設為空，關閉關鍵字搜尋。每欄只能宣告一次，須是列表中的文字欄位。樹狀目錄只能按名稱欄搜尋，關聯顯示欄不可用作搜尋欄。

`GET /blog-articles?search=Rust` 比對標題或摘要。伺服器將兩欄條件視為一組，限制在目前使用者可見的記錄內，再套用篩選和分頁。資源回收筒和試算表匯出沿用相同規則。隱藏欄不參與比對，也不影響總數。沒有可搜尋欄位時請省略 `search`，否則回傳 422。關鍵字最長 512 位元組，`%` 與 `_` 遵循資料庫 LIKE 萬用字元規則。

用 `GET /blog-articles?match[title]=Rust&match[summary]=指南` 同時要求標題含 Rust、摘要含「指南」。每項沿用 `search` 的 LIKE 規則和 512 位元組上限。各欄條件與全域搜尋、篩選和區間同時生效。未宣告或無權讀取的搜尋欄位回傳 422。一般清單有兩欄以上可搜尋時顯示各欄輸入框。

逐欄關鍵字預設全部符合。加 `&match_mode=any` 可改成標題含 Rust **或**摘要含「指南」。全域搜尋、分類、區間和目前帳號的資料範圍始終同時生效。切換比對方式會清空跨頁勾選，匯出使用相同條件。只有提交了逐欄關鍵字才能指定 `match_mode`，可選 `all` 或 `any`。

有檢視權限時，按兩下清單列的一般儲存格，或將焦點移到檢視按鈕並按 Enter 或空白鍵開啟詳情。窄螢幕下，檢視按鈕位於資料欄前方。按 Esc 關閉後保留篩選條件和頁碼。資源回收筒不提供詳情入口。

在資源中宣告 `const INLINE_EDIT: &'static [&'static str] = &["title"];` 可在清單直接編輯文章標題。論壇主題用相同入口選擇類型。僅支援有版本欄的非樹狀資源，欄位須同時出現在清單和表單，不能是長文字或條件必填目標。`inline_edit` 只列出目前帳號可以檢視詳情、更新記錄並讀寫的欄位。點選鉛筆編輯，按 Esc 取消。儲存僅提交該欄位和列版本。驗證失敗會顯示欄位提示。發生版本衝突時先複製未儲存內容，再重新整理核對新值。

不可為空的布林欄位可用 `Field::new("priority", "加急").checkbox().writable("required|boolean:strict")`，並將 `"priority"` 明確加入 `INLINE_EDIT`。清單開關沿用更新介面，只送出該欄位與目前記錄版本。請求期間顯示原值並禁止重複點選。驗證失敗或版本衝突時請檢查完整表單或重新載入核對後再試。資源回收筒與唯讀清單不提供開關。

使用輸入法編輯資源時，候選字組合期間的 Enter 和 Esc 不會送出表單、跳到下一步或取消列內編輯。結束選字後，列內編輯仍可按 Enter 儲存、按 Esc 放棄。

在 `impl Resource` 中設定 `const RANGE_FILTERS: &'static [&'static str] = &["id"];` 後，可用 `GET /blog-articles?min[id]=20&max[id]=40&search=Rust` 查找編號 20 至 40 的相符記錄。兩端都包含，可僅傳一端，傳相同數值可精確定位。普通列表支援可讀的整數欄和日期欄。整數邊界使用帶正負號的 64 位元十進位整數，不帶多餘的前導零。將 `visited_on` 宣告為 `FieldType::Date` 並加入 `RANGE_FILTERS` 後，可用 `min[visited_on]=2024-02-01&max[visited_on]=2024-02-29` 篩選整個二月。日期邊界使用 `YYYY-MM-DD`。未宣告或無權檢視的欄位、超出範圍及最小值大於最大值均回傳 422。列表、資源回收筒與匯出共用條件，儲存的篩選也會保留區間。

在資源表格中拖曳欄標題末端的分隔線可調整寬度。也可以按 Tab 聚焦分隔線，再用左右方向鍵每次調整 16 像素。按兩下分隔線或按 Delete 恢復該欄預設寬度。自訂欄寬限制為 80～800 像素，依後台路徑、帳號和資源儲存在目前的瀏覽器，不會寫入分享連結。

## 依記錄狀態開放動作 {#action-states}

在 `impl Resource` 中將已登記的發佈動作限定為草稿。`status` 必須是清單中可公開讀取的文字欄位。每個動作最多宣告一個條件，多個狀態值符合其一即可。內建介面隱藏不可用的列動作，跨頁批次操作要求每一筆都符合條件。介面先核對動作權限與記錄範圍，再鎖定並檢查每筆記錄的目前狀態。任一狀態不符即傳回 404，整批不執行。版本、欄位權限和業務驗證仍然有效。

```rust
const ACTION_STATES: &'static [openrust_admin::ActionState] = &[openrust_admin::ActionState {
    action: "publish",
    field: "status",
    values: &["draft"],
}];
```

獨立用戶端可從 `admin:openapi` 匯出的單筆與批次操作讀取 `x-admin-action-state` 的 `field` 和 `values`，無須要求介面 Schema。

清單與詳情動作使用同一組檢查。刪空目前頁時回到最後一個有效頁。

點選**儲存的篩選**，為搜尋、篩選條件或排序命名，最多儲存十組。目前瀏覽器依帳號、後台路徑、資源和回收筒分開儲存。共用裝置請勿儲存敏感關鍵字。套用時從第一頁開始。欄位無法使用時該項停用，點選垃圾桶即可移除。

## 在編輯頁執行記錄動作 {#action-display}

登記 `restore` 動作後，將下面的程式碼放進 `impl Resource`。列表和詳情使用同一段說明。有參數時顯示在動作表單上方，無參數時顯示在確認提示中。資源宣告翻譯前綴後，可在該前綴下設定 `actions.restore.confirmation`。圖示使用已有鍵，例如 `history`、`tags`。

`on_edit` 讓已儲存記錄在編輯頁也能執行動作。修改表單後，先儲存或放棄修改再還原版本。`EDIT_ACTIONS` 單獨約束寫入權限。直接請求仍會檢查權限、狀態、版本和參數。加入 `BULK_ACTIONS` 後可從頂部工具列對所選記錄執行動作。

```rust
const ACTION_DISPLAY: &'static [openrust_admin::ActionDisplay] = &[
    openrust_admin::ActionDisplay {
        action: "restore",
        icon: Some("history"),
        confirmation: Some("從所選版本還原標題、摘要和正文。"),
        on_edit: true,
    },
];
```

為資源實作 `action_destination` 可在單筆同步動作成功後前往另一個資源清單。以下是部落格草稿送審的寫法。回傳已註冊資源的 `PATH`，預設回傳 `None`。工作階段請求只有在目前使用者具備目標資源的 `view_any` 權限時才收到選用的 `data.redirect_resource`。內建介面保留後台前綴與語言，開啟目標時再次檢查權限。失敗、批次或排入佇列的操作不會跳轉。

```rust
fn action_destination(action: &str) -> Option<&'static str> {
    (action == "submit").then_some(super::Reviews::PATH)
}
```

## 表單分區 {#form-sections}

在 `impl Resource` 中依欄位名稱組織表單。一般欄位、關聯選擇和子表都可以引用。未分組的控制項依原順序附加。

```rust
const FORM_SECTIONS: &'static [openrust_admin::FormSection] = &[
    openrust_admin::FormSection::new("basics", "文章資訊", &["title", "summary"]).columns(2),
    openrust_admin::FormSection::new("organize", "分類與標籤", &["category_id", "tag_ids"])
        .columns(2)
        .collapsible(),
];
```

詳細資料預設沿用表單分區，保留目前帳號能讀取的詳細欄位、關聯與子表。編輯表單隱藏的唯讀值仍可在詳細資料中顯示。透過 `DETAIL_SECTIONS` 單獨排列詳細資料，使用 `Some(&[])` 取消分區。只有在 `detail()` 包含 `id` 和 `title` 時才能使用下例。未分組項目仍會顯示，限制讀取請設定欄位權限。

```rust
const DETAIL_SECTIONS: Option<&'static [openrust_admin::FormSection]> = Some(&[
    openrust_admin::FormSection::new("identity", "記錄資訊", &["id", "title"]).columns(2),
]);
```

`columns` 接受 1 到 4，窄螢幕自動減少欄數。`collapsible()` 提供鍵盤可切換的摺疊分區。定位錯誤時會展開對應分區。分區名稱和控制項引用不可重複，也不能引用表單外欄位。權限篩選後自動隱藏空分區。宣告 `TRANSLATIONS` 後可透過 `sections.basics` 等相對鍵翻譯標題。

新增和編輯可選不同的版面。預設 `Sections` 分區顯示，論壇使用 `Dividers` 分隔線。省略 `EDIT_LAYOUT` 時沿用 `CREATE_LAYOUT`。

```rust
const CREATE_LAYOUT: openrust_admin::FormLayout = openrust_admin::FormLayout::Steps;
const EDIT_LAYOUT: openrust_admin::FormLayout = openrust_admin::FormLayout::Tabs;
```

`Steps` 進入下一步前先驗證目前分區，切換時保留輸入，最後一步顯示未分組控制項。整張表單提交時才寫入。`Tabs` 保留各頁輸入，提交出錯時切換到第一個錯誤所在頁。兩種版面均需至少兩個可見分區。伺服器仍驗證整次請求。修改後關閉抽屜會要求確認，離開獨立頁面時的提示受瀏覽器和使用者互動限制。

在獨立編輯頁按一下**全螢幕**即可收起導覽並保留輸入。再次點選即可回到工作區。

## 主表聯動必填 {#linked-fields}

在同一表單中宣告配送方式和地址。選擇郵寄或快遞後，地址為必填。自取時可傳 `null` 清空。

```rust
Field::new("delivery", "配送方式").writable("required|string|in:pickup,ship,courier"),
Field::new("address", "地址").writable("nullable|required_if:delivery,ship,courier|string|max:255"),
```

`PATCH` 只提交 `delivery` 時，後台在鎖定記錄時讀取原地址。原地址為空且新方式需要地址，回傳 422 和 `errors.address`。僅清空地址時，也會核對原配送方式。補讀值只參與驗證，不寫回，也不傳給儲存回呼。觸發欄位和目標欄位須在同一表單且不能使用受保護欄位。子表逐列判定。

獨立用戶端可讀取寫入屬性的 `x-admin-required-if`。每項為欄位名稱和比對值，任一命中即必填。建立時還可參考 `allOf`。局部更新以伺服器目前記錄為準。

## JSON 與純文字程式碼 {#code-controls}

使用文字欄位。JSON 欄位傳入包含整份文件的字串，直接傳物件或陣列會被拒絕。伺服器驗證語法，業務含義由應用程式處理。程式碼片段按原文顯示，不執行程式碼、不解析範本或 HTML。

編輯器保留原始文字。唯讀檢視僅在不改變內容時為小型 JSON 文件縮排。較長文件、含重複鍵或可能被捨入的大數、已儲存的無效文字均回到原文。請明確設定長度限制和欄位權限，不要在其中存放憑證。

```rust
use openrust_admin::Field;

const FIELDS: &[Field] = &[
    Field::new("formatted", "介紹").rich_text().writable("nullable"),
    Field::new("settings_text", "設定").json().writable("nullable|max:3000"),
    Field::new("snippet", "程式碼片段").code().writable("nullable|max:2000"),
];
```

用文字欄位儲存 `.rich_text()`。編輯器按需載入，介面傳完整的 Quill Delta JSON 字串，例如 `{"ops":[{"insert":"OpenRust","attributes":{"bold":true}},{"insert":"\n"}]}`。支援文字、粗體、斜體、底線和刪除線，以無格式換行結束。貼上時只插入純文字，附件用媒體選擇器。伺服器拒絕空白文件、嵌入物件、連結格式及增量編輯指令。每份文件最多 65,535 個 UTF-8 位元組和 1,024 個操作。可空欄位傳 `null` 清除。

成對日期的結束欄可寫成 `Field::new("leaving_on", "離開日").kind(FieldType::Date).after_or_equal("visited_on").writable("nullable")`。兩端在同一表單或同一子列中，必須可寫且型別一致。日期用 `Date`，同一天的時刻用 `Time`（`HH:mm:ss`），跨午夜用 UTC 時間點 `UtcDateTime`。起點用常顯的一般欄位，兩端均不能單獨受欄位權限保護。終點控制項隨起點調整下限，保留既有輸入。填終點時必須有起點，兩者可以相等。先清空可空終點再清起點，或在允許時同時傳入 `null`。僅更新一端時，伺服器鎖定並讀取另一欄再驗證。OpenAPI 的 `x-admin-after-or-equal` 標明起點欄名。

用 `Field::new("keywords", "關鍵字").tags(8).writable("nullable")` 自由新增標籤，固定選項用 `.multi_select(2, &[("pdf", "PDF"), ("epub", "EPUB")])`。兩者接收有序且不重複的字串陣列。`.key_value(8)` 接收 `[["lang","zh"],["note",""]]` 這類有序鍵值對。同名鍵即使值不同也拒絕。資料庫實體仍用關聯選擇。

要逐列編輯操作步驟，可用 `Field::new("instructions", "步驟").repeater(8).writable("nullable")`。每列一段單行文字，最多 500 個字元。可新增、上移、下移或刪除，儲存後依介面順序顯示。空白列、重複列與控制字元會被拒絕，區分大小寫。需要多個欄位或保留獨立記錄編號時，請用 `HAS_MANY` 子表。

需要雙欄穿梭框時，使用 `Field::new("formats", "格式").transfer(2, &[("pdf", "PDF"), ("epub", "EPUB"), ("txt", "TXT")]).writable("nullable")`。兩側都可搜尋，最多移入兩項。介面沿用 `multi_select()` 的鍵陣列，拒絕未知鍵或重複鍵。

數量上限可設 1 至 100。預設 HTTP 中介軟體先移除首尾空白，將空字串轉為 `null`。處理後的鍵與標籤不能為空，區分大小寫，最多 100 個字元，禁止首尾空白及控制字元。值可為 `null` 或最多 500 個字元。使用文字欄，緊湊 JSON 不超過 16000 位元組。HTTP 和掛鉤直接使用陣列，Excel 儲存格使用 JSON 文字。局部更新省略欄位保留原值，傳 `[]` 清空，可空欄另可傳 `null`。這些欄位不參與純量篩選、排序或關鍵字搜尋。

用 `Field::new("origin_code", "來源").hidden("backoffice")` 宣告新增時的固定文字。伺服器補齊省略值，拒絕其他值和更新請求中的此欄。標記會公開在中繼資料中，不可用於機密或授權資訊。請使用無頭尾空白、無控制字元的 1 至 255 位元組文字，保留在主表表單中，不加入分區、條件、清單或詳情。

業務密碼用 `Field::new("password", "業務密碼").password()`，加入 `PROTECTED_FIELDS`，在表單中保留。自訂清單和詳情必須排除此欄。不可啟用試算表匯入。欄位為選填，表單留空會省略，編輯時保留原雜湊。直接提交空值會被拒絕。密碼受後台密碼原則和 72 位元組上限約束，交給框架 `Hash` 儲存，不傳給一般輸入鉤子，不在清單或詳情顯示。儲存欄位應能容納雜湊字串。宿主帳號的改密、復原和工作階段撤銷仍走專用帳號入口。

手機號碼使用 `Field::new("mobile", "手機").mobile().writable("nullable")`，18 位中國居民身分證號碼使用 `.id_card()`。將兩欄加入 `PROTECTED_FIELDS`，保留在表單與詳情中。預設清單和匯出排除這兩欄，自訂 `grid()` 也必須排除。分別授予欄位讀寫權限，無讀取權限時詳情省略整項。手機號碼接受選填的 `+` 和 7 至 15 位數字。證件號碼檢查數字格式、出生日期與檢查碼（大寫 `X`），不驗證行政區劃或身分歸屬。控制項不加密儲存。只在確有用途時收集，並檢視日誌、歷程、備份與儲存策略。

在長度為 7 的字串欄位使用 `Field::new("shade", "顏色").color().writable("nullable")`。可以從色盤選擇，或輸入 `#fF12ab` 這類 RGB 值，儲存時保留大小寫。清空選填的顏色會送出 `null`，後台品牌色必填。介面不接受三位縮寫或透明度。

## 整數滑桿與星級評分 {#integer-controls}

`slider(-10, 10)` 接受 −10 到 10 的整數，最小值必須小於最大值。精確輸入可使用旁邊的數字框，包括填入 0。初始滑桿在左端，數字框空白代表未選取。`rating()` 接受一到五星，再按同一顆星可清空。用 `nullable` 允許清空，或用 `required` 要求必填。兩者使用整數欄位，介面會拒絕字串、小數和超出範圍的值。

```rust
use openrust_admin::Field;

const FIELDS: &[Field] = &[
    Field::new("weighting", "權重").slider(-10, 10).writable("nullable"),
    Field::new("stars", "評分").rating().writable("nullable"),
];
```

## 精確小數、金額和百分比 {#decimal-controls}

用字串欄位儲存精確輸入，按宣告的小數位數送出字串，例如 `"900719925474099312345.60"`。送出 JSON 數字、科學記號或小數位數不符的值會驗證失敗。兩位小數的百分比範圍是 `"0.00"` 到 `"100.00"`，包含兩端。金額使用固定的三位大寫貨幣代碼。送出時不要附帶幣別或百分號。

子表可以使用相同控制項。按業務上限選擇欄位長度及驗證規則。介面透過 `x-decimal-places`、`x-currency` 和 `x-percent` 描述小數位、幣別和範圍。文字按字典序排列，這些控制項會拒絕 `.sortable()`。按數值排序或計算時請單獨提供數值投影。

```rust
use openrust_admin::Field;

const FIELDS: &[Field] = &[
    Field::new("weight", "重量").decimal(5).writable("nullable"),
    Field::new("cost", "價格").money("CNY", 2).writable("nullable"),
    Field::new("progress", "完成度").percent(2).writable("nullable"),
];
```

## 日期、時刻與 UTC 時間點 {#temporal-controls}

依含義選擇欄位。`Date` 儲存日曆日期（`2024-02-29`），`Time` 儲存獨立時刻（`09:30:00`），`UtcDateTime` 儲存 UTC 時間點（`2024-02-29T09:30:00Z`）。編輯器會明確標出 UTC，瀏覽器切換時區不會改變輸入值。此控制項要求精確到秒且以 `Z` 結尾。帶偏移的時間請先換算為 UTC，帶小數秒的輸入會被拒絕。

支援原生 Temporal 的瀏覽器可點選 UTC 旁的地球圖示，以本機時區或其他 IANA 時區輸入日期及時間。預覽 UTC 後確認，取消不會修改表單。日光節約時間跳過的時刻無法確認，重複出現的時刻須選擇偏移量。仍可直接輸入 UTC。儲存後只保留 UTC 時間點，週期性預約請另存時區。

對應的字串欄位長度分別為 10、8、20。子表可以使用相同控制項。清空允許為空的欄位會送出 `null`。伺服器會檢查格式。

```rust
use openrust_admin::{Field, FieldType};

const FIELDS: &[Field] = &[
    Field::new("visited_on", "日期").kind(FieldType::Date).writable("nullable"),
    Field::new("alert_time", "提醒時刻").kind(FieldType::Time).writable("nullable"),
    Field::new("verified_at", "核對時間").kind(FieldType::UtcDateTime).writable("nullable"),
];
```

## 單選按鈕和核取方塊 {#field-controls}

用 `Field::new("glyph", "圖示").options(&[("roles", "角色"), ("settings", "設定")]).icon_picker().writable("nullable")` 提供可搜尋的工作區圖示。按名稱搜尋，儲存選項鍵，清空時送出 `null`。選項鍵沒有對應圖示時顯示通用圖示。伺服器拒絕未宣告的值。

固定選項可用 `tree_select()` 在樹狀清單中搜尋，或用 `cascader()` 逐層選取。先宣告文字選項，再傳入成對的子鍵和父鍵。沒有父鍵的節點在根層，最多支援 32 層。未知鍵、一個子項重複指定父項、循環和綁定動態字典都會導致註冊失敗。每一層都可選，請求和資料庫只儲存目前節點的鍵，例如 `design`。需要按記錄授權的選項使用 `RelationSelect`。

配送地區若要求選到末級，把下方的 `.cascader(...)` 換成 `.region(...)`。應用提供並維護代碼、名稱與父子關係，擴充套件不內建行政區劃資料。初值、提交及等值篩選只接受末級代碼。使用字串保留前導零。OpenAPI 的 `enum` 列出可提交的值，`x-admin-region-options` 和 `x-admin-control.region` 提供完整選項及層級。

```rust
use openrust_admin::Field;

const CATALOG: Field = Field::new("catalog", "Catalog")
    .options(&[("books", "Books"), ("art", "Art"), ("design", "Design")])
    .tree_select(&[("art", "books"), ("design", "art")])
    .writable("required");

const MARKET: Field = Field::new("market", "Market")
    .options(&[("cn", "China"), ("zj", "Zhejiang"), ("hz", "Hangzhou")])
    .cascader(&[("zj", "cn"), ("hz", "zj")])
    .writable("nullable");
```

固定文字選項較少時，用 `radio()` 並列顯示翻譯後的標籤。送出的仍是選項鍵，字典停用的選項無法重新選取。用 `checkbox()` 表示是或否。新紀錄和新增子項預設未勾選，儲存表單時未勾選的值為 `false`。

```rust
use openrust_admin::Field;

const FIELDS: &[Field] = &[
    Field::new("kind", "Source")
        .options(&[("web", "Web"), ("book", "Book")])
        .radio()
        .initial_option("web")
        .writable("required|string"),
    Field::new("visible", "Visible").checkbox().writable("required|boolean"),
];
```

預設仍使用下拉式選單和開關。選項清單為空、單選按鈕缺少選項、核取方塊允許空值時，欄位註冊失敗。控制項僅改變顯示方式，獨立用戶端仍依原 JSON 契約送出選項鍵和布林值。可參考部落格參考資料的來源與後台外觀設定。

## 在同一表單編輯子項 {#child-rows}

若文章和主題共用一張資料表，在各自的 `HasMany` 宣告中指定相同的 `foreign_key: "parent_id"` 和不同的固定類型，例如文章用 `morph: Some(("parent_type", "article"))`，主題用 `morph: Some(("parent_type", "topic"))`。類型值應穩定且在資料庫的唯一索引下可區分。索引涵蓋 `parent_type, parent_id, position`。

伺服器依類型和父編號讀寫，子列只送出已宣告的欄位，編輯既有列時附上子列 `id`。類型、父編號、位置和編號欄不能另作可寫欄位，大小寫不同也會衝突。軟刪除保留子列。永久刪除只清理目前父記錄對應類型的子列。

新增子項時，編輯器會將游標移到新列的第一個可見控制項。詳情與清單展開區依儲存順序顯示子表，窄螢幕逐列顯示欄位名稱與值。超過 10 列時在目前詳情內分頁，翻頁不會請求額外資料，也不會截斷編輯器送出的內容。

拖曳子項編號旁的把手即可調整順序。使用鍵盤時，將焦點移到把手後按空白鍵，按上下方向鍵移動，再按空白鍵放下。也可以按上移或下移按鈕。整列的編號、內容和暫時隱藏的輸入會一起移動，儲存主表後順序才會寫入資料庫。

子表位置欄使用大整數，正常儲存後從 0 連續編號。可為父鍵和位置加上聯合唯一索引，多型子表還需包含類型欄。換位時會在同一交易內暫時使用不衝突的較大位置，請勿將資料庫位置限制在表單列數以內。如果既有子項超過 `max`，讀取詳細資料和提交替換陣列（包括空陣列）都會回傳 409。請先核對完整資料或調整上限，再編輯。

在啟用版本檢查的資源宣告 `HAS_MANY`，適合完全由父記錄授權的小型有序子表。啟用部落格後執行 `./artisan module:migrate Blog --force`，再開啟草稿編輯頁。下方分別展示資源設定和 `PATCH /blog-articles/7`。

```rust
const HAS_MANY: &'static [openrust_admin::HasMany] = &[openrust_admin::HasMany {
    name: "references",
    label: "References",
    table: "blog_references",
    foreign_key: "article_id",
    position: "position",
    morph: None,
    max: 20,
    fields: &[
        openrust_admin::Field::new("title", "Name").writable("required|string|max:160"),
        openrust_admin::Field::new("kind", "Source")
            .writable("required|string")
            .options(&[("web", "Web"), ("book", "Book")]),
        openrust_admin::Field::new("url", "URL")
            .kind(openrust_admin::FieldType::Url)
            .only_when_required()
            .copyable()
            .writable("nullable|required_if:kind,web|max:1024"),
    ],
}];
```

部落格參考資料以 `.only_when_required()` 將顯示條件綁定到既有的 `required_if:kind,web`。選擇網頁才顯示網址。暫時切換到書籍再切回，未儲存的網址仍在。以書籍儲存時內建表單提交 `url: null`。獨立用戶端切換類型也應明確清空舊值，直接提交不適用的網址會收到 422。主表只提交一項時，後端會鎖定同一筆記錄並補讀另一項來驗證，不會自動清除舊值。單獨使用 `required_if` 仍允許在其他情況下選填。

用於主表、子表和動作表單。目標欄位須允許空值且沒有初始值，使用 `required_if` 引用同一表單的可寫文字或多行文字欄位。多條條件中任一條成立就顯示並要求填寫。`nullable|required_if:delivery,ship,courier|required_if:urgent,yes|string` 會在配送或加急時要求地址。局部更新會在鎖內補讀未提交的來源與目標，不會將這些舊值傳入寫入鉤子。同一來源不能重複列出相同的候選值。隱藏條件不能取代讀寫授權。

以布林值或整數觸發時，宣告來源型別並使用 `boolean:strict` 或 `integer:strict`。例如宣告 `Field::new("priority", "急件").checkbox().writable("required|boolean:strict")` 和整數欄位 `pieces`。在備註加上 `.only_when_required().writable("nullable|required_if:priority,true|required_if:pieces,10,20|string")`，表示勾選急件或件數恰好為 10 或 20 時必須填備註。請求直接送出 JSON 布林值和整數。條件中寫 `true`、`false` 或十進位整數，整數不能帶前置零且須在 JavaScript 安全整數範圍內。OpenAPI 的條件保留相同的 JSON 型別。

表單和子表可以用 `FieldType::Email` 或 `FieldType::Url` 指定輸入類型。`.writable("required|max:254")` 仍負責必填和長度，類型會自動追加伺服器端字串及格式驗證。網址只允許 HTTP 和 HTTPS 的絕對位址。選用 `.copyable()` 讓清單和詳情提供複製按鈕，例如 `Field::new("title", "標題").copyable()`。只複製有權查看的顯示值，未宣告網址類型的一般文字不會自動變成連結。

```json
{
  "versions": { "7": 3 },
  "references": [
    { "id": 9, "title": "Handbook", "kind": "book" },
    { "title": "Manual", "kind": "web", "url": "https://example.test/guide" }
  ]
}
```

清單不載入子表。詳細資料依序傳回子項。送出時省略 `references` 保持原狀，傳空陣列清空，傳陣列則取代整個集合。保留既有列的 `id`，新增列不傳編號。伺服器填入父鍵和順序，拒絕重複編號、跨父記錄編號和額外欄位。每列提交完整欄位。網頁來源必填 HTTP 或 HTTPS 網址，第二列的網址錯誤會標記 `references.1.url`。任一列失敗，主記錄、修訂與子項一併回滾。

`max` 為 1 到 100。固定多型歸屬可用 `morph: Some(("owner_type", "product"))`，所有查詢與寫入皆限定該類型。將集合名稱加入 `PROTECTED_FIELDS` 可以分別授權整組讀寫。僅用於沒有獨立權限的子項，只有永久刪除父記錄才會刪除所屬子項。部落格的內文修訂不含參考資料，還原內文會保留目前參考資料。類型識別碼精確區分大小寫，即使資料庫欄位預設忽略大小寫。

可用 `Field::new("status", "狀態").writable("required|string").options(&[("enabled", "啟用"), ("disabled", "停用")]).initial_option("enabled")` 為新表單或新增子列預選固定選項。編輯既有紀錄時保留原值。API 仍須提交必填欄位，建立契約用 `x-admin-initial` 描述預選值。

## 儲存後繼續編輯或新增 {#editor-navigation}

有檢視權限時，可展開一般清單資料列，直接核對最新欄位、關聯標籤和已排序的子項。首次開啟清單不會為每列請求詳細資料。一次只展開一列，收合後再展開會重新讀取。載入失敗可在原列重試。樹狀清單保留階層展開，回收站不提供預覽。需要檢視擴充區塊或使用詳細資料動作時，請開啟完整詳細資料。

在資源清單中按「檢視」或連按兩下資料列。網址中的 `record` 可用於重新整理詳細資料，或分享連結給有權限的同事。關閉詳細資料會保留清單篩選條件。在編輯器按「儲存」返回清單，旁邊的下拉選單可繼續編輯剛儲存的版本，或開啟空白表單繼續新增。選項依帳號權限顯示，驗證失敗時保留輸入。

資源提供批次動作時，可跨頁勾選最多 100 筆記錄。變更篩選、搜尋或排序會清空勾選。啟用版本檢查的資源會提交勾選時的版本號，換頁不會替換版本。

## 防止覆蓋他人的修改 {#record-version}

在資料表新增預設值為 1 的非空整數欄位 `revision`。在 `Resource` 宣告 `const VERSION_COLUMN: Option<&'static str> = Some("revision");`，並在 `FIELDS` 加入 `Field::new("revision", "版本").kind(FieldType::Integer)`。清單與詳細資料都要傳回此欄位，不可設為可寫或依權限隱藏。所有其他寫入途徑也要在同一交易內遞增版本。

後台依讀取時的版本送出表單。獨立用戶端從 Schema 的 `version_column` 讀取欄位名稱，更新、刪除及動作請求的 JSON 本文要附帶 `versions`。例如第 5 筆記錄的版本為 3，刪除時送出 `{"versions":{"5":3}}`，編輯時將修改的欄位放在 `versions` 同一層。批次操作須提供所有選取主鍵的版本。請勿將 `versions` 用作業務欄位。

新增時版本為 1。更新或動作成功後版本加一，再次操作前請重新讀取。版本缺漏或多餘時回傳 422，版本過期時回傳 409 並復原整批變更。編輯器保留輸入，請核對新內容再合併，避免直接用最新版本覆蓋他人的修改。

## 從資源回收筒還原紀錄 {#resource-trash}

部落格草稿與論壇主題支援資源回收筒。更新後依啟用的模組分別執行 `./artisan module:migrate Blog --force`、`./artisan module:migrate Forum --force`，再授予角色所需的新權限。從清單開啟「資源回收筒」，可以還原紀錄，也可確認永久刪除。永久刪除前保留文章標籤、參考資料和修訂歷程。還原整筆紀錄與還原歷史內文是兩種獨立操作。

審核佇列等只允許指定動作的資源可以宣告 `const DELETABLE: bool = false;` 並將表單留空。即使宿主授予廣泛權限，也不會註冊通用刪除路由、權限項、Schema 動作或 OpenAPI 操作。業務動作仍獨立授權並限定資料範圍。預設允許註冊刪除，關閉時不能同時設定資源回收筒欄位。

有版本欄位的非樹狀資源可宣告 `const DELETED_AT: Option<&'static str> = Some("deleted_at");`，對應允許空值的整數欄位，儲存 Unix 秒。未宣告時仍直接刪除。移入和永久刪除都會呼叫 `before_delete`，`before_restore` 可阻止還原，`after_write` 能在同一交易內依操作處理關聯資料。

例如文章 7 的目前版本為 3，向 `DELETE /blog-articles/7` 提交 `{"versions":{"7":3}}` 移入回收筒。從 `GET /blog-articles/trash` 取得最新版本後，再提交給 `POST /blog-articles/7/restore` 或 `DELETE /blog-articles/7/force`。每次變更都驗證版本。回收筒需要資源的 `view_any` 和 `view_trashed`，還原另需 `restore_deleted`，永久刪除另需 `delete` 和 `force_delete`。版本過期回傳 409，紀錄不可見或狀態不符回傳 404。

## 批次操作 {#bulk}

允許刪除且有版本欄位的資源可宣告 `const BULK_DELETE: bool = true;`。部落格文章與論壇主題已啟用。向 `POST /blog-articles/bulk/delete` 提交 `{"ids":[3,7],"versions":{"3":1,"7":4}}`，傳入 1～100 個不重複的編號及勾選時對應的版本。伺服器沿用單筆刪除權限，逐筆檢查範圍並執行刪除鉤子。任一筆衝突會回復整批變更。軟刪除只會移入資源回收筒，未設定 `DELETED_AT` 時會永久刪除。

單筆與批次操作共用 `openrust_admin::Action`。在資源的 `ACTIONS` 清單宣告參數和處理函式。沒有參數時使用 `fields: &[]`。處理函式接收已授權且限定主鍵的查詢和 `ActionInput`，後者提供目前身分 `actor`、記錄編號 `id` 與驗證後的 `values`。以下範例要求呼叫者有重新命名權限。

向 `POST /shelves/1/actions/rename` 傳送 `{"new_title":"辦公用品"}`。開啟批次操作後向 `POST /shelves/bulk/rename` 傳送 `{"ids":[1,2],"new_title":"辦公用品"}`。操作參數需獨立宣告，不能以 `id` 或 `ids` 命名，不接受未宣告欄位。表單驗證失敗後可以直接在原表單修改。批次操作先依主鍵順序鎖定並核對所有記錄，全部通過才呼叫第一個處理函式。

```rust
openrust_admin::Action {
    name: "rename",
    label: "Rename",
    fields: &[openrust_admin::Field::new("new_title", "Title")
        .writable("required|string|max:32")],
    handle: |query, input| Box::pin(async move {
        let title = input.values["new_title"].as_str()
            .ok_or_else(|| openrust::abort(422))?;
        query.update(openrust::database::query::Values::new()
            .set("title", title.to_owned())).await?;
        Ok(())
    }),
}
```

在資源的 `ACTIONS` 中登記 `publish` 後，在同一個 `impl Resource` 中加入 `const BULK_ACTIONS: &'static [&'static str] = &["publish"];`。擁有發布權限的使用者可在表格中勾選記錄並確認批次發布。獨立用戶端向 `POST /articles/bulk/publish` 提交 `{"ids":[2,3]}`，成功後從 `data.ids` 讀取依遞增順序排列的編號。

每次提交 1 至 100 個不重複的正整數編號。伺服器檢查 `article.publish`，依編號逐筆套用 `scope()` 並執行原動作。任一筆失敗時，同一連線上的資料庫變更會整批復原。將郵件、通知和其他外部操作安排在交易提交後執行。

### 將批次操作交給 Worker {#queued-actions}

資源宣告版本欄位 `VERSION_COLUMN` 後，可將已支援批次操作的動作加入 `const QUEUED_ACTIONS: &'static [&'static str] = &["publish"];`。不要把相同動作列入 `EDIT_ACTIONS`。清單保留同步入口，增加「背景執行」。設定可直接消費的非同步佇列，例如資料庫佇列。完成佇列及批次遷移，啟動 `./artisan queue:work`。Worker 和 Web 應用程式要使用相同程式碼、守衛、連線及批次儲存。變更後重啟常駐程序，停用模組前排空佇列。

向 `POST /api/admin/v1/articles/bulk/publish/batches` 提交原批次參數、`ids` 及每個編號對應的 `versions`。受理回傳 202，`data.id` 是批次編號。原提交人以 `GET /api/admin/v1/articles/bulk/publish/batches/{batch}` 查詢 `data.status`，值為 `pending`、`completed`、`failed` 或 `cancelled`。停留在頁面期間自動更新，查詢失敗時「重試」只重新讀取狀態。同步佇列回傳 503。變更 API 前綴及資源路徑時請調整位址。

權限暫時失效等問題修復後，維運人員可執行 `./artisan queue:retry-batch <批次編號>`。工作不會自動重試。重新投遞後仍用原提交人的目前權限和原記錄版本執行，成功後原失敗回執更新為完成並標為未讀。重試前先核對實際記錄，若版本已變，請重新整理清單並重新選擇。主動取消的批次不能用重試恢復。

Worker 記錄成功或失敗後，提交人離開頁面仍可從訊息中心查看結果與批次編號。站內通知使用資料庫通道，只顯示處理結果與批次編號，省略記錄編號、輸入及錯誤詳情。通知寫入失敗時請用批次編號查詢狀態並核對 Worker 日誌。通知失敗不會回滾或重做業務操作。

一次提交產生一個工作，最多 100 筆。受理及執行都檢查清單與動作權限、記錄範圍、狀態及版本。執行前重新取得帳號並檢查停用狀態，所有記錄使用相同交易。提交後重放原版本不能再次寫入。工作參數可能存入佇列和失敗記錄，請勿夾帶憑證。業務端應確保外部操作可安全重試，回條遺失時先核對批次及實際資料。

## 核對擴充套件與執行階段開關 {#extension-status}

具有 `admin.packages.view` 權限的成員可從 `/admin?tab=packages` 依名稱、類型和編譯狀態篩選。預設清單取自應用根目錄的 Cargo.toml，目前程序取自建置時啟用的功能。兩者與 `./artisan install:list` 使用相同的清單和相依性解析。獨立部署缺少 Cargo.toml 時，預設選擇和所需功能顯示未知。清單格式錯誤、超過 1 MiB 或使用符號連結時，介面回傳 503。

詳細資料顯示已探索的套件及版本、相關功能和同名設定群組的載入情況。設定值不會回傳。另有 `admin.system.view` 權限時，可檢查目前預設資料庫、快取及佇列的連線狀態。該檢查不驗證外部供應商憑證。先在終端機按提示執行安裝或停用預覽，確認相依性和任務狀態，再移除 `--dry-run` 執行操作、重新編譯並重新啟動常駐程序。頁面不會修改 Cargo.toml。

在 `/admin/settings?tab=features` 選擇設定群組，檢視作用範圍、目前值和預設值，依開關狀態篩選。以私有媒體庫為例，確認切換 PDF 後，新上傳依新策略驗證，還原此項會重新使用預設值。頁面沿用群組的檢視與更新權限、修訂號、鎖定和儲存前檢查。啟用操作稽核時，可在設定群組的更新和單項還原事件中查看變更。

自訂[設定群組](#settings)時，在 `SettingsPage` 實作中用 `const RUNTIME_SWITCHES: &'static [&'static str] = &["enabled"];` 選擇已登記的可寫入布林欄位。同時宣告 `RESETTABLE = true` 並用 `PARAMETER_SCOPE` 說明影響範圍。重複、未登記或非布林欄位會導致註冊失敗。業務程式仍需讀取該設定決定行為。

### 搜尋索引維護 {#search-indexes}

啟用 Admin 及 `search` 或 `scout`，為宿主的登入模型實作 `openrust_admin::SearchIndexes`，再使用 `openrust_admin::register_search_indexes!` 註冊。清單只列出允許後台管理員維護的模型。各項使用 Artisan 中完整的登記名稱，框架模型加上 `search:` 前綴，Scout 模型加上 `scout:` 前綴。

具備 `admin.pages.search-indexes.view` 的使用者可開啟 `/admin/search-indexes`，提交維護還需要 `admin.pages.search-indexes.submit`。可以匯入符合索引條件的記錄，或先清空指定索引再重新匯入。清空重建期間，該模型的搜尋結果可能暫時不完整。Worker 會重新核對帳號與頁面權限，再執行對應的 Artisan 命令。提交後使用傳回的批次編號，在佇列頁面查看進度及重試失敗項目。如果匯入命令依自身設定繼續派發工作，請再查看對應佇列的索引完成情況。引擎收到的記錄和欄位依模型的索引規則決定。

### 即時廣播與聊天 {#realtime-status}

啟用 Admin 和 `reverb` 後，使用 `openrust_admin::register_page!` 註冊 `openrust_admin::RealtimeStatus`。具備 `admin.pages.realtime-status.view` 的成員可開啟 `/admin/realtime-status`。將預設廣播連線設定為執行中的 [Reverb 服務](./reverb.md)。頁面顯示至少有一個有效訂閱的連線數，分別顯示未設定、服務無法連線及連線數為零。

`chat` 註冊路由後，已登入的後台使用者可從工作台或系統頁面開啟 Chat，繼續使用自己的應用程式帳號。私人頻道依接收者授權，私人聊天記錄依目前帳號限定會話。連線中斷期間儲存的訊息，可在重新連線後從歷程記錄中讀取。

### 編輯應用程式譯文 {#language-lines}

啟用 `admin-api` 和 `localization-database` 後，先發佈並執行[語言資料表遷移](../digging-deeper/localization.md#database-translation-loader)。為少量純文字詞條實作 `openrust_admin::EditableMessages`，登記語言群組、可編輯的鍵及正規化語言標籤。在 `language_lines` 中為每個可編輯鍵準備一列，內容為現有的語言對應或空 JSON 物件。使用 `openrust_admin::register_page!` 註冊 `LanguageLines<YourMessages>`。需要即時生效的請求處理函式呼叫一次 `LanguageLines::<YourMessages>::load(&locale).await?`，再從傳回的翻譯器讀取詞條。翻譯器讀取寫入連線，保留應用程式的檔案資源與語言遞補規則。

具備 `admin.pages.language-lines.view` 才能開啟 `/admin/language-lines`，發佈或還原還需要 `admin.pages.language-lines.submit`。選擇詞條和語言，填入目前已有的資料庫覆寫譯文，提交校對後的譯文，或還原檔案及語言遞補。遇到衝突時請重新整理後再編輯。同一列中其他語言的內容維持原值。

啟用 `translate` 後，可使用相同巨集註冊 `openrust_admin::TranslationPreview`。存取 `/admin/translation-preview` 需要 `admin.pages.translation-preview.view`，提交需要 `admin.pages.translation-preview.submit`。表單會將原文交給應用程式[設定的預設翻譯服務](./translate.md)，可能產生費用。只提交公開文字，校對譯文後再到譯文編輯頁發佈。

### 按帳號試用功能 {#personal-features}

站台設定中的開關影響整個設定範圍。若要讓成員只為自己試用已授權的功能，可在啟用 `admin` 或 `admin-api` 後註冊個人試用頁。先在應用程式 Provider 的 `boot` 中用 `openrust_pennant::Feature::define_value("article-preview", serde_json::json!(false))?;` 定義布林特性。僅列出可由本人控制的選項，請勿放入計費或授權規則。

```rust
use crate::app::models::User;
use openrust_admin::{FeatureSwitches, PersonalFeatures};

impl PersonalFeatures for User {
    const SWITCHES: &'static [(&'static str, &'static str)] =
        &[("article-preview", "文章編輯器預覽")];
}

openrust_admin::register_page!(FeatureSwitches<User>);
```

使用 [Pennant 資料庫儲存](./pennant.md#installation)並執行遷移。授予角色 `admin.access` 和 `admin.pages.personal-features.view` 查看目前的值，另授予 `admin.pages.personal-features.submit` 操作。造訪 `/admin/personal-features` 試用或停用。還原時刪除本人的值，下次讀取重新執行應用程式規則。讀取可能儲存預設值。作用域取自登入模型，業務端應使用相同的模型作用域。功能開關不會安裝擴充套件或授予存取權。

## 從路由查找介面文件 {#api-catalog}

`admin.routes.view` 允許成員檢視應用的路由範本與 HTTP 方法。僅在 `APP_ENV=local` 下，另有 `admin.routes.inspect` 權限的成員才能檢視名稱及簡化的處理器與中介層識別碼。匿名路由可能沒有名稱。依方法、模組及路徑篩選後，可以複製 URI 範本。

在本機授予 `admin.docs.view` 後，成員可從對應路由開啟管理介面文件，檢視參數、請求內容、回應與錯誤定義。頁面與 [Artisan 匯出](#openapi) 使用相同的契約，依目前成員權限篩選操作。沒有對應契約的路由不顯示連結。下載目前版本的 `admin.json`，在獨立用戶端目錄執行頁面複製的命令產生 TypeScript 型別。使用不同帳號時重新下載，伺服器仍會逐次檢查權限及資料範圍。

## 在本機測試介面 {#api-console}

在本機環境同時授予 `admin.docs.view` 和 `admin.console.view`，進入「介面測試」。選擇資源和方法，開啟端點，按契約填寫路徑及查詢參數組成的 JSON 物件。例如請求 `GET /roles` 時可保留 `{}`。含 JSON 請求內容的介面另填本文。測試工具會檢查參數名稱、路徑區段、JSON 物件及必填鍵，業務規則由實際介面驗證。直接進入面板使用 `?tab=api-console`，目錄別名 `?tab=page-T05` 另需選單管理權限。

請求使用目前工作階段與同源管理介面。寫入前須確認，確認後會實際修改資料。送出前會重新檢查可用操作。回應與耗時留在目前頁面，複製範例只包含方法、路徑範本及適用的空本文。測試工具不接受任意 URL、請求標頭或檔案上傳。正式環境不開放測試工具。

## 匯出資源介面 {#openapi}

`./artisan admin:openapi > admin.json` 將已註冊資源、動作及 Web 工作階段介面匯出為 OpenAPI 3.1。未註冊業務資源時仍能取得工作階段與本人權限入口。

啟用設定後，先用 `GET /settings` 讀取目前帳號可見的[設定群組](#settings)。以網站為例，`GET /settings/website` 會回傳可寫入欄位的目前值、修訂號和還原範圍。向 `PATCH /settings/website` 提交完整的 `original`、讀取時的 `revision` 和只含變更項目的 `values`，並附上工作階段 Cookie 與 `X-CSRF-TOKEN`。成功回傳 204。遇到 409 時重新讀取並核對差異。要還原網站名稱，向 `POST /settings/website/reset/name` 提交最新的 `original` 和 `revision`。

匯出只包含已註冊設定群組支援的操作，個人權杖契約不含這些路徑。本機介面文件依目前帳號篩選。寫入需同時具備檢視與更新權限。獨立用戶端可以檢查 `x-required-abilities`，伺服器會在每次請求時重新授權。

收到 JSON 錯誤時，依 HTTP 狀態和 `ApiError.code` 決定下一步，用 `message` 提示使用者。選用的 `errors` 按欄位列出多則訊息。`errors?.["references.0.url"]?.[0]` 讀取子表第一列網址的首則錯誤。寫入發生版本衝突時，先重新整理並核對快照再提交。

先請求 `GET /session`，保留工作階段 Cookie，寫入請求將 `data.csrf_token` 放在 `X-CSRF-TOKEN`。宿主接管登入時依 `data.login` 進入宿主流程，匯出中不提供直接登入的 `POST /login`、`POST /login/code` 和 `POST /login/captcha`。否則依 `login_methods` 選擇已啟用的方式。登入後使用更新的 Cookie 和權杖，透過 `GET /me` 讀取本人權限，透過 `POST /logout` 登出，成功回傳 204。每次請求仍由伺服器授權。

用 `GET /menus` 讀取目前使用者的選單。移動單項時向 `PUT /menus` 提交兩個陣列，`original` 放原始列，`items` 放修改後的副本。兩組資源集合須一致，分別保留原順序和新順序。遇到 409 時重新載入再編輯。首層目錄為 `group`，後續目錄依序放入 `subgroups`。回應最外層的 `menu_depth` 是含首層在內的總層數上限。宿主設定 `admin.menu_depth` 預設為 4，可設為 2 至 32 的整數。調低前先移出過深的項目。

選單管理者可用 `GET /dashboard/pages` 和 `GET /dashboard/pages/{page}` 核對目錄。未接入的頁面 `target` 為空，存取目標路由時仍須重新驗證權限。

角色編輯器讀取 `GET /roles` 和 `GET /permissions`。更新或複製角色時，在 `original` 物件中傳入儲存前的 `name`、`code`、`description`、`abilities`。複製不含成員，遇到 409 先重新載入。清理失效權限的 `POST /roles/{role}/permissions/sync` 使用不同的快照，`original` 為原權限鍵陣列，同時傳入最新預覽中的角色名稱和失效子集 `inactive`。

私有附件先查 `GET /media/policy` 的副檔名與 KiB 上限，再透過 `POST /media` 的 multipart 欄位 `file` 上傳。用回傳的編號下載、檢視縮圖、裁切或產生暫時連結。保留簽章連結的原始查詢參數，存取時仍需登入和讀取權限。

刪除仍被引用的附件回傳 409，清理完成回傳 204。若回傳 202，`data.pending` 列出待清理編號。可透過 `GET /media/cleanup` 複核，再向 `POST /media/cleanup` 提交 `{"ids":[42]}` 重試，每批接受 1～100 個不同編號。

在前端專案中執行 `npx openapi-typescript@7.13.0 admin.json -o schema.d.ts`，安裝 `openapi-fetch@0.17.0`。已登入的同源頁面可以用產生的型別查詢文章。將 `baseUrl` 換成匯出檔中的 `servers[0].url`。

```ts
import createClient from 'openapi-fetch'
import type { paths } from './schema.js'

const client = createClient<paths>({ baseUrl: '/api/admin/v1', headers: { Accept: 'application/json' } })
const { data, error } = await client.GET('/articles', { params: { query: { page: 1, per_page: 20 } } })
```

### 管理自己的 OAuth 用戶端 {#passport-clients}

先完成 [Passport 用戶端設定](./passport.md#managing-clients)。啟用 `admin` 或 `admin-api` 後，在宿主註冊頁面，型別參數使用 Web 工作階段的實際使用者模型。

```rust
use crate::app::models::User;

openrust_admin::register_page!(openrust_admin::PassportClients<User>);
```

在後台設定中指定 `"passport_redirects": ["https://reader.example.com/callback"]`，只填寫受信任的完整 HTTPS 位址。空清單禁止登記。重新編譯、更新設定快取並重新啟動應用程式。授予成員 `admin.access` 和 `admin.pages.passport-clients.view` 即可查看本人未撤銷的用戶端、可申請的授權範圍及新權杖有效期限。需要登記和撤銷時，另授予 `admin.pages.passport-clients.submit`。

在預設介面開啟 `/admin/passport-clients`，登記公開用戶端時填寫名稱和與設定完全一致的回呼位址。使用授權碼和 PKCE，實際授權範圍由 Passport 和使用者同意決定。撤銷前核對編號，撤銷會使該用戶端的存取權杖和重新整理權杖失效，包括其他使用者授予該用戶端的權杖。頁面不顯示密鑰。

獨立用戶端讀取 `GET /session` 的 `data.profile_available`。僅為真時請求 `GET /me/profile`。以 `subject` 等其他欄位登入時，個人資料頁無法使用，仍可管理本人用戶端。

### 以個人權杖存取資源 {#resource-token}

使用[完整使用者套件](../getting-started/starter-kits.md#token-management-page)時，有後臺權限的成員可從右上角個人選單開啟「個人存取權杖」。後臺沿用宿主的 `user.api-tokens.index`、`user.api-tokens.store` 和 `user.api-tokens.destroy` 路由。僅 API 預設、缺少任一路由或未編入 Sanctum 整合時，不顯示此連結。獨立用戶端可從 `GET /session` 的 `data.host_methods.api_tokens` 讀取同站路徑。

先確認密碼，再選取允許的能力。新權杖僅在核發時顯示一次。撤銷後，權杖用戶端下次存取即失效，瀏覽器工作階段保持登入。後臺准入和宿主帳戶權限分別驗證，隱藏後臺入口不會撤銷網站權杖。

使用骨架使用者模型時，先執行 `./artisan install:api --without-migration-prompt`，核對產生的檔案，重新建置後執行 `./artisan migrate`。自訂模型請按安裝程式提示核對整合。瀏覽器請求設定 `credentials: "omit"`，避免自動帶上工作階段 Cookie。正式環境使用 HTTPS。

行動端或服務帳號可使用 [Sanctum 個人權杖](./sanctum.md)。宿主須已登記支援權杖的工作階段使用者模型並安裝權杖資料表。在要開放的資源宣告 `const BEARER: bool = true;`，重新編譯。預設關閉，既有工作階段位址和 CSRF 驗證保持不變。

執行 `./artisan admin:openapi --bearer > admin-token.json` 只匯出已開放資源。使用預設前綴時，向 `/api/admin/token/v1/articles` 傳送 `Authorization: Bearer <token>`，不要攜帶 Cookie。以能力前綴為 `article` 的資源為例，讀取清單需要帳號與權杖同時具備 `admin.access` 和 `article.view_any`。查看受保護的備註還需要雙方都允許 `article.fields.secret.read`。權杖不會擴大帳號權限或記錄範圍。

使用相同使用者模型的專用服務帳號，透過宿主管理權杖的簽發、有效期與撤銷。此入口不開放工作階段登入、帳號管理與背景佇列批次。非同步批次使用工作階段入口提交，避免權杖失效後任務繼續以帳號權限執行。

### 建立獨立編輯頁 {#independent-editor}

啟用部落格和論壇後，可以在純 API 模式下使用自己的編輯頁。用工作階段契約產生用戶端，先請求 `GET /session`。宿主接管登入時遵循傳回的登入位址。使用密碼登入時，讓瀏覽器保留同源 Cookie。登入成功後讀取新的 CSRF 權杖，每次寫入時傳送。同源瀏覽器可以透過來源資訊完成 [CSRF 驗證](../the-basics/csrf.md)，沒有可信來源資訊的用戶端必須提交權杖。

用作者工作階段請求 `GET /me` 和 `GET /menus`。有 `blog-articles` 選單和 `blog.article.create` 權限時顯示文章編輯器，有 `forum-topics` 選單和 `forum.topic.create` 權限時顯示主題編輯器。向對應資源提交 `title` 和 `content`，討論主題還需傳入 `kind: "discussion"`。依傳回的 ID 讀取已儲存的草稿。兩種編輯器都無需載入內建後台資源和介面 Schema。

遇到 422 時顯示欄位錯誤並保留輸入。作者失去權限後停止提交，重新核對工作階段和權限再開放操作。用 `POST /logout` 登出。其他管理員在自己的資源清單中無法讀取該作者的草稿。

### 比較兩個版本的介面契約 {#openapi-diff}

在兩個版本中使用相同的資源、前綴、登入方式和功能開關。分別用 `./artisan admin:openapi` 將輸出儲存為 `before/browser.json` 與 `after/browser.json`。已開放個人權杖時，再用 `--bearer` 分別匯出 `token.json`。兩次匯出都成功後才比較相同驗證方式的檔案。

在開發機或 CI 中安裝 [oasdiff 1.46.0](https://github.com/oasdiff/oasdiff/releases/tag/v1.46.0)，分別執行兩項檢查。

```sh
oasdiff breaking before/browser.json after/browser.json --fail-on ERR --format json
oasdiff diff before/browser.json after/browser.json --fail-on-diff --format json
```

用 `token.json` 取代兩處檔名即可檢查權杖介面。第一項遇到刪除介面、新增必填參數等破壞性變更時傳回非零。第二項只要偵測到差異就傳回非零，包括新增介面。保留兩份報告，另行檢視 `servers`、`x-ability` 與 `x-required-abilities`。只改權限或前綴也可能讓既有用戶端無法呼叫。確認變更後重新產生用戶端，並用實際角色驗證允許和拒絕的情況。

## 獨立用戶端 {#api}

預設前綴為 `/api/admin/v1`，其中 `/api` 跟隨主應用程式的 API 前綴。以下路徑皆相對於此前綴。用戶端傳送 `Accept: application/json`，保留工作階段 Cookie，寫入請求使用 JSON，並將目前的權杖放在 `X-CSRF-TOKEN` 標頭中。

第一方前端部署在同站的另一個子網域時，在 `bootstrap/app.rs` 啟用 `middleware.stateful_api()`，在 `SANCTUM_STATEFUL_DOMAINS` 填寫前端主機和連接埠。在 `config/cors.rs` 的 `allowed_origins` 精確列出含通訊協定的前端來源，啟用 `supports_credentials`，涵蓋 `sanctum/csrf-cookie` 與實際 API 前綴。僅在所有子網域均可信時共用 `SESSION_DOMAIN`。正式環境使用 HTTPS 和安全 Cookie。

每次 fetch 都傳入 `credentials: 'include'`。先請求 `GET /sanctum/csrf-cookie`，再讀取後台工作階段。登入時將 `XSRF-TOKEN` Cookie 做 URL 解碼後放入 `X-XSRF-TOKEN`。登入成功後改用新的 `data.csrf_token` 傳送 `X-CSRF-TOKEN` 寫入請求。捨棄舊權杖，寫入失敗時不要自動重送。

1. 請求 `GET /session`，讀取 `data.csrf_token`。若 `data.login` 有值，使用主應用程式的登入網址與驗證流程。
2. 預設向 `POST /login` 提交 `email` 和 `password`。登入後儲存新 Cookie，再次請求 `/session` 取得更新後的權杖與 `data.allowed`。
3. `GET /me` 傳回使用者編號與能力，`GET /menus` 傳回可見項目。`GET /roles` 與 `GET /roles/{role}/users` 分別需要角色管理和成員分配權限。
4. 請求 `POST /logout`，成功傳回 204。再次登入前重新取得工作階段。

例如，應用程式註冊文章資源後，獨立用戶端可直接呼叫 `GET /articles?page=1&per_page=20`。`GET /schemas/articles` 為介面提供欄位及操作資訊。未登入傳回 401，權限不足傳回 403，限定範圍內找不到記錄傳回 404，欄位驗證失敗傳回 422。參閱[身分驗證](../security/authentication.md)與[授權](../security/authorization.md)。
