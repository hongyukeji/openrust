use std::{fmt, sync::Arc};

use minijinja::{
    Error, ErrorKind, State, Value,
    value::{Kwargs, Object, ObjectRepr, ValueKind, from_args},
};

use crate::view::{AttributeValue, Attributes, Html};

use super::{helper_error, safe, template_error};

pub(super) fn attributes(value: Option<Value>) -> Result<Value, Error> {
    let mut attributes = Attributes::new();
    if let Some(value) = value {
        if value.downcast_object_ref::<TemplateAttributes>().is_some() {
            return Ok(value);
        }
        if !value.is_none() && !value.is_undefined() {
            insert_map(&mut attributes, &value)?;
        }
    }
    Ok(Value::from_object(TemplateAttributes(attributes)))
}

#[derive(Debug)]
pub(super) struct TemplateAttributes(Attributes);

impl fmt::Display for TemplateAttributes {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, formatter)
    }
}

impl Object for TemplateAttributes {
    fn repr(self: &Arc<Self>) -> ObjectRepr {
        ObjectRepr::Plain
    }

    fn is_true(self: &Arc<Self>) -> bool {
        !self.0.is_empty()
    }

    fn render(self: &Arc<Self>, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self.as_ref(), formatter)
    }

    fn call_method(
        self: &Arc<Self>,
        _: &State<'_, '_>,
        method: &str,
        args: &[Value],
    ) -> Result<Value, Error> {
        let attributes = match method {
            "merge" => {
                let (map, kwargs): (Option<Value>, Kwargs) = from_args(args)?;
                let mut defaults = Attributes::new();
                if let Some(map) = map {
                    insert_map(&mut defaults, &map)?;
                }
                for name in kwargs.args() {
                    insert(&mut defaults, name, &kwargs.get::<Value>(name)?)?;
                }
                self.0.merge(defaults)
            }
            "only" | "except" => {
                let names = super::string_arguments(args)?;
                let names: Vec<_> = names.iter().map(String::as_str).collect();
                if method == "only" {
                    self.0.only(&names)
                } else {
                    self.0.except(&names)
                }
            }
            "has" => {
                let (name,): (&str,) = from_args(args)?;
                return Ok(Value::from(self.0.has(name)));
            }
            "get" => {
                let (name,): (&str,) = from_args(args)?;
                return Ok(match self.0.get(name) {
                    Some(AttributeValue::Text(value)) => Value::from(value.as_str()),
                    Some(AttributeValue::Html(html)) => safe(html.as_str()),
                    Some(AttributeValue::Flag(value)) => Value::from(*value),
                    None => Value::from(()),
                });
            }
            _ => return Err(Error::from(ErrorKind::UnknownMethod)),
        };
        Ok(Value::from_object(Self(attributes)))
    }
}

fn insert_map(attributes: &mut Attributes, map: &Value) -> Result<(), Error> {
    if map.kind() != ValueKind::Map {
        return Err(template_error("HTML 属性需要名称到值的映射。"));
    }
    for key in map.try_iter()? {
        let name = key
            .as_str()
            .ok_or_else(|| template_error("HTML 属性名必须是字符串。"))?;
        insert(attributes, name, &map.get_item(&key)?)?;
    }
    Ok(())
}

fn insert(attributes: &mut Attributes, name: &str, value: &Value) -> Result<(), Error> {
    let attribute = match value.kind() {
        ValueKind::Undefined | ValueKind::None => AttributeValue::Flag(false),
        ValueKind::Bool => AttributeValue::Flag(value.is_true()),
        ValueKind::String if value.is_safe() => AttributeValue::Html(Html::raw(value.to_string())),
        ValueKind::Seq | ValueKind::Map if name == "class" => AttributeValue::Text(classes(value)?),
        ValueKind::String | ValueKind::Number => AttributeValue::Text(value.to_string()),
        kind => {
            return Err(template_error(format!(
                "属性 {name:?} 不接受 {kind} 类型。"
            )));
        }
    };
    attributes.insert(name, attribute).map_err(helper_error)
}

fn classes(value: &Value) -> Result<String, Error> {
    let mut classes = Vec::new();
    if value.kind() == ValueKind::Map {
        push_conditional(value, &mut classes)?;
    } else {
        for item in value.try_iter()? {
            match item.kind() {
                ValueKind::Map => push_conditional(&item, &mut classes)?,
                ValueKind::Undefined | ValueKind::None => {}
                ValueKind::Bool if !item.is_true() => {}
                ValueKind::String | ValueKind::Number => classes.push(item.to_string()),
                kind => return Err(template_error(format!("无法将 {kind} 用作 CSS 类名。"))),
            }
        }
    }
    Ok(classes.join(" "))
}

fn push_conditional(map: &Value, classes: &mut Vec<String>) -> Result<(), Error> {
    for key in map.try_iter()? {
        if map.get_item(&key)?.is_true() {
            classes.push(key.to_string());
        }
    }
    Ok(())
}
