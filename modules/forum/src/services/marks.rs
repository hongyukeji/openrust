use crate::repositories::{marks, replies};
use openrust::http::HttpError;
use serde_json::{Value, json};

pub(crate) async fn change(
    topic: i64,
    user: i64,
    kind: &str,
    enable: bool,
) -> Result<(), HttpError> {
    super::write(async |tx| {
        let row = replies::lock(tx, topic).await?.ok_or(HttpError::NotFound)?;
        if !matches!(row.try_get::<String>("state")?.as_str(), "open" | "locked") {
            return Err(HttpError::NotFound);
        }
        let board = row
            .try_get::<Option<i64>>("board_id")?
            .ok_or(HttpError::NotFound)?;
        super::directory::path(board, true, true).await?;
        super::sanctions::participate(board, user, true).await?;
        marks::change(topic, user, kind, enable).await?;
        Ok(())
    })
    .await
}

pub(crate) async fn page(user: i64, kind: &str, before: i64) -> Result<Value, HttpError> {
    let mut rows = marks::page(user, kind, before).await?;
    let next = if rows.len() > 20 {
        rows.truncate(20);
        rows[19].try_get::<i64>("id")?
    } else {
        0
    };
    let mut ids = Vec::new();
    for row in rows {
        ids.push(row.try_get::<i64>("topic_id")?)
    }
    let mut titles = marks::titles(user, ids.iter().copied().map(Into::into).collect()).await?;
    let items = ids
        .into_iter()
        .filter_map(|id| {
            titles
                .remove(&id)
                .map(|title| json!({"id":id,"title":title}))
        })
        .collect::<Vec<_>>();
    let labels = super::directory::labels()?;
    let heading = &labels[if kind == "follow" {
        "following"
    } else {
        "bookmarks"
    }];
    Ok(
        json!({"heading":heading,"labels":labels,"trail":[],"locked":false,"topics":items,"next":next,"empty":items.is_empty()}),
    )
}
