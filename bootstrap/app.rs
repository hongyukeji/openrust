use crate::{
    app::{http::middleware::default_middleware, models::User},
    routes,
};
use openrust::{Application, foundation::ApplicationBuilder, model};

openrust::db::migrations!(pub(crate) fn migrations = "database/migrations");

pub fn create() -> Application {
    configure().create()
}

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(openrust::db::schema!("database/schema"))
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .channels(routes::channels::routes)
                .health("/up");
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(default_middleware);
            });
        })
        .with_exceptions(|exceptions| {
            exceptions.should_render_json_when(|request, _| {
                request.is_api_request() || request.expects_json()
            });
        })
}
