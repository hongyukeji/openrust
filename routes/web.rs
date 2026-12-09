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

#[cfg(feature = "inertia")]
pub(crate) fn register_inertia_fallback() -> Result<(), RoutingError> {
    Route::fallback_with(
        || async { Err::<(), _>(openrust::http::HttpError::NotFound) },
        |route| {
            route
                .serve_public_files_first()
                .without_middleware("framework.prevent_request_forgery");
            Ok(())
        },
    )
}
