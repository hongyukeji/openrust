use serde::{Deserialize, Deserializer, de};
use serde_json::Value;

/// 普通 JSON 对象属性不能被当作 serde_json 的内部 RawValue 传输标记。
pub(crate) fn parse_json_value(raw: &[u8]) -> Result<Value, serde_json::Error> {
    const MARKER: &[u8] = b"private::RawValue";
    let may_contain_marker = raw.windows(MARKER.len()).any(|bytes| bytes == MARKER)
        || raw.windows(2).any(|bytes| bytes == b"\\u");
    if may_contain_marker {
        return serde_json::from_slice::<LiteralValue>(raw).map(|value| value.0);
    }
    serde_json::from_slice(raw)
}

struct LiteralValue(Value);

impl<'de> Deserialize<'de> for LiteralValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(LiteralVisitor)
    }
}

struct LiteralVisitor;

impl<'de> de::Visitor<'de> for LiteralVisitor {
    type Value = LiteralValue;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("JSON 值")
    }

    fn visit_bool<E: de::Error>(self, value: bool) -> Result<LiteralValue, E> {
        Ok(LiteralValue(Value::Bool(value)))
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<LiteralValue, E> {
        Ok(LiteralValue(Value::from(value)))
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<LiteralValue, E> {
        Ok(LiteralValue(Value::from(value)))
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<LiteralValue, E> {
        Ok(LiteralValue(Value::from(value)))
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<LiteralValue, E> {
        Ok(LiteralValue(Value::String(value.to_owned())))
    }

    fn visit_string<E: de::Error>(self, value: String) -> Result<LiteralValue, E> {
        Ok(LiteralValue(Value::String(value)))
    }

    fn visit_unit<E: de::Error>(self) -> Result<LiteralValue, E> {
        Ok(LiteralValue(Value::Null))
    }

    fn visit_seq<A: de::SeqAccess<'de>>(self, mut sequence: A) -> Result<LiteralValue, A::Error> {
        let mut items = Vec::new();
        while let Some(LiteralValue(value)) = sequence.next_element()? {
            items.push(value);
        }
        Ok(LiteralValue(Value::Array(items)))
    }

    fn visit_map<A: de::MapAccess<'de>>(self, mut object: A) -> Result<LiteralValue, A::Error> {
        let mut items = serde_json::Map::new();
        while let Some((key, LiteralValue(value))) = object.next_entry()? {
            items.insert(key, value);
        }
        Ok(LiteralValue(Value::Object(items)))
    }
}
