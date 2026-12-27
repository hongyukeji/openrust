use std::collections::BTreeMap;

use serde_json::{Map, Value};

use super::{
    Rule, ValidationError, ValidationResult, path, rule::Kind, text_transform::TypedConfirmation,
    validator::unescape,
};

#[derive(Clone, Copy, Debug)]
pub(super) enum Comparison {
    Decimal,
    Json,
    Normalize(fn(&mut Value)),
}

/// 将用于规则的规范字段键映射回实际提交键。
#[derive(Clone, Debug, Default)]
pub struct InputAliases {
    pub(super) has_decoded_value: bool,
    pub(super) normalize_typed_keys: bool,
    pub(super) set_items: BTreeMap<String, Value>,
    pub(super) map_collisions: std::collections::BTreeSet<String>,
    renamed: BTreeMap<String, String>,
    confirmations: BTreeMap<String, TypedConfirmation>,
    pub(super) comparisons: BTreeMap<String, Comparison>,
    record_plain_confirmations: bool,
    path: Vec<String>,
}

impl InputAliases {
    pub(super) fn set_transform(&self) -> Option<super::TextTransform> {
        let mut field = String::new();
        for key in &self.path {
            path::push_segment(&mut field, key).ok()?;
            if let Some(transform) = self
                .confirmation(&field)
                .and_then(TypedConfirmation::text_transform)
            {
                return Some(transform);
            }
        }
        None
    }

    pub(super) fn record_set_items(&mut self, items: Value) {
        if let Ok(field) = self
            .path
            .iter()
            .try_fold(String::new(), |prefix, key| path::join(&prefix, key))
        {
            self.set_items.insert(field, items);
        }
    }

    pub(super) fn mark_map_collision(&mut self) {
        if let Ok(field) = self
            .path
            .iter()
            .try_fold(String::new(), |prefix, key| path::join(&prefix, key))
        {
            self.map_collisions.insert(field);
        }
    }

    pub fn field(
        &mut self,
        fields: &mut Map<String, Value>,
        name: &str,
        aliases: &[&str],
        visit: impl FnOnce(&mut Value, &mut Self),
    ) {
        self.path.push(name.to_owned());
        if !fields.contains_key(name) {
            let mut submitted = aliases
                .iter()
                .copied()
                .filter(|key| fields.contains_key(*key));
            if let Some(key) = submitted.next()
                && submitted.next().is_none()
                && let Ok(path) = self
                    .path
                    .iter()
                    .try_fold(String::new(), |prefix, key| path::join(&prefix, key))
                && let Some(value) = fields.shift_remove(key)
            {
                self.renamed.insert(path, key.to_owned());
                fields.insert(name.to_owned(), value);
            }
        }
        if let Some(value) = fields.get_mut(name) {
            visit(value, self);
        }
        self.path.pop();
    }

    fn field_path(&self, name: &str) -> Option<String> {
        self.path
            .iter()
            .map(String::as_str)
            .chain(std::iter::once(name))
            .try_fold(String::new(), |prefix, key| path::join(&prefix, key))
            .ok()
    }

    pub(super) fn field_comparison(&mut self, name: &str, comparison: Comparison) {
        if let Some(path) = self.field_path(name) {
            self.comparisons.insert(path, comparison);
        }
    }

    /// 记录规范字段的类型化确认策略，供后续追加的动态规则使用。
    pub fn field_confirmation(&mut self, name: &str, rule: Rule) {
        if let Kind::TypedConfirmation(confirmation) = rule.0
            && let Some(path) = self.field_path(name)
        {
            self.confirmations.insert(path, confirmation);
        }
    }

    pub(super) fn confirmation(&self, field: &str) -> Option<&TypedConfirmation> {
        self.confirmations.get(field)
    }

    pub(super) fn enable_plain_confirmations(&mut self) {
        self.record_plain_confirmations = true;
    }

    pub fn records_plain_confirmations(&self) -> bool {
        self.record_plain_confirmations
    }

    /// 在指定对象中按规则声明顺序取首个别名，错误键保留提交名称。
    pub(super) fn preferred_path(
        &mut self,
        input: &mut Value,
        path: &[path::Segment],
        aliases: &[String],
    ) -> ValidationResult<()> {
        let Some((segment, remaining)) = path.split_first() else {
            return Ok(());
        };
        let path::Segment::Key(key) = segment else {
            return Err(ValidationError::InvalidPath);
        };
        if remaining.is_empty() {
            if let Some(fields) = input.as_object_mut()
                && let Some(alias) = aliases.iter().find(|alias| fields.contains_key(*alias))
            {
                self.field(fields, key, &[alias.as_str()], |_, _| {});
            }
            return Ok(());
        }
        let child = match input {
            Value::Array(items) => key
                .parse::<usize>()
                .ok()
                .and_then(|index| items.get_mut(index)),
            Value::Object(fields) => fields.get_mut(key),
            _ => None,
        };
        if let Some(child) = child {
            self.path.push(key.clone());
            let result = self.preferred_path(child, remaining, aliases);
            self.path.pop();
            result?;
        }
        Ok(())
    }

    pub fn sequence(&mut self, value: &mut Value, visit: impl Fn(&mut Value, &mut Self)) {
        if let Some(items) = value.as_array_mut() {
            for (index, item) in items.iter_mut().enumerate() {
                self.path.push(index.to_string());
                visit(item, self);
                self.path.pop();
            }
        } else if let Some(items) = value.as_object_mut()
            && items
                .keys()
                .all(|key| super::form_value::list_index(key).is_some())
        {
            for (key, item) in items {
                self.path.push(key.clone());
                visit(item, self);
                self.path.pop();
            }
        }
    }

    pub(super) fn normalize_map_keys<K>(&mut self, fields: &mut Map<String, Value>)
    where
        K: super::nested_input::InputMapKey,
    {
        let mut seen = std::collections::HashSet::with_capacity(fields.len());
        let mut changes = BTreeMap::new();
        for raw in fields.keys() {
            let Some(decoded) = K::decode_key(raw) else {
                continue;
            };
            let canonical = decoded.to_string();
            if !seen.insert(decoded) {
                self.mark_map_collision();
                return;
            }
            if canonical != *raw {
                changes.insert(raw.clone(), canonical);
            }
        }
        if changes.is_empty() || !self.normalize_typed_keys {
            return;
        }
        // 保留提交顺序，规则使用解码后的键，错误路径仍使用原始拼写。
        for (raw, value) in std::mem::take(fields) {
            if let Some(key) = changes.remove(&raw)
                && let Ok(field) = self
                    .path
                    .iter()
                    .chain(std::iter::once(&key))
                    .try_fold(String::new(), |prefix, part| path::join(&prefix, part))
            {
                self.renamed.insert(field, raw);
                fields.insert(key, value);
            } else {
                fields.insert(raw, value);
            }
        }
    }

    pub fn map(&mut self, value: &mut Value, visit: impl Fn(&mut Value, &mut Self)) {
        if let Some(items) = value.as_object_mut() {
            for (key, item) in items.iter_mut() {
                self.path.push(key.clone());
                visit(item, self);
                self.path.pop();
            }
        }
    }

    pub(super) fn error_key(&self, attribute: &str) -> String {
        if self.renamed.is_empty() {
            return unescape(attribute);
        }
        self.submitted_path(attribute)
            .unwrap_or_else(|| unescape(attribute))
    }

    pub(super) fn canonical_key(&self, attribute: &str) -> Option<String> {
        let mut canonical = String::new();
        for segment in path::parse(attribute).ok()? {
            let path::Segment::Key(submitted) = segment else {
                return None;
            };
            let mapped = self.renamed.iter().find_map(|(field, alias)| {
                (alias == &submitted
                    && path::parent(field).ok()?.as_deref().unwrap_or_default() == canonical)
                    .then_some(field)
            });
            canonical = match mapped {
                Some(field) => field.clone(),
                None => path::join(&canonical, &submitted).ok()?,
            };
        }
        Some(canonical)
    }

    pub(super) fn renamed(&self) -> impl Iterator<Item = (&str, &str)> {
        self.renamed
            .iter()
            .map(|(path, alias)| (path.as_str(), alias.as_str()))
    }

    pub(super) fn has_renames(&self) -> bool {
        !self.renamed.is_empty()
    }

    pub(super) fn rename_shape(&self, shape: &mut Value) {
        for (field, alias) in &self.renamed {
            let Ok(mut segments) = path::parse(field) else {
                continue;
            };
            let Some(path::Segment::Key(name)) = segments.pop() else {
                continue;
            };
            let parent = segments
                .into_iter()
                .try_fold(&mut *shape, |value, segment| {
                    let path::Segment::Key(key) = segment else {
                        return None;
                    };
                    match value {
                        Value::Object(fields) => fields.get_mut(&key),
                        Value::Array(items) => items.get_mut(key.parse::<usize>().ok()?),
                        _ => None,
                    }
                });
            if let Some(Value::Object(fields)) = parent
                && let Some(value) = fields.shift_remove(alias)
            {
                fields.insert(name, value);
            }
        }
    }

    pub(super) fn scoped(&self, relative: impl Fn(&str) -> Option<String>) -> Self {
        Self {
            has_decoded_value: false,
            normalize_typed_keys: false,
            set_items: self
                .set_items
                .iter()
                .filter_map(|(field, items)| Some((relative(field)?, items.clone())))
                .collect(),
            map_collisions: self
                .map_collisions
                .iter()
                .filter_map(|field| relative(field))
                .collect(),
            renamed: self
                .renamed
                .iter()
                .filter_map(|(field, alias)| Some((relative(field)?, alias.clone())))
                .collect(),
            comparisons: self
                .comparisons
                .iter()
                .filter_map(|(field, comparison)| Some((relative(field)?, *comparison)))
                .collect(),
            confirmations: self
                .confirmations
                .iter()
                .filter_map(|(field, confirmation)| Some((relative(field)?, confirmation.clone())))
                .collect(),
            record_plain_confirmations: self.record_plain_confirmations,
            path: Vec::new(),
        }
    }

    fn submitted_path(&self, attribute: &str) -> Option<String> {
        Some(self.submitted_segments(attribute)?.join("."))
    }

    pub(super) fn submitted_key(&self, attribute: &str) -> Option<String> {
        if self.renamed.is_empty() {
            return None;
        }
        self.submitted_segments(attribute)?
            .iter()
            .try_fold(String::new(), |prefix, key| path::join(&prefix, key).ok())
    }

    fn submitted_segments(&self, attribute: &str) -> Option<Vec<String>> {
        let mut prefix = String::new();
        let mut submitted = Vec::new();
        for segment in path::parse(attribute).ok()? {
            let path::Segment::Key(key) = segment else {
                return None;
            };
            prefix = path::join(&prefix, &key).ok()?;
            submitted.push(self.renamed.get(&prefix).cloned().unwrap_or(key));
        }
        Some(submitted)
    }
}
