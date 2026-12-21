use openrust::{http::middleware::Throttle, routing::Router};

pub(crate) fn api(route: &mut Router) {
    route
        .get("/v1/cms/entries", crate::http::controllers::entries::index)
        .middleware(Throttle::per_minute(60).bucket("cms.public.v1"))
        .name("cms.api.index");
    route
        .get(
            "/v1/cms/entries/{entry}",
            crate::http::controllers::entries::show,
        )
        .middleware(Throttle::per_minute(60).bucket("cms.public.v1"))
        .name("cms.api.show");
}

pub(crate) fn web(route: &mut Router) {
    use crate::http::controllers::site;
    route.get("/cms", site::index).name("cms.index");
    route
        .get("/cms/sections/{section}", site::index)
        .name("cms.section");
    route
        .get("/cms/entries/{entry}", site::article)
        .name("cms.article");
    route
        .get(
            "/cms/entries/{entry}/revisions/{revision}/downloads/{file}",
            site::download,
        )
        .name("cms.download");
    route
        .get(
            "/cms/entries/{entry}/revisions/{revision}/gallery/{file}",
            site::gallery,
        )
        .name("cms.gallery");
    route.get("/cms/pages/{slug}", site::page).name("cms.page");
    route
        .get("/cms/sitemap.xml", crate::http::controllers::sitemap::index)
        .name("cms.sitemap");
    route.get("/cms/{slug}", site::pretty).name("cms.pretty");
}
