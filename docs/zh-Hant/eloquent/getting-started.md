# Eloquent 入門

## 產生模型類別

執行 `./artisan make:model Flight` 產生 `app/models/flight.rs`。在 `app/models/mod.rs` 宣告 `mod flight;`，並在 `app/mod.rs` 匯出 `models` 模組後重新建置。使用 `--force` 可覆寫產生的檔案。Rust 模型在 `ModelMetadata` 宣告資料表，每個實例持有一個 `ModelState`。

```rust
use openrust::database::eloquent::{Model, ModelMetadata, ModelState};

pub struct Flight(ModelState);

impl Model for Flight {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static METADATA: ModelMetadata = ModelMetadata::new("flights")
            .fillable(&["name", "active"])
            .soft_deletes("deleted_at");
        &METADATA
    }

    fn from_state(state: ModelState) -> Self {
        Self(state)
    }

    fn state(&self) -> &ModelState {
        &self.0
    }

    fn state_mut(&mut self) -> &mut ModelState {
        &mut self.0
    }
}
```

`get_fillable()` 和 `get_guarded()` 回傳模型宣告的大量賦值名單。`Model::is_unguarded()` 查詢目前略過保護的作用域；`Model::unguarded(future)` 在完成、失敗或取消時恢復保護，不影響其他任務。`get_deleted_at_column()` 回傳設定的軟刪除欄位 `Option<&str>`，未啟用軟刪除時為 `None`。

## 模型慣例

預設主鍵為遞增的 `id`，並維護 `created_at` 和 `updated_at`。在 `ModelMetadata` 中透過 `primary_key`、`incrementing`、`timestamps` 或 `connection` 設定模型。使用 `fillable` 宣告可批次賦值的欄位。

### UUID 與 ULID 主鍵 {#uuid-and-ulid-keys}

使用 `UniqueId::Uuid` 產生 UUIDv7，或使用 `UniqueId::Ulid` 產生小寫 ULID。預設產生主鍵，並將其視為非自動遞增字串。使用 `unique_ids` 指定產生欄位。插入時，Eloquent 在 `Saving` 之後、`Creating` 之前填入空值，保留已提供的非空值。複製時排除這些欄位，新記錄插入時重新產生識別碼。這些欄位的路由模型繫結遇到格式錯誤會回傳 404。

```rust
use openrust::database::eloquent::{ModelMetadata, UniqueId};

static TICKET: ModelMetadata = ModelMetadata::new("tickets")
    .unique_id(UniqueId::Uuid)
    .unique_ids(&["id", "reference"]);
```

### 寫入後重新整理屬性 {#refreshing-attributes-after-writes}

透過 `ModelMetadata::refreshes` 宣告由資料庫管理的欄位。插入或實際更新後，Eloquent 從寫入連線讀取這些欄位，再呼叫 `Created` 或 `Updated` 監聽器。顯式交易在同一交易內回讀。複製模型時排除這些欄位，由資料庫為新列計算值。

```rust
use openrust::database::eloquent::ModelMetadata;

static ARTICLE: ModelMetadata = ModelMetadata::new("articles")
    .fillable(&["title"])
    .refreshes(&["title_length"]);
```

## 宣告型別化模型欄位 {#declared-model-fields}

使用 `#[model]` 宣告資料庫欄位和關聯欄位的 Rust 型別。預設資料表名稱採複數蛇形命名，可透過 `table` 指定。`#[column("...")]` 用於重新命名欄位，`#[key]` 用於標註自訂主鍵。回傳宣告式模型的查詢應選取所有已宣告欄位，缺少欄位或型別不符會回傳查詢錯誤。

宣告式模型預設按欄名讀取模型資料表或目前別名中的宣告欄位。遷移新增未宣告的欄位時，已預備的 PostgreSQL 模型查詢仍傳回相同結構。若要在模型屬性中讀取額外欄位，請明確選取該欄位。

```rust
use openrust::database::DatabaseResult;
use openrust::model::{HasMany, model};

#[model]
struct Author {
    id: i64,
    #[has_many]
    posts: HasMany<Post>,
}

#[model]
struct Post {
    id: i64,
    author_id: i64,
    score: Option<i64>,
}

async fn author_scores(id: i64) -> DatabaseResult<(u64, i64)> {
    let author = Author::query()
        .with_count(Author::posts)
        .with_sum(Author::posts, Post::score)
        .find_or_fail(id)
        .await?;
    Ok((author.posts.count(), author.posts.sum(Post::score)))
}
```

將關聯方法傳給 `with` 或 `with_count`，從同名欄位讀取結果。關聯可能尚未載入時，可先呼叫 `is_loaded` 或 `try_loaded`。讀取彙總結果無須載入關聯記錄。已載入模型的純量欄位可直接修改，再呼叫 `save()` 儲存。

## 查詢模型

在 `#[model]` 宣告的模型上，呼叫 `query()` 開始查詢，呼叫 `all().await?` 將符合模型作用域的紀錄讀入 `Vec`，也可以用 `find(id).await?` 查找單一主鍵，或用 `find_many(keys).await?` 查找多個主鍵。模型不存在時，`find_or_fail` 回傳 `DatabaseError::ModelNotFound`。這些方法可以直接透過模型呼叫。手寫 `Model` 時，匯入 `Model` trait 後使用 `Flight::query()?` 或 `Flight::query_on(connection)`。

```rust
use openrust::{database::DatabaseResult, model::model};

#[model(table = "flights")]
pub struct ScheduledFlight {
    pub id: i64,
    pub active: bool,
}

pub async fn selected_flights(ids: &[i64]) -> DatabaseResult<Vec<ScheduledFlight>> {
    ScheduledFlight::find_many(ids).await
}

pub async fn first_active_flight() -> DatabaseResult<Option<ScheduledFlight>> {
    ScheduledFlight::first_where(ScheduledFlight::active.eq(true)).await
}
```

### 重複使用模型查詢 {#reusing-a-model-query}

查詢方法 `get`、`first`、`find`、`find_many` 和 `sole` 借用同一個建構器。每次查找套用各自的篩選條件，保留已設定的預先載入。`get` 和 `find_many` 依查詢順序回傳 `Vec<M>`。需要 [Eloquent 集合操作](./collections.md)或自訂集合鍵時，使用 `get_collection`。`sole` 要求恰好符合一筆紀錄。

`find` 和 `find_or_fail` 接受與 `Model::Key` 相容的值或運算式，`find_many` 接受模型主鍵的迭代器或借用切片。`#[model]` 從主鍵欄位產生鍵型別，手寫 `Model` 時須宣告 `type Key`。收到動態資料庫 `Value` 時，使用 `find_value` 或 `find_value_or_fail`。使用 `find_many_values` 查詢資料庫值切片，或使用 `find_many_collection` 查詢可轉換為資料庫值的迭代器。兩個批次方法都保留模型的集合鍵。

```rust
use openrust::database::{DatabaseResult, eloquent::Model};

pub async fn find_within_window<M: Model<Key = i64>>(
    key: i64,
) -> DatabaseResult<(Vec<M>, Option<M>)> {
    let mut query = M::query()?;
    query.where_key([1, 2, 3]);
    let found = query.find(key).await?;
    let selected = [1_i64, 3];
    let models = query.find_many(selected.as_slice()).await?;
    Ok((models, found))
}
```

### 選擇模型連線 {#model-query-connection}

`get`、`first`、`find`、`find_many` 和 `sole` 在呼叫時解析連線。需要用暫時的預設連線時，在傳給 `Db::using_connection` 的 future 內呼叫讀取方法。模型設定了連線名稱時，從目前的應用程式解析該名稱。已載入的模型使用原連線執行寫入，未單獨設定連線的關聯模型也沿用該連線。

```rust
use openrust::database::{DatabaseResult, Db, eloquent::Model};

pub async fn reporting_count<M: Model>() -> DatabaseResult<u64> {
    let query = M::query()?;
    Db::using_connection("reporting", query.count("*")).await
}
```

### 比較宣告式模型欄位 {#comparing-declared-model-columns}

`eq`、`ne`、`lt`、`le`、`gt`、`ge` 和 `between` 接受值、相容欄位或純量子查詢。`is_in` 和 `is_not_in` 接受清單或單欄查詢。空清單在 `is_in` 中符合零列，在 `is_not_in` 中符合所有列。

對可空欄位使用 `eq(None)` 比對 NULL，使用 `ne(None)` 比對有值的列。需要把 NULL 當成一個獨立值比較時，使用 `is_distinct_from`。對它取反可讓兩個 NULL 比較為相等。

```rust
use openrust::{
    database::{DatabaseResult, Db},
    model::model,
};

#[model]
pub struct InventoryItem {
    pub id: i64,
    pub quantity: i64,
    pub capacity: i64,
    pub warehouse_id: Option<i64>,
}

pub async fn available_items() -> DatabaseResult<Vec<InventoryItem>> {
    let enabled_warehouses = Db::table("warehouses")?
        .select(["id"])
        .r#where("enabled", "=", true);

    InventoryItem::query()
        .filter(InventoryItem::quantity.between(1, InventoryItem::capacity))
        .filter(InventoryItem::warehouse_id.is_in(enabled_warehouses))
        .get()
        .await
}
```

### 比較模型身分 {#comparing-model-identity}

使用 `item.is(&other)` 或 `item.is_not(&other)` 判斷同一種宣告式模型的兩個實例是否指向同一筆記錄。比較採用目前主鍵和連線名稱，其他欄位可有不同值。反序列化後的實例使用目前的預設連線，模型明確指定的連線優先。需要比較不同模型型別時，呼叫 `Model::is(&item, &other)`。

### 選擇模型欄位或彙總運算式 {#selecting-declared-model-columns}

使用 `select_column` 將模型查詢投影為單欄查詢，用於比較或成員判斷。查詢保留篩選條件並套用模型作用域。可以直接選擇宣告欄位，也可以用 `count`、`count_distinct`、`sum`、`avg`、`min` 或 `max` 建立投影。需要包含資料表名稱的欄位運算式時使用 `expr`。

```rust
pub async fn above_average_stock() -> DatabaseResult<Vec<InventoryItem>> {
    let average = InventoryItem::query()
        .select_column(InventoryItem::quantity.avg())?;

    InventoryItem::query()
        .filter(InventoryItem::quantity.gt(average))
        .get()
        .await
}

pub async fn items_with_room() -> DatabaseResult<Vec<InventoryItem>> {
    let ids = InventoryItem::query()
        .filter(InventoryItem::quantity.lt(InventoryItem::capacity))
        .select_column(InventoryItem::id)?;

    InventoryItem::query()
        .filter(InventoryItem::id.is_in(ids))
        .get()
        .await
}
```

### 計算模型查詢的分組數 {#counting-model-groups}

用宣告欄位作為分組依據，在 `having` 中傳入彙總條件。宣告式模型查詢的 `count()` 計算傳回的列或分組。計算指定欄位的非空值時使用 `count_column`。

```rust
pub async fn busy_warehouse_count() -> DatabaseResult<u64> {
    InventoryItem::query()
        .group_by([InventoryItem::warehouse_id])
        .having(InventoryItem::id.count().ge(2))
        .count()
        .await
}
```

### 合併模型查詢並讀取型別化欄位 {#combining-model-queries}

用 `Db::union` 合併同一模型的查詢並移除重複列，用 `Db::union_all` 保留重複列。各分支保留自己的篩選、排序和限制。合併後附加的子句作用於合併結果。

將宣告欄位傳給 `pluck`，結果會依欄位的 Rust 型別逐筆解碼。將欄位傳給 `value` 會讀取第一筆符合的紀錄。對可空欄位，`Some(None)` 表示符合列的欄位值為 SQL NULL，`None` 表示沒有符合的列。需要沿用模型存取器和型別轉換來讀取資料庫值時，使用 `pluck_values` 或 `value_column`。

```rust
pub async fn warehouse_ids_for_review() -> DatabaseResult<Vec<Option<i64>>> {
    let selected = Db::union([
        InventoryItem::query().filter(InventoryItem::quantity.lt(5)),
        InventoryItem::query().filter(InventoryItem::warehouse_id.is_null()),
    ])?
    .order_by(InventoryItem::id.asc())
    .limit(10);

    selected.pluck(InventoryItem::warehouse_id).await
}
```

### 查詢模型的 JSON 欄位 {#querying-json-model-fields}

為模型的 JSON 欄位宣告型別化 `Column`。用 `path` 讀取巢狀鍵（`notifications->email`）或陣列位置（`languages[0]`）。用 `json_contains` 判斷是否包含指定內容，用 `json_length` 建構可用於篩選、投影或排序的運算式。這些方法會加上模型資料表名稱。

範例的 `Account` 存有支援 `#[derive(serde::Serialize, serde::Deserialize, openrust::database::Json)]` 的偏好結構體和可空的角色陣列。用 `Column::new` 將 `Account::PREFERENCES` 宣告為 `Column<Account, Preferences>`，將 `Account::ROLES` 宣告為 `Column<Account, Option<Vec<String>>>`。

具名欄位的結構體也可組合 `#[openrust::input]` 與 `#[derive(serde::Serialize, openrust::database::Json)]`。輸入巨集提供反序列化，並逐欄位執行宣告的規則，包括巢狀欄位。資料庫依該結構體的 Serde 序列化結果儲存。

在型別化 `query!` 中，以 `database::Json(number)` 繫結 `validation::InputNumber`，也可將它作為衍生 `database::Json` 的結構體欄位。繫結時使用數字原文寫入 JSON。讀入 `database::Json<InputNumber>` 或衍生結構體時，使用資料庫傳回的數字文字。SQLite 文字欄保留原文，原生 JSON 欄遵循各自資料庫的數字表示，MySQL JSON 可能會捨入小數。

```rust
use openrust::database::{eloquent::Model, query::Conditions};

fn dark_email_subscribers() -> Conditions {
    Account::PREFERENCES.path("theme").eq("dark")
        & Account::PREFERENCES.path("notifications->email").eq(true)
        & Account::PREFERENCES.path("languages[0]").eq("en")
        & Account::ROLES.json_contains(["editor", "reviewer"])
        & Account::ROLES.json_length().gt(1)
}

let count = Account::query()?.filter(dark_email_subscribers()).count("*").await?;
```

SQLite 支援檢查單一純量或一組純量是否包含於 JSON 欄位中。PostgreSQL 和 MySQL 也支援比對部分 JSON 物件。`json_has_key` 檢查鍵或陣列元素是否存在，鍵值為 JSON null 時也視為存在。比較路徑值時使用實際的 JSON 值型別。

### 查看模型宣告 {#inspecting-a-model}

執行 `./artisan model:show User` 或 `./artisan model:show Admin/User --json`，查看 `app/models` 下已編譯模型的欄位、轉型、具名關聯、全域作用域、具名作用域與持久化設定。命令讀取 `#[model]` 或 `model_fields!` 模型區塊登記的宣告，無需載入資料列或重新產生原始碼。若要核對目前的資料庫結構，請使用 `db:table`。

### 模型欄位引用（擴充） {#model-field-references}

宣告式模型由 `#[model]` 產生型別化欄位引用。模型屬性中的 `fillable` 和 `casts` 為使用原始屬性的呼叫端設定批次賦值和屬性轉換。型別化欄位在模型宣告中維護。

從既有資料表自動產生模型欄位引用，不需要逐一宣告欄位。先執行應用遷移，再選擇建立或更新模型：

```sh
./artisan make:model User --fields
# 既有模型只更新欄位，保留模型業務程式碼
./artisan model:fields User
# 自訂資料表、連線與巢狀模型目錄
./artisan model:fields Admin/User --table=accounts --database=pgsql
```

產生欄位使用巨集內部中繼資料 `#[generated(command = "artisan model:fields User")]`，由既有 `model_fields!` 巨集處理；它不是編譯器屬性，也不會執行其中的命令。產生器透過 Rust 語法定位整個巨集、驗證模型歸屬並更新該項，保留外部業務程式碼。不再產生 begin/end 註解或大段說明區塊；舊標記與舊區塊註解配置會在更新時升級。

新模型仍需依 `make:model` 提示在父 `mod.rs` 宣告模組。重新建置後，`model:fields` 從空模型的 `get_table()` 與 `resolve_connection_name()` 讀取表名與連線，無須反覆傳參。單一模型的 `--table`、`--database` 可覆寫本次結構讀取。更新會將標準 `metadata()` 靜態初始化中的表名字面值替換為 `User::TABLE`，其餘模型設定維持原文；明確指定 `--table` 會更新產生的表名常數，重新建置後標準模型使用該表。自訂 `get_table()`、動態運算式與非標準初始化不會被改寫。建立時 `--table` 與 `--database` 會同時儲存至新模型中繼資料，後者須搭配 `--fields`；已發佈的自訂模型範本使用 `{{connection}}` 預留位置接收連線設定。

新模型產生後尚未重新建置時，更新會共用產生區域中已儲存的 `TABLE`。首次更新尚未登記的舊模型時，優先讀取標準 `metadata()` 初始化中的資料表字串，否則按模型名轉底線並取複數推斷；連線使用應用預設值，自訂連線及動態表名須明確指定。隨後重新建置，後續同步即可讀取模型設定。修改模型表名、連線或模組宣告後，應先重新建置指令程式；原始碼表名字串與已編譯模型不一致時，命令拒絕隱式同步，須重新建置或明確指定 `--table`。自訂動態設定仍以已編譯模型為準。

只刪除生成的說明時，只要欄位巨集完整保留，再執行 `./artisan model:fields User` 即可恢復。刪除整個巨集會同時移除模型正在引用的常數；`./artisan` 透過 `cargo run` 先編譯應用程式，因此會在命令執行前失敗。若保留了本專案已編譯的應用程式，可直接執行它恢復生成區（例如保留的二進位檔名為 `main` 時使用 `./main artisan model:fields User`），然後重新建置。設定 `APP_BASE_PATH` 指向原始碼專案目錄。舊產物中的模型設定須與目前目標一致，必要時明確指定 `--table`、`--database`；沒有可用產物時，先從版本控制恢復宣告。指令稿不會在編譯失敗後靜默改用舊程式。

```sh
# 明確選擇多個模型
./artisan model:fields User Admin/User
# 同步全部已編譯且啟用自動欄位同步的應用模型
./artisan model:fields --all
# CI 檢查：結果相同回傳 0，過期回傳 1，不修改模型原始碼
./artisan model:fields --all --check
```

`--all` 只包含 `app/models/` 約定目錄中已編譯並攜帶自動產生區域的模型，不掃描全部資料表，也不自動發現任意 trait 實作或套件模型。首次接入、舊產生區域升級或新增模型後，先逐一更新、宣告模組並建置。批量同步使用各模型自己的設定，不接受共用的表或連線覆寫。指令先預檢全部模型，再逐一原子替換；預檢失敗不寫入模型，寫入階段的磁碟錯誤可能留下部分已完成結果，修復後可重複執行。`--check` 不建立原始碼鎖或原始碼暫存檔；缺表、無效連線、損壞的生成分區也回傳非零並說明錯誤，應用啟動自身的日誌或快取仍沿用原行為。

產生後即可使用 IDE 補全：

```rust
let mut query = User::query()?;
query.r#where(User::NAME, "=", "張三");
let users = query.order_by_column(User::ID, "asc").get().await?;
```

資料庫目前的欄位結構是產生集合的來源，`fillable` 與 `casts` 仍各自控制批量賦值與屬性轉換。命令將自動產生欄位區放在模型檔案的匯入之後、型別定義之前，使用巨集內部產生中繼資料和簡潔宣告 `openrust::model_fields! { User { TABLE = "users"; NAME = "name"; } }`。重新整理時自動將舊標記區域遷移到新配置，保留模型業務程式碼；舊區域混入普通業務項、附加巨集屬性或其他模型宣告時拒絕覆寫；將產生的原始碼一併納入版本管理，一般建置、請求與部署無須連接資料庫。不要手改產生區域；遷移新增、刪除或重新命名欄位後，重新執行同步命令、修正受影響的引用並建置。未同步時，編譯器不會自動感知外部資料庫變更。不需要此能力的動態模型與字串查詢維持原用法；一般 `make:model` 不存取資料庫，也不產生表名與欄位常數。

產生順序固定為表名 `TABLE` 在前，其後保留資料庫實際欄位順序，不按名稱排序，也不單獨提前主鍵。`User::TABLE` 可傳給既有查詢入口，模型中繼資料透過 `ModelMetadata::new(User::TABLE)` 共用表名；資料表別名仍使用既有查詢介面。`TABLE` 儲存模型設定中的邏輯表名（可含 schema），連線前綴繼續由既有機制套用，不會重複寫入常數。

欄位名稱轉為大寫底線常數，保留實際資料庫欄名，例如 `display-name` → `DISPLAY_NAME`、`1st` → `COLUMN_1ST`。`TABLE` 保留給表名，資料庫的 `table` 欄位產生 `COLUMN_TABLE`；它與實際 `column_table` 欄位重名時預檢失敗。轉換後重名、非 ASCII 欄名或無法形成識別字時，命令失敗並保留原檔；缺表、缺連線或產生分區損壞也不會覆蓋模型。特殊欄位可繼續使用字串，或以進階 `model_fields!` 巨集做明確映射。由舊手寫宣告遷移時先移除重複宣告；自動產生不會刪除手寫常數。產生區域外已有手寫 `TABLE` 時也會拒絕寫入，請先消除重複定義。

常數實際型別是 `&'static str`。不存在或同步後已刪除的常數引用會編譯失敗；**不檢查查詢模型歸屬、查詢值型別或建置時的資料庫結構**。NULL、數值、日期、JSON、自訂 cast 與運算式沿用既有規則，沒有新增值型別保證。

欄名不會自動附帶表名。選擇欄位使用 `select([User::NAME])`；更新使用 `[(User::NAME.into(), value)].into()` 作為屬性映射；關聯鍵直接傳常數。聯表或表別名可用 `format!("u.{}", User::NAME)`，再傳給既有查詢介面。欄名仍由語法器作為識別字處理，值繼續參數繫結；不要把常數拼入 `where_raw` 等原始 SQL。動態欄位與原始運算式維持原入口。資料庫存取與產生邏輯位於框架模組，模型僅保存對應宣告和自身行為；跨模型的業務流程仍由應用服務組織。

資料庫欄位註解會產生為 Rust 文件註解 `///`（需要跳脫控制字元時使用 `#[doc = "…"]`），IDE 懸停即可查看欄位描述。MySQL、PostgreSQL 透過既有結構介面提供欄位註解；SQLite 不儲存原生欄位註解。缺少或空白註解時不產生描述。修改欄位註解後也需重新整理，`--check` 會偵測這類變化。描述直接取自資料庫，不根據欄位名稱猜測，也不在產生時翻譯。

`TABLE` 上方直接顯示資料庫表註解，不添加前綴；沒有註解或註解為空白時使用目前語言的預設說明，例如「表名」。表註解變更後也需同步，`--check` 會偵測這類變化。

`where` 是 Rust 關鍵字，因此方法呼叫寫作 `r#where`。原始識別字保留既有方法名稱；`query.where(...)` 會在 Rust 解析階段報錯。

宣告重複、產生中繼資料無效、模型歸屬錯誤或舊區域有歧義時，拒絕修改原始碼。業務方法請放在產生巨集之外。

`DB_PREFIX` 由設定的連線套用。例如 `DB_PREFIX=tenant_` 時，`User::TABLE` 仍為 `"users"`，結構讀取和查詢實際使用 `tenant_users`；不要再把前綴寫入常數。

Artisan 提示與 `TABLE` 的預設說明透過統一譯器及 `lang/<locale>/console.json` 讀取；`model_fields.table` 控制沒有表註解時的說明。產生中繼資料鍵與命令語法不隨語言變化；資料庫描述保持原文。

### 重新整理模型 {#refreshing-models}

對使用 `#[model]` 宣告的模型，`fresh()` 依目前主鍵從寫入連線讀取獨立實例，保留查詢作用域。找不到相符記錄時傳回 `None`。`refresh()` 從寫入連線讀回記錄與已載入的宣告式關聯後，替換目前的實例並傳回 `()`。記錄不存在時會回傳 `ModelNotFound`。一般查詢可用 `use_write_connection()` 讓模型與預先載入的關聯一起從寫入連線讀取。

```rust
use openrust::{database::DatabaseResult, model::model};

#[model(table = "release_notes")]
pub struct ReloadableNote {
    pub id: i64,
    pub title: String,
}

pub async fn read_latest_note(note: ReloadableNote) -> DatabaseResult<Option<ReloadableNote>> {
    let read = note.fresh();
    drop(note);
    read.await
}

pub async fn refresh_declared_note(note: &mut ReloadableNote) -> DatabaseResult<()> {
    note.refresh().await
}
```

`Model` trait 提供從寫入連線依原主鍵讀取的入口，也能讀取被全域作用域排除的記錄。用 `Model::fresh` 取得獨立實例，或用 `Model::refresh` 取得更新後的可變參照。`fresh_with_paths(&["posts.comments"])` 會預先載入已登記路徑。這些 trait 入口支援已登記關聯及中介資料表的 Pivot 投影。對未儲存的模型，兩個 trait 方法分別傳回 `None` 和原模型的可變參照。重新載入關聯失敗時，目前的屬性採用剛讀取的值，原始快照保留先前的值。

```rust
use openrust::database::{DatabaseResult, eloquent::Model};

pub async fn reload<M: Model>(model: &mut M) -> DatabaseResult<Option<M>> {
    let copy = model.fresh().await?;
    model.refresh().await?;
    Ok(copy)
}
```

用 `refresh_for_update(&mut transaction)` 在交易內重新整理模型。MySQL 資料列鎖由呼叫端的交易持有，提交或回滾時釋放。交易須從模型所屬連線開啟。同連線的已載入關聯及其讀取事件可以看到交易內尚未提交的變更。跨連線關聯使用各自的連線。自訂關聯可實作 `match_results_in_transaction` 參與交易內載入。SQLite 在交易內讀取，遵循 SQLite 的交易鎖規則。

```rust
use openrust::database::{DatabaseResult, Transaction, eloquent::Model};

pub async fn reload_locked<M: Model>(
    model: &mut M,
    transaction: &mut Transaction,
) -> DatabaseResult<()> {
    model.refresh_for_update(transaction).await?;
    Ok(())
}
```

#### 載入宣告式模型實例的關聯 {#declared-instance-relations}

用 `load` 將關聯讀入實例，用 `load_missing` 補載尚未載入的關聯及子路徑。`load_count`、`load_exists`、`load_sum`、`load_avg`、`load_min` 和 `load_max` 用於填入彙總結果。用 `without_relations()` 複製模型欄位與連線，副本的關聯與彙總結果為空。

```rust
use openrust::{database::DatabaseResult, model::{HasMany, model}};

#[model]
pub struct LibraryAuthor {
    pub id: i64,
    #[has_many(foreign_key = "author_id")]
    pub books: HasMany<LibraryBook>,
}

#[model]
pub struct LibraryBook {
    pub id: i64,
    pub author_id: i64,
    pub pages: i64,
}

pub async fn author_summary(author: &mut LibraryAuthor) -> DatabaseResult<(LibraryAuthor, i64)> {
    author.load_missing(LibraryAuthor::books).await?;
    author.load_sum(LibraryAuthor::books, LibraryBook::pages).await?;
    Ok((author.without_relations(), author.books.sum(LibraryBook::pages)))
}
```

### 在明確交易中讀取模型 {#explicit-transactions}

需要將水合模型納入既有寫入交易時，使用 `get_in_transaction(&mut transaction)`。它保留 Scope、屬性轉換、retrieved 事件及預載入；連線不符時在查詢前拒絕，不會悄悄改用另一條集區連線。`lock_for_update()` 使用資料庫列鎖。SQLite 的讀改寫操作須先取得寫鎖，不能依賴被忽略的 `SELECT FOR UPDATE`。

```rust
let connection = Db::connection(None)?;
let mut transaction = connection.begin_transaction().await?;
let users = User::query_on(&connection)
    .lock_for_update()
    .get_in_transaction(&mut transaction)
    .await?;
transaction.commit().await?;
```


### 游標 {#cursors}

呼叫 `cursor()` 可在輪詢時逐列水合模型。模型作用域、屬性轉換與 `Retrieved` 事件仍然生效。模型游標在建立時擷取連線和作用域。明確預先載入會讓游標傳回錯誤，需要預先載入關聯時請使用分批查詢。讀取期間游標會占用一個資料庫連線。如果讀取事件監聽器也要查詢，需要另一個可用連線。

```rust
use openrust::database::{DatabaseResult, eloquent::Model};
use openrust::stream::TryStreamExt as _;

pub async fn first_model<M: Model>() -> DatabaseResult<Option<M>> {
    let mut models = M::query()?.cursor();
    models.try_next().await
}
```

### 分批讀取結果 {#chunking-results}

Eloquent 查詢的 `chunk_with(count, callback)` 將每頁作為模型集合交給非同步回呼。沒有指定排序時按主鍵排序。回呼執行前，每批都會觸發模型讀取事件、預先載入關聯並呼叫模型集合工廠。參見[查詢建構器的分批規則](../database/queries.md#chunking-results)。

Eloquent 也支援 `chunk_by_id_with` 和 `chunk_by_id_desc`。傳入 `None` 時以模型主鍵分批。後續查詢的邊界值來自 SQL 投影，請保留分批欄位或其投影別名。每批仍會執行 Eloquent 的讀取事件及預先載入。

Eloquent 的 `each` 將模型及其目前批次中的 `ArrayKey` 傳給回呼，保留自訂集合鍵。`each_by_id` 將批次偏移加到整數集合鍵上。集合鍵無法表示為有號整數時回傳錯誤。

Eloquent 的惰性方法在回傳模型前按批水合並預先載入。每批在使用模型前釋放資料庫連線。`chunk_map` 限制每次讀取的輸入模型數量，回傳的集合包含全部映射結果。

## 插入和更新模型

`create` 依批次賦值規則儲存新模型。`set_attribute` 設定單一屬性，`save` 以原主鍵寫入已變更的屬性。寫入成功後同步模型快照。建構器的 `update` 和 `delete` 回傳受影響列數。

### 建立及更新宣告式模型 {#declared-model-writes}

以 `#[model]` 宣告的模型提供帶有欄位設定方法的 `create()` 和實例 `update()` 建構器。等待建構器時才會執行寫入。建立會傳回資料庫中的模型，包括產生的主鍵和資料庫預設值。

```rust
use openrust::{database::DatabaseResult, model::model};

#[model]
pub struct ReleaseNote {
    pub id: i64,
    pub title: String,
    pub summary: Option<String>,
    #[default]
    pub status: String,
}

pub async fn revise() -> DatabaseResult<ReleaseNote> {
    let mut note = ReleaseNote::create().title("Initial draft").await?;
    note.update().title("Revised draft").await?;
    Ok(note)
}
```

為必填欄位提供值。用 `#[default]` 標記由資料庫提供預設值的欄位，用 `Option<T>` 表示可空欄位。也可以用 `fill(input)` 傳入實作了 `Fill` 的型別化輸入，或用 `create!` 依結構體語法賦值。欄位設定方法會覆寫前一次 `fill` 給該欄位的值。呼叫 `quietly()` 可抑制本次寫入的模型事件。

更新會沿用模型的連線。更新鉤子或資料庫拒絕寫入時，實例保留更新前的值。解除約束衝突後，可以使用同一個實例重試。連線中斷後，重試前先從寫入資料庫確認資料列。非交易更新寫入成功後，即使 `Updated` 監聽器回報錯誤，實例也保留已寫入的值。

需要傳入屬性映射時，可以呼叫 `<ReleaseNote as Model>::create(attributes)` 或 `Model::update(&mut note, attributes)`。

#### 建立鉤子 {#model-creation-hooks}

透過 `#[model(hooks)]` 和 `Hooks::creating` 在插入前檢查或修改待寫入欄位。`Draft::get` 借用型別化值，`Draft::set` 可補齊必填欄位。草稿包含明確輸入、關聯建立解析出的外鍵，以及型別化相等條件提供的預設值。一般 SQL 條件也可以提供插入預設值，`Draft::get` 只讀取型別化輸入。自動主鍵和時間戳記在鉤子之後產生。

```rust
use openrust::{
    database::{DatabaseError, DatabaseResult, eloquent::{Attributes, factories::Factory}},
    model::{Draft, Hooks, create, model},
};

#[model(hooks)]
pub struct Article {
    pub id: i64,
    pub title: String,
    pub slug: String,
}

impl Hooks for Article {
    async fn creating(draft: &mut Draft<Self>) -> DatabaseResult<()> {
        let title = draft.get(Self::title)
            .ok_or(DatabaseError::InvalidQuery("文章標題不能為空"))?;
        let slug = title.trim().to_lowercase().replace(' ', "-");
        draft.set(Self::slug, slug);
        Ok(())
    }
}

pub async fn publish_article(title: &str) -> DatabaseResult<Article> {
    create!(Article { title }).quietly().await
}

pub async fn publish_article_from_factory() -> DatabaseResult<Article> {
    Factory::<Article>::new(|| Attributes::from([("title".into(), "工廠文章".into())]))
        .create()
        .await
}
```

`Factory::create()` 和 `Factory::count(n).create()` 都會為每個模型執行建立鉤子。計數工廠在一個交易中建立整批模型。鉤子或 `after_creating` 回呼傳回錯誤時，整批寫入回滾。`Factory::make()` 和 `Factory::insert()` 略過模型的建立鉤子。

回傳錯誤會阻止插入。靜默建立仍執行鉤子，並抑制模型事件。`insert` 和 `upsert` 直接寫入記錄，略過實例鉤子。

#### 尋找、更新或建立模型 {#declared-find-or-create}

呼叫 `first_or_create(condition, values)` 傳回首筆相符的記錄，找不到時建立模型。`update_or_create` 會將輸入值寫入既有的相符記錄。建立時，以 `&` 相連的模型欄位等值與空值條件提供初始值，明確傳入的值優先。 這兩種操作都需要查詢條件。在模型查詢建構器上，查找屬性為空時可以使用既有篩選條件。

```rust
use openrust::model::FoundOrCreated;

pub async fn locate_note(title: &str) -> DatabaseResult<ReleaseNote> {
    ReleaseNote::first_or_create(ReleaseNote::title.eq(title), ReleaseNote::create()).await
}

pub async fn write_note(
    title: &str,
    summary: &str,
) -> DatabaseResult<FoundOrCreated<ReleaseNote>> {
    ReleaseNote::update_or_create(
        ReleaseNote::title.eq(title),
        ReleaseNote::create().summary(summary),
    )
    .found_or_created()
    .await
}
```

等待前呼叫 `.found_or_created()`，即可區分 `Created(model)` 與 `Found(model)`。為識別單筆記錄的鍵新增唯一索引。併發請求先插入時，操作會以相同條件從寫入連線重新查詢。衝突涉及其他記錄時，會傳回原始的資料庫錯誤。`update_or_create` 同時建立關聯記錄時，遇到唯一鍵衝突也會傳回資料庫錯誤。更新既有模型時，傳入既有的所屬模型或其鍵，新關聯記錄可另外寫入。

#### 使用欄位設定方法批次更新符合條件的資料列 {#declared-model-mass-update}

在宣告式模型的查詢上呼叫 `update()` 開始批次更新。用欄位設定方法賦值，等待建構器即可取得受影響的資料列數。原查詢可繼續使用。排序、每頁筆數、偏移與聯結共同決定要更新的模型主鍵。

```rust
use openrust::{database::DatabaseResult, model::model};

#[model]
pub struct ScoredNote {
    pub id: i64,
    pub status: String,
    pub score: i64,
}

pub async fn publish(note_id: i64) -> DatabaseResult<u64> {
    ScoredNote::query()
        .filter(ScoredNote::id.eq(note_id))
        .update()
        .status("published")
        .increment(ScoredNote::score, 2)
        .await
}
```

增減由資料庫計算。同一欄位同時有賦值與增減時，從賦值結果開始計算，多次增減依宣告順序執行。空更新傳回 `0`，也不會送出 SQL。批次更新會略過模型水合和模型事件。

手寫模型的 `Model::query()` 仍可使用屬性映射更新。既有整合接收 `Builder<'static, ScoredNote>` 時，呼叫 `ScoredNote::query().into_builder()` 可傳入目前的查詢及其約束。

#### 使用 `update!` 更新模型 {#declared-model-update-macro}

`update!` 接受宣告式模型實例、宣告式模型的查詢，或從模型實例取得的關聯。使用 `欄位: 值` 賦值，同名區域變數可以簡寫為欄位名稱，使用 `None` 清除可空欄位。將 `..輸入` 放在最後可先套用 `Fill` 輸入，再覆寫明確指定的欄位。輸入和欄位運算式會先求值，巨集接著才借用模型實例。

```rust
use openrust::{database::DatabaseResult, model::{model, update}};

#[model]
pub struct Vote {
    pub id: i64,
    pub score: i64,
    pub note: Option<String>,
}

pub async fn revise(vote: &mut Vote) -> DatabaseResult<()> {
    update!(vote { score += 2, note: None }).await
}

pub async fn clear(vote_id: i64) -> DatabaseResult<u64> {
    update!(Vote::query().filter(Vote::id.eq(vote_id)) { note: None }).await
}
```

`+=` 和 `-=` 會對資料庫中每筆符合條件的資料列執行增減。實例也會對記憶體中的欄位值執行增減，並觸發模型的儲存和更新事件。如果資料庫中的原始值與實例不同，可呼叫 `refresh()` 讀取實際儲存的結果。算術更新交易回復時，實例保留更新前的值。查詢和關聯更新會傳回受影響的資料列數量並略過模型事件。多對多關聯會更新關聯模型的資料列。若要更新中介表，請使用[中介表資料列介面](./relationships.md#typed-join-rows)。

#### 更新鉤子 {#model-update-hooks}

在宣告式模型上使用 `#[model(hooks)]` 並實作 `Hooks::updating`，即可在更新寫入前檢查變更。`Changes::old` 和 `Changes::new` 借用欄位的型別化值。使用 `has` 判斷欄是否變更，或透過 `columns` 和 `iter` 按模型宣告順序讀取變更。

```rust
use openrust::{
    database::{DatabaseError, DatabaseResult},
    model::{Changes, Hooks, model, update},
};

#[model(hooks)]
pub struct CappedVote {
    pub id: i64,
    pub score: i64,
}

impl Hooks for CappedVote {
    async fn updating(&mut self, changes: &Changes<Self>) -> DatabaseResult<()> {
        if changes.has(Self::score) {
            let score = *changes.new(Self::score);
            if score < 0 {
                return Err(DatabaseError::InvalidQuery("分數不得為負"));
            }
            self.score = score.min(100);
        }
        Ok(())
    }
}

pub async fn add_vote(vote: &mut CappedVote, amount: i64) -> DatabaseResult<()> {
    update!(vote { score += amount }).quietly().await
}
```

鉤子可以修改最終寫入的欄位，也可以還原所有變更，此時不執行 `UPDATE`。傳回錯誤會阻止寫入，實例保留更新前的值。`quietly()` 抑制模型事件，更新鉤子仍會執行。查詢批次更新和 `update_values` 會略過鉤子。

#### 型別化更新事件 {#model-updated-event}

實例更新寫入變更時會發出 `Updated<M>`。同步監聽器會收到儲存後的模型和 `Changes` 快照。更新時間戳記發生變化時也會出現在快照中。使用 `Updated::<M>::event_name()` 註冊監聽器。

```rust
use std::sync::Arc;

use openrust::{
    contracts::events::{Event, Listener},
    events::{Delivery, EventResult, ListenerRegistry, QueuedListenerOptions},
    model::{Updated, model},
};

#[model]
pub struct Article {
    pub id: i64,
    pub title: String,
}

pub fn register_updates(
    registry: &mut ListenerRegistry,
    audit: Arc<dyn Listener>,
    worker: Arc<dyn Listener>,
) -> EventResult<()> {
    let name = Updated::<Article>::event_name();
    registry.listen(name, audit, Delivery::Sync)?;
    registry.listen_queued::<Updated<Article>>(
        name,
        worker,
        QueuedListenerOptions {
            listener_id: "articles.refresh_index".into(),
            connection: None,
            queue: Some("search".into()),
            delay: None,
            after_commit: None,
            fail_when_missing_models: false,
        },
    )
}

pub fn titles(event: &dyn Event) -> Option<(&str, &str)> {
    let event = event.downcast_ref::<Updated<Article>>()?;
    event.changes.has(Article::title).then(|| {
        (
            event.changes.old(Article::title).as_str(),
            event.changes.new(Article::title).as_str(),
        )
    })
}
```

佇列監聽器會收到 Worker 執行時從資料庫重新讀取的模型。承載資料保存模型識別碼和變更欄位名稱，監聽器可按需載入關聯。Worker 可以透過 `changes` 呼叫 `has`、`columns` 和 `is_empty`，需要讀取新舊值時可使用同步監聽器。佇列更新監聽器預設在交易提交後派送。靜默更新和直接寫入會略過此事件。

#### 實例更新的寫入範圍 {#model-update-write-scope}

宣告式實例更新會比較套用本次輸入和更新鉤子前後的模型，只寫入這次呼叫變更的欄位。其他欄位先前的編輯仍留在記憶體中並保持為髒欄位。可呼叫 `Model::save` 儲存這些編輯。

```rust
use openrust::{database::DatabaseResult, model::{Model, model}};

#[model]
pub struct ArticleDraft {
    pub id: i64,
    pub title: String,
    pub note: String,
}

pub async fn publish_title(article: &mut ArticleDraft, note: &str) -> DatabaseResult<()> {
    article.note = note.into();
    article.update().title("Published title").await
}

pub async fn save_remaining_edits(article: &mut ArticleDraft) -> DatabaseResult<bool> {
    Model::save(article).await
}
```

實例更新使用套用本次輸入前的模型主鍵定位記錄。`Updated<M>::changes` 包含本次更新變更的欄位，以及本次產生的時間戳記。

#### 在同一個交易中建立多個模型 {#declared-model-create-many}

將非空的宣告式模型字面值陣列傳給 `create!`，即可按輸入順序建立多個模型。每筆資料都會套用模型的欄位設定規則與儲存事件。結果包含儲存後的模型、產生的主鍵及資料庫預設值。任一筆資料建立失敗時，交易會復原整個批次。

```rust
use openrust::{database::DatabaseResult, model::{create, model}};

#[model]
pub struct Reading {
    pub id: i64,
    pub device: String,
    pub value: i64,
}

pub async fn create_readings() -> DatabaseResult<Vec<Reading>> {
    let value = 12;
    create!([
        Reading { device: "east", value },
        Reading { device: "west", value: 9 },
    ]).await
}
```

同一個陣列接受一種模型型別。單筆和陣列形式都可以在 `.await` 前呼叫 `quietly()` 以抑制模型事件。單筆形式也可呼叫產生的欄位設定方法。組合器需要 `Future` 時，請在建構器上呼叫 `IntoFuture::into_future`。

#### 透過查詢或關聯建立模型 {#declared-model-create-through}

`create!` 可以接受查詢，或模型的 `HasMany`、`HasOne` 關聯方法。傳入查詢或關聯變數時用括號包起來，例如 `create!((query) { ... })`。關聯從父模型取得外鍵，優先於欄位或 `Fill` 輸入提供的值。查詢提供寫入連線。使用 `with_attributes` 可以指定預設屬性，輸入可以覆寫這些預設值。

```rust
use openrust::{database::DatabaseResult, model::{HasMany, create, model}};

#[model]
pub struct Author {
    pub id: i64,
    #[has_many(foreign_key = "author_id")]
    pub articles: HasMany<Article>,
}

#[model]
pub struct Article {
    pub id: i64,
    pub author_id: i64,
    pub title: String,
}

pub async fn draft(author: &Author) -> DatabaseResult<Article> {
    create!(author.articles() { title: "First draft" }).await
}

pub async fn publish(author_id: i64) -> DatabaseResult<Vec<Article>> {
    Article::query().create_many([create!(Article { author_id, title: "Release notes" })]).await
}
```

宣告式模型的查詢方法 `create_many` 接受 `Fill` 輸入或建立建構器。陣列形式的 `create!` 也可為不同父模型建立相同型別的關聯模型。整個批次共用同一個交易。目標連線不一致時，整個批次都會失敗並復原。

#### 建立模型及其所屬模型 {#declared-model-create-owner}

在 `create!` 中為 `BelongsTo` 欄位提供巢狀模型字面值，框架會先建立所屬模型。傳回的子模型包含外鍵，且已載入所屬模型。整個所屬鏈和子模型共用同一個交易，任一步驟失敗都會復原新寫入的資料列。傳入已有模型的參照即可重用其主鍵。

也可在關聯欄位中傳入 `Factory<Writer>`，讓所屬模型依工廠狀態產生並執行回呼。

```rust
use openrust::{
    database::{DatabaseResult, eloquent::factories::Factory},
    model::{BelongsTo, create, model},
};

#[model]
pub struct Writer {
    pub id: i64,
    pub name: String,
}

#[model]
pub struct Draft {
    pub id: i64,
    pub title: String,
    pub writer_id: i64,
    #[belongs_to]
    pub writer: BelongsTo<Writer>,
}

pub async fn publish() -> DatabaseResult<Draft> {
    create!(Draft {
        title: "First draft",
        writer: Writer { name: "Morgan" },
    }).await
}

pub async fn draft_for(writer: &Writer) -> DatabaseResult<Draft> {
    Draft::create().title("Second draft").writer(writer).await
}

pub async fn draft_with_factory(writer: Factory<Writer>) -> DatabaseResult<Draft> {
    create!(Draft { title: "Factory draft", writer }).await
}
```

後續設定同一個外鍵會覆寫所屬關聯賦值，並略過原先待執行的所屬模型建立。將一般結構字面值作為純量欄位值時，請用括號將其括起來。

#### 建立模型及其子記錄 {#declared-model-create-child}

為 `HasOne` 欄位傳入一個巢狀模型字面值，為 `HasMany` 欄位傳入字面值清單。框架先插入父模型，再以父鍵填入子記錄的外鍵。傳回的父模型依輸入順序載入新建子記錄，子記錄相符的 `BelongsTo` 欄位也已載入父模型。即使用 `create!` 批次建立父模型，所有寫入也共用同一個交易。

```rust
use openrust::{database::DatabaseResult, model::{BelongsTo, HasMany, HasOne, create, model}};

#[model]
pub struct Writer {
    pub id: i64,
    pub name: String,
    #[has_one]
    pub profile: HasOne<Profile>,
    #[has_many]
    pub drafts: HasMany<Draft>,
}

#[model]
pub struct Profile {
    pub id: i64,
    pub writer_id: i64,
    pub bio: String,
}

#[model]
pub struct Draft {
    pub id: i64,
    pub writer_id: i64,
    pub title: String,
    #[belongs_to]
    pub writer: BelongsTo<Writer>,
}

pub async fn register_writer() -> DatabaseResult<Writer> {
    create!(Writer {
        name: "Morgan",
        profile: Profile { bio: "Editor" },
        drafts: [Draft { title: "First draft" }, Draft { title: "Second draft" }],
    }).await
}

pub async fn register_with_builder() -> DatabaseResult<Writer> {
    Writer::create()
        .name("Morgan")
        .profile(Profile::create().bio("Editor"))
        .drafts([Draft::create().title("First draft")])
        .await
}
```

#### 建立並連結多對多模型 {#declared-model-create-pivot}

將 `BelongsToMany` 關聯作為 `create!` 的目標，可在同一個交易中建立關聯模型並寫入中介表。使用[型別化中間表列](./relationships.md#typed-join-rows)時，可以透過 `joined!` 提供關聯的預設欄位值，也可以為單次建立提供欄位值。

也可以直接給多對多欄位傳入巢狀字面值清單。父模型、關聯模型和中介表列在同一個交易中寫入。一般關聯依輸入順序持有新建的關聯模型。建立完成後載入型別化關聯，即可讀取中介表列及資料庫預設值。明確傳入空清單時，傳回的模型已載入空集合。 對於巢狀建立時省略的必填中介表欄位，請設定資料庫預設值並使用 `#[default]` 標記該欄位。

```rust
use openrust::{database::DatabaseResult, model::{BelongsToMany, create, join_row, joined, model}};

#[model]
pub struct Article {
    pub id: i64,
    #[belongs_to_many(table = "article_labels", foreign_join_key = "article_id", related_join_key = "tag_id")]
    pub labels: BelongsToMany<Tag>,
    #[belongs_to_many(foreign_join_key = "article_id", related_join_key = "tag_id")]
    pub tags: BelongsToMany<Tag, ArticleTag>,
}

#[model]
pub struct Tag {
    pub id: i64,
    pub name: String,
}

#[join_row(table = "article_tag")]
pub struct ArticleTag {
    pub tag_id: i64,
    #[default]
    pub weight: i64,
}

pub async fn article_with_tags() -> DatabaseResult<Article> {
    create!(Article {
        labels: [Tag { name: "News" }, Tag { name: "Releases" }],
        tags: [Tag { name: "Rust" }],
    }).await
}

pub async fn tag(article: &Article) -> DatabaseResult<Tag> {
    let tags = article.tags().with_create_values(joined!(ArticleTag { weight: 1 }))?;
    create!((tags) { name: "Rust" }).await
}

pub async fn featured_tag(article: &Article) -> DatabaseResult<Tag> {
    article.tags().create_with(joined!(ArticleTag { weight: 10 })).name("Featured").await
}
```

型別化關聯的 `create_many` 接受 `Fill` 輸入或建立建構器。每個新模型及其中介表資料列都在同一個批次交易中寫入。任一插入或連結作業失敗時，兩張表的寫入都會復原。

#### 插入及更新型別化資料列 {#declared-model-rows}

使用 `row!` 可為宣告式模型準備一筆資料或一個資料列陣列。欄位支援同名變數簡寫和可空欄位的 `None`，最後可用 `..輸入` 展開 `Fill` 結構。你也可以將 `Fill` 輸入直接傳給 `insert` 或 `upsert`。

```rust
use openrust::{database::DatabaseResult, model::{model, row}};

#[model]
pub struct Reading {
    pub id: i64,
    pub device: String,
    pub value: i64,
}

pub async fn save_readings() -> DatabaseResult<(u64, u64)> {
    let inserted = Reading::insert(row!([
        Reading { device: "east", value: 12 },
        Reading { device: "west", value: 9 },
    ])).await?;

    let affected = Reading::upsert(
        [row!(Reading { device: "east", value: 15 })],
        [Reading::device],
        (Reading::value,),
    ).await?;

    Ok((inserted, affected))
}
```

請為衝突欄位宣告唯一索引。MySQL 會比對任何唯一索引發生的衝突，有變更的衝突資料列計為兩列。更新欄位可使用同型別欄位陣列，或最多六欄的不同型別元組。模型定義了 `updated_at` 時，`upsert` 也會更新衝突資料列的時間戳記。

這兩種方法都會傳回受影響的資料列數量，並略過逐個模型的儲存及事件。空批次無須執行查詢。連續且設定相同欄位的資料列共用一條陳述式。一個批次需要執行多條陳述式時，它們會在同一個交易內執行，後續失敗會復原先前的寫入。插入時省略的欄位會使用資料庫預設值。

### 更新模型值與 JSON 路徑 {#updating-model-values}

並行編輯時，為資料表增加非空整數版本欄，例如初始值為 `0` 的 `lock_version`。在宣告式模型上呼叫 `post.update_if_version("lock_version", expected, values! { title: "新標題" }).await?`。目前主鍵與預期版本同時符合時，資料庫以單一陳述式更新並遞增版本，然後重新讀取執行個體。回傳 `false` 表示未命中，執行個體保留原狀，請重新查詢並處理衝突。所有寫入端須遵守相同版本規則。此入口與 `update_values` 一樣略過模型掛鉤，指定值僅接受簡單欄名，不能指定主鍵或版本欄。重新讀取失敗不代表寫入已回滾。

使用 `update_values` 和 `values!` 讓資料庫計算指定值或更新 JSON 路徑。查詢的 `scalar_subquery()` 可作為單值運算式參與指定。用箭頭分隔巢狀物件的鍵，用 `[n]` 指定陣列元素。SQLite、MySQL 和 PostgreSQL 支援這些 JSON 路徑指定。

```rust
use openrust::{database::{DatabaseResult, Value, query::col, values}, model::model};

#[model]
pub struct Document {
    pub id: i64,
    pub preferences: openrust::config::Value,
    pub score: i64,
}

pub async fn update_document(document: &mut Document) -> DatabaseResult<()> {
    document.update_values(values! {
        "preferences->theme": "dark",
        "preferences->settings->alerts": true,
        "preferences->settings->note": Value::Null,
        "preferences->languages[1]": "de",
        score: (col("score") * 2) + 3,
    }).await
}
```

宣告式模型的 `update_values` 依目前主鍵寫入，再呼叫 `refresh()`。直接寫入會略過模型更新的生命週期鉤子與事件。重新讀取失敗時會傳回讀取錯誤，記憶體中的實例保留先前狀態。在呼叫端的交易之外，已成功的寫入會保留。需要依原主鍵更新並在重新讀取失敗時回滾寫入時，可呼叫 `Model::update_values(&mut document, values)`。加密明文仍透過模型的型別化欄位指定來儲存。

#### 更新查詢選取的列 {#updating-selected-model-rows}

查詢更新會回傳受影響的列數。聯結、篩選、排序與分頁決定要更新的模型主鍵。未明確指定時，框架會補上模型的 `updated_at`。空的指定集合不執行 UPDATE。

```rust
use openrust::database::{query::col, values};
use openrust::model::Model;

let affected = Document::query()?
    .join("write_tags", "write_documents.id", "=", "write_tags.document_id")
    .filter(col("write_tags.label").eq("selected"))
    .order_by_column("write_documents.id", "asc")
    .offset(1)
    .limit(1)
    .update_values(values! { score: col("score") + 7 })
    .await?;
```

### 更新計數器 {#updating-counters}

使用 `increment`、`decrement`、`increment_each` 或 `decrement_each` 原子更新數值屬性。多欄方法接收欄名與步長的映射，回傳受影響的列數。已持久化的模型會觸發 `Updating` 和 `Updated`，並讀回寫入的屬性。未持久化的實例將操作套用至帶有作用域的查詢。

```rust
use openrust::database::{DatabaseResult, eloquent::{Attributes, Model}};

pub async fn record_visit<M: Model>(model: &mut M) -> DatabaseResult<u64> {
    model.increment_each(
        Attributes::from([("visits".into(), 1.into()), ("views".into(), 2.into())]),
        Attributes::new(),
    ).await
}
```

更新實例時，可使用帶有 `Quietly` 後綴的方法抑制模型事件。Eloquent Builder 提供同名的四個運算方法，依查詢作用域批次更新。批次更新會寫入模型的更新時間，呼叫方可以明確提供時間戳記。批次更新不會派發個別模型事件。

```rust
use openrust::database::{DatabaseResult, eloquent::{Attributes, Model}};

pub async fn count_visit_quietly<M: Model>(model: &mut M) -> DatabaseResult<u64> {
    model.increment_quietly("visits", 1_i64, Attributes::new()).await
}
```

在 Eloquent 查詢上使用 `fill_and_insert(rows)`，批次插入前會套用模型預設值、查詢預設屬性、修改器和轉換。建構器補齊缺少的唯一識別碼與時間戳記，保留明確提供的時間戳記，並略過批次賦值保護和模型持久化事件。`fill_and_insert_or_ignore(rows)` 使用驅動程式的忽略插入行為，`fill_and_insert_get_id(row)` 回傳單筆記錄由資料庫產生的 ID。`fill_for_insert(rows)` 僅回傳準備好的屬性。

模型查詢的 `upsert_values(rows, keys, updates)` 接受 `db::IntoRows`，更新項目可以是欄位名稱清單或 `db::Values`。同一批次使用同一時刻補齊缺少的時間戳記。衝突時預設複製傳入的更新時間，明確指定的更新值優先。原本使用 `Vec<Attributes>` 搭配選用更新欄位的呼叫請改用 `upsert`。

## 刪除模型

將主鍵傳給宣告式模型的 `destroy` 方法會載入相符實例，逐筆執行刪除，並回傳實際影響的筆數。缺少的記錄與觀察者取消的刪除計為零。鉤子或資料庫錯誤會停止本次批次操作，已刪除記錄由呼叫端的外層交易決定是否復原。動態主鍵或手動實作的模型可使用 `<Flight as Model>::destroy(keys)`。

```rust
pub async fn remove_selected_flights(ids: &[i64]) -> DatabaseResult<u64> {
    ScheduledFlight::destroy(ids).await
}
```

### 刪除鉤子 {#model-deletion-hooks}

`delete().await?` 消耗宣告式實例並刪除目前主鍵對應的記錄。啟用的 `Hooks::deleting` 在執行 SQL 前運作，回傳錯誤可阻止刪除。`delete_quietly()` 仍會執行鉤子，並抑制模型事件。需要依已持久化的主鍵刪除並保留可變借用時，使用 `Model::delete(&mut instance)`。

```rust
use openrust::{database::{DatabaseError, DatabaseResult}, model::{Hooks, model}};

#[model(hooks)]
pub struct Reservation {
    pub id: i64,
    pub confirmed: bool,
}

impl Hooks for Reservation {
    async fn deleting(&self) -> DatabaseResult<()> {
        if self.confirmed {
            return Err(DatabaseError::InvalidQuery("已确认的预订无法删除"));
        }
        Ok(())
    }
}

pub async fn quietly_remove_reservation(reservation: Reservation) -> DatabaseResult<()> {
    reservation.delete_quietly().await
}
```

使用 `soft_deletes("deleted_at")` 啟用軟刪除。模型查詢預設排除軟刪除記錄，可用 `with_trashed` 或 `only_trashed` 查詢這些記錄，用 `restore` 清除刪除時間，用 `force_delete` 永久刪除。

宣告式模型使用 `#[model(soft_deletes = "deleted_at")]` 並宣告 `deleted_at: Option<openrust::time::Timestamp>`。選項指定主鍵以外的可空欄位，遷移中需建立對應欄位。啟用搜尋同步時，軟刪除會移除索引記錄，還原時會重新檢查索引條件。

## 清理模型 {#pruning-models}

在記錄所屬的服務中實作 `openrust::database::eloquent::ModelPruner`，並在服務提供者以 `app.make::<ModelPruners>().await?.register("app::models::Archive", "app/models/archive.rs", &ArchivePruner)?` 註冊。以 `count` 統計符合條件的記錄，實作 `prune_batch` 按指定上限分批刪除並回傳實際刪除數量。

執行 `./artisan model:prune --pretend` 預演註冊在 `app/models` 下的模型。可使用 `--model=<name>` 精確選擇，也可使用 `--path=<directory>` 和 `--except=<name>` 依來源目錄及名稱篩選。實際清理會派發 `ModelPruningStarting`、包含累計數量的 `ModelsPruned` 和 `ModelPruningFinished`。

需要逐筆清理時，在模型上實作 `Prunable`，並呼叫 `ModelPruners::register_prunable::<Archive>(name, source_file)` 註冊。以 `prunable()` 提供候選查詢，可選的 `pruning()` 鉤子在每筆模型刪除前執行。支援軟刪除的模型會包含已軟刪除的記錄，並永久刪除符合條件的記錄。鉤子回報錯誤會阻止該筆刪除。應用程式報告單筆錯誤後，掃描繼續處理後續主鍵。可直接呼叫 `Archive::prune_all(app, chunk)`，或對已載入的一筆模型呼叫 `prune()`。逐筆進度統計未回報錯誤的呼叫，也包含模型觀察者取消刪除的記錄。

需要在資料庫中批次刪除時，實作 `MassPrunable`，並透過 `ModelPruners::register_mass_prunable::<Archive>(name, source_file)` 註冊。查詢設定的正數上限優先於 `--chunk`，進度按實際刪除筆數累計。批次清理會略過模型實例化和逐筆回呼。支援軟刪除的模型走永久刪除路徑，使用明確的查詢條件。所需的範圍限制應直接寫在 `prunable()` 的查詢中，預演仍會套用全域範圍。可直接呼叫 `<Archive as MassPrunable>::prune_all(app, chunk)`。

## 複製模型 {#replicating-models}

將宣告式模型的 `source.replicate()` 傳給 `create!` 或 `ModelName::create().fill(...)`。複製目前欄位值時省略主鍵、時間戳記和已載入的關聯。`create!` 中明確設定的欄位或 `fill` 之後的設定方法會覆寫複製值。將模型欄位的陣列或元組傳給 `except` 可省略這些欄位，由資料庫填入預設值或 NULL。資料庫連線由建立操作決定。必填的字串主鍵需要提供新值，整數以及型別化 UUID、ULID 主鍵依正常規則產生。

```rust
use openrust::{database::DatabaseResult, model::{create, model}};

#[model]
pub struct ProjectNote {
    pub id: i64,
    pub title: String,
    pub subtitle: Option<String>,
}

pub async fn copy_project_note(source: &ProjectNote) -> DatabaseResult<ProjectNote> {
    create!(ProjectNote { title: "Copy", ..source.replicate().except([ProjectNote::subtitle]) }).await
}
```

需要建立保留來源連線和已載入關聯的未儲存副本時，呼叫 `Model::replicate`。該方法會觸發 `Replicating` 生命週期事件。使用 `Model::replicate_quietly` 跳過該事件，呼叫 `save` 插入副本。

```rust
use openrust::database::{DatabaseResult, eloquent::Model};

async fn copy_without_secret<M: Model>(source: &M) -> DatabaseResult<M> {
    source.replicate(&["secret"]).await
}
```

### 嚴格屬性策略

在應用啟動時透過 `Flight::should_be_strict(&app, true)?` 為模型開啟嚴格策略，也可分別呼叫 `prevent_lazy_loading(&app, enabled)`、`prevent_silently_discarding_attributes(&app, enabled)`、`prevent_accessing_missing_attributes(&app, enabled)`。預設關閉，設定屬於目前應用和模型型別；脫離應用的模型需要透過 `new_instance_on` 關聯應用連線，或在目前應用上下文中使用策略。

嚴格批量賦值遇到被丟棄欄位時回傳 `DatabaseError::MassAssignment`，此前已賦值的欄位保留在實例上。`force_fill`、`force_fill_async` 和 `unguarded` 繼續繞過保護。可覆寫 `handle_discarded_attribute_violation_using` 處理被丟棄欄位，回傳成功表示允許丟棄。

使用 `get_attribute_value` 讀取需要檢查的屬性。開啟防護後，已檢索模型缺少屬性時回傳 `DatabaseError::MissingAttribute`；明確讀取到的 SQL NULL、存取器、未儲存模型和剛建立模型仍依其正常行為處理。可覆寫 `handle_missing_attribute_violation_using` 為未知屬性提供值；原生或列舉轉換器在處理鉤子成功後繼續依空值轉換。`get_attribute` 和 `get_raw_original` 保留底層 `Option` 讀取。延遲載入策略在水合多模型結果時儲存到實例，由隱式關係讀取檢查；切換預設值影響後續水合，模型明確覆寫的 `prevents_lazy_loading` 仍然生效。

### 暫時停用關聯時間戳記更新

`Owner::without_touching(work).await` 在 Future 執行期間抑制該模型型別作為關聯目標的時間戳記更新。匯入 `std::any::TypeId` 後，可用 `Owner::without_touching_on(&[TypeId::of::<Owner>(), TypeId::of::<Team>()], work).await` 指定多個型別。`is_ignoring_touch()` 查詢是否停用關聯時間戳記更新；沒有更新時間戳記的模型也回傳 true。儲存子模型仍寫入其自身屬性並派發模型事件，關聯 Saved 事件和後續關聯遍歷保持正常行為。巢狀作用域在成功、錯誤、恐慌或取消後恢復此前設定，不影響其他任務。

## 查詢作用域

實作 `Scope<Model>` 可重複使用查詢條件。用 `with_scope` 套用它，或在模型的 `global_scopes` 註冊全域作用域。使用 `without_global_scope` 移除指定作用域。以下範例使用上面的 `Flight` 模型，資料表需包含已宣告欄位和時間戳記。

`with_global_scope(name, scope)` 為目前查詢註冊或替換作用域，接收 `Scope<M>` 實作或回傳 `DatabaseResult<()>` 的 `Send + Sync + 'static` 閉包。作用域的 `extend` 鉤子在註冊時執行，`apply` 在套用作用域時執行。`without_global_scopes()` 移除目前已註冊的作用域，之後重新註冊的仍會生效；`without_global_scopes_except(&["tenant"])` 僅保留指定名稱。`removed_scopes()` 保留移除呼叫的順序和重複名稱。註冊表屬於目前查詢，不會改變其他查詢或模型型別。

軟刪除使用相同註冊表。移除其他作用域時需要保留軟刪除篩選，可匯入 `eloquent::SoftDeletingScope` 並將 `std::any::type_name::<SoftDeletingScope>()` 加入保留名單。`only_trashed()` 或 `without_trashed()` 明確加入的條件不會因移除全部已註冊作用域而消失。

`apply_scopes()` 消費模型查詢構造器並回傳已套用作用域的構造器，重複呼叫會再次套用目前註冊項。`get_query()` 消費模型查詢構造器並回傳目前底層查詢，不自動套用尚未執行的作用域；需要這些約束時呼叫 `apply_scopes()?.get_query()`。`set_query(query)?` 替換底層查詢及其舊條件，保留模型作用域與預載入設定。`get_eager_loads()` 借用型別化的 `EagerLoads<M>`，可用 `names()` 讀取關係名稱；`set_eager_loads(loads)` 替換設定，也可設為空。覆寫 `Model::new_eloquent_builder(query)` 可自訂框架傳入的型別化建構器。`Builder::from_query(base)?` 從既有底層查詢建立模型建構器，並解析用於模型水合的連線。工廠回傳框架的型別化 Builder，額外業務方法使用 Rust trait 或包裝型別擴充，不使用執行期類名。

```rust
use openrust::database::{
    Connection, DatabaseResult,
    eloquent::{Attributes, Builder, Scope},
};

struct Active;

impl Scope<Flight> for Active {
    fn apply(&self, query: &mut Builder<'_, Flight>) -> DatabaseResult<()> {
        query.r#where("active", "=", true);
        Ok(())
    }
}

pub async fn save_flight(connection: &Connection) -> DatabaseResult<()> {
    let mut flight = Flight::query_on(connection)
        .create(Attributes::from([
            ("name".into(), "Flight 42".into()),
            ("active".into(), true.into()),
        ]))
        .await?;
    flight.set_attribute("name", "Flight 42A");
    flight.save().await?;

    let mut flights = Flight::query_on(connection);
    flights.with_scope(&Active)?;
    assert_eq!(flights.get().await?.len(), 1);

    flight.delete().await?;
    assert!(flight.trashed());
    flight.restore().await?;
    Ok(())
}
```

## 在交易中寫入模型 {#model-transactions}

將同一可變交易傳給 `save_in_transaction`、`update_in_transaction`、`delete_in_transaction`、`force_delete_in_transaction` 或 `restore_in_transaction`。由呼叫端提交或回復。已有來源連線的模型必須使用該連線的交易。監聽器的 SQL 若要加入同一交易，應實作 `ModelEventListener::handle_in_transaction` 並透過收到的交易執行。現有以連線為基礎的回呼繼續接收池化連線。回復會撤銷資料庫寫入。已反映本次寫入的模型實例應捨棄或重新查詢。

```rust
use openrust::database::{Connection, DatabaseResult, eloquent::Model};

async fn save_in_transaction<M: Model>(
    connection: &Connection,
    model: &mut M,
) -> DatabaseResult<bool> {
    let mut transaction = connection.begin_transaction().await?;
    match model.save_in_transaction(&mut transaction).await {
        Ok(true) => {
            transaction.commit().await?;
            Ok(true)
        }
        Ok(false) => {
            transaction.roll_back(None).await?;
            Ok(false)
        }
        Err(error) => {
            transaction.roll_back(None).await?;
            Err(error)
        }
    }
}
```

## 模型事件 {#model-events}

應用程式啟動時用 `Model::register_model_event` 註冊型別化監聽器。監聽器可以在寫入前修改模型，也可回傳 `ModelEventResponse::Cancel` 取消寫入。成功儲存會觸發 `Saved`，包括屬性未變更的情況。查詢建構器的批次更新與刪除不派送實例事件。使用 `save_quietly`、`delete_quietly`、`force_delete_quietly`、`restore_quietly` 或 `Model::without_events` 在目前非同步呼叫鏈內抑制模型事件。寫入後監聽器的錯誤會回傳給呼叫端，此時資料庫寫入已執行。

```rust
use openrust::{
    database::{
        Connection, DatabaseFuture, DatabaseResult,
        eloquent::{
            Model,
            concerns::{ModelEvent, ModelEventListener, ModelEventResponse},
        },
    },
    foundation::Application,
};

struct RequireTitle;

impl<M: Model> ModelEventListener<M> for RequireTitle {
    fn handle<'a>(
        &'a self,
        _: ModelEvent,
        model: &'a mut M,
        _: &'a Connection,
    ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
        Box::pin(async move {
            Ok(match model.get_attribute("title") {
                Some(openrust::database::Value::Text(title)) if !title.trim().is_empty() => {
                    ModelEventResponse::Continue
                }
                _ => ModelEventResponse::Cancel,
            })
        })
    }
}

fn register<M: Model>(app: &Application) -> DatabaseResult<()> {
    M::register_model_event(app, ModelEvent::Saving, RequireTitle)
}
```

### 對應模型事件 {#mapping-model-events}

實作 `dispatches_events`，依模型目前的生命週期階段建構事件，透過[應用程式派發器](../digging-deeper/events.md)註冊相應監聽器。寫入前監聽器可回傳 `ListenerResponse::Value(Box::new(false))` 取消寫入。沒有回應時回退至一般模型監聽器及觀察者，已處理的回應優先。交易寫入會將目前交易傳給派發器。提交後監聽器收到生命週期事件觸發時建構的自有承載資料。

```rust
use std::sync::Arc;
use openrust::{
    contracts::events::Event,
    database::{Value, eloquent::{Model, ModelMetadata, ModelState, concerns::ModelEvent}},
    events::NamedEvent,
};

struct Flight(ModelState);

impl Model for Flight {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata = ModelMetadata::new("flights").fillable(&["name"]);
        &META
    }

    fn from_state(state: ModelState) -> Self { Self(state) }
    fn state(&self) -> &ModelState { &self.0 }
    fn state_mut(&mut self) -> &mut ModelState { &mut self.0 }
    fn dispatches_events(&self, event: ModelEvent) -> Option<Arc<dyn Event>> {
        let (ModelEvent::Saved, Some(Value::Text(name))) = (event, self.get_attribute("name")) else {
            return None;
        };
        Some(Arc::new(NamedEvent::new("flight.saved", name.clone())))
    }
}
```

### 觀察者 {#observers}

執行 `./artisan make:observer FlightObserver --model=Flight`，在 `app/observers/flight_observer.rs` 產生五個寫入後生命週期方法。宣告模組，並在服務提供者啟動時註冊觀察者。省略 `--model` 會產生一般結構體，使用 `--force` 可覆寫既有檔案。透過 `./artisan stub:publish` 發布並自訂 `observer.rs.stub` 與 `observer.plain.rs.stub`。

用 `Observer<M>` 集中實作模型生命週期方法，在服務提供者啟動時呼叫 `M::observe` 註冊。透過 `EVENTS` 指定要註冊的生命週期方法。方法接收模型及本次操作的資料庫連線，寫入前可回傳 `ModelEventResponse::Cancel` 取消寫入。註冊表由目前應用程式持有。

```rust
use openrust::{
    database::{
        Connection, DatabaseFuture, DatabaseResult,
        eloquent::{Model, Observer, concerns::{ModelEvent, ModelEventResponse}},
    },
    foundation::Application,
};

struct NormalizeTitle;

impl<M: Model> Observer<M> for NormalizeTitle {
    const EVENTS: &'static [ModelEvent] = &[ModelEvent::Saving];

    fn saving<'a>(
        &'a self,
        model: &'a mut M,
        _: &'a Connection,
    ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
        Box::pin(async move {
            if let Some(openrust::database::Value::Text(title)) = model.get_attribute("title") {
                let title = title.trim().to_owned();
                model.set_attribute("title", title);
            }
            Ok(ModelEventResponse::Continue)
        })
    }
}

fn register<M: Model>(app: &Application) -> DatabaseResult<()> {
    M::observe(app, NormalizeTitle)
}
```

#### 觀察者與資料庫交易 {#observers-and-database-transactions}

實作 `ShouldHandleEventsAfterCommit` 並透過 `Model::observe_after_commit` 註冊。使用顯式模型交易時，六個寫入前回呼仍即時執行，可取消寫入。其他回呼等待最外層提交成功。交易或儲存點回復時捨棄對應回呼。無交易時即時執行。Rust 要求模型可複製，並在事件觸發時保留模型狀態。延後回呼失敗時，提交回傳 `DatabaseError::AfterCommit`，資料庫寫入已經提交。

```rust
use openrust::{
    contracts::events::ShouldHandleEventsAfterCommit,
    database::{
        Connection, DatabaseFuture, DatabaseResult,
        eloquent::{Model, Observer, concerns::{ModelEvent, ModelEventResponse}},
    },
    foundation::Application,
};

struct ArticleCommitted;

impl ShouldHandleEventsAfterCommit for ArticleCommitted {}

impl<M: Model> Observer<M> for ArticleCommitted {
    const EVENTS: &'static [ModelEvent] = &[ModelEvent::Created];

    fn created<'a>(
        &'a self,
        _model: &'a mut M,
        connection: &'a Connection,
    ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
        Box::pin(async move {
            connection.insert("INSERT INTO article_audit (action) VALUES (?)", &["created".into()]).await?;
            Ok(ModelEventResponse::Continue)
        })
    }
}

fn register<M: Model + Clone>(app: &Application) -> DatabaseResult<()> {
    M::observe_after_commit(app, ArticleCommitted)
}
```

## 主鍵與單值查詢 {#keys-and-single-values}

`where_key`、`where_key_not`、`or_where_key`、`or_where_key_not` 接收單值、`Vec` 或陣列。整數主鍵列表使用整數條件，字串主鍵列表使用綁定值；正向空列表不符合任何列，反向空列表符合全部列。主鍵欄位帶模型表限定，OR 條件仍受全域作用域約束。字串主鍵模型應覆寫 `get_key_type()` 回傳 `ModelKeyType::String`，此時單值主鍵依字串轉換。傳模型實例時，明確傳入其 `get_key()` 的值。動態條件可用 `eloquent::Key` 表示單值或列表。

```rust
let mut query = User::query()?;
query.where_key([1, 2, 3]).or_where_key_not(4);
let users = query.get().await?;
```

`value(column)` 回傳首個模型的屬性，無結果回傳 `Value::Null`。`value_or_fail(column)` 在無結果時回傳模型不存在錯誤。`sole()` 和 `sole_value(column)` 要求恰好一列：零列回傳模型不存在錯誤，多列回傳 `DatabaseError::MultipleModelsFound`。這些介面經過模型水合，保留存取器、型別轉換、檢索事件與全域作用域。已選欄位不會被覆蓋；只選擇 `id` 後查詢其他屬性，不會自動補查。實際列的欄位為 SQL NULL 時，`value_or_fail` 仍回傳 `Value::Null`。

## 儲存與刪除變體 {#write-variants}

`save_or_fail()` 在模型連線上開啟交易。`update_or_fail(attributes)` 先填入已存在的模型，再在交易中儲存；`delete_or_fail()` 在交易中刪除已存在的模型。事件取消回傳 `false`，SQL 或監聽器錯誤回滾寫入並向上傳播；非同步任務取消也經現有機制釋放並回滾交易。資料庫回滾不會還原模型記憶體中的屬性或存在標記，應捨棄或重新讀取受影響實例。需要共用外層交易時，將同一個可變交易傳給 `save_in_transaction`、`update_in_transaction` 或 `delete_in_transaction`；自訂交易儲存邏輯也在這些型別化鉤子中實作。

`update_quietly(attributes)` 先填入已存在的模型，再抑制實例事件儲存。兩個更新變體對不存在的模型在填入前回傳 `false`；`delete_or_fail` 此時也不會開啟交易。

`save_or_ignore(None)` 插入新模型並忽略唯一衝突，`Some(&["email"])` 指定衝突欄位。發生衝突回傳 `false`，不標記模型已存在，也不觸發 `Created` / `Saved`；插入成功會取得產生的主鍵並發出正常建立事件。對已存在模型呼叫會報錯。該方法復用驅動的插入忽略並回傳能力：PostgreSQL、SQLite 支援；MySQL、SQL Server 對非空插入明確回傳不支援錯誤。該方法不會自動開啟交易，也不會吞掉監聽器錯誤。關閉時間戳且沒有屬性的空模型可能回傳 `true` 而不插入列。

`original` 只在儲存後事件與關聯觸碰成功後，同步最終模型屬性；儲存後監聽器失敗時保留待儲存變化，監聽器成功修改的屬性也納入同步。
