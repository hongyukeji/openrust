# Eloquent 關聯

## 定義關聯

`#[model]` 支援循環宣告，例如作者擁有多篇文章，文章又屬於該作者。宣告式單筆和集合關聯欄位實作 `Send` 與 `Sync`，可用於非同步處理常式和工作。必填和選填的 `MorphTo` 欄位在值型別滿足相應約束時也實作這兩個 trait。可在 `macro_rules!` 展開中宣告 `#[morph]` 列舉。

用明確的鍵宣告 `HasOne`、`HasMany` 或 `BelongsTo`。例如 `HasMany::<Author, Post>::new("id", "author_id")` 將作者主鍵與文章外鍵關聯，`BelongsTo::<Post, Author>::new("author_id", "id")` 描述反向關聯。用 `get_results` 查詢單一模型的關聯結果。

`BelongsTo` 的所屬鍵可使用主鍵以外的欄位。所屬鍵應具唯一性，才能讓兩種載入方式解析到同一筆。若有多筆符合，單一模型延遲載入或 `get_results` 取查詢的第一筆，批次預先載入則為每個所屬鍵保留最後一筆。外鍵為零時正常查詢；外鍵為 NULL 時直接回傳已設定的預設模型，無須查詢。對已宣告列舉轉換的欄位，使用 `set_enum` 可儲存型別化列舉外鍵的底層值。

`BelongsToMany` 接收中介資料表、父模型與關聯模型在中介表的外鍵，以及兩個模型鍵。例如 `BelongsToMany::<Author, Post>::new("author_post", "author_id", "post_id", "id", "id")`。

### 在子模型上自動載入父模型 {#automatically-hydrating-parent-models-on-children}

在 `HasMany` 或 `HasOne` 使用 `chaperone("author")`，將父模型快取到各子模型。`MorphMany` 和 `MorphOne` 快取帶有關聯別名的 `MorphTarget`。Rust 明確指定反向關聯名稱。子模型共用省略已載入關聯的父模型快照，讀取反向關聯無須查詢，關聯圖也不會形成參照循環。`inverse` 是同一入口的別名，可用 `without_chaperone` 或 `without_inverse` 關閉。

```rust
use openrust::database::eloquent::{Model, relations::HasMany};

pub fn posts<P: Model, R: Model>() -> HasMany<P, R> {
    HasMany::new("id", "author_id").chaperone("author")
}
```

### 帶作用域的關聯 {#scoped-relationships}

在關聯的 `constrain` 閉包中呼叫 `with_attributes`，為建立的模型提供預設屬性。傳入 `true` 同時加入等值查詢條件，傳入 `false` 僅提供預設屬性。模型明確設定的屬性優先。直接和多型關聯仍會設定各自的父鍵和類型。

```rust
use openrust::database::eloquent::{Attributes, Model, relations::HasMany};

pub fn featured_posts<P: Model, R: Model>() -> HasMany<P, R> {
    HasMany::new("id", "author_id").constrain(|query| {
        query.with_attributes(
            Attributes::from([("featured".into(), true.into())]),
            true,
        )
    })
}
```

### 設定所屬模型 {#associating-an-owner}

透過 `.named("author")` 指定 `BelongsTo` 的快取名稱。`associate` 使用傳入模型設定外鍵並快取目前的快照。`associate_key` 直接設定外鍵並使該快取項目失效，下次存取時重新查詢。`dissociate` 及其別名 `disassociate` 將外鍵設為空值，並快取已載入的空關聯。其他已載入關聯仍可讀取。呼叫 `save().await?` 儲存子模型。

```rust
use openrust::database::{DatabaseResult, eloquent::{Model, relations::BelongsTo}};

pub async fn set_author<P: Model, A: Model>(post: &mut P, author: &A) -> DatabaseResult<()> {
    let relation = BelongsTo::new("author_id", "id").named("author");
    relation.associate(post, author)?;
    post.save().await?;
    Ok(())
}
```

### 比較關聯模型 {#comparing-related-models}

使用 `is` 和 `is_not` 判斷候選模型是否符合單值關聯。傳入宣告端模型和 `Some(candidate)`，候選為空時傳 `None`。`BelongsTo`、`MorphTo` 及一般 `HasOne`、`MorphOne` 在記憶體中比較關聯鍵、資料表和連線。`MorphTo` 先解析儲存的別名。`HasOne`、`MorphOne` 和 `HasOneThrough` 呼叫時使用 `.await?`。穿透關聯和多選一使用 SQL 存在查詢確認候選。

```rust
use openrust::database::eloquent::{Model, relations::BelongsTo};

pub fn is_author<P: Model, A: Model>(post: &P, author: &A) -> bool {
    BelongsTo::new("author_id", "id").is(post, Some(author))
}
```

### 預設關聯模型

可在 `BelongsTo`、`HasOne`、`HasOneThrough` 或 `MorphOne` 上呼叫 `with_default`，在缺少關聯記錄時提供未儲存的模型。閉包接收新模型和父模型。用 `|_, _| {}` 可保留框架初始化的屬性。`HasOne` 會預填外鍵，`MorphOne` 還會預填型別別名。可從已載入關聯讀取預設實例。關聯存在與計數查詢仍以資料庫記錄為準。

```rust
use openrust::database::eloquent::{Model, relations::BelongsTo};

pub fn author_with_default() -> BelongsTo<Post, Author> {
    BelongsTo::new("author_id", "id").with_default(|author: &mut Author, _| {
        author.set_attribute("name", "Guest author");
    })
}
```

對 `MorphTo` 關聯，為需要預設值的別名登記型別化 `with_default`。閉包接收未儲存的目標和父模型。外鍵為空或找不到相符資料列時，已儲存的別名選擇自己的預設模型。用 `default_for_missing_type` 為型別為空的記錄明確選擇已登記的預設模型。外鍵存在但別名未知時仍回傳錯誤。

```rust
use openrust::database::{DatabaseResult, eloquent::{Model, relations::MorphTo}};

pub fn subject_with_default<P: Model, T: Model>() -> DatabaseResult<MorphTo<P>> {
    MorphTo::new("subject_type", "subject_id")
        .target::<T>("post", "id")
        .with_default::<T>("post", |post, _| {
            post.set_attribute("title", "Unavailable");
        })?
        .default_for_missing_type("post")
}
```

### 從一對多中選一

使用 `one` 轉換 `HasMany` 或 `MorphMany`，再使用 `latest_of_many`、`oldest_of_many` 或 `of_many`。未指定欄位時，最新和最早方法使用關聯模型主鍵。依其他欄位排序且值相同時，預設選擇主鍵最大的記錄，也能指定其他規則。`where_candidates` 在排序前篩選候選記錄。SQL 最小值和最大值會略過空值，排序欄位全為空值時該父模型沒有結果。

若要依多個欄位選取，可傳入切片，例如 `oldest_of_many(&["score", "id"])`。由左至右比較，每個明確指定的欄位都套用該快捷方法的聚合。清單省略主鍵時，最後以最大主鍵決勝。明確傳入空切片也會選取最大主鍵。傳入 `None` 時，直接依該快捷方法的方向選取主鍵。

延遲載入、預先載入、`where_has` 和 `with_count` 使用相同的父模型分組選取規則。資料庫為各排序欄位計算分組最小值或最大值。PostgreSQL 原生 UUID 主鍵應在模型上宣告為 `uuid::Uuid`，或啟用模型的 UUID 主鍵設定，讓資料庫直接依 UUID 排序。

```rust
use openrust::database::{
    Connection, DatabaseResult,
    eloquent::{Collection, Model, relations::HasMany},
};

pub async fn authors_with_top_post<Author: Model, Post: Model>(
    connection: &Connection,
) -> DatabaseResult<Collection<Author>> {
    let posts = HasMany::<Author, Post>::new("id", "author_id");
    Author::query_on(connection)
        .with_named("top_post", posts.one().latest_of_many(&["score", "id"]))
        .order_by_column("id", "asc")
        .get_collection()
        .await
}
```

### 穿透一對一和一對多

用 `HasOneThrough` 或 `HasManyThrough` 經由中間模型查詢。建構函式依序接收中間模型的外鍵、最終模型的外鍵、父模型的本機鍵和中間模型的本機鍵。例如透過作者的文章查詢留言。中間模型和最終模型使用同一個執行 JOIN 的資料庫連線。

預設排除已軟刪除的中間記錄。用 `with_trashed_parents` 將它們納入查詢，最終模型本身的軟刪除作用域仍然生效。

```rust
use openrust::database::{
    Connection, DatabaseResult,
    eloquent::{Collection, Model, relations::HasManyThrough},
};

pub async fn authors_with_comments(connection: &Connection) -> DatabaseResult<Collection<Author>> {
    let comments = HasManyThrough::<Author, Post, Comment>::new("author_id", "post_id", "id", "id");
    Author::query_on(connection).with_named("comments", comments).order_by_column("id", "asc").get_collection().await
}
```

透過 `Model::through(local).has(distant)` 重用既有關聯鍵。兩段關聯皆傳入型別化描述符。任一段為多值時回傳 `HasManyThrough`，兩段皆為單值時回傳 `HasOneThrough`。如果中介關聯是多型關聯，組合會保留其中介類型條件。附加查詢條件可在回傳的穿透關聯上設定。

```rust
use openrust::database::eloquent::{Model, relations::{HasMany, HasManyThrough}};

pub fn comments<P: Model, I: Model, R: Model>(
    posts: HasMany<P, I>,
    comments: HasMany<I, R>,
) -> HasManyThrough<P, I, R> {
    P::through(posts).has(comments)
}
```

### 從穿透一對多中選一

用 `one` 將 `HasManyThrough` 轉為穿透單值關聯，再呼叫 `latest_of_many`、`oldest_of_many` 或 `of_many`。每個父模型的所有合格中間記錄共同參與排序。用 `where_candidates` 在排序前篩選最終模型。中間模型和最終模型各自的軟刪除規則仍然生效。

```rust
use openrust::database::{
    Connection, DatabaseResult,
    eloquent::{Collection, Model, relations::HasManyThrough},
};

pub async fn authors_with_latest_comment(connection: &Connection) -> DatabaseResult<Collection<Author>> {
    let comments = HasManyThrough::<Author, Post, Comment>::new("author_id", "post_id", "id", "id");
    Author::query_on(connection)
        .with_named("latest_comment", comments.one().latest_of_many(None))
        .order_by_column("id", "asc")
        .get_collection()
        .await
}
```

### 多型關聯

用 `MorphOne` 或 `MorphMany` 依 ID 和類型別名查詢子模型。用 `MorphTo` 解析反向關聯，並明確登錄每個別名對應的模型類型。預先載入依類型分組查詢。用 `get_relation::<Option<MorphTarget>>("subject")` 讀取載入結果，再對目標呼叫 `downcast_ref::<Post>()`。

每個已登錄別名可指定自己的所屬鍵。空字串類型沒有目標，可使用已設定的預設模型。文字別名 `"0"` 與其他已登錄別名一樣可正常解析。所屬鍵有重複值時，直接讀取或單一模型延遲載入使用查詢第一筆，預先載入在各別名內依鍵保留最後一筆。

```rust
use openrust::database::{
    Connection, DatabaseResult,
    eloquent::{Collection, Model, relations::MorphTo},
};

pub async fn comments_with_subjects<Comment: Model, Author: Model, Post: Model>(
    connection: &Connection,
) -> DatabaseResult<Collection<Comment>> {
    let subjects = MorphTo::<Comment>::new("subject_type", "subject_id")
        .target::<Author>("author", "id")
        .target::<Post>("post", "id");
    Comment::query_on(connection).with_named("subject", subjects).order_by_column("id", "asc").get_collection().await
}
```

`MorphToMany` 在中介資料表讀寫時使用類型欄位。反向查詢時交換中介資料表的兩個鍵參數，繼續使用同一類型別名。可透過 `MorphPivot` 讀取中介資料表欄位。

### 型別化多型別名 {#typed-morph-aliases}

用 `#[morph]` 宣告允許的目標模型。每個變體持有一個模型，所有目標共用同一種主鍵型別。資料庫別名預設使用模型名稱的蛇形寫法，可用 `#[model(morph = "…")]` 指定儲存值。別名重複或鍵型別不相同會導致編譯失敗。

```rust
use openrust::{
    database::{DatabaseResult, eloquent::factories::Factory},
    model::{MorphMany, MorphOne, MorphTo, MorphType, create, model, morph, update},
};

#[morph]
pub enum Subject {
    Article(Article),
    Video(Video),
}

#[model]
pub struct Article {
    pub id: i64,
    pub headline: String,
    #[morph_many(Activity::subject)]
    pub activity: MorphMany<Activity>,
    #[morph_one(Activity::subject, latest_of_many)]
    pub latest_activity: MorphOne<Option<Activity>>,
}

#[model(morph = "clip")]
pub struct Video {
    pub id: i64,
    pub caption: String,
}

#[model]
pub struct Activity {
    pub id: i64,
    pub subject_type: MorphType<Subject>,
    pub subject_id: i64,
    pub previous_type: Option<MorphType<Subject>>,
    pub previous_id: Option<i64>,
    #[morph_to]
    pub subject: MorphTo<Subject>,
    #[morph_to]
    pub previous: MorphTo<Option<Subject>>,
}

pub async fn record_video(video: &Video) -> DatabaseResult<Activity> {
    create!(Activity { subject: video }).await
}

pub async fn record_new_video(caption: String) -> DatabaseResult<Activity> {
    create!(Activity {
        subject: create!(Video { caption }),
    }).await
}

pub async fn reassign(activity: &mut Activity, subject: &Subject) -> DatabaseResult<()> {
    update!((*activity) { subject, previous: None }).await
}

pub async fn record_fixture() -> DatabaseResult<Activity> {
    let video = Factory::<Video>::new(|| [("caption".into(), "Demo".into())].into());
    create!(Activity { subject: video }).await
}

pub async fn channel_subject(activity: &Activity) -> DatabaseResult<Option<Subject>> {
    activity.subject().first().await
}

pub async fn activity_with_subject(id: i64) -> DatabaseResult<Activity> {
    Activity::query().with(Activity::subject).find_or_fail(id).await
}

pub async fn publish_article() -> DatabaseResult<Article> {
    create!(Article {
        headline: "Launch",
        activity: [Activity {}],
    }).await
}
```

透過 `MorphType::of::<Model>()` 繫結已宣告的別名，透過 `MorphType::parse` 驗證外部輸入。資料庫中的別名超出列舉範圍時，讀取會失敗。`Subject::find` 依型別和主鍵查找，記錄不存在時回傳 `None`。

在 `<欄位>_type` 和 `<欄位>_id` 兩欄旁宣告 `#[morph_to]`。使用 `with(Activity::subject)` 批次預先載入所屬模型，或呼叫 `activity.subject().first()` 讀取單筆。選用關聯使用 `MorphTo<Option<Subject>>`，並將對應兩欄都宣告為可空。必填關聯在預先載入時發現所屬模型缺失會報錯。

宣告式關聯的每個鏈式 `morph_with` 或 `query` 呼叫只接受多型列舉中列出的模型。可由 Rust 推斷建構器型別，需要明確標註時使用 `MorphEager<Activity, Subject>`。

可傳入列舉中模型的參考或 `Subject` 值的參考來指定既有的所屬模型。`create!` 和 `update!` 一起寫入別名和主鍵。建立和實例更新會回填關聯，查詢批次更新會為符合條件的記錄寫入兩欄。將選用關聯設定為 `None` 會清空兩欄。巢狀建立的所屬模型和子模型會在同一筆交易中寫入。

可傳入 `Factory<Video>` 作為所屬模型，由工廠依定義和狀態產生記錄。工廠可以重用同一連線上的既有模型。後續設定 `subject_id` 時會略過工廠。巢狀工廠和子模型在同一連線的交易中寫入。

#### 宣告多型子關聯 {#declared-morph-children}

在 `Subject` 列舉中的模型上使用 `#[morph_many(Activity::subject)]` 或 `#[morph_one(Activity::subject)]`。參照的所屬欄位決定型別欄和外鍵欄，包含透過 `#[column]` 對應的資料庫欄名。巢狀建立會設定兩欄，並載入新建的子模型及其反向所屬模型。透過已繫結的關聯直接寫入也會設定兩欄。

`latest_of_many`、`oldest_of_many` 和 `of_many(Activity::id, max)` 會在父模型的型別和主鍵範圍內選出一筆記錄。如果選取結果可能為空，請使用 `MorphOne<Option<Activity>>`。

### 自訂多型類型 {#custom-polymorphic-types}

使用 `MorphMap::morph_map` 註冊應用程式別名，或使用 `enforce_morph_map` 要求模型解析別名前先註冊。`get_morph_class` 回傳模型的第一個別名。未強制映射時，未註冊的模型使用 Rust 型別名稱。`target_mapped` 為已編譯的目標模型接入所有已註冊的別名，包括合併映射時保留的舊別名。`MorphOne::mapped`、`MorphMany::mapped` 和 `MorphToMany::mapped` 在讀寫中使用模型所屬應用程式的別名。仍可使用明確指定別名的描述符。

```rust
use openrust::{
    database::{Connection, DatabaseResult, eloquent::{
        Model, relations::{MorphMap, MorphMapEntry, MorphTo},
    }},
    foundation::Application,
};

pub fn subjects<P: Model, R: Model>(
    app: &Application,
    connection: &Connection,
) -> DatabaseResult<MorphTo<P>> {
    MorphMap::enforce_morph_map(app, [MorphMapEntry::model::<R>("post")], true)?;
    MorphTo::new("subject_type", "subject_id").target_mapped::<R>(connection, "id")
}
```

### 設定多型關聯 {#associating-polymorphic-models}

使用 `named("subject")` 為 `MorphTo` 指定關聯名稱，設定後即可讀取該關聯。`associate` 設定別名及擁有者鍵，並快取傳入模型的快照。`dissociate` 將兩欄設為空值，並快取已載入的空關聯。呼叫 `save().await?` 持久化父模型。其他已載入關聯仍可讀取。未命名的描述符沿用清除關聯快取的行為。

關聯賦值使用該別名登錄的所屬鍵，零值也會寫入。只選取部分所屬欄位時，關聯賦值和批次比對皆須保留該鍵。所屬鍵缺少、為 NULL、型別不受支援，或類型別名為空時，呼叫會在修改子模型與關聯快取前回傳錯誤。

```rust
use openrust::database::{DatabaseResult, eloquent::{Model, relations::MorphTo}};

pub async fn set_subject<P: Model, T: Model>(parent: &mut P, post: &T) -> DatabaseResult<()> {
    let subject = MorphTo::new("subject_type", "subject_id")
        .named("subject")
        .target::<T>("post", "id");
    subject.associate(parent, "post", post)?;
    parent.save().await?;
    Ok(())
}
```

### 動態關聯 {#dynamic-relationships}

在服務提供者的 `boot` 方法中，透過 `Model::resolve_relation_using` 登記具名解析器。閉包接收目前的模型，並回傳明確指定鍵的關聯描述符。登錄表依應用程式隔離。相同模型型別及名稱重新登記後，後續載入使用新的解析器。

```rust
use openrust::{
    database::{DatabaseResult, eloquent::{DynamicRelation, Model, relations::BelongsTo}},
    foundation::Application,
};

type CustomerRelation = BelongsTo<Order, Customer>;

fn register(app: &Application) -> DatabaseResult<()> {
    Order::resolve_relation_using(app, "customer", |_| {
        CustomerRelation::new("customer_id", "id")
    })
}

fn eager_customer() -> DynamicRelation<CustomerRelation> {
    DynamicRelation::new("customer")
}
```

使用 `get_dynamic_relation_or_load` 讀取並快取結果，或將 `DynamicRelation` 傳給 `with_named`、`load_named` 和 `load_missing_named`。Rust 需要明確指定描述符型別。解析器可為每個模型實例選擇不同查詢約束，因此動態預先載入可能逐一查詢各父模型。已水合模型依其資料庫連線所屬的應用程式解析。

註冊的關聯支援存在查詢時，可將同一個描述符傳給 `where_has`、`where_doesnt_have`、`has_count` 和 `with_count_named`。解析器收到的是查詢連線上的未儲存模型，因此查詢條件需在沒有個別父模型記錄時也能建立。

```rust
async fn orders_with_customer(
    connection: &openrust::database::Connection,
) -> DatabaseResult<openrust::database::eloquent::Collection<Order>> {
    let customer = eager_customer();
    Order::query_on(connection).where_has(&customer)?.get_collection().await
}
```

組合模型需要共用具名解析器時，可透過 `inherit_relation_using` 明確登錄後備解析。第一個閉包提供基礎模型，第二個閉包將關聯調整為新的父模型型別。`HasMany::for_parent` 會保留鍵和查詢條件。本模型的登錄優先，後備解析在同一應用程式內進行，循環解析會回傳錯誤。

```rust
use openrust::database::eloquent::relations::HasMany;

fn inherit_items(app: &Application) -> DatabaseResult<()> {
    SpecialOrder::inherit_relation_using(
        app,
        "items",
        |order| Order::from_state(order.state().clone()),
        HasMany::<Order, Item>::for_parent,
    )
}
```

## 查詢關聯是否存在

`has` 和 `where_has` 保留存在符合關聯記錄的父模型。`where_doesnt_have` 保留沒有符合記錄的父模型。這些方法在同一資料庫連線使用相關子查詢。`with_where_has` 使用同一個關聯進行篩選及預先載入。

`has_count` 將關聯記錄數與指定數字比較。對 `MorphTo` 使用 `where_has_morph`、`where_doesnt_have_morph` 或 `has_morph_count` 時，明確傳入類型別名。`morph_with_count` 登錄目標類型，並為目標模型本身的關聯載入計數。

用 `where_has_path("posts.comments")` 篩選至少有一篇文章含留言的作者。用 `where_doesnt_have_path` 篩選沒有完整相符鏈的作者，包含沒有文章的作者。`has_path_count("posts.comments", ">=", 2)` 要求至少有一篇文章包含兩則留言。前面各段判斷存在，計數只比較最後一段。在模型的 `named_relations()` 中透過 `nested` 登錄可查詢的描述符。

具名多型路徑的缺失篩選也會比對類型為空、目標不存在或被作用域排除的記錄。

### 依關聯欄位篩選 {#filtering-by-related-columns}

向 `where_relation` 或 `where_doesnt_have_relation` 傳入型別化關聯、欄位、比較運算子和值。缺失變體比對沒有任何關聯資料列符合條件的父模型。`with_where_relation` 也會預載入符合條件的關聯資料列。`or_where…` 變體為父查詢加入替代條件。對於 `MorphTo` 關聯，使用 `where_morph_relation` 或 `where_morph_doesnt_have_relation`，並傳入目標表含所選欄位的已登記別名。

```rust
use openrust::database::{
    Connection, DatabaseResult,
    eloquent::{Collection, Model, relations::HasMany},
};

pub async fn authors_with_visible_posts<A: Model, P: Model>(
    connection: &Connection,
    posts: HasMany<A, P>,
) -> DatabaseResult<Collection<A>> {
    A::query_on(connection)
        .with_where_relation("posts", posts, "published", "=", true)?
        .get_collection()
        .await
}
```

### 篩選命名關聯路徑 {#filtering-named-relationship-paths}

用 `where_relation_path` 和 `where_doesnt_have_relation_path` 對已登記路徑的最後一段套用條件。OR 變體將完整路徑條件與父查詢組合。`where_relation_path_with` 的閉包接收一組條件和末級表限定名，自關聯時該限定名可能是別名。用 `with_where_relation_path` 或 `with_where_relation_path_with` 將相同條件用於末級預載入。前面的關聯照常載入。路徑經過多型關聯時，適用的已登記目標須支援剩餘路徑和相關欄位。

```rust
use openrust::database::{DatabaseResult, eloquent::{Builder, Model}};

pub fn matching_posts<M: Model>(
    query: Builder<'static, M>,
) -> DatabaseResult<Builder<'static, M>> {
    query.with_where_relation_path("posts.comments", "approved", "=", true)
}
```

使用非同步方法 `where_relation_path_all` 或 `where_doesnt_have_relation_path_all`，先找出已儲存的別名，再套用末層欄位條件。`with_where_relation_path_all` 和 `with_where_relation_path_all_with` 在篩選與預先載入間共用這次找到的別名。找到的每種目標都必須支援剩餘路徑。探索過程直接讀取模型資料表，獨立於父查詢的篩選和作用域。該查詢建構器隨後沿用這組別名。

```rust
use openrust::database::{DatabaseResult, eloquent::{Builder, Model}};

pub async fn approved_subject_comments<M: Model>(
    query: Builder<'static, M>,
) -> DatabaseResult<Builder<'static, M>> {
    query.with_where_relation_path_all("subject.comments", "approved", "=", true).await
}
```

### 查詢所有多型目標型別

使用非同步方法 `where_has_morph_all`、`where_doesnt_have_morph_all` 和 `has_morph_count_all` 對應萬用字元查詢。這些方法先從模型表讀取不同的多型別名，目前查詢的篩選條件和作用域不參與這次讀取。請在關聯上註冊已儲存的別名。查詢缺少目標的記錄時，`where_doesnt_have_morph_all` 也會比對型別為空的記錄。

```rust
use openrust::database::{
    Connection, DatabaseResult,
    eloquent::{Collection, Model, relations::MorphTo},
};

pub async fn comments_with_existing_subject(connection: &Connection) -> DatabaseResult<Collection<Comment>> {
    let subjects = MorphTo::<Comment>::new("subject_type", "subject_id")
        .target::<Author>("author", "id")
        .target::<Post>("post", "id");
    Comment::query_on(connection)
        .where_has_morph_all(&subjects)
        .await?
        .order_by_column("id", "asc")
        .get_collection()
        .await
}
```

### 按關聯模型身分篩選

用 `where_belongs_to` 傳入型別化關聯和所屬模型切片，依設定的所屬鍵比較外鍵。用 `where_attached_to` 查找透過多對多關聯連接的記錄。多型關聯可用 `identity` 取得型別和所屬鍵，再傳給 `where_morphed_to` 或 `where_not_morphed_to`。僅按別名篩選時用 `where_morph_type`，傳入 `None` 查找型別為空的記錄。

用 `or_where_belongs_to`、`or_where_attached_to`、`or_where_morphed_to` 或 `or_where_not_morphed_to` 將關聯身分作為前述條件的替代條件。`where_attached_to` 和 `or_where_attached_to` 也接受 `MorphToMany` 描述符，並套用中介資料表的多型型別條件。全域作用域與軟刪除篩選繼續生效。

```rust
use openrust::database::{
    Connection, DatabaseResult,
    eloquent::{Collection, Model, relations::MorphTo},
};

pub async fn comments_for_subjects(
    connection: &Connection, author: &Author, post: &Post,
) -> DatabaseResult<Collection<Comment>> {
    let subjects = MorphTo::<Comment>::new("subject_type", "subject_id")
        .target::<Author>("author", "id")
        .target::<Post>("post", "id");
    Comment::query_on(connection)
        .where_morphed_to(&subjects, &[subjects.identity("author", author)?, subjects.identity("post", post)?])?
        .get_collection()
        .await
}
```

## 聚合關聯模型

用 `with_count_named`、`with_exists_named`、`with_sum_named`、`with_avg_named`、`with_min_named` 或 `with_max_named` 在父模型查詢中選出關聯屬性。範例回傳 `posts_count`、`posts_exists` 和 `posts_sum_score`。可用 `"posts as published_count"` 指定別名。先呼叫父模型的 `select`，再新增聚合。空集合的總和為 `Null`，存在結果為布林值。

```rust
use openrust::database::{
    Connection, DatabaseResult,
    eloquent::{Collection, Model, relations::HasMany},
};

pub async fn authors_with_post_totals(connection: &Connection) -> DatabaseResult<Collection<Author>> {
    let posts = HasMany::<Author, Post>::new("id", "author_id");
    Author::query_on(connection)
        .with_count_named("posts", &posts)?
        .with_exists_named("posts", &posts)?
        .with_sum_named("posts", &posts, "score")?
        .order_by_column("id", "asc")
        .get_collection()
        .await
}
```

### 延後載入關聯彙總 {#deferred-aggregate-loading}

對已載入模型呼叫 `load_count`、`load_exists`、`load_sum`、`load_avg`、`load_min` 或 `load_max`。用 `load_aggregates` 可在一次查詢中讀取多個值。彙總結果寫入原始屬性，其他尚未儲存的修改仍保留為髒值。

```rust
use openrust::database::{
    DatabaseResult,
    eloquent::{Model, RelationAggregate, RelationAggregateQuery, relations::HasMany},
};

pub async fn load_post_totals<P: Model, R: Model>(author: &mut P) -> DatabaseResult<()> {
    let posts = HasMany::<P, R>::new("id", "author_id");
    author.load_aggregates(&[
        RelationAggregateQuery::new("posts", &posts, RelationAggregate::Count),
        RelationAggregateQuery::new("posts", &posts, RelationAggregate::Exists),
    ]).await
}
```

### 預設關聯計數

在模型中實作 `Model::with_default_counts`，讓讀取模型時預設帶上關聯計數。它對應 `$with_count` 屬性。計數和模型共用一次 SELECT。明確呼叫 `select` 會取代預設投影。

```rust
fn with_default_counts(query: Builder<'static, Self>) -> DatabaseResult<Builder<'static, Self>> {
    query.with_count_named("posts", &HasMany::<Self, Post>::new("id", "author_id"))
}
```

### 依多型目標預先載入 {#morph-target-eager-loading}

用 `morph_with` 為已註冊的目標別名宣告型別化預先載入，也可用 `morph_with_paths` 指定已登記的路徑。同一目標型別和擁有者鍵上的預先載入可與既有約束及 `morph_with_count` 組合。未知別名或型別不符時，`morph_with` 回傳錯誤。

```rust
use openrust::database::{
    DatabaseResult, eloquent::{Model, relations::{HasMany, MorphTo}},
};

pub fn configure_subjects<M: Model, P: Model, C: Model>() -> DatabaseResult<MorphTo<M>> {
    MorphTo::new("subject_type", "subject_id")
        .target::<P>("post", "id")
        .morph_with::<P>("post", |loads| {
            loads.with("comments", HasMany::<P, C>::new("id", "post_id"))
        })
}
```

### 軟刪除的多型目標 {#soft-deleted-morph-targets}

在 `MorphTo` 上使用 `with_trashed()`、`without_trashed()` 或 `only_trashed()`。這些選項作用於宣告軟刪除欄位的載入目標。混合目標中未宣告軟刪除欄位的模型照常載入。框架先套用這些選項，再套用各目標約束。鏈式呼叫會疊加明確的未刪除或已刪除條件。後續呼叫 `with_trashed()` 會移除預設作用域並保留這些明確條件。

```rust
use openrust::database::eloquent::{Model, relations::MorphTo};

pub fn subject_including_deleted<M: Model, P: Model, A: Model>() -> MorphTo<M> {
    MorphTo::new("subject_type", "subject_id")
        .target::<P>("post", "id")
        .target::<A>("author", "id")
        .with_trashed()
}
```

### 載入多型目標分組

用 `load_morph` 重新載入指定目標群組的型別化關聯，或用 `load_morph_paths::<Post>("subject", &subjects, "post", &["comments.post"])` 重新載入已登記的路徑。父模型關聯和 JSON 輸出均可讀取新結果，已持有的目標參照仍指向舊快照。模型與集合均支援這兩個方法。用 `load_morph_count`、`load_morph_aggregate` 或 `load_morph_aggregates` 將延後查詢的彙總值寫回已快取的多型目標，之後可從父模型關聯和 JSON 輸出讀取。每次呼叫選擇一個別名，同一別名的多個彙總依主鍵批次合併查詢，其他別名保留各自的值。單一模型也支援 `load_morph_aggregate` 和 `load_morph_aggregates`。

單模型還提供 `load_morph_max`、`load_morph_min`、`load_morph_sum`、`load_morph_avg`，依序傳入 `(name, morph, alias, related_name, relation, column)`。四個方法復用 `load_morph_aggregate` 的型別化目標與聚合機制，保留關聯模型全域作用域；無關聯列回傳 SQL NULL，空目標或其他目標分組維持原狀。`"comments as total"` 可指定結果屬性名。數值型別由驅動決定，查詢失敗時保留原快取目標快照。

```rust
use openrust::database::{
    DatabaseResult, Value,
    eloquent::{Collection, relations::{HasMany, MorphTo}},
};

pub async fn author_post_counts_for_subjects(comments: &mut Collection<Comment>) -> DatabaseResult<Vec<Value>> {
    let subjects = MorphTo::<Comment>::new("subject_type", "subject_id")
        .target::<Author>("author", "id")
        .target::<Post>("post", "id");
    let posts = HasMany::<Author, Post>::new("id", "author_id");
    let authors = comments.load_morph_count("subject", &subjects, "author", "posts", &posts).await?;
    Ok((0..authors.all().len())
        .filter_map(|index| authors.get_attribute(index, "posts_count").cloned())
        .collect())
}
```

```rust
use openrust::database::{
    DatabaseResult,
    eloquent::{Collection, Model, RelationAggregate, RelationAggregateQuery, relations::{HasMany, MorphTo}},
};

pub async fn load_subject_paths<M: Model, T: Model>(
    parents: &mut Collection<M>,
    subjects: &MorphTo<M>,
) -> DatabaseResult<()> {
    parents.load_morph_paths::<T>("subject", subjects, "post", &["comments.post"]).await
}

pub async fn load_subject_totals<M: Model, T: Model, R: Model>(
    parents: &mut Collection<M>,
    subjects: &MorphTo<M>,
    children: &HasMany<T, R>,
) -> DatabaseResult<()> {
    parents.load_morph_aggregates("subject", subjects, "post", &[
        RelationAggregateQuery::new("comments as has_comments", children, RelationAggregate::Exists),
        RelationAggregateQuery::new("comments", children, RelationAggregate::Count),
    ]).await
}
```

## 預先載入

### 依型別化關聯方法載入 {#typed-eager-loading}

在模型的 `named_relations` 中註冊型別化關聯。例如使用 `nested_method("posts", Self::posts, Self::posts_relation)` 註冊文章關聯，`posts` 是模型方法，`posts_relation` 建立其關聯描述器。反向多型關聯方法使用 `morph_to_method` 註冊。

```rust
use openrust::database::{DatabaseResult, eloquent::Collection};
use openrust::model::{Model, Relation};

pub async fn authors() -> DatabaseResult<Collection<Author>> {
    Author::query()?
        .with((Author::posts.with(Post::comments), Author::mentor))
        .with(Author::posts.with(Post::tags))
        .order_by_column("id", "asc")
        .get_collection()
        .await
}
```

`with` 和 `load` 接受一個關聯方法或最多包含八個方法的元組。匯入 `Relation` 後，可在關聯方法上指定子關聯。重複宣告同一個型別化關聯會合併其子關聯。需要明確提供關聯描述器和快取名稱時，使用 `with_named` 或 `load_named`。

將關聯名稱與描述符傳給 `with_named`。父鍵不超過 500 個時，兩次 SELECT 即可查出作者及文章。載入會保留父模型順序，沒有文章的作者會得到空結果。範例中的 `Author` 和 `Post` 實作了 [Model](./getting-started.md)。

```rust
use openrust::database::{
    Connection, DatabaseResult,
    eloquent::{Collection, Model, relations::HasMany},
};

pub async fn authors_with_posts(connection: &Connection) -> DatabaseResult<Collection<Author>> {
    Author::query_on(connection)
        .with_named("posts", HasMany::<Author, Post>::new("id", "author_id"))
        .order_by_column("id", "asc")
        .get_collection()
        .await
}
```

使用 `get_relation::<RelatedCollection<Post>>("posts")` 讀取已載入文章。多值關聯對每個父模型呼叫關聯模型的 `new_collection`，用 `keys` 和 `get_by_key` 存取集合鍵。非清單鍵在 JSON 中保留為物件鍵。集合持有 `Arc<T>` 快照，呼叫端可保留已載入的模型。單筆關聯使用 `Option<Arc<T>>`。關聯名稱不存在表示尚未載入。查詢後使用 `load` 載入已註冊的方法，或使用 `load_named` 載入明確提供的描述器。

透過 `into_iter` 或 `to_base` 消費已啟用自動預載入的集合後，移出的模型共享同批模型快照。首次存取缺少的關聯時批次查詢。查詢完成後，其他模型可透過 `relation_loaded`、`get_relation` 和 JSON 序列化直接看到各自的結果，無需另行載入。明確取消關聯載入，或修改模型屬性、連線後，下次存取會直接查詢該模型。

```rust
use openrust::database::{
    DatabaseResult,
    eloquent::{Collection, Model, relations::HasMany},
};

pub async fn moved_author_post_counts<Author: Model, Post: Model>(
    authors: Collection<Author>,
) -> DatabaseResult<Vec<usize>> {
    let posts = HasMany::<Author, Post>::new("id", "author_id");
    let mut counts = Vec::new();
    for mut author in authors.with_relationship_autoloading() {
        counts.push(author.get_relation_or_load("posts", &posts).await?.len());
    }
    Ok(counts)
}
```

### 查詢已繫結的子關聯 {#bound-child-query}

宣告為 `HasMany` 或 `MorphMany` 的方法會傳回已限定父模型的查詢。可直接呼叫 `filter`、`order_by`、`first`、`sole`、`cursor` 或 `paginate`。讀取、更新與刪除均受父鍵和 `MorphMany` 類型別名約束，以 `|` 組合條件時也一樣。接受 `RelationBuilder` 的程式碼可呼叫 `query()` 轉換。需要明確傳入父模型的既有關聯 API 可透過 `descriptor()` 呼叫。

允許傳回空結果時使用 `first()`。要求恰好符合一筆記錄時使用 `sole()`，零筆或多筆都會傳回錯誤。

```rust
use openrust::database::DatabaseResult;
use openrust::model::{HasMany, model, update};

#[model]
pub struct Author {
    pub id: i64,
    #[has_many]
    pub posts: HasMany<Post>,
}

#[model]
pub struct Post {
    pub id: i64,
    pub author_id: i64,
    pub title: String,
    pub published: bool,
}

pub async fn publish(author: &Author, title: &str) -> DatabaseResult<u64> {
    update!(author.posts().filter(Post::title.eq(title) & Post::published.eq(false)) {
        published: true,
    })
    .await
}

pub async fn add_draft(author: &Author, title: &str) -> DatabaseResult<Post> {
    author.posts().query().create().title(title).published(false).await
}

pub async fn first_post(author: &Author) -> DatabaseResult<Option<Post>> {
    author.posts().order_by(Post::id).first().await
}

pub async fn only_post(author: &Author) -> DatabaseResult<Post> {
    author.posts().sole().await
}
```

可透過查詢上的 `create()`、`create!` 或 `create_many()` 建立記錄。外鍵和多型類型由關聯寫入，覆寫呼叫端為這兩欄提供的值。`filter` 限定查詢符合的記錄，其餘建立欄位由呼叫端提供。

### 統計已繫結的關聯及讀取型別化欄位 {#bound-relation-terminals}

可以直接在已繫結的子關聯上呼叫 `count()`，也可以在加入查詢條件後呼叫。它統計查詢傳回的記錄數，計入分組、限制和偏移量。使用 `count_column(column)` 統計指定欄位的非空值。

宣告為 `HasOne` 或 `MorphOne` 的方法會傳回已繫結的查詢，可直接呼叫 `first()`、`sole()`、`cursor()` 和型別化的 `value()`。`sole()` 要求恰好符合一筆記錄。直接在該查詢上更新時最多影響一筆。需要明確傳入父模型的關聯 API 可透過 `descriptor()` 呼叫。

可用 `latest_of_many`、`oldest_of_many` 或 `of_many(Review::id, max)` 選取一筆記錄。宣告中的型別化 `filter = ...` 先限定候選記錄，呼叫時追加的 `filter(...)` 在選列後生效。`value()` 在沒有相符記錄時傳回 `None`，相符記錄的欄位值為 `NULL` 時傳回 `Some(None)`。需要資料庫 `Value` 時使用 `value_column(column)`。

```rust
use openrust::database::DatabaseResult;
use openrust::model::{HasMany, HasOne, model};

#[model]
pub struct Book {
    pub id: i64,
    #[has_many]
    pub reviews: HasMany<Review>,
    #[has_one]
    pub review: HasOne<Option<Review>>,
    #[has_one(latest_of_many, filter = Review::published.eq(true))]
    pub latest_published_review: HasOne<Option<Review>>,
}

#[model]
pub struct Review {
    pub id: i64,
    pub book_id: i64,
    pub published: bool,
    pub summary: Option<String>,
}

pub async fn published_count(book: &Book) -> DatabaseResult<u64> {
    book.reviews().filter(Review::published.eq(true)).count().await
}

pub async fn published_summary(book: &Book) -> DatabaseResult<Option<Option<String>>> {
    book.review().filter(Review::published.eq(true)).value(Review::summary).await
}

pub async fn latest_review(book: &Book) -> DatabaseResult<Review> {
    book.latest_published_review().sole().await
}
```

### 透過 `BelongsTo` 查詢所屬模型 {#bound-belongs-to}

已繫結的 `BelongsTo` 方法依目前模型的外鍵查詢所屬模型。`first()` 傳回第一筆相符記錄。`sole()` 要求恰好符合一筆記錄，並分別回報沒有記錄和符合多筆記錄。外鍵為 `NULL` 時查詢結果為空。

可用 `query()`、`filter` 或 `order_by` 繼續建構查詢。查詢上的讀取、更新和刪除始終受原外鍵約束，使用 `OR` 條件時也是如此。`create()`、`create!` 和 `create_many()` 在同一資料庫連線上建立獨立的所屬模型。若要變更發票所屬的帳戶，請關聯新模型後儲存發票。

```rust
use openrust::database::DatabaseResult;
use openrust::model::{BelongsTo, model};

#[model]
pub struct Account {
    pub id: i64,
    pub name: String,
    pub enabled: bool,
}

#[model]
pub struct Invoice {
    pub id: i64,
    pub account_id: Option<i64>,
    #[belongs_to]
    pub account: BelongsTo<Option<Account>>,
}

pub async fn account(invoice: &Invoice) -> DatabaseResult<Account> {
    invoice.account().sole().await
}

pub async fn enabled_account_name(invoice: &Invoice) -> DatabaseResult<Option<String>> {
    invoice.account().filter(Account::enabled.eq(true)).value(Account::name).await
}
```

### 宣告穿越關聯 {#declared-through-relations}

使用 `#[has_many_through]` 或 `#[has_one_through]` 指定第一跳與第二跳的關聯方法。每一跳都是未宣告選取記錄的 `HasMany`、`HasOne`、`MorphMany` 或 `MorphOne`。穿越關聯會繼承兩跳的鍵、篩選和多型類型。在穿越關聯宣告上使用 `latest_of_many`、`oldest_of_many` 或 `of_many` 選取記錄。

實例方法會傳回跨兩張關聯表的查詢，可直接呼叫 `sole()`、`cursor()` 或 `paginate()`。用模型方法預先載入或統計。即使 `Deployment` 也有 `name` 欄位，`Environment::name` 仍指向中間表。宣告中的型別化篩選會先限定候選記錄，查詢上追加的篩選在選列後生效。

需要明確傳入父模型的關聯 API 可透過 `descriptor()` 呼叫。建立部署記錄時使用 `environment.deployments()`。透過專案的穿越關聯建立記錄時，錯誤會指出應使用的中間關聯。

```rust
use openrust::database::{DatabaseResult, eloquent::Collection};
use openrust::model::{HasMany, HasManyThrough, HasOneThrough, model};

#[model]
pub struct Project {
    pub id: i64,
    #[has_many]
    pub environments: HasMany<Environment>,
    #[has_many_through(Project::environments, Environment::deployments)]
    pub deployments: HasManyThrough<Deployment>,
    #[has_one_through(
        Project::environments,
        Environment::deployments,
        latest_of_many,
        filter = Environment::name.eq("production")
    )]
    pub latest_deployment: HasOneThrough<Option<Deployment>>,
}

#[model]
pub struct Environment {
    pub id: i64,
    pub project_id: i64,
    pub name: String,
    #[has_many]
    pub deployments: HasMany<Deployment>,
}

#[model]
pub struct Deployment {
    pub id: i64,
    pub environment_id: i64,
    pub name: String,
}

pub async fn production(project: &Project) -> DatabaseResult<Collection<Deployment>> {
    project.deployments().filter(Environment::name.eq("production")).get().await
}

pub async fn latest_production(project: &Project) -> DatabaseResult<Deployment> {
    project.latest_deployment().sole().await
}
```

### 為關聯方法加入查詢約束 {#typed-relation-query}

在已註冊的關聯方法或巢狀預先載入宣告上呼叫 `query`，篩選關聯模型、排序或分頁。回呼在建立宣告時執行一次。查詢在載入關聯時執行，使用關聯解析出的連線。回呼也可以傳回明確指定連線的查詢。

```rust
use openrust::database::{DatabaseResult, eloquent::Collection};
use openrust::model::{Model, Relation};

pub async fn ranked_posts() -> DatabaseResult<Collection<Author>> {
    Author::query()?
        .with(Author::visible_posts.with(Post::tags).query(|posts| {
            posts.order_by_column("id", "desc").offset(1).limit(1)
        }))
        .order_by_column("id", "asc")
        .get_collection()
        .await
}
```

多值關聯的限制和偏移量依每個父模型套用。重複宣告同一關聯時，使用最後一個帶約束的宣告提供的查詢條件，並合併各宣告的子關聯。使用 `load_missing` 時，條件只作用於尚未載入該關聯的模型。

### 依關聯是否存在篩選 {#typed-relation-existence}

將 `Author::posts` 這類已登錄的方法傳給 `has` 或 `doesnt_have`。使用 `has_where` 或 `doesnt_have_where` 判斷關聯記錄是否符合條件。關聯方法的 `exists()` 和 `exists_where(condition)` 傳回可交給 `filter` 的條件，也可以用 `&` 或 `|` 組合，用 `!` 反轉。

```rust
use openrust::database::{DatabaseResult, eloquent::Collection, query::col};
use openrust::model::{Model, Relation};

pub async fn authors_with_comment() -> DatabaseResult<Collection<Author>> {
    Author::query()?
        .has_where(Author::posts, Post::comments.exists_where(col("id").eq(100)))
        .get_collection()
        .await
}
```

巢狀條件篩選至少有一篇文章包含留言 `100` 的作者。透過 `morph_to_method` 登錄的反向多型關聯可用 `has` 和 `doesnt_have` 檢查已儲存類型及對應記錄是否存在。若傳入 `&author.posts()` 這類描述符實例，請使用 `where_has` 或 `where_doesnt_have`。

### 依多型目標類型篩選 {#typed-morph-target}

匯入 `MorphRelation` 後可使用透過 `morph_to_method` 登錄的關聯方法。`Source::target.exists()` 檢查任一已登錄類型是否有現存目標，`Source::target.is(&post)` 則以設定中的類型別名及目標鍵比對指定文章。用 `of::<Post>()` 將條件限定到某一目標模型類型。

```rust
use openrust::database::{DatabaseResult, eloquent::Collection, query::col};
use openrust::model::{Model, MorphRelation, Relation};

pub async fn sources_with_post() -> DatabaseResult<Collection<Source>> {
    Source::query()?
        .filter(
            Source::target.of::<Post>()
                .exists_where(Post::comments.exists_where(col("id").eq(100))),
        )
        .get_collection()
        .await
}
```

`doesnt_have(Source::target.of::<Post>())` 保留類型為文章且目標已缺少的記錄。`doesnt_have_where` 也會保留關聯文章不符合條件的記錄。若也需要比對其他類型及類型為空的記錄，可用 `!Source::target.of::<Post>().exists()` 反轉。指定的目標模型若未在關聯中登錄，查詢會回傳錯誤。

### 依多型目標類型預先載入 {#typed-morph-eager}

使用 `MorphRelation::morph_with` 加入目標模型的子關聯，用 `query::<Target>` 設定該目標的查詢。可以在傳回的 `MorphEager` 上接續呼叫，也可以把各項宣告分別傳給 `with`。

```rust
use openrust::database::{DatabaseResult, eloquent::Collection, query::col};
use openrust::model::{Model, MorphRelation};

pub async fn sources_with_relations() -> DatabaseResult<Collection<Source>> {
    Source::query()?
        .with(Source::target.morph_with(Post::comments).morph_with(Author::posts))
        .with(Source::target.query::<Post>(|posts| posts.filter(col("id").eq(10))))
        .order_by_column("id", "asc")
        .get_collection()
        .await
}
```

回呼在建立宣告時執行一次。同一目標類型的重複宣告會合併子關聯，並採用最後提供的查詢約束。`load_missing` 會載入尚未載入的目標，也會為已快取的目標補載指定的子關聯。目標篩選只會套用到本次補載的目標。

### 依關聯記錄數篩選及排序 {#typed-relation-count}

在已登錄的關聯方法上呼叫 `count()`，即可將關聯記錄數作為運算式。`count_where` 只計算符合條件的記錄。用 `eq`、`ne`、`lt`、`le`、`gt`、`ge` 或 `between` 比較計數，用 `asc()` 或 `desc()` 為 `order_by` 指定方向。直接將計數傳給 `order_by` 時依遞增順序排列。

```rust
use openrust::database::{DatabaseResult, eloquent::Collection, query::col};
use openrust::model::{Model, Relation};

pub async fn authors_by_post_count() -> DatabaseResult<Collection<Author>> {
    Author::query()?
        .filter(Author::posts.count_where(col("id").lt(50)).ge(2))
        .order_by(Author::posts.count().desc())
        .get_collection()
        .await
}
```

資料庫會在父模型查詢中計算這些計數。範例篩選至少有兩篇編號小於 50 的文章的作者，再依作者的文章總數遞減排列。

### 載入關聯計數和存在結果 {#typed-relation-projections}

匯入 `openrust::model::ModelList` 後，可在 `Vec` 或模型切片上呼叫 `load`、`load_missing`、`load_count` 和 `load_exists`。對局部切片呼叫時，只更新其中的模型。

將已登錄的關聯方法或由這些方法組成的元組傳給 `with_count` 和 `with_exists`。結果寫入 `posts_count`、`posts_exists` 等屬性。沒有相符記錄的父模型會得到 `0` 和 `false`。讀取這些屬性之後，仍可透過 `load` 或 `load_missing` 載入關聯記錄。

已有模型或集合可用 `load_count` 和 `load_exists` 接受相同的關聯宣告。

```rust
use openrust::database::{DatabaseResult, eloquent::Collection, query::col};
use openrust::model::{Model, Relation};

pub async fn authors_with_aggregates() -> DatabaseResult<Collection<Author>> {
    Author::query()?
        .with_count((
            Author::posts,
            Author::mentor,
            Author::visible_posts.query(|posts| posts.filter(col("id").gt(10))),
        ))
        .with_exists((Author::posts, Author::mentor))
        .order_by("id")
        .get_collection()
        .await
}
```

框架先讀取父模型，再依比對鍵分組統計關聯記錄。`query` 的篩選條件會套用到聚合，排序、分頁及子關聯預先載入則用於讀取關聯記錄。明確呼叫父查詢的 `select` 時保留關聯比對的父模型鍵。若要依計數排序父查詢，可將 `Author::posts.count().desc()` 傳給 `order_by`。若要在父查詢中選出帶自訂別名的計數，使用 `with_count_named`。

### 彙總型別化關聯欄位 {#typed-relation-column-aggregates}

`with_sum`、`with_avg`、`with_min` 和 `with_max` 接受關聯方法和型別化欄位。結果可透過 `posts_sum_score`、`posts_max_published` 等模型屬性讀取。沒有符合的值時，總和為零，平均值和極值為 `Null`。整數總和為 `i64`，平均值為 `f64`，十進位總和沿用模型的十進位序列化。可繼續個別載入關聯記錄。

在同一連線上，直接子關聯的 `with_exists`、`with_min` 和 `with_max` 可以在父模型查詢中計算。多對多和穿越關聯的 `with_exists` 也可在該查詢中計算。父模型明確使用 `select` 時，結果會在所選欄位之外加入聚合屬性。

取得父模型後，`load_exists`、`load_min` 和 `load_max` 可以在同一連線上按單一關聯鍵查詢，或批次查詢多個鍵。跨連線關聯及需要分組的查詢使用分組載入。

```rust
use openrust::database::{DatabaseResult, eloquent::Collection};
use openrust::model::{Column, Model};

pub async fn authors_with_scores() -> DatabaseResult<Collection<Author>> {
    const SCORE: Column<Post, Option<i64>> = Column::new("score");
    Author::query()?
        .with_sum(Author::posts, SCORE)
        .with_avg(Author::posts, SCORE)
        .get_collection()
        .await
}
```

可在已有的模型、集合或 `ModelList` 上呼叫對應的 `load_sum`、`load_avg`、`load_min` 或 `load_max`。[型別化中間表列](#typed-join-rows)提供可用於關聯篩選和彙總的欄位常數。明確的描述元和 SQL 別名由對應的 `*_named` 方法提供。

### 依方法補載缺少的關聯 {#typed-load-missing}

在模型或集合上呼叫 `load_missing`，傳入已註冊的關聯方法、元組或巢狀載入宣告。每一層只查詢尚未載入該關聯的模型。已載入的父關聯仍參與下一層，因此可為先前載入的文章補載缺少的留言與標籤。某一層全部載入時不會送出查詢，已快取的空結果也算已載入。

```rust
use openrust::database::{DatabaseResult, eloquent::Collection};
use openrust::model::Relation;

pub async fn add_post_details(authors: &mut Collection<Author>) -> DatabaseResult<()> {
    authors
        .load_missing(Author::posts.with((Post::comments, Post::tags)))
        .await
}
```

在集合中明確傳入快取名稱和關聯描述器時，使用 `load_missing_named`。依已註冊的字串路徑補載時，使用 `load_missing_paths`。

### 依路徑巢狀預先載入 {#nested-eager-loading}

在每一級模型的 `named_relations()` 中登錄對應關聯，再將 `posts.comments` 這類路徑傳給 `with_paths`。同一次呼叫中，共用前綴的路徑重用父級查詢。既有模型或集合可用 `load_paths`。未知或格式錯誤的路徑會回傳錯誤。

在模型或集合上呼叫 `load_missing_paths(&["posts.comments"])`，可沿已登錄路徑補齊缺少的關聯。已載入結果會保留，包括空結果。缺少的後代會批次載入，多型目標依型別分組，根模型序列化時可讀到新增結果。需要補齊共用關聯模型的後代時，ORM 會在關聯快取中安裝新快照，先前持有的 `Arc` 仍指向舊快照。

末級缺少的關聯需要篩選時，請使用 `load_missing_path_with`。閉包接收分組查詢條件和末級關聯的資料表限定名稱，可搭配該路徑的欄位選擇。已載入的結果會保留，包括空結果。多型路徑的閉包須使用每個可達目標皆具備的欄位。

```rust
use openrust::database::{DatabaseResult, eloquent::{Collection, Model}};

pub async fn fill_selected_comments<M: Model>(
    authors: &mut Collection<M>,
    comment_id: i64,
) -> DatabaseResult<()> {
    authors
        .load_missing_path_with("posts.comments:id,subject_id,body", move |conditions, table| {
            conditions.r#where(&format!("{table}.id"), "=", comment_id)
        })
        .await
}
```

一次設定多條路徑時，將多個 `MissingRelation` 項目傳給 `load_missing_paths_with`。各項目可設定各自的謂詞，多條路徑共用的父關聯只批次載入一次。路徑重複時，在同一條件群組中先套用後宣告的謂詞，再套用先宣告的謂詞。

```rust
use openrust::database::{DatabaseResult, eloquent::{Collection, MissingRelation, Model}};

pub async fn fill_post_relations<M: Model>(
    authors: &mut Collection<M>,
    comment_id: i64,
) -> DatabaseResult<()> {
    authors
        .load_missing_paths_with([
            MissingRelation::new("posts.author"),
            MissingRelation::new("posts.comments:id,subject_id,body").constrain(
                move |conditions, table| conditions.r#where(&format!("{table}.id"), "=", comment_id),
            ),
        ])
        .await
}
```



用 `NamedRelations::morph_to` 登錄後，`subject.details` 支援預先載入、存在、缺失和末級計數。每個已登錄目標都須宣告 `details`，各目標可使用不同的關聯型別。預先載入依目標別名分批，缺失查詢包含空值或找不到目標的記錄。子關聯名稱不同時，可使用各目標的型別化設定。

使用非同步的 `where_has_path_all`、`where_doesnt_have_path_all` 或 `has_path_count_all`，可在建立查詢前探索每個多型路徑段實際儲存的別名。探索查詢從模型資料表讀取不同別名，獨立於外層查詢的篩選及作用域。只有找到的目標需要宣告子路徑，遇到已儲存但未登錄的別名會回傳錯誤。

```rust
use openrust::database::{
    Connection, DatabaseResult,
    eloquent::{Collection, Model, NamedRelations, relations::HasMany},
};

// In the Model implementation for Author:
fn named_relations() -> NamedRelations<Self> {
    NamedRelations::default().nested("posts", || HasMany::<Self, Post>::new("id", "author_id"))
}

// Post registers "comments" in its own namedRelations implementation.
async fn authors_with_comments(connection: &Connection) -> DatabaseResult<Collection<Author>> {
    Author::query_on(connection).with_paths(&["posts.comments"])?.get_collection().await
}
```

### 預先載入指定欄位 {#eager-loading-specific-columns}

在每條路徑的末級關聯名稱後加冒號，再列出逗號分隔的欄位。若需選擇中間關聯的欄位，將中間關聯另外列出。保留模型比對與下一層載入所需的主鍵和外鍵。多型關聯的各目標均須具有所選欄位。`load_missing_paths` 保留已載入的關聯值。

同一次呼叫中，中間關聯的顯式欄位設定放在巢狀路徑前後皆有效。如果同一路徑重複指定欄位，採用首次顯式設定。`load_missing_paths` 會保留既有關聯載入時使用的欄位。

```rust
use openrust::database::{Connection, DatabaseResult, eloquent::{Collection, Model}};

pub async fn authors_with_selected_columns<A: Model>(
    connection: &Connection,
) -> DatabaseResult<Collection<A>> {
    A::query_on(connection)
        .with_paths(&["posts:id,author_id,title", "posts.comments:id,subject_id,body"])?
        .get_collection()
        .await
}

pub async fn fill_missing_comments<A: Model>(
    authors: &mut Collection<A>,
) -> DatabaseResult<()> {
    authors
        .load_missing_paths(&["posts:id,author_id", "posts.comments:id,subject_id,body"])
        .await
}
```

### 預設預先載入

在模型中實作 `Model::with_default_relations`，宣告預設載入的型別化關聯。它對應框架模型的 `$with` 屬性。

```rust
fn with_default_relations(relations: EagerLoads<Self>) -> EagerLoads<Self> {
    relations.with("posts", HasMany::<Self, Post>::new("id", "author_id"))
}
```

單次查詢可用 `without` 移除指定關聯，或用 `with_only` 取代本次預先載入清單。用 `with` 宣告同名關聯時，只覆寫目前查詢中該關聯的定義。

```rust
use openrust::database::{
    Connection, DatabaseResult,
    eloquent::{Collection, Model, relations::HasMany},
};

pub async fn authors_with_only_mentees(connection: &Connection) -> DatabaseResult<Collection<Author>> {
    Author::query_on(connection)
        .with_only(|relations| relations.with("mentees", HasMany::<Author, Author>::new("id", "mentor_id")))
        .order_by_column("id", "asc")
        .get_collection()
        .await
}
```

### 約束預先載入

用 `constrain` 設定關聯模型的查詢，並在閉包中使用 `with` 預先載入巢狀關聯。範例先篩選作者，再載入符合的文章及每篇文章的作者。關聯查詢中的 `limit` 和 `offset` 依父模型分別套用。用 `order_by` 指定每組記錄的順序。

直接、穿透與多對多關聯預先載入時，資料庫依各父模型分別套用限制和位移。載入結果保留 Pivot 屬性，模型中不包含用來計算順序的列號。

```rust
use openrust::database::{
    Connection, DatabaseResult,
    eloquent::{Collection, Model, relations::{BelongsTo, HasMany}},
};

pub async fn authors_with_matching_posts<Author: Model, Post: Model>(
    connection: &Connection,
) -> DatabaseResult<Collection<Author>> {
    let posts = HasMany::<Author, Post>::new("id", "author_id").constrain(|mut query| {
        query.r#where("title", "like", "First%");
        query.with_named("author", BelongsTo::<Post, Author>::new("author_id", "id"))
    });

    Author::query_on(connection).with_where_has("posts", posts)?.get_collection().await
}
```

### 自動預先載入

在集合上呼叫 `with_relationship_autoloading` 後，透過非同步 `get_relation_or_load` 讀取模型的型別化關聯。首次存取尚未載入的關聯時，框架對目前集合執行批次載入。後續存取會沿用已載入的值，包含空結果。可讓模型的 `Model::automatically_eager_load_relationships` 回傳 `true` 來預設啟用。

透過 `model_at(index)` 從集合借用模型，再在模型上呼叫 `get_relation_or_load`。索引超出範圍時回傳 `None`。非同步載入期間持有集合的可變借用，借用結束後可從同一集合的其他模型讀取已載入的值。

```rust
use openrust::database::{
    Connection, DatabaseResult,
    eloquent::{Model, relations::HasMany},
};

pub async fn author_post_counts(connection: &Connection) -> DatabaseResult<Vec<usize>> {
    let mut authors = Author::query_on(connection)
        .order_by_column("id", "asc")
        .get_collection()
        .await?
        .with_relationship_autoloading();
    let posts = HasMany::<Author, Post>::new("id", "author_id");
    let mut counts = Vec::with_capacity(authors.len());
    for index in 0..authors.len() {
        if let Some(mut author) = authors.model_at(index) {
            counts.push(author.get_relation_or_load("posts", &posts).await?.len());
        }
    }
    Ok(counts)
}
```

### 批次載入關聯鏈

從已啟用自動預載入的集合移出的模型呼叫 `get_relation_or_load` 時，回傳的關聯模型也能繼續批次載入。預先載入的關聯同樣適用，多型目標依別名分組。需要在借用結束後保留關聯模型時，可複製狀態來建構獨立模型。獨立模型共用批次。新載入的後代關聯也可透過已連結的 `Arc` 模型讀取，序列化根模型時同樣可見。直接修改屬性只影響目前擁有的模型。

```rust
use openrust::database::{
    DatabaseResult,
    eloquent::{Collection, Model, relations::HasMany},
};

pub async fn moved_post_comment_counts<Author: Model, Post: Model, Comment: Model>(
    authors: Collection<Author>,
) -> DatabaseResult<Vec<usize>> {
    let posts = HasMany::<Author, Post>::new("id", "author_id");
    let comments = HasMany::<Post, Comment>::new("id", "post_id");
    let mut counts = Vec::new();
    for mut author in authors.with_relationship_autoloading() {
        for post in author.get_relation_or_load("posts", &posts).await? {
            let mut post = Post::from_state(post.state().clone());
            counts.push(post.get_relation_or_load("comments", &comments).await?.len());
        }
    }
    Ok(counts)
}
```

在從集合借用的模型上呼叫 `related_model_at` 可存取單個關聯模型。啟用自動預載入後，該模型缺少的關聯會在同一父關聯下的所有關聯模型上批次載入，結果寫回根集合，供後續讀取和序列化。關閉自動預載入時，存取遵循所選模型的延遲載入規則。關聯為空或位置超出範圍時回傳 `None`。

```rust
use openrust::database::{
    DatabaseResult,
    eloquent::{Collection, Model, relations::HasMany},
};

pub async fn first_comment_count<Author: Model, Post: Model, Comment: Model>(
    authors: &mut Collection<Author>,
) -> DatabaseResult<usize> {
    let posts = HasMany::<Author, Post>::new("id", "author_id");
    let comments = HasMany::<Post, Comment>::new("id", "post_id");
    let Some(mut author) = authors.model_at(0) else {
        return Ok(0);
    };
    let Some(mut post) = author.related_model_at("posts", &posts, 0).await? else {
        return Ok(0);
    };
    Ok(post.get_relation_or_load("comments", &comments).await?.len())
}
```

用 `related_models` 開啟經單值或多值關聯取得的模型批次。它沿用已載入的值。在批次上呼叫 `get_relation_or_load`，可跨批次讀取下一層關聯，也可以繼續呼叫 `related_models` 深入下一層。批次讀取的結果在該批次存續期間快取。共享實例只出現一次，空關聯不會加入模型。

查詢診斷記錄發起本層批次讀取的呼叫位置，也包括用 `morph_models` 選擇下一組多型模型時的呼叫。沿用已載入的關聯不會再次查詢。

```rust
use openrust::database::{
    DatabaseResult,
    eloquent::{Collection, relations::HasMany},
};

pub async fn count_post_comments(authors: &mut Collection<Author>) -> DatabaseResult<usize> {
    let posts = HasMany::<Author, Post>::new("id", "author_id");
    let comments = HasMany::<Post, Comment>::new("id", "post_id");
    let mut posts = authors.related_models("posts", &posts).await?;
    Ok(posts.related_models("comments", &comments).await?.all().len())
}
```

借用的關聯模型可以繼續呼叫 `related_model_at` 或 `morph_model`，每一層都保留對根集合的存取。例如，從留言的多型目標取出文章，再取出文章的作者並讀取其文章。首次存取缺少的關聯會在根集合範圍內批次載入該層，結果供後續讀取和序列化。

父關聯為多型關聯時，在借用的根模型上呼叫 `morph_model::<Post>("subject", &subjects, "post")`。此方法驗證別名和目標型別，目前根模型沒有該別名的目標時回傳 `None`。首次存取缺少的關聯時，自動預載入僅批次處理所選別名的目標，結果寫回根集合。

```rust
use openrust::database::{
    DatabaseResult,
    eloquent::{Collection, Model, relations::{BelongsTo, HasMany, MorphTo}},
};

pub async fn first_subject_author_post_count<Root: Model, Post: Model, Author: Model>(
    roots: &mut Collection<Root>,
) -> DatabaseResult<usize> {
    let subjects = MorphTo::<Root>::new("subject_type", "subject_id")
        .target::<Post>("post", "id");
    let author = BelongsTo::<Post, Author>::new("author_id", "id");
    let posts = HasMany::<Author, Post>::new("id", "author_id");
    let Some(mut root) = roots.model_at(0) else {
        return Ok(0);
    };
    let Some(mut post) = root.morph_model::<Post>("subject", &subjects, "post").await? else {
        return Ok(0);
    };
    let Some(mut author) = post.related_model_at("author", &author, 0).await? else {
        return Ok(0);
    };
    Ok(author.get_relation_or_load("posts", &posts).await?.len())
}
```

### 禁止延遲載入

覆寫 `Model::prevents_lazy_loading`，可在讀取已儲存模型的關聯時阻止隱式單筆查詢。已載入關聯、明確呼叫 `load` 和集合自動批次載入仍可使用。預設策略允許未儲存或剛建立的模型載入關聯。

```rust
impl Model for User {
    fn prevents_lazy_loading(&self) -> bool {
        true
    }
}
```

可覆寫 `handle_lazy_loading_violation_using` 處理型別化的 `DatabaseError::LazyLoadingViolation`。記錄違規後回傳 `Ok(())`，即可繼續執行查詢。

```rust
use openrust::database::{Connection, DatabaseResult, eloquent::{Model, relations::HasMany}};

pub async fn author_post_count(connection: &Connection, id: i64) -> DatabaseResult<usize> {
    let mut author = Author::query_on(connection).find_or_fail(id).await?;
    let posts = HasMany::<Author, Post>::new("id", "author_id");
    author.load_named("posts", &posts).await?;
    Ok(author.get_relation_or_load("posts", &posts).await?.len())
}
```

## 依中介資料表欄位篩選 {#filtering-queries-via-intermediate-table-columns}

用 `where_pivot` 比較欄位值，以 `where_pivot_in` 或 `where_pivot_not_in` 比對清單，以 `where_pivot_between` 或 `where_pivot_not_between` 比對包含端點的區間，以 `where_pivot_null` 或 `where_pivot_not_null` 檢查空值。對應的 `or_where_pivot…` 方法在同一歸屬與多型範圍內組合條件。篩選適用於關聯載入、存在性查詢，以及更新、解除關聯與同步時對既有記錄的選取。

在 `BelongsToMany` 或 `MorphToMany` 上，用 `where_pivot_with` 和 `or_where_pivot_with` 新增分組條件。閉包接收查詢 `Conditions`，可傳給可重用的作用域函式。群組中未限定的欄位引用中介表，巢狀群組也適用。

```rust
use openrust::database::{
    eloquent::{Model, relations::BelongsToMany},
    query::Conditions,
};

fn active(conditions: Conditions) -> Conditions {
    conditions.r#where("muted", "=", false)
}

pub fn visible_members<P: Model, R: Model>() -> BelongsToMany<P, R> {
    BelongsToMany::new("project_user", "project_id", "user_id", "id", "id")
        .where_pivot("role", "=", "admin")
        .or_where_pivot_with(active)
}
```


用 `with_pivot_value` 加入等值篩選，並於 `attach` 或 `sync` 建立關聯時填入同一個值。明確寫入的屬性優先。預設值必須非空，且不能覆寫關聯鍵。

```rust
use openrust::database::{DatabaseResult, eloquent::{Model, relations::BelongsToMany}};

pub fn approved_roles<U: Model, R: Model>() -> DatabaseResult<BelongsToMany<U, R>> {
    BelongsToMany::new("role_user", "user_id", "role_id", "id", "id")
        .with_pivot(["approved"])
        .with_pivot_value("approved", true)
}
```

## 依中介資料表欄位排序 {#ordering-queries-via-intermediate-table-columns}

使用 `order_by_pivot("position", "asc")` 或 `order_by_pivot_desc("created_at")` 依中介資料表欄位排列關聯模型。延遲載入和預先載入皆支援此排序，包括多型多對多關聯。

使用 `with_timestamps()` 讀取並維護中介資料表時間戳記。欄位名稱沿用父模型，預設為 `created_at` 和 `updated_at`。使用 `with_timestamp_columns(Some("linked_at"), None)?` 指定自訂建立欄位並省略更新欄位。插入會填入設定的時間戳記欄位，明確指定的值優先。更新既有關聯時會刷新更新時間，建立時間只在呼叫方明確修改時改變。

```rust
use openrust::database::eloquent::{Model, relations::BelongsToMany};

pub fn latest_roles<U: Model, R: Model>() -> BelongsToMany<U, R> {
    BelongsToMany::new("role_user", "user_id", "role_id", "id", "id")
        .with_timestamps()
        .order_by_pivot_desc("created_at")
}
```

## 宣告型別化中間表列 {#typed-join-rows}

使用 `#[join_row]` 宣告多對多連結的欄位。`with_join_row` 將這些欄位加入關聯查詢。每筆結果透過 `model` 提供關聯模型，透過 `join` 提供型別化中間表列。產生的欄位常數也可用於關聯篩選和彙總。

```rust
use openrust::database::{DatabaseResult, eloquent::relations::BelongsToMany};
use openrust::model::{join_row, joined};

#[join_row(table = "author_post")]
struct Membership {
    #[column("access_level")]
    level: String,
    note: Option<String>,
}

async fn add_post(author: &Author) -> DatabaseResult<()> {
    let posts = BelongsToMany::<Author, Post>::new("author_post", "author_id", "post_id", "id", "id")
        .with_join_row::<Membership>()?;

    posts.attach(author, &[10_i64.into()], joined!(Membership { level: "member" })).await?;
    let rows = posts.get(author).await?;
    for row in &rows {
        println!("{}", row.join.level);
    }
    Ok(())
}
```

`#[column("...")]` 對應不同名稱的欄位。寫入省略標有 `#[default]` 的欄位時，由資料庫填入預設值。除了可空欄位、自動產生的 `id` 和關聯時間戳記，其他欄位在新增時為必填。可透過產生的 `values()` 或 `joined!` 為 `attach`、`update_join_row`、`sync` 和 `toggle` 提供值。明確設定的時間戳記優先。

### 多型多對多關聯 {#many-to-many-polymorphic-relationships}

在中介表列上用 `MorphKey<E>` 宣告一對欄位。名為 `taggable` 的欄位會讀取 `taggable_type` 與 `taggable_id`。在列舉中的模型上宣告 `#[morph_to_many]`，在另一端宣告 `#[morphed_by_many]`。兩個屬性都指向同一個欄位。範例中的 `taggables` 表需要 `tag_id`、`taggable_type`、`taggable_id` 和有預設值的 `pinned` 欄位。

```rust
use openrust::{
    database::DatabaseResult,
    model::{Model, MorphKey, MorphToMany, MorphedByMany, create, join_row, joined, model, morph},
};

#[morph]
pub enum Taggable { Post(Post), Video(Video) }

#[join_row(table = "taggables")]
pub struct Tagging {
    pub taggable: MorphKey<Taggable>,
    #[default]
    pub pinned: bool,
}

#[model]
pub struct Tag {
    pub id: i64,
    pub name: String,
    #[morphed_by_many(Tagging::taggable)]
    pub posts: MorphedByMany<Post>,
}

#[model]
pub struct Post {
    pub id: i64,
    #[morph_to_many(Tagging::taggable)]
    pub tags: MorphToMany<Tag, Tagging>,
}

#[model(morph = "clip")]
pub struct Video {
    pub id: i64,
    #[morph_to_many(Tagging::taggable)]
    pub tags: MorphToMany<Tag>,
}

pub async fn add_pinned_tag(id: i64, tag: &Tag) -> DatabaseResult<Post> {
    let mut post = create!(Post { id })
        .has(Post::tags, (tag, joined!(Tagging { pinned: true })))
        .await?;
    post.load(Post::tags).await?;
    Ok(post)
}
```

關聯欄位包含 `Tagging` 時，載入關聯後可讀取 `.join.taggable.morph()` 和 `.join.taggable.key()`。省略 `Tagging` 時直接傳回關聯模型。兩種宣告都可用 `joined!` 寫入額外欄位。關聯會自動寫入類型和主鍵，同一主鍵在不同模型類型下的關聯彼此獨立。正向用 `related_join_key`，反向用 `foreign_join_key` 覆寫 `tag_id`。

### 查詢和更新中介表關聯的模型 {#joined-relation-query}

已繫結的多對多關聯可直接呼叫 `get()`、`first()` 或 `count()` 讀取關聯模型或計數。

在已繫結的多對多關聯上呼叫 `query()`，即可篩選或更新關聯模型。查詢保留父模型主鍵、中介表條件及多型類型。將型別化中介表欄位傳給 `filter`，可按中介表欄位篩選關聯。

```rust
use openrust::{model::{Joined, update}, pagination::Paginator};

pub async fn rename_pinned_tags(post: &Post, name: &str) -> DatabaseResult<u64> {
    let selected = post.tags().query().filter(Tagging::pinned.eq(true));
    update!(selected { name }).await
}

pub async fn pinned_tags(post: &Post) -> DatabaseResult<Paginator<Joined<Tag, Tagging>>> {
    post.tags()
        .joined()
        .query(|query| query.filter(Tagging::pinned.eq(true)).order_by(Tag::id))
        .paginate(15)
        .await
}
```

用 `joined()` 同時讀取關聯模型和型別化的 `join` 列。它的 `query` 閉包支援篩選、排序、限制及預先載入。用 `get`、`first` 或 `find` 讀取結果，用 `paginate` 或 `simple_paginate` 讀取一頁。`cursor` 逐列讀取，適用於未設定預先載入的查詢。

### 直接查詢關聯模型 {#bound-many-to-many-reads}

需要剛好一筆關聯記錄時，呼叫 `sole()`。沒有符合記錄和符合多筆記錄會傳回不同的錯誤。使用 `find(key)` 按主鍵尋找，使用 `value(column)` 讀取型別化模型欄位或中間表欄位。`paginate`、`simple_paginate` 和 `cursor` 傳回關聯模型。可以直接在關聯上使用 `filter`、`order_by`、`with` 或 `limit` 開始建立查詢。在 `query()` 上使用 `count()` 計算筆數，或用 `count_column(name)` 計算指定欄位的非空值數量。

```rust
pub async fn pinned_tag(post: &Post, id: i64) -> DatabaseResult<Tag> {
    post.tags()
        .filter(Tagging::pinned.eq(true) & Tag::id.eq(id))
        .sole()
        .await
}
```

### 透過已繫結的關聯寫入連結 {#bound-many-to-many}

`attach`、`detach`、`sync`、`toggle` 和 `update_join_row` 使用模型方法繫結的父模型。可傳入關聯模型、鍵、模型或鍵的參照，以及清單。附加、同步或切換連結時，可將輸入與 `joined!` 組成元組來設定中間表欄位。`sync` 刪除目前關聯範圍內未傳入的連結。`update_join_row` 更新既有連結的指定欄位，空值集傳回零且不更新時間戳記。

```rust
pub async fn pin_tag(post: &Post, tag: &Tag) -> DatabaseResult<u64> {
    let tags = post.tags();
    tags.attach((tag, joined!(Tagging { pinned: false }))).await?;
    tags.update_join_row(tag, joined!(Tagging { pinned: true })).await?;
    tags.count().await
}
```

需要明確傳入父模型時，使用 `descriptor()` 或 `into_descriptor()` 存取原關聯描述元。

#### 連結變更中的主鍵 {#pivot-change-keys}

關聯模型由 `#[model]` 宣告時，`sync` 和 `toggle` 使用該模型的主鍵型別傳回 `SyncChanges<K>`。例如，整數主鍵的 `Tag` 在 `attached`、`detached` 和 `updated` 中傳回 `Vec<i64>`。`toggle` 的 `updated` 為空。未宣告型別化主鍵的手寫 `Model` 繼續傳回資料庫 `Value` 鍵。

```rust
pub async fn replace_tags(post: &Post, wanted: &[i64]) -> DatabaseResult<openrust::model::SyncChanges<i64>> {
    post.tags().sync(wanted).await
}
```

#### 按主鍵查找已關聯的模型 {#pivot-related-key-lookups}

需要取得指定的關聯模型時使用 `find_or_fail`，按一組鍵查找符合條件的關聯模型時使用 `find_many`。結果沿用關聯的篩選和排序，空鍵清單回傳空集合。關聯沒有符合條件的記錄時，`first_or_fail` 也會回傳模型找不到錯誤。需要明確傳入父模型時，可透過 `descriptor()` 呼叫對應方法。

```rust
pub async fn required_tag(post: &Post, key: i64) -> DatabaseResult<Tag> {
    post.tags().find_or_fail(key).await
}

pub async fn selected_tags(
    post: &Post,
    keys: &[i64],
) -> DatabaseResult<openrust::database::eloquent::Collection<Tag>> {
    post.tags().find_many(keys).await
}
```

#### 讀取型別化欄位與游標分頁 {#pivot-related-projections}

使用 `pluck` 讀取模型欄位或中間表欄位的所有值。可為空值的欄位會在原本的位置保留 `None`。鏈式關聯查詢使用 `pluck_typed` 讀取型別化值，原有 `pluck` 繼續回傳資料庫原始值。`cursor_paginate` 使用目前請求的游標，支援按關聯模型欄位或中間表欄位排序。排序值可能相同時，追加唯一鍵排序以固定分頁邊界。

```rust
pub async fn related_tag_ids(post: &Post) -> DatabaseResult<Vec<i64>> {
    post.tags().pluck(Tag::id).await
}

pub async fn tag_page(
    post: &Post,
) -> DatabaseResult<openrust::pagination::CursorPaginator<Tag>> {
    post.tags().order_by(Tag::id.asc()).cursor_paginate(15).await
}
```

需要明確翻頁時，將 `next_cursor_value()` 或 `previous_cursor_value()` 傳回的游標交給同一排序關聯的 `cursor_paginate_with`。

#### UUID 和 ULID 鍵 {#pivot-identifier-keys}

可將 `Uuid` 或 `Ulid` 鍵直接傳給 `find`、`attach`、`detach`、`update_join_row`、`sync` 或 `toggle`。`sync` 和 `toggle` 也接受鍵切片，回傳的變更使用關聯模型的主鍵型別。

```rust
use openrust::{
    database::DatabaseResult,
    model::{BelongsToMany, SyncChanges, model},
    str::Uuid,
};

#[model]
pub struct Catalog {
    pub id: i64,
    #[belongs_to_many]
    pub entries: BelongsToMany<Entry>,
}

#[model]
pub struct Entry {
    pub id: Uuid,
}

pub async fn replace_entries(catalog: &Catalog, wanted: &[Uuid]) -> DatabaseResult<SyncChanges<Uuid>> {
    catalog.entries().sync(wanted).await
}
```

#### 使用新型別主鍵 {#pivot-newtype-keys}

內層欄位可轉換成 `database::Value` 時，`#[derive(Newtype)]` 會轉送該轉換。查找或寫入關聯時可直接傳入新型別主鍵。內層值實作 `Clone` 後可傳入借用鍵。使用借用切片時，主鍵型別也需要實作 `Clone`。同步結果保留宣告的主鍵型別。

```rust
use openrust::{
    Newtype,
    database::DatabaseResult,
    model::{BelongsToMany, SyncChanges, model},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Newtype, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TopicKey(i64);

#[model]
pub struct Discussion {
    pub id: i64,
    #[belongs_to_many]
    pub topics: BelongsToMany<Topic>,
}

#[model]
pub struct Topic {
    pub id: TopicKey,
}

pub async fn replace_topics(
    discussion: &Discussion,
    keys: &[TopicKey],
) -> DatabaseResult<SyncChanges<TopicKey>> {
    discussion.topics().sync(keys).await
}
```

#### 使用列舉主鍵 {#pivot-enum-keys}

`#[derive(Enum)]` 主鍵使用列舉序列化後的字串，包含 Serde 重新命名。關聯寫入和查找都可以傳入列舉鍵或借用切片。列舉序列化成其他型別的值時，資料庫操作會回傳編碼錯誤。

```rust
use openrust::{
    Enum,
    database::DatabaseResult,
    model::{BelongsToMany, SyncChanges, model},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Enum, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorCode {
    #[default]
    WarmWhite,
    DeepBlue,
}

#[model]
pub struct Palette {
    pub id: i64,
    #[belongs_to_many]
    pub colors: BelongsToMany<PaletteColor>,
}

#[model]
pub struct PaletteColor {
    pub id: ColorCode,
}

pub async fn replace_colors(
    palette: &Palette,
    keys: &[ColorCode],
) -> DatabaseResult<SyncChanges<ColorCode>> {
    palette.colors().sync(keys).await
}
```

#### 按列舉主鍵查找模型 {#enum-model-lookups}

可以將列舉直接傳給 `find`、`find_or_fail` 或宣告欄位的 `eq`。這些入口都使用 Serde 重新命名後的值。等值條件可以和其他篩選條件組合。列舉無法編碼為文字時，查詢會在執行 SQL 前回傳繫結錯誤。

批次方法 `find_many` 和 `find_many_or_fail` 也接受型別化主鍵清單，包括借用切片。後者要求每個去重後的主鍵都有符合的紀錄。未標註型別的空切片或使用 `.into()` 建立的混合清單可傳給 `find_many_values` 或 `find_many_values_or_fail`。

```rust
pub async fn find_blue() -> DatabaseResult<PaletteColor> {
    PaletteColor::query().find_or_fail(ColorCode::DeepBlue).await
}

pub async fn find_warm_white() -> DatabaseResult<Option<PaletteColor>> {
    PaletteColor::query()
        .filter(PaletteColor::id.eq(&ColorCode::WarmWhite))
        .first()
        .await
}

pub async fn find_colors(
    keys: &[ColorCode],
) -> DatabaseResult<openrust::database::eloquent::Collection<PaletteColor>> {
    PaletteColor::query().find_many_or_fail(keys).await
}
```

#### 用查詢回呼限定連結變更範圍 {#pivot-callback-scope}

`constrain_query` 定義 `sync` 和 `toggle` 視為已關聯的鍵，也限定 `detach` 和 `update_join_row` 可修改的既有連結。查詢與變更使用同一個寫入交易。輸入的鍵在查詢範圍內沒有連結時，`sync` 和 `toggle` 仍可嘗試附加。需要區分共用相同關聯鍵的中間表列時，請使用中間表條件。

```rust
use openrust::database::{eloquent::relations::ConstrainableRelation, query::col};

pub async fn replace_tags_in_range(post: &Post, wanted: &[i64]) -> DatabaseResult<openrust::model::SyncChanges<i64>> {
    post.tags()
        .constrain_query(|query| query.filter(col("tags.id").ge(100_i64)))
        .sync(wanted)
        .await
}
```

#### 中間表寫入中的 SQL 運算式 {#pivot-write-expressions}

一般 `BelongsToMany` 未宣告中間表列型別時，接受包含繫結值和 SQL 運算式的 `database::Values`。`attach`、`sync`、`toggle` 和 `update_join_row` 由資料庫計算運算式。關聯填入連結鍵，並用既有篩選限定要修改的連結。執行階段的值透過 `with_bindings` 繫結。自訂中間表模型接收常值，並套用模型的轉換和生命週期事件。

```rust
use openrust::{
    database::{DatabaseResult, Value, Values, query::Expression},
    model::{BelongsToMany, model},
};

#[model]
pub struct Project {
    pub id: i64,
    #[belongs_to_many(table = "project_members", foreign_join_key = "project_id", related_join_key = "member_id")]
    pub members: BelongsToMany<Member>,
}

#[model]
pub struct Member {
    pub id: i64,
}

pub async fn raise_weight(project: &Project, member: &Member, points: i64) -> DatabaseResult<u64> {
    let weight = Expression::new("weight + ?").with_bindings(vec![Value::Integer(points)]);
    project.members().update_join_row(member, Values::new().set("weight", weight)).await
}
```

## 定義自訂中介資料表模型 {#defining-custom-intermediate-table-models}

在多對多關聯呼叫 `using::<Membership>()`，以具型別的 Eloquent 模型載入及寫入中介資料列。模型可宣告屬性轉換與批次賦值欄位。重新命名存取器後，以 `get_relation::<Membership>("membership")` 讀取。關聯提供資料表、連線與原始關聯鍵，多型關聯也提供型別判別欄位。複合鍵資料表使用 `incrementing(false)`，自動遞增模型需要實際的主鍵欄位。

自訂 Pivot 新列先由模型的 `new_instance` 初始化預設屬性，再寫入關聯鍵、Pivot 預設值及明確指定的值，隨後觸發 `Saving` 和 `Creating`。更新時，原始屬性取自資料庫既有列，髒屬性記錄本次待寫入的變更。

自訂 Pivot 水合時，已選取的資料庫欄位會覆寫模型預設值，包括 SQL NULL。未選取的一般屬性可保留模型預設值。關聯識別取自資料庫列，水合後的值用於原始屬性快照、變更追蹤及 JSON 輸出。

關聯寫入採用自訂模型的生命週期與屬性轉換。透過關聯的 `with_timestamps` 或 `with_timestamp_columns` 設定時間戳記。需要軟刪除時，將中介資料列定義為一般 Eloquent 模型。

```rust
use openrust::database::eloquent::{Model, relations::BelongsToMany};

pub fn roles<U: Model, R: Model, Membership: Model>() -> BelongsToMany<U, R> {
    BelongsToMany::new("role_user", "user_id", "role_id", "id", "id")
        .using::<Membership>()
        .with_pivot(["approved"])
        .r#as("membership")
}
```

### 自動水合中介資料表反向關聯 {#automatically-hydrating-pivot-relationships}

在中介模型的 `pivot_inverse_relations()` 中宣告反向關聯名稱。在 `using::<Membership>()` 之後呼叫 `chaperone()`，從中介資料表外鍵與模型型別推斷名稱。以 `chaperone_with(Some("owner"), Some("item"))?` 明確指定名稱，並以 `without_chaperone()` 關閉水合。

延遲載入和預先載入皆由目前已載入的模型填入反向關聯。透過 `get_relation` 讀取 `Option<Arc<T>>`。反向關聯保存水合時的模型快照，使 Rust 能序列化關聯圖並避免循環參照。

```rust
use openrust::database::eloquent::{Model, relations::BelongsToMany};

pub fn roles<U: Model, R: Model, Membership: Model>() -> BelongsToMany<U, R> {
    BelongsToMany::new("role_user", "user_id", "role_id", "id", "id")
        .using::<Membership>()
        .chaperone()
}
```

## 建立和更新關聯模型

`HasMany::create` 和 `save` 在儲存前填入關聯模型外鍵。`BelongsTo::associate` 和 `dissociate` 修改子模型的記憶體狀態。呼叫子模型的 `save` 持久化修改。

### 遞迴儲存模型與關聯 {#recursively-saving-models-and-relationships}

呼叫 `push` 儲存模型及其快取中已載入的關聯模型。可用 `set_relation` 將編輯後的快照放入快取。儲存依關聯快取順序執行，遇到模型取消儲存或回傳錯誤時停止，先前的寫入已提交。`push_quietly` 抑制整次遍歷的模型事件。從根模型重新讀取關聯即可取得已儲存的快照，先前持有的 `Arc` 仍指向原快照。

```rust
use openrust::database::{
    DatabaseResult,
    eloquent::{Model, RelatedCollection, relations::HasMany},
};

pub async fn save_posts<P: Model, R: Model>(
    author: &mut P,
    posts: RelatedCollection<R>,
) -> DatabaseResult<bool> {
    author.set_relation::<HasMany<P, R>>("posts", posts);
    author.push().await
}
```

### 批次儲存關聯模型 {#saving-related-models-in-batches}

直接和多型的一對一、一對多關聯支援 `save_many`，依序儲存可變切片中的模型。`create_many` 接收屬性映射，依輸入順序回傳新模型。帶有 `Quietly` 後綴的方法會抑制操作期間的模型事件。各模型分別寫入，後續寫入發生錯誤時，先前已提交的寫入仍會保留。

```rust
use openrust::database::{DatabaseResult, eloquent::{Attributes, Model, relations::HasMany}};

pub async fn create_posts<P: Model, R: Model>(
    posts: &HasMany<P, R>,
    author: &P,
) -> DatabaseResult<Vec<R>> {
    posts.create_many_quietly(author, [
        Attributes::from([("title".into(), "First post".into())]),
        Attributes::from([("title".into(), "Second post".into())]),
    ]).await
}
```

可信屬性需要繞過模型批次賦值限制時，使用 `force_create` 或 `force_create_many`。屬性轉換和修改器仍會執行，關聯會填入自己的外鍵及多型類型。使用 `force_create_quietly` 或 `force_create_many_quietly` 可抑制模型事件。

```rust
use openrust::database::{DatabaseResult, eloquent::{Attributes, Model, relations::HasMany}};

pub async fn import_post<P: Model, R: Model>(
    posts: &HasMany<P, R>,
    author: &P,
) -> DatabaseResult<R> {
    posts.force_create_quietly(author, Attributes::from([
        ("id".into(), 42.into()),
        ("title".into(), "Imported post".into()),
    ])).await
}
```

多對多關聯使用 `attach`、`detach`、`sync` 和 `sync_without_detaching`。同步在一個資料庫交易內新增及刪除關聯記錄。可在中介表的兩個外鍵上設定複合唯一鍵以避免重複。

用 `with_pivot(["label"])` 讀取中介資料表的附加欄位，再從關聯模型的 `get_relation::<Pivot>("pivot")` 取得。用 `r#as("membership")` 變更存取名稱。`attach_with` 建立關聯時寫入附加欄位，`update_existing_pivot` 更新既有中介記錄並回傳受影響列數。

`sync_with_pivot_values` 為所有鍵套用同一組屬性。`sync_with_pivot_attributes` 接收 `(鍵, 屬性)` 配對，為各鍵設定不同屬性。兩者均回傳附加、解除綁定和更新的鍵。同步失敗會復原本次修改。

呼叫 `sync` 或 `toggle` 時，可用 `CastableEnum::into_value()` 傳入列舉的資料庫鍵。關聯模型為關聯鍵宣告整數、字串或列舉轉換時，同步依該儲存型別比對並回傳變動。文字鍵會保留 UUID、前置零和超出有號整數範圍的數字。

```rust
use openrust::database::{
    DatabaseResult,
    eloquent::{Model, casts::CastableEnum, relations::BelongsToMany},
};

async fn sync_roles<P: Model, R: Model, E: CastableEnum>(
    user: &P,
    roles: &BelongsToMany<P, R>,
    selected: E,
) -> DatabaseResult<()> {
    let keys = [selected.into_value(), 6_i64.into()];
    roles.sync(user, &keys).await?;
    Ok(())
}
```

### 儲存和建立多對多模型 {#saving-many-to-many-models}

用 `save` 儲存並掛載關聯模型，用 `create` 從屬性建立並掛載。Pivot 屬性獨立傳入。各模型及其關聯在同一交易寫入。`save_many` 和 `create_many` 依輸入位置對應 Pivot 屬性，批次成功後更新已設定的關聯時間戳記。後續記錄失敗時保留先前已提交的記錄。帶有 `Quietly` 後綴的方法抑制模型事件。`force_create` 和 `force_create_quietly` 繞過批次賦值保護，仍執行屬性轉換。

```rust
use openrust::database::{DatabaseResult, eloquent::{Attributes, Model, relations::BelongsToMany}};

pub async fn create_roles<P: Model, R: Model>(
    roles: &BelongsToMany<P, R>,
    user: &P,
) -> DatabaseResult<Vec<R>> {
    roles.create_many(
        user,
        [Attributes::from([("name".into(), "Editor".into())])],
        &[Attributes::from([("source".into(), "manual".into())])],
    ).await
}
```

### 關聯宣告篩選的建立預設值 {#declared-relationship-creation-defaults}

關聯透過 `filter = ...` 宣告等值條件時，建立模型會填入對應值。AND 連接的等值條件與肯定的 `IS NULL` 都能提供建立值。OR 分支、反向條件、範圍條件和呼叫時追加的篩選只影響讀取與限定範圍的寫入。宣告值會覆寫呼叫端明確傳入的建立屬性，父鍵與多型類型仍由關聯繫結。

```rust
use openrust::database::DatabaseResult;
use openrust::model::{BelongsToMany, HasMany, create, join_row, model};

#[model]
pub struct Post {
    pub id: i64,
    #[has_many(filter = Comment::approved.eq(true))]
    pub approved_comments: HasMany<Comment>,
    #[belongs_to_many(
        foreign_join_key = "post_id",
        related_join_key = "editor_id",
        filter = Editorship::access_level.eq("owner")
    )]
    pub owners: BelongsToMany<Editor, Editorship>,
}

#[model]
pub struct Comment {
    pub id: i64,
    pub post_id: i64,
    pub body: String,
    pub approved: bool,
}

#[model]
pub struct Editor {
    pub id: i64,
    pub name: String,
}

#[join_row(table = "post_editors")]
pub struct Editorship {
    pub editor_id: i64,
    pub access_level: String,
}

pub async fn add_comment(post: &Post, id: i64) -> DatabaseResult<Comment> {
    create!(post.approved_comments() { id, body: "Ready for review" }).await
}
```

型別化中介資料表的等值條件會在掛載或同步新增關聯時填入對應欄位。宣告也限定更新、解除關聯和同步所影響的既有資料列。此例建立留言時將 `approved` 設為 `true`，透過 `owners()` 掛載編輯者時將中介資料表的 `access_level` 設為 `owner`。

### 切換關聯 {#toggling-associations}

用 `toggle` 依指定鍵解除既有關聯、建立缺少的關聯。`toggle_with_pivot_attributes` 可為每個新增關聯傳入屬性。`toggle` 和 `toggle_or_fail` 都在同一交易內執行，回傳新增與解除的鍵。

### 交易式 Pivot 寫入 {#transactional-pivot-writes}

使用 `attach_or_fail`、`detach_or_fail` 和 `update_existing_pivot_or_fail`，在同一交易中執行寫入、自訂 Pivot 事件和已設定的時間戳記更新。`sync_or_fail`、`sync_without_detaching_or_fail` 和 `sync_with_pivot_values_or_fail` 共用一般同步方法的交易。多型多對多關聯也可以呼叫這些方法。

模型監聽器回傳錯誤時，交易會回復此操作中的關聯寫入與監聽器透過同一交易產生的寫入。回傳 `Cancel` 會略過對應列。需要中止整項操作時，請回傳錯誤。

```rust
use openrust::database::{
    DatabaseResult, Value,
    eloquent::{Attributes, Model, relations::BelongsToMany},
};

pub async fn add_roles<P: Model, R: Model>(
    relation: &BelongsToMany<P, R>,
    user: &P,
    keys: &[Value],
) -> DatabaseResult<()> {
    relation.attach_or_fail(user, keys, Attributes::new()).await
}
```

### 建立或掛載關聯模型 {#creating-or-attaching-related-models}

在多對多關聯上呼叫 `create_or_first`，在同一交易內建立關聯模型並寫入中間表。分別傳入比對屬性、建立時的附加屬性和 Pivot 屬性。發生唯一鍵衝突時，從寫入連線查回模型並補上關聯。既有的關聯保留原 Pivot 屬性。請為比對屬性建立唯一約束。

```rust
use std::sync::Arc;
use openrust::database::{
    DatabaseResult,
    eloquent::{Attributes, Model, relations::BelongsToMany},
};

pub async fn ensure_role<P: Model, R: Model>(
    relation: &BelongsToMany<P, R>,
    user: &P,
) -> DatabaseResult<Arc<R>> {
    relation.create_or_first(
        user,
        Attributes::from([("slug".into(), "editor".into())]),
        Attributes::from([("name".into(), "Editor".into())]),
        Attributes::new(),
    ).await
}
```

`first_or_create` 先查目前的關聯，再查可掛載的既有模型，兩次均未找到時建立模型。`update_or_create` 沿用相同的查找順序，並將提供的值儲存至既有模型。兩個方法都只在新增關聯時寫入 Pivot 屬性。

```rust
use std::sync::Arc;
use openrust::database::{
    DatabaseResult,
    eloquent::{Attributes, Model, relations::BelongsToMany},
};

pub async fn update_role<P: Model, R: Model>(
    relation: &BelongsToMany<P, R>,
    user: &P,
) -> DatabaseResult<Arc<R>> {
    relation.update_or_create(
        user,
        Attributes::from([("slug".into(), "editor".into())]),
        Attributes::from([("name".into(), "Editor".into())]),
        Attributes::new(),
    ).await
}
```

直接、多型和穿透關聯也提供 `first_or_new`、`first_or_create`、`create_or_first` 和 `update_or_create`。`first_or_new` 找不到記錄時回傳尚未儲存的模型。直接和多型關聯接受延遲值，並填入關聯鍵。穿透關聯接受屬性映射，建立時使用呼叫方提供的外鍵。`restore_or_create` 和 `create_or_restore` 會查找軟刪除的關聯模型，並透過模型生命週期還原。軟刪除的中間模型仍由 `with_trashed_parents` 控制。

```rust
use openrust::database::{DatabaseResult, eloquent::{Attributes, Model, relations::HasMany}};

pub async fn ensure_post<P: Model, R: Model>(
    posts: &HasMany<P, R>,
    author: &P,
) -> DatabaseResult<R> {
    posts.first_or_create(
        author,
        Attributes::from([("slug".into(), "welcome".into())]),
        Attributes::from([("title".into(), "Welcome".into())]),
    ).await
}
```

### 批次寫入關聯模型 {#upserting-related-models}

直接和多型的一對一、一對多關聯支援 `upsert`。每列都會填入父鍵，多型關聯也會填入類型。整批資料透過一條 SQL 寫入，跳過個別模型的事件和轉換。Eloquent 依模型設定補齊缺少的 ID 和時間戳記。

```rust
use openrust::database::{DatabaseResult, eloquent::{Attributes, Model, relations::HasMany}};

pub async fn upsert_posts<P: Model, R: Model>(
    posts: &HasMany<P, R>,
    author: &P,
) -> DatabaseResult<u64> {
    posts.upsert(
        author,
        vec![Attributes::from([
            ("slug".into(), "welcome".into()),
            ("title".into(), "Welcome".into()),
        ])],
        &["author_id", "slug"],
        Some(&["title"]),
    ).await
}
```

若要隔離衝突，唯一索引應包含父鍵，多型關聯也應包含類型。SQLite 使用傳入的衝突欄位。MySQL 使用資料表的主鍵和唯一索引判定衝突。關聯上的一般查詢條件不會限制衝突範圍。

穿透關聯和多對多關聯會將 `upsert` 轉發至關聯模型的資料表。穿透關聯的每列須提供指向中介模型的外鍵。普通和多型多對多關聯若需寫入中介表連結，可另外呼叫 `attach` 或 `sync`。

```rust
use openrust::database::{
    DatabaseResult,
    eloquent::{Attributes, Model, relations::HasManyThrough},
};

pub async fn upsert_comments<P: Model, I: Model, R: Model>(
    comments: &HasManyThrough<P, I, R>,
    author: &P,
    post_id: i64,
) -> DatabaseResult<u64> {
    comments.upsert(
        author,
        vec![Attributes::from([
            ("post_id".into(), post_id.into()),
            ("slug".into(), "welcome".into()),
            ("body".into(), "Welcome".into()),
        ])],
        &["post_id", "slug"],
        Some(&["body"]),
    ).await
}
```

`BelongsTo` 會將 `upsert` 轉發至所屬模型表。`MorphTo` 依宣告模型上已註冊的多型別名選擇目標表。非空批次需要有效別名。每次呼叫都使用傳入的衝突欄位，宣告模型的關聯維持原樣。

```rust
use openrust::database::{
    DatabaseResult,
    eloquent::{Attributes, Model, relations::MorphTo},
};

pub async fn upsert_owners<P: Model>(
    owner: &MorphTo<P>,
    comment: &P,
    rows: Vec<Attributes>,
) -> DatabaseResult<u64> {
    owner.upsert(comment, rows, &["id"], None).await
}
```

### 還原關聯模型 {#restoring-related-models}

`restore_or_create` 先查找關聯模型，查找範圍包含軟刪除記錄，未找到時才新增。`create_or_restore` 先嘗試新增，遇到唯一鍵衝突時查回符合的記錄。兩者都透過模型生命週期還原記錄。使用 `RelatedValues::deferred` 可將屬性計算延遲至新增或更新時。

```rust
use std::sync::Arc;
use openrust::database::{
    DatabaseResult,
    eloquent::{Attributes, Model, relations::{BelongsToMany, RelatedValues}},
};

pub async fn restore_role<P: Model, R: Model>(
    relation: &BelongsToMany<P, R>,
    user: &P,
) -> DatabaseResult<Arc<R>> {
    relation.restore_or_create(
        user,
        Attributes::from([("slug".into(), "editor".into())]),
        RelatedValues::deferred(|| Attributes::from([("name".into(), "Editor".into())])),
        Attributes::new(),
    ).await
}
```

### 建立或遞增關聯模型的計數器 {#incrementing-related-counters}

使用 `increment_or_create` 掛載符合條件的模型，或以初始計數建立模型。既有模型由資料庫原子加上步長，並在同一次更新寫入額外模型屬性。遞增觸發 `Updating` 和 `Updated`。請為比對屬性建立唯一約束。Rust 介面明確接收 SQL 數值作為初始計數和步長。

```rust
use std::sync::Arc;
use openrust::database::{
    DatabaseResult,
    eloquent::{Attributes, Model, relations::BelongsToMany},
};

pub async fn count_tag<P: Model, R: Model>(
    tags: &BelongsToMany<P, R>,
    post: &P,
) -> DatabaseResult<Arc<R>> {
    tags.increment_or_create(
        post,
        Attributes::from([("name".into(), "rust".into())]),
        "count",
        1_i64,
        1_i64,
        Attributes::new(),
    ).await
}
```

`HasOne`、`HasMany`、`MorphOne`、`MorphMany`、`HasOneThrough` 和 `HasManyThrough` 也提供同名方法。直接關聯在建立時填入父模型外鍵，多型關聯還會填入類型。穿透關聯透過連接查詢模型。建立時須傳入指向既有中間模型的外鍵。

```rust
use openrust::database::{DatabaseResult, eloquent::{Attributes, Model, relations::HasMany}};

pub async fn count_view<P: Model, R: Model>(
    views: &HasMany<P, R>,
    article: &P,
) -> DatabaseResult<R> {
    views.increment_or_create(
        article,
        Attributes::from([("source".into(), "web".into())]),
        "count",
        1_i64,
        1_i64,
        Attributes::new(),
    ).await
}
```

### 依主鍵查找或建立關聯模型 {#finding-or-making-a-related-model}

用 `find_or_new` 在關聯約束內依關聯模型主鍵查找。找不到時傳回尚未儲存的模型，查找所用的主鍵不會寫入。直接及多型子關聯補齊父鍵、多型識別和建立預設值。穿透和多對多關聯會傳回綁定對應連線的未關聯模型。多對多命中時保留 Pivot。

```rust
use openrust::database::{
    DatabaseResult, Value,
    eloquent::{Model, relations::HasMany},
};

async fn find_or_draft<P: Model, R: Model>(
    parent: &P,
    children: &HasMany<P, R>,
    id: Value,
) -> DatabaseResult<R> {
    children.find_or_new(parent, id).await
}
```

用 `find`、`find_or_fail` 或 `find_sole` 依關聯主鍵查詢。用 `sole` 要求關聯恰好符合一筆記錄。兩種唯一查詢最多讀取兩筆候選記錄，並區分模型缺少和結果重複。`find_or` 和 `first_or` 僅在查詢成功且沒有符合項目時執行非同步回呼，回呼傳回同一種模型。

```rust
use openrust::database::{
    DatabaseResult, Value,
    eloquent::{Attributes, Model, relations::HasMany},
};

async fn find_or_prepare<P: Model, R: Model>(
    parent: &P,
    children: &HasMany<P, R>,
    id: Value,
) -> DatabaseResult<R> {
    children.find_or(parent, id, || async {
        children.make(parent, Attributes::new()).await
    }).await
}
```

用 `find_many(parent, keys)` 批次查找關聯主鍵。結果沿用關聯查詢順序，保留自訂集合鍵及已載入的 Pivot。輸入中的重複鍵不會重複傳回同一列。缺少、軟刪除及不在關聯範圍內的記錄會略過。空輸入直接傳回模型的空集合，無須查詢。

```rust
use openrust::database::{
    DatabaseResult, Value,
    eloquent::{Collection, Model, relations::HasMany},
};

async fn find_related_batch<P: Model, R: Model>(
    parent: &P,
    children: &HasMany<P, R>,
    keys: &[Value],
) -> DatabaseResult<Collection<R>> {
    children.find_many(parent, keys).await
}
```

要求每個請求主鍵都存在時，用 `find_many_or_fail(parent, keys)`。若有鍵缺少，可以用 `find_many_or(parent, keys, fallback)` 提供傳回集合的非同步回呼。ORM 逐一核對主鍵，重複的 Pivot 列不會掩蓋缺少的鍵。查詢錯誤會直接傳回呼叫端。

```rust
use openrust::database::{
    DatabaseResult, Value,
    eloquent::{Collection, Model, relations::HasMany},
};

async fn require_related_batch<P: Model, R: Model>(
    parent: &P,
    children: &HasMany<P, R>,
    keys: &[Value],
) -> DatabaseResult<Collection<R>> {
    children.find_many_or_fail(parent, keys).await
}
```

### 關聯遊標 {#relationship-cursors}

在直接、穿透或多對多關聯上呼叫 `cursor(parent)` 可逐列讀取關聯模型。遊標沿用父鍵、多型類型及中介表條件。多對多遊標在傳回每個模型前為它載入 Pivot。連線占用、提早結束和預先載入遵循模型遊標的規則。

```rust
use futures_util::TryStreamExt as _;
use openrust::database::{DatabaseResult, eloquent::{Model, relations::HasMany}};

async fn first_child<P: Model, R: Model>(
    parent: &P,
    children: &HasMany<P, R>,
) -> DatabaseResult<Option<R>> {
    let mut models = children.cursor(parent);
    models.try_next().await
}
```

反向多型關聯透過 `MorphTo::cursor(parent)` 依父模型的多型類型選擇已註冊的模型，逐列回傳 `MorphTarget`。可用 `alias()` 取得別名，或用 `downcast_ref::<M>()` 取得型別化模型。缺少鍵或類型時回傳空串流，有鍵但類型未註冊時回傳錯誤。遊標只回傳資料庫紀錄。需要關聯的預設模型時，使用關聯載入介面。

```rust
use futures_util::TryStreamExt as _;
use openrust::database::{DatabaseResult, eloquent::{Model, relations::{MorphTarget, MorphTo}}};

async fn first_target<P: Model>(
    parent: &P,
    subject: &MorphTo<P>,
) -> DatabaseResult<Option<MorphTarget>> {
    let mut targets = subject.cursor(parent);
    targets.try_next().await
}
```

### 分批讀取結果 {#chunking-results}

在直接子關聯、穿透關聯或多對多關聯上呼叫 `chunk(parent, count, callback)`。每批都遵守關聯條件和設定的排序。多對多關聯的模型在交給回呼前已載入 Pivot。回呼遵循 [Eloquent 分批規則](getting-started.md#chunking-results)。

```rust
use openrust::database::{DatabaseResult, eloquent::{Model, relations::HasMany}};

async fn process_children<P: Model, R: Model>(
    parent: &P,
    children: &HasMany<P, R>,
) -> DatabaseResult<bool> {
    children.chunk(parent, 200, |models, page| async move {
        println!("{}: {}", page, models.len());
        Ok(true)
    }).await
}
```

反向關聯可呼叫 `BelongsTo::chunk(child, count, callback)` 或 `MorphTo::chunk(parent, count, callback)`。回呼收到已持久化的模型。`BelongsTo` 提供型別化的 Eloquent 集合。`MorphTo` 依多型類型選擇已註冊的目標，提供保留目標模型集合鍵的通用 `Collection<MorphTarget>`。可用 `alias()` 判斷別名，或用 `downcast_ref::<M>()` 取得具體模型。缺少關聯紀錄時沒有批次。預設模型由關聯載入介面提供。

```rust
use openrust::database::{DatabaseResult, eloquent::{Model, relations::MorphTo}};

async fn process_subject<P: Model>(parent: &P, subject: &MorphTo<P>) -> DatabaseResult<bool> {
    subject.chunk(parent, 100, |targets, _page| async move {
        for (_, target) in targets {
            println!("{}", target.alias());
        }
        Ok(true)
    }).await
}
```

直接、穿透、反向、多型及多對多關聯均可呼叫 `chunk_by_id(parent, count, callback, column, alias)` 或 `chunk_by_id_desc`。依鍵分批保留關聯條件和既有的單筆選擇，預設使用關聯鍵。穿透關聯預設使用關聯模型的主鍵名稱作為投影別名。多對多回呼收到帶 Pivot 的模型。`MorphTo` 回呼與 `chunk` 一樣收到保留集合鍵的 `MorphTarget` 集合。

```rust
use openrust::database::{DatabaseResult, eloquent::{Model, relations::MorphTo}};

async fn process_subject_by_id<P: Model>(parent: &P, subject: &MorphTo<P>) -> DatabaseResult<bool> {
    subject.chunk_by_id_desc(parent, 100, |targets, _page| async move {
        for (_, target) in targets {
            println!("{}", target.alias());
        }
        Ok(true)
    }, None, None).await
}
```

關聯提供 `each(parent, callback, count)` 和 `each_by_id(parent, callback, count, column, alias)`。回呼沿用 [Eloquent 分批](getting-started.md#chunking-results) 的模型、預先載入、Pivot 和集合鍵。`MorphTo` 回呼收到 `MorphTarget`。

```rust
use openrust::database::{DatabaseResult, eloquent::{Model, relations::HasMany}};

async fn visit_children<P: Model, R: Model>(
    parent: &P,
    children: &HasMany<P, R>,
) -> DatabaseResult<bool> {
    children.each_by_id(parent, |_model, index| async move {
        println!("{}", index);
        Ok(true)
    }, 200, None, None).await
}
```

關聯支援 `lazy(parent, count)`、`lazy_by_id(parent, count, column, alias)`、`lazy_by_id_desc` 和 `chunk_map(parent, callback, count)`。它們保留關聯篩選條件和已載入的 Pivot。`MorphTo` 串流回傳 `MorphTarget`。

```rust
use futures_util::TryStreamExt as _;
use openrust::database::{DatabaseResult, eloquent::{Model, relations::HasMany}};

async fn visit_latest<P: Model, R: Model>(
    parent: &P,
    children: &HasMany<P, R>,
) -> DatabaseResult<Option<R>> {
    let mut models = children.lazy_by_id_desc(parent, 200, None, None);
    models.try_next().await
}
```

## 觸碰父模型時間戳記 {#touching-parent-timestamps}

主動重新整理所屬模型的時間戳記時，可呼叫 `BelongsTo::<Comment, Post>::new("post_id", "id").touch(&comment).await?`。它按關聯鍵直接更新時間戳記，無須載入所屬模型。外鍵為空或停用時間戳記觸碰時略過更新。更新會移除全域查詢作用域，包括軟刪除作用域。

在模型的 `touches()` 方法中宣告所屬關聯。新增子模型或儲存有變更的子模型時，框架使用已持久化的外鍵和關聯查詢作用域更新所屬模型的時間戳記。找不到所屬模型時跳過。所屬模型觸發 `Saved`，並遞迴觸碰其宣告的所屬模型。每次儲存對同一所屬模型只觸碰一次。使用 `save_in_transaction` 時，所屬模型的查詢、寫入和事件共用該交易，且必須使用相同連線。

在 `Model for Comment` 的實作中宣告指向 `Post` 的關聯。

```rust
fn touches() -> openrust::database::eloquent::Touches<Self> {
    use openrust::database::eloquent::{Touches, relations::BelongsTo};

    Touches::default().belongs_to(BelongsTo::<Self, Post>::new("post_id", "id"))
}
```

ORM 使用帶型別的關聯描述符傳遞時間戳記。ORM 在查詢和寫入時都保留全域作用域，因此租戶作用域可以阻止越界更新。

所屬模型是多型關聯時，透過 `Touches::morph_to` 傳入載入關聯時使用的描述符。框架根據已持久化的型別選擇已註冊模型，再用已持久化的 ID 比對該模型的所屬鍵。型別或 ID 為空時略過。未註冊的別名會回傳錯誤，需要讓子模型寫入和時間戳記更新一併回復時，請使用 `save_in_transaction`。

```rust
fn touches() -> openrust::database::eloquent::Touches<Self> {
    use openrust::database::eloquent::{Touches, relations::MorphTo};

    Touches::default().morph_to(
        MorphTo::<Self>::new("commentable_type", "commentable_id")
            .target::<Post>("post", "id"),
    )
}
```

在多對多關聯使用 `with_touching_parent()`，關聯變更時更新宣告端模型的時間戳記。更新從已持久化的屬性開始，並與中介資料表寫入共用交易。重新載入父模型後可讀取新時間戳記。

使用 `with_touching_related()` 後，附加、更新中介資料表、解除、同步或切換產生變更時，框架批次更新操作後仍有關聯的模型。更新時間戳記與中介資料表寫入共用交易，並遵循中介資料表篩選、多型型別和相關模型的作用域。可透過 `touch(&parent)` 主動更新相關模型，即使關聯未啟用自動觸碰。

需要在宣告端模型自身發生變更時更新相關模型，可在 `Model::touches()` 中透過 `belongs_to_many` 或 `morph_to_many` 宣告關聯。有變更的儲存會批次更新時間戳記，並沿相關模型自己的宣告遞迴傳播。批次更新不會觸發相關模型的 `Saved` 事件。中介資料表寫入時，父模型上的相符宣告會更新相關模型，相關模型上的相符反向宣告會更新父模型。框架依模型型別、中介資料表、鍵對應、多型別名和中介資料表篩選識別關聯。宣告和寫入請使用同一描述符，反向關聯需交換兩端的鍵。也可使用 `with_touching_related()` 和 `with_touching_parent()` 明確啟用。

```rust
fn touches() -> openrust::database::eloquent::Touches<Self> {
    use openrust::database::eloquent::{Touches, relations::BelongsToMany};

    Touches::default().belongs_to_many(
        BelongsToMany::<Self, Role>::new("role_user", "user_id", "role_id", "id", "id"),
    )
}
```

```rust
use openrust::database::{DatabaseResult, Value, eloquent::{Model, relations::{BelongsToMany, ToggleChanges}}};

pub async fn toggle_roles<U: Model, R: Model>(user: &U, keys: &[Value]) -> DatabaseResult<ToggleChanges> {
    BelongsToMany::<U, R>::new("role_user", "user_id", "role_id", "id", "id")
        .with_touching_parent()
        .with_touching_related()
        .toggle_or_fail(user, keys)
        .await
}
```
