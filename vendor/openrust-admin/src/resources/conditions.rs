//! 对局部更新只补齐联动校验需要的列。补齐值不进入更新语句或应用回调。
use super::{
    Data, Field, FieldType, HttpError, Resource, Row, Rule, RuleSet, Validator, Value, project,
};
use openrust::contracts::validation::Validator as _;

use openrust::validation::{RuleContext, RuleFailure};

impl Field {
    pub(super) fn end_rule(&self, start: &'static str) -> Rule {
        if self.kind != FieldType::Time {
            return Rule::after_or_equal(start);
        }
        // 纯时刻没有日期或时区，按同一天比较。主表和子行分别使用自己的校验上下文。
        fn clock(value: &Value) -> Option<jiff::civil::Time> {
            let s = value.as_str()?;
            let t = jiff::civil::Time::strptime("%H:%M:%S", s).ok()?;
            (t.to_string() == s).then_some(t)
        }
        Rule::custom(
            move |context: &RuleContext<'_>, _: &str, value: Option<&Value>| {
                let Some(end) = value.filter(|v| !v.is_null()) else {
                    return Ok(vec![]);
                };
                let pair = context
                    .data
                    .as_value()
                    .get(start)
                    .and_then(clock)
                    .zip(clock(end));
                if pair.is_some_and(|(from, to)| from <= to) {
                    return Ok(vec![]);
                }
                let mut error = RuleFailure::new("validation.after_or_equal");
                error.replacements.insert("date".into(), start.into());
                Ok(vec![error])
            },
        )
    }

    fn conditional_rules(&self) -> impl Iterator<Item = Rule> {
        self.write_rules
            .into_iter()
            .flat_map(|rules| rules.split('|'))
            .filter(|spec| spec.contains(':'))
            .filter_map(|spec| Rule::parse(spec).ok())
            .filter(|rule| rule.required_if_parameters().is_some())
    }

    pub(super) fn inactive_rule(
        &self,
        partial: Option<&serde_json::Map<String, Value>>,
    ) -> Option<Rule> {
        if !self.only_when_required {
            return None;
        }
        let conditions = self.conditions();
        // 部分更新缺少任一来源时，等待事务取得完整快照。多个条件中任意一个成立即可。
        if partial.is_some_and(|fields| conditions.iter().any(|(key, _)| !fields.contains_key(key)))
        {
            return None;
        }
        let active = openrust::validation::RuleCondition::callback(move |data| {
            Ok(conditions
                .iter()
                .any(|(key, expected)| match &data.as_value()[key] {
                    Value::String(value) => value == expected,
                    Value::Bool(value) => expected == if *value { "true" } else { "false" },
                    Value::Number(value) => {
                        value.as_i64().is_some_and(|n| n.to_string() == *expected)
                    }
                    _ => false,
                }))
        });
        Some(Rule::prohibited_unless(active).into())
    }

    pub(crate) fn conditions(&self) -> Vec<(String, String)> {
        let mut conditions = Vec::new();
        for rule in self.conditional_rules() {
            if let Some((other, values)) = rule.required_if_parameters() {
                conditions.extend(values.iter().map(|v| (other.to_owned(), v.clone())));
            }
        }
        conditions
    }
}

pub(super) fn valid(fields: &[&Field], protected: &[&str]) -> bool {
    fields.iter().all(|field| {
        if let Some(start) = field.range_start()
            && (protected.contains(&field.name)
                || protected.contains(&start)
                || !fields.iter().any(|source| {
                    source.name == start
                        && source.kind == field.kind
                        && source.write_rules.is_some()
                        && source.control.is_none()
                        && !source.only_when_required
                }))
        {
            return false;
        }
        let conditions = field.conditions();
        if field.only_when_required
            && (!field.allows_null()
                || field.initial.is_some()
                || conditions.is_empty()
                || conditions
                    .iter()
                    .collect::<std::collections::BTreeSet<_>>()
                    .len()
                    != conditions.len())
        {
            return false;
        }
        conditions.iter().all(|(other, value)| {
            let Some(source) = fields
                .iter()
                .find(|f| f.name == other && f.write_rules.is_some())
            else {
                return false;
            };
            if source.collection_limit().is_some()
                || other == field.name
                || protected.contains(&field.name)
                || protected.contains(&source.name)
            {
                return false;
            }
            if !field.only_when_required {
                return true;
            }
            if source.only_when_required {
                return false;
            }
            let has_rule = |rule| {
                source
                    .write_rules
                    .is_some_and(|rules| rules.split('|').any(|r| r == rule))
            };
            match source.kind {
                FieldType::Text | FieldType::Textarea => {
                    !value.is_empty()
                        && !matches!(
                            value.to_ascii_lowercase().as_str(),
                            "null" | "true" | "false"
                        )
                        && source.allows_option(value)
                }
                // 触发值、请求载荷和锁内读回的值要有相同类型。前端用 JS Number 比较。
                FieldType::Integer => {
                    let range = source.control.and_then(super::FieldControl::integer_range);
                    (range.is_some() || has_rule("integer:strict"))
                        && value.parse::<i64>().is_ok_and(|n| {
                            n.unsigned_abs() <= 9_007_199_254_740_991
                                && n.to_string() == *value
                                && range.is_none_or(|(min, max)| {
                                    (i64::from(min)..=i64::from(max)).contains(&n)
                                })
                        })
                }
                FieldType::Boolean => {
                    has_rule("boolean:strict") && matches!(value.as_str(), "true" | "false")
                }
                _ => false,
            }
        })
    })
}

#[derive(Default)]
pub(super) struct PartialForm {
    pub columns: Vec<&'static Field>,
    rules: Vec<(&'static str, Vec<Rule>)>,
}

impl PartialForm {
    pub fn missing<R: Resource>(input: &Value) -> Self {
        let mut result = Self::default();
        let form = R::form();
        for target in &form {
            let mut rules = Vec::new();
            let mut touched = input.get(target.name).is_some();
            let mut missing = Vec::new();
            if !touched {
                missing.push(*target);
            }
            if let Some(start) = target.range_start() {
                // 两端都传时已由普通表单验证。只传一端时，补齐锁内快照再比较。
                if input.get(start).is_some() {
                    touched = true;
                } else if let Some(source) = form.iter().find(|f| f.name == start) {
                    missing.push(*source);
                }
                if target.allows_null() {
                    rules.push(Rule::nullable());
                }
                rules.push(target.end_rule(start));
            }
            for rule in target.conditional_rules() {
                let Some((other, _)) = rule.required_if_parameters() else {
                    continue;
                };
                if input.get(other).is_some() {
                    touched = true;
                } else if let Some(field) = form.iter().find(|f| f.name == other) {
                    missing.push(*field);
                }
                rules.push(rule);
            }
            if !touched || rules.is_empty() || missing.is_empty() {
                continue;
            }
            for field in missing {
                if !result.columns.contains(&field) {
                    result.columns.push(field);
                }
            }
            if let Some(rule) = target.inactive_rule(None) {
                rules.push(rule);
            }
            result.rules.push((target.name, rules));
        }
        result
    }

    pub async fn validate<R: Resource>(self, row: &Row, input: &Value) -> Result<(), HttpError> {
        if self.rules.is_empty() {
            return Ok(());
        }
        let stored = project::<R>(row, &self.columns)?;
        let mut merged = input.clone();
        for field in &self.columns {
            merged[field.name] = stored[field.name].clone();
        }
        let mut rules = RuleSet::new();
        for (field, conditions) in self.rules {
            rules = rules.field(field, conditions)?;
        }
        Validator::make(Data::new(merged)?, rules)?
            .validate()
            .await?;
        Ok(())
    }
}
