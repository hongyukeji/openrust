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
        let author = openrust::auth::user_id(request)
            .await?
            .and_then(|(id, _)| id.as_i64())
            .filter(|id| *id > 0)
            .ok_or_else(|| openrust::abort(401))?;
        let id = topic(request)?;
        let data = request
            .json_field(None)
            .await?
            .ok_or_else(|| openrust::abort(422))?;
        if !data.as_object().is_some_and(|m| {
            m.keys()
                .all(|key| matches!(key.as_str(), "content" | "request_id" | "quoted_floor"))
        }) {
            return Err(openrust::abort(422).into());
        }
        let input = Validator::make(
            Data::new(data)?,
            RuleSet::parse([
                ("content", "required|string|max:20000"),
                ("request_id", "required|string|min:16|max:64"),
                ("quoted_floor", "sometimes|integer|min:1"),
            ])?,
        )?
        .validate()
        .await?
        .into_value();
        let reply = replies::Reply::parse(&input)?;
        let (floor, created) = replies::create(id, author, reply).await?;
        let status = if created {
            StatusCode::CREATED
        } else {
            StatusCode::OK
        };
        Ok(Response::json(
            status,
            ApiResult::success(serde_json::json!({"floor":floor})),
        )?
        .with_header("Cache-Control", "no-store"))
    })
}
