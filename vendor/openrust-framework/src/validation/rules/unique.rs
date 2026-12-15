use std::sync::Arc;

use serde::{Serialize, de::DeserializeOwned};

use crate::{
    database::{
        DatabaseError, Value,
        eloquent::{Column, Model, ModelState},
        query::Conditions,
    },
    http::Request,
    routing::RouteModel,
    validation::{
        Rule, ValidationError, ValidationResult,
        current_password::UserResolver,
        database_request::{RouteKey, missing_request, request_error, route_key},
        path,
        rule::Kind,
    },
};

use super::database_rule::{DatabaseRule, database_conditions};

/// Verify that a value is unique in a database table.
#[derive(Clone)]
pub struct Unique {
    pub(in crate::validation) target: DatabaseRule,
    pub(in crate::validation) exclusion: Option<Exclusion>,
    pub(in crate::validation) exclusion_column: Option<String>,
}

#[derive(Clone)]
pub(in crate::validation) enum Exclusion {
    Value(String, Value),
    Invalid(Arc<DatabaseError>),
    Input(String, String),
    User,
    Route(String, RouteKey),
}

pub(in crate::validation) enum RequestExclusion {
    User(String, String),
    Model(&'static str, Value),
}

impl Unique {
    pub fn new(table: &str, column: Option<&str>) -> Self {
        Self {
            target: DatabaseRule::new(table, column),
            exclusion: None,
            exclusion_column: None,
        }
    }

    /// 查询默认数据库连接上的表或 Schema 限定表。
    pub fn for_table(table: &str, column: &str) -> Self {
        Self {
            target: DatabaseRule::literal_table(table, column),
            exclusion: None,
            exclusion_column: None,
        }
    }

    pub fn from_model(model: &impl Model, column: Option<&str>) -> Self {
        Self {
            target: DatabaseRule::model(model, column),
            exclusion: None,
            exclusion_column: None,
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
        let mut rule = Self::for_table(table, column);
        rule.target = rule.target.typed::<T>();
        rule
    }

    /// 使用指定标识排除一行，空值表示不排除任何行。
    pub fn ignore<T: TryInto<Value>>(mut self, id: T) -> Self
    where
        T::Error: Into<DatabaseError>,
    {
        self.exclusion = match id.try_into() {
            Ok(Value::Null) => None,
            Ok(id) => Some(Exclusion::Value("id".into(), id)),
            Err(error) => Some(Exclusion::Invalid(Arc::new(error.into()))),
        };
        self
    }

    pub fn ignore_model(self, model: &impl Model, column: Option<&str>) -> Self {
        let column = column.unwrap_or_else(|| model.get_key_name());
        self.ignore(model.get_attribute(column).cloned().unwrap_or(Value::Null))
            .ignore_column(column)
    }

    /// 用当前请求的认证标识排除一行。访客照常检查所有行。
    pub fn ignore_user(mut self) -> Self {
        self.exclusion = Some(Exclusion::User);
        self
    }

    /// 按同一路由绑定解析模型，以模型主键排除一行。
    pub fn ignore_route<M: Model + RouteModel>(mut self, parameter: impl Into<String>) -> Self {
        self.exclusion = Some(Exclusion::Route(parameter.into(), route_key::<M>));
        self
    }

    #[doc(hidden)]
    pub fn ignore_route_of<M: Model + RouteModel, C>(
        self,
        _: Column<M, C>,
        parameter: impl Into<String>,
    ) -> Self {
        self.ignore_route::<M>(parameter)
    }

    /// 指定排除行时使用的列，保留标识值。
    pub fn ignore_column(mut self, column: impl Into<String>) -> Self {
        self.exclusion_column = Some(column.into());
        self
    }

    pub(in crate::validation) async fn resolve_exclusion(
        &self,
        request: Option<&mut Request>,
        user_resolver: Option<&UserResolver>,
    ) -> ValidationResult<Option<RequestExclusion>> {
        match &self.exclusion {
            Some(Exclusion::User) => {
                if let Some(request) = request {
                    let Some((id, column)) = crate::auth::user_id(request)
                        .await
                        .map_err(|error| request_error(error.into()))?
                    else {
                        return Ok(None);
                    };
                    let id = match id {
                        serde_json::Value::String(id) => id,
                        serde_json::Value::Number(id) => id.to_string(),
                        _ => {
                            return Err(request_error(
                                crate::auth::AuthError::InvalidIdentity.into(),
                            ));
                        }
                    };
                    return Ok(Some(RequestExclusion::User(column, id)));
                }
                let user = user_resolver.ok_or_else(|| missing_request("unique"))?(None)?;
                Ok(user.map(|user| {
                    RequestExclusion::User(
                        user.get_auth_identifier_name().to_owned(),
                        user.get_auth_identifier().to_string(),
                    )
                }))
            }
            Some(Exclusion::Route(parameter, resolve)) => {
                let request = request.ok_or_else(|| missing_request("unique"))?;
                let (column, id) = resolve(request, parameter).await.map_err(request_error)?;
                Ok(Some(RequestExclusion::Model(column, id)))
            }
            _ => Ok(None),
        }
    }

    database_conditions!();

    pub(in crate::validation) fn parse(table: &str, arguments: &[&str]) -> ValidationResult<Self> {
        let mut rule = Self::new(table, arguments.first().copied());
        if let Some(id) = arguments
            .get(1)
            .filter(|id| !id.eq_ignore_ascii_case("null"))
        {
            let column = arguments
                .get(2)
                .copied()
                .filter(|column| !column.is_empty())
                .unwrap_or("id");
            if let Some((_, remainder)) = id.split_once('[')
                && let Some((attribute, _)) = remainder.rsplit_once(']')
                && !attribute.contains('\n')
            {
                if attribute.is_empty()
                    || path::parse(attribute)?
                        .iter()
                        .any(|segment| matches!(segment, path::Segment::Any))
                {
                    return Err(ValidationError::InvalidRule);
                }
                rule.exclusion = Some(Exclusion::Input(column.to_owned(), attribute.to_owned()));
            } else if let Some(id) = prepare_id(id) {
                rule = rule.ignore(id).ignore_column(column);
            }
        }
        rule.target
            .parse_conditions(arguments.get(3..).unwrap_or_default())?;
        Ok(rule)
    }
}

impl From<Unique> for Rule {
    fn from(rule: Unique) -> Self {
        Rule::new(Kind::Unique(rule))
    }
}

/// Normalize a string-rule ID using integer and backslash handling.
pub(in crate::validation) fn prepare_id(id: &str) -> Option<Value> {
    if id.eq_ignore_ascii_case("null") {
        return None;
    }
    let number = id.trim_matches(|character: char| character.is_ascii_whitespace());
    let digits = number.strip_prefix(['+', '-']).unwrap_or(number);
    if !(digits.len() > 1 && digits.starts_with('0'))
        && let Ok(number) = number.parse::<i64>()
    {
        return Some(Value::Text(number.to_string()));
    }

    let mut chars = id.chars();
    let mut unescaped = String::with_capacity(id.len());
    while let Some(character) = chars.next() {
        if character == '\\' {
            unescaped.extend(
                chars
                    .next()
                    .map(|escaped| if escaped == '0' { '\0' } else { escaped }),
            );
        } else {
            unescaped.push(character);
        }
    }
    (unescaped != "NULL").then_some(Value::Text(unescaped))
}
