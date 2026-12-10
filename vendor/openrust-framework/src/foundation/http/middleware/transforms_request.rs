use std::{fmt::Write as _, sync::Arc};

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
                    });
                    Ok(())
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
                    });
                    Ok(())
                })?;
            }
            Ok(next.run(request).await)
        })
    }
}

fn transform_values(input: &mut Value, mut transform: impl FnMut(&str, &mut Value)) {
    match input {
        Value::String(_) => transform("0", input),
        Value::Object(_) | Value::Array(_) => clean(input, &mut String::new(), &mut transform),
        _ => {}
    }
}

fn clean(value: &mut Value, path: &mut String, transform: &mut impl FnMut(&str, &mut Value)) {
    let parent = path.len();
    match value {
        Value::Object(fields) => {
            for (key, child) in fields {
                path.push_str(key);
                clean_child(child, path, transform);
                path.truncate(parent);
            }
        }
        Value::Array(fields) => {
            for (index, child) in fields.iter_mut().enumerate() {
                let _ = write!(path, "{index}");
                clean_child(child, path, transform);
                path.truncate(parent);
            }
        }
        Value::String(_) => transform(path, value),
        _ => {}
    }
}

fn clean_child(value: &mut Value, path: &mut String, transform: &mut impl FnMut(&str, &mut Value)) {
    if value.is_array() || value.is_object() {
        path.push('.');
    }
    clean(value, path, transform);
}
