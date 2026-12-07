use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
    sync::Arc,
};

use crate::{
    Result, contracts::container::Container as _, database::query::Vector, http::HttpFuture,
    support::facades::current_container,
};

use super::{__Declared, __Schema, Document, Index, Searchable, engine};

pub(crate) const EMBEDDING_COLUMN: &str = "embedding";
const BATCH: usize = 100;
pub(crate) const FUSED: u64 = 1000;

pub(crate) fn fuse(
    schema: __Schema,
    text: &[crate::database::Value],
    meaning: &[crate::database::Value],
    text_weight: f64,
    semantic_weight: f64,
) -> crate::database::DatabaseResult<Vec<crate::database::Value>> {
    let mut ranked = HashMap::new();
    let scale = text_weight.max(semantic_weight);
    for (keys, weight) in [
        (text, text_weight / scale),
        (meaning, semantic_weight / scale),
    ] {
        let mut seen = HashSet::new();
        for key in keys {
            let json = (schema.key_json)(key.clone())?;
            let identity = json.to_string();
            if seen.insert(identity.clone()) {
                let entry = ranked
                    .entry(identity)
                    .or_insert_with(|| (key.clone(), json, 0.0));
                entry.2 += weight / (60.0 + seen.len() as f64);
            }
        }
    }
    let mut keys = ranked.into_values().collect::<Vec<_>>();
    keys.sort_by(|(_, left, left_score), (_, right, right_score)| {
        right_score
            .total_cmp(left_score)
            .then_with(|| compare_key(right, left))
    });
    Ok(keys
        .into_iter()
        .take(FUSED as usize)
        .map(|(key, _, _)| key)
        .collect())
}

fn compare_key(left: &serde_json::Value, right: &serde_json::Value) -> Ordering {
    match (left, right) {
        (serde_json::Value::Number(left), serde_json::Value::Number(right)) => {
            let integer = |value: &serde_json::Number| {
                value
                    .as_i64()
                    .map(i128::from)
                    .or_else(|| value.as_u64().map(i128::from))
            };
            integer(left).cmp(&integer(right))
        }
        (serde_json::Value::String(left), serde_json::Value::String(right)) => left.cmp(right),
        _ => left.to_string().cmp(&right.to_string()),
    }
}

pub(super) type Embedder =
    Arc<dyn Fn(Vec<String>) -> HttpFuture<'static, Result<Vec<Vector>>> + Send + Sync>;

pub(crate) async fn embed(
    index: &Index,
    dimensions: u32,
    texts: Vec<String>,
) -> Result<Vec<Vector>> {
    let embedder = current_container()
        .and_then(|container| container.make::<engine::Runtime>().ok())
        .and_then(|runtime| runtime.embedder())
        .ok_or_else(|| {
            crate::fail(format!(
                "模型 `{}` 需要通过 services.search().embed_with 注册嵌入函数",
                index.model
            ))
        })?;
    let mut result = Vec::with_capacity(texts.len());
    for batch in texts.chunks(BATCH) {
        let vectors = embedder(batch.to_vec()).await.map_err(|error| {
            error.context(format!(
                "为模型 `{}` 生成 {} 个搜索向量",
                index.model,
                batch.len()
            ))
        })?;
        if vectors.len() != batch.len() {
            return Err(crate::fail(format!(
                "模型 `{}` 的嵌入函数必须按输入顺序返回 {} 个向量，实际返回 {} 个",
                index.model,
                batch.len(),
                vectors.len()
            )));
        }
        for vector in &vectors {
            if vector.len() != dimensions as usize || vector.iter().any(|value| !value.is_finite())
            {
                return Err(crate::fail(format!(
                    "模型 `{}` 的嵌入函数必须返回 {dimensions} 维有限向量",
                    index.model
                )));
            }
        }
        result.extend(vectors);
    }
    Ok(result)
}

pub(super) async fn documents<M: Searchable + __Declared>(
    index: &Index,
    models: &[M],
) -> Result<Vec<Document>> {
    let mut documents = models.iter().map(M::__document).collect::<Vec<_>>();
    let Some(dimensions) = index.dimensions else {
        return Ok(documents);
    };
    let embeddings = vectors(index, dimensions, models, &documents).await?;
    for (document, embedding) in documents.iter_mut().zip(embeddings) {
        if let Some(embedding) = embedding {
            document
                .fields
                .insert(EMBEDDING_COLUMN.into(), serde_json::to_value(embedding)?);
        }
    }
    Ok(documents)
}

pub(super) async fn vectors<M: Searchable>(
    index: &Index,
    dimensions: u32,
    models: &[M],
    documents: &[Document],
) -> Result<Vec<Option<Vector>>> {
    let mut texts = Vec::new();
    let mut positions = Vec::new();
    for (position, (model, document)) in models.iter().zip(documents).enumerate() {
        let text = model.embedding_input().unwrap_or_else(|| {
            document_text(
                document,
                index.fields.iter().filter(|field| field.text.is_some()),
            )
        });
        if !text.trim().is_empty() {
            texts.push(text);
            positions.push(position);
        }
    }
    let mut result = vec![None; models.len()];
    if !texts.is_empty() {
        for (position, vector) in positions
            .into_iter()
            .zip(embed(index, dimensions, texts).await?)
        {
            result[position] = Some(vector);
        }
    }
    Ok(result)
}

pub(super) fn document_text<'a>(
    document: &Document,
    fields: impl IntoIterator<Item = &'a super::Field>,
) -> String {
    fields
        .into_iter()
        .filter_map(|field| {
            document
                .fields
                .get(field.name)
                .and_then(serde_json::Value::as_str)
        })
        .filter(|text| !text.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

pub(crate) fn require_vector_connection(
    connection: &crate::database::Connection,
) -> crate::database::DatabaseResult<()> {
    if connection.is_postgres() || connection.is_mariadb() {
        Ok(())
    } else {
        Err(crate::database::DatabaseError::UnsupportedOperation(
            "数据库向量搜索需要 PostgreSQL（pgvector）或 MariaDB",
        ))
    }
}
