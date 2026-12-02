use serde::{Serialize, de::DeserializeOwned};

use crate::{
    database::{
        Value,
        eloquent::{Column, Model, ModelState},
        query::Conditions,
    },
    validation::{Rule, ValidationResult, rule::Kind},
};

use super::database_rule::{DatabaseRule, database_conditions};

/// Verify that a value or list of values exists in a database table.
#[derive(Clone)]
pub struct Exists {
    pub(in crate::validation) target: DatabaseRule,
}

impl Exists {
    pub fn new(table: &str, column: Option<&str>) -> Self {
        Self {
            target: DatabaseRule::new(table, column),
        }
    }

    /// 查询默认数据库连接上的表或 Schema 限定表。
    pub fn for_table(table: &str, column: &str) -> Self {
        Self {
            target: DatabaseRule::literal_table(table, column),
        }
    }

    pub fn from_model(model: &impl Model, column: Option<&str>) -> Self {
        Self {
            target: DatabaseRule::model(model, column),
        }
    }

    pub fn from_column<M: Model, T: DeserializeOwned + Serialize + 'static>(
        column: Column<M, T>,
    ) -> Self {
        Self::for_field::<T, M, T>(column)
    }

    #[doc(hidden)]
    pub fn for_field<T, M, C>(column: Column<M, C>) -> Self
    where
        T: super::ColumnInput<C> + DeserializeOwned + Serialize + 'static,
        M: Model,
    {
        let mut rule = Self::from_model(&M::from_state(ModelState::default()), Some(column.name()));
        rule.target = rule.target.typed::<T>();
        rule
    }

    pub(crate) fn typed_table<T: DeserializeOwned + Serialize + 'static>(
        table: &str,
        column: &str,
    ) -> Self {
        Self {
            target: DatabaseRule::literal_table(table, column).typed::<T>(),
        }
    }

    database_conditions!();

    pub(in crate::validation) fn parse(table: &str, arguments: &[&str]) -> ValidationResult<Self> {
        let mut rule = Self::new(table, arguments.first().copied());
        rule.target
            .parse_conditions(arguments.get(1..).unwrap_or_default())?;
        Ok(rule)
    }
}

impl From<Exists> for Rule {
    fn from(rule: Exists) -> Self {
        Rule::new(Kind::Exists(rule))
    }
}
