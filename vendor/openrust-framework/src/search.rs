//! 声明式模型搜索的索引定义与查询入口。

use std::collections::BTreeMap;

use serde_json::{Map, Number, Value};

pub(crate) mod commands;
pub(crate) mod engine;
mod key;
#[cfg(feature = "search")]
mod meilisearch;
mod queued;
pub(crate) mod semantic;
mod sync;
#[cfg(feature = "search")]
mod turbopuffer;
#[cfg(feature = "search")]
mod typesense;
pub(crate) use key::lookup_key;

pub use self::engine::{
    Drivers, Engine, EngineDefinition, Filter, Hits, Operator, Ranking, Search, Sort,
};
#[cfg(feature = "search")]
pub use self::meilisearch::Meilisearch;
pub use self::semantic::{
    DATABASE_VECTOR_CANDIDATES, embed_on, embed_texts, fuse_rankings, require_vector_connection,
};
#[doc(hidden)]
pub use self::sync::SyncKey;
pub use self::sync::{IntoSync, sync, without_syncing};
#[cfg(feature = "search")]
pub use self::turbopuffer::Turbopuffer;
#[cfg(feature = "search")]
pub use self::typesense::{Typesense, TypesenseNode, TypesenseRetry};
pub(crate) use self::{engine::Runtime as SearchRuntime, sync::listen};
pub use crate::database::eloquent::Searchable;
pub use openrust_routing_macros::Document;

#[doc(hidden)]
pub use inventory as __inventory;

/// 模型的搜索查询。
pub type Query<M> = crate::database::eloquent::SearchBuilder<M>;

/// 搜索引擎使用的模型索引定义。
#[derive(Clone, Debug)]
pub struct Index {
    pub name: String,
    pub model: &'static str,
    pub key: &'static str,
    pub key_kind: Kind,
    pub fields: &'static [Field],
    pub dimensions: Option<u32>,
}

impl Index {
    /// 读取模型的声明，并应用当前应用的搜索索引前缀。
    pub fn of<M: Searchable + __Declared>() -> Self {
        let prefix = crate::support::facades::Config::get("search.prefix")
            .ok()
            .flatten();
        let prefix = prefix.as_ref().and_then(Value::as_str).unwrap_or_default();
        Self {
            name: format!("{prefix}{}", M::__INDEX),
            model: M::__NAME,
            key: M::__KEY_NAME,
            key_kind: M::__KEY,
            fields: M::__FIELDS,
            dimensions: M::__DIMENSIONS,
        }
    }

    pub fn field(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|field| field.name == name)
    }

    pub fn optional(&self, name: &str) -> bool {
        self.field(name).is_some_and(|field| field.optional)
    }
}

/// 模型或搜索文档公开给索引的字段。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Field {
    pub name: &'static str,
    pub kind: Kind,
    pub optional: bool,
    pub text: Option<Text>,
    pub weight: u32,
    pub filter: bool,
    pub sort: bool,
}

/// 在索引中存储的字段类型。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Text,
    Integer,
    Float,
    Bool,
    Timestamp,
    Date,
    Id,
}

/// 在数据库搜索中使用的文本匹配方式。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Text {
    Contains,
    Prefix,
    FullText,
}

/// 模型在外部索引中的主键与声明字段。
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Document {
    pub key: Value,
    pub fields: Map<String, Value>,
}

#[doc(hidden)]
pub trait __Declared {
    const __NAME: &'static str;
    const __INDEX: &'static str;
    const __KEY: Kind;
    const __KEY_NAME: &'static str;
    const __FIELDS: &'static [Field];
    const __COLUMNS: &'static [&'static str];
    const __DOCUMENT: Option<&'static str>;
    const __DIMENSIONS: Option<u32>;

    fn __document(&self) -> Document;
    fn __key_json(value: crate::database::Value) -> crate::database::DatabaseResult<Value>;
}

#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct __Schema {
    pub(crate) fields: &'static [Field],
    pub(crate) columns: &'static [&'static str],
    pub(crate) custom_document: bool,
    pub(crate) dimensions: Option<u32>,
    pub(crate) index: fn() -> Index,
    pub(crate) key_kind: Kind,
    pub(crate) key_json: fn(crate::database::Value) -> crate::database::DatabaseResult<Value>,
}

impl __Schema {
    pub const fn of<M: Searchable + __Declared>() -> Self {
        Self {
            fields: M::__FIELDS,
            columns: M::__COLUMNS,
            custom_document: M::__DOCUMENT.is_some(),
            dimensions: M::__DIMENSIONS,
            index: Index::of::<M>,
            key_kind: M::__KEY,
            key_json: M::__key_json,
        }
    }
}

#[doc(hidden)]
pub trait __Document {
    const __FIELDS: &'static [Field];

    fn __fields(&self) -> Map<String, Value>;
}

#[doc(hidden)]
pub type __Values = Map<String, Value>;

impl Document {
    pub fn new(key: Value, fields: Map<String, Value>) -> Self {
        Self { key, fields }
    }

    #[doc(hidden)]
    pub fn __new(key: Value, fields: __Values) -> Self {
        Self::new(key, fields)
    }
}

#[doc(hidden)]
#[diagnostic::on_unimplemented(message = "`#[search]` 不支持索引 `{Self}` 类型的字段")]
pub trait __FieldType {
    const KIND: Kind;
    const OPTIONAL: bool = false;

    fn __json(&self) -> Value;
}

macro_rules! field_types {
    ($($kind:ident: $($ty:ty),+ => $encode:expr;)*) => {
        $($(impl __FieldType for $ty {
            const KIND: Kind = Kind::$kind;

            fn __json(&self) -> Value {
                let encode: fn(&$ty) -> Value = $encode;
                encode(self)
            }
        })+)*
    };
}

field_types! {
    Text: String => |value| Value::String(value.clone());
    Integer: i8, i16, i32, i64, u8, u16, u32, u64 => |value| Value::Number((*value).into());
    Float: f32 => |value| Number::from_f64(f64::from(*value)).map_or(Value::Null, Value::Number);
    Float: f64 => |value| Number::from_f64(*value).map_or(Value::Null, Value::Number);
    Bool: bool => |value| Value::Bool(*value);
    Timestamp: jiff::Timestamp => |value| Value::from(value.as_second());
    Date: jiff::civil::Date => |value| value.at(0, 0, 0, 0).to_zoned(jiff::tz::TimeZone::UTC)
        .map_or(Value::Null, |date| Value::from(date.timestamp().as_second()));
    Id: uuid::Uuid, ulid::Ulid => |value| Value::String(value.to_string());
}

impl<T: __FieldType> __FieldType for Option<T> {
    const KIND: Kind = T::KIND;
    const OPTIONAL: bool = true;

    fn __json(&self) -> Value {
        self.as_ref().map_or(Value::Null, T::__json)
    }
}

#[doc(hidden)]
#[diagnostic::on_unimplemented(message = "`#[search]` 文本匹配要求 String 或 Option<String>")]
pub trait __SearchText {}

impl __SearchText for String {}
impl<T: __SearchText> __SearchText for Option<T> {}

#[doc(hidden)]
pub const fn __text<T: __SearchText>() {}

#[doc(hidden)]
pub const fn __check_document<M: __Declared, D: __Document>() {
    let mut index = 0;
    while index < D::__FIELDS.len() {
        let field = &D::__FIELDS[index];
        if field.text.is_some() {
            assert!(
                !same_name(field.name.as_bytes(), M::__KEY_NAME.as_bytes()),
                "搜索文档不能将模型主键声明为搜索文本",
            );
            assert!(
                matches!(field.kind, Kind::Text),
                "搜索文档的文本字段要求 String"
            );
        }
        index += 1;
    }
}

const fn same_name(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut index = 0;
    while index < left.len() {
        if left[index] != right[index] {
            return false;
        }
        index += 1;
    }
    true
}

/// 模型宏提交的静态索引注册。
#[doc(hidden)]
pub struct __Registration {
    index: &'static str,
    model: &'static str,
    dimensions: Option<u32>,
    listen: fn(&crate::foundation::Application) -> crate::database::DatabaseResult<()>,
    sync_queued: queued::Run,
    import: sync::Import,
    index_of: fn() -> Index,
}

inventory::collect!(__Registration);

impl __Registration {
    pub const fn new<M: Searchable + __Declared>() -> Self {
        Self {
            index: M::__INDEX,
            model: M::__NAME,
            dimensions: M::__DIMENSIONS,
            listen: sync::listen_to::<M>,
            sync_queued: sync::sync_queued::<M>,
            import: sync::import::<M>,
            index_of: Index::of::<M>,
        }
    }
}

/// 确认两个模型没有声明同一个逻辑搜索索引。
pub fn check_registrations() -> crate::Result<()> {
    let mut models = BTreeMap::<_, Vec<_>>::new();
    for registration in inventory::iter::<__Registration> {
        models
            .entry(registration.index)
            .or_default()
            .push(registration.model);
    }
    for (index, names) in &mut models {
        if names.len() > 1 {
            names.sort_unstable();
            return Err(crate::fail(format!(
                "搜索索引 `{index}` 同时被模型 {} 使用，请用 `#[model(searchable(index = \"..\"))]` 区分",
                names.join("、"),
            )));
        }
    }
    Ok(())
}
