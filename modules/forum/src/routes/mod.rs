use crate::http::controllers::{replies, topics};
use openrust::routing::Router;

pub(crate) fn web(route: &mut Router) {
    route
        .get("/forum/appeals", crate::http::controllers::appeals::index)
        .name("forum.appeals");
    route
        .post(
            "/forum/appeals/{case}",
            crate::http::controllers::appeals::store,
        )
        .name("forum.appeals.store");
    route
        .post(
            "/forum/topics/{topic}/reports/{floor}",
            crate::http::controllers::reports::store,
        )
        .name("forum.reports");
    route
        .post("/forum/topics/{topic}/replies/{floor}/edit", replies::edit)
        .name("forum.replies.edit");
    route
        .get(
            "/forum/topics/{topic}/files/{floor}/{media}",
            topics::download,
        )
        .name("forum.files");
    route.get("/forum", topics::index).name("forum.index");
    route
        .get("/forum/boards/{board}", topics::index)
        .name("forum.board");
    route
        .get("/forum/topics/{topic}", topics::show)
        .name("forum.topic");
    route
        .get("/forum/topics/{topic}/replies", replies::index)
        .name("forum.replies.index");
    route
        .post("/forum/topics/{topic}/replies", replies::store)
        .name("forum.replies.store");
}
