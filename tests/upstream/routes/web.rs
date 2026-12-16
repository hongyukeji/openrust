use openrust::prelude::*;

use super::super::welcome;

pub fn routes(route: &mut Router) {
    route.get("/", welcome::show);

    route.fallback(async || openrust::abort(404));
}
