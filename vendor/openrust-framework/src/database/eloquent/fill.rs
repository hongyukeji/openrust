use std::{fmt, marker::PhantomData};

use crate::{
    database::{DatabaseError, DatabaseResult, QueryDecode, Value},
    encryption::{Encryptable, Encrypted},
    validation::Sometimes,
};

use super::{
    Attributes, Column, Columns, Model,
    casts::{self, CastOverrides},
};

/// 将结构体中声明的值填入指定模型的类型化列。
pub trait Fill<M: Model>: Send {
    #[doc(hidden)]
    fn __fill(self, assignments: &mut Assignments<M>) -> DatabaseResult<()>;
}

type CopyColumns<M> = fn(&M, &[&str], &mut Assignments<M>) -> DatabaseResult<()>;

/// 从声明式模型的当前列值填充一条新记录。
#[must_use = "副本用于填充创建操作，例如 `create!(Post { ..post.replicate() })`"]
pub struct Replica<'a, M: Model> {
    model: &'a M,
    except: Vec<&'static str>,
    copy_columns: CopyColumns<M>,
}

impl<'a, M: Model> Replica<'a, M> {
    #[doc(hidden)]
    pub const fn __new(model: &'a M, copy_columns: CopyColumns<M>) -> Self {
        Self {
            model,
            except: Vec::new(),
            copy_columns,
        }
    }

    /// 省略指定列，让数据库填入默认值或 NULL。接受列数组或元组。
    pub fn except(mut self, columns: impl Columns<M>) -> Self {
        self.except.extend(columns.names());
        self
    }
}

impl<M: Model> Fill<M> for Replica<'_, M> {
    fn __fill(self, assignments: &mut Assignments<M>) -> DatabaseResult<()> {
        (self.copy_columns)(self.model, &self.except, assignments)
    }
}

impl<M: Model> fmt::Debug for Replica<'_, M> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Replica")
            .field("model", &std::any::type_name::<M>())
            .field("except", &self.except)
            .finish()
    }
}

#[doc(hidden)]
pub struct __ReplicaColumn<'a, T>(pub &'a T);

#[doc(hidden)]
pub trait __FillReplicaColumn<M: Model, T> {
    fn __copy_to(
        self,
        source: &M,
        column: Column<M, T>,
        target: &mut Assignments<M>,
    ) -> DatabaseResult<()>;
}

impl<M: Model, T: FillValue<T> + Clone> __FillReplicaColumn<M, T> for &&__ReplicaColumn<'_, T> {
    fn __copy_to(
        self,
        _: &M,
        column: Column<M, T>,
        target: &mut Assignments<M>,
    ) -> DatabaseResult<()> {
        target.__set(column, self.0.clone())
    }
}

impl<M: Model, T: QueryDecode + serde::Serialize> __FillReplicaColumn<M, T>
    for &__ReplicaColumn<'_, T>
{
    fn __copy_to(
        self,
        source: &M,
        column: Column<M, T>,
        target: &mut Assignments<M>,
    ) -> DatabaseResult<()> {
        let encode = super::column_aggregate::encode;
        let current = encode(self.0)?;
        let value = match source.state().get_attribute(column.name()) {
            Some(stored)
                if super::column_aggregate::encode(T::decode_query_value(stored.clone())?)?
                    == current =>
            {
                stored.clone()
            }
            _ => current,
        };
        target.attributes.insert(column.name().to_owned(), value);
        Ok(())
    }
}

/// 从借用的输入复制模型字段。
pub trait FillRef<M: Model> {
    #[doc(hidden)]
    fn __fill_ref(&self, assignments: &mut Assignments<M>) -> DatabaseResult<()>;
}

impl<M: Model, T: FillRef<M> + Sync> Fill<M> for &T {
    fn __fill(self, assignments: &mut Assignments<M>) -> DatabaseResult<()> {
        self.__fill_ref(assignments)
    }
}

/// 指定列接受的值。列的 Rust 类型决定可用的转换。
#[diagnostic::on_unimplemented(
    message = "输入类型 `{Self}` 无法写入 `{T}` 列",
    note = "请使用列的类型或该列支持的 FillValue 转换"
)]
pub trait FillValue<T>: Send {
    fn fill_value(self) -> DatabaseResult<Value>;

    #[doc(hidden)]
    fn __validate_column<M: Model>(_: &str) -> DatabaseResult<()> {
        Ok(())
    }
}

macro_rules! fill_scalars {
    ($($ty:ty => $convert:expr),+ $(,)?) => {$(
        impl FillValue<$ty> for $ty {
            fn fill_value(self) -> DatabaseResult<Value> {
                Ok(($convert)(self))
            }
        }

        impl FillValue<Option<$ty>> for $ty {
            fn fill_value(self) -> DatabaseResult<Value> {
                FillValue::<$ty>::fill_value(self)
            }
        }
    )+};
}

fill_scalars!(
    String => Value::Text,
    bool => Value::Bool,
    i8 => |value| Value::Integer(i64::from(value)),
    i16 => |value| Value::Integer(i64::from(value)),
    i32 => |value| Value::Integer(i64::from(value)),
    i64 => Value::Integer,
    u8 => |value| Value::Unsigned(u64::from(value)),
    u16 => |value| Value::Unsigned(u64::from(value)),
    u32 => |value| Value::Unsigned(u64::from(value)),
    u64 => Value::Unsigned,
    f32 => |value| Value::Real(f64::from(value)),
    f64 => Value::Real,
    crate::numeric::Decimal => |value: crate::numeric::Decimal| Value::Text(value.to_string()),
    jiff::civil::Date => |value: jiff::civil::Date| Value::Text(value.to_string()),
    jiff::civil::DateTime => |value: jiff::civil::DateTime| Value::Text(value.to_string()),
    jiff::civil::Time => |value: jiff::civil::Time| Value::Text(value.to_string()),
    jiff::Timestamp => |value: jiff::Timestamp| Value::Text(value.to_zoned(jiff::tz::TimeZone::UTC).datetime().to_string()),
    Vec<u8> => Value::Bytes,
    serde_json::Value => Value::Json,
    crate::hash::PasswordHash => Value::from,
    crate::auth::RememberToken => Value::from,
    uuid::Uuid => Value::from,
    ulid::Ulid => Value::from,
);

impl<T, V: FillValue<T>> FillValue<Option<T>> for Option<V> {
    fn fill_value(self) -> DatabaseResult<Value> {
        self.map_or(Ok(Value::Null), FillValue::fill_value)
    }

    fn __validate_column<M: Model>(name: &str) -> DatabaseResult<()> {
        V::__validate_column::<M>(name)
    }
}

macro_rules! encrypted_fills {
    ($([$($generic:tt)*] $input:ty => $plain:ty, |$value:ident| $convert:expr;)*) => {$(
        impl<$($generic)*> FillValue<Encrypted<$plain>> for $input {
            fn fill_value(self) -> DatabaseResult<Value> {
                let $value = self;
                $convert
            }

            fn __validate_column<M: Model>(name: &str) -> DatabaseResult<()> {
                casts::check_encrypted::<M, $plain>(name, None, &CastOverrides::default())
            }
        }

        impl<$($generic)*> FillValue<Option<Encrypted<$plain>>> for $input {
            fn fill_value(self) -> DatabaseResult<Value> {
                FillValue::<Encrypted<$plain>>::fill_value(self)
            }

            fn __validate_column<M: Model>(name: &str) -> DatabaseResult<()> {
                casts::check_encrypted::<M, $plain>(name, Some(true), &CastOverrides::default())
            }
        }
    )*};
}

encrypted_fills! {
    [T: Encryptable] T => T, |value| value.__to_value();
    [T: Encryptable] &T => T, |value| value.__to_value();
    [] &str => String, |value| Ok(Value::Text(value.to_owned()));
}

impl FillValue<String> for &str {
    fn fill_value(self) -> DatabaseResult<Value> {
        Ok(Value::from(self))
    }
}

impl FillValue<Option<String>> for &str {
    fn fill_value(self) -> DatabaseResult<Value> {
        FillValue::<String>::fill_value(self)
    }
}

#[doc(hidden)]
pub struct Assignments<M> {
    attributes: Attributes,
    model: PhantomData<fn() -> M>,
}

impl<M: Model> Assignments<M> {
    pub fn new() -> Self {
        Self {
            attributes: Attributes::new(),
            model: PhantomData,
        }
    }

    pub fn __set<T>(
        &mut self,
        column: Column<M, T>,
        value: impl FillValue<T>,
    ) -> DatabaseResult<()> {
        self.set(column, value)
    }

    fn set<T, V: FillValue<T>>(&mut self, column: Column<M, T>, value: V) -> DatabaseResult<()> {
        let name = column.name();
        if name.is_empty() {
            return Err(DatabaseError::InvalidQuery("填充列名不能为空"));
        }
        V::__validate_column::<M>(name)?;
        self.attributes.insert(name.to_owned(), value.fill_value()?);
        Ok(())
    }

    pub fn __sometimes<T, V: FillValue<T>>(
        &mut self,
        column: Column<M, T>,
        input: Sometimes<V>,
    ) -> DatabaseResult<()> {
        if let Sometimes::Present(value) = input {
            self.__set(column, value)?;
        }
        Ok(())
    }

    pub fn __clear<T>(&mut self, column: Column<M, Option<T>>) {
        self.attributes
            .insert(column.name().to_owned(), Value::Null);
    }

    pub fn __attributes(self) -> Attributes {
        self.attributes
    }

    pub(super) fn attributes(&self) -> &Attributes {
        &self.attributes
    }

    pub(super) fn remove(&mut self, column: &str) {
        self.attributes.remove(column);
    }

    pub(super) fn extend(&mut self, attributes: Attributes) {
        self.attributes.extend(attributes);
    }
}

impl<M: Model> Default for Assignments<M> {
    fn default() -> Self {
        Self::new()
    }
}

/// 使用具体模型的批量赋值和保存流程写入填充字段。
pub async fn update_filled<M: Model>(model: &mut M, input: impl Fill<M>) -> DatabaseResult<bool> {
    let mut fields = Assignments::new();
    input.__fill(&mut fields)?;
    model.update(fields.__attributes()).await
}
