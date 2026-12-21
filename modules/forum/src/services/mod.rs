pub(crate) mod attachments;
pub(crate) mod directory;
pub(crate) mod inbox;
pub(crate) mod marks;
pub(crate) mod merge;
pub(crate) mod posting;
pub(crate) mod replies;
pub(crate) mod reports;
pub(crate) mod sanctions;
#[cfg(feature = "content-moderation")]
pub(crate) mod screening;
use crate::{policies, repositories};
use openrust::{
    database::query::{Builder, Values},
    http::HttpError,
    support::facades::Db,
};
use openrust_admin::ActionInput;

fn number(input: &ActionInput, key: &str) -> Result<i64, HttpError> {
    input.values[key]
        .as_i64()
        .filter(|n| *n > 0)
        .ok_or_else(|| openrust::abort(422).into())
}

pub(crate) async fn ensure_empty(board: i64) -> Result<(), HttpError> {
    for table in ["forum_moderators", "forum_topics"] {
        if repositories::has_rows(table, board).await? {
            return Err(openrust::abort_with(409, "请先移出版主和主题").into());
        }
    }
    Ok(())
}

pub(crate) async fn ensure_draft(id: i64) -> Result<(), HttpError> {
    if !Db::table("forum_topics")?
        .r#where("id", "=", id)
        .r#where("state", "=", "draft")
        .exists()
        .await?
    {
        return Err(openrust::abort(409).into());
    }
    Ok(())
}

pub(crate) async fn moderator(input: ActionInput, assign: bool) -> Result<(), HttpError> {
    let user = number(&input, "user_id")?;
    if user == policies::user(&input.actor)? {
        return Err(openrust::abort(403).into());
    }
    let membership = repositories::membership(input.id, user)?;
    if assign {
        if Db::table("users")?
            .r#where("id", "=", user)
            .select(["id"])
            .lock_for_update()
            .first_row()
            .await?
            .is_none()
        {
            return Err(openrust::abort(404).into());
        }
        if membership.exists().await? {
            return Err(openrust::abort(409).into());
        }
        Db::table("forum_moderators")?
            .insert(Values::new().set("board_id", input.id).set("user_id", user))
            .await?;
    } else if membership.delete().await? != 1 {
        return Err(openrust::abort(409).into());
    }
    Ok(())
}

async fn available(board: i64) -> Result<bool, HttpError> {
    let (_, locked, review) = directory::path(board, true, true).await?;
    if locked {
        return Err(openrust::abort(409).into());
    }
    Ok(review)
}

pub(crate) async fn post(mut query: Builder<'static>, input: ActionInput) -> Result<(), HttpError> {
    let target = number(&input, "board_id")?;
    let required = available(target).await?;
    let actor = policies::user(&input.actor)?;
    sanctions::participate(target, actor, false).await?;
    let draft = query
        .clone_query()
        .r#where("state", "=", "draft")
        .r#where("author_id", "=", actor)
        .select(["title", "content"])
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?;
    let review = posting::review(
        actor,
        &draft.try_get::<String>("title")?,
        &draft.try_get::<String>("content")?,
    )
    .await?
        || required;
    let mut values = Values::new()
        .set("board_id", target)
        .set("state", if review { "pending" } else { "open" });
    if !review {
        values = values.set("published_at", openrust::now().timestamp().to_string());
    }
    if query
        .r#where("author_id", "=", actor)
        .r#where("state", "=", "draft")
        .update(values)
        .await?
        != 1
    {
        return Err(openrust::abort(409).into());
    }
    if !review {
        inbox::published(
            input.id,
            target,
            None,
            actor,
            &draft.try_get::<String>("content")?,
        )
        .await?;
    }
    Ok(())
}

pub(crate) async fn moderate(
    mut query: Builder<'static>,
    input: ActionInput,
    action: &str,
) -> Result<(), HttpError> {
    let row = query
        .clone_query()
        .select(["board_id", "author_id", "content"])
        .first_row()
        .await?
        .ok_or_else(|| openrust::abort(404))?;
    let current = row.try_get::<i64>("board_id")?;
    let user = policies::user(&input.actor)?;
    let values = match action {
        "approve" | "reject" => {
            policies::require_moderator(user, current).await?;
            reject_self_review(&row, user)?;
            if action == "approve" {
                available(current).await?;
            }
            query = query.r#where("state", "=", "pending");
            let values = Values::new().set("screening", openrust::database::Value::Null);
            if action == "approve" {
                values
                    .set("state", "open")
                    .set("published_at", openrust::now().timestamp().to_string())
            } else {
                values.set("state", "rejected")
            }
        }
        "move" => {
            let target = number(&input, "board_id")?;
            if current == target {
                return Err(openrust::abort(422).into());
            }
            // 同一对版块的相反方向移动也按固定次序加锁。关闭版块可以移出，不能移入。
            for board in [current.min(target), current.max(target)] {
                if board == target {
                    available(board).await?;
                } else {
                    repositories::board(board)
                        .await?
                        .ok_or_else(|| openrust::abort(404))?;
                }
                policies::require_moderator(user, board).await?;
            }
            Values::new().set("board_id", target)
        }
        "pin" | "feature" => {
            policies::require_moderator(user, current).await?;
            let enabled = input.values["enabled"]
                .as_bool()
                .ok_or_else(|| openrust::abort(422))?;
            let flag = if action == "pin" {
                "pinned"
            } else {
                "featured"
            };
            query = query.r#where(flag, "=", !enabled);
            Values::new().set(flag, enabled)
        }
        "lock" | "unlock" => {
            policies::require_moderator(user, current).await?;
            Values::new().set("state", if action == "lock" { "locked" } else { "open" })
        }
        _ => return Err(openrust::abort(404).into()),
    };
    if query
        .r#where("board_id", "=", current)
        .update(values)
        .await?
        != 1
    {
        return Err(openrust::abort(409).into());
    }
    if action == "approve" {
        inbox::published(
            input.id,
            current,
            None,
            row.try_get("author_id")?,
            &row.try_get::<String>("content")?,
        )
        .await?;
    }
    Ok(())
}

fn reject_self_review(row: &openrust::database::Row, actor: i64) -> Result<(), HttpError> {
    if row.try_get::<i64>("author_id")? == actor {
        return Err(openrust::abort_with(403, "请由其他版主审核").into());
    }
    Ok(())
}

// 回复与举报复用同一个写事务边界，业务错误也必须回滚。
async fn write<T>(
    work: impl AsyncFnOnce(&mut openrust::database::Transaction) -> Result<T, HttpError>,
) -> Result<T, HttpError> {
    let db = Db::connection(None)?;
    let mut tx = db.begin().await?;
    // SQLite 没有行级锁，先取得写事务，避免并发读后升级竞争。
    if db.get_driver_name() == "sqlite" {
        tx.table("forum_topics")
            .where_raw("1 = 0", vec![])
            .update(Values::new().set("id", 0_i64))
            .await?;
    }
    let result = tx.scope(async |tx| Ok(work(tx).await)).await?;
    match result {
        Ok(result) => {
            tx.commit().await?;
            Ok(result)
        }
        Err(error) => {
            tx.rollback().await?;
            Err(error)
        }
    }
}
