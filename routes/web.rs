use openrust::routing::Router;

use crate::app::http::controllers::{
    home_controller::HomeController, locale_controller::LocaleController,
};

pub fn routes(route: &mut Router) {
    route.get("/", HomeController::index).name("home");
    route
        .post("/locale", LocaleController::store)
        .name("locale.store");
    route.fallback(async || openrust::abort(404));
}
