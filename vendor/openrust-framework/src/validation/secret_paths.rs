use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

use crate::http::Request;

use super::{
    Data, RuleSet, Validate, ValidationError, ValidationResult,
    path::{self, Segment},
    rule::Kind,
};

/// 输入宏用于记录本次提交中的密码及确认字段。
#[doc(hidden)]
#[derive(Clone, Default)]
pub struct SecretPaths {
    prefix: Vec<String>,
    paths: BTreeSet<Vec<String>>,
    rules: Vec<RuleSecrets>,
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
            if value.is_none() && !fields.contains_key(&format!("{key}_confirmation")) {
                continue;
            }
            self.visit(key.to_owned(), |paths| {
                if declared {
                    paths.mark_password();
                }
                inspect(value, paths);
            });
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

    pub(super) fn remember(self, request: &mut Request) {
        if self.paths.is_empty() && self.rules.is_empty() {
            return;
        }
        let extensions = request.extensions_mut();
        if let Some(previous) = extensions.get_mut::<Self>() {
            previous.paths.extend(self.paths);
            previous.rules.extend(self.rules);
        } else {
            extensions.insert(self);
        }
    }
}

pub(super) fn remember_input_secrets<T: Validate>(request: &mut Request, input: &Value) {
    if let Some(fields) = input.as_object() {
        let mut secrets = SecretPaths::default();
        T::inspect_input_secrets(fields, &mut secrets);
        secrets.remember(request);
    }
}

impl Request {
    /// 在持久化旧输入前清除已识别的类型化密码字段。
    pub(crate) fn remove_validation_secrets(&self, input: &mut Value) {
        if let Some(secrets) = self.extensions().get::<SecretPaths>() {
            let mut matched = SecretPaths::default();
            for rules in &secrets.rules {
                let mut canonical = Vec::new();
                for path in &rules.fields {
                    rules.collect(Some(input), path, &mut canonical, &mut matched);
                }
            }
            for path in secrets.paths.iter().chain(&matched.paths) {
                forget(input, path);
            }
        }
    }
}

#[derive(Clone, Default)]
struct RuleSecrets {
    fields: Vec<Vec<Segment>>,
    aliases: BTreeMap<Vec<String>, Vec<String>>,
}

pub(super) fn remember_rule_secrets(
    request: &mut Request,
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
    let Some(parent) = parents.iter().try_fold(value, |node, key| match node {
        Value::Object(fields) => fields.get_mut(key),
        Value::Array(items) => key
            .parse::<usize>()
            .ok()
            .and_then(|index| items.get_mut(index)),
        _ => None,
    }) else {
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
