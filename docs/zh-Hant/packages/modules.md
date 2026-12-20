# 模組化開發

把獨立業務放在 `modules/<name>/`，讓每個套件維護自己的資源與遷移。[CMS](cms.md)、[部落格](blog.md)和[論壇](forum.md)可單獨啟用或組合使用。它們帶入 `admin-api`。若要使用內建介面，請另行啟用 [Admin](admin.md#installation)。

## 啟用與授權 {#installation}

在已設定應用程式金鑰和資料庫的應用程式根目錄執行。以下範例將部落格、論壇與介面加入預設建置。只需要一個模組時僅執行相應安裝命令。Windows 使用 `.\artisan.bat`。

```sh
./artisan install:admin
./artisan install:blog
./artisan install:forum
cargo build --locked
./artisan module:list
./artisan migrate
./artisan admin:user --create
cargo run --locked
```

已有帳號可將建立命令換成 `./artisan admin:user 42`，以實際使用者編號取代 42。該命令會更新共用管理員角色。以同一帳號登入後造訪 `/admin/blog-articles`、`/admin/forum-topics`，新增記錄並透過[工作階段 API](admin.md#api) 讀取。管理介面預設以 `/api/admin/v1` 開頭。為其他角色按資源分配最低必要權限。

暫時試用可執行 `cargo run --locked --features admin,blog,forum`。請確保遷移、授權與啟動啟用了同一組功能。直接使用 `./artisan` 時，在根 `Cargo.toml` 的 `[features].default` 中保留所需特性與既有功能。

## 建立模組 {#create}

以本機模組 Catalog 為例。產生器建立 `modules/catalog/`，在根清單登記選用依賴 `module-catalog` 和特性 `catalog`。模組套件已宣告 `openrust-admin`，在 Rust 中匯入 `openrust_admin`。

```sh
./artisan make:module Catalog
cargo tree --features catalog
./artisan module:enable Catalog --dry-run
./artisan module:install Catalog
cargo build --locked
./artisan module:list
```

`cargo tree` 更新鎖定檔。去掉 `--dry-run` 的 `module:enable` 與 `module:install` 都會預檢後啟用本機模組，任選其一。用 `module:list` 比較清單和目前二進位檔。每次變更都要重新編譯並重啟常駐程序。

## 探索、遷移與填充 {#providers}

`src/lib.rs` 匯出 `package_providers()`。在 `src/providers/mod.rs` 依部落格的寫法登記遷移。每個檔案提供上層模組可見的 `Definition`。依檔名排序，使用獨立的時間戳、資料表名稱和模組前綴。產生的 `build.rs` 追蹤目錄，增刪檔案後重新編譯。

```rust
openrust::db::migrations!(fn migrations = "database/migrations", prefix = "modules/blog");
```

首次先執行全域 `./artisan migrate`。在原始碼宿主中，`./artisan module:migrate Catalog` 僅執行已登記在 `modules/catalog/database/migrations/` 下的遷移。`./artisan module:seed Catalog` 需要套件中定義 `#[openrust::database::seeder(default)]` 函式。

## 模型、控制器與服務 {#code}

```sh
./artisan make:model Product --module=Catalog
./artisan make:controller ProductController --module=Catalog
```

命令分別寫入 `src/models` 和 `src/http/controllers`。模組控制器不能同時產生宿主關聯模型或請求。新模組在 `src/lib.rs` 中宣告子模組，已有模組將宣告併入原有檔案。

```rust
pub mod models { pub mod product; }
pub mod http { pub mod controllers { pub mod product_controller; } }
```

產生的模型只含 `id`。補齊欄位、可寫清單和遷移。編譯後用 `./artisan model:show Product --module=Catalog --json` 核對資料表名稱。依論壇的回覆路由組織控制器，將跨記錄業務放在 `src/services/`，例如部落格的 `reviews::publish_due`。

## 路由、設定與資源 {#resources}

依照 `modules/blog/src/providers/mod.rs` 的順序接入應用程式。

1. 在 `config` 中透過 `merge_startup_config` 合併模組設定，使用獨立鍵名。在 `register` 中透過 `app.register_services` 登記 `routing().web(...)` 與依設定啟用的 `routing().api(...)`。為訪客單獨限定可見資料。

2. 用 `views().namespace("blog", openrust::embed!("resources/views"))` 登記內嵌範本。在 `boot` 中透過 `publishes` 發布指定設定檔，以 `load_bundled_translations_from` 載入 `lang/<locale>/admin.json`。資源的 `TRANSLATIONS` 對應 `blog::admin.articles`。修改內嵌檔案後重新編譯。

## 後台整合與跨模組協作 {#admin}

遷移後執行 `./artisan make:admin-resource Product --module=Catalog --generate` [產生資源](admin.md#generate)。手寫時只登記一次 `register_resource!`。參照 `modules/blog/src/admin/resources/articles.rs` 設定唯一的 `PATH`、`ABILITY`、名稱與欄位。在 `scope` 限定資料範圍，透過 `creating` 從工作階段取得歸屬。列舉選項和篩選見 `modules/forum/src/admin/resources/topics.rs`。檢查可寫欄位與[寫入掛鉤](admin.md#write-hooks)，授權後以兩個帳號核對增刪改查與越權拒絕。

模組之間透過公開型別與服務協作。若直接[重用另一模組的資源](admin.md#cross-module-select)，明確宣告套件依賴，在宿主同時啟用兩個模組並檢查權限。選用整合放在組合方，避免互相依賴。

若只需在另一個模組完成寫入後重新整理本機狀態，訂閱[資源變更事件](admin.md#write-hooks)。只依賴 Admin 的事件型別，依路徑篩選。未啟用發布方時不會收到相關事件。

## 停用與恢復 {#disable}

用 `./artisan module:disable Catalog --dry-run` 檢查依賴。先停止生產者、排程器，處理完積壓和執行中的工作，停止所有副本及 Worker，再執行 `./artisan module:disable Catalog --offline`。保留原始碼與資料表。重新啟用後核對已存資料。每次切換都要重新編譯、重啟並檢查 `module:list`。
