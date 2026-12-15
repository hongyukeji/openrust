use serde::de::{self, DeserializeSeed, Deserializer, Visitor};

// 只有目标类型请求整数时才检查拼写，字符串键和结构体字段名原样传递。
pub(super) struct KeySeed<S> {
    seed: S,
    canonical: bool,
}

pub(super) fn canonical_integer(key: &str) -> bool {
    match key.as_bytes() {
        [b'0'] => true,
        [b'1'..=b'9', rest @ ..] | [b'-', b'1'..=b'9', rest @ ..] => {
            rest.iter().all(u8::is_ascii_digit)
        }
        _ => false,
    }
}

impl<S> KeySeed<S> {
    pub(super) fn new(seed: S, key: &str) -> Self {
        let canonical = canonical_integer(key);
        Self { seed, canonical }
    }
}

impl<'de, S: DeserializeSeed<'de>> DeserializeSeed<'de> for KeySeed<S> {
    type Value = S::Value;

    fn deserialize<D: Deserializer<'de>>(self, source: D) -> Result<Self::Value, D::Error> {
        self.seed.deserialize(Key {
            source,
            canonical: self.canonical,
        })
    }
}

struct Key<D> {
    source: D,
    canonical: bool,
}

macro_rules! integers {
    ($($method:ident),+ $(,)?) => {$(
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
            if !self.canonical {
                return Err(de::Error::custom("整数映射键必须使用规范十进制写法"));
            }
            self.source.$method(visitor)
        }
    )+};
}

macro_rules! delegate {
    ($($method:ident $(($($arg:ident: $ty:ty),+))?),+ $(,)?) => {$(
        fn $method<V: Visitor<'de>>(self, $($($arg: $ty,)*)? visitor: V) -> Result<V::Value, Self::Error> {
            self.source.$method($($($arg,)*)? visitor)
        }
    )+};
}

impl<'de, D: Deserializer<'de>> Deserializer<'de> for Key<D> {
    type Error = D::Error;

    integers!(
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
    );

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        visitor.visit_newtype_struct(self)
    }

    delegate!(
        deserialize_any,
        deserialize_bool,
        deserialize_f32,
        deserialize_f64,
        deserialize_char,
        deserialize_str,
        deserialize_string,
        deserialize_bytes,
        deserialize_byte_buf,
        deserialize_option,
        deserialize_unit,
        deserialize_unit_struct(name: &'static str),
        deserialize_seq,
        deserialize_tuple(len: usize),
        deserialize_tuple_struct(name: &'static str, len: usize),
        deserialize_map,
        deserialize_struct(name: &'static str, fields: &'static [&'static str]),
        deserialize_enum(name: &'static str, variants: &'static [&'static str]),
        deserialize_identifier,
        deserialize_ignored_any,
    );
}
