//! 保留表单字符串值的、按目标类型反序列化的适配器。

use serde::de::{
    self, DeserializeSeed, Deserializer as _, EnumAccess, MapAccess, SeqAccess, VariantAccess,
    Visitor,
};
use serde_json::{Map, Value};

use std::collections::BTreeMap;

use crate::http::{UPLOAD_NEWTYPE, UploadedFile, with_decoding_file};

use super::json_password_trace::ListOrders;

pub(super) fn list_indices(fields: &Map<String, Value>) -> Option<Vec<usize>> {
    let mut order = fields
        .keys()
        .enumerate()
        .map(|(position, key)| list_index(key).map(|index| (index, position)))
        .collect::<Option<Vec<(usize, usize)>>>()?;
    order.sort_unstable();
    Some(order.into_iter().map(|(_, position)| position).collect())
}

pub(super) fn list_index(key: &str) -> Option<usize> {
    match key.as_bytes() {
        [b'0'] => Some(0),
        [b'1'..=b'9', rest @ ..] if rest.iter().all(u8::is_ascii_digit) => key.parse().ok(),
        _ => None,
    }
}

#[doc(hidden)]
pub struct FormValue<'files>(
    Value,
    Option<UploadPosition<'files>>,
    Option<&'files ListOrders>,
);

pub(super) type UploadTarget = fn(&[String]) -> bool;

struct UploadPosition<'files> {
    files: &'files BTreeMap<String, UploadedFile>,
    path: String,
    target: UploadTarget,
}

impl<'files> UploadPosition<'files> {
    fn child(&self, key: &str) -> Option<Self> {
        let path = super::path::join(&self.path, key).ok()?;
        Some(Self {
            files: self.files,
            path,
            target: self.target,
        })
    }
}

impl<'files> FormValue<'files> {
    pub(super) fn new(value: Value) -> Self {
        Self(value, None, None)
    }

    pub(super) fn with_uploads(
        value: Value,
        files: &'files BTreeMap<String, UploadedFile>,
        path: String,
        target: UploadTarget,
    ) -> Self {
        Self(
            value,
            (!files.is_empty()).then_some(UploadPosition {
                files,
                path,
                target,
            }),
            None,
        )
    }

    pub(super) fn with_list_orders(mut self, lists: &'files ListOrders) -> Self {
        self.2 = Some(lists);
        self
    }

    fn is_optional_upload(&self) -> bool {
        let Some(position) = self.1.as_ref() else {
            return false;
        };
        if !position.files.contains_key(&position.path) {
            return false;
        }
        let Ok(segments) = super::path::parse(&position.path) else {
            return false;
        };
        let fields: Vec<_> = segments
            .into_iter()
            .map(|segment| match segment {
                super::path::Segment::Key(field) => field,
                super::path::Segment::Any => "*".to_owned(),
            })
            .collect();
        (position.target)(&fields)
    }

    fn upload(&self) -> Option<&UploadedFile> {
        let position = self.1.as_ref()?;
        position.files.get(&position.path)
    }

    fn deserialize_sequence<'de, V: Visitor<'de>>(
        self,
        limit: Option<usize>,
        visitor: V,
    ) -> Result<V::Value, de::value::Error> {
        let Self(value, position, lists) = self;
        let Value::Object(mut fields) = value else {
            return Self(value, position, lists).deserialize_any(visitor);
        };
        let local;
        let order_cache = if let Some(lists) = lists {
            lists
        } else {
            local = ListOrders::default();
            &local
        };
        let Some(order) = order_cache.keys(&fields) else {
            return Self(Value::Object(fields), position, lists).deserialize_any(visitor);
        };
        if let Some(limit) = limit
            && order.len() > limit
        {
            return Err(de::Error::invalid_length(order.len(), &visitor));
        }
        let items = order
            .iter()
            .map(|key| {
                fields
                    .swap_remove_entry(key)
                    .expect("数字列表键来自同一个对象")
            })
            .collect::<Vec<_>>();
        visitor.visit_seq(Sequence {
            items: SequenceItems::Object(items.into_iter()),
            position,
            lists,
        })
    }
}
pub(super) fn parse_bool(value: &str) -> Option<bool> {
    match value {
        "1" | "true" | "on" | "yes" => Some(true),
        "0" | "false" | "off" | "no" => Some(false),
        _ => None,
    }
}

macro_rules! number {
    ($method:ident,$visit:ident,$ty:ty) => {
        fn $method<V: Visitor<'de>>(
            self,
            visitor: V,
        ) -> std::result::Result<V::Value, Self::Error> {
            if let Value::String(value) = self.0 {
                let number = value
                    .parse::<$ty>()
                    .map_err(|_| <Self::Error as de::Error>::custom("表单值不是目标数值类型"))?;
                visitor.$visit(number)
            } else {
                self.0.$method(visitor).map_err(de::Error::custom)
            }
        }
    };
}
impl<'de> de::Deserializer<'de> for FormValue<'_> {
    type Error = serde::de::value::Error;
    fn deserialize_any<V: Visitor<'de>>(
        self,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        match self.0 {
            Value::Array(values) => visitor.visit_seq(Sequence {
                items: SequenceItems::Array(values.into_iter().enumerate()),
                position: self.1,
                lists: self.2,
            }),
            Value::Object(values) => visitor.visit_map(Mapping {
                entries: values.into_iter(),
                value: None,
                position: self.1,
                lists: self.2,
            }),
            other => other.deserialize_any(visitor).map_err(de::Error::custom),
        }
    }
    number!(deserialize_i8, visit_i8, i8);
    number!(deserialize_i16, visit_i16, i16);
    number!(deserialize_i32, visit_i32, i32);
    number!(deserialize_i64, visit_i64, i64);
    number!(deserialize_i128, visit_i128, i128);
    number!(deserialize_u8, visit_u8, u8);
    number!(deserialize_u16, visit_u16, u16);
    number!(deserialize_u32, visit_u32, u32);
    number!(deserialize_u64, visit_u64, u64);
    number!(deserialize_u128, visit_u128, u128);
    fn deserialize_f32<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        let number = match self.0 {
            Value::String(value) => value.parse::<f32>().map_err(de::Error::custom)?,
            value => serde::Deserialize::deserialize(value).map_err(de::Error::custom)?,
        };
        if !number.is_finite() {
            return Err(de::Error::custom("表单值超出有限浮点数范围"));
        }
        visitor.visit_f32(number)
    }
    fn deserialize_f64<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        let number = match self.0 {
            Value::String(value) => value.parse::<f64>().map_err(de::Error::custom)?,
            value => serde::Deserialize::deserialize(value).map_err(de::Error::custom)?,
        };
        if !number.is_finite() {
            return Err(de::Error::custom("表单值超出有限浮点数范围"));
        }
        visitor.visit_f64(number)
    }
    fn deserialize_bool<V: Visitor<'de>>(
        self,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        if let Value::String(value) = self.0 {
            let boolean = parse_bool(&value)
                .ok_or_else(|| <Self::Error as de::Error>::custom("表单值不是布尔值"))?;
            visitor.visit_bool(boolean)
        } else {
            self.0.deserialize_bool(visitor).map_err(de::Error::custom)
        }
    }
    fn deserialize_option<V: Visitor<'de>>(
        self,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        if self.0.is_null() && !self.is_optional_upload() {
            visitor.visit_none()
        } else {
            visitor.visit_some(self)
        }
    }
    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        if name == UPLOAD_NEWTYPE {
            let file = self
                .upload()
                .cloned()
                .ok_or_else(|| de::Error::custom("需要上传文件"))?;
            return with_decoding_file(file, || visitor.visit_unit());
        }
        visitor.visit_newtype_struct(self)
    }
    fn deserialize_map<V: Visitor<'de>>(
        self,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        if matches!(&self.0,Value::Array(values) if values.is_empty()) {
            visitor.visit_map(Mapping {
                entries: serde_json::Map::new().into_iter(),
                value: None,
                position: self.1,
                lists: self.2,
            })
        } else {
            self.deserialize_any(visitor)
        }
    }
    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        self.deserialize_sequence(None, visitor)
    }

    fn deserialize_tuple<V: Visitor<'de>>(
        self,
        len: usize,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.deserialize_sequence(Some(len), visitor)
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        len: usize,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.deserialize_tuple(len, visitor)
    }
    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _fields: &'static [&'static str],
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.deserialize_map(visitor)
    }
    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        let (name, payload) = match self.0 {
            Value::String(name) => (name, None),
            Value::Object(values) if values.len() == 1 => {
                let (name, value) = values
                    .into_iter()
                    .next()
                    .ok_or_else(|| <Self::Error as de::Error>::custom("缺少枚举项"))?;
                (name, Some(value))
            }
            _ => {
                if let Some(lists) = self.2 {
                    lists.failed_enum(variants);
                }
                return Err(de::Error::custom("表单值不是枚举名或带标签的枚举项"));
            }
        };
        let position = if payload.is_some() {
            self.1.as_ref().and_then(|position| position.child(&name))
        } else {
            None
        };
        visitor
            .visit_enum(EnumValue {
                name,
                payload: payload.map(|value| FormValue(value, position, self.2)),
            })
            .inspect_err(|_| {
                if let Some(lists) = self.2 {
                    lists.failed_enum(variants);
                }
            })
    }
    serde::forward_to_deserialize_any! { char str string bytes byte_buf unit unit_struct identifier ignored_any }
}
enum SequenceItems {
    Array(std::iter::Enumerate<std::vec::IntoIter<Value>>),
    Object(std::vec::IntoIter<(String, Value)>),
}

struct Sequence<'files> {
    items: SequenceItems,
    position: Option<UploadPosition<'files>>,
    lists: Option<&'files ListOrders>,
}

impl<'de> SeqAccess<'de> for Sequence<'_> {
    type Error = serde::de::value::Error;
    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> std::result::Result<Option<T::Value>, Self::Error> {
        let position = self.position.as_ref();
        let item = match &mut self.items {
            SequenceItems::Array(items) => items.next().map(|(index, value)| {
                FormValue(
                    value,
                    position.and_then(|path| path.child(&index.to_string())),
                    self.lists,
                )
            }),
            SequenceItems::Object(items) => items.next().map(|(key, value)| {
                FormValue(
                    value,
                    position.and_then(|path| path.child(&key)),
                    self.lists,
                )
            }),
        };
        item.map(|value| seed.deserialize(value)).transpose()
    }
}
struct Mapping<'files> {
    entries: serde_json::map::IntoIter,
    value: Option<FormValue<'files>>,
    position: Option<UploadPosition<'files>>,
    lists: Option<&'files ListOrders>,
}
impl<'de> MapAccess<'de> for Mapping<'_> {
    type Error = serde::de::value::Error;
    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> std::result::Result<Option<K::Value>, Self::Error> {
        if let Some((key, value)) = self.entries.next() {
            let position = self
                .position
                .as_ref()
                .and_then(|position| position.child(&key));
            self.value = Some(FormValue(value, position, self.lists));
            let result = super::input_key::KeySeed::new(seed, &key)
                .deserialize(FormValue::new(Value::String(key)))
                .map(Some);
            if result.is_err()
                && let Some(lists) = self.lists
            {
                lists.failed_key(self.entries.len());
            }
            result
        } else {
            Ok(None)
        }
    }
    fn next_value_seed<V: DeserializeSeed<'de>>(
        &mut self,
        seed: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        seed.deserialize(
            self.value
                .take()
                .ok_or_else(|| de::Error::custom("缺少映射值"))?,
        )
        .inspect_err(|_| {
            if let Some(lists) = self.lists {
                lists.failed_value(self.entries.len());
            }
        })
    }
}

struct EnumValue<'files> {
    name: String,
    payload: Option<FormValue<'files>>,
}
impl<'de, 'files> EnumAccess<'de> for EnumValue<'files> {
    type Error = serde::de::value::Error;
    type Variant = Variant<'files>;
    fn variant_seed<V: DeserializeSeed<'de>>(
        self,
        seed: V,
    ) -> std::result::Result<(V::Value, Self::Variant), Self::Error> {
        let name = seed.deserialize(FormValue::new(Value::String(self.name)))?;
        Ok((name, Variant(self.payload)))
    }
}
struct Variant<'files>(Option<FormValue<'files>>);
impl<'files> Variant<'files> {
    fn required(self) -> std::result::Result<FormValue<'files>, serde::de::value::Error> {
        self.0.ok_or_else(|| de::Error::custom("缺少枚举值"))
    }
}
impl<'de> VariantAccess<'de> for Variant<'_> {
    type Error = serde::de::value::Error;
    fn unit_variant(self) -> std::result::Result<(), Self::Error> {
        match self.0 {
            None => Ok(()),
            Some(value) => serde::Deserialize::deserialize(value),
        }
    }
    fn newtype_variant_seed<T: DeserializeSeed<'de>>(
        self,
        seed: T,
    ) -> std::result::Result<T::Value, Self::Error> {
        seed.deserialize(self.required()?)
    }
    fn tuple_variant<V: Visitor<'de>>(
        self,
        _len: usize,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        de::Deserializer::deserialize_seq(self.required()?, visitor)
    }
    fn struct_variant<V: Visitor<'de>>(
        self,
        _fields: &'static [&'static str],
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        de::Deserializer::deserialize_map(self.required()?, visitor)
    }
}
