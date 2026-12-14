use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex, PoisonError},
};

use crate::{http::Request, support::MessageBag};

use super::{
    Data, FromInput, RuleSet, Validate, ValidationError, ValidationResult,
    path::{self, Segment},
    rule::Kind,
    rules::password_bytes_failure,
    validator,
};

/// 输入宏用于记录本次提交中的密码及确认字段。
#[doc(hidden)]
#[derive(Clone, Default)]
pub struct SecretPaths {
    prefix: Vec<String>,
    paths: BTreeSet<Vec<String>>,
    typed_passwords: Option<BTreeSet<Vec<String>>>,
    rules: Vec<RuleSecrets>,
}

/// 同一 HTTP 请求的借用参数和按值参数共享诊断遮蔽规则。
#[derive(Clone, Default)]
pub(crate) struct SecretStore(Arc<Mutex<SecretPaths>>);

impl SecretStore {
    pub(crate) fn snapshot(&self) -> Self {
        let paths = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        Self(Arc::new(Mutex::new(paths)))
    }
}

impl SecretPaths {
    pub fn field(
        &mut self,
        fields: &Map<String, Value>,
        name: &str,
        aliases: &[&str],
        declared: bool,
        mut inspect: impl FnMut(Option<&Value>, &mut Self),
    ) {
        for key in std::iter::once(name).chain(aliases.iter().copied()) {
            let value = fields.get(key);
            let confirmation_key = format!("{key}_confirmation");
            let confirmation = fields.get(&confirmation_key);
            if value.is_none() && confirmation.is_none() {
                continue;
            }
            self.visit(key.to_owned(), |paths| {
                if declared {
                    paths.mark_password();
                }
                inspect(value, paths);
                // 确认对象使用另一别名时，主字段仍能按原提交路径找到对应的遮蔽规则。
                if value.is_some() && !aliases.is_empty() && paths.paths.contains(&paths.prefix) {
                    let parent = &paths.prefix[..paths.prefix.len() - 1];
                    for alias in std::iter::once(name).chain(aliases.iter().copied()) {
                        if !fields.contains_key(alias) {
                            let mut equivalent = parent.to_vec();
                            equivalent.push(alias.to_owned());
                            paths.paths.insert(equivalent);
                        }
                    }
                }
            });
            // 确认对象可以使用不同的别名和列表键，只收集遮蔽路径，不重复校验密码长度。
            if let Some(confirmation @ (Value::Object(_) | Value::Array(_))) = confirmation {
                let typed = self.typed_passwords.take();
                self.visit(confirmation_key, |paths| inspect(Some(confirmation), paths));
                self.typed_passwords = typed;
            }
        }
    }

    pub fn each(
        &mut self,
        value: Option<&Value>,
        mut visit: impl FnMut(Option<&Value>, &mut Self),
    ) {
        match value {
            Some(Value::Array(items)) => {
                for (index, value) in items.iter().enumerate() {
                    self.visit(index.to_string(), |paths| visit(Some(value), paths));
                }
            }
            Some(Value::Object(fields)) => {
                for (key, value) in fields {
                    self.visit(key.clone(), |paths| visit(Some(value), paths));
                }
            }
            _ => {}
        }
    }

    pub fn declared_items(&mut self, value: Option<&Value>, depth: usize) {
        if depth == 0 {
            self.mark_password();
        } else {
            self.each(value, |item, paths| paths.declared_items(item, depth - 1));
        }
    }

    fn visit(&mut self, key: String, inspect: impl FnOnce(&mut Self)) {
        self.prefix.push(key);
        inspect(self);
        self.prefix.pop();
    }

    pub(super) fn mark_password(&mut self) {
        if let Some(key) = self.prefix.last() {
            self.paths.insert(self.prefix.clone());
            let mut confirmation = self.prefix[..self.prefix.len() - 1].to_vec();
            confirmation.push(format!("{key}_confirmation"));
            self.paths.insert(confirmation);
        }
    }

    pub(super) fn mark_typed_password(&mut self) {
        if let Some(paths) = &mut self.typed_passwords {
            paths.insert(self.prefix.clone());
        }
        self.mark_password();
    }

    pub(crate) fn json_password_errors<T: FromInput>(
        request: &Request,
        input: &Value,
        discovered: BTreeSet<Vec<String>>,
    ) -> MessageBag {
        let mut secrets = Self {
            typed_passwords: Some(BTreeSet::new()),
            ..Self::default()
        };
        T::inspect_secrets(Some(input), &mut secrets);
        for path in discovered {
            secrets.prefix = path;
            secrets.mark_typed_password();
        }
        secrets.prefix.clear();
        let mut errors = MessageBag::default();
        for path in secrets.typed_passwords.take().into_iter().flatten() {
            for (index, segment) in path.iter().take(path.len().saturating_sub(1)).enumerate() {
                let Some(parent) = submitted_at(input, &path[..index]).and_then(Value::as_object)
                else {
                    break;
                };
                let name = format!("{segment}_confirmation");
                if let Some(confirmation) = parent.get(&name) {
                    let mut confirmed = path[..index].to_vec();
                    confirmed.push(name);
                    let tail = &path[index + 1..];
                    confirmed.extend_from_slice(tail);
                    if submitted_at(confirmation, tail).is_none()
                        && !secrets.paths.contains(&confirmed)
                    {
                        confirmed.truncate(index + 1);
                    }
                    secrets.paths.insert(confirmed);
                }
            }
            if let Some(mut failure) = password_bytes_failure(submitted_at(input, &path)) {
                let field = if path.is_empty() {
                    "body".to_owned()
                } else {
                    path.join(".")
                };
                failure
                    .replacements
                    .insert("attribute".into(), field.clone());
                let message =
                    crate::localization::Lang::get(&failure.message, &failure.replacements, None)
                        .ok()
                        .filter(|message| message != &failure.message)
                        .unwrap_or_else(|| {
                            validator::replace(
                                validator::fallback("max_bytes"),
                                &failure.replacements,
                            )
                        });
                errors.add(field, message);
            }
        }
        secrets.remember(request);
        errors
    }

    pub(crate) fn remember(self, request: &Request) {
        if self.paths.is_empty() && self.rules.is_empty() {
            return;
        }
        let store = request.validation_secrets.get_or_init(SecretStore::default);
        let mut previous = store.0.lock().unwrap_or_else(PoisonError::into_inner);
        previous.paths.extend(self.paths);
        for rules in self.rules {
            if !previous.rules.contains(&rules) {
                previous.rules.push(rules);
            }
        }
    }
}

pub(super) fn remember_input_secrets<T: Validate>(request: &Request, input: &Value) {
    if let Some(fields) = input.as_object() {
        let mut secrets = SecretPaths::default();
        T::inspect_input_secrets(fields, &mut secrets);
        secrets.remember(request);
    }
}

type SecretInspector = fn(&Map<String, Value>, &mut SecretPaths);

#[derive(Clone, Default)]
struct SecretInspectors(Vec<SecretInspector>);

pub(super) fn inspect_secrets_for<T: Validate>(request: &mut Request) {
    let inspect: SecretInspector = T::inspect_input_secrets;
    let inspectors = request
        .extensions_mut()
        .get_or_insert_default::<SecretInspectors>();
    if !inspectors
        .0
        .iter()
        .any(|known| std::ptr::fn_addr_eq(*known, inspect))
    {
        inspectors.0.push(inspect);
    }
}

impl Request {
    /// 在持久化旧输入前清除已识别的类型化密码字段。
    pub(crate) fn remove_validation_secrets(&self, input: &mut Value) {
        self.apply_validation_secrets(input, forget);
    }

    /// 在诊断副本内遮蔽密码，不读取正文流或修改原始输入。
    pub(crate) fn redact_diagnostic_input(&self, input: &mut Value) {
        if let Some(fields) = input.as_object()
            && let Some(inspectors) = self.extensions().get::<SecretInspectors>()
        {
            let mut secrets = SecretPaths::default();
            for inspect in &inspectors.0 {
                inspect(fields, &mut secrets);
            }
            for path in secrets.paths {
                mask(input, &path);
            }
        }
        self.apply_validation_secrets(input, mask);
        mask_default_fields(input);
    }

    fn apply_validation_secrets(&self, input: &mut Value, replace: fn(&mut Value, &[String])) {
        if let Some(store) = self.validation_secrets.get() {
            let secrets = store.0.lock().unwrap_or_else(PoisonError::into_inner);
            let mut matched = SecretPaths::default();
            for rules in &secrets.rules {
                let mut canonical = Vec::new();
                for path in &rules.fields {
                    rules.collect(Some(input), path, &mut canonical, &mut matched);
                }
            }
            for path in secrets.paths.iter().chain(&matched.paths) {
                replace(input, path);
            }
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
struct RuleSecrets {
    fields: Vec<Vec<Segment>>,
    aliases: BTreeMap<Vec<String>, Vec<String>>,
}

pub(super) fn remember_rule_secrets(
    request: &Request,
    rules: &RuleSet,
    data: &Data,
) -> ValidationResult<()> {
    let mut secrets = RuleSecrets::default();
    for (field, rules) in &rules.fields {
        if rules.iter().any(|rule| {
            matches!(
                rule.0,
                Kind::DefaultPassword
                    | Kind::Password(_)
                    | Kind::PasswordBytes
                    | Kind::CurrentPassword(_)
            )
        }) {
            secrets.fields.push(path::parse(field)?);
        }
    }
    if !secrets.fields.is_empty() {
        for (field, aliases) in &rules.aliases {
            secrets
                .aliases
                .insert(literal_keys(field)?, aliases.clone());
        }
        for (field, alias) in data.submitted_renames() {
            let aliases = secrets.aliases.entry(literal_keys(field)?).or_default();
            if !aliases.iter().any(|candidate| candidate == alias) {
                aliases.push(alias.to_owned());
            }
        }
        SecretPaths {
            rules: vec![secrets],
            ..Default::default()
        }
        .remember(request);
    }
    Ok(())
}

fn literal_keys(path: &str) -> ValidationResult<Vec<String>> {
    path::parse(path)?
        .into_iter()
        .map(|segment| match segment {
            Segment::Key(key) => Ok(key),
            Segment::Any => Err(ValidationError::InvalidPath),
        })
        .collect()
}

impl RuleSecrets {
    fn collect(
        &self,
        value: Option<&Value>,
        path: &[Segment],
        canonical: &mut Vec<String>,
        paths: &mut SecretPaths,
    ) {
        match path.split_first() {
            None => paths.mark_password(),
            Some((Segment::Key(key), remaining)) => {
                canonical.push(key.clone());
                if let Some(Value::Object(fields)) = value {
                    let aliases: Vec<_> = self
                        .aliases
                        .get(canonical)
                        .into_iter()
                        .flatten()
                        .map(String::as_str)
                        .collect();
                    paths.field(fields, key, &aliases, false, |value, paths| {
                        self.collect(value, remaining, canonical, paths);
                    });
                } else if let Some(Value::Array(items)) = value
                    && let Ok(index) = key.parse::<usize>()
                    && let Some(item) = items.get(index)
                {
                    paths.visit(key.clone(), |paths| {
                        self.collect(Some(item), remaining, canonical, paths);
                    });
                }
                canonical.pop();
            }
            Some((Segment::Any, remaining)) => {
                paths.each(value, |value, paths| {
                    canonical.push(paths.prefix.last().expect("已进入集合项").clone());
                    self.collect(value, remaining, canonical, paths);
                    canonical.pop();
                });
            }
        }
    }
}

fn forget(value: &mut Value, path: &[String]) {
    let Some((last, parents)) = path.split_last() else {
        return;
    };
    let Some(parent) = value_at(value, parents) else {
        return;
    };
    match parent {
        Value::Object(fields) => {
            fields.shift_remove(last);
        }
        Value::Array(items) => {
            if let Some(item) = last
                .parse::<usize>()
                .ok()
                .and_then(|index| items.get_mut(index))
            {
                *item = Value::Null;
            }
        }
        _ => {}
    }
}

fn mask(value: &mut Value, path: &[String]) {
    if let Some(target) = value_at(value, path) {
        *target = Value::from("[redacted]");
    }
}

fn mask_default_fields(input: &mut Value) {
    match input {
        Value::Object(fields) => {
            for (key, value) in fields {
                if matches!(
                    key.as_str(),
                    "password" | "password_confirmation" | "current_password"
                ) {
                    *value = Value::from("[redacted]");
                } else {
                    mask_default_fields(value);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(mask_default_fields),
        _ => {}
    }
}

fn value_at<'a>(value: &'a mut Value, path: &[String]) -> Option<&'a mut Value> {
    path.iter().try_fold(value, |node, key| match node {
        Value::Object(fields) => fields.get_mut(key),
        Value::Array(items) => items.get_mut(key.parse::<usize>().ok()?),
        _ => None,
    })
}

fn submitted_at<'a>(value: &'a Value, path: &[String]) -> Option<&'a Value> {
    path.iter().try_fold(value, |node, key| match node {
        Value::Object(fields) => fields.get(key),
        Value::Array(items) => items.get(key.parse::<usize>().ok()?),
        _ => None,
    })
}
