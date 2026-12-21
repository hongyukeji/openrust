use super::*;
fn status_key(raw: &str) -> Result<&str, HttpError> {
    match raw {
        "queued" | "submitting" | "sent" | "uncertain" | "failed" | "cancelled" => Ok(raw),
        _ => Err(invalid()),
    }
}
pub(super) fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let actor = actor_id(request).await?;
        let page = page_number(request)?;
        let mut q = Db::table(ITEMS)?
            .join_columns(
                BATCHES,
                "admin_message_deliveries.batch_id",
                "=",
                "admin_message_batches.id",
            )
            .r#where("admin_message_batches.owner_id", "=", actor);
        for field in ["code", "status", "from", "until", "batch_id"] {
            if let Some(raw) = request.query(Some(field))? {
                let v = raw.as_str().ok_or_else(invalid)?;
                let number = || v.parse::<i64>().ok().filter(|n| *n > 0).ok_or_else(invalid);
                q = match field {
                    "code" if crate::dictionary::valid_code(v) => {
                        q.r#where("code", "=", v.to_owned())
                    }
                    "status" => q.r#where("status", "=", status_key(v)?.to_owned()),
                    "from" => q.r#where("created_at", ">=", number()?),
                    "until" => q.r#where("created_at", "<=", number()?),
                    "batch_id" => q.r#where("batch_id", "=", number()?),
                    _ => return Err(invalid()),
                };
            }
        }
        let total = q.clone_query().count_column("*").await?;
        let mut items = Vec::new();
        for row in q
            .select([
                "admin_message_deliveries.id",
                "batch_id",
                "template_id",
                "code",
                "version",
                "channel",
                "user_id",
                "status",
                "reason",
                "masked_address",
                "attempt",
                "updated_at",
                "scheduled_at",
                "created_at",
            ])
            .order_by_desc("admin_message_deliveries.id")
            .offset((page - 1) * 20)
            .limit(20)
            .get_rows()
            .await?
        {
            let mut value = json!({});
            for key in [
                "id",
                "batch_id",
                "template_id",
                "version",
                "user_id",
                "attempt",
                "updated_at",
                "scheduled_at",
                "created_at",
            ] {
                value[key] = json!(row.try_get::<i64>(key)?);
            }
            for key in ["code", "channel", "status", "reason", "masked_address"] {
                value[key] = json!(row.try_get::<String>(key)?);
            }
            items.push(value);
        }
        paged(page, total, items)
    })
}
pub(super) fn cancel(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let actor = actor_id(request).await?;
        let batch = id(request, "batch")?;
        let mut tx = begin_access_change().await?;
        let changed = tx
            .table(BATCHES)
            .r#where("owner_id", "=", actor)
            .r#where("id", "=", batch)
            .r#where("scheduled_at", ">", now())
            .r#where("cancelled", "=", 0_i64)
            .update(Values::new().set("cancelled", 1_i64))
            .await?;
        if changed != 1 {
            return Err(conflict());
        }
        tx.table(ITEMS)
            .r#where("batch_id", "=", batch)
            .where_in("status", vec!["queued".into(), "failed".into()])
            .update(
                Values::new()
                    .set("status", "cancelled")
                    .set("updated_at", now()),
            )
            .await?;
        tx.commit().await?;
        #[cfg(feature = "activitylog")]
        request
            .parts_mut()
            .extensions
            .insert(crate::panel::ActionInfo("cancel", vec![batch]));
        Ok(Response::no_content())
    })
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Retry {
    attempt: i64,
}
pub(super) fn retry(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let actor = actor_id(request).await?;
        let batch = id(request, "batch")?;
        let item = id(request, "delivery")?;
        let expected: Retry = input(request).await?;
        let (guard, provider) = crate::resources::queue_identity(request)?;
        let mut tx = begin_access_change().await?;
        let header = tx
            .table(BATCHES)
            .r#where("owner_id", "=", actor)
            .r#where("id", "=", batch)
            .r#where("cancelled", "=", 0_i64)
            .r#where("guard_name", "=", guard)
            .r#where("provider_name", "=", provider)
            .lock_for_update()
            .first_row()
            .await?
            .ok_or(HttpError::NotFound)?;
        let scheduled = header.try_get::<i64>("scheduled_at")?;
        let attempt = expected.attempt.checked_add(1).ok_or_else(invalid)?;
        if tx
            .table(ITEMS)
            .r#where("batch_id", "=", batch)
            .r#where("id", "=", item)
            .r#where("status", "=", "failed")
            .r#where("attempt", "=", expected.attempt)
            .update(
                Values::new()
                    .set("status", "queued")
                    .set("reason", "")
                    .set("attempt", attempt)
                    .set("updated_at", now()),
            )
            .await?
            != 1
        {
            return Err(conflict());
        }
        tx.commit().await?;
        worker::dispatch(batch, item, attempt, scheduled).await?;
        #[cfg(feature = "activitylog")]
        request
            .parts_mut()
            .extensions
            .insert(crate::panel::ActionInfo("retry", vec![item]));
        accepted(batch)
    })
}
