# 請求生命週期

Tokio 入口將 `app::configure().try_create()` 交給 `openrust::foundation::run_application`。框架先選擇執行入口，再建立應用程式。沒有參數時呼叫 `Application::start()` 執行 HTTP，第一個參數為 `artisan` 時呼叫 [`Application::handle_command`](../digging-deeper/artisan.md)。

在 `bootstrap/app.rs` 中，`app::configure()` 從 `Application::configure()` 建立 `openrust::foundation::ApplicationBuilder`。透過 `app::create()` 直接取得應用程式，或用 `try_create()` 將組裝錯誤傳回程序入口。獨立宿主可用 `Application::configure_at(base_path)` 指定根目錄。引導時載入環境和設定，執行所有一般 Provider 的 `register`，再執行各 Provider 的 `boot`，接著註冊共用路由。程序的環境變數優先於環境檔案。

程序環境中的絕對路徑 `APP_BASE_PATH` 優先。未設定時，原始碼建置使用建置時記錄的應用程式 crate 目錄，`cargo run --release` 也採用這項規則。啟用 `standalone` 特性的建置使用可執行檔所在目錄。HTTP 和 Artisan 都從選定的應用程式根目錄讀取 `.env`，啟動時的工作目錄不影響選擇。

使用 `cargo build --release --locked --features standalone` 建置，將 `target/release/main`（Windows 上為 `target/release/main.exe`）與 `resources/views/welcome.blade.html` 一併放入發佈目錄，保留檢視檔案的相對路徑，即可整體搬移。二進位檔與應用程式分開部署時，將 `APP_BASE_PATH` 設為應用程式根目錄的絕對路徑。部署靜態資源時，依原相對路徑保留 `public/`。使用預設公開磁碟掛載時，將要公開的儲存檔案放在 `storage/app/public/` 或設定的目錄中。

HTTP Kernel 建立時套用中介軟體設定，引導後解析路由中介軟體堆疊，完成後才繫結監聽連接埠。Console Kernel 引導同一個應用程式，接著註冊命令。

HTTP 核心執行[中介軟體](../the-basics/middleware.md)，並透過框架[路由器](../the-basics/routing.md)分派請求。名為 `home` 的路由透過 `HomeController::index` 處理 `GET /`。可透過 `APP_HOME_URL` 設定 `app.home_url`，目標支援有效的路徑或絕對 HTTP(S) URL，原請求的查詢字串會附加在目標已有查詢參數之後、片段之前。`APP_HOME_URL` 預設為空字串。未設定、留空、目標無效或會導回目前頁面時，`HomeController::welcome` 會在 `/` 直接呈現 `resources/views/welcome.blade.html`。Blade 檢視透過 `config()` 讀取應用程式名稱和版本，透過 `app()->currentLocale()` 讀取目前應用程式語言。修改範本後，下次請求即可看到結果。

`bootstrap/mod.rs` 使用 `openrust::application_defaults!(crate)` 登記原始碼根目錄、設定載入、套件和服務提供者、服務探索和資料填充。`Application::configure()` 自動套用這些預設值。獨立宿主用 `configure_at(path)` 自行組裝。`bootstrap/app.rs` 直接用 `openrust::db::migrations!(fn migrations = "database/migrations");` 宣告遷移清單。

預設應用程式透過 `bootstrap/app.rs` 的 `with_routing(|routing, _| { … })` 宣告 Web 路由、API 路由、廣播頻道及健康路徑。Web 路由使用[預設 Web 中介軟體群組](../the-basics/middleware.md)。Provider 註冊後，應用程式自動探索已編譯模組中的 `#[command]` 和 `#[schedule::tasks]`。預設的 `routes/channels.rs` 為已驗證的使用者宣告 `default-channel` 私有頻道。廣播服務仍需設定驅動程式，gRPC 按需安裝。應用程式引導完成後，`/up` 處理器傳回 `200 OK`。


路由或中介軟體傳回 HTTP 錯誤時，核心套用 `bootstrap/app.rs` 中宣告的[例外轉譯策略](../the-basics/errors.md#將例外轉譯為-json)。

延遲 Provider 在首次解析服務時載入。Console Kernel 在註冊命令前載入所有剩餘延遲 Provider；HTTP Kernel 保留未使用項目。執行順序及非同步解析見[延遲服務提供者](providers.md#延遲服務提供者)。

## 啟動設定與服務初始化

同步的 `create()` 和 `try_create()` 在呼叫執行緒選擇環境並定稿啟動設定。Artisan 程序會在建立應用前讀取 `--env`。套件預設設定放在 `ServiceProvider::config` 中。未使用設定快取時，依 Provider 順序執行鈎子，使用 `merge_startup_config` 保留應用覆寫。命中設定快取時直接使用已定稿的值。

`with_auth`、`with_routing` 和 `with_middleware` 依宣告順序讀取這份設定。它們在應用跨執行緒共享前執行完畢，可以捕獲 `Rc`。I/O 和服務繫結初始化放在非同步 `register` 和 `boot` 中。這兩個鈎子修改執行期設定時，啟動回呼不會再次執行。嵌入式宿主需要指定環境時，請先選擇環境再建立應用。

## 使用 Axum 承載應用程式 {#serve-with-axum}

透過 `Application::into_router()` 將 OpenRust 應用程式交給自建的 Axum 監聽器。第一個請求完成 HTTP 核心啟動。如需在監聽前取得 Provider 或設定錯誤，可在轉換前呼叫 `app.boot().await`。HTTP 核心會執行應用程式路由和中介軟體。監聽器、連線逾時和關閉由你的伺服器管理。

啟動失敗時，已設定的健康檢查端點會對 GET 和 HEAD 傳回 503，其他請求傳回 500。伺服器日誌會記錄啟動錯誤。Artisan 啟動時若生命週期回呼失敗，命令會在標準錯誤中回報原始原因。回呼發生 panic 時會一併顯示可取得的原始碼位置。

```rust
let listener = tokio::net::TcpListener::bind("127.0.0.1:8080").await?;
axum::serve(listener, app.into_router()).await?;
```

## 請求完成事件 {#request-handled}

中介軟體執行結束或例外渲染為回應後，HTTP Kernel 在目前應用程式作用域派發 `openrust::foundation::http::events::RequestHandled`。使用既有 `Event::listen` 或 `Event::listen_class` 監聽 `OpenRust\Foundation\Http\Events\RequestHandled`。事件提供 `request`、`response` 中繼資料快照（`RequestParts` / `ResponseParts`）、獨立的 `attributes` 屬性映射、`route_name` 及單調時鐘計量的 `duration: Duration`。建立事件不讀取或緩衝本文，串流回應保持串流；事件表示回應產生完成，不表示下載傳送完成。請求在產生回應前被取消時不派發。

`RequestHandled.request_started_at` 為請求開始時的 Unix 毫秒時間（`i64`），在中介層與錯誤渲染前擷取。`duration` 繼續以單調時鐘計算；統計視窗應直接使用開始時間判斷。

`RequestHandled.response_content` 僅共用 JSON／文字建構或 `Response::set_content` 已緩衝的位元組，`Response::get_content` 可讀取這些已知內容。不透明本文與串流回傳 `None`；觀察事件不會讀取或緩衝串流。
