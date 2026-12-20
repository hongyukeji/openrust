use crate::repositories::comments::{self, Comment, Outcome};
use openrust::{
    database::query::{Builder, Values},
    http::HttpError,
    support::Str,
};
use openrust_admin::ActionInput;
use serde_json::{Value, json};

const PER_PAGE: u64 = 30;

pub(crate) async fn locate(article: i64, id: i64) -> Result<u64, HttpError> {
    let offset = comments::position(article, id)
        .await?
        .ok_or(HttpError::NotFound)?;
    Ok(offset / PER_PAGE + 1)
}

pub(crate) async fn page(article: i64, page: u64, user: Option<i64>) -> Result<Value, HttpError> {
    let (count, rows) = comments::page(article, (page - 1) * PER_PAGE, PER_PAGE).await?;
    let mut items = Vec::new();
    for row in rows {
        let path = row.try_get::<String>("thread_path")?;
        let author = row.try_get::<i64>("author_id")?;
        items.push(
            json!({"id":row.try_get::<i64>("id")?,"parent":row.try_get::<Option<i64>>("parent_id")?,
            "depth":path.len().saturating_sub(16)/16,"replyable":path.len()<256,"reportable":user.is_some_and(|reader|reader!=author),
            "body":row.try_get::<String>("content")?,"time":row.try_get::<String>("created_at")?}),
        );
    }
    Ok(
        json!({"count":count,"items":items,"previous":page-1,"next":if count>page*PER_PAGE{page+1}else{0}}),
    )
}

fn result(state: Outcome) -> Result<(), HttpError> {
    match state {
        Outcome::Saved => Ok(()),
        Outcome::Missing => Err(HttpError::NotFound),
        Outcome::Conflict => Err(openrust::abort(409).into()),
        Outcome::TooDeep => Err(openrust::abort(422).into()),
    }
}

pub(crate) async fn post(
    article: i64,
    user: i64,
    parent: Option<i64>,
    text: &str,
    key: &str,
) -> Result<(), HttpError> {
    let body = text.trim();
    if body.is_empty()
        || body.chars().count() > 4000
        || body.contains('\0')
        || key.len() != 32
        || !key.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        return Err(openrust::abort(422).into());
    }
    result(
        comments::post(Comment {
            article,
            author: user,
            parent,
            body,
            key: &key.to_ascii_lowercase(),
        })
        .await?,
    )
}

pub(crate) async fn reply(query: Builder<'static>, input: ActionInput) -> Result<(), HttpError> {
    let row = query
        .select(["article_id"])
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?;
    let text = input.values["body"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.contains('\0'))
        .ok_or_else(|| openrust::abort(422))?;
    result(
        comments::append(Comment {
            article: row.try_get("article_id")?,
            author: input.actor.as_i64().ok_or_else(|| openrust::abort(403))?,
            parent: Some(input.id),
            body: text,
            key: &Str::random(32).to_ascii_lowercase(),
        })
        .await?,
    )
}

pub(crate) async fn moderate(
    mut query: Builder<'static>,
    input: ActionInput,
    from: &str,
    to: &str,
) -> Result<(), HttpError> {
    let row = query
        .clone_query()
        .select([
            "article_id",
            "thread_path",
            "hidden_parents",
            "author_id",
            "parent_id",
        ])
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?;
    if from == "pending" && input.actor.as_i64() == Some(row.try_get::<i64>("author_id")?) {
        return Err(openrust::abort(403).into());
    }
    if from == "pending" && to == "visible" && row.try_get::<i64>("hidden_parents")? != 0 {
        return Err(openrust::abort(409).into());
    }
    let mut changes = Values::new().set("state", to);
    if to == "rejected" {
        let reason = input.values["reason"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| openrust::abort(422))?;
        changes = changes.set("reason", reason);
    }
    if query.r#where("state", "=", from).update(changes).await? != 1 {
        return Err(openrust::abort(409).into());
    }
    if from == "pending" && to == "visible" {
        super::inbox::approved(input.id, &row).await?;
    }
    if matches!(from, "visible" | "hidden") {
        comments::descendants(
            row.try_get("article_id")?,
            &row.try_get::<String>("thread_path")?,
            to == "hidden",
        )
        .await?;
    }
    Ok(())
}
