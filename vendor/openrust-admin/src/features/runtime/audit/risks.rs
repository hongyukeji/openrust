//! 安全处置只追加以原活动为目标的新记录，保留原始事件、操作人和时间。
use super::{
    Activitylog, ApiResult, HttpError, HttpFuture, PASSWORD_RESET, Request, Response, StatusCode,
    Subject, Value, json, summary,
};
use crate::role_api::{actor_id, id};
use openrust_activitylog::ActivityQuery;

const SUBJECT: &str = "admin-risk";
const ACK: &str = "admin.api.risks.acknowledged";
const CLOSED: &str = "admin.api.risks.resolved";
const TYPES: &[&str] = &["denied", "revoke", "reset", "permissions"];
const RESULTS: &[&str] = &["verified", "contained", "false_positive"];

pub(super) fn classify(route: &str, props: &mut Value) {
    let Some(status) = props["status"].as_u64() else {
        return;
    };
    let (risk, severity) = match (route, status) {
        (_, 401 | 403 | 429) | ("admin.api.login", 422) => ("denied", "warning"),
        (
            "admin.api.members.devices.destroy"
            | "admin.api.devices.destroy"
            | "admin.api.other-sessions.destroy",
            200..=299,
        ) => ("revoke", "warning"),
        (PASSWORD_RESET | "admin.api.members.password.reset", 200..=299) => ("reset", "high"),
        (
            "admin.api.roles.attach"
            | "admin.api.roles.detach"
            | "admin.api.roles.update"
            | "admin.api.roles.store"
            | "admin.api.roles.copy"
            | "admin.api.roles.destroy"
            | "admin.api.permissions.sync"
            | "admin.api.scopes.save"
            | "admin.api.organization.assign",
            200..=299,
        ) => ("permissions", "high"),
        _ => return,
    };
    props["security"] = json!("risk");
    props["risk"] = json!(risk);
    props["severity"] = json!(severity);
}

fn invalid() -> HttpError {
    openrust::abort(422).into()
}
fn unavailable(_: openrust_activitylog::Error) -> HttpError {
    openrust::abort(503).into()
}

fn incidents() -> Result<ActivityQuery, HttpError> {
    Activitylog::repository()?
        .query()
        .in_log("admin")
        .where_property_contains("security", json!("risk"))
        .map_err(unavailable)
}

fn filtered(request: &Request) -> Result<ActivityQuery, HttpError> {
    let mut query = incidents()?;
    for (key, choices) in [("risk", TYPES), ("severity", &["warning", "high"][..])] {
        if let Some(value) = request.query(Some(key))? {
            if !value.as_str().is_some_and(|v| choices.contains(&v)) {
                return Err(invalid());
            }
            query = query
                .where_property_contains(key, value)
                .map_err(unavailable)?;
        }
    }
    if let Some(value) = request.query(Some("state"))? {
        let state = value.as_str().ok_or_else(invalid)?;
        if !matches!(state, "open" | "acknowledged" | "resolved") {
            return Err(invalid());
        }
        query = query
            .where_referenced_by(SUBJECT, "admin", CLOSED, state == "resolved")
            .map_err(unavailable)?;
        if state != "resolved" {
            query = query
                .where_referenced_by(SUBJECT, "admin", ACK, state == "acknowledged")
                .map_err(unavailable)?;
        }
    }
    if let Some(value) = request.query(Some("before"))? {
        let cursor = value
            .as_str()
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|v| *v > 0)
            .ok_or_else(invalid)?;
        query = query.before(cursor);
    }
    Ok(query)
}

async fn records(query: ActivityQuery, limit: u64) -> Result<Vec<Value>, HttpError> {
    let rows = query.limit(limit).get().await.map_err(unavailable)?;
    let ids = rows.iter().filter_map(|r| r.id).collect::<Vec<_>>();
    let mut items = rows
        .into_iter()
        .map(|row| {
            let risk = row.properties["risk"]
                .as_str()
                .filter(|value| TYPES.contains(value))
                .unwrap_or("unknown")
                .to_owned();
            let high = row.properties["severity"] == "high";
            let mut item = summary(row, false);
            item["risk"] = json!(risk);
            item["severity"] = json!(if high { "high" } else { "warning" });
            item["state"] = json!("open");
            item
        })
        .collect::<Vec<_>>();
    // 两次批量查询与每页行数无关。即便晚到的确认与处置并发，已处置也不会退回已确认。
    for (event, state) in [(ACK, "acknowledged"), (CLOSED, "resolved")] {
        let actions = Activitylog::repository()?
            .query()
            .in_log("admin")
            .for_event(event)
            .latest_per_subject(SUBJECT, &ids)
            .await
            .map_err(unavailable)?;
        for action in actions {
            if let Some(id) = action.subject.and_then(|s| s.id.parse::<i64>().ok())
                && let Some(item) = items.iter_mut().find(|v| v["id"] == id)
            {
                item["state"] = json!(state);
                item[state] = json!({"actor":action.causer.map(|s|s.id),"created_at":action.created_at,"result":action.properties["result"]});
            }
        }
    }
    Ok(items)
}

pub(crate) fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let mut items = records(filtered(request)?, 21).await?;
        let next = if items.len() > 20 {
            items.truncate(20);
            items.last().and_then(|r| r["id"].as_i64())
        } else {
            None
        };
        Response::json(
            StatusCode::OK,
            ApiResult::success(json!({"items":items,"next":next})),
        )
    })
}

pub(crate) fn respond(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let actor = actor_id(request).await?;
        let target = id(request, "record")?;
        let body = request.json_field(None).await?.unwrap_or_default();
        if body.as_object().is_none_or(|fields| fields.len() != 1) {
            return Err(invalid());
        }
        let result = body["result"].as_str().ok_or_else(invalid)?;
        let confirm = result == "acknowledged";
        if !confirm && !RESULTS.contains(&result) {
            return Err(invalid());
        }
        let latest = incidents()?.before(target.checked_add(1).ok_or_else(invalid)?);
        let item = records(latest, 1)
            .await?
            .into_iter()
            .next()
            .filter(|row| row["id"] == target)
            .ok_or_else(|| openrust::abort(404))?;
        if (confirm && item["state"] != "open") || (!confirm && item["state"] != "acknowledged") {
            return Err(openrust::abort(409).into());
        }
        let event = if confirm { ACK } else { CLOSED };
        let mut logger = Activitylog::logger()?;
        let subject = Subject::new(SUBJECT, target.to_string()).map_err(unavailable)?;
        let operator = Subject::new("user", actor.to_string()).map_err(unavailable)?;
        logger
            .by(operator)
            .map_err(unavailable)?
            .on(subject)
            .in_log("admin")
            .event(event)
            .with_properties(json!({"result":result,"record":target,"module":"risks","status":200}))
            .tap(
                |row, _| row.request_id = request.id().map(str::to_owned),
                None,
            )
            .map_err(unavailable)?
            .log(event)
            .await
            .map_err(unavailable)?
            .ok_or_else(|| openrust::abort(503))?;
        Response::json(
            StatusCode::OK,
            ApiResult::success(json!({"id":target,"result":result})),
        )
    })
}
