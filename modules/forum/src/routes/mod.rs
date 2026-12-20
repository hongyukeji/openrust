use crate::http::controllers::replies;
use openrust::routing::Router;

pub(crate) fn web(route: &mut Router) {
    route
        .get("/forum/topics/{topic}/replies", replies::index)
        .name("forum.replies.index");
    route
        .post("/forum/topics/{topic}/replies", replies::store)
        .name("forum.replies.store");
}
