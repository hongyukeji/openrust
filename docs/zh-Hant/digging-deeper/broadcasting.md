# 廣播

用 `BROADCAST_QUEUE_CONNECTION` 和 `BROADCAST_QUEUE` 指定廣播入列的預設連線和佇列。一般事件和型別化事件均可分別覆寫這兩個值。立即廣播不經過佇列。應用程式在 `booted` 回呼結束後驗證預設廣播連線與佇列設定。明確提供的 `broadcasting` 設定區段與其中的 `connections` 對應必須為物件。設定無效時會回傳 `StartupError::Broadcast`。

原生廣播佇列任務名稱為 `broadcast.deliver.v1`。Worker 顯示事件型別，匿名廣播則顯示廣播名稱。最多嘗試三次，兩次重試分別等待 1 秒和 5 秒。Reverb 傳回 HTTP 4xx 時停止重試，408、409 和 429 除外。

Reverb 每批最多發佈到 100 個頻道，逐批簽章。只有 HTTP 2xx 表示成功。遇到重新導向或其他錯誤時停止傳送後續批次。佇列重試從第一批重新開始，消費者應能處理重複投遞。

## 廣播連線

透過 `BROADCAST_CONNECTION` 選擇 `config/broadcasting.rs` 中的連線。預設 `null` 連線捨棄投遞。`log` 驅動程式將頻道名稱、事件名稱、酬載及來源通訊端寫入應用程式記錄。

使用型別化設定時，透過 `serde_json::to_value` 序列化 `openrust::config::broadcasting::Broadcasting::from_env(env)`。預設連線 `discard` 與骨架的 `null` 一樣捨棄投遞。用 `add_connection` 註冊 `Reverb::new(app_id, key, secret).endpoint(origin)`。端點只接受 HTTP 或 HTTPS 來源位址；逾時預設 10 秒，必須為正值。代理帶路徑時使用 `options`，不要同時設定 `endpoint`。

Provider 或 `booted` 回呼可以解析 `BroadcastManager`，在首次解析連線前用 `extend` 註冊驅動名稱及建構函式。管理程式將所選連線的設定傳給該建構函式。驅動程式實作 `Broadcaster`，負責投遞事件及產生授權回應。

## 頻道授權

透過 `Routing::channels` 註冊型別化私人頻道處理器。框架在 Web 中介層群組註冊 POST `/broadcasting/auth`，啟用防止請求偽造及作用域模型繫結。授權回應使用 `Cache-Control: no-store, private`。現有使用 `Broadcast::channel` 與 `with_broadcasting` 的應用程式保留 GET 和 POST 授權路由。

Reverb 在呼叫授權回呼前檢查 `socket_id`。它由兩組非空 ASCII 數字和中間的一個點組成，總長不超過 200 位元組。連線 ID 格式錯誤或私有、線上頻道名稱為空時回傳 400。公開頻道和 `private-encrypted-` 頻道不允許在此授權，回傳 403。讀取請求本文失敗時保留原始 HTTP 狀態碼。

型別化註冊函式接收 `&mut Channels`，可註冊 `channels.private("default-channel", || async { true })` 或接收 `Params<T>` 的非同步處理器。仍使用預設驗證守衛。

需要自訂授權網址時，建立 `Channels` 並註冊處理器，直接傳給 `router.post("/channels/auth", channels).scope_bindings()`。將路由放入適用的中介層群組，其頻道註冊表僅作用於該路由的授權請求。

頻道處理器也可接收 `Inject<T>`，從目前應用程式容器解析服務，並可與 `Params<T>` 搭配使用。

使用 `Section<T>` 在頻道處理器中讀取型別化設定區段，可與 `Params<T>` 和 `Inject<T>` 搭配。

透過 HTTP 授權時，處理器也可接收 `Request` 讀取標頭以及透過 `route`、`route_as` 讀取頻道參數，或接收 `Json<T>` 解碼訂閱請求本文。本文擷取器須放在其他參數之後。

使用 `Session` 讀寫目前會話，使用 `Authenticated<U>` 取得已驗證的使用者模型，使用 `Auth<U>` 執行型別化驗證操作。實作 `FromRequestParts` 的自訂擷取器可讀取請求中繼資料，`Query<T>` 可讀取型別化查詢輸入。

頻道處理器也可接收 `EmailVerification<U>` 執行型別化電子郵件驗證操作。啟用 Inertia feature 及對應中介層後，可接收 `Inertia`。

頻道參數指向記錄時，可使用路由模型透過 `Bound<T>` 或 `request.model::<T>("room").await` 載入記錄。兩者共用目前授權的模型查詢結果。自訂 `FromRequest` 擷取器也可放在末尾讀取本文，參數總數與 HTTP 路由處理器一樣最多為 16 個。

私人頻道處理器可回傳 `bool` 或 `openrust::Result<bool>`。回傳 `false` 會拒絕訂閱，應用錯誤保留 HTTP 狀態及例外處理。

`Channels::presence` 接收回傳 `Option<Member>` 或 `openrust::Result<Option<Member>>` 的非同步處理器。使用 `Member::new(id, info)` 建立成員，識別碼使用目前驗證身分，資訊僅包含需要向其他訂閱者公開的內容。回傳 `None` 拒絕訂閱。

在頻道註冊函式中呼叫 `channels.via("reverb")` 選擇訂閱授權使用的廣播連線。未設定時使用設定中的預設廣播連線。

私人頻道和在線頻道可獨立註冊同名模式。驅動程式使用 `authorize_request_for_kind` 選擇對應的授權規則。

型別化頻道模式由非空的點分隔段組成，參數占據完整的一段，例如 `orders.{id}`。無效段、重複參數名稱或相同頻道型別的重複模式會導致註冊失敗。

`orders.{id}` 等規則接收已驗證的使用者及命名參數。允許私人訂閱時回傳 `ChannelAuthorization::Allowed`，公開在線成員資料時回傳 `ChannelAuthorization::Presence(data)`。用 `channel_with_options` 指定守衛的查找順序。執行 `artisan channel:list` 查看已註冊的規則。

對於 `orders.{order}`，使用 `channel_with_bindings` 和 `ChannelBindings::default().model::<Order>("order")` 宣告模型參數。實作 `ChannelHandler::join_bound`，透過 `models.get::<Order>("order")` 取得模型。查詢使用模型的路由鍵，支援 slug 等自訂鍵。隱式模型缺失時回傳 HTTP 403。同名的 `Router::bind` 或 `Router::model` 顯式綁定優先，找不到時回傳 HTTP 404。各頻道模型分別解析。

重疊規則依註冊順序執行，使用首個符合規則指定的守衛。回傳 `ChannelAuthorization::Abstain` 繼續嘗試下一條規則，回傳 `Denied` 則立即拒絕。

## 定義廣播事件

實作 `ShouldBroadcast`，在 Provider 中呼叫 `Dispatcher::register_broadcast::<E>()` 註冊編譯後的型別。一般事件分派隨後將投遞送入佇列。實作 `ShouldBroadcastNow` 的事件使用 `register_broadcast_now::<E>()` 註冊，分派時同步投遞。

`broadcast_on` 選擇公開、私人或在線頻道。`broadcast_as` 和 `broadcast_with` 自訂名稱及酬載。預設使用事件名稱和 `broadcast_data` 明確回傳的欄位。`broadcast_when` 回傳 false 時跳過投遞。佇列儲存序列化後的投遞資料。

實作 `ShouldDispatchAfterCommit` 並透過 `Dispatcher::mark_after_commit::<E>()` 標記事件後，進行中交易內的事件將延後至提交後分派。佇列廣播也遵循 `broadcast_after_commit` 和佇列連線的 `after_commit`。使用 `EventContext::to_others(&request)` 將請求的 `X-Socket-ID` 傳給驅動程式，供驅動程式排除來源連線。

## 傳送匿名廣播 {#anonymous-broadcasting}

使用 `Broadcast::on("news")`、`Broadcast::private("orders.42")` 或 `Broadcast::presence("rooms.42")` 建立匿名廣播。`Broadcast::on` 也接受頻道清單。透過 `r#as` 設定傳送名稱，透過 `with` 設定 JSON 資料，透過 `via` 選擇廣播連線。預設傳送名稱為 `AnonymousEvent`。

等待 `send()` 執行一般佇列投遞，或等待 `send_now()` 同步傳送。請求包含 `X-Socket-ID` 時，`to_others(&request)` 會排除來源通訊端。預設接收對象包含來源通訊端。

## 唯一佇列廣播 {#unique-broadcasts}

實作 `contracts::broadcasting::ShouldBeUnique` 後，用 `Dispatcher::register_unique_broadcast::<E>()` 註冊。唯一性由事件的 Rust 型別和 `unique_id()` 共同決定。用 `unique_for()` 設定鎖定期限秒數，用 `unique_via()` 選擇具名快取儲存區。預設 ID 為空，鎖定無到期時間並使用預設快取儲存區。

鎖定已被持有時，佇列派送 `UniqueJobSkipped`。重試期間維持鎖定，工作成功或永久失敗後釋放。同步廣播無需唯一鎖定。顯式 Rust 交易中的唯一佇列投遞在提交時取得鎖定，交易回復會捨棄待投遞工作。交易進行期間，唯一投遞若明確指定 `broadcast_after_commit() == Some(false)`，會回傳設定錯誤。

內建連線為 `null` 和 `log`。啟用 [Reverb 擴充套件](../packages/reverb.md) 後可使用相容 Pusher 的傳輸。

## 使用者認證路由

`Broadcast::user_routes(group, connection)` 註冊 GET、POST `/broadcasting/user-auth`，使用 web 中介軟體群組並豁免 CSRF。預設路由群組或連線傳入 `None`。

用 `Broadcast::resolve_authenticated_user_using` 註冊讀取目前請求的回呼。已認證使用者傳回包含非空字串 `id` 的 JSON 物件，訪客傳回無使用者。使用者認證和頻道授權分別處理，具名連線使用各自的簽署憑證。

在 pusher-js 中將 `userAuthentication.endpoint` 設為 `/broadcasting/user-auth`，然後呼叫 `pusher.signin()`。透過 Echo 使用時，從 `echo.connector.pusher` 取得用戶端。Reverb 按目前通訊端 ID 和原始 JSON 字串驗章，用戶端重新連線後會再次登入。使用 `pusher.user.bind(event, callback)` 接收指定使用者的事件，伺服器可透過簽章 HTTP 請求向 `#server-to-user-<id>` 投遞。每個通訊端只能訂閱自己已認證使用者的頻道，同一流程也支援 Redis 擴充。
