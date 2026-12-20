use openrust::{
    database::query::{Builder, Values},
    http::HttpError,
    support::Date,
};
use openrust_admin::ActionInput;

pub(crate) async fn reject(query: Builder<'static>, input: ActionInput) -> Result<(), HttpError> {
    let reason = input.values["reason"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| openrust::abort(422))?;
    let id = input.actor.as_i64().ok_or_else(|| openrust::abort(403))?;
    let now = Date::now(None)
        .map_err(|_| openrust::abort(500))?
        .as_date_time()
        .timestamp()
        .to_string();
    if query
        .r#where("review_state", "=", "pending")
        .update(
            Values::new()
                .set("review_state", "rejected")
                .set("review_reason", reason)
                .set("reviewer_id", id)
                .set("reviewed_at", now),
        )
        .await?
        != 1
    {
        return Err(openrust::abort(409).into());
    }
    Ok(())
}
