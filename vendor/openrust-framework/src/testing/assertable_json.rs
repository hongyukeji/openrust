use std::collections::HashSet;

use serde_json::Value;

use super::{TestResponse, json_assertions::strict_equal};
use crate::support::{Arr, php_array_key, php_regular_compare, php_stable_sort_by};

/// 在当前 JSON 层核对字段，并记录已检查的直接属性。
pub struct AssertableJson<'a> {
    value: &'a Value,
    path: String,
    checked: HashSet<String>,
    response: &'a TestResponse,
}

impl TestResponse {
    /// 在闭包内链式核对响应 JSON。根对象的额外字段需要显式检查或调用 `etc`。
    #[track_caller]
    pub fn assert_json_with(&self, assert: impl FnOnce(&mut AssertableJson<'_>)) -> &Self {
        let value = self.json_value();
        let mut scope = AssertableJson::new(value, String::new(), self);
        assert(&mut scope);
        if !Arr::is_list(value) {
            scope.interacted();
        }
        self
    }
}

impl<'a> AssertableJson<'a> {
    #[track_caller]
    fn new(value: &'a Value, path: String, response: &'a TestResponse) -> Self {
        assert!(
            Arr::accessible(value),
            "JSON 层 {path:?} 必须为数组或对象{}",
            response.response_diagnostic()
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
            self.response.response_diagnostic()
        );
    }

    #[track_caller]
    pub fn has(&mut self, key: &str) -> &mut Self {
        assert!(
            Arr::has(self.value, key),
            "JSON 缺少属性 {:?}{}",
            self.path_to(key),
            self.response.response_diagnostic()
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
            self.response.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn count(&mut self, length: usize) -> &mut Self {
        let count = match self.value {
            Value::Array(items) => items.len(),
            Value::Object(items) => items.len(),
            _ => unreachable!(),
        };
        assert_eq!(
            count,
            length,
            "JSON 层 {:?} 的属性数量不符{}",
            self.path,
            self.response.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn r#where(&mut self, key: &str, expected: &Value) -> &mut Self {
        self.where_matches(key, |actual| {
            strict_equal(&sort_keys(actual), &sort_keys(expected))
        })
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
            self.response.response_diagnostic()
        );
        self
    }

    /// 检查子层。闭包返回后会检查该子层的所有直接属性。
    #[track_caller]
    pub fn has_scope(
        &mut self,
        key: &str,
        assert: impl FnOnce(&mut AssertableJson<'_>),
    ) -> &mut Self {
        self.has(key);
        let value = Arr::get(self.value, key).expect("JSON 属性已检查");
        let mut child = Self::new(value, self.path_to(key), self.response);
        assert(&mut child);
        child.interacted();
        self
    }

    #[track_caller]
    pub fn first(&mut self, assert: impl FnOnce(&mut AssertableJson<'_>)) -> &mut Self {
        let keys = self.keys();
        let key = keys.first().unwrap_or_else(|| {
            panic!(
                "JSON 层 {:?} 为空，无法检查首项{}",
                self.path,
                self.response.response_diagnostic()
            )
        });
        self.has_scope(key, assert)
    }

    #[track_caller]
    pub fn each(&mut self, mut assert: impl FnMut(&mut AssertableJson<'_>)) -> &mut Self {
        let keys = self.keys();
        assert!(
            !keys.is_empty(),
            "JSON 层 {:?} 为空，无法逐项检查{}",
            self.path,
            self.response.response_diagnostic()
        );
        for key in keys {
            self.has_scope(&key, &mut assert);
        }
        self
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
