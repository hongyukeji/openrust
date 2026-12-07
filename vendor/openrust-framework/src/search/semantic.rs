use std::sync::Arc;

use crate::{
    Result, contracts::container::Container as _, database::query::Vector, http::HttpFuture,
    support::facades::current_container,
};

use super::{__Declared, Document, Index, Searchable, engine};

pub(crate) const EMBEDDING_COLUMN: &str = "embedding";
const BATCH: usize = 100;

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
    let mut texts = Vec::new();
    let mut positions = Vec::new();
    for (position, (model, document)) in models.iter().zip(&documents).enumerate() {
        let text = model.embedding_input().unwrap_or_else(|| {
            index
                .fields
                .iter()
                .filter(|field| field.text.is_some())
                .filter_map(|field| {
                    document
                        .fields
                        .get(field.name)
                        .and_then(serde_json::Value::as_str)
                })
                .filter(|text| !text.trim().is_empty())
                .collect::<Vec<_>>()
                .join("\n\n")
        });
        if !text.trim().is_empty() {
            texts.push(text);
            positions.push(position);
        }
    }
    if !texts.is_empty() {
        for (position, vector) in positions
            .into_iter()
            .zip(embed(index, dimensions, texts).await?)
        {
            documents[position]
                .fields
                .insert(EMBEDDING_COLUMN.into(), serde_json::to_value(vector)?);
        }
    }
    Ok(documents)
}
