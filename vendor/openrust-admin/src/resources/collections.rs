//! 列表以 JSON 数组通过 HTTP 和钩子，仅在存储与电子表格边界转成文本。
use super::{Field, FieldControl, FieldType, HttpError, Rule, Value};
use openrust::validation::{RuleContext, RuleFailure};
use std::collections::BTreeSet;

fn valid_key(key: &str) -> bool {
    valid_text(key, 100)
}

fn valid_text(key: &str, limit: usize) -> bool {
    !key.is_empty()
        && key.trim() == key
        && !key.chars().any(char::is_control)
        && key.chars().count() <= limit
}

impl Field {
    /// 自由输入的有序标签，区分大小写。
    pub const fn tags(mut self, max: u8) -> Self {
        self.control = Some(FieldControl::Tags(max));
        self
    }

    /// 可逐行编辑、重排的单行文本数组。关系子项请使用 HAS_MANY。
    pub const fn repeater(mut self, max: u8) -> Self {
        self.control = Some(FieldControl::Repeater(max));
        self
    }

    /// 多个固定可选值。关联实体使用资源的 SELECTS。
    pub const fn multi_select(
        mut self,
        max: u8,
        choices: &'static [(&'static str, &'static str)],
    ) -> Self {
        self.control = Some(FieldControl::MultiSelect { max, choices });
        self
    }

    /// 双栏选择固定选项，沿用多选的有序数组契约。
    pub const fn transfer(
        mut self,
        max: u8,
        choices: &'static [(&'static str, &'static str)],
    ) -> Self {
        self.control = Some(FieldControl::Transfer { max, choices });
        self
    }

    /// 有序键值对，按二元数组传输，保留重复键供服务端拒绝。
    pub const fn key_value(mut self, max: u8) -> Self {
        self.control = Some(FieldControl::KeyValue(max));
        self
    }

    pub(crate) fn collection_limit(&self) -> Option<u8> {
        match self.control? {
            FieldControl::Tags(max)
            | FieldControl::Repeater(max)
            | FieldControl::KeyValue(max)
            | FieldControl::Transfer { max, .. }
            | FieldControl::MultiSelect { max, .. } => Some(max),
            _ => None,
        }
    }

    pub(super) fn valid_collection(&self) -> bool {
        if self.kind != FieldType::Text
            || self.name == "id"
            || self.options.is_some()
            || self.initial.is_some()
            || self.filterable
            || self.sortable
            || self.only_when_required
            || !matches!(self.collection_limit(), Some(1..=100))
        {
            return false;
        }
        if let Some(
            FieldControl::MultiSelect { choices, .. } | FieldControl::Transfer { choices, .. },
        ) = self.control
        {
            let mut keys = BTreeSet::new();
            return !choices.is_empty()
                && choices.iter().all(|(key, label)| {
                    valid_key(key) && !label.trim().is_empty() && keys.insert(key)
                });
        }
        true
    }

    fn valid_items(&self, items: &[Value]) -> bool {
        let mut keys = BTreeSet::new();
        items.iter().all(|item| {
            let key = match self.control {
                Some(FieldControl::KeyValue(_)) => {
                    let Some([key, value]) = item.as_array().map(Vec::as_slice) else {
                        return false;
                    };
                    if !value.is_null()
                        && !value.as_str().is_some_and(|value| {
                            value.chars().count() <= 500 && !value.contains('\0')
                        })
                    {
                        return false;
                    }
                    key
                }
                _ => item,
            };
            let Some(key) = key.as_str() else {
                return false;
            };
            let limit = if matches!(self.control, Some(FieldControl::Repeater(_))) {
                500
            } else {
                100
            };
            valid_text(key, limit)
                && keys.insert(key)
                && match self.control {
                    Some(
                        FieldControl::MultiSelect { choices, .. }
                        | FieldControl::Transfer { choices, .. },
                    ) => choices.iter().any(|(k, _)| *k == key),
                    _ => true,
                }
        })
    }

    pub(super) fn collection_rule(&self) -> Rule {
        let field = *self;
        Rule::custom(move |_: &RuleContext<'_>, _: &str, value: Option<&Value>| {
            if let Some(value) = value
                && !value.is_null()
            {
                let valid = value
                    .as_array()
                    .is_some_and(|items| items.len() <= 100 && field.valid_items(items))
                    && value.to_string().len() <= 16000;
                if !valid {
                    return Ok(vec![RuleFailure::new("validation.in")]);
                }
            }
            Ok(Vec::new())
        })
    }

    pub(super) fn decode_column(&self, value: Value) -> Result<Value, HttpError> {
        if value.is_null() || self.collection_limit().is_none() {
            return Ok(value);
        }
        value
            .as_str()
            .and_then(|text| serde_json::from_str::<Value>(text).ok())
            .filter(|v| v.as_array().is_some_and(|items| self.valid_items(items)))
            .ok_or_else(|| openrust::abort_with(500, "资源列表字段无法读取").into())
    }
}
