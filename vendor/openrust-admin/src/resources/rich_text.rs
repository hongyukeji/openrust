//! 仅存储完整的富文本文档，拒绝链接、嵌入对象和增量修改指令。
use super::{Field, FieldControl, Rule, Value};
use openrust::validation::{RuleContext, RuleFailure};
use serde::{Deserialize, de::IgnoredAny};
use std::collections::BTreeMap;

pub(crate) const MAX_BYTES: usize = 65_535;
pub(crate) const MAX_OPS: usize = 1024;

impl Field {
    /// 通过受限的 Quill Delta JSON 字符串交换富文本。
    pub const fn rich_text(mut self) -> Self {
        self.control = Some(FieldControl::RichText);
        self
    }
}

// flatten 强制对象形态，防止按字段顺序把数组反序列化为结构体。
type Extra = BTreeMap<String, IgnoredAny>;

#[derive(Deserialize)]
struct Document {
    ops: Vec<Insert>,
    #[serde(flatten)]
    extra: Extra,
}

#[derive(Deserialize)]
struct Insert {
    insert: String,
    #[serde(default)]
    attributes: Style,
    #[serde(flatten)]
    extra: Extra,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Style {
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    #[serde(flatten)]
    extra: Extra,
}

fn valid(raw: &str) -> bool {
    if raw.len() > MAX_BYTES {
        return false;
    }
    let Ok(doc) = serde_json::from_str::<Document>(raw) else {
        return false;
    };
    doc.extra.is_empty()
        && doc.ops.len() <= MAX_OPS
        && doc.ops.last().is_some_and(|op| op.insert.ends_with('\n'))
        && doc.ops.iter().any(|op| !op.insert.trim().is_empty())
        && doc.ops.iter().all(|op| {
            let style = &op.attributes;
            op.extra.is_empty()
                && style.extra.is_empty()
                && !op.insert.is_empty()
                && !op
                    .insert
                    .chars()
                    .any(|c| c.is_control() && !matches!(c, '\t' | '\n'))
                && (!(style.bold || style.italic || style.underline || style.strike)
                    || !op.insert.contains('\n'))
        })
}

pub(super) fn rule() -> Rule {
    Rule::custom(|_: &RuleContext<'_>, _: &str, value: Option<&Value>| {
        if value.is_none_or(|v| v.is_null() || v.as_str().is_some_and(valid)) {
            Ok(Vec::new())
        } else {
            Ok(vec![RuleFailure::new("validation.regex")])
        }
    })
}
