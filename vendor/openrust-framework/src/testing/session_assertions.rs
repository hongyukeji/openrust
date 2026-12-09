use std::{borrow::Cow, collections::BTreeSet};

use super::TestResponse;
use crate::support::{Arr, MessageLookup, ViewErrorBag};
use serde::Serialize;
use serde_json::Value;

/// 批量会话或闪存输入断言中的字段预期。
pub enum SessionExpectation<'a> {
    /// 字段存在且值非空。
    Present(&'a str),
    /// 按 PHPUnit 的规则比较值。闪存输入以空值表示检查字段存在。
    Equals(&'a str, &'a Value),
    /// 将字段值交给谓词，缺失字段以 JSON 空值传入。
    Matches(&'a str, &'a dyn Fn(&Value) -> bool),
}

impl TestResponse {
    /// 读取这次请求结束时的会话快照，包括为下一次请求闪存的值。
    pub fn session(&self, key: &str) -> Option<&Value> {
        let (root, tail) = key.split_once('.').unwrap_or((key, ""));
        super::json_assertions::value_at_path(self.session.get(root)?, tail)
    }

    #[track_caller]
    fn expect_session(&self) {
        assert!(
            self.session.is_object(),
            "响应没有会话{}",
            self.response_diagnostic()
        );
    }

    /// 严格比较请求结束时的会话值。
    #[track_caller]
    pub fn assert_session_has(&self, key: &str, expected: impl Serialize) -> &Self {
        self.assert_saved_value("会话", key, self.session(key), expected)
    }

    #[track_caller]
    fn assert_saved_value(
        &self,
        subject: &str,
        key: &str,
        actual: Option<&Value>,
        expected: impl Serialize,
    ) -> &Self {
        self.expect_session();
        let expected = self.serialize_expectation(expected);
        assert!(
            actual == Some(&expected),
            "{subject}字段 {key} 不匹配，实际 {}，预期 {expected}{}",
            actual.map_or_else(|| "缺失".into(), ToString::to_string),
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_session_present(&self, key: &str) -> &Self {
        self.expect_session();
        assert!(
            self.session(key).is_some_and(|value| !value.is_null()),
            "Session 缺少 {key}{}",
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_session_where<T: serde::de::DeserializeOwned>(
        &self,
        key: &str,
        check: impl FnOnce(T) -> bool,
    ) -> &Self {
        self.expect_session();
        let value = self
            .session(key)
            .unwrap_or_else(|| panic!("Session 缺少 {key}{}", self.response_diagnostic()));
        let value = T::deserialize(value).unwrap_or_else(|error| {
            panic!(
                "Session 字段 {key} 无法转换，{error}{}",
                self.response_diagnostic()
            )
        });
        assert!(
            check(value),
            "Session 字段 {key} 未满足断言条件{}",
            self.response_diagnostic()
        );
        self
    }

    /// 断言命名表单至少有一项错误，并覆盖指定字段。
    #[track_caller]
    pub fn assert_invalid_in(&self, form: &str, fields: &[&str]) -> &Self {
        let bags = self.error_bags();
        let messages = bags.get_bag(form).get_messages();
        assert!(
            !messages.is_empty(),
            "表单 {form} 没有验证错误{}",
            self.response_diagnostic()
        );
        for field in fields {
            assert!(
                messages.contains_key(*field),
                "表单 {form} 缺少字段 {field} 的验证错误{}",
                self.response_diagnostic()
            );
        }
        self
    }

    /// 断言默认表单或 JSON 正文的验证文案含有指定文本。
    #[track_caller]
    pub fn assert_invalid_messages(&self, expected: &[(&str, &str)]) -> &Self {
        let json = self
            .decode_response_json()
            .ok()
            .and_then(|body| body.get("errors"));
        let bags = self.error_bags();
        let session = bags.get_bag("default").get_messages();
        for &(field, text) in expected {
            let found = match json.and_then(|errors| errors.get(field)) {
                Some(messages) => messages.as_array().is_some_and(|messages| {
                    messages
                        .iter()
                        .filter_map(Value::as_str)
                        .any(|message| message.contains(text))
                }),
                None => session
                    .get(field)
                    .is_some_and(|messages| messages.iter().any(|message| message.contains(text))),
            };
            assert!(
                found,
                "字段 {field} 缺少包含 {text:?} 的验证错误{}",
                self.response_diagnostic()
            );
        }
        self
    }

    fn error_bags(&self) -> ViewErrorBag {
        let value = Arr::get(&self.session, "errors")
            .cloned()
            .unwrap_or(Value::Null);
        if value.is_null() {
            ViewErrorBag::new()
        } else {
            serde_json::from_value(value).expect("Session errors 不是有效错误包")
        }
    }

    #[track_caller]
    pub fn assert_session_has_all(&self, bindings: &Value) -> &Self {
        for (key, value) in selection(bindings) {
            if let Some(key) = key {
                self.assert_session_value(&key, &value);
            } else {
                self.assert_session_has_php(&field_name(&value), None);
            }
        }
        self
    }

    /// 按传入顺序检查多项会话条件。
    #[track_caller]
    pub fn assert_session_has_all_where<'a>(
        &self,
        bindings: impl IntoIterator<Item = (&'a str, &'a dyn Fn(&Value) -> bool)>,
    ) -> &Self {
        self.assert_session_has_all_with(
            bindings
                .into_iter()
                .map(|(key, predicate)| SessionExpectation::Matches(key, predicate)),
        )
    }

    /// 批量检查存在、值比较和谓词条件，值比较在其余条件通过后执行。
    #[track_caller]
    pub fn assert_session_has_all_with<'a>(
        &self,
        expectations: impl IntoIterator<Item = SessionExpectation<'a>>,
    ) -> &Self {
        let mut values = Vec::new();
        for expectation in expectations {
            match expectation {
                SessionExpectation::Present(key) => {
                    self.assert_session_has_php(key, None);
                }
                SessionExpectation::Equals(key, expected) => values.push((key, expected)),
                SessionExpectation::Matches(key, predicate) => {
                    self.assert_session_has_where(key, predicate);
                }
            }
        }
        for (key, expected) in values {
            self.assert_session_value(key, expected);
        }
        self
    }

    #[track_caller]
    fn assert_session_value(&self, key: &str, expected: &Value) {
        let actual = Arr::get(&self.session, key).unwrap_or(&Value::Null);
        assert!(
            super::json_assertions::phpunit_equal(actual, expected),
            "Session 字段 {key} 不匹配，实际 {actual}，预期 {expected}{}",
            self.response_diagnostic()
        );
    }

    #[track_caller]
    pub fn assert_session_missing_php(&self, key: &str, unexpected: Option<&Value>) -> &Self {
        let actual = Arr::get(&self.session, key).unwrap_or(&Value::Null);
        if let Some(unexpected) = unexpected.filter(|value| !value.is_null()) {
            assert!(
                !super::json_assertions::phpunit_equal(actual, unexpected),
                "Session 字段 {key} 不应等于 {unexpected}{}",
                self.response_diagnostic()
            );
        } else {
            assert!(
                actual.is_null(),
                "Session 包含字段 {key}{}",
                self.response_diagnostic()
            );
        }
        self
    }

    /// 断言会话键缺失或值为 null。
    #[track_caller]
    pub fn assert_session_missing(&self, key: &str) -> &Self {
        self.expect_session();
        assert!(
            self.session(key).is_none_or(Value::is_null),
            "会话包含字段 {key}{}",
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_session_missing_keys(&self, keys: &[&str]) -> &Self {
        for key in keys {
            self.assert_session_missing_php(key, None);
        }
        self
    }

    /// 断言 Session 字段的值不满足给定条件，缺失字段以 JSON 空值传入。
    #[track_caller]
    pub fn assert_session_missing_where(
        &self,
        key: &str,
        unexpected: impl FnOnce(&Value) -> bool,
    ) -> &Self {
        let actual = Arr::get(&self.session, key).unwrap_or(&Value::Null);
        assert!(
            !unexpected(actual),
            "Session 字段 {key} 满足了不应匹配的条件{}",
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_session_has_input_php(&self, key: &str, expected: Option<&Value>) -> &Self {
        let input = Arr::get(&self.session, "_old_input").unwrap_or(&Value::Null);
        let actual = Arr::get(input, key).unwrap_or(&Value::Null);
        if let Some(expected) = expected.filter(|value| !value.is_null()) {
            assert!(
                super::json_assertions::phpunit_equal(actual, expected),
                "闪存输入 {key} 不匹配，实际 {actual}，预期 {expected}{}",
                self.response_diagnostic()
            );
        } else {
            assert!(
                !actual.is_null(),
                "Session 缺少闪存输入 {key}{}",
                self.response_diagnostic()
            );
        }
        self
    }

    /// 严格比较为下次请求保留的输入值。
    #[track_caller]
    pub fn assert_session_has_input(&self, key: &str, expected: impl Serialize) -> &Self {
        let actual = self.session(&format!("_old_input.{key}"));
        self.assert_saved_value("闪存输入", key, actual, expected)
    }

    /// 断言多项闪存输入。列表检查字段是否存在，对象检查各字段的值。
    #[track_caller]
    pub fn assert_session_has_inputs(&self, bindings: &Value) -> &Self {
        for (key, value) in selection(bindings) {
            if let Some(key) = key {
                self.assert_session_has_input_php(&key, Some(&value));
            } else {
                self.assert_session_has_input_php(&field_name(&value), None);
            }
        }
        self
    }

    /// 按传入顺序检查闪存输入的字段存在、值比较和谓词条件。
    #[track_caller]
    pub fn assert_session_has_inputs_with<'a>(
        &self,
        expectations: impl IntoIterator<Item = SessionExpectation<'a>>,
    ) -> &Self {
        for expectation in expectations {
            match expectation {
                SessionExpectation::Present(key) => self.assert_session_has_input_php(key, None),
                SessionExpectation::Equals(key, expected) => {
                    self.assert_session_has_input_php(key, Some(expected))
                }
                SessionExpectation::Matches(key, predicate) => {
                    self.assert_session_has_input_where(key, predicate)
                }
            };
        }
        self
    }

    #[track_caller]
    pub fn assert_session_has_input_where(
        &self,
        key: &str,
        predicate: impl FnOnce(&Value) -> bool,
    ) -> &Self {
        let input = Arr::get(&self.session, "_old_input").unwrap_or(&Value::Null);
        let actual = Arr::get(input, key).unwrap_or(&Value::Null);
        assert!(
            predicate(actual),
            "闪存输入 {key} 未满足断言条件{}",
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_session_missing_input(&self, key: &str) -> &Self {
        self.expect_session();
        assert!(
            self.session(&format!("_old_input.{key}")).is_none(),
            "会话包含闪存输入 {key}{}",
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_session_missing_input_php(&self, key: &str) -> &Self {
        let input = Arr::get(&self.session, "_old_input").unwrap_or(&Value::Null);
        assert!(
            Arr::get(input, key).is_none_or(Value::is_null),
            "Session 包含闪存输入 {key}{}",
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_session_missing_inputs(&self, keys: &[&str]) -> &Self {
        for key in keys {
            self.assert_session_missing_input_php(key);
        }
        self
    }

    #[track_caller]
    pub fn assert_session_has_errors(
        &self,
        keys: &Value,
        format: Option<&str>,
        error_bag: &str,
    ) -> &Self {
        self.assert_session_has_php("errors", None);
        let bags = self.error_bags();
        let bag = bags.get_bag(error_bag);
        for (key, value) in selection(keys) {
            if let Some(key) = key {
                let expected = match value {
                    Value::Bool(true) => Value::from("1"),
                    Value::Bool(false) => Value::from(""),
                    value => value,
                };
                assert!(
                    session_error_contains(bag.get(&key, format), &expected),
                    "Session 缺少错误 {key}: {expected}{}",
                    self.response_diagnostic()
                );
            } else {
                let key = field_name(&value);
                assert!(
                    bag.has(key.as_ref()),
                    "Session 缺少错误 {key}{}",
                    self.response_diagnostic()
                );
            }
        }
        self
    }

    #[track_caller]
    pub fn assert_session_has_errors_in(
        &self,
        error_bag: &str,
        keys: &Value,
        format: Option<&str>,
    ) -> &Self {
        self.assert_session_has_errors(keys, format, error_bag)
    }

    #[track_caller]
    pub fn assert_session_doesnt_have_errors(
        &self,
        keys: &Value,
        format: Option<&str>,
        error_bag: &str,
    ) -> &Self {
        let selected = selection(keys);
        if selected.is_empty() {
            return self.assert_session_has_no_errors();
        }
        let bags = self.error_bags();
        let bag = bags.get_bag(error_bag);
        for (key, value) in selected {
            if let Some(key) = key {
                assert!(
                    !session_error_contains(bag.get(&key, format), &value),
                    "Session 包含不应出现的错误 {key}: {value}{}",
                    self.response_diagnostic()
                );
            } else {
                let key = field_name(&value);
                assert!(
                    !bag.has(key.as_ref()),
                    "Session 包含不应出现的错误 {key}{}",
                    self.response_diagnostic()
                );
            }
        }
        self
    }

    #[track_caller]
    pub fn assert_session_has_no_errors(&self) -> &Self {
        self.assert_session_missing_php("errors", None)
    }

    fn json_errors(&self, response_key: &str) -> Value {
        let json = self.json_value();
        Arr::get(json, response_key).cloned().unwrap_or(Value::Null)
    }

    #[track_caller]
    pub fn assert_json_validation_errors_at(&self, errors: &Value, response_key: &str) -> &Self {
        let selected = selection(errors);
        assert!(!selected.is_empty(), "必须提供预期验证错误");
        let actual = self.json_errors(response_key);
        for (key, value) in selected {
            let field = key
                .as_deref()
                .map_or_else(|| field_name(&value), Cow::Borrowed);
            let messages = json_error_field(&actual, &field).unwrap_or_else(|| {
                panic!(
                    "JSON 缺少验证错误 {field}\n实际验证错误 {actual}\n{}",
                    self.response_diagnostic()
                )
            });
            if key.is_some() {
                let expected = wrap(&value);
                let messages = wrap(messages);
                for expected in expected {
                    assert!(
                        messages.iter().any(|message| {
                            if message.is_null() || message.is_array() || message.is_object() {
                                return false;
                            }
                            let message = crate::support::input_scalars::string(message.clone());
                            validation_message_contains(&message, &expected)
                        }),
                        "JSON 缺少错误消息 {field}: {expected}\n实际验证错误 {actual}\n{}",
                        self.response_diagnostic()
                    );
                }
            }
        }
        self
    }

    #[track_caller]
    pub fn assert_json_validation_error_for(&self, key: &str, response_key: &str) -> &Self {
        let errors = self.json_errors(response_key);
        assert!(
            json_error_field(&errors, key).is_some(),
            "JSON 缺少验证错误 {key}\n实际验证错误 {errors}\n{}",
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    pub fn assert_json_missing_validation_errors(
        &self,
        keys: Option<&[&str]>,
        response_key: &str,
    ) -> &Self {
        if self.body().is_empty() {
            return self;
        }
        let Some(errors) = Arr::get(self.json_value(), response_key) else {
            return self;
        };
        if let Some(keys) = keys {
            for key in keys {
                assert!(
                    !json_error_field_is_set(errors, key),
                    "JSON 包含不应出现的错误 {key}\n{}",
                    self.response_diagnostic()
                );
            }
        } else {
            assert!(
                Arr::accessible(errors),
                "JSON 验证错误字段 {response_key} 必须为数组或对象，实际为 {errors}\n{}",
                self.response_diagnostic()
            );
            assert!(
                selection(errors).is_empty(),
                "JSON 包含验证错误 {errors}\n{}",
                self.response_diagnostic()
            );
        }
        self
    }

    #[track_caller]
    pub fn assert_only_json_validation_errors(&self, errors: &Value, response_key: &str) -> &Self {
        self.assert_json_validation_errors_at(errors, response_key);
        assert_only(&self.json_errors(response_key), errors);
        self
    }

    /// 断言默认表单或响应 JSON 中没有指定字段的验证错误。
    /// 传入空切片时，要求两处均无验证错误。
    #[track_caller]
    pub fn assert_valid(&self, fields: &[&str]) -> &Self {
        let errors = self.validation_error_fields(&self.error_bags());
        let failed = if fields.is_empty() {
            errors.first().map(String::as_str)
        } else {
            fields.iter().copied().find(|field| errors.contains(*field))
        };
        if let Some(field) = failed {
            panic!("字段 {field} 有验证错误{}", self.response_diagnostic());
        }
        self
    }

    /// 断言默认表单或响应 JSON 中存在验证错误，并覆盖所有指定字段。
    #[track_caller]
    pub fn assert_invalid(&self, fields: &[&str]) -> &Self {
        let bags = self.error_bags();
        let errors = self.validation_error_fields(&bags);
        if errors.is_empty() {
            let hint = bags
                .get_bags()
                .iter()
                .find(|(form, bag)| form.as_str() != "default" && !bag.get_messages().is_empty())
                .map(|(form, _)| format!("。检查具名表单 {form} 时使用 assert_invalid_in"))
                .unwrap_or_default();
            panic!("响应缺少验证错误{hint}{}", self.response_diagnostic());
        }
        for field in fields {
            assert!(
                errors.contains(*field),
                "字段 {field} 缺少验证错误{}",
                self.response_diagnostic()
            );
        }
        self
    }

    fn validation_error_fields(&self, bags: &ViewErrorBag) -> BTreeSet<String> {
        let mut fields = bags
            .get_bag("default")
            .get_messages()
            .keys()
            .cloned()
            .collect::<BTreeSet<_>>();
        if let Some(json_errors) = self
            .decode_response_json()
            .ok()
            .and_then(|body| body.get("errors"))
            .and_then(Value::as_object)
        {
            fields.extend(json_errors.keys().cloned());
        }
        fields
    }

    /// 按显式错误包或 JSON 路径检查指定字段。
    #[track_caller]
    pub fn assert_valid_at(
        &self,
        keys: Option<&[&str]>,
        error_bag: &str,
        response_key: &str,
    ) -> &Self {
        if self
            .headers()
            .get("content-type")
            .is_some_and(|value| value == "application/json")
        {
            return self.assert_json_missing_validation_errors(keys, response_key);
        }
        let bags = self.error_bags();
        let messages = bags.get_bag(error_bag).get_messages();
        if let Some(keys) = keys {
            for key in keys {
                assert!(
                    !messages.contains_key(*key),
                    "Session 包含不应出现的错误 {key}{}",
                    self.response_diagnostic()
                );
            }
        } else {
            assert!(
                messages.is_empty(),
                "Session 包含验证错误 {messages:?}{}",
                self.response_diagnostic()
            );
        }
        self
    }

    /// 按显式错误包或 JSON 路径检查字段和消息。
    #[track_caller]
    pub fn assert_invalid_at(
        &self,
        errors: Option<&Value>,
        error_bag: &str,
        response_key: &str,
    ) -> &Self {
        if self
            .headers()
            .get("content-type")
            .is_some_and(|value| value == "application/json")
        {
            return self
                .assert_json_validation_errors_at(errors.unwrap_or(&Value::Null), response_key);
        }
        self.assert_session_has_php("errors", None);
        let bags = self.error_bags();
        let messages = bags.get_bag(error_bag).get_messages();
        for (key, value) in selection(errors.unwrap_or(&Value::Null)) {
            let field = key
                .as_deref()
                .map_or_else(|| field_name(&value), Cow::Borrowed);
            let actual = messages
                .get(field.as_ref())
                .unwrap_or_else(|| panic!("Session 缺少错误 {field}"));
            if key.is_some() {
                for expected in wrap(&value) {
                    assert!(
                        actual
                            .iter()
                            .any(|message| validation_message_contains(message, &expected)),
                        "Session 缺少错误消息 {field}: {expected}{}",
                        self.response_diagnostic()
                    );
                }
            }
        }
        self
    }

    #[track_caller]
    pub fn assert_only_invalid(
        &self,
        errors: Option<&Value>,
        error_bag: &str,
        response_key: &str,
    ) -> &Self {
        if self
            .headers()
            .get("content-type")
            .is_some_and(|value| value == "application/json")
        {
            return self
                .assert_only_json_validation_errors(errors.unwrap_or(&Value::Null), response_key);
        }
        self.assert_session_has_php("errors", None);
        let bags = self.error_bags();
        let messages =
            serde_json::to_value(bags.get_bag(error_bag).get_messages()).expect("错误消息可序列化");
        assert_only(&messages, errors.unwrap_or(&Value::Null));
        self
    }
}

fn session_error_contains(lookup: MessageLookup, expected: &Value) -> bool {
    match lookup {
        MessageLookup::Exact(messages) => messages
            .iter()
            .any(|message| expected.as_str() == Some(message.as_str())),
        MessageLookup::Wildcard(groups) => groups
            .into_values()
            .any(|messages| super::json_assertions::strict_equal(&Value::from(messages), expected)),
    }
}

fn field_name(value: &Value) -> Cow<'_, str> {
    if let Some(field) = value.as_str() {
        return Cow::Borrowed(field);
    }
    Cow::Owned(
        value
            .as_i64()
            .expect("字段名必须为字符串或整数")
            .to_string(),
    )
}

fn validation_message_contains(message: &str, expected: &Value) -> bool {
    wrap(expected).into_iter().any(|needle| {
        !needle.is_array()
            && !needle.is_object()
            && needle.as_str() != Some("")
            && message.contains(&crate::support::input_scalars::string(needle))
    })
}

fn json_error_field_is_set(errors: &Value, key: &str) -> bool {
    if let Value::String(errors) = errors {
        // PHP 的 isset 按字节检查字符串偏移，负值从末尾计数。
        let key = key.trim_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
        return key.parse::<i64>().is_ok_and(|index| {
            let length = errors.len() as u64;
            if index < 0 {
                index.unsigned_abs() <= length
            } else {
                index.unsigned_abs() < length
            }
        });
    }
    json_error_field(errors, key).is_some_and(|value| !value.is_null())
}

fn json_error_field<'a>(errors: &'a Value, key: &str) -> Option<&'a Value> {
    if let Value::Array(fields) = errors {
        let index = key.parse::<usize>().ok()?;
        if index.to_string() != key {
            return None;
        }
        return fields.get(index);
    }
    errors.get(key)
}

fn wrap(value: &Value) -> Vec<Value> {
    match value {
        Value::Null => Vec::new(),
        Value::Array(items) => items.clone(),
        Value::Object(items) => items.values().cloned().collect(),
        value => vec![value.clone()],
    }
}
fn selection(value: &Value) -> Vec<(Option<String>, Value)> {
    match value {
        Value::Null => Vec::new(),
        Value::Array(items) => items.iter().cloned().map(|value| (None, value)).collect(),
        Value::Object(items) => items
            .iter()
            .map(|(key, value)| {
                (
                    if key
                        .parse::<i64>()
                        .ok()
                        .is_some_and(|number| number.to_string() == *key)
                    {
                        None
                    } else {
                        Some(key.clone())
                    },
                    value.clone(),
                )
            })
            .collect(),
        value => vec![(None, value.clone())],
    }
}
fn assert_only(actual: &Value, expected: &Value) {
    let expected: Vec<_> = selection(expected)
        .into_iter()
        .map(|(key, value)| key.unwrap_or_else(|| field_name(&value).into_owned()))
        .collect();
    let check_key = |key: &str| {
        assert!(
            expected.iter().any(|expected| expected == key),
            "包含额外验证错误 {key}"
        );
    };
    match actual {
        Value::Object(fields) => fields.keys().for_each(|key| check_key(key)),
        Value::Array(fields) => {
            for index in 0..fields.len() {
                check_key(&index.to_string());
            }
        }
        _ => {}
    }
}
