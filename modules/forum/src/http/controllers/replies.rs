use crate::services::replies;
use openrust::{
    contracts::validation::Validator as _,
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::Validator,
    validation::{Data, RuleSet},
};

pub(super) fn topic(request: &Request) -> Result<i64, HttpError> {
    request
        .route("topic")
        .and_then(|n| n.parse::<i64>().ok())
        .filter(|&n| n > 0)
        .ok_or(HttpError::NotFound)
}

pub(crate) fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let id = topic(request)?;
        let after = match request.query(Some("after"))? {
            None => 0,
            Some(v) => v
                .as_str()
                .and_then(|s| s.parse::<i64>().ok())
                .filter(|n| *n >= 0)
                .ok_or_else(|| openrust::abort(422))?,
        };
        let member = openrust::auth::user_id(request).await?.is_some();
        let items = replies::page(id, member, after).await?;
        Ok(Response::json(StatusCode::OK, ApiResult::success(items))?
            .with_header("Cache-Control", "no-store"))
    })
}

pub(crate) fn store(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let author = super::reports::reader(request)
            .await?
            .ok_or_else(|| openrust::abort(401))?;
        let id = topic(request)?;
        let data = request
            .json_field(None)
            .await?
            .ok_or_else(|| openrust::abort(422))?;
        if !data.as_object().is_some_and(|m| {
            m.keys().all(|key| {
                matches!(
                    key.as_str(),
                    "content" | "request_id" | "quoted_floor" | "attachment_ids"
                )
            })
        }) {
            return Err(openrust::abort(422).into());
        }
        if data.get("attachment_ids").is_some() {
            openrust::support::facades::Gate::authorize(request, "admin.media.view", &[]).await?;
        }
        let input = Validator::make(
            Data::new(data)?,
            RuleSet::parse([
                ("content", "required|string|max:20000"),
                ("request_id", "required|string|min:16|max:64"),
                ("quoted_floor", "sometimes|integer|min:1"),
                ("attachment_ids", "sometimes|array|max:8"),
            ])?,
        )?
        .validate()
        .await?
        .into_value();
        let reply = replies::Reply::parse(&input)?;
        let (floor, created, pending) = replies::create(id, author, reply).await?;
        let status = if created {
            StatusCode::CREATED
        } else {
            StatusCode::OK
        };
        Ok(Response::json(
            status,
            ApiResult::success(if pending {
                serde_json::json!({"floor":floor,"state":"pending"})
            } else {
                serde_json::json!({"floor":floor})
            }),
        )?
        .with_header("Cache-Control", "no-store"))
    })
}

pub(crate) fn edit(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        use openrust::{
            routing::{RedirectOptions, RouteParameter},
            support::facades::{Redirect, Url},
        };
        let user = super::reports::reader(request)
            .await?
            .ok_or_else(|| openrust::abort(401))?;
        let id = topic(request)?;
        let floor = request
            .route("floor")
            .and_then(|s| s.parse::<i64>().ok())
            .filter(|n| *n > 0)
            .ok_or(HttpError::NotFound)?;
        let version = request
            .post("version")
            .await?
            .and_then(|v| v.as_str()?.parse::<i64>().ok())
            .filter(|n| *n > 0)
            .ok_or_else(|| openrust::abort(422))?;
        let body = request
            .post("content")
            .await?
            .ok_or_else(|| openrust::abort(422))?;
        let pending = replies::edit(
            id,
            floor,
            user,
            version,
            body.as_str().ok_or_else(|| openrust::abort(422))?,
        )
        .await?;
        let url = Url::route("forum.topic", &[RouteParameter::named("topic", id)], false)?;
        let target = if pending {
            format!("{url}?submitted=1")
        } else {
            format!("{url}?after={}#floor-{floor}", floor - 1)
        };
        Ok(Redirect::to(
            &target,
            RedirectOptions {
                status: StatusCode::SEE_OTHER,
                ..Default::default()
            },
        )?
        .into())
    })
}
