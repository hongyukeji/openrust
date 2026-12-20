use super::revisions;
use crate::repositories::tags;
use openrust::{
    database::{
        Value as DbValue,
        query::{Builder, Values},
    },
    http::HttpError,
    pagination::{Cursor, CursorOptions},
    support::facades::Lang,
};
use openrust_admin::{ActionInput, Block};
use serde_json::Value;

pub(crate) async fn ensure_unused(id: i64) -> Result<(), HttpError> {
    if tags::links(id)?
        .lock_for_update()
        .first_row()
        .await?
        .is_some()
    {
        return Err(openrust::abort_with(409, "请先解除文章关联").into());
    }
    Ok(())
}
pub(crate) async fn validate(
    actor: &Value,
    id: Option<i64>,
    data: &Value,
) -> Result<(), HttpError> {
    if let Some(id) = id
        && data["status"] == "disabled"
    {
        ensure_unused(id).await?;
    }
    if let Some(slug) = data["slug"].as_str() {
        tags::check_slug(actor, id, slug).await?;
    }
    Ok(())
}

pub(crate) async fn references(
    actor: &Value,
    record: &Value,
    cursor: Option<Cursor>,
) -> Result<(Vec<Block>, Option<String>), HttpError> {
    let id = record["id"].as_i64().ok_or_else(|| openrust::abort(500))?;
    if let Some(token) = &cursor {
        let Ok(DbValue::Integer(n)) = token.parameter("id") else {
            return Err(openrust::abort(422).into());
        };
        if n <= 0
            || token
                != &Cursor::new([("id", DbValue::Integer(n))], true)
                    .map_err(|_| openrust::abort(422))?
        {
            return Err(openrust::abort(422).into());
        }
    }
    let mut links = tags::links(id)?.select(["article_id"]);
    let mut query = tags::articles(actor, "read")?.where_in_sub("id", &mut links)?;
    let title = Lang::get("blog::admin.tags.references", &Default::default(), None)?;
    let mut blocks = Vec::new();
    if cursor.is_none() {
        blocks.push(Block::Statistic {
            title: title.clone(),
            value: query.clone_query().count().await?.to_string(),
        });
    }
    let page = query
        .select(["id", "title"])
        .order_by_desc("id")
        .cursor_paginate_with(CursorOptions {
            per_page: Some(20),
            cursor: cursor.as_ref(),
            cursor_name: "block_cursor",
            ..Default::default()
        })
        .await?;
    let mut items = Vec::new();
    for row in page.items() {
        items.push((
            format!("#{}", row.try_get::<i64>("id")?),
            row.try_get::<String>("title")?,
        ));
    }
    if !items.is_empty() {
        blocks.push(Block::Details { title, items });
    }
    Ok((blocks, page.next_cursor()))
}

pub(crate) async fn merge(query: Builder<'static>, input: ActionInput) -> Result<(), HttpError> {
    let number = |key: &str| {
        input.values[key]
            .as_i64()
            .filter(|v| *v > 0)
            .ok_or_else(|| openrust::abort(422))
    };
    let target = number("target_id")?;
    if target == input.id {
        return Err(openrust::abort(422).into());
    }
    tags::target(&input.actor, target, number("target_revision")?).await?;
    // 来源已由动作管线锁定。每轮移走前 100 个引用，任一篇不可写时整批回滚。
    loop {
        let rows = tags::links(input.id)?
            .select(["article_id"])
            .order_by("article_id")
            .limit(100)
            .lock_for_update()
            .get_rows()
            .await?;
        if rows.is_empty() {
            break;
        }
        for row in rows {
            let article = row.try_get::<i64>("article_id")?;
            tags::move_link(&input.actor, article, input.id, target).await?;
            revisions::ensure_editable(article).await?;
            revisions::capture(article, &input.actor, None).await?;
        }
    }
    if query
        .r#where("status", "=", "active")
        .update(Values::new().set("status", "disabled"))
        .await?
        != 1
    {
        return Err(openrust::abort(409).into());
    }
    Ok(())
}
