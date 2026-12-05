use std::collections::BTreeMap;

use super::ValueOperand;

/// 按声明顺序保存列赋值。为同一列重新赋值时保留它的位置。
#[derive(Clone, Default)]
pub struct Values(pub(super) Vec<(String, ValueOperand)>);

impl Values {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 为列或 JSON 路径设置绑定值或 SQL 表达式。
    #[must_use]
    pub fn set(mut self, column: impl Into<String>, value: impl Into<ValueOperand>) -> Self {
        let column = column.into();
        let value = value.into();
        if let Some((_, current)) = self.0.iter_mut().find(|(name, _)| *name == column) {
            *current = value;
        } else {
            self.0.push((column, value));
        }
        self
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn columns(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|(name, _)| name.as_str())
    }
}

impl<V: Into<ValueOperand>> From<BTreeMap<String, V>> for Values {
    fn from(values: BTreeMap<String, V>) -> Self {
        Self(
            values
                .into_iter()
                .map(|(name, value)| (name, value.into()))
                .collect(),
        )
    }
}

/// 按声明顺序构造赋值，支持标识符和字符串列名。
#[macro_export]
macro_rules! values {
    (@key $key:ident) => { stringify!($key) };
    (@key $key:literal) => { $key };
    ($($key:tt : $value:expr),* $(,)?) => {
        $crate::database::Values::new() $(.set($crate::values!(@key $key), $value))*
    };
}
