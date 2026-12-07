use std::any::type_name;

use openrust::search;
use serde_json::{Value as Json, json};

use super::field_name;
use crate::{Error, Result, Searchable};

pub(super) enum Embedding {
    Application {
        attribute: String,
        dimensions: u32,
    },
    Native {
        attribute: String,
        generated: String,
    },
}

impl Embedding {
    pub(super) fn configured(settings: &Json) -> Result<Option<Self>> {
        let Some(embedding) = settings.get("embedding").filter(|value| !value.is_null()) else {
            return Ok(None);
        };
        let attribute = embedding["attribute"]
            .as_str()
            .ok_or_else(|| Error::InvalidConfiguration("Turbopuffer 嵌入需要 attribute".into()))?;
        field_name(attribute)?;
        if attribute == "id" {
            return Err(Error::InvalidConfiguration(
                "Turbopuffer 嵌入字段不能占用 id".into(),
            ));
        }
        let driver = embedding["driver"].as_str().unwrap_or("application");
        match driver {
            "application" => {
                let dimensions = validate_dimensions(&embedding["dimensions"])?;
                Ok(Some(Self::Application {
                    attribute: attribute.into(),
                    dimensions,
                }))
            }
            "turbopuffer" => {
                let schema = &settings["schema"][attribute];
                let embed = &schema["embed"];
                let generated = if schema["type"] != "string" {
                    None
                } else if embed.as_str().is_some_and(|model| !model.trim().is_empty()) {
                    Some(format!("embed_{attribute}"))
                } else if embed["model"]
                    .as_str()
                    .is_some_and(|model| !model.trim().is_empty())
                {
                    if let Some(dimensions) = embed.get("dimensions") {
                        validate_dimensions(dimensions)?;
                    }
                    match embed.get("attribute") {
                        Some(value) => value.as_str().map(str::to_owned),
                        None => Some(format!("embed_{attribute}")),
                    }
                } else {
                    None
                }
                .ok_or_else(|| {
                    Error::InvalidConfiguration(
                        "Turbopuffer 原生嵌入需要带 embed 设置的字符串字段".into(),
                    )
                })?;
                field_name(&generated)?;
                if generated == attribute || generated == "id" {
                    return Err(Error::InvalidConfiguration(
                        "Turbopuffer 原生向量字段与保留字段重名".into(),
                    ));
                }
                Ok(Some(Self::Native {
                    attribute: attribute.into(),
                    generated,
                }))
            }
            _ => Err(Error::InvalidConfiguration(format!(
                "未知的 Turbopuffer 嵌入驱动 {driver}"
            ))),
        }
    }

    pub(super) async fn rank<M: Searchable>(
        &self,
        query: &str,
        vector: Option<Json>,
    ) -> Result<Json> {
        match self {
            Self::Native { attribute, .. } => {
                if vector.is_some() {
                    return Err(Error::NotSupported(
                        "Turbopuffer 原生嵌入使用文本查询".into(),
                    ));
                }
                Ok(json!([attribute, "ANN", ["Embed", query]]))
            }
            Self::Application {
                attribute,
                dimensions,
            } => {
                let vector = match vector {
                    Some(vector) => serde_json::from_value::<Vec<f32>>(vector).map_err(|_| {
                        Error::InvalidConfiguration("Turbopuffer vector 必须为数值数组".into())
                    })?,
                    None => {
                        let mut vectors = search::embed_texts(
                            type_name::<M>(),
                            *dimensions,
                            vec![query.to_owned()],
                        )
                        .await?;
                        vectors.remove(0).into()
                    }
                };
                validate_vector(&vector, *dimensions)?;
                Ok(json!([attribute, "ANN", vector]))
            }
        }
    }
}

fn validate_dimensions(value: &Json) -> Result<u32> {
    value
        .as_u64()
        .and_then(|size| u32::try_from(size).ok())
        .filter(|size| *size > 0)
        .ok_or_else(|| Error::InvalidConfiguration("Turbopuffer 嵌入需要正整数 dimensions".into()))
}

pub(super) fn validate_vector(vector: &[f32], dimensions: u32) -> Result<()> {
    if vector.len() != dimensions as usize || vector.iter().any(|value| !value.is_finite()) {
        return Err(Error::InvalidConfiguration(format!(
            "Turbopuffer 需要 {dimensions} 维有限向量"
        )));
    }
    Ok(())
}
