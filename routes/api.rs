use openrust::{prelude::Route, routing::RoutingError};

use crate::app::http::controllers::api_controller::ApiController;

pub(crate) fn register() -> Result<(), RoutingError> {
    Route::get("/", ApiController::index)?;
    Ok(())
}
