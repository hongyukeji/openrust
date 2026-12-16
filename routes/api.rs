use openrust::routing::Router;

use crate::app::http::controllers::api_controller::ApiController;

pub fn routes(route: &mut Router) {
    route.get("/", ApiController::index);
}
