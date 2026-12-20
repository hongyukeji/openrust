use crate::http::controllers::{articles, comments, inbox, reactions, syndication};
use openrust::{http::middleware::Throttle, routing::Router};

pub(crate) fn web(route: &mut Router) {
    route
        .post("/blog/{article}/comments", comments::store)
        .name("blog.comments")
        .middleware(Throttle::per_minute(15).bucket("blog.comments"));
    route
        .post(
            "/blog/{article}/comments/{comment}/reports",
            comments::report,
        )
        .name("blog.reports")
        .middleware(Throttle::per_minute(10).bucket("blog.reports"));
    route
        .get("/blog/reading/notifications", inbox::index)
        .name("blog.inbox");
    route
        .post(
            "/blog/reading/notifications/{notification}/read",
            inbox::mark,
        )
        .name("blog.read");
    route
        .get("/blog/sitemap.xml", syndication::sitemap)
        .name("blog.sitemap");
    route
        .get("/blog/feed.xml", syndication::feed)
        .name("blog.feed");
    route.get("/blog", articles::index).name("blog.index");
    route
        .get("/blog/reading/bookmarks", articles::bookmarks)
        .name("blog.bookmarks");
    route
        .post("/blog/{article}/reactions", reactions::update)
        .name("blog.reactions")
        .middleware(Throttle::per_minute(60).bucket("blog.reactions"));
    route
        .get("/blog/{article}", articles::show)
        .name("blog.show");
}

pub(crate) fn api(route: &mut Router) {
    // 同一访客的列表和详情共用额度，其他模块和后台独立计数。
    route
        .middleware(Throttle::per_minute(60).bucket("blog.public.v1"))
        .group(|route| {
            route
                .get("/v1/articles", articles::list)
                .name("blog.api.index");
            route
                .get("/v1/articles/{article}", articles::read)
                .name("blog.api.show");
        });
}
