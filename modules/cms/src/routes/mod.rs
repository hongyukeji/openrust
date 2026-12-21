use openrust::{http::middleware::Throttle, routing::Router};

pub(crate) fn api(route: &mut Router) {
    route
        .get(
            "/v1/cms/sources/{source}",
            crate::http::controllers::sources::api,
        )
        .middleware(Throttle::per_minute(60).bucket("cms.public.v1"))
        .name("cms.api.source");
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
    use crate::http::controllers::forms;
    use crate::http::controllers::site;
    route.get("/cms/forms/{form}", forms::show).name("cms.form");
    route
        .post("/cms/forms/{form}", forms::store)
        .middleware(Throttle::per_minute(10).bucket("cms.forms.submit"))
        .name("cms.form.submit");
    route.get("/cms", site::index).name("cms.index");
    route
        .get(
            "/cms/sources/{source}",
            crate::http::controllers::sources::web,
        )
        .middleware(Throttle::per_minute(60).bucket("cms.public.v1"))
        .name("cms.source");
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
    route
        .get(
            "/cms/placements/{placement}/{revision}/images/{file}",
            site::banner,
        )
        .name("cms.banner");
    route.get("/cms/pages/{slug}", site::page).name("cms.page");
    route
        .get("/cms/sitemap.xml", crate::http::controllers::sitemap::index)
        .name("cms.sitemap");
    route.get("/cms/{slug}", site::pretty).name("cms.pretty");
}

// 预览沿用管理会话和资源查看权限，与匿名内容 API 的开关无关。
pub(crate) fn preview(route: &mut Router) -> Result<(), openrust::routing::RoutingError> {
    route.group_with(openrust_admin::api_group(), |router| {
        router
            .get(
                "/cms-preview/{entry}/{revision}",
                crate::http::controllers::site::preview,
            )
            .name("cms.preview")
            .can("cms.entry.view", &[]);
        Ok(())
    })
}
