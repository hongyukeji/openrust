use openrust::{
    database::query::{Builder, Values},
    http::HttpError,
    support::facades::Db,
};
use openrust_admin::organization::permitted_owners;
use serde_json::Value;

fn owner(actor: &Value) -> Result<i64, HttpError> {
    Ok(actor.as_i64().ok_or_else(|| openrust::abort(403))?)
}
pub(crate) fn owned(actor: &Value) -> Result<Builder<'static>, HttpError> {
    Ok(Db::table("blog_tags")?.r#where("author_id", "=", owner(actor)?))
}
pub(crate) fn links(id: i64) -> Result<Builder<'static>, HttpError> {
    Ok(Db::table("blog_article_tag")?.r#where("tag_id", "=", id))
}

pub(crate) fn articles(actor: &Value, mode: &str) -> Result<Builder<'static>, HttpError> {
    let id = owner(actor)?;
    let mut permitted = permitted_owners(id, "blog-articles", mode)?;
    Ok(Db::table("blog_articles")?
        .r#where("author_id", "=", id)
        .where_null("deleted_at")
        .where_in_sub("author_id", &mut permitted)?)
}

pub(crate) async fn check_slug(
    actor: &Value,
    id: Option<i64>,
    slug: &str,
) -> Result<(), HttpError> {
    // 同一作者的新增和改名串行判重，数据库唯一约束兜底。
    Db::table("users")?
        .r#where("id", "=", owner(actor)?)
        .select(["id"])
        .lock_for_update()
        .first_row()
        .await?
        .ok_or_else(|| openrust::abort(403))?;
    let mut query = owned(actor)?.r#where("slug", "=", slug);
    if let Some(id) = id {
        query = query.r#where("id", "!=", id);
    }
    if query
        .select(["id"])
        .lock_for_update()
        .first_row()
        .await?
        .is_some()
    {
        return Err(openrust::abort(409).into());
    }
    Ok(())
}

pub(crate) async fn target(actor: &Value, id: i64, revision: i64) -> Result<(), HttpError> {
    let mut allowed = permitted_owners(owner(actor)?, "blog-tags", "write")?;
    let row = owned(actor)?
        .where_in_sub("author_id", &mut allowed)?
        .r#where("id", "=", id)
        .select(["revision", "status"])
        .lock_for_update()
        .first_row()
        .await?
        .ok_or_else(|| openrust::abort(404))?;
    if row.try_get::<i64>("revision")? != revision || row.try_get::<String>("status")? != "active" {
        return Err(openrust::abort(409).into());
    }
    let next = revision
        .checked_add(1)
        .ok_or_else(|| openrust::abort(409))?;
    if owned(actor)?
        .r#where("id", "=", id)
        .r#where("revision", "=", revision)
        .update(Values::new().set("revision", next))
        .await?
        != 1
    {
        return Err(openrust::abort(409).into());
    }
    Ok(())
}

pub(crate) async fn move_link(
    actor: &Value,
    article: i64,
    source: i64,
    target: i64,
) -> Result<(), HttpError> {
    let exists = links(target)?
        .r#where("article_id", "=", article)
        .lock_for_update()
        .first_row()
        .await?
        .is_some();
    let old = links(source)?.r#where("article_id", "=", article);
    let changed = if exists {
        old.delete().await?
    } else {
        match old.update(Values::new().set("tag_id", target)).await {
            Err(error) if error.is_unique_violation() => return Err(openrust::abort(409).into()),
            result => result?,
        }
    };
    if changed != 1 {
        return Err(openrust::abort(409).into());
    }
    let mut query = articles(actor, "write")?.r#where("id", "=", article);
    let row = query
        .clone_query()
        .select(["revision"])
        .lock_for_update()
        .first_row()
        .await?
        .ok_or_else(|| openrust::abort(409))?;
    let revision = row.try_get::<i64>("revision")?;
    let next = revision
        .checked_add(1)
        .ok_or_else(|| openrust::abort(409))?;
    if query
        .r#where("revision", "=", revision)
        .update(Values::new().set("revision", next))
        .await?
        != 1
    {
        return Err(openrust::abort(409).into());
    }
    Ok(())
}
