use openrust::{prelude::Route, routing::RoutingError};

use crate::app::http::controllers::{
    home_controller::HomeController, locale_controller::LocaleController,
};

pub(crate) fn register() -> Result<(), RoutingError> {
    Route::get("/", HomeController::index)?.name("home")?;
    Route::post("/locale", LocaleController::store)?.name("locale.store")?;

    Route::static_disk("web")?;
    Route::static_disk("public")?;

    Ok(())
}
