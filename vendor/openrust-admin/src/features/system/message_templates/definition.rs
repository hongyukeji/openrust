//! 消息正文只允许已声明的纯文本占位符，不编译运营提交的模板。
use openrust::http::HttpError;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

static FIELD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{\{([a-z][a-z0-9_]{0,63})\}\}").expect("变量语法"));
pub(super) type Parameters = BTreeMap<String, String>;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Definition {
    pub title: String,
    pub body: String,
    pub variables: Vec<String>,
}
pub(super) struct Rendered {
    pub title: String,
    pub body: String,
}

fn invalid() -> HttpError {
    openrust::abort_with(422, "请核对模板正文、变量名与参数").into()
}
impl Definition {
    pub fn validate(&self) -> Result<(), HttpError> {
        if self.title.trim().is_empty()
            || self.title.chars().count() > 160
            || self.title.chars().any(char::is_control)
            || self.body.trim().is_empty()
            || self.body.chars().count() > 20000
            || self.variables.len() > 32
        {
            return Err(invalid());
        }
        let mut found = BTreeSet::new();
        for source in [&self.title, &self.body] {
            let mut cursor = 0;
            for name in FIELD.captures_iter(source) {
                let whole = name.get(0).expect("完整占位符");
                if source[cursor..whole.start()].contains(['{', '}']) {
                    return Err(invalid());
                }
                found.insert(name.get(1).expect("变量名").as_str());
                cursor = whole.end();
            }
            if source[cursor..].contains(['{', '}']) {
                return Err(invalid());
            }
        }
        if self.variables.len() != found.len()
            || self.variables.iter().any(|name| {
                matches!(name.as_str(), "constructor" | "prototype") || !found.remove(name.as_str())
            })
        {
            return Err(invalid());
        }
        Ok(())
    }

    pub fn render(&self, values: &Parameters) -> Result<Rendered, HttpError> {
        self.validate()?;
        if values.len() != self.variables.len()
            || !self.variables.iter().all(|name| {
                values
                    .get(name)
                    .is_some_and(|value| !value.trim().is_empty() && value.chars().count() <= 1000)
            })
        {
            return Err(invalid());
        }
        // 单次替换，参数中的括号不会作为第二段模板执行。追加前限制展开规模。
        let replace = |input: &str, limit: usize| -> Result<String, HttpError> {
            let mut output = String::new();
            let mut cursor = 0;
            for field in FIELD.captures_iter(input) {
                let whole = field.get(0).expect("完整占位符");
                output.push_str(&input[cursor..whole.start()]);
                output.push_str(&values[&field[1]]);
                if output.len() > 4 * limit {
                    return Err(invalid());
                }
                cursor = whole.end();
            }
            output.push_str(&input[cursor..]);
            if output.chars().count() > limit {
                return Err(invalid());
            }
            Ok(output)
        };
        let title = replace(&self.title, 160)?;
        if title.chars().any(char::is_control) {
            return Err(invalid());
        }
        Ok(Rendered {
            title,
            body: replace(&self.body, 20000)?,
        })
    }
}
