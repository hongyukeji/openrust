use crate::repositories::{comments, reports};
use openrust::{
    database::query::{Builder, Values},
    http::HttpError,
};
use openrust_admin::ActionInput;

fn text(value: &str) -> Result<&str, HttpError> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > 500 || value.contains('\0') {
        return Err(openrust::abort(422).into());
    }
    Ok(value)
}

pub(crate) async fn report(
    article: i64,
    comment: i64,
    reader: i64,
    reason: &str,
) -> Result<(), HttpError> {
    if !reports::submit(article, comment, reader, text(reason)?).await? {
        return Err(HttpError::NotFound);
    }
    Ok(())
}

// 处置和评论分支可见性必须同事务提交。多人的举报可分别结案，但不会重复隐藏同一分支。
pub(crate) async fn resolve(
    mut query: Builder<'static>,
    input: ActionInput,
    uphold: bool,
) -> Result<(), HttpError> {
    let decision = text(
        input.values["decision"]
            .as_str()
            .ok_or_else(|| openrust::abort(422))?,
    )?;
    let actor = input.actor.as_i64().ok_or_else(|| openrust::abort(403))?;
    let report = query
        .clone_query()
        .select(["comment_id", "article_id"])
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?;
    let id = report.try_get::<i64>("comment_id")?;
    let article = report.try_get::<i64>("article_id")?;
    if uphold {
        let current = comments::all()?
            .r#where("id", "=", id)
            .r#where("article_id", "=", article)
            .select(["state", "thread_path"])
            .lock_for_update()
            .first_row()
            .await?
            .ok_or(HttpError::NotFound)?;
        match current.try_get::<String>("state")?.as_str() {
            "visible" => {
                if comments::all()?
                    .r#where("id", "=", id)
                    .r#where("state", "=", "visible")
                    .increment_with(
                        "revision",
                        1_i64,
                        openrust::database::query::Record::from([(
                            "state".into(),
                            "hidden".into(),
                        )]),
                    )
                    .await?
                    != 1
                {
                    return Err(openrust::abort(409).into());
                }
                comments::descendants(article, &current.try_get::<String>("thread_path")?, true)
                    .await?;
            }
            "hidden" => {}
            _ => return Err(openrust::abort(409).into()),
        }
    }
    if query
        .r#where("state", "=", "pending")
        .update(
            Values::new()
                .set("decision", decision)
                .set("reviewer_id", actor)
                .set("state", if uphold { "upheld" } else { "dismissed" })
                .set("resolved_at", openrust::now().timestamp().to_string()),
        )
        .await?
        != 1
    {
        return Err(openrust::abort(409).into());
    }
    Ok(())
}
