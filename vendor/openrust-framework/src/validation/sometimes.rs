use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// 区分请求省略的字段与实际提交的字段。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sometimes<T> {
    #[default]
    Missing,
    Present(T),
}

impl<T> Sometimes<T> {
    pub const fn present(&self) -> Option<&T> {
        match self {
            Self::Missing => None,
            Self::Present(value) => Some(value),
        }
    }

    pub const fn is_missing(&self) -> bool {
        matches!(self, Self::Missing)
    }
}

impl<T> Sometimes<Option<T>> {
    pub const fn is_null(&self) -> bool {
        matches!(self, Self::Present(None))
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Sometimes<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        T::deserialize(deserializer).map(Self::Present)
    }
}

impl<T: Serialize> Serialize for Sometimes<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Missing => serializer.serialize_none(),
            Self::Present(value) => value.serialize(serializer),
        }
    }
}
