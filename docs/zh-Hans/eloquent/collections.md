# Eloquent 集合

## 简介

调用模型查询的 `get_collection` 获取 `Collection<M>`，可保留模型定义的集合键。用 `all` 获取切片，也可以迭代并消费集合。

## 可用方法

用 `model_keys` 读取主键。`find` 和 `contains` 按主键查找。`only` 和 `except` 按模型键过滤并保持原有模型顺序。

```rust
use openrust::database::{
    Connection, DatabaseResult, Value,
    eloquent::Model,
};

pub async fn selected_author_keys(connection: &Connection, keys: &[Value]) -> DatabaseResult<Vec<Value>> {
    let authors = Author::query_on(connection).order_by_column("id", "asc").get_collection().await?;
    Ok(authors.only(keys)?.model_keys())
}
```

集合的 `load` 和 `load_missing` 可批量加载关系。见[预加载](./relationships.md#预加载)。

### 主键字典 {#primary-key-dictionary}

用 `get_dictionary` 按规范化主键索引已加载模型。字典保留每个键首次出现的位置，并使用该键最后出现的模型。没有主键的模型会跳过。数值键使用十进制字节，文本键使用 UTF-8 字节，二进制键保留原始字节。例如整数 `1` 和字符串 `"1"` 共用一个键。此操作不发起查询。

```rust
use openrust::database::{DatabaseResult, eloquent::{Collection, Model}};

pub fn find_by_bytes<'a, M: Model>(
    models: &'a Collection<M>,
    key: &[u8],
) -> DatabaseResult<Option<&'a M>> {
    Ok(models.get_dictionary()?.get(key).copied())
}
```

### 按主键查找模型

`find` 返回可选模型。主键不存在时，`find_or_fail` 返回 `DatabaseError::ModelNotFound`。用 `contains` 和 `doesnt_contain` 检查主键是否在集合中。传入一组主键时，使用 `find_many` 或 `find_many_or_fail`，两者都按集合顺序返回模型引用。`find_many_or_fail` 要求每个不同的主键都存在，即使集合内有重复主键。这些方法直接读取已加载的模型，不执行 SQL。

```rust
use openrust::database::{DatabaseResult, Value, eloquent::{Collection, Model}};

pub fn required_models<'a, M: Model>(
    models: &'a Collection<M>,
    keys: &[Value],
) -> DatabaseResult<Vec<&'a M>> {
    models.find_many_or_fail(keys)
}
```

### 按模型或谓词查找

`find_model` 和 `find_model_or_fail` 取传入模型的主键来查找。用 `contains_model` 或 `doesnt_contain_model` 比较模型身份，主键值和类型、表名、连接名均须一致。`Model::is` 和 `Model::is_not` 使用同一规则。按条件检查时，用 `contains_where` 或 `doesnt_contain_where`，闭包接收模型和从零开始的索引。

```rust
use openrust::database::eloquent::{Collection, Model};

pub fn has_model_in_prefix<M: Model>(models: &Collection<M>, candidate: &M) -> bool {
    models.contains_where(|model, index| index < 3 && model.is(candidate))
}
```

### 按模型主键操作

`merge` 和 `unique` 为每个键保留最后一个模型，沿用该键首次出现的位置。`diff` 和 `intersect` 按模型键比较并保持原集合顺序。`to_query` 使用原连接为选中的键构建查询，集合须有模型且都使用同一个连接。

```rust
use openrust::database::{
    Connection, DatabaseResult, Value,
    eloquent::Model,
};

pub async fn requery_author_keys(connection: &Connection, keys: &[Value]) -> DatabaseResult<Vec<Value>> {
    let selected = Author::query_on(connection).get_collection().await?.only(keys)?;
    Ok(selected.to_query()?.order_by_column("id", "asc").get_collection().await?.model_keys())
}
```

### 重新读取模型与加载聚合

`fresh` 在原连接上跳过父模型作用域，按原顺序返回重新读取的模型集合，并跳过未保存的模型和已从数据库移除的记录。软删除的记录仍可读取。用 `fresh_with` 传入类型化关系，可在新集合中预加载该关系。用 `fresh_with_paths` 可同时重新加载多个已注册关系，支持点分路径。指定路径的首段与默认预加载同名时，以指定路径为准，其余默认预加载照常执行。

`load_count` 和 `load_exists` 接受已注册的关系方法或元组，为已加载的模型按匹配键分批统计，并保留其他属性的未保存修改。显式传入具名描述符时，使用 `load_count_named` 或 `load_exists_named`。这两个接口以及列聚合方法和 `load_aggregate` 会重新查询父模型，父模型记录消失时返回错误。

```rust
use openrust::database::{
    DatabaseResult,
    eloquent::{Collection, relations::HasMany},
};

pub async fn reload_authors(authors: &Collection<Author>) -> DatabaseResult<Collection<Author>> {
    let posts = HasMany::<Author, Post>::new("id", "author_id");
    let mut authors = authors.fresh_with_paths(&["posts.comments"]).await?;
    authors.load_count_named("posts", &posts).await?;
    Ok(authors)
}
```

### 一次加载多个关系聚合

向 `load_aggregates` 传入多个 `RelationAggregateQuery`，每批主键用一次 SELECT 读取所有聚合。结果写入现有模型上具名的聚合属性，并保留其他已加载属性。各属性需要不同的名称，可以用 `as` 指定别名。

```rust
use openrust::database::{
    DatabaseResult,
    eloquent::{Collection, RelationAggregate, RelationAggregateQuery, relations::HasMany},
};

pub async fn load_author_totals(authors: &mut Collection<Author>) -> DatabaseResult<()> {
    let posts = HasMany::<Author, Post>::new("id", "author_id");
    authors.load_aggregates(&[
        RelationAggregateQuery::new("posts", &posts, RelationAggregate::Count),
        RelationAggregateQuery::new("posts", &posts, RelationAggregate::Sum("score")),
    ]).await
}
```

### 映射与集合转换

`map`、`map_with_keys`、`pluck`、`pluck_with_keys` 和 `keys` 返回 Support 集合。映射结果需要继续使用 Eloquent 方法时，使用 `map_models`。用 `to_base` 将原有模型移入 Support 集合。Eloquent 集合使用零基位置，带键投影保留指定的键，同一个键保留最后写入的值。

```rust
use openrust::{
    database::{Value, eloquent::{Collection, Model}},
    support::Collection as BaseCollection,
};

pub fn primary_keys<M: Model>(models: &Collection<M>) -> BaseCollection<Option<Value>> {
    models.pluck(|model| model.get_key().cloned())
}
```

### 保留模型集合的键

用 `map_models_with_keys` 生成带显式键的 Eloquent 集合，也可用 `Collection::from_entries` 从键与模型配对构造。按集合键取模型用 `get_by_key`，按模型主键查找用 `find`，下标用于访问位置。`keys`、`map`、`map_models`、`fresh`、`to_base` 和 `to_json` 保留集合键。`all` 和 `to_array` 返回按位置排列的值。`only`、`except`、`merge`、`unique`、`diff` 和 `intersect` 对结果重新编号。

```rust
use openrust::database::eloquent::{Collection, Model};

pub fn label_models<M: Model>(models: Collection<M>) -> Collection<M> {
    models.map_models_with_keys(|model, key| [(format!("model-{key}"), model)])
}
```

### 分组与查找重复项

用 `partition` 将集合分成匹配项和其余项，两组都保留原有集合键和 Eloquent 接口。`count_by` 返回 Support 集合中的各组计数，闭包接收模型及其集合键。

`duplicates` 和 `duplicates_strict` 按模型身份查找重复项，保留各重复模型的原有键。`duplicates_by` 按投影类型的相等规则比较，并在 Support 集合中返回重复的投影值。`unique_by` 为每个投影键保留首个模型。

```rust
use openrust::database::eloquent::{Collection, Model};

pub fn persisted_models<M: Model>(models: Collection<M>) -> Collection<M> {
    let (persisted, _) = models.partition(|model, _| model.state().exists());
    persisted
}
```

### 按位置转换集合

`zip` 按位置将模型和值配对，返回由元组组成的 Support 集合。较短的一侧用 `None` 补齐。`flatten` 将模型转为使用连续整数键的 Support 集合，模型本身作为叶节点。

`collapse` 将 Support 集合中的分组合并一层。分组可以是向量、Eloquent 集合、Support 集合或已加载的 `RelatedCollection`。数字键重新编号，后出现的同名字符串键覆盖先前的值。PHP 集合可以混放模型和嵌套数组，Rust 在调用 `collapse` 前明确声明分组类型。

折叠已加载的关系分组会保留共享模型快照，无需查询数据库。使用模型集合的 `get_relation_or_load` 加载缺失关系并回填。独立构造的模型状态各自管理属性。

```rust
use openrust::{
    database::eloquent::{Collection, Model},
    support::Collection as BaseCollection,
};

pub fn collapse_groups<M: Model>(
    groups: BaseCollection<Collection<M>>,
) -> BaseCollection<M> {
    groups.collapse()
}
```

额外列数在运行时确定时，用 `zip_many` 配对同一元素类型的多列。每行单独保留模型，并为每个额外列保留一个可选值，空列也占一列。

用 `flip_by` 将投影得到的标量键与原集合键交换。返回 `None` 可跳过当前项，投影键重复时保留最后一个原集合键。值类型为 `ArrayKey` 的 Support 集合可直接调用 `flip`。

`pad` 接收带符号的目标长度和用于填充的模型。负数向前填充，正数向后填充。需要填充时，整数键重新编号，字符串键保留。新增模型由传入模型的状态构造。

`multiply(n)` 按当前顺序重复模型，并从零开始重新编号集合键。倍数为零或负数时返回空集合。每个副本保留模型主键及已加载的关系，普通属性分别持有。重复模型时不查询数据库。

```rust
use openrust::{
    database::eloquent::{Collection, Model},
    support::Collection as BaseCollection,
};

pub fn label_with_columns<M: Model>(
    models: Collection<M>,
    columns: Vec<Vec<String>>,
) -> BaseCollection<(Option<M>, Vec<Option<String>>)> {
    models.zip_many(columns)
}
```

### 队列元数据

可以读取编译时确定的模型类型、主键、数据库连接名和已加载的关系路径。主键保留集合顺序和重复项。关系列表只包含每个模型都已加载的路径，独立于 JSON 可见性设置。读取元数据不会执行查询。空集合没有模型类型和连接名，混用连接名会返回错误。

派发与恢复示例见[队列模型关系](../digging-deeper/queues.md#queued-model-relationships)。

```rust
use openrust::database::{DatabaseResult, Value, eloquent::{Collection, Model}};

pub fn queued_ids<M: Model>(models: &Collection<M>) -> DatabaseResult<Vec<Value>> {
    models.get_queueable_connection()?;
    Ok(models.get_queueable_ids())
}
```

## 自定义集合 {#custom-collections}

覆写 `Model::new_collection` 可定制查询结果的集合构造。钩子在关系预加载后接收已水合模型，`make_many` 构造未保存的关联模型时也会调用它。设置集合键时应保留输入模型的顺序。Rust 返回 `Collection<Self>`，可用扩展 trait 添加业务方法。

普通和简易分页保留自定义集合键，`through` 转换记录后也会保留。游标分页会按位置重新编号。

指定数量的模型工厂也会对 `make()` 和 `create()` 的结果调用此钩子。队列恢复在组装好模型列表后调用钩子。普通模型按载荷顺序恢复，保留重复 ID，跳过已缺失的记录。载荷保存模型标识，接收端通过模型钩子设置集合键。

```rust
use openrust::database::eloquent::{Collection, Model};

pub fn keyed_models<M: Model>(models: Vec<M>) -> Collection<M> {
    Collection::from_entries(
        models.into_iter().enumerate().map(|(index, model)| {
            (format!("model-{index}"), model)
        }),
    )
}
```
