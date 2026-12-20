use crate::{
    admin::{FILES, Replies, TopicResource},
    repositories::{directory, merge},
};
use openrust::{
    database::Row,
    http::{HttpError, Response},
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(super) fn links(files: Option<&BTreeMap<i64, String>>) -> Vec<Value> {
    files
        .into_iter()
        .flatten()
        .map(|(id, name)| json!({"id":id,"name":name}))
        .collect()
}

// 合并时原主题成为楼层。系统请求号由合并事务写入，用户请求号不允许 @。
// 保留原主题上的媒体引用，访问权限始终取当前楼层，连续合并无需复制引用。
fn source(row: &Row) -> Result<Option<i64>, HttpError> {
    Ok(row
        .try_get::<String>("request_id")?
        .strip_prefix("@merge-")
        .and_then(|v| v.parse().ok()))
}

pub(super) async fn for_page(rows: &[Row]) -> Result<Vec<Vec<Value>>, HttpError> {
    let mut topics = vec![];
    let mut replies = vec![];
    for row in rows {
        let owner = row.try_get::<i64>("author_id")?;
        match source(row)? {
            Some(id) => topics.push((id, owner)),
            None => replies.push((row.try_get("id")?, owner)),
        }
    }
    let roots = FILES.linked_files::<TopicResource>(&topics).await?;
    let posts = FILES.linked_files::<Replies>(&replies).await?;
    rows.iter()
        .map(|row| {
            Ok(links(match source(row)? {
                Some(id) => roots.get(&id),
                None => posts.get(&row.try_get::<i64>("id")?),
            }))
        })
        .collect()
}

pub(crate) async fn download(
    topic: i64,
    reader: Option<i64>,
    floor: i64,
    file: i64,
) -> Result<Response, HttpError> {
    let member = reader.is_some();
    let root = directory::topic(topic, member)
        .await?
        .ok_or(HttpError::NotFound)?;
    super::directory::path(root.try_get("board_id")?, member, false).await?;
    super::sanctions::read(root.try_get("board_id")?, reader).await?;
    if floor == 0 {
        return FILES
            .download_linked::<TopicResource>(topic, root.try_get("author_id")?, file)
            .await;
    }
    let row = merge::replies(topic)?
        .use_write_connection()
        .r#where("floor", "=", floor)
        .r#where("state", "=", "visible")
        .select(["id", "author_id", "request_id"])
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?;
    let owner = row.try_get("author_id")?;
    match source(&row)? {
        Some(id) => {
            FILES
                .download_linked::<TopicResource>(id, owner, file)
                .await
        }
        None => {
            FILES
                .download_linked::<Replies>(row.try_get("id")?, owner, file)
                .await
        }
    }
}
