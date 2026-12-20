use openrust::routing::Router;

pub(crate) fn api(route: &mut Router) {
    route
        .get(
            "/v1/cms/entries/{entry}",
            crate::http::controllers::entries::show,
        )
        .name("cms.api.show");
}
