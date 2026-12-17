use super::{Rule, ValidationError, ValidationResult, path};

#[derive(Clone)]
pub(super) struct FieldSelection(std::sync::Arc<[u8]>);

impl FieldSelection {
    pub(super) fn is_match(&self, field: &[u8]) -> bool {
        self.0.split(|&byte| byte == b',').any(|pattern| {
            Self::matches_path(pattern, field)
                || field
                    .strip_suffix(b"\n")
                    .is_some_and(|trimmed| Self::matches_path(pattern, trimmed))
        })
    }

    fn matches_path(pattern: &[u8], field: &[u8]) -> bool {
        let mut parts = field.split(|&byte| byte == b'.');
        pattern.split(|&byte| byte == b'.').all(|segment| {
            parts
                .next()
                .is_some_and(|part| Self::matches_segment(segment, part))
        }) && parts.next().is_none()
    }

    fn matches_segment(pattern: &[u8], field: &[u8]) -> bool {
        let (mut pattern, mut field) = (pattern, field);
        let mut retry = None;
        while !pattern.is_empty() || !field.is_empty() {
            match (pattern.split_first(), field.split_first()) {
                // 星号至少消耗一个字节，且只需回退到最后一个星号。
                (Some((b'*', rest)), Some((_, tail))) => {
                    pattern = rest;
                    field = tail;
                    retry = Some((rest, tail));
                }
                (Some((a, rest)), Some((b, tail))) if a == b => {
                    pattern = rest;
                    field = tail;
                }
                _ => {
                    let Some((rest, [_, tail @ ..])) = retry else {
                        return false;
                    };
                    pattern = rest;
                    field = tail;
                    retry = Some((rest, tail));
                }
            }
        }
        true
    }
}

/// Field rules in declaration order.
#[derive(Clone, Default)]
pub struct RuleSet {
    pub(super) fields: Vec<(String, Vec<Rule>)>,
    pub(super) expanded: bool,
    pub(super) aliases: Vec<(String, Vec<String>)>,
    pub(super) origins: std::collections::BTreeMap<String, String>,
    pub(super) selections: std::collections::BTreeMap<String, Vec<FieldSelection>>,
    pub(super) precognitive: Vec<(usize, FieldSelection)>,
}

impl RuleSet {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn field(
        mut self,
        attribute: impl Into<String>,
        rules: impl IntoIterator<Item = Rule>,
    ) -> ValidationResult<Self> {
        let attribute = attribute.into();
        path::parse(&attribute)?;
        if self.fields.len()
            >= if self.expanded {
                path::MAX_EXPANDED
            } else {
                path::MAX_FIELDS
            }
            || self.fields.iter().any(|(field, _)| field == &attribute)
        {
            return Err(ValidationError::InvalidRule);
        }
        let rules: Vec<_> = rules.into_iter().take(65).collect();
        if rules.is_empty() || rules.len() > 64 {
            return Err(ValidationError::InvalidRule);
        }
        self.fields.push((attribute, rules));
        Ok(self)
    }

    pub fn parse<'a>(
        declarations: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> ValidationResult<Self> {
        declarations
            .into_iter()
            .try_fold(Self::new(), |rules, (attribute, spec)| {
                if spec.len() > 4096 {
                    return Err(ValidationError::LimitsExceeded);
                }
                let field = spec
                    .split('|')
                    .map(Rule::parse)
                    .collect::<ValidationResult<Vec<_>>>()?;
                rules.field(attribute, field)
            })
    }

    /// 为指定字段追加规则，保留此前的全部声明。
    pub fn append_field(
        self,
        attribute: impl Into<String>,
        rules: impl IntoIterator<Item = Rule>,
    ) -> ValidationResult<Self> {
        self.merged(Self::new().field(attribute, rules)?)
    }

    pub(super) fn merged(&self, other: Self) -> ValidationResult<Self> {
        let mut merged = self.clone();
        merged.expanded |= other.expanded;
        // 过滤器作用于接收它的声明集合，不能静默丢弃传入过滤条件。
        if !other.precognitive.is_empty() {
            return Err(ValidationError::InvalidRule);
        }
        for (attribute, aliases) in other.aliases {
            if let Some((_, existing)) = merged
                .aliases
                .iter_mut()
                .find(|(name, _)| name == &attribute)
            {
                existing.extend(aliases);
            } else {
                merged.aliases.push((attribute, aliases));
            }
        }
        for (attribute, origin) in other.origins {
            merged.origins.entry(attribute).or_insert(origin);
        }
        for (attribute, selections) in other.selections {
            merged.selections.entry(attribute).or_insert(selections);
        }
        for (attribute, rules) in other.fields {
            if let Some((_, existing)) = merged
                .fields
                .iter_mut()
                .find(|(field, _)| field == &attribute)
            {
                if existing.len() + rules.len() > 64 {
                    return Err(ValidationError::LimitsExceeded);
                }
                existing.extend(rules);
            } else if rules.is_empty() {
                path::parse(&attribute)?;
                if merged.fields.len() >= path::MAX_EXPANDED {
                    return Err(ValidationError::LimitsExceeded);
                }
                merged.fields.push((attribute, rules));
            } else {
                merged = merged.field(attribute, rules)?;
            }
        }
        Ok(merged)
    }

    pub(crate) fn precognitive(mut self, header: &[u8]) -> ValidationResult<Self> {
        let patterns = FieldSelection(header.into());
        self.precognitive.push((self.fields.len(), patterns));
        Ok(self)
    }

    pub(super) fn origin<'a>(&'a self, attribute: &'a str) -> &'a str {
        self.origins
            .get(attribute)
            .map_or(attribute, String::as_str)
    }

    pub(super) fn accepts(&self, index: usize, attribute: &str) -> bool {
        self.selections
            .get(&self.fields[index].0)
            .is_none_or(|filters| {
                filters
                    .iter()
                    .all(|filter| filter.is_match(attribute.as_bytes()))
            })
            && self
                .precognitive
                .iter()
                .all(|(end, patterns)| index >= *end || patterns.is_match(attribute.as_bytes()))
    }
}
