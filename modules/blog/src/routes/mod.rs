use crate::http::controllers::articles;
use openrust::routing::Router;

pub(crate) fn web(route: &mut Router) {
    route.get("/blog", articles::index).name("blog.index");
    route
        .get("/blog/{article}", articles::show)
        .name("blog.show");
}

pub(crate) fn api(route: &mut Router) {
    route
        .get("/v1/articles", articles::list)
        .name("blog.api.index");
    route
        .get("/v1/articles/{article}", articles::read)
        .name("blog.api.show");
}
