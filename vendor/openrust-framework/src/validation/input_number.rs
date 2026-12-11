use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, de};
use serde_json::{Number, value::RawValue};

/// 请求中的 JSON 数字，保留原有精度、尾零和指数写法。
#[derive(Clone, Serialize)]
#[serde(transparent)]
pub struct InputNumber(Box<RawValue>);

impl InputNumber {
    pub fn as_str(&self) -> &str {
        self.0.get()
    }

    pub fn as_i64(&self) -> Option<i64> {
        self.as_str().parse().ok()
    }

    pub fn as_u64(&self) -> Option<u64> {
        self.as_str().parse().ok()
    }

    pub fn as_f64(&self) -> Option<f64> {
        self.as_str()
            .parse::<f64>()
            .ok()
            .filter(|number| number.is_finite())
    }

    pub(super) fn from_valid_number(text: String) -> Self {
        Self(RawValue::from_string(text).expect("数字格式化结果应是有效的 JSON"))
    }

    pub(crate) fn json_value(&self) -> serde_json::Value {
        serde_json::from_str::<Number>(self.as_str()).map_or_else(
            |_| self.as_str().to_owned().into(),
            serde_json::Value::Number,
        )
    }

    pub(super) fn matches_json(&self, value: &serde_json::Value) -> bool {
        match serde_json::from_str::<Number>(self.as_str()) {
            Ok(number) => value.as_number() == Some(&number),
            Err(_) => value.as_str() == Some(self.as_str()),
        }
    }
}

impl<'de> Deserialize<'de> for InputNumber {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = Box::<RawValue>::deserialize(deserializer)?;
        if raw
            .get()
            .starts_with(|character: char| character == '-' || character.is_ascii_digit())
        {
            Ok(Self(raw))
        } else {
            Err(de::Error::custom("输入必须是 JSON 数字"))
        }
    }
}

impl fmt::Debug for InputNumber {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_tuple("InputNumber")
            .field(&self.as_str())
            .finish()
    }
}

impl fmt::Display for InputNumber {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl PartialEq for InputNumber {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl Eq for InputNumber {}

impl From<Number> for InputNumber {
    fn from(number: Number) -> Self {
        Self::from_valid_number(number.to_string())
    }
}

macro_rules! integer_input_numbers {
    ($($number:ty),+ $(,)?) => {$(
        impl From<$number> for InputNumber {
            fn from(number: $number) -> Self {
                Self::from_valid_number(number.to_string())
            }
        }
    )+};
}

integer_input_numbers!(
    i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize
);
