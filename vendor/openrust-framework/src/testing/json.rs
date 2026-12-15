//! 使用点路径和类型谓词对 HTTP 响应的 JSON 逐层断言。

use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    fmt,
    ops::RangeBounds,
    rc::Rc,
    sync::Arc,
};

use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

use super::{
    TestResponse,
    json_assertions::{json_path_child, value_at_path},
};
use crate::http::StatusCode;

/// 响应 JSON 的一个断言范围。每个范围都要检查直属项目，或调用 `etc()`。
pub struct AssertableJson {
    document: Arc<Value>,
    diagnostic: Rc<str>,
    status: StatusCode,
    segments: Vec<String>,
    checked: RefCell<BTreeSet<String>>,
    allow_extra: Cell<bool>,
}

impl TestResponse {
    /// 按 JSON 结构逐层断言。数组与对象都会检查未覆盖的直属项目。
    #[track_caller]
    pub fn assert_json_matches(
        &self,
        assertions: impl for<'a> FnOnce(&'a AssertableJson) -> &'a AssertableJson,
    ) -> &Self {
        let root = AssertableJson {
            document: Arc::clone(self.assertion_json_shared()),
            diagnostic: self.response_diagnostic().into(),
            status: self.status(),
            segments: Vec::new(),
            checked: RefCell::default(),
            allow_extra: Cell::new(false),
        };
        assertions(&root);
        root.assert_interacted();
        self
    }
}

impl AssertableJson {
    /// 按点路径读取，显式 null 仍是存在的值。读取计入本层检查。
    pub fn prop(&self, path: &str) -> Option<&Value> {
        if let Some(key) = path.split('.').next().filter(|key| !key.is_empty()) {
            self.checked.borrow_mut().insert(key.to_owned());
        }
        value_at_path(self.value(), path)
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
        self.collection(path);
        self.assert_scoped(self.nested_segments(path), assertions);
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
        let Some(key) = keys(collection).next() else {
            self.fail(path, format_args!("集合没有项目"));
        };
        let mut segments = self.nested_segments(path);
        segments.push(key);
        self.assert_scoped(segments, assertions);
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
        let mut keys = keys(collection).peekable();
        if keys.peek().is_none() {
            self.fail(path, format_args!("集合没有项目"));
        }
        let segments = self.nested_segments(path);
        for key in keys {
            let mut item = segments.clone();
            item.push(key);
            self.assert_scoped(item, &mut assertions);
        }
        self
    }

    /// 允许当前层有额外项目，子层仍分别执行检查。
    pub fn etc(&self) -> &Self {
        self.allow_extra.set(true);
        self
    }

    #[track_caller]
    fn expect_prop(&self, path: &str) -> &Value {
        self.prop(path)
            .unwrap_or_else(|| self.fail(path, format_args!("缺少路径")))
    }

    #[track_caller]
    fn collection(&self, path: &str) -> &Value {
        let value = self.expect_prop(path);
        if !(value.is_array() || value.is_object()) {
            self.fail(path, format_args!("预期数组或对象，实际为 {value}"));
        }
        value
    }

    #[track_caller]
    fn assert_scoped(
        &self,
        segments: Vec<String>,
        assertions: impl for<'a> FnOnce(&'a Self) -> &'a Self,
    ) {
        // 空路径上的 first / each 直接进入当前集合的子项，父层也要记录访问。
        if let Some(key) = segments.get(self.segments.len()) {
            self.checked.borrow_mut().insert(key.clone());
        }
        let scoped = Self {
            document: Arc::clone(&self.document),
            diagnostic: Rc::clone(&self.diagnostic),
            status: self.status,
            segments,
            checked: RefCell::default(),
            allow_extra: Cell::new(false),
        };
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
        let unexpected: Vec<_> = keys(self.value())
            .filter(|key| !checked.contains(key))
            .map(|key| self.full_path(&key))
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

    fn value(&self) -> &Value {
        self.segments
            .iter()
            .try_fold(self.document.as_ref(), |value, segment| {
                json_path_child(value, segment)
            })
            .expect("JSON 断言范围来自已验证的路径")
    }

    fn nested_segments(&self, path: &str) -> Vec<String> {
        let mut segments = self.segments.clone();
        if !path.is_empty() {
            segments.extend(path.split('.').map(str::to_owned));
        }
        segments
    }

    fn full_path(&self, path: &str) -> String {
        self.nested_segments(path).join(".")
    }

    #[track_caller]
    fn fail(&self, path: &str, message: fmt::Arguments<'_>) -> ! {
        panic!(
            "JSON 路径 {:?} {message}\nHTTP {}\n{}{}",
            self.full_path(path),
            self.status,
            self.document,
            self.diagnostic,
        );
    }
}

impl fmt::Debug for AssertableJson {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AssertableJson")
            .field("path", &self.full_path(""))
            .field("json", self.value())
            .finish()
    }
}

fn keys(value: &Value) -> impl Iterator<Item = String> {
    value
        .as_object()
        .into_iter()
        .flat_map(|items| items.keys().cloned())
        .chain(
            value
                .as_array()
                .into_iter()
                .flat_map(|items| (0..items.len()).map(|index| index.to_string())),
        )
}
