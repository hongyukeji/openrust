// DOC directory_rules

fn submit(
    request: &mut openrust::http::Request,
) -> openrust::http::HttpFuture<'_, Result<openrust::http::Response, openrust::http::HttpError>> {
    Box::pin(async move {
        openrust::http::Response::json(
            openrust::http::StatusCode::CREATED,
            request.validate(directory_rules()?).await?,
        )
    })
}
pub fn register(
    _: &openrust::foundation::Application,
) -> Result<openrust::routing::Router, openrust::routing::RoutingError> {
    let mut router = openrust::routing::Router::new();
    router.post("/accounts", submit);
    Ok(router)
}
