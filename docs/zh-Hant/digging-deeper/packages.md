# 擴充套件開發

## 安裝與服務提供者

將擴充套件新增為 Cargo 相依套件。OpenRust 按目前目標與特性探索已宣告的套件。需要明確裝配時，將 Provider 加入 `bootstrap/providers.rs`。

在同步 `config(&self, config, env)` 提供啟動預設設定，在非同步 `register` 繫結服務。`merge_startup_config(config, defaults, key)` 保留應用同名頂層鍵，`replace_startup_config_recursively(config, defaults, key)` 也保留巢狀鍵和陣列索引。預設值須為 JSON 物件或陣列。命中設定快取時跳過同步設定鈎子。 服務由延遲 Provider 提供時，把啟動預設值交給一般 Provider。

## 管理官方擴充套件 {#managing-official-extensions}

在應用程式的原始碼目錄執行 `./artisan install:list`，比對 Cargo 預設特性與目前的執行檔。清單變更會在重新編譯並重新啟動常駐程序後生效。

```sh
./artisan install:sms --dry-run
./artisan install:sms --no-interaction
./artisan uninstall:sms --dry-run
./artisan uninstall:sms --offline --no-interaction
```

執行停用前，先停止所有應用程式副本、排程器、工作派送端與 Worker，再用 `--offline` 確認。業務工作也可能間接呼叫繪製或編解碼擴充套件。應用程式曾使用其他佇列連線時，用可重複的 `--queue-connection=<名稱>` 補齊，包括業務程式碼或 Horizon Supervisor 明確選用的連線。檢查涵蓋資料庫佇列表和單節點 Redis 的佇列鍵。若仍有工作、可重試的失敗紀錄或無法核對的後端，命令會拒絕停用。請先用原建置處理工作再重試。選入核對範圍的 Redis 叢集和其他未支援的後端會被拒絕。重新編譯並核對執行設定後，再恢復部署。

部署停機前還需核對外部服務上的工作。例如在閘道執行時等待上游 AI 批次工作完成並取回結果。本機佇列檢查無法確認這類外部工作的狀態。

安裝器會在隔離原始碼中預先檢查 Cargo 變更。若相依衝突或編譯失敗，原清單會保留。停用後會保留設定、業務程式碼、已發佈資源、遷移紀錄及資料。使用相同的安裝命令即可原地重裝。完成建置後仍可依套件文件執行必要設定。預覽不會修改原始碼。命令不提供清除資料的選項。

## 套件自動探索 {#package-discovery}

擴充套件透過 Cargo 資訊清單宣告探索資訊，並匯出 `package_providers() -> Vec<Box<dyn openrust::support::ServiceProvider>>`。下例也匯出一個型別化的 Rust 別名。

選用相依套件會在啟用對應 feature 時加入編譯清單。核對兩種建置時，分別執行 `package:discover` 和 `vendor:publish --tag=<tag>`。兩個命令都使用目前執行檔連結的套件 Provider。

```toml
[package.metadata.openrust.discovery]
version = 1
providers = true
aliases = { ExampleFacade = "facades::Example" }
```

OpenRust 應用程式在 `build.rs` 呼叫 `openrust_package_discovery::generate()`，透過 `with_packages` 裝配產生的清單。Provider 工廠和別名都會編譯。部署後的執行檔可直接使用已連結的清單啟動。

`bootstrap/packages.rs` 透過 `manifest()` 提供編譯後的套件清單，應用入口呼叫 `.with_packages(super::packages::manifest())`。應用程式自身的 Provider 仍在 `bootstrap/providers.rs` 登記；無需編輯產生的檔案或手動列出自動發現的套件。 編譯後的 Rust 別名透過 `crate::bootstrap::packages::package_aliases` 存取，可用項目隨啟用的 feature 與套件發現排除規則變化。

在應用程式的 `[package.metadata.openrust.discovery]` 下設定 `version = 1` 和 `dont-discover = ["example-package"]`。`["*"]` 停用所有自動探索。套件也可宣告要排除的套件名稱。排除清單中的套件仍可明確註冊 Provider。

HTTP 和 Artisan 啟動時直接使用已連結的清單。要檢查目前建置包含哪些套件，執行 `./artisan package:discover` 列出套件名稱，並將清單匯出至 `bootstrap/cache/packages.json`。用 `APP_PACKAGES_CACHE` 指定其他匯出路徑。執行 `./artisan clear-compiled` 可清除匯出檔案。相依套件、特性或排除規則變更後需重新編譯應用程式。

應用程式解析環境後，`get_cached_packages_path()` 回傳匯出路徑。延遲服務提供者的目錄隨執行檔連結。

## 資源

在 Provider 的 `boot` 中向應用程式註冊資源。

| 方法 | 資源 |
| --- | --- |
| `load_routes_from` | 使用 `Route` 宣告路由的編譯型函式。應用程式先註冊自己的路由，再註冊套件路由。 |
| `load_views_from` | 檢視目錄和命名空間。使用預設檢視根目錄時，`probe::welcome` 優先讀取應用程式的 `resources/views/vendor/probe/welcome.html`，缺少時讀取套件檢視。 |
| `load_translations_from` | 翻譯目錄和命名空間。`lang/vendor/probe/en/messages.json` 可覆寫 `probe::messages.title` 的英文內容，其餘鍵繼續回退至套件翻譯。 |
| `load_json_translations_from` | 匿名 JSON 翻譯目錄。應用程式對應語言的 JSON 可覆寫套件內同名翻譯。 |
| `load_view_components_as` | 為編譯型元件登記前綴與別名。例如前綴 `probe` 和別名 `badge` 會渲染為 `<x-probe-badge />`。套件的 `views/components` 中的匿名元件可透過 `<x-probe::badge />` 使用。 |
| `load_migrations_from` | 靜態的編譯型 `MigrationEntry` 切片。Artisan 使用應用程式的遷移紀錄執行和回復套件遷移。 |
| `commands` | 使用 `Artisan` 註冊命令的編譯型函式，由主控台核心啟動時呼叫。 |

透過啟動時載入的 Provider 註冊套件 HTTP 路由，確保路由組裝時能夠讀取。部署時隨應用程式散佈檢視和翻譯檔，並將發佈後的目錄傳給 Provider。可執行的宿主與 Provider 請見[獨立 crate 範例](https://github.com/hongyukeji/openrust/tree/master/vendor/openrust-framework/tests/fixtures/package)。

### 編譯嵌入的套件資源 {#compiled-package-assets}

組裝應用程式路由時註冊靜態資源目錄。巨集會從該 crate 的 Cargo 資訊清單所在目錄解析相對路徑。

```rust
use openrust::foundation::configuration::Routing;

let routing = Routing::default().assets("theme", openrust::embed!("resources/assets"));
```

檔案透過 GET 和 HEAD 在 `/vendor/theme/<path>` 提供。明確註冊的應用程式路由優先；未配對路由時，`public/vendor/theme/<path>` 下的同名檔案可以覆蓋套件檔案。再次註冊相同命名空間會取代其目錄。

嵌入資源回應包含 ETag。[資源 URL](../the-basics/urls.md#package-asset-urls) 的版本相符後啟用 immutable 快取。啟用 `APP_DEBUG=true` 時，只要原目錄存在，修改即可生效。執行時找不到原目錄的產物會使用編譯嵌入的檔案。

## 發佈資源

嵌入檔案使用 `publishes`，目標路徑相對於應用程式根目錄。本機檔案或目錄使用 `publishes_paths`，目標支援應用程式內相對路徑及明確設定的絕對路徑，例如 `app.lang_path("vendor/package")`。執行 `./artisan vendor:publish` 後，輸入文字即可篩選 Provider、標籤或全部資源。用 ↑ 和 ↓ 移動，Enter 確認，Esc 取消。也可用 `--provider`、`--tag` 或 `--all` 直接選取。發佈目錄時保留檔案的相對路徑。預設保留既有檔案，`--force` 覆寫既有檔案，`--existing` 只更新已存在的檔案。

可組合 `--provider` 與一個或多個 `--tag`，依來源路徑篩選資源。`--all` 跨 Provider 與標籤發佈。`--existing` 和 `--force` 同時使用時也只更新已存在的檔案。相對來源路徑從應用程式根目錄解析，安裝在其他位置的套件可明確提供絕對來源路徑。應用程式內的來源路徑和目的路徑均拒絕符號連結，遷移檔名查找也遵守此規則。
