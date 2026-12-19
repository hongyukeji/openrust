use super::{Field, FieldAccess, HttpError, Resource, Value, json, translated};
use std::collections::BTreeSet;

/// 仅控制表单分区的呈现方式。提交时仍对整条记录验证并写入一次。
#[derive(serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FormLayout {
    Sections,
    Dividers,
    Tabs,
    Steps,
}

/// 可折叠的表单分区。字段名引用已登记的表单项、关联或子表。
pub struct FormSection {
    pub name: &'static str,
    pub label: &'static str,
    pub fields: &'static [&'static str],
    pub columns: u8,
    pub collapsible: bool,
}

impl FormSection {
    pub const fn new(
        name: &'static str,
        label: &'static str,
        fields: &'static [&'static str],
    ) -> Self {
        Self {
            name,
            label,
            fields,
            columns: 1,
            collapsible: false,
        }
    }

    pub const fn columns(mut self, count: u8) -> Self {
        self.columns = count;
        self
    }

    pub const fn collapsible(mut self) -> Self {
        self.collapsible = true;
        self
    }
}

pub(super) fn valid<R: Resource>(form: &[&Field], valid: impl Fn(&str) -> bool) -> bool {
    let mut names = BTreeSet::new();
    let mut used = BTreeSet::new();
    R::FORM_SECTIONS.iter().all(|section| {
        valid(section.name)
            && names.insert(section.name)
            && !section.label.trim().is_empty()
            && !section.fields.is_empty()
            && (1..=4).contains(&section.columns)
            && section.fields.iter().all(|&key| {
                used.insert(key)
                    && (form.iter().any(|f| f.name == key)
                        || R::SELECTS.iter().any(|s| s.name == key)
                        || R::HAS_MANY.iter().any(|s| s.name == key))
            })
    })
}

pub(super) fn sections<R: Resource>(
    writable: &[&str],
    access: &FieldAccess,
) -> Result<Vec<Value>, HttpError> {
    let mut out = Vec::new();
    for section in R::FORM_SECTIONS {
        let fields: Vec<_> = section
            .fields
            .iter()
            .copied()
            .filter(|&key| {
                writable.contains(&key)
                    || (!access.hidden.contains(key)
                        && (R::SELECTS.iter().any(|s| s.name == key)
                            || R::HAS_MANY.iter().any(|s| s.name == key)))
            })
            .collect();
        if fields.is_empty() {
            continue;
        }
        let label = match R::TRANSLATIONS {
            Some(prefix) => translated(
                &format!("{prefix}.sections.{}", section.name),
                section.label,
            )?,
            None => section.label.to_owned(),
        };
        out.push(json!({"name":section.name,"label":label,"fields":fields,"columns":section.columns,"collapsible":section.collapsible}));
    }
    Ok(out)
}
