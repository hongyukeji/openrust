//! 使用点路径和类型谓词对 HTTP 响应的 JSON 逐层断言。

use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    fmt,
    ops::RangeBounds,
};

use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

use super::{TestResponse, json_assertions::value_at_path};

/// 响应 JSON 的一个断言范围。每个范围都要检查直属项目，或调用 `etc()`。
pub struct AssertableJson<'a> {
    response: &'a TestResponse,
    value: &'a Value,
    path: String,
    checked: RefCell<BTreeSet<String>>,
    allow_extra: Cell<bool>,
}

impl TestResponse {
    /// 按 JSON 结构逐层断言。数组与对象都会检查未覆盖的直属项目。
    #[track_caller]
    pub fn assert_json_matches<'json>(
        &'json self,
        assertions: impl for<'a> FnOnce(&'a AssertableJson<'json>) -> &'a AssertableJson<'json>,
    ) -> &'json Self {
        let value = self.decoded_json_value().unwrap_or_else(|error| {
            panic!(
                "响应不是有效 JSON\nHTTP {}\n{error}{}",
                self.status(),
                self.response_diagnostic()
            )
        });
        let root = AssertableJson::new(self, value, String::new());
        assertions(&root);
        root.assert_interacted();
        self
    }
}

impl<'json> AssertableJson<'json> {
    fn new(response: &'json TestResponse, value: &'json Value, path: String) -> Self {
        Self {
            response,
            value,
            path,
            checked: RefCell::default(),
            allow_extra: Cell::new(false),
        }
    }

    /// 按点路径读取，显式 null 仍是存在的值。读取计入本层检查。
    pub fn prop(&self, path: &str) -> Option<&'json Value> {
        if let Some(key) = path.split('.').next().filter(|key| !key.is_empty()) {
            self.checked.borrow_mut().insert(key.to_owned());
        }
        value_at_path(self.value, path)
    }

    /// 确认指定路径存在。
    #[track_caller]
    pub fn has(&self, path: &str) -> &Self {
        self.expect_prop(path);
        self
    }

    /// 确认任一路径存在，并检查全部候选。
    #[track_caller]
    pub fn has_any(&self, paths: &[&str]) -> &Self {
        let mut found = false;
        for path in paths {
            found |= self.prop(path).is_some();
        }
        if !found {
            self.fail("", format_args!("缺少任一候选路径 {paths:?}"));
        }
        self
    }

    /// 确认指定路径缺失。
    #[track_caller]
    pub fn missing(&self, path: &str) -> &Self {
        if let Some(value) = self.prop(path) {
            self.fail(path, format_args!("预期缺失，实际为 {value}"));
        }
        self
    }

    /// 比较精确 JSON 值。
    #[track_caller]
    pub fn equals(&self, path: &str, expected: impl Serialize) -> &Self {
        let expected = self.serialize(path, expected);
        let actual = self.expect_prop(path);
        if actual != &expected {
            self.fail(path, format_args!("预期 {expected}，实际为 {actual}"));
        }
        self
    }

    /// 将指定值反序列化为闭包要求的类型并执行检查。
    #[track_caller]
    pub fn satisfies<T: DeserializeOwned>(
        &self,
        path: &str,
        check: impl FnOnce(T) -> bool,
    ) -> &Self {
        let actual = self.expect_prop(path);
        let value = T::deserialize(actual)
            .unwrap_or_else(|error| self.fail(path, format_args!("值无法反序列化，{error}")));
        if !check(value) {
            self.fail(path, format_args!("值 {actual} 未满足断言条件"));
        }
        self
    }

    /// 确认数组或对象含有指定值。
    #[track_caller]
    pub fn contains(&self, path: &str, item: impl Serialize) -> &Self {
        let item = self.serialize(path, item);
        let value = self.collection(path);
        let found = match value {
            Value::Array(items) => items.contains(&item),
            Value::Object(items) => items.values().any(|value| value == &item),
            _ => unreachable!(),
        };
        if !found {
            self.fail(path, format_args!("缺少项目 {item}"));
        }
        self
    }

    /// 确认数组或对象包含指定数量的项目。
    #[track_caller]
    pub fn has_count(&self, path: &str, count: usize) -> &Self {
        self.has_count_in(path, count..=count)
    }

    /// 确认数组或对象的项目数量在给定范围内。
    #[track_caller]
    pub fn has_count_in(&self, path: &str, counts: impl RangeBounds<usize> + fmt::Debug) -> &Self {
        let count = match self.collection(path) {
            Value::Array(items) => items.len(),
            Value::Object(items) => items.len(),
            _ => unreachable!(),
        };
        if !counts.contains(&count) {
            self.fail(
                path,
                format_args!("预期项目数量在 {counts:?}，实际为 {count}"),
            );
        }
        self
    }

    /// 在指定对象或数组中执行断言，使用相对于该层的路径。
    #[track_caller]
    pub fn scope(
        &self,
        path: &str,
        assertions: impl for<'a> FnOnce(&'a Self) -> &'a Self,
    ) -> &Self {
        let value = self.collection(path);
        self.assert_scoped(value, self.full_path(path), assertions);
        self
    }

    /// 检查集合中的第一个项目。
    #[track_caller]
    pub fn first(
        &self,
        path: &str,
        assertions: impl for<'a> FnOnce(&'a Self) -> &'a Self,
    ) -> &Self {
        let collection = self.collection(path);
        let mut entries = entries(collection);
        let Some((key, value)) = entries.next() else {
            self.fail(path, format_args!("集合没有项目"));
        };
        self.assert_scoped(value, join(&self.full_path(path), &key), assertions);
        self
    }

    /// 对非空集合中的每一个项目执行断言。
    #[track_caller]
    pub fn each(
        &self,
        path: &str,
        mut assertions: impl for<'a> FnMut(&'a Self) -> &'a Self,
    ) -> &Self {
        let collection = self.collection(path);
        let mut entries = entries(collection).peekable();
        if entries.peek().is_none() {
            self.fail(path, format_args!("集合没有项目"));
        }
        let full_path = self.full_path(path);
        for (key, value) in entries {
            self.assert_scoped(value, join(&full_path, &key), &mut assertions);
        }
        self
    }

    /// 允许当前层有额外项目，子层仍分别执行检查。
    pub fn etc(&self) -> &Self {
        self.allow_extra.set(true);
        self
    }

    #[track_caller]
    fn expect_prop(&self, path: &str) -> &'json Value {
        self.prop(path)
            .unwrap_or_else(|| self.fail(path, format_args!("缺少路径")))
    }

    #[track_caller]
    fn collection(&self, path: &str) -> &'json Value {
        let value = self.expect_prop(path);
        if !(value.is_array() || value.is_object()) {
            self.fail(path, format_args!("预期数组或对象，实际为 {value}"));
        }
        value
    }

    #[track_caller]
    fn assert_scoped(
        &self,
        value: &'json Value,
        path: String,
        assertions: impl for<'a> FnOnce(&'a Self) -> &'a Self,
    ) {
        let scoped = Self::new(self.response, value, path);
        scoped.collection("");
        assertions(&scoped);
        scoped.assert_interacted();
    }

    #[track_caller]
    fn assert_interacted(&self) {
        if self.allow_extra.get() {
            return;
        }
        let checked = self.checked.borrow();
        let unexpected: Vec<_> = entries(self.value)
            .map(|(key, _)| key)
            .filter(|key| !checked.contains(key))
            .collect();
        if !unexpected.is_empty() {
            self.fail(
                "",
                format_args!("未经检查的项目 {unexpected:?}，可用 etc() 允许额外项目"),
            );
        }
    }

    #[track_caller]
    fn serialize(&self, path: &str, value: impl Serialize) -> Value {
        serde_json::to_value(value)
            .unwrap_or_else(|error| self.fail(path, format_args!("预期值无法序列化，{error}")))
    }

    fn full_path(&self, path: &str) -> String {
        join(&self.path, path)
    }

    #[track_caller]
    fn fail(&self, path: &str, message: fmt::Arguments<'_>) -> ! {
        panic!(
            "JSON 路径 {:?} {message}\nHTTP {}\n{}{}",
            self.full_path(path),
            self.response.status(),
            self.response
                .decoded_json_value()
                .expect("已经解码响应 JSON"),
            self.response.response_diagnostic()
        );
    }
}

impl fmt::Debug for AssertableJson<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AssertableJson")
            .field("path", &self.path)
            .field("json", &self.value)
            .finish()
    }
}

fn join(parent: &str, child: &str) -> String {
    match (parent.is_empty(), child.is_empty()) {
        (_, true) => parent.to_owned(),
        (true, false) => child.to_owned(),
        (false, false) => format!("{parent}.{child}"),
    }
}

fn entries(value: &Value) -> impl Iterator<Item = (String, &Value)> {
    value
        .as_object()
        .into_iter()
        .flat_map(|items| items.iter().map(|(key, value)| (key.clone(), value)))
        .chain(value.as_array().into_iter().flat_map(|items| {
            items
                .iter()
                .enumerate()
                .map(|(index, value)| (index.to_string(), value))
        }))
}
