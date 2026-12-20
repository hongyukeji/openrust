use openrust::{http::HttpError, support::facades::Lang, time::Timestamp};
use openrust_admin::Block;
use serde_json::{Value, json};

pub(super) struct Vacancy<'a> {
    location: &'a str,
    pub opens: Timestamp,
    pub closes: Timestamp,
}

impl<'a> Vacancy<'a> {
    // 仅显式选择招聘版式时读取这三个属性。名称相同的普通字段保持私有。
    pub fn read(snapshot: &'a Value) -> Result<Option<Self>, HttpError> {
        if snapshot["page_layout"] != "job" {
            return Ok(None);
        }
        let fields = snapshot["attributes"]
            .as_array()
            .ok_or_else(|| openrust::abort(409))?;
        let field = |name: &str| {
            fields
                .iter()
                .find(|f| f["handle"] == name)
                .and_then(|field| field["field_value"].as_str())
                .ok_or_else(|| super::invalid("entries", "attributes", "job"))
        };
        let location = field("location")?.trim();
        if location.is_empty()
            || location.chars().count() > 160
            || location.chars().any(char::is_control)
        {
            return Err(super::invalid("entries", "attributes", "location"));
        }
        let date = |name: &str| -> Result<Timestamp, HttpError> {
            let value = field(name)?;
            value
                .parse::<Timestamp>()
                .ok()
                .filter(|t| value.len() == 20 && t.to_string() == value)
                .ok_or_else(|| super::invalid("entries", "attributes", "datetime"))
        };
        let opens = date("opens_at")?;
        let closes = date("closes_at")?;
        if opens >= closes {
            return Err(super::invalid("entries", "attributes", "window"));
        }
        Ok(Some(Self {
            location,
            opens,
            closes,
        }))
    }

    pub fn public(&self) -> Value {
        json!({"location":self.location,"opens_at":self.opens.to_string(),"closes_at":self.closes.to_string()})
    }

    pub fn preview(&self) -> Result<Block, HttpError> {
        let label = |key: &str| {
            Lang::get(
                &format!("cms::admin.entries.job.{key}"),
                &Default::default(),
                None,
            )
        };
        Ok(Block::Details {
            title: label("title")?,
            items: vec![
                (label("location")?, self.location.to_owned()),
                (label("opens_at")?, self.opens.to_string()),
                (label("closes_at")?, self.closes.to_string()),
            ],
        })
    }
}
