use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use serde_json::Value;

use crate::http::{HttpError, Request, UploadedFile};

use super::{
    InputNumber, Validate, ValidationError, ValidationResult, input_aliases::InputAliases,
    nested_input::JsonConditionMatcher, path, validator::json_condition_matches,
};

/// Structured request data supplied to a validator.
#[derive(Clone, Debug)]
pub struct Data {
    input: Arc<Value>,
    projection: ProjectionMetadata,
    aliases: InputAliases,
    uploads: BTreeMap<String, UploadedFile>,
    upload_shape: Value,
    numbers: BTreeMap<String, InputNumber>,
    submitted: Option<Arc<SubmittedInput>>,
}

struct SubmittedInput {
    input: Arc<Value>,
    uploads: BTreeMap<String, UploadedFile>,
    numbers: BTreeMap<String, InputNumber>,
}

impl std::fmt::Debug for SubmittedInput {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SubmittedInput")
            .finish_non_exhaustive()
    }
}

impl SubmittedInput {
    fn scope(&self, attribute: &str, wrapped: bool) -> ValidationResult<Self> {
        let input = path::expand(
            &self.input,
            &path::parse(attribute)?,
            &mut path::Budget::default(),
        )?
        .into_iter()
        .next()
        .and_then(|(_, value)| value)
        .cloned()
        .unwrap_or(Value::Null);
        let relative = relative_scope(attribute, wrapped);
        let uploads = self
            .uploads
            .iter()
            .filter_map(|(key, file)| Some((relative(key)?, file.clone())))
            .collect();
        Ok(Self {
            input: Arc::new(if wrapped {
                Value::Array(vec![input])
            } else {
                input
            }),
            uploads,
            numbers: scoped_numbers(&self.numbers, relative),
        })
    }
}

/// 收集已构造输入中的文件，并复用请求上传形状的索引格式。
#[doc(hidden)]
#[derive(Default)]
pub struct ProjectedUploads(Vec<UploadedFile>);

impl ProjectedUploads {
    pub(super) fn push(&mut self, file: &UploadedFile) -> Value {
        let index = self.0.len().to_string();
        self.0.push(file.clone());
        Value::String(index)
    }

    pub(super) fn attach(self, data: &mut Data, indices: &Value) -> ValidationResult<()> {
        data.attach_uploads(indices, &self.0)
    }
}

#[derive(Clone, Default)]
struct ProjectionMetadata {
    confirmed: BTreeMap<String, Value>,
    counts: BTreeMap<String, usize>,
    texts: BTreeMap<String, Value>,
    defaults: BTreeMap<String, Value>,
    json_fields: BTreeMap<Vec<String>, JsonConditionMatcher>,
    ordered_sequences: BTreeSet<Vec<String>>,
}

impl ProjectionMetadata {
    fn record_count(&mut self, segments: &[String], count: usize) {
        if let Ok(field) = segments
            .iter()
            .try_fold(String::new(), |prefix, key| path::join(&prefix, key))
        {
            self.counts.insert(field, count);
        }
    }
}

impl std::fmt::Debug for ProjectionMetadata {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProjectionMetadata")
            .field("counts", &self.counts.len())
            .field("texts", &self.texts.len())
            .field("defaults", &self.defaults.len())
            .field("json_fields", &self.json_fields.len())
            .finish()
    }
}

/// 记录由整体 JSON 值投影的字段路径，供请求输入合并时使用。
#[doc(hidden)]
#[derive(Default)]
pub struct JsonProjectionPaths {
    submitted: Option<Arc<Value>>,
    set_items: BTreeMap<String, Value>,
    path: Vec<String>,
    fields: BTreeMap<Vec<String>, JsonConditionMatcher>,
    ordered_sequences: BTreeSet<Vec<String>>,
    opaque_order: bool,
}

impl JsonProjectionPaths {
    // 表单数字键按数值排序后解码成 Vec，定位子集合时必须回到原键。
    pub(super) fn sequence_keys(&self, len: usize) -> Option<Vec<String>> {
        let mut value = self.submitted.as_deref()?;
        for part in &self.path {
            value = match value {
                Value::Array(items) => items.get(super::form_value::list_index(part)?)?,
                Value::Object(fields) => fields.get(part)?,
                _ => return None,
            };
        }
        let fields = value.as_object().filter(|fields| fields.len() == len)?;
        let order = super::form_value::list_indices(fields)?;
        let keys = fields.keys().collect::<Vec<_>>();
        Some(
            order
                .into_iter()
                .map(|index| keys[index].to_owned())
                .collect(),
        )
    }

    pub(super) fn visit_set_items(&mut self, mut visit: impl FnMut(&mut Self, &mut Value)) {
        if self.set_items.is_empty() {
            return;
        }
        let Ok(field) = self
            .path
            .iter()
            .try_fold(String::new(), |prefix, key| path::join(&prefix, key))
        else {
            return;
        };
        // 暂时取出本层，允许成员在原提交位置递归访问下一层集合。
        let Some(mut items) = self.set_items.remove(&field) else {
            return;
        };
        match &mut items {
            Value::Array(values) => {
                for (index, item) in values.iter_mut().enumerate() {
                    self.under(&index.to_string(), |paths| visit(paths, item));
                }
            }
            Value::Object(values) => {
                for (key, item) in values {
                    self.under(key, |paths| visit(paths, item));
                }
            }
            _ => {}
        }
        self.set_items.insert(field, items);
    }

    // 集合成员使用解码值执行规则，有序子列表仍沿用表单提交的数字键。
    pub(super) fn restore_set_item_positions(&mut self, item: &mut Value) {
        match item {
            Value::Array(values) => {
                let keys = self
                    .ordered_sequences
                    .contains(&self.path)
                    .then(|| self.sequence_keys(values.len()))
                    .flatten();
                if let Some(keys) = keys.filter(|keys| {
                    keys.iter()
                        .enumerate()
                        .any(|(index, key)| *key != index.to_string())
                }) {
                    let mut keyed = serde_json::Map::new();
                    for (key, mut value) in keys.into_iter().zip(std::mem::take(values)) {
                        self.under(&key, |paths| paths.restore_set_item_positions(&mut value));
                        keyed.insert(key, value);
                    }
                    *item = Value::Object(keyed);
                } else {
                    for (index, value) in values.iter_mut().enumerate() {
                        self.under(&index.to_string(), |paths| {
                            paths.restore_set_item_positions(value);
                        });
                    }
                }
            }
            Value::Object(fields) => {
                for (key, value) in fields {
                    self.under(key, |paths| paths.restore_set_item_positions(value));
                }
            }
            _ => {}
        }
    }

    pub fn under(&mut self, key: &str, visit: impl FnOnce(&mut Self)) {
        self.path.push(key.to_owned());
        visit(self);
        self.path.pop();
    }

    pub fn under_input_field(
        &mut self,
        key: &str,
        inspect_order: bool,
        visit: impl FnOnce(&mut Self),
    ) {
        let opaque_order = self.opaque_order;
        self.opaque_order |= !inspect_order;
        self.under(key, visit);
        self.opaque_order = opaque_order;
    }

    pub(super) fn include_ordered_sequence(&mut self) {
        if !self.opaque_order {
            self.ordered_sequences.insert(self.path.clone());
        }
    }

    pub fn include_current(&mut self, matcher: JsonConditionMatcher) {
        self.fields.insert(self.path.clone(), matcher);
    }
}

impl Data {
    #[doc(hidden)]
    pub fn with_json_projection(mut self, paths: JsonProjectionPaths) -> Self {
        self.projection.json_fields = paths.fields;
        self.projection.ordered_sequences = paths.ordered_sequences;
        self
    }

    /// Builds validation input from a JSON object or array.
    pub fn new(input: Value) -> ValidationResult<Self> {
        check(&input)?;
        Ok(Self {
            input: Arc::new(input),
            projection: ProjectionMetadata::default(),
            aliases: InputAliases::default(),
            uploads: BTreeMap::new(),
            upload_shape: Value::Null,
            numbers: BTreeMap::new(),
            submitted: None,
        })
    }

    pub(super) fn uploaded_files(&self) -> &BTreeMap<String, UploadedFile> {
        &self.uploads
    }

    pub(super) fn preserve_json_decimals<T: Validate>(&mut self, request: &Request) {
        self.remember_submission();
        super::json_decimal::preserve::<T>(request, &mut self.input);
    }

    pub(super) fn into_parts(self) -> (Value, BTreeMap<String, UploadedFile>) {
        drop(self.submitted);
        (Arc::unwrap_or_clone(self.input), self.uploads)
    }

    pub(super) fn remember_submission(&mut self) {
        self.submitted.get_or_insert_with(|| {
            Arc::new(SubmittedInput {
                input: Arc::clone(&self.input),
                uploads: self.uploads.clone(),
                numbers: self.numbers.clone(),
            })
        });
    }

    pub(super) fn has_submission(&self) -> bool {
        self.submitted.is_some()
    }

    pub(super) fn input_snapshot(
        &self,
        submitted: bool,
    ) -> (&Value, &BTreeMap<String, UploadedFile>) {
        if let Some(snapshot) = self.submitted.as_deref().filter(|_| submitted) {
            (&snapshot.input, &snapshot.uploads)
        } else {
            (&self.input, &self.uploads)
        }
    }

    // 借用子项索引中的父路径，使规则读取对象时无需复制整棵输入树。
    pub(super) fn input_container_path(&self, submitted: bool, path: &str) -> Option<&str> {
        let (uploads, numbers) = match self.submitted.as_deref().filter(|_| submitted) {
            Some(snapshot) => (&snapshot.uploads, &snapshot.numbers),
            None => (&self.uploads, &self.numbers),
        };
        if uploads.is_empty() && numbers.is_empty() {
            return None;
        }
        let prefix = format!("{path}.");
        fn parent<'a, T>(index: &'a BTreeMap<String, T>, prefix: &str) -> Option<&'a str> {
            use std::ops::Bound::{Included, Unbounded};
            let (key, _) = index
                .range::<str, _>((Included(prefix), Unbounded))
                .next()?;
            key.starts_with(prefix).then(|| &key[..prefix.len() - 1])
        }
        parent(uploads, &prefix).or_else(|| parent(numbers, &prefix))
    }

    pub(super) fn input_number(
        &self,
        submitted: bool,
        attribute: &str,
        value: &Value,
    ) -> Option<&InputNumber> {
        let numbers = self
            .submitted
            .as_deref()
            .filter(|_| submitted)
            .map_or(&self.numbers, |snapshot| &snapshot.numbers);
        numbers
            .get(attribute)
            .filter(|number| number.matches_json(value))
    }

    /// Combines request input and the typed uploads from the multipart parser.
    pub async fn from_request(request: &mut Request) -> Result<Self, HttpError> {
        let (input, numbers) = request.values_for_input_tree().await?;
        let mut data = Self::new(input)?;
        if let Some(numbers) = numbers {
            // 路径以验证转义规则编码。超出验证路径预算的值由原有规则路径检查处理。
            data.numbers = numbers
                .into_iter()
                .filter_map(|(keys, number)| {
                    let path = keys
                        .iter()
                        .try_fold(String::new(), |prefix, key| path::join(&prefix, key))
                        .ok()?;
                    Some((path, number))
                })
                .collect();
        } else {
            let (indices, files) = request.validation_uploads().await?;
            data.attach_uploads(indices, files)?;
        }
        Ok(data)
    }

    fn attach_uploads(&mut self, indices: &Value, files: &[UploadedFile]) -> ValidationResult<()> {
        if !files.is_empty() {
            self.upload_shape =
                collect_uploads(indices, files, &mut String::new(), &mut self.uploads)?;
            merge_uploads(Arc::make_mut(&mut self.input), &self.upload_shape);
            check(&self.input)?;
        }
        Ok(())
    }

    /// Converts application action input while retaining uploaded files and array keys.
    pub fn from_request_value(input: &crate::http::RequestValue) -> ValidationResult<Self> {
        let mut uploads = BTreeMap::new();
        let mut numbers = BTreeMap::new();
        let (input, upload_shape) = request_values(input, "", 0, &mut uploads, &mut numbers)?;
        check(&input)?;
        Ok(Self {
            input: Arc::new(input),
            projection: ProjectionMetadata::default(),
            aliases: InputAliases::default(),
            uploads,
            upload_shape,
            numbers,
            submitted: None,
        })
    }

    /// Replaces the scalar input while retaining uploaded files for validation.
    pub fn replace(&mut self, input: Value) -> ValidationResult<()> {
        self.replace_input(input)?;
        self.projection = ProjectionMetadata::default();
        self.aliases = InputAliases::default();
        self.numbers.clear();
        Ok(())
    }

    pub(super) fn replace_field(&mut self, input: Value, attribute: &str) -> ValidationResult<()> {
        self.replace_input(input)?;
        self.forget_projection(attribute);
        Ok(())
    }

    fn replace_input(&mut self, mut input: Value) -> ValidationResult<()> {
        check(&input)?;
        if !self.uploads.is_empty() {
            merge_uploads(&mut input, &self.upload_shape);
            check(&input)?;
        }
        self.input = Arc::new(input);
        Ok(())
    }

    pub(super) fn overlay_projection(&mut self, projection: Data) -> ValidationResult<()> {
        self.overlay_projection_except(projection, &[])
    }

    pub(super) fn overlay_projection_except(
        &mut self,
        projection: Data,
        failed: &[Vec<String>],
    ) -> ValidationResult<()> {
        fn merge(
            raw: &mut Value,
            projected: Value,
            path: &mut Vec<String>,
            metadata: &mut ProjectionMetadata,
            failed: &[Vec<String>],
            json_fields: &BTreeMap<Vec<String>, JsonConditionMatcher>,
            ordered_sequences: &BTreeSet<Vec<String>>,
        ) {
            if failed.iter().any(|failed| failed == path) {
                return;
            }
            let has_failed_child = || failed.iter().any(|failed| failed.starts_with(path));
            let can_merge_positions = || !has_failed_child() || ordered_sequences.contains(path);
            if json_fields.contains_key(path.as_slice()) {
                if !has_failed_child() {
                    *raw = projected;
                }
                return;
            }
            match (raw, projected) {
                (Value::Object(raw), Value::Object(projected)) => {
                    if !json_fields.is_empty() {
                        raw.retain(|key, _| {
                            if projected.contains_key(key) {
                                return true;
                            }
                            path.push(key.clone());
                            let keep = !json_fields.contains_key(path.as_slice())
                                || failed.iter().any(|failed| failed.starts_with(path));
                            path.pop();
                            keep
                        });
                    }
                    for (key, value) in projected {
                        let child_failed = || {
                            failed.iter().any(|failure| {
                                failure.starts_with(path) && failure.get(path.len()) == Some(&key)
                            })
                        };
                        // 合并后会保留辅助输入，整体确认只比较 DTO 实际投影的字段。
                        if (value.is_array() || value.is_object())
                            && raw.contains_key(&format!("{key}_confirmation"))
                            && !child_failed()
                            && let Ok(field) = path
                                .iter()
                                .chain(std::iter::once(&key))
                                .try_fold(String::new(), |prefix, key| path::join(&prefix, key))
                        {
                            metadata.confirmed.insert(field, value.clone());
                        }
                        if let Some(submitted) = raw.get_mut(&key) {
                            path.push(key);
                            merge(
                                submitted,
                                value,
                                path,
                                metadata,
                                failed,
                                json_fields,
                                ordered_sequences,
                            );
                            path.pop();
                        } else if !value.is_null()
                            && !child_failed()
                            && let Ok(field) = path
                                .iter()
                                .try_fold(String::new(), |prefix, part| path::join(&prefix, part))
                                .and_then(|prefix| path::join(&prefix, &key))
                        {
                            metadata.defaults.insert(field, value);
                        }
                    }
                }
                (raw @ Value::Object(_), Value::Array(projected))
                    if can_merge_positions()
                        && let Some(fields) = raw.as_object()
                        && let Some(order) = super::form_value::list_indices(fields) =>
                {
                    if order.len() == projected.len() {
                        let mut fields = raw
                            .as_object_mut()
                            .expect("已匹配数字键对象")
                            .iter_mut()
                            .collect::<Vec<_>>();
                        for (position, value) in order.into_iter().zip(projected) {
                            let (key, submitted) = &mut fields[position];
                            path.push((*key).clone());
                            merge(
                                submitted,
                                value,
                                path,
                                metadata,
                                failed,
                                json_fields,
                                ordered_sequences,
                            );
                            path.pop();
                        }
                    } else if !has_failed_child() {
                        metadata.record_count(path, order.len());
                        *raw = Value::Array(projected);
                    }
                }
                (Value::Array(raw), Value::Array(projected))
                    if can_merge_positions() && raw.len() == projected.len() =>
                {
                    for (index, (submitted, value)) in raw.iter_mut().zip(projected).enumerate() {
                        path.push(index.to_string());
                        merge(
                            submitted,
                            value,
                            path,
                            metadata,
                            failed,
                            json_fields,
                            ordered_sequences,
                        );
                        path.pop();
                    }
                }
                // 先保留失败分支，再按未改变下标的有序序列合并其他成员。
                (_, _) if has_failed_child() => {}
                (raw @ Value::Array(_), Value::Array(projected)) => {
                    if let Some(submitted) = raw.as_array() {
                        metadata.record_count(path, submitted.len());
                    }
                    *raw = Value::Array(projected);
                }
                (raw @ Value::String(_), projected @ Value::String(_)) if raw != &projected => {
                    let submitted = std::mem::replace(raw, projected);
                    if let Ok(field) = path
                        .iter()
                        .try_fold(String::new(), |prefix, key| path::join(&prefix, key))
                    {
                        metadata.texts.insert(field, submitted);
                    }
                }
                (raw, projected) => *raw = projected,
            }
        }
        if !(self.input.is_object() && projection.input.is_object()) {
            return Ok(());
        }
        // 保留未投影的原始值，如嵌套对象中的确认字段。
        let mut updated = self.input.as_ref().clone();
        let mut metadata = ProjectionMetadata::default();
        let mut json_fields = projection.projection.json_fields;
        let ordered_sequences = projection.projection.ordered_sequences;
        merge(
            &mut updated,
            Arc::unwrap_or_clone(projection.input),
            &mut Vec::new(),
            &mut metadata,
            failed,
            &json_fields,
            &ordered_sequences,
        );
        self.replace_input(updated)?;
        json_fields.retain(|field, _| {
            !failed
                .iter()
                .any(|failed| field.starts_with(failed) || failed.starts_with(field))
        });
        metadata.json_fields = json_fields;
        self.projection = metadata;
        Ok(())
    }

    pub(super) fn json_matcher(
        &self,
        attribute: &str,
    ) -> ValidationResult<Option<JsonConditionMatcher>> {
        let fields = &self.projection.json_fields;
        if fields.is_empty() {
            return Ok(None);
        }
        let Some(path) = concrete_path(attribute)? else {
            return Ok(None);
        };
        if let Some(matcher) = fields.get(&path) {
            return Ok(Some(*matcher));
        }
        Ok((0..path.len())
            .any(|length| fields.contains_key(&path[..length]))
            .then_some(json_condition_matches))
    }

    pub(super) fn submitted_count(&self, attribute: &str) -> Option<usize> {
        self.projection.counts.get(attribute).copied()
    }

    /// 原提交文本仅在类型化投影改变其拼写时记录，供格式敏感的规则使用。
    pub(super) fn submitted_text(&self, attribute: &str) -> Option<&Value> {
        self.projection.texts.get(attribute)
    }

    pub(super) fn condition_value<'a>(
        &'a self,
        attribute: &str,
        submitted: Option<&'a Value>,
    ) -> ValidationResult<Option<Cow<'a, Value>>> {
        let defaults = &self.projection.defaults;
        if defaults.is_empty() {
            return Ok(submitted.map(Cow::Borrowed));
        }
        let Some(submitted) = submitted else {
            let mut parent = Some(attribute.to_owned());
            while let Some(field) = parent {
                if let Some(default) = defaults.get(&field) {
                    let suffix = attribute.strip_prefix(&field).unwrap_or_default();
                    let value = if let Some(suffix) = suffix.strip_prefix('.') {
                        path::expand(default, &path::parse(suffix)?, &mut path::Budget::default())?
                            .into_iter()
                            .next()
                            .and_then(|(_, value)| value)
                    } else {
                        Some(default)
                    };
                    return Ok(value.map(Cow::Borrowed));
                }
                parent = path::parent(&field)?;
            }
            return Ok(None);
        };
        let prefix = format!("{attribute}.");
        let mut decoded = Cow::Borrowed(submitted);
        for (field, value) in defaults.range(prefix.clone()..) {
            let Some(relative) = field.strip_prefix(&prefix) else {
                break;
            };
            let relative = path::parse(relative)?;
            if path::expand(&decoded, &relative, &mut path::Budget::default())?
                .into_iter()
                .all(|(_, existing)| existing.is_none())
            {
                path::set(decoded.to_mut(), &relative, value.clone())?;
            }
        }
        Ok(Some(decoded))
    }

    pub(super) fn normalize_aliases<T: Validate>(&mut self, normalize_typed_keys: bool) {
        self.remember_submission();
        if let Some(fields) = Arc::make_mut(&mut self.input).as_object_mut() {
            self.aliases.normalize_typed_keys = normalize_typed_keys;
            T::normalize_input_aliases(fields, &mut self.aliases);
            self.aliases.normalize_typed_keys = false;
        }
        self.normalize_input_paths();
    }

    pub(super) fn normalize_decoded<T: Validate>(&mut self, decoded: &T) {
        self.aliases.has_decoded_value = true;
        self.normalize_aliases::<T>(true);
        self.aliases.has_decoded_value = false;
        if !self.aliases.set_items.is_empty() {
            let mut paths = JsonProjectionPaths {
                submitted: Some(Arc::clone(&self.input)),
                set_items: std::mem::take(&mut self.aliases.set_items),
                ..Default::default()
            };
            decoded.project_set_items(&mut paths);
            self.aliases.set_items = paths.set_items;
        }
    }

    pub(super) fn map_collisions(&self) -> impl Iterator<Item = &String> {
        self.aliases.map_collisions.iter()
    }

    pub(super) fn set_items(&self) -> &BTreeMap<String, Value> {
        &self.aliases.set_items
    }

    pub(super) fn normalize_rule_aliases(
        &mut self,
        aliases: &[(String, Vec<String>)],
    ) -> ValidationResult<()> {
        self.remember_submission();
        for (name, aliases) in aliases {
            self.aliases.preferred_path(
                Arc::make_mut(&mut self.input),
                &path::parse(name)?,
                aliases,
            )?;
        }
        self.normalize_input_paths();
        Ok(())
    }

    fn normalize_input_paths(&mut self) {
        if !self.aliases.has_renames() {
            return;
        }
        if !self.uploads.is_empty() {
            self.aliases.rename_shape(&mut self.upload_shape);
            self.uploads = std::mem::take(&mut self.uploads)
                .into_iter()
                .map(|(field, upload)| {
                    (self.aliases.canonical_key(&field).unwrap_or(field), upload)
                })
                .collect();
        }
        self.numbers = std::mem::take(&mut self.numbers)
            .into_iter()
            .map(|(field, number)| (self.aliases.canonical_key(&field).unwrap_or(field), number))
            .collect();
    }

    pub(super) fn submitted_renames(&self) -> impl Iterator<Item = (&str, &str)> {
        self.aliases.renamed()
    }

    pub(super) fn comparison(
        &self,
        field: &str,
    ) -> ValidationResult<Option<super::input_aliases::Comparison>> {
        if self.json_matcher(field)?.is_some() {
            return Ok(Some(super::input_aliases::Comparison::Json));
        }
        Ok(self.aliases.comparisons.get(field).copied())
    }

    pub(super) fn confirmation(
        &self,
        attribute: &str,
    ) -> Option<&super::text_transform::TypedConfirmation> {
        self.aliases.confirmation(attribute)
    }

    pub(super) fn enable_plain_confirmations(&mut self) {
        self.aliases.enable_plain_confirmations();
    }

    pub(super) fn error_key(&self, field: &str) -> String {
        self.aliases.error_key(field)
    }

    pub(super) fn canonical_key(&self, submitted: &str) -> Option<String> {
        self.aliases.canonical_key(submitted)
    }

    pub(super) fn submitted_key(&self, canonical: &str) -> Option<String> {
        self.aliases.submitted_key(canonical)
    }

    pub(super) fn confirmed_projection(&self, field: &str) -> Option<&Value> {
        self.projection.confirmed.get(field)
    }

    pub(super) fn submitted_value(&self, field: &str) -> ValidationResult<Option<&Value>> {
        let Some(submitted) = &self.submitted else {
            return Ok(None);
        };
        let key = self.submitted_key(field);
        Ok(path::expand(
            &submitted.input,
            &path::parse(key.as_deref().unwrap_or(field))?,
            &mut path::Budget::default(),
        )?
        .into_iter()
        .next()
        .and_then(|(_, value)| value))
    }

    pub(super) fn confirmation_value(&self, field: &str) -> ValidationResult<Option<&Value>> {
        // 集合投影只包含 DTO 字段，确认值仍属于各自提交位置的原始对象。
        if !self.aliases.set_items.is_empty()
            && field
                .match_indices('.')
                .any(|(index, _)| self.aliases.set_items.contains_key(&field[..index]))
            && self.submitted.is_some()
        {
            return self.submitted_value(field);
        }
        Ok(self
            .attributes(field)?
            .into_iter()
            .next()
            .and_then(|(_, value)| value))
    }

    pub(super) fn canonical_segments(&self, submitted: &[String]) -> Option<Vec<String>> {
        let path = submitted
            .iter()
            .try_fold(String::new(), |prefix, name| path::join(&prefix, name))
            .ok()?;
        concrete_path(&self.canonical_key(&path)?).ok()?
    }

    fn forget_projection(&mut self, attribute: &str) {
        let is_child = |path: &str, parent: &str| {
            path.strip_prefix(parent)
                .is_some_and(|suffix| suffix.starts_with('.'))
        };
        let unaffected = |field: &str| {
            field != attribute && !is_child(field, attribute) && !is_child(attribute, field)
        };
        self.projection.counts.retain(|field, _| unaffected(field));
        self.projection
            .confirmed
            .retain(|field, _| unaffected(field));
        self.numbers.retain(|field, _| unaffected(field));
        self.projection.texts.retain(|field, _| unaffected(field));
        self.projection
            .defaults
            .retain(|field, _| unaffected(field));
        if !self.projection.json_fields.is_empty()
            && let Ok(Some(path)) = concrete_path(attribute)
        {
            self.projection
                .json_fields
                .retain(|field, _| !field.starts_with(&path) && !path.starts_with(field));
        }
    }

    /// 排除字段时同步移除上传文件及其形状，避免再次合并恢复已排除的数据。
    pub(super) fn forget(&mut self, attribute: &str) -> ValidationResult<()> {
        let segments = path::parse(attribute)?;
        path::forget(Arc::make_mut(&mut self.input), &segments)?;
        self.forget_projection(attribute);
        self.forget_files(attribute)
    }

    pub(super) fn forget_files(&mut self, attribute: &str) -> ValidationResult<()> {
        if !self.upload_shape.is_null() {
            path::forget(&mut self.upload_shape, &path::parse(attribute)?)?;
        }
        self.uploads
            .retain(|path, _| path != attribute && !path.starts_with(&format!("{attribute}.")));
        Ok(())
    }

    /// Returns the JSON input, representing typed file leaves as null.
    pub fn as_value(&self) -> &Value {
        &self.input
    }

    /// Returns an upload by its dotted validation path.
    pub fn file(&self, attribute: &str) -> Option<&UploadedFile> {
        self.uploads.get(attribute)
    }

    /// 子验证器只重定向当前值的路径，上传内容继续共享原文件句柄。
    pub(super) fn scope(
        &self,
        attribute: &str,
        input: Value,
        wrapped: bool,
    ) -> ValidationResult<Self> {
        check(&input)?;
        let relative = relative_scope(attribute, wrapped);
        let uploads = self
            .uploads
            .iter()
            .filter_map(|(path, file)| Some((relative(path)?, file.clone())))
            .collect();
        let mut json_fields = BTreeMap::new();
        if !self.projection.json_fields.is_empty()
            && let Some(scope) = concrete_path(attribute)?
        {
            for (field, matcher) in &self.projection.json_fields {
                let relative = field
                    .strip_prefix(scope.as_slice())
                    .map(|relative| (relative, *matcher))
                    .or_else(|| {
                        scope
                            .starts_with(field)
                            .then_some((&[][..], json_condition_matches as JsonConditionMatcher))
                    });
                if let Some((relative, matcher)) = relative {
                    let mut location = Vec::new();
                    if wrapped {
                        location.push("0".to_owned());
                    }
                    location.extend_from_slice(relative);
                    json_fields.insert(location, matcher);
                }
            }
        }
        let projection = ProjectionMetadata {
            confirmed: self
                .projection
                .confirmed
                .iter()
                .filter_map(|(path, value)| Some((relative(path)?, value.clone())))
                .collect(),
            counts: self
                .projection
                .counts
                .iter()
                .filter_map(|(path, count)| Some((relative(path)?, *count)))
                .collect(),
            texts: self
                .projection
                .texts
                .iter()
                .filter_map(|(path, value)| Some((relative(path)?, value.clone())))
                .collect(),
            defaults: self
                .projection
                .defaults
                .iter()
                .filter_map(|(path, value)| Some((relative(path)?, value.clone())))
                .collect(),
            json_fields,
            ..ProjectionMetadata::default()
        };
        let shape = path::expand(
            &self.upload_shape,
            &path::parse(attribute)?,
            &mut path::Budget::default(),
        )?
        .into_iter()
        .next()
        .and_then(|(_, value)| value)
        .cloned()
        .unwrap_or(Value::Null);
        let upload_shape = if wrapped {
            Value::Array(vec![shape])
        } else {
            shape
        };
        let submitted = self
            .submitted
            .as_ref()
            .map(|snapshot| {
                let submitted = self.submitted_key(attribute);
                snapshot.scope(submitted.as_deref().unwrap_or(attribute), wrapped)
            })
            .transpose()?;
        Ok(Self {
            input: Arc::new(input),
            projection,
            numbers: scoped_numbers(&self.numbers, &relative),
            aliases: self.aliases.scoped(relative),
            uploads,
            upload_shape,
            submitted: submitted.map(Arc::new),
        })
    }

    pub(super) fn uploads(&self) -> &BTreeMap<String, UploadedFile> {
        &self.uploads
    }

    /// Resolves a dot path or wildcard against this input.
    ///
    /// An absent child beneath a matched parent is returned with no value.
    /// An explicit JSON null remains a supplied value.
    pub fn attributes(&self, attribute: &str) -> ValidationResult<Vec<(String, Option<&Value>)>> {
        path::expand_with_sets(
            &self.input,
            &path::parse(attribute)?,
            &mut path::Budget::default(),
            self.set_items(),
        )
    }
}

fn scoped_numbers(
    numbers: &BTreeMap<String, InputNumber>,
    relative: impl Fn(&str) -> Option<String>,
) -> BTreeMap<String, InputNumber> {
    numbers
        .iter()
        .filter_map(|(path, number)| Some((relative(path)?, number.clone())))
        .collect()
}

fn concrete_path(attribute: &str) -> ValidationResult<Option<Vec<String>>> {
    Ok(path::parse(attribute)?
        .into_iter()
        .map(|segment| match segment {
            path::Segment::Key(key) => Some(key),
            path::Segment::Any => None,
        })
        .collect())
}

fn relative_scope(attribute: &str, wrapped: bool) -> impl Fn(&str) -> Option<String> {
    let prefix = format!("{attribute}.");
    move |path: &str| {
        let key = if path == attribute {
            ""
        } else {
            path.strip_prefix(&prefix)?
        };
        Some(if wrapped {
            if key.is_empty() {
                "0".to_owned()
            } else {
                format!("0.{key}")
            }
        } else {
            key.to_owned()
        })
    }
}

fn check(input: &Value) -> ValidationResult<()> {
    if !(input.is_object() || input.is_array()) {
        return Err(ValidationError::InvalidPath);
    }
    path::inspect(input)
}

fn collect_uploads(
    indices: &Value,
    files: &[UploadedFile],
    prefix: &mut String,
    output: &mut BTreeMap<String, UploadedFile>,
) -> ValidationResult<Value> {
    Ok(match indices {
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(key, child)| {
                    Ok((
                        key.clone(),
                        path::with_segment(prefix, key, |prefix| {
                            collect_uploads(child, files, prefix, output)
                        })?,
                    ))
                })
                .collect::<ValidationResult<_>>()?,
        ),
        Value::Array(fields) => Value::Array(
            fields
                .iter()
                .enumerate()
                .map(|(index, child)| {
                    path::with_segment(prefix, &index.to_string(), |prefix| {
                        collect_uploads(child, files, prefix, output)
                    })
                })
                .collect::<ValidationResult<_>>()?,
        ),
        Value::String(index) => {
            let file = index
                .parse::<usize>()
                .ok()
                .and_then(|index| files.get(index))
                .ok_or(ValidationError::InvalidPath)?;
            output.insert(prefix.to_owned(), file.clone());
            // Keep an internal leaf marker until merging so sparse arrays retain their text inputs.
            Value::Bool(true)
        }
        _ => Value::Null,
    })
}

fn merge_uploads(input: &mut Value, shape: &Value) {
    match shape {
        Value::Object(fields) => {
            if !input.is_object() {
                let map = match std::mem::take(input) {
                    Value::Array(values) => values
                        .into_iter()
                        .enumerate()
                        .map(|(index, value)| (index.to_string(), value))
                        .collect(),
                    _ => serde_json::Map::new(),
                };
                *input = Value::Object(map);
            }
            let input = input.as_object_mut().expect("object input");
            for (key, child) in fields {
                merge_uploads(input.entry(key).or_insert(Value::Null), child);
            }
        }
        Value::Array(fields) => {
            if let Value::Object(input) = input {
                for (index, child) in fields
                    .iter()
                    .enumerate()
                    .filter(|(_, child)| !child.is_null())
                {
                    merge_uploads(input.entry(index.to_string()).or_insert(Value::Null), child);
                }
            } else {
                if !input.is_array() {
                    *input = Value::Array(Vec::new());
                }
                let input = input.as_array_mut().expect("array input");
                input.resize(input.len().max(fields.len()), Value::Null);
                for (input, shape) in input.iter_mut().zip(fields) {
                    merge_uploads(input, shape);
                }
            }
        }
        Value::Bool(true) => *input = Value::Null,
        _ => {}
    }
}

fn request_values(
    value: &crate::http::RequestValue,
    prefix: &str,
    depth: usize,
    uploads: &mut BTreeMap<String, UploadedFile>,
    numbers: &mut BTreeMap<String, InputNumber>,
) -> ValidationResult<(Value, Value)> {
    use crate::{http::RequestValue, support::ArrayKey};
    if depth > crate::support::DATA_MAX_DEPTH {
        return Err(ValidationError::LimitsExceeded);
    }
    match value {
        RequestValue::Value(value) => Ok((value.clone(), Value::Null)),
        RequestValue::Number(number) => {
            numbers.insert(prefix.to_owned(), number.clone());
            Ok((number.json_value(), Value::Null))
        }
        RequestValue::File(file) => {
            uploads.insert(prefix.to_owned(), file.clone());
            Ok((Value::Null, Value::Bool(true)))
        }
        RequestValue::Array(fields) => {
            let sequence = fields.keys().enumerate().all(
                |(index, key)| matches!(key, ArrayKey::Integer(value) if *value == index as i64),
            );
            let values = fields
                .iter()
                .map(|(key, child)| {
                    let key = match key {
                        ArrayKey::Integer(value) => value.to_string(),
                        ArrayKey::String(value) => value.clone(),
                    };
                    let (input, shape) = request_values(
                        child,
                        &path::join(prefix, &key)?,
                        depth + 1,
                        uploads,
                        numbers,
                    )?;
                    Ok((key, input, shape))
                })
                .collect::<ValidationResult<Vec<_>>>()?;
            if sequence {
                Ok((
                    Value::Array(values.iter().map(|(_, input, _)| input.clone()).collect()),
                    Value::Array(values.into_iter().map(|(_, _, shape)| shape).collect()),
                ))
            } else {
                Ok((
                    Value::Object(
                        values
                            .iter()
                            .map(|(key, input, _)| (key.clone(), input.clone()))
                            .collect(),
                    ),
                    Value::Object(
                        values
                            .into_iter()
                            .map(|(key, _, shape)| (key, shape))
                            .collect(),
                    ),
                ))
            }
        }
    }
}
