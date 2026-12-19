//! 对局部更新只补齐联动校验需要的列。补齐值不进入更新语句或应用回调。
use super::{Data, Field, HttpError, Resource, Row, Rule, RuleSet, Validator, Value, project};
use openrust::contracts::validation::Validator as _;

impl Field {
    fn conditional_rules(&self) -> impl Iterator<Item = Rule> {
        self.write_rules
            .into_iter()
            .flat_map(|rules| rules.split('|'))
            .filter_map(|spec| {
                if !spec.contains(':') {
                    return None;
                }
                let rule = Rule::parse(spec).ok()?;
                rule.required_if_parameters()?;
                Some(rule)
            })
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
        field.conditions().iter().all(|(other, _)| {
            other != field.name
                && !protected.contains(&field.name)
                && !protected.contains(&other.as_str())
                && fields
                    .iter()
                    .any(|f| f.name == other && f.write_rules.is_some())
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
            for rule in target.conditional_rules() {
                let Some((other, _)) = rule.required_if_parameters() else {
                    continue;
                };
                let missing = match (input.get(target.name), input.get(other)) {
                    (None, Some(_)) => *target,
                    (Some(_), None) => {
                        let Some(field) = form.iter().find(|f| f.name == other) else {
                            continue;
                        };
                        *field
                    }
                    _ => continue,
                };
                if !result.columns.contains(&missing) {
                    result.columns.push(missing);
                }
                rules.push(rule);
            }
            if !rules.is_empty() {
                result.rules.push((target.name, rules));
            }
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
