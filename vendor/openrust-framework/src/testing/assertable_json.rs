use std::{
    collections::HashSet,
    convert::Infallible,
    io::{self, Write},
};

use serde_json::Value;

use super::{TestResponse, json_assertions::strict_equal, response::diagnostic_error};
use crate::http::HttpError;
use crate::support::{Arr, data_get, php_array_key, php_regular_compare, php_stable_sort_by};

/// 在当前 JSON 层核对字段，并记录已检查的直接属性。
pub struct PhpAssertableJson<'a> {
    value: &'a Value,
    path: String,
    checked: HashSet<String>,
    response: Option<&'a TestResponse>,
}

impl TestResponse {
    /// 在闭包内链式核对响应 JSON。根对象的额外字段需要显式检查或调用 `etc`。
    #[track_caller]
    pub fn assert_json_with(&self, assert: impl FnOnce(&mut PhpAssertableJson<'_>)) -> &Self {
        let mut scope = PhpAssertableJson::from_response(self);
        assert(&mut scope);
        if !Arr::is_list(scope.value()) {
            scope.interacted();
        }
        self
    }
}

impl<'a> PhpAssertableJson<'a> {
    /// 从独立 JSON 数组或对象创建断言层。
    #[track_caller]
    pub fn from_value(value: &'a Value) -> Self {
        Self::new(value, String::new(), None)
    }

    /// 从响应的已解码 JSON 创建断言层。
    #[track_caller]
    pub fn from_response(response: &'a TestResponse) -> Self {
        Self::new(response.json_value(), String::new(), Some(response))
    }

    #[track_caller]
    fn new(value: &'a Value, path: String, response: Option<&'a TestResponse>) -> Self {
        assert!(
            Arr::accessible(value),
            "JSON 层 {path:?} 必须为数组或对象{}",
            response.map_or_else(String::new, TestResponse::response_diagnostic)
        );
        Self {
            value,
            path,
            checked: HashSet::new(),
            response,
        }
    }

    fn path_to(&self, key: &str) -> String {
        if self.path.is_empty() {
            key.to_owned()
        } else {
            format!("{}.{key}", self.path)
        }
    }

    fn diagnostic(&self) -> String {
        self.response
            .map_or_else(String::new, TestResponse::response_diagnostic)
    }

    fn keys(&self) -> Vec<String> {
        match self.value {
            Value::Array(items) => (0..items.len()).map(|index| index.to_string()).collect(),
            Value::Object(items) => items.keys().cloned().collect(),
            _ => unreachable!(),
        }
    }

    /// 返回当前层的原始 JSON。
    pub fn value(&self) -> &Value {
        self.value
    }

    /// 输出当前层或指定字段。
    pub fn dump(&mut self, key: Option<&str>) -> io::Result<&mut Self> {
        self.dump_to(io::stdout().lock(), key)
    }

    pub fn dump_to(&mut self, mut output: impl Write, key: Option<&str>) -> io::Result<&mut Self> {
        let value = match key {
            Some(key) => Arr::get(self.value, key).unwrap_or(&Value::Null),
            None => self.value,
        };
        serde_json::to_writer_pretty(&mut output, value)?;
        output.write_all(b"\n")?;
        Ok(self)
    }

    /// 以包含当前层 JSON 的诊断错误结束调用。
    pub fn dd(&self) -> Result<Infallible, HttpError> {
        diagnostic_error(|output| {
            serde_json::to_writer_pretty(output, self.value)?;
            Ok(())
        })
    }

    /// 在当前层调用闭包，随后继续链式断言。
    pub fn tap(&mut self, callback: impl FnOnce(&mut Self)) -> &mut Self {
        callback(self);
        self
    }

    /// 条件为真时在当前层执行断言。
    pub fn when(&mut self, condition: bool, callback: impl FnOnce(&mut Self)) -> &mut Self {
        if condition {
            callback(self);
        }
        self
    }

    /// 在当前层执行与条件对应的一组断言。
    pub fn when_else(
        &mut self,
        condition: bool,
        callback: impl FnOnce(&mut Self),
        otherwise: impl FnOnce(&mut Self),
    ) -> &mut Self {
        if condition {
            callback(self);
        } else {
            otherwise(self);
        }
        self
    }

    /// 条件为假时在当前层执行断言。
    pub fn unless(&mut self, condition: bool, callback: impl FnOnce(&mut Self)) -> &mut Self {
        self.when(!condition, callback)
    }

    /// 条件为假时执行第一组断言，否则执行第二组。
    pub fn unless_else(
        &mut self,
        condition: bool,
        callback: impl FnOnce(&mut Self),
        otherwise: impl FnOnce(&mut Self),
    ) -> &mut Self {
        self.when_else(!condition, callback, otherwise)
    }

    /// 允许当前层包含其他属性。
    pub fn etc(&mut self) -> &mut Self {
        self.checked.extend(self.keys());
        self
    }

    #[track_caller]
    pub fn interacted(&self) {
        let unexpected: Vec<_> = self
            .keys()
            .into_iter()
            .filter(|key| !self.checked.contains(key))
            .collect();
        assert!(
            unexpected.is_empty(),
            "JSON 层 {:?} 包含未经检查的属性 {unexpected:?}{}",
            self.path,
            self.diagnostic()
        );
    }

    #[track_caller]
    pub fn has(&mut self, key: &str) -> &mut Self {
        assert!(
            Arr::has(self.value, key),
            "JSON 缺少属性 {:?}{}",
            self.path_to(key),
            self.diagnostic()
        );
        self.checked
            .insert(key.split('.').next().unwrap_or(key).to_owned());
        self
    }

    #[track_caller]
    pub fn missing(&mut self, key: &str) -> &mut Self {
        assert!(
            !Arr::has(self.value, key),
            "JSON 包含不应出现的属性 {:?}{}",
            self.path_to(key),
            self.diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn count(&mut self, length: usize) -> &mut Self {
        self.count_between(length, length)
    }

    #[track_caller]
    pub fn count_between(&mut self, minimum: usize, maximum: usize) -> &mut Self {
        let count = item_count(self.value).expect("当前 JSON 层可计数");
        assert!(
            (minimum..=maximum).contains(&count),
            "JSON 层 {:?} 的属性数量为 {count}，预期 {minimum} 到 {maximum}{}",
            self.path,
            self.diagnostic()
        );
        self
    }

    /// 核对指定属性的项目数量。
    #[track_caller]
    pub fn count_at(&mut self, key: &str, length: usize) -> &mut Self {
        let count = Arr::get(self.value, key).and_then(item_count);
        assert_eq!(
            count,
            Some(length),
            "JSON 属性 {:?} 的项目数量不符{}",
            self.path_to(key),
            self.diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn has_count(&mut self, key: &str, length: usize) -> &mut Self {
        self.has(key).count_at(key, length)
    }

    #[track_caller]
    pub fn has_all(&mut self, keys: &[&str]) -> &mut Self {
        for key in keys {
            self.has(key);
        }
        self
    }

    #[track_caller]
    pub fn has_all_counts(&mut self, bindings: &[(&str, usize)]) -> &mut Self {
        for (key, length) in bindings {
            self.has_count(key, *length);
        }
        self
    }

    #[track_caller]
    pub fn has_any(&mut self, keys: &[&str]) -> &mut Self {
        assert!(
            keys.iter().any(|key| Arr::has(self.value, key)),
            "JSON 层 {:?} 缺少全部候选属性 {keys:?}{}",
            self.path,
            self.diagnostic()
        );
        self.checked.extend(
            keys.iter()
                .map(|key| key.split('.').next().unwrap_or(key).to_owned()),
        );
        self
    }

    #[track_caller]
    pub fn missing_all(&mut self, keys: &[&str]) -> &mut Self {
        for key in keys {
            self.missing(key);
        }
        self
    }

    #[track_caller]
    pub fn r#where(&mut self, key: &str, expected: &Value) -> &mut Self {
        self.where_matches(key, |actual| {
            strict_equal(&sort_keys(actual), &sort_keys(expected))
        })
    }

    #[track_caller]
    pub fn where_not(&mut self, key: &str, expected: &Value) -> &mut Self {
        self.where_matches(key, |actual| {
            !strict_equal(&sort_keys(actual), &sort_keys(expected))
        })
    }

    #[track_caller]
    pub fn where_not_matches(
        &mut self,
        key: &str,
        predicate: impl FnOnce(&Value) -> bool,
    ) -> &mut Self {
        self.where_matches(key, |actual| !predicate(actual))
    }

    #[track_caller]
    pub fn where_null(&mut self, key: &str) -> &mut Self {
        self.where_matches(key, Value::is_null)
    }

    #[track_caller]
    pub fn where_not_null(&mut self, key: &str) -> &mut Self {
        self.where_not_matches(key, Value::is_null)
    }

    #[track_caller]
    pub fn where_all(&mut self, bindings: &serde_json::Map<String, Value>) -> &mut Self {
        for (key, value) in bindings {
            self.r#where(key, value);
        }
        self
    }

    /// 可用竖线分隔多个 PHP 类型名。
    #[track_caller]
    pub fn where_type(&mut self, key: &str, expected: &str) -> &mut Self {
        self.where_matches(key, |actual| {
            expected.split('|').any(|kind| kind == php_type(actual))
        })
    }

    #[track_caller]
    pub fn where_type_any(&mut self, key: &str, expected: &[&str]) -> &mut Self {
        self.where_matches(key, |actual| expected.contains(&php_type(actual)))
    }

    #[track_caller]
    pub fn where_all_type(&mut self, bindings: &[(&str, &str)]) -> &mut Self {
        for (key, expected) in bindings {
            self.where_type(key, expected);
        }
        self
    }

    /// 批量检查字段类型，每个字段可接受一个或多个类型名。
    #[track_caller]
    pub fn where_all_type_any(&mut self, bindings: &[(&str, &[&str])]) -> &mut Self {
        for (key, expected) in bindings {
            self.where_type_any(key, expected);
        }
        self
    }

    /// 检查属性集合中的值。属性为 null 或缺失时使用当前层。
    #[track_caller]
    pub fn where_contains(&mut self, key: &str, expected: &Value) -> &mut Self {
        let items = self.containing_values(key);
        for expected in collection_values(expected) {
            assert!(
                items.iter().any(|item| {
                    strict_equal(item, expected)
                        || strict_equal(&data_get(item, Some(key)).unwrap_or(Value::Null), expected)
                }),
                "JSON 属性 {:?} 不包含预期值 {expected}{}",
                self.path_to(key),
                self.diagnostic()
            );
        }
        self
    }

    #[track_caller]
    pub fn where_contains_matching(
        &mut self,
        key: &str,
        predicate: impl FnMut(&Value) -> bool,
    ) -> &mut Self {
        assert!(
            self.containing_values(key).into_iter().any(predicate),
            "JSON 属性 {:?} 不包含满足条件的值{}",
            self.path_to(key),
            self.diagnostic()
        );
        self
    }

    /// 检查集合是否包含同时满足值和键条件的元素。数组索引以十进制字符串传入。
    #[track_caller]
    pub fn where_contains_entry_matching(
        &mut self,
        key: &str,
        mut predicate: impl FnMut(&Value, &str) -> bool,
    ) -> &mut Self {
        let matched = match self.containing_value(key) {
            Value::Array(items) => items
                .iter()
                .enumerate()
                .any(|(index, value)| predicate(value, &index.to_string())),
            Value::Object(items) => items.iter().any(|(key, value)| predicate(value, key)),
            value => predicate(value, "0"),
        };
        assert!(
            matched,
            "JSON 属性 {:?} 不包含满足键和值条件的元素{}",
            self.path_to(key),
            self.diagnostic()
        );
        self
    }

    fn containing_values(&self, key: &str) -> Vec<&Value> {
        collection_values(self.containing_value(key))
    }

    fn containing_value(&self, key: &str) -> &Value {
        Arr::get(self.value, key)
            .filter(|value| !value.is_null())
            .unwrap_or(self.value)
    }

    /// 用闭包核对字段值。数组和对象以原始 JSON 值传入。
    #[track_caller]
    pub fn where_matches(
        &mut self,
        key: &str,
        predicate: impl FnOnce(&Value) -> bool,
    ) -> &mut Self {
        self.has(key);
        let actual = Arr::get(self.value, key).expect("JSON 属性已检查");
        assert!(
            predicate(actual),
            "JSON 属性 {:?} 未满足断言条件，实际值 {actual}{}",
            self.path_to(key),
            self.diagnostic()
        );
        self
    }

    /// 检查子层。闭包返回后会检查该子层的所有直接属性。
    #[track_caller]
    pub fn has_scope(
        &mut self,
        key: &str,
        assert: impl FnOnce(&mut PhpAssertableJson<'_>),
    ) -> &mut Self {
        self.has(key);
        let value = Arr::get(self.value, key).expect("JSON 属性已检查");
        let mut child = Self::new(value, self.path_to(key), self.response);
        assert(&mut child);
        child.interacted();
        self
    }

    #[track_caller]
    pub fn first(&mut self, assert: impl FnOnce(&mut PhpAssertableJson<'_>)) -> &mut Self {
        let keys = self.keys();
        let key = keys.first().unwrap_or_else(|| {
            panic!(
                "JSON 层 {:?} 为空，无法检查首项{}",
                self.path,
                self.diagnostic()
            )
        });
        self.has_scope(key, assert)
    }

    /// 检查属性的首项。传入数量时同时核对属性的项目总数。
    #[track_caller]
    pub fn has_first(
        &mut self,
        key: &str,
        length: Option<usize>,
        assert: impl FnOnce(&mut PhpAssertableJson<'_>),
    ) -> &mut Self {
        self.has_scope(key, |scope| {
            if let Some(length) = length {
                scope.count(length);
            }
            scope.first(assert).etc();
        })
    }

    #[track_caller]
    pub fn each(&mut self, mut assert: impl FnMut(&mut PhpAssertableJson<'_>)) -> &mut Self {
        let keys = self.keys();
        assert!(
            !keys.is_empty(),
            "JSON 层 {:?} 为空，无法逐项检查{}",
            self.path,
            self.diagnostic()
        );
        for key in keys {
            self.has_scope(&key, &mut assert);
        }
        self
    }
}

fn item_count(value: &Value) -> Option<usize> {
    match value {
        Value::Array(items) => Some(items.len()),
        Value::Object(items) => Some(items.len()),
        _ => None,
    }
}

fn php_type(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(number) if number.is_i64() => "integer",
        Value::Number(_) => "double",
        Value::String(_) => "string",
        Value::Array(_) | Value::Object(_) => "array",
    }
}

fn collection_values(value: &Value) -> Vec<&Value> {
    match value {
        Value::Array(items) => items.iter().collect(),
        Value::Object(items) => items.values().collect(),
        Value::Null => Vec::new(),
        value => vec![value],
    }
}

fn sort_keys(value: &Value) -> Value {
    match value {
        Value::Array(items) => Value::Array(items.iter().map(sort_keys).collect()),
        Value::Object(items) => {
            let keyed = items
                .iter()
                .map(|(key, item)| (php_array_key(key), key, item))
                .collect();
            Value::Object(
                php_stable_sort_by(keyed, |(left, _, _), (right, _, _)| {
                    php_regular_compare(left, right)
                })
                .into_iter()
                .map(|(_, key, item)| (key.clone(), sort_keys(item)))
                .collect(),
            )
        }
        _ => value.clone(),
    }
}
