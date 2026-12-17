use std::{borrow::Cow, sync::Arc};

use serde::Serialize;
use serde_json::{Map, Value};

use super::TestResponse;
use crate::support::{
    Arr, data_get, php_array_key, php_loose_string_equal, php_loose_value_equal,
    php_regular_compare, php_stable_sort_by,
};

pub(super) fn value_at_path<'a>(value: &'a Value, path: &str) -> Option<&'a Value> {
    if path.is_empty() {
        return Some(value);
    }
    path.split('.').try_fold(value, json_path_child)
}

pub(super) fn json_path_child<'a>(value: &'a Value, segment: &str) -> Option<&'a Value> {
    match value {
        Value::Object(fields) => fields.get(segment),
        Value::Array(items) => segment
            .parse::<usize>()
            .ok()
            .and_then(|index| items.get(index)),
        _ => None,
    }
}

impl TestResponse {
    /// 严格比较 JSON 子集。额外字段和末尾项目允许存在，数组按位置检查。
    #[track_caller]
    pub fn assert_json(&self, expected: impl Serialize) -> &Self {
        let actual = self.assertion_json_document();
        let expected = self.serialize_expectation(expected);
        if let Some(reason) = json_difference(actual, &expected, false) {
            panic!(
                "响应 JSON 缺少预期子集：{reason}{}",
                self.response_diagnostic()
            );
        }
        self
    }

    #[track_caller]
    pub fn assert_json_contains(&self, expected: impl Serialize) -> &Self {
        self.assert_json(expected)
    }

    /// 严格比较完整 JSON，保留数组顺序及数组与对象的区别。
    #[track_caller]
    pub fn assert_exact_json(&self, expected: impl Serialize) -> &Self {
        let actual = self.assertion_json_document();
        let expected = self.serialize_expectation(expected);
        if let Some(reason) = json_difference(actual, &expected, true) {
            panic!(
                "响应 JSON 不完全相同：{reason}{}",
                self.response_diagnostic()
            );
        }
        self
    }

    #[track_caller]
    pub fn assert_json_exact(&self, expected: impl Serialize) -> &Self {
        self.assert_exact_json(expected)
    }

    /// 严格比较完整 JSON，递归忽略数组顺序。
    #[track_caller]
    pub fn assert_similar_json(&self, expected: impl Serialize) -> &Self {
        let actual = sort_json(self.assertion_json_document());
        let expected = sort_json(&self.serialize_expectation(expected));
        if let Some(reason) = json_difference(&actual, &expected, true) {
            panic!(
                "响应 JSON 不相似（排序后）：{reason}{}",
                self.response_diagnostic()
            );
        }
        self
    }

    #[track_caller]
    pub fn assert_json_similar(&self, expected: impl Serialize) -> &Self {
        self.assert_similar_json(expected)
    }

    #[track_caller]
    pub(super) fn assertion_json_document(&self) -> &Value {
        self.assertion_json_shared()
    }

    #[track_caller]
    pub(super) fn assertion_json_shared(&self) -> &Arc<Value> {
        let error = match self.decoded_json_shared() {
            Ok(document) => return document,
            Err(error) => error,
        };
        panic!("响应不是有效 JSON\n{error}{}", self.response_diagnostic())
    }

    #[track_caller]
    pub(super) fn serialize_expectation(&self, expected: impl Serialize) -> Value {
        serde_json::to_value(expected).unwrap_or_else(|error| {
            panic!(
                "无法序列化断言的预期值，{error}{}",
                self.response_diagnostic()
            )
        })
    }

    #[track_caller]
    pub(super) fn json_value(&self) -> &Value {
        self.decode_response_json().unwrap_or_else(|error| {
            panic!("响应不是有效 JSON\n{error}\n{}", self.response_diagnostic())
        })
    }

    /// 按 PHP 数组与标量比较规则检查 JSON 子集。
    #[track_caller]
    pub fn assert_json_php(&self, expected: &Value, strict: bool) -> &Self {
        let actual = self.json_value();
        assert!(
            actual.is_array() || actual.is_object(),
            "JSON 子集要求数组或对象{}",
            self.response_diagnostic()
        );
        assert!(
            expected.is_array() || expected.is_object(),
            "JSON 子集必须为数组或对象{}",
            self.response_diagnostic()
        );
        let replaced = replace_recursive(actual, expected);
        assert!(
            if strict {
                strict_equal(actual, &replaced)
            } else {
                php_loose_value_equal(actual, &replaced)
            },
            "JSON 不包含预期子集 {expected}，实际为 {actual}{}",
            self.response_diagnostic()
        );
        self
    }

    /// 检查响应根数组或对象的项目数。
    #[track_caller]
    pub fn assert_json_count(&self, count: usize) -> &Self {
        self.assert_json_count_at("", count)
    }

    /// 通过支持通配符的 PHP 点路径选择并计数 JSON 集合。
    #[track_caller]
    pub fn assert_json_count_php(&self, count: usize, key: Option<&str>) -> &Self {
        let value = data_get(self.json_value(), key);
        self.check_json_count(count, value.as_ref(), key)
    }

    /// 对点号路径指向的 JSON 数组或对象计数，空路径表示响应根。
    #[track_caller]
    pub fn assert_json_count_at(&self, path: &str, count: usize) -> &Self {
        self.check_json_count(
            count,
            value_at_path(self.assertion_json_document(), path),
            path,
        )
    }

    /// 按显式路径段计数，段内的点号按字段名处理。
    #[track_caller]
    pub fn assert_json_count_at_segments(&self, count: usize, segments: &[&str]) -> &Self {
        assert!(
            segments.len() <= crate::support::DATA_MAX_DEPTH,
            "JSON 路径深度超过支持范围{}",
            self.response_diagnostic()
        );
        let value = crate::support::data_read(self.json_value(), segments);
        self.check_json_count(count, value.as_ref(), segments)
    }

    #[track_caller]
    fn check_json_count(
        &self,
        count: usize,
        value: Option<&Value>,
        path: impl std::fmt::Debug,
    ) -> &Self {
        let actual = match value {
            Some(Value::Array(items)) => items.len(),
            Some(Value::Object(items)) => items.len(),
            None => panic!(
                "JSON 路径 {path:?} 不存在，预期 {count} 项{}",
                self.response_diagnostic()
            ),
            Some(_) => panic!(
                "JSON 路径 {path:?} 不是可计数的数组或对象，预期 {count} 项{}",
                self.response_diagnostic()
            ),
        };
        assert!(
            actual == count,
            "JSON 路径 {path:?} 项目数量不匹配，预期 {count} 项，实际 {actual} 项{}",
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_json_paths(&self, paths: &Map<String, Value>) -> &Self {
        for (path, value) in paths {
            self.assert_json_path(path, value);
        }
        self
    }

    #[track_caller]
    pub fn assert_json_path_canonicalizing(&self, path: &str, expected: &Value) -> &Self {
        let actual = data_get(self.json_value(), Some(path)).unwrap_or(Value::Null);
        self.check_json_path_canonicalizing(path, &actual, expected)
    }

    /// 按显式路径段比较 JSON 内容，忽略列表顺序。
    #[track_caller]
    pub fn assert_json_path_canonicalizing_at_segments(
        &self,
        segments: &[&str],
        expected: &Value,
    ) -> &Self {
        let actual = self.assertion_json_at_segments(segments);
        self.check_json_path_canonicalizing(format_args!("{segments:?}"), &actual, expected)
    }

    #[track_caller]
    fn check_json_path_canonicalizing(
        &self,
        path: impl std::fmt::Display,
        actual: &Value,
        expected: &Value,
    ) -> &Self {
        assert!(
            canonical_equal(actual, expected),
            "JSON 路径 {path} 的内容不匹配，实际 {actual}，预期 {expected}{}",
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_json_paths_canonicalizing(&self, paths: &Map<String, Value>) -> &Self {
        for (path, value) in paths {
            self.assert_json_path_canonicalizing(path, value);
        }
        self
    }

    /// 在任意单个 JSON 节点中查找严格匹配的子集。
    #[track_caller]
    pub fn assert_json_fragment(&self, expected: impl Serialize) -> &Self {
        let actual = self.assertion_json_document();
        let expected = self.serialize_expectation(expected);
        assert!(
            find_json_fragment(actual, &expected, "").is_some(),
            "JSON 缺少片段 {expected}，实际为 {actual}{}",
            self.response_diagnostic()
        );
        self
    }

    /// 按 PHP 规则逐键搜索片段，键值对可以分布在不同节点。
    #[track_caller]
    pub fn assert_json_fragment_php(&self, expected: &Value) -> &Self {
        let found = self.fragment_matches(expected);
        assert!(
            found.iter().all(|found| *found),
            "JSON 缺少片段 {expected}{}",
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_json_fragments(&self, expected: &[Value]) -> &Self {
        for fragment in expected {
            self.assert_json_fragment(fragment);
        }
        self
    }

    /// 检查整份 JSON 中没有节点包含指定片段。
    #[track_caller]
    pub fn assert_json_missing(&self, unexpected: impl Serialize) -> &Self {
        let actual = self.assertion_json_document();
        let unexpected = self.serialize_expectation(unexpected);
        if let Some(path) = find_json_fragment(actual, &unexpected, "") {
            let location = if path.is_empty() { "响应根" } else { &path };
            panic!(
                "JSON 的 {location} 包含不应出现的片段 {unexpected}，实际为 {actual}{}",
                self.response_diagnostic()
            );
        }
        self
    }

    /// 按 PHP 的逐键片段比较规则检查缺失。
    #[track_caller]
    pub fn assert_json_missing_php(&self, unexpected: &Value, exact: bool) -> &Self {
        let found = self.fragment_matches(unexpected);
        assert!(
            if exact {
                found.iter().any(|found| !found)
            } else {
                found.iter().all(|found| !found)
            },
            "JSON 包含不应出现的片段 {unexpected}{}",
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_json_missing_exact(&self, unexpected: &Value) -> &Self {
        self.assert_json_missing_php(unexpected, true)
    }

    fn fragment_matches(&self, expected: &Value) -> Vec<bool> {
        let actual = self.json_value();
        let actual = sorted(&json_root_array(actual));
        let actual = encode(&actual);
        entries(&sorted(expected))
            .into_iter()
            .map(|(key, value)| {
                let pair = if key == "0" {
                    Value::Array(vec![value])
                } else {
                    Value::Object(Map::from_iter([(key, value)]))
                };
                let pair = encode(&pair);
                let needle = &pair[1..pair.len() - 1];
                [']', '}', ',']
                    .iter()
                    .any(|suffix| actual.contains(&format!("{needle}{suffix}")))
            })
            .collect()
    }

    /// 按具体点路径检查缺失，显式 null 仍属于已存在的值。
    #[track_caller]
    pub fn assert_json_missing_path(&self, path: &str) -> &Self {
        let actual = self.assertion_json_document();
        if let Some(value) = value_at_path(actual, path) {
            panic!(
                "JSON 包含不应出现的路径 {path:?}，值为 {value}{}",
                self.response_diagnostic()
            );
        }
        self
    }

    /// 按 PHP 点路径规则检查缺失，支持通配符。
    #[track_caller]
    pub fn assert_json_missing_path_php(&self, path: &str) -> &Self {
        let actual = self.json_value();
        let exists = if path.contains('*') {
            let segments: Vec<_> = path.split('.').collect();
            Arr::dot(&json_root_array(actual))
                .unwrap_or_else(|error| {
                    panic!(
                        "JSON 深度超过支持范围，{error}{}",
                        self.response_diagnostic()
                    )
                })
                .keys()
                .any(|key| json_path_matches_prefix(&segments, key))
        } else {
            Arr::has(actual, path)
        };
        assert!(
            !exists,
            "JSON 包含不应出现的路径 {path}{}",
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_json_missing_paths(&self, paths: &[&str]) -> &Self {
        for path in paths {
            self.assert_json_missing_path(path);
        }
        self
    }

    #[track_caller]
    pub fn assert_json_structure(&self, structure: impl Serialize) -> &Self {
        self.assert_native_json_structure(structure, false)
    }

    /// 使用显式 JSON 数据核对结构。空数据值选用响应正文。
    #[track_caller]
    pub fn assert_json_structure_with_data(&self, structure: &Value, data: &Value) -> &Self {
        self.check_json_structure(structure, data, false)
    }

    #[track_caller]
    pub fn assert_exact_json_structure(&self, structure: impl Serialize) -> &Self {
        self.assert_native_json_structure(structure, true)
    }

    /// 使用显式 JSON 数据核对结构和全部字段。空数据值选用响应正文。
    #[track_caller]
    pub fn assert_exact_json_structure_with_data(&self, structure: &Value, data: &Value) -> &Self {
        self.check_json_structure(structure, data, true)
    }

    #[track_caller]
    fn assert_native_json_structure(&self, structure: impl Serialize, exact: bool) -> &Self {
        let actual = self.assertion_json_document();
        let structure = self.serialize_expectation(structure);
        if let Some(difference) = json_structure_difference(actual, &structure, "", exact) {
            panic!("{difference}{}", self.response_diagnostic());
        }
        self
    }

    #[track_caller]
    fn check_json_structure(&self, structure: &Value, data: &Value, exact: bool) -> &Self {
        let response = self.json_value();
        if structure.is_null() {
            assert!(
                response.is_array() || response.is_object(),
                "响应 JSON 必须为数组或对象{}",
                self.response_diagnostic()
            );
        } else {
            let data = if data.is_null() { response } else { data };
            check_structure(self, data, structure, exact);
        }
        self
    }

    /// 递归排序并按 PHP 序列化规则比较 JSON。
    #[track_caller]
    pub fn assert_similar_json_php(&self, expected: &Value) -> &Self {
        assert_eq!(
            encode(&sorted(&json_root_array(self.json_value()))),
            encode(&sorted(&json_root_array(expected))),
            "JSON 内容不相似{}",
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_json_is_array(&self, key: Option<&str>) -> &Self {
        let value = data_get(self.json_value(), key).unwrap_or(Value::Null);
        self.check_json_is_array(key, &value)
    }

    /// 按显式路径段检查解码后的值是否为列表。
    #[track_caller]
    pub fn assert_json_is_array_at_segments(&self, segments: &[&str]) -> &Self {
        let value = self.assertion_json_at_segments(segments);
        self.check_json_is_array(segments, &value)
    }

    #[track_caller]
    fn check_json_is_array(&self, key: impl std::fmt::Debug, value: &Value) -> &Self {
        assert!(
            is_php_list(value),
            "JSON 路径 {key:?} 不是列表{}",
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_json_is_object(&self, key: Option<&str>) -> &Self {
        let value = data_get(self.json_value(), key).unwrap_or(Value::Null);
        self.check_json_is_object(key, &value)
    }

    /// 按显式路径段检查解码后的值是否为关联对象。
    #[track_caller]
    pub fn assert_json_is_object_at_segments(&self, segments: &[&str]) -> &Self {
        let value = self.assertion_json_at_segments(segments);
        self.check_json_is_object(segments, &value)
    }

    #[track_caller]
    fn check_json_is_object(&self, key: impl std::fmt::Debug, value: &Value) -> &Self {
        assert!(
            value.is_object() && !is_php_list(value),
            "JSON 路径 {key:?} 不是关联对象{}",
            self.response_diagnostic()
        );
        self
    }
}

// 片段搜索只需要匹配结果，不为每次尝试构造差异文本。
fn json_difference(actual: &Value, expected: &Value, exact: bool) -> Option<String> {
    let mut path = String::new();
    let reason = compare_json(actual, expected, exact, Some(&mut path))?;
    let subject = if path.is_empty() { "响应根" } else { &path };
    Some(format!("{subject}：{reason}"))
}

fn compare_json(
    actual: &Value,
    expected: &Value,
    exact: bool,
    mut path: Option<&mut String>,
) -> Option<String> {
    let mut child = |key: &dyn std::fmt::Display, found: Option<&Value>, value: &Value| {
        use std::fmt::Write as _;
        let path = path.as_deref_mut();
        let length = path.as_ref().map_or(0, |path| path.len());
        let mut path = path;
        if let Some(path) = path.as_deref_mut() {
            if length != 0 {
                path.push('.');
            }
            let _ = write!(path, "{key}");
        }
        let reason = match found {
            Some(found) => compare_json(found, value, exact, path.as_deref_mut()),
            None => Some(
                path.as_ref()
                    .map_or_else(String::new, |_| "缺少字段或数组项".into()),
            ),
        };
        if reason.is_none()
            && let Some(path) = path
        {
            path.truncate(length);
        }
        reason
    };
    match (actual, expected) {
        (Value::Object(actual), Value::Object(expected)) => {
            for (key, value) in expected {
                if let Some(reason) = child(key, actual.get(key), value) {
                    return Some(reason);
                }
            }
            if exact && let Some(key) = actual.keys().find(|key| !expected.contains_key(*key)) {
                return Some(format!("多余字段 {key}"));
            }
            None
        }
        (Value::Array(actual), Value::Array(expected)) => {
            for (index, value) in expected.iter().enumerate() {
                if let Some(reason) = child(&index, actual.get(index), value) {
                    return Some(reason);
                }
            }
            (exact && actual.len() > expected.len())
                .then(|| format!("预期 {} 项，实际 {} 项", expected.len(), actual.len()))
        }
        _ if actual == expected => None,
        _ => Some(path.map_or_else(String::new, |_| format!("预期 {expected}，实际 {actual}"))),
    }
}

fn find_json_fragment(actual: &Value, expected: &Value, path: &str) -> Option<String> {
    if compare_json(actual, expected, false, None).is_none() {
        return Some(path.to_owned());
    }
    let descend = |segment: &str, value| {
        let path = if path.is_empty() {
            segment.to_owned()
        } else {
            format!("{path}.{segment}")
        };
        find_json_fragment(value, expected, &path)
    };
    match actual {
        Value::Object(fields) => fields.iter().find_map(|(key, value)| descend(key, value)),
        Value::Array(items) => items
            .iter()
            .enumerate()
            .find_map(|(index, value)| descend(&index.to_string(), value)),
        _ => None,
    }
}

fn sort_json(value: &Value) -> Value {
    match value {
        Value::Array(values) => {
            let mut normalized: Vec<_> = values.iter().map(sort_json).collect();
            normalized.sort_by_cached_key(Value::to_string);
            Value::Array(normalized)
        }
        Value::Object(fields) => {
            let mut fields: Vec<_> = fields.iter().collect();
            fields.sort_unstable_by_key(|(name, _)| *name);
            Value::Object(
                fields
                    .into_iter()
                    .map(|(name, value)| (name.clone(), sort_json(value)))
                    .collect(),
            )
        }
        _ => value.clone(),
    }
}

fn json_path_matches_prefix(segments: &[&str], key: &str) -> bool {
    let mut key_segments = key.split('.').peekable();
    segments.iter().enumerate().all(|(index, &expected)| {
        let Some(actual) = key_segments.next() else {
            return false;
        };
        if expected == "*" {
            return !actual.is_empty();
        }
        // PHP 的 PCRE 行尾锚点也匹配末尾单个换行符之前。
        actual == expected
            || (index + 1 == segments.len()
                && key_segments.peek().is_none()
                && actual.strip_suffix('\n') == Some(expected))
    })
}

pub(super) fn strict_equal(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Array(_) | Value::Object(_), Value::Array(_) | Value::Object(_)) => {
            let left = entries(left);
            let right = entries(right);
            left.len() == right.len()
                && left
                    .iter()
                    .zip(&right)
                    .all(|((lk, lv), (rk, rv))| lk == rk && strict_equal(lv, rv))
        }
        _ => left == right,
    }
}

fn entries(value: &Value) -> Vec<(String, Value)> {
    match value {
        Value::Array(values) => values
            .iter()
            .enumerate()
            .map(|(i, v)| (i.to_string(), v.clone()))
            .collect(),
        Value::Object(values) => values.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
        _ => Vec::new(),
    }
}

fn replace_recursive(actual: &Value, expected: &Value) -> Value {
    let mut result: Map<_, _> = entries(actual).into_iter().collect();
    for (key, value) in entries(expected) {
        let value = match result.get(&key) {
            Some(current)
                if (current.is_array() || current.is_object())
                    && (value.is_array() || value.is_object()) =>
            {
                replace_recursive(current, &value)
            }
            _ => value,
        };
        result.insert(key, value);
    }
    Value::Object(result)
}

fn canonical_equal(left: &Value, right: &Value) -> bool {
    if (left.is_array() || left.is_object()) && (right.is_array() || right.is_object()) {
        let left_values = match left {
            Value::Array(items) => items.iter().collect::<Vec<_>>(),
            Value::Object(items) => items.values().collect(),
            _ => unreachable!(),
        };
        let right_values = match right {
            Value::Array(items) => items.iter().collect::<Vec<_>>(),
            Value::Object(items) => items.values().collect(),
            _ => unreachable!(),
        };
        if left_values.len() != right_values.len() {
            return false;
        }
        // 固定 PHPUnit 每层都调用 PHP 默认 sort，混合类型比较可能不满足传递性。
        let compare = |left: &&Value, right: &&Value| php_regular_compare(left, right);
        php_stable_sort_by(left_values, compare)
            .into_iter()
            .zip(php_stable_sort_by(right_values, compare))
            .all(|(left, right)| canonical_equal(left, right))
    } else if left.is_array() || left.is_object() || right.is_array() || right.is_object() {
        false
    } else {
        phpunit_scalar_equal(left, right)
    }
}

fn phpunit_scalar_equal(left: &Value, right: &Value) -> bool {
    if left.is_string() && right.is_string() {
        left == right
    } else if (left.is_string() || right.is_string()) && !left.is_boolean() && !right.is_boolean() {
        php_loose_string_equal(
            &crate::support::input_scalars::string(left.clone()),
            &crate::support::input_scalars::string(right.clone()),
        )
    } else {
        php_loose_value_equal(left, right)
    }
}

fn is_php_list(value: &Value) -> bool {
    match value {
        Value::Array(_) => true,
        Value::Object(items) => items
            .keys()
            .enumerate()
            .all(|(index, key)| key == &index.to_string()),
        _ => false,
    }
}

fn sorted(value: &Value) -> Value {
    Arr::sort_recursive(value, false).expect("JSON 深度超过支持范围")
}

pub(super) fn encode(value: &Value) -> String {
    match value {
        Value::Number(number) => {
            crate::support::php_numeric_json_string(&number.to_string(), false)
                .expect("JSON 数值必须有限")
        }
        Value::Array(items) => format!(
            "[{}]",
            items.iter().map(encode).collect::<Vec<_>>().join(",")
        ),
        Value::Object(items) if is_php_list(value) => format!(
            "[{}]",
            items.values().map(encode).collect::<Vec<_>>().join(",")
        ),
        Value::Object(items) => format!(
            "{{{}}}",
            items
                .iter()
                .map(|(k, v)| format!("{}:{}", encode(&Value::String(k.clone())), encode(v)))
                .collect::<Vec<_>>()
                .join(",")
        ),
        _ => serde_json::to_string(value)
            .expect("有效 JSON")
            .replace('/', "\\/")
            .replace('\u{2028}', "\\u2028")
            .replace('\u{2029}', "\\u2029"),
    }
}

#[track_caller]
fn json_structure_difference(
    actual: &Value,
    structure: &Value,
    path: &str,
    exact: bool,
) -> Option<String> {
    let mut fields: Vec<(&str, &Value)> = Vec::new();
    match structure {
        Value::Null => return None,
        Value::Array(items) => {
            for item in items {
                match item {
                    Value::String(key) => fields.push((key, &Value::Null)),
                    Value::Object(keys) => {
                        fields.extend(keys.iter().map(|(key, nested)| (key.as_str(), nested)));
                    }
                    other => panic!("JSON 结构列表只接受字段名或嵌套对象，收到 {other}"),
                }
            }
        }
        Value::Object(keys) => {
            fields.extend(keys.iter().map(|(key, nested)| (key.as_str(), nested)));
        }
        other => panic!("JSON 结构应为 null、列表或对象，收到 {other}"),
    }

    let at = |key: &str| match (path.is_empty(), key.is_empty()) {
        (true, _) => key.to_owned(),
        (_, true) => path.to_owned(),
        _ => format!("{path}.{key}"),
    };
    let subject = if path.is_empty() { "响应根" } else { path };
    for &(key, nested) in &fields {
        let difference = if key == "*" {
            match actual {
                Value::Array(items) => items.iter().enumerate().find_map(|(index, item)| {
                    json_structure_difference(item, nested, &at(&index.to_string()), exact)
                }),
                Value::Object(items) => items.iter().find_map(|(key, item)| {
                    json_structure_difference(item, nested, &at(key), exact)
                }),
                _ => return Some(format!("JSON 路径 {subject} 要求数组或对象，收到 {actual}")),
            }
        } else {
            let Some(object) = actual.as_object() else {
                return Some(format!("JSON 路径 {} 要求对象，收到 {actual}", at(key)));
            };
            let Some(value) = object.get(key) else {
                return Some(format!("JSON 缺少字段 {}", at(key)));
            };
            json_structure_difference(value, nested, &at(key), exact)
        };
        if difference.is_some() {
            return difference;
        }
    }

    let object = actual.as_object()?;
    if !exact || fields.iter().any(|(key, _)| *key == "*") {
        return None;
    }
    let extra = object
        .keys()
        .find(|key| fields.iter().all(|(field, _)| field != key))?;
    Some(format!("JSON 包含额外字段 {}", at(extra)))
}

#[track_caller]
fn check_structure(response: &TestResponse, data: &Value, shape: &Value, exact: bool) {
    let fields = entries(shape);
    assert!(
        shape.is_array() || shape.is_object(),
        "JSON 结构必须为字段列表或嵌套对象{}",
        response.response_diagnostic()
    );
    if exact {
        assert!(
            data.is_array() || data.is_object(),
            "严格 JSON 结构要求数组或对象{}",
            response.response_diagnostic()
        );
        let keys: Vec<_> = fields
            .iter()
            .map(|(key, value)| {
                if value.is_array() || value.is_object() {
                    php_array_key(key)
                } else {
                    value.clone()
                }
            })
            .collect();
        if keys != [Value::from("*")] {
            let actual = entries(data)
                .into_iter()
                .map(|(key, _)| php_array_key(&key))
                .collect();
            let actual = php_stable_sort_by(actual, php_regular_compare);
            let expected = php_stable_sort_by(keys, php_regular_compare);
            assert!(
                actual.len() == expected.len()
                    && actual
                        .iter()
                        .zip(&expected)
                        .all(|(a, b)| phpunit_scalar_equal(a, b)),
                "JSON 结构字段不匹配，实际 {actual:?}，预期 {expected:?}{}",
                response.response_diagnostic()
            );
        }
    }
    for (key, value) in fields {
        if value.is_array() || value.is_object() {
            if key == "*" {
                assert!(
                    data.is_array() || data.is_object(),
                    "JSON 通配结构要求数组或对象{}",
                    response.response_diagnostic()
                );
                for (_, item) in entries(data) {
                    check_structure_child(response, data, &item, &value, exact);
                }
            } else {
                let child = direct(data, &key).unwrap_or_else(|| {
                    panic!("JSON 缺少字段 {key}{}", response.response_diagnostic())
                });
                check_structure_child(response, data, child, &value, exact);
            }
        } else {
            let key = match &value {
                Value::String(key) => Cow::Borrowed(key.as_str()),
                Value::Null => Cow::Borrowed(""),
                _ => Cow::Owned(crate::support::input_scalars::integer(&value).to_string()),
            };
            assert!(
                direct(data, &key).is_some(),
                "JSON 缺少字段 {key}{}",
                response.response_diagnostic()
            );
        }
    }
}

#[track_caller]
fn check_structure_child(
    response: &TestResponse,
    parent: &Value,
    child: &Value,
    shape: &Value,
    exact: bool,
) {
    match child {
        // 递归传入的字符串会作为新的 JSON 输入解码。
        Value::String(json) => {
            let decoded = serde_json::from_str(json).unwrap_or(Value::Null);
            check_structure(response, &decoded, shape, exact);
        }
        Value::Null => check_structure(response, parent, shape, exact),
        _ => check_structure(response, child, shape, exact),
    }
}

fn direct<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value {
        Value::Object(items) => items.get(key),
        Value::Array(items) => key
            .parse::<usize>()
            .ok()
            .filter(|i| i.to_string() == key)
            .and_then(|i| items.get(i)),
        _ => None,
    }
}

fn json_root_array(value: &Value) -> Cow<'_, Value> {
    if value.is_array() || value.is_object() || value.is_null() {
        Cow::Borrowed(value)
    } else {
        Cow::Owned(Value::Array(vec![value.clone()]))
    }
}

pub(super) fn exact_json(actual: &Value, expected: &Value) -> bool {
    fn reorder(value: &Value) -> Value {
        let fields = Arr::dot(&json_root_array(value)).expect("JSON 深度超过支持范围");
        let fields = fields
            .into_iter()
            .map(|(key, value)| (php_array_key(&key), key, value))
            .collect();
        let fields = php_stable_sort_by(fields, |(left, _, _), (right, _, _)| {
            php_regular_compare(left, right)
        });
        let mut result = Value::Array(Vec::new());
        for (_, key, value) in fields {
            Arr::set(&mut result, &key, value).expect("JSON 路径超过支持范围");
        }
        result
    }
    encode(&reorder(actual)) == encode(&reorder(expected))
}

pub(super) fn phpunit_equal(left: &Value, right: &Value) -> bool {
    if (left.is_array() || left.is_object()) && (right.is_array() || right.is_object()) {
        let left = entries(left);
        let right = entries(right);
        left.len() == right.len()
            && left.iter().all(|(key, value)| {
                right
                    .iter()
                    .any(|(other, item)| key == other && phpunit_equal(value, item))
            })
    } else if left.is_array() || left.is_object() || right.is_array() || right.is_object() {
        false
    } else {
        phpunit_scalar_equal(left, right)
    }
}
