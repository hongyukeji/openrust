use std::any::type_name;

use openrust::search;
use serde::Deserialize;
use serde_json::{Map, Value as Json, json};

use super::field_name;
use crate::{Builder, Error, Result, Searchable};

#[derive(Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Driver {
    #[default]
    Application,
    Typesense,
}

#[derive(Deserialize)]
pub(super) struct Embedding {
    pub(super) attribute: String,
    #[serde(default)]
    driver: Driver,
    dimensions: Option<u32>,
}

impl Embedding {
    pub(super) fn configured(settings: &Json) -> Result<Option<Self>> {
        let Some(value) = settings.get("embedding").filter(|value| !value.is_null()) else {
            return Ok(None);
        };
        let embedding: Self = serde_json::from_value(value.clone()).map_err(|error| {
            Error::InvalidConfiguration(format!("Typesense 嵌入配置无效：{error}"))
        })?;
        field_name(&embedding.attribute)?;
        if !embedding.is_native() {
            embedding.application_dimensions()?;
        } else if embedding.dimensions == Some(0) {
            return Err(Error::InvalidConfiguration(
                "Typesense 嵌入维数必须大于零".into(),
            ));
        }
        Ok(Some(embedding))
    }

    pub(super) fn is_native(&self) -> bool {
        matches!(self.driver, Driver::Typesense)
    }

    pub(super) fn application_dimensions(&self) -> Result<u32> {
        self.dimensions
            .filter(|dimensions| *dimensions > 0)
            .ok_or_else(|| {
                Error::InvalidConfiguration("Typesense 应用嵌入需要正整数 dimensions".into())
            })
    }

    pub(super) fn prepare_field(&self, fields: &mut Vec<Json>) -> Result<()> {
        if let Some(field) = fields.iter().find(|field| field["name"] == self.attribute) {
            let correct = field["type"] == "float[]"
                && if self.is_native() {
                    field["embed"].is_object()
                } else {
                    field["num_dim"].as_u64() == self.dimensions.map(u64::from)
                };
            if correct {
                return Ok(());
            }
        } else if !self.is_native() {
            fields.push(json!({
                "name":self.attribute,"type":"float[]","num_dim":self.application_dimensions()?,"optional":true
            }));
            return Ok(());
        }
        Err(Error::InvalidConfiguration(format!(
            "Typesense 集合的嵌入字段 `{}` 与模型配置不匹配",
            self.attribute
        )))
    }

    pub(super) fn validate_vector(&self, vector: &[f32]) -> Result<()> {
        if vector.is_empty()
            || self
                .dimensions
                .is_some_and(|size| vector.len() != size as usize)
            || vector.iter().any(|value| !value.is_finite())
        {
            return Err(Error::InvalidConfiguration(format!(
                "Typesense 字段 `{}` 需要维数匹配的有限向量",
                self.attribute
            )));
        }
        Ok(())
    }

    pub(super) async fn apply_query<M: Searchable>(
        &self,
        builder: &Builder<M>,
        parameters: &mut Map<String, Json>,
        neighbors: u64,
    ) -> Result<()> {
        if parameters.contains_key("vector_query") {
            return Err(Error::InvalidConfiguration(
                "Typesense 语义与混合搜索不能同时设置 vector_query".into(),
            ));
        }
        let mut options = vec![format!("k: {neighbors}")];
        if let Some(similarity) = builder.minimum_similarity {
            if !(0.0..=1.0).contains(&similarity) {
                return Err(Error::InvalidConfiguration(
                    "Typesense 相似度须在 0 到 1 之间".into(),
                ));
            }
            options.push(format!("distance_threshold: {}", 1.0 - similarity));
        }
        let explicit = parameters.remove("vector");
        let native_query = self.is_native() && explicit.is_none();
        if let Some((text, semantic)) = builder.hybrid_search {
            let scale = text.max(semantic);
            let alpha = (semantic / scale) / (text / scale + semantic / scale);
            options.push(format!("alpha: {alpha}"));
            let query_by = parameters
                .get("query_by")
                .and_then(Json::as_str)
                .unwrap_or_default();
            let fields = comma_fields(query_by);
            if fields.iter().all(|field| *field == self.attribute) {
                return Err(Error::InvalidConfiguration(
                    "Typesense 混合查询需要关键词字段".into(),
                ));
            }
            if native_query {
                self.native_hybrid_parameters(
                    parameters,
                    fields.len(),
                    fields.contains(&self.attribute.as_str()),
                );
            }
        } else if native_query {
            parameters.insert("query_by".into(), json!(self.attribute));
            parameters.insert("prefix".into(), json!(false));
            parameters.remove("query_by_weights");
            for option in ["num_typos", "infix"] {
                if parameters
                    .get(option)
                    .and_then(Json::as_str)
                    .is_some_and(|value| value.contains(','))
                {
                    parameters.remove(option);
                }
            }
        } else {
            parameters.insert("q".into(), json!("*"));
        }
        let vector = if let Some(value) = explicit {
            serde_json::from_value::<Vec<f32>>(value).map_err(|_| {
                Error::InvalidConfiguration("Typesense vector 必须为数值数组".into())
            })?
        } else if native_query {
            Vec::new()
        } else {
            let mut vectors = search::embed_texts(
                type_name::<M>(),
                self.application_dimensions()?,
                vec![builder.query.clone()],
            )
            .await?;
            vectors.remove(0).into()
        };
        if !native_query {
            self.validate_vector(&vector)?;
        }
        let components = vector
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        parameters.insert(
            "vector_query".into(),
            json!(format!(
                "{}:([{components}], {})",
                self.attribute,
                options.join(", ")
            )),
        );
        append_field(parameters, "exclude_fields", &self.attribute);
        Ok(())
    }

    fn native_hybrid_parameters(
        &self,
        parameters: &mut Map<String, Json>,
        text_fields: usize,
        includes_embedding: bool,
    ) {
        if includes_embedding {
            return;
        }
        append_field(parameters, "query_by", &self.attribute);
        for (option, value) in [
            ("query_by_weights", "0"),
            ("num_typos", "0"),
            ("infix", "off"),
        ] {
            if let Some(Json::String(configured)) = parameters.get_mut(option)
                && !configured.is_empty()
                && (option == "query_by_weights" || configured.contains(','))
            {
                configured.push(',');
                configured.push_str(value);
            }
        }
        match parameters.get_mut("prefix") {
            Some(Json::String(prefix)) if prefix.contains(',') => prefix.push_str(",false"),
            Some(prefix) if *prefix == true || *prefix == "true" => {
                *prefix = json!(format!("{}false", "true,".repeat(text_fields)));
            }
            _ => {}
        }
    }
}

fn comma_fields(value: &str) -> Vec<&str> {
    value
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect()
}

fn append_field(parameters: &mut Map<String, Json>, option: &str, field: &str) {
    let mut fields = comma_fields(
        parameters
            .get(option)
            .and_then(Json::as_str)
            .unwrap_or_default(),
    );
    if !fields.contains(&field) {
        fields.push(field);
        parameters.insert(option.into(), json!(fields.join(",")));
    }
}
