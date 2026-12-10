use std::sync::Arc;

use serde_json::Value;

use crate::{
    contracts::http::Middleware,
    http::{HttpError, HttpFuture, Next, Request, Response, matches_pattern},
    support::Str,
};

type SkipCallback = Arc<dyn Fn(&Request) -> bool + Send + Sync>;

#[derive(Clone)]
pub struct TrimStrings {
    except: Arc<Vec<String>>,
    skip: Vec<SkipCallback>,
}

impl Default for TrimStrings {
    fn default() -> Self {
        Self {
            except: ["current_password", "password", "password_confirmation"]
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>()
                .into(),
            skip: Vec::new(),
        }
    }
}

impl TrimStrings {
    pub fn except(&mut self, patterns: impl IntoIterator<Item = impl Into<String>>) -> &mut Self {
        Arc::make_mut(&mut self.except).extend(patterns.into_iter().map(Into::into));
        self
    }

    pub fn skip_when(
        &mut self,
        callback: impl Fn(&Request) -> bool + Send + Sync + 'static,
    ) -> &mut Self {
        self.skip.push(Arc::new(callback));
        self
    }
}

impl Middleware for TrimStrings {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: Next<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            if !self.skip.iter().any(|callback| callback(request)) {
                let except = self.except.clone();
                request.try_transform_input(move |input| {
                    transform_values(input, |path, value| {
                        if let Value::String(text) = value {
                            let trimmed = Str::trim(text);
                            if trimmed.len() != text.len()
                                && !except.iter().any(|pattern| matches_pattern(path, pattern))
                            {
                                *text = trimmed.to_owned();
                            }
                        }
                    })
                })?;
            }
            Ok(next.run(request).await)
        })
    }
}

#[derive(Clone, Default)]
pub struct ConvertEmptyStringsToNull {
    except: Arc<Vec<String>>,
    skip: Vec<SkipCallback>,
}

impl ConvertEmptyStringsToNull {
    /// 保留匹配点分路径的空字符串，路径支持 `*` 通配符。
    pub fn except(patterns: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            except: Arc::new(patterns.into_iter().map(Into::into).collect()),
            ..Self::default()
        }
    }

    pub fn skip_when(
        &mut self,
        callback: impl Fn(&Request) -> bool + Send + Sync + 'static,
    ) -> &mut Self {
        self.skip.push(Arc::new(callback));
        self
    }
}

impl Middleware for ConvertEmptyStringsToNull {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: Next<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            if !self.skip.iter().any(|callback| callback(request)) {
                let except = self.except.clone();
                request.try_transform_input(move |input| {
                    transform_values(input, |path, value| {
                        if value.as_str() == Some("")
                            && !except.iter().any(|pattern| matches_pattern(path, pattern))
                        {
                            *value = Value::Null;
                        }
                    })
                })?;
            }
            Ok(next.run(request).await)
        })
    }
}

fn transform_values(
    input: &mut Value,
    mut transform: impl FnMut(&str, &mut Value),
) -> Result<(), HttpError> {
    if !input.is_object() && !input.is_array() {
        transform("0", input);
        return Ok(());
    }
    let mut remaining = 20 * 1024 * 1024;
    let mut path = String::new();
    clean(input, &mut path, &mut remaining, &mut transform)
}

fn clean(
    value: &mut Value,
    path: &mut String,
    remaining: &mut usize,
    transform: &mut impl FnMut(&str, &mut Value),
) -> Result<(), HttpError> {
    let children = match value {
        Value::Object(fields) => {
            for (key, child) in fields {
                clean_child(key, child, path, remaining, transform)?;
            }
            return Ok(());
        }
        Value::Array(fields) => fields,
        leaf => {
            transform(path, leaf);
            return Ok(());
        }
    };
    for (index, child) in children.iter_mut().enumerate() {
        clean_child(&index.to_string(), child, path, remaining, transform)?;
    }
    Ok(())
}

fn clean_child(
    key: &str,
    value: &mut Value,
    path: &mut String,
    remaining: &mut usize,
    transform: &mut impl FnMut(&str, &mut Value),
) -> Result<(), HttpError> {
    let previous = path.len();
    *remaining = remaining
        .checked_sub(previous + key.len())
        .ok_or(HttpError::PayloadTooLarge)?;
    path.push_str(key);
    if value.is_array() || value.is_object() {
        path.push('.');
    }
    clean(value, path, remaining, transform)?;
    path.truncate(previous);
    Ok(())
}
