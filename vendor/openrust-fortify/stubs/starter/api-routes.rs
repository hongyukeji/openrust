use openrust::routing::Router;

pub fn routes(route: &mut Router) {
    route.get(
        "/",
        crate::app::http::controllers::api_controller::ApiController::index,
    );
    openrust::register_extension!("fortify", {
        use openrust::http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode};

        fn user(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
            Box::pin(async move {
                let user = openrust_fortify::starter::UserResource::current(request).await?;
                Response::json(StatusCode::OK, ApiResult::success(user))
            })
        }

        route.get("/user", user).middleware_name("auth:sanctum");
    });
}
