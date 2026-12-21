use super::{Conversation, Reply, current_user, parse_id};
use openrust::{
    database::{Transaction, Value, Values},
    http::{HttpError, Request, Response, StatusCode},
    support::facades::Db,
};
use serde_json::{Value as Json, json};

pub(super) async fn blocked(user: i64, peer: i64) -> Result<bool, HttpError> {
    Ok(Db::table("chat_blocks")?
        .use_write_connection()
        .r#where("user_id", "=", user)
        .r#where("blocked_id", "=", peer)
        .exists()
        .await?)
}

// 屏蔽和投递按同一顺序锁住双方账号。即使此前没有屏蔽记录也能串行裁决。
async fn pair(user: i64, peer: i64) -> Result<Transaction, HttpError> {
    if user == peer {
        return Err(HttpError::NotFound);
    }
    let db = Db::connection(None)?;
    let mut tx = db.begin().await?;
    if db.get_driver_name() == "sqlite" {
        tx.table("chat_blocks")
            .where_raw("1 = 0", vec![])
            .update(Values::new().set("user_id", 0_i64))
            .await?;
    }
    for id in [user.min(peer), user.max(peer)] {
        tx.table("users")
            .select(["id"])
            .r#where("id", "=", id)
            .lock_for_update()
            .first_row()
            .await?
            .ok_or(HttpError::NotFound)?;
    }
    Ok(tx)
}

pub(super) fn change(request: &mut Request) -> Reply<'_> {
    Box::pin(async move {
        let user = current_user(request).await?;
        let peer = request
            .route("id")
            .and_then(parse_id)
            .ok_or(HttpError::NotFound)?;
        let enabled = request.get_payload().await?["blocked"]
            .as_bool()
            .ok_or(HttpError::InvalidRequest)?;
        let mut tx = pair(user, peer).await?;
        if enabled {
            tx.table("chat_blocks")
                .insert_or_ignore(Values::new().set("user_id", user).set("blocked_id", peer))
                .await?;
        } else {
            tx.table("chat_blocks")
                .r#where("user_id", "=", user)
                .r#where("blocked_id", "=", peer)
                .delete()
                .await?;
        }
        tx.commit().await?;
        Response::json(StatusCode::OK, json!({"blocked":enabled}))
    })
}

pub(super) async fn send(
    user: i64,
    peer: i64,
    body: &str,
    request: &Json,
) -> Result<Response, HttpError> {
    let key = match request.get("request_id") {
        None => None,
        Some(value) => Some(
            value
                .as_str()
                .filter(|s| {
                    (16..=64).contains(&s.len())
                        && s.bytes()
                            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
                })
                .ok_or(HttpError::InvalidRequest)?,
        ),
    };
    let conversation = Conversation::Direct(user, peer);
    let mut tx = pair(user, peer).await?;
    for (owner, other) in [(user, peer), (peer, user)] {
        if tx
            .table("chat_blocks")
            .r#where("user_id", "=", owner)
            .r#where("blocked_id", "=", other)
            .lock_for_update()
            .first_row()
            .await?
            .is_some()
        {
            return Err(HttpError::NotFound);
        }
    }
    if let Some(key) = key
        && let Some(row) = tx
            .table("chat_messages")
            .r#where("sender_id", "=", user)
            .r#where("request_id", "=", key)
            .lock_for_update()
            .first_row()
            .await?
    {
        if row.try_get::<String>("conversation")? != conversation.key()
            || row.try_get::<String>("body")? != body
        {
            return Err(openrust::abort(409).into());
        }
        let id = row.try_get::<i64>("id")?.to_string();
        let sent_at = row.try_get::<String>("sent_at")?;
        tx.commit().await?;
        return Response::json(
            StatusCode::OK,
            json!({"id":id,"sender_id":user.to_string(),"body":body,"sent_at":sent_at,"realtime":false,"replayed":true}),
        );
    }
    let sent_at = openrust::now().timestamp().to_string();
    let id = tx
        .table("chat_messages")
        .insert_get_id(
            Values::new()
                .set("conversation", conversation.key())
                .set("sender_id", user)
                .set("body", body)
                .set("sent_at", sent_at.clone())
                .set("request_id", key.map_or(Value::Null, |s| s.into())),
            "id",
        )
        .await?;
    tx.commit().await?;
    Response::json(
        StatusCode::CREATED,
        super::announce(conversation, Some(user), body, sent_at, id.to_string()).await,
    )
}
