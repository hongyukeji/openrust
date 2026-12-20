use crate::repositories::reactions;
use openrust::http::HttpError;
use serde_json::{Value, json};

pub(crate) async fn details(article: i64, reader: Option<i64>) -> Result<Value, HttpError> {
    let state = reactions::summary(article, reader).await?;
    Ok(
        json!({"likes":state.likes,"liked":state.liked,"saved":state.saved,"subscribed":state.subscribed,"member":reader.is_some()}),
    )
}

pub(crate) async fn update(
    article: i64,
    reader: i64,
    kind: &str,
    enabled: &str,
) -> Result<(), HttpError> {
    if !matches!(kind, "like" | "bookmark" | "subscribe") || !matches!(enabled, "0" | "1") {
        return Err(openrust::abort(422).into());
    }
    if !reactions::set(article, reader, kind, enabled == "1").await? {
        return Err(HttpError::NotFound);
    }
    Ok(())
}
