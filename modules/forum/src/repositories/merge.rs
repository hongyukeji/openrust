use openrust::{
    database::{
        DatabaseResult, Value,
        query::{Builder, Expression, Values},
    },
    http::HttpError,
    support::facades::Db,
};

pub(crate) async fn redirect(id: i64) -> DatabaseResult<Option<(i64, i64)>> {
    Db::table("forum_topics")?
        .use_write_connection()
        .where_null("deleted_at")
        .r#where("id", "=", id)
        .r#where("state", "=", "merged")
        .select(["merged_into", "merged_floor"])
        .first_row()
        .await?
        .map(|r| Ok((r.try_get("merged_into")?, r.try_get("merged_floor")?)))
        .transpose()
}

pub(crate) fn replies(id: i64) -> DatabaseResult<Builder<'static>> {
    Ok(Db::table("forum_replies")?.r#where("topic_id", "=", id))
}

// 楼层永久占号，隐藏也不能复用。按现有楼层索引取最大号，保留最后时间。
pub(crate) async fn last(id: i64) -> DatabaseResult<(i64, Value)> {
    let row = replies(id)?
        .select(["floor", "created_at"])
        .order_by_desc("floor")
        .lock_for_update()
        .first_row()
        .await?;
    match row {
        Some(r) => Ok((
            r.try_get("floor")?,
            r.try_get::<String>("created_at")?.into(),
        )),
        None => Ok((0, Value::Null)),
    }
}

pub(crate) async fn transfer(
    source: i64,
    target: i64,
    offset: i64,
    root: Values,
) -> Result<(), HttpError> {
    // offset 是服务端从目标最后楼层计算出的正整数。使用集合更新保留回复主键及隐藏状态。
    let plus = |field: &str| Expression::new(format!("{field} + {offset}"));
    let shifted = Values::new()
        .set("screening", Value::Null)
        .set("topic_id", target)
        .set("quoted_floor", plus("quoted_floor"))
        .set("floor", plus("floor"))
        .set("revision", Expression::new("revision + 1"));
    if let Err(e) = replies(source)?.update(shifted).await {
        if e.is_unique_violation() {
            return Err(openrust::abort(409).into());
        }
        return Err(e.into());
    }
    Db::table("forum_replies")?.insert(root).await?;
    super::marks::transfer(source, target).await?;
    super::reports::reports()?
        .r#where("topic_id", "=", source)
        .update(
            Values::new()
                .set("topic_id", target)
                .set("floor", plus("floor")),
        )
        .await?;
    // 如果来源以前也是合并目标，将其旧入口直接指向最终主题，防止重定向链。
    Db::table("forum_topics")?
        .r#where("merged_into", "=", source)
        .update(
            Values::new()
                .set("merged_into", target)
                .set("merged_floor", plus("merged_floor")),
        )
        .await?;
    Ok(())
}
