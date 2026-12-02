use serde_json::{Map, Value};
use std::collections::BTreeSet;

use crate::http::Request;

use super::Validate;

/// 输入宏用于记录本次提交中的密码及确认字段。
#[doc(hidden)]
#[derive(Clone, Default)]
pub struct SecretPaths {
    prefix: Vec<String>,
    paths: BTreeSet<Vec<String>>,
}

impl SecretPaths {
    pub fn field(
        &mut self,
        fields: &Map<String, Value>,
        name: &str,
        aliases: &[&str],
        declared: bool,
        inspect: impl Fn(Option<&Value>, &mut Self),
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

    pub fn each(&mut self, value: Option<&Value>, visit: impl Fn(Option<&Value>, &mut Self)) {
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
        if self.paths.is_empty() {
            return;
        }
        let extensions = request.extensions_mut();
        if let Some(previous) = extensions.get_mut::<Self>() {
            previous.paths.extend(self.paths);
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
            for path in &secrets.paths {
                forget(input, path);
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
