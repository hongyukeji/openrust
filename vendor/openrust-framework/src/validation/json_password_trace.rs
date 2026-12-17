use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap},
    fmt,
    sync::{Arc, Mutex, OnceLock},
};

use serde::{
    Deserialize,
    de::{
        self, DeserializeSeed, EnumAccess, IgnoredAny, MapAccess, SeqAccess, VariantAccess, Visitor,
    },
};
use serde_json::{Map, Value, value::RawValue};

/// 在 Serde 请求读取过程中记录密码类型实际消费的 JSON 路径。
pub(super) type PasswordPaths = RefCell<BTreeSet<Vec<String>>>;

#[derive(Clone, Default)]
pub(super) struct ListOrders {
    orders: Arc<Mutex<ListOrderCache>>,
    enum_hint: OnceLock<&'static str>,
    failure: Arc<Mutex<MapFailure>>,
}

#[derive(Default)]
pub(super) struct MapFailure {
    pub(super) key: Option<usize>,
    pub(super) values: Vec<usize>,
}

type ListOrderCache = HashMap<Vec<String>, Option<Arc<[String]>>>;

impl ListOrders {
    // 仅排序缓存跨重读共享；枚举候选必须来自本次失败的解码。
    pub(super) fn for_attempt(&self) -> Self {
        Self {
            orders: self.orders.clone(),
            enum_hint: OnceLock::new(),
            failure: Arc::default(),
        }
    }

    // 键解码失败时 Serde 只能提供父映射路径。保存游标，避免为每个成功键复制文本。
    pub(super) fn failed_key(&self, remaining: usize) {
        self.failure.lock().expect("映射位置未被破坏").key = Some(remaining);
    }

    pub(super) fn take_map_failure(&self) -> MapFailure {
        std::mem::take(&mut *self.failure.lock().expect("映射位置未被破坏"))
    }

    // 枚举键的值解码失败时，Serde 路径只保留未知段。按从内到外的顺序记录映射游标。
    pub(super) fn failed_value(&self, remaining: usize) {
        self.failure
            .lock()
            .expect("映射位置未被破坏")
            .values
            .push(remaining);
    }

    pub(super) fn failed_enum(&self, variants: &'static [&'static str]) {
        if let Some(first) = variants.first() {
            let _ = self.enum_hint.set(first);
        }
    }

    pub(super) fn enum_hint(&self) -> Option<&'static str> {
        self.enum_hint.get().copied()
    }

    pub(super) fn keys(&self, fields: &Map<String, Value>) -> Option<Arc<[String]>> {
        // 诊断重读会复制提交数据。用键布局复用排序，避免依赖临时对象的地址。
        let keys: Vec<_> = fields.keys().cloned().collect();
        self.orders
            .lock()
            .expect("列表排序缓存未被破坏")
            .entry(keys)
            .or_insert_with_key(|keys| {
                let mut order = keys
                    .iter()
                    .map(|key| super::form_value::list_index(key).map(|index| (index, key)))
                    .collect::<Option<Vec<_>>>()?;
                order.sort_unstable_by_key(|(index, _)| *index);
                Some(order.into_iter().map(|(_, key)| key.clone()).collect())
            })
            .clone()
    }
}

enum Path<'a> {
    Root,
    Key(&'a Self, &'a str),
    Index(&'a Self, usize),
}

impl Path<'_> {
    fn segments(&self) -> Vec<String> {
        let mut result = Vec::new();
        let mut path = self;
        loop {
            match path {
                Self::Root => break,
                Self::Key(parent, key) => {
                    result.push((*key).to_owned());
                    path = parent;
                }
                Self::Index(parent, index) => {
                    result.push(index.to_string());
                    path = parent;
                }
            }
        }
        result.reverse();
        result
    }
}

#[derive(Clone, Copy)]
struct Location<'a> {
    value: Option<&'a Value>,
    path: &'a Path<'a>,
    passwords: Option<&'a PasswordPaths>,
    lists: &'a ListOrders,
    exact: bool,
}

impl<'a> Location<'a> {
    fn child<'b>(&self, path: &'b Path<'b>, value: Option<&'b Value>) -> Location<'b>
    where
        'a: 'b,
    {
        Location {
            path,
            value,
            passwords: self.passwords,
            lists: self.lists,
            exact: self.exact,
        }
    }
}

pub(super) fn decoder<'a, D>(
    inner: D,
    value: &'a Value,
    passwords: Option<&'a PasswordPaths>,
    lists: &'a ListOrders,
    exact: bool,
) -> Trace<'a, D> {
    Trace {
        inner,
        location: Location {
            value: Some(value),
            path: &Path::Root,
            passwords,
            lists,
            exact,
        },
    }
}

#[doc(hidden)]
pub struct Trace<'a, T> {
    inner: T,
    location: Location<'a>,
}

impl<'a, D> Trace<'a, D> {
    fn deserialize_indexed<'de, V: Visitor<'de>>(
        self,
        visitor: V,
        limit: Option<usize>,
        plain: impl FnOnce(D, Trace<'a, V>) -> Result<V::Value, D::Error>,
    ) -> Result<V::Value, D::Error>
    where
        D: de::Deserializer<'de>,
    {
        let Self { inner, location } = self;
        if let Some(fields) = location.value.and_then(Value::as_object)
            && let Some(keys) = location.lists.keys(fields)
        {
            let raw = if location.exact {
                Some(HashMap::<String, Box<RawValue>>::deserialize(inner)?)
            } else {
                IgnoredAny::deserialize(inner)?;
                None
            };
            if limit.is_some_and(|limit| keys.len() > limit) {
                return Err(de::Error::invalid_length(keys.len(), &visitor));
            }
            return visitor.visit_seq(IndexedSequence {
                location,
                fields,
                keys: keys.iter(),
                raw,
                error: std::marker::PhantomData,
            });
        }
        plain(
            inner,
            Trace {
                inner: visitor,
                location,
            },
        )
    }
}

macro_rules! decode {
    ($($method:ident $(($($argument:ident: $ty:ty),+))?),+ $(,)?) => {$(
        fn $method<V: Visitor<'de>>(
            self, $($($argument: $ty,)+)? visitor: V,
        ) -> Result<V::Value, Self::Error> {
            self.inner.$method($($($argument,)+)? Trace {
                inner: visitor,
                location: self.location,
            })
        }
    )+};
}

impl<'de, D: de::Deserializer<'de>> de::Deserializer<'de> for Trace<'_, D> {
    type Error = D::Error;

    decode!(
        deserialize_any,
        deserialize_bool,
        deserialize_i8,
        deserialize_i16,
        deserialize_i32,
        deserialize_i64,
        deserialize_i128,
        deserialize_u8,
        deserialize_u16,
        deserialize_u32,
        deserialize_u64,
        deserialize_u128,
        deserialize_char,
        deserialize_str,
        deserialize_string,
        deserialize_bytes,
        deserialize_byte_buf,
        deserialize_option,
        deserialize_unit,
        deserialize_unit_struct(name: &'static str),
        deserialize_map,
        deserialize_struct(name: &'static str, fields: &'static [&'static str]),
        deserialize_identifier,
        deserialize_ignored_any,
    );

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.inner
            .deserialize_enum(
                name,
                variants,
                Trace {
                    inner: visitor,
                    location: self.location,
                },
            )
            .inspect_err(|_| self.location.lists.failed_enum(variants))
    }

    fn deserialize_f32<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        let number = f32::deserialize(self.inner).map_err(de::Error::custom)?;
        if !number.is_finite() {
            return Err(de::Error::custom("JSON 数值超出有限浮点数范围"));
        }
        visitor.visit_f32(number)
    }

    fn deserialize_f64<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        let number = f64::deserialize(self.inner).map_err(de::Error::custom)?;
        if !number.is_finite() {
            return Err(de::Error::custom("JSON 数值超出有限浮点数范围"));
        }
        visitor.visit_f64(number)
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        self.deserialize_indexed(visitor, None, |inner, visitor| {
            inner.deserialize_seq(visitor)
        })
    }

    fn deserialize_tuple<V: Visitor<'de>>(
        self,
        len: usize,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.deserialize_indexed(visitor, Some(len), |inner, visitor| {
            inner.deserialize_tuple(len, visitor)
        })
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        len: usize,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.deserialize_indexed(visitor, Some(len), |inner, visitor| {
            inner.deserialize_tuple_struct(name, len, visitor)
        })
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        if name == crate::hash::PASSWORD_NEWTYPE
            && let Some(passwords) = self.location.passwords
        {
            passwords.borrow_mut().insert(self.location.path.segments());
        }
        self.inner.deserialize_newtype_struct(
            name,
            Trace {
                inner: visitor,
                location: self.location,
            },
        )
    }

    fn is_human_readable(&self) -> bool {
        self.inner.is_human_readable()
    }
}

macro_rules! visit_leaf {
    ($($method:ident $(($ty:ty))?),+ $(,)?) => {$(
        fn $method<E: de::Error>(self, $(value: $ty)?) -> Result<Self::Value, E> {
            self.inner.$method($( { let value: $ty = value; value } )?)
        }
    )+};
}

impl<'de, V: Visitor<'de>> Visitor<'de> for Trace<'_, V> {
    type Value = V::Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.inner.expecting(formatter)
    }

    visit_leaf!(
        visit_bool(bool),
        visit_i8(i8),
        visit_i16(i16),
        visit_i32(i32),
        visit_i64(i64),
        visit_i128(i128),
        visit_u8(u8),
        visit_u16(u16),
        visit_u32(u32),
        visit_u64(u64),
        visit_u128(u128),
        visit_f32(f32),
        visit_f64(f64),
        visit_char(char),
        visit_str(&str),
        visit_borrowed_str(&'de str),
        visit_string(String),
        visit_bytes(&[u8]),
        visit_borrowed_bytes(&'de [u8]),
        visit_byte_buf(Vec<u8>),
        visit_none,
        visit_unit,
    );

    fn visit_some<D: de::Deserializer<'de>>(self, inner: D) -> Result<V::Value, D::Error> {
        self.inner.visit_some(Trace {
            inner,
            location: self.location,
        })
    }

    fn visit_newtype_struct<D: de::Deserializer<'de>>(
        self,
        inner: D,
    ) -> Result<V::Value, D::Error> {
        self.inner.visit_newtype_struct(Trace {
            inner,
            location: self.location,
        })
    }

    fn visit_seq<A: SeqAccess<'de>>(self, inner: A) -> Result<V::Value, A::Error> {
        self.inner.visit_seq(Sequence {
            trace: Trace {
                inner,
                location: self.location,
            },
            next: 0,
        })
    }

    fn visit_map<A: MapAccess<'de>>(self, inner: A) -> Result<V::Value, A::Error> {
        self.inner.visit_map(Mapping {
            trace: Trace {
                inner,
                location: self.location,
            },
            entries: self
                .location
                .value
                .and_then(Value::as_object)
                .map(|fields| fields.iter()),
            current: None,
        })
    }

    fn visit_enum<A: EnumAccess<'de>>(self, inner: A) -> Result<V::Value, A::Error> {
        self.inner.visit_enum(Trace {
            inner,
            location: self.location,
        })
    }
}

impl<'de, S: DeserializeSeed<'de>> DeserializeSeed<'de> for Trace<'_, S> {
    type Value = S::Value;

    fn deserialize<D: de::Deserializer<'de>>(self, inner: D) -> Result<S::Value, D::Error> {
        self.inner.deserialize(Trace {
            inner,
            location: self.location,
        })
    }
}

struct Sequence<'a, A> {
    trace: Trace<'a, A>,
    next: usize,
}

struct IndexedSequence<'a, E> {
    location: Location<'a>,
    fields: &'a Map<String, Value>,
    keys: std::slice::Iter<'a, String>,
    raw: Option<HashMap<String, Box<RawValue>>>,
    error: std::marker::PhantomData<E>,
}

impl<'de, E: de::Error> SeqAccess<'de> for IndexedSequence<'_, E> {
    type Error = E;

    fn next_element_seed<S: DeserializeSeed<'de>>(
        &mut self,
        seed: S,
    ) -> Result<Option<S::Value>, E> {
        let Some(key) = self.keys.next() else {
            return Ok(None);
        };
        let value = &self.fields[key];
        let path = Path::Key(self.location.path, key);
        let location = self.location.child(&path, Some(value));
        let result = if let Some(raw) = self.raw.as_mut().and_then(|raw| raw.remove(key)) {
            let mut decoder = serde_json::Deserializer::from_reader(raw.get().as_bytes());
            seed.deserialize(Trace {
                inner: &mut decoder,
                location,
            })
        } else {
            seed.deserialize(Trace {
                inner: value.clone(),
                location,
            })
        };
        result.map(Some).map_err(E::custom)
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.keys.len())
    }
}

impl<'de, A: SeqAccess<'de>> SeqAccess<'de> for Sequence<'_, A> {
    type Error = A::Error;

    fn next_element_seed<S: DeserializeSeed<'de>>(
        &mut self,
        inner: S,
    ) -> Result<Option<S::Value>, A::Error> {
        let path = Path::Index(self.trace.location.path, self.next);
        let value = self
            .trace
            .location
            .value
            .and_then(|array| array.get(self.next));
        let item = self.trace.inner.next_element_seed(Trace {
            inner,
            location: self.trace.location.child(&path, value),
        })?;
        self.next += 1;
        Ok(item)
    }

    fn size_hint(&self) -> Option<usize> {
        self.trace.inner.size_hint()
    }
}

struct Mapping<'a, A> {
    trace: Trace<'a, A>,
    entries: Option<serde_json::map::Iter<'a>>,
    current: Option<(&'a String, &'a Value)>,
}

impl<'de, A: MapAccess<'de>> MapAccess<'de> for Mapping<'_, A> {
    type Error = A::Error;

    fn next_key_seed<S: DeserializeSeed<'de>>(
        &mut self,
        seed: S,
    ) -> Result<Option<S::Value>, A::Error> {
        self.current = self.entries.as_mut().and_then(Iterator::next);
        if let Some((key, _)) = self.current {
            let result = self
                .trace
                .inner
                .next_key_seed(super::input_key::KeySeed::new(seed, key));
            if result.is_err()
                && let Some(entries) = &self.entries
            {
                self.trace.location.lists.failed_key(entries.len());
            }
            result
        } else {
            self.trace.inner.next_key_seed(seed)
        }
    }

    fn next_value_seed<S: DeserializeSeed<'de>>(&mut self, inner: S) -> Result<S::Value, A::Error> {
        let Some((key, value)) = self.current.take() else {
            return self.trace.inner.next_value_seed(inner);
        };
        let path = Path::Key(self.trace.location.path, key);
        self.trace
            .inner
            .next_value_seed(Trace {
                inner,
                location: self.trace.location.child(&path, Some(value)),
            })
            .inspect_err(|_| {
                if let Some(entries) = &self.entries {
                    self.trace.location.lists.failed_value(entries.len());
                }
            })
    }

    fn size_hint(&self) -> Option<usize> {
        self.trace.inner.size_hint()
    }
}

impl<'a, 'de, A: EnumAccess<'de>> EnumAccess<'de> for Trace<'a, A> {
    type Error = A::Error;
    type Variant = Trace<'a, A::Variant>;

    fn variant_seed<S: DeserializeSeed<'de>>(
        self,
        seed: S,
    ) -> Result<(S::Value, Self::Variant), A::Error> {
        let (tag, variant) = self.inner.variant_seed(seed)?;
        Ok((
            tag,
            Trace {
                inner: variant,
                location: self.location,
            },
        ))
    }
}

impl<'de, A: VariantAccess<'de>> VariantAccess<'de> for Trace<'_, A> {
    type Error = A::Error;

    fn unit_variant(self) -> Result<(), A::Error> {
        self.inner.unit_variant()
    }

    fn newtype_variant_seed<S: DeserializeSeed<'de>>(self, inner: S) -> Result<S::Value, A::Error> {
        let Some((key, value)) = self
            .location
            .value
            .and_then(Value::as_object)
            .and_then(|fields| fields.iter().next())
        else {
            return self.inner.newtype_variant_seed(inner);
        };
        let path = Path::Key(self.location.path, key);
        self.inner.newtype_variant_seed(Trace {
            inner,
            location: self.location.child(&path, Some(value)),
        })
    }

    fn tuple_variant<V: Visitor<'de>>(self, len: usize, inner: V) -> Result<V::Value, A::Error> {
        let Some((key, value)) = self
            .location
            .value
            .and_then(Value::as_object)
            .and_then(|fields| fields.iter().next())
        else {
            return self.inner.tuple_variant(len, inner);
        };
        let path = Path::Key(self.location.path, key);
        self.inner.tuple_variant(
            len,
            Trace {
                inner,
                location: self.location.child(&path, Some(value)),
            },
        )
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        fields: &'static [&'static str],
        inner: V,
    ) -> Result<V::Value, A::Error> {
        let Some((key, value)) = self
            .location
            .value
            .and_then(Value::as_object)
            .and_then(|fields| fields.iter().next())
        else {
            return self.inner.struct_variant(fields, inner);
        };
        let path = Path::Key(self.location.path, key);
        self.inner.struct_variant(
            fields,
            Trace {
                inner,
                location: self.location.child(&path, Some(value)),
            },
        )
    }
}
