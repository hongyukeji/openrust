use super::{http, session::Session};
use serde_json::{Value::Null, json};
pub(super) fn review(server: &http::Server, preview: bool) {
    let login = |name: &str| {
        if preview {
            Session::login_at(server, name, "/service")
        } else {
            Session::login(server, name)
        }
    };
    let mut admin = login("admin");
    let roles = admin.call("GET", "roles", Null, 200);
    for (name, users, actions) in [
        ("作者", &[7, 9][..], &["create", "update", "delete"][..]),
        ("编辑", &[10][..], &["publish"][..]),
    ] {
        let role = roles
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["name"] == name)
            .cloned()
            .unwrap_or_else(|| {
                let mut abilities = json!(["admin.access", "article.view_any", "article.view"]);
                for action in actions {
                    abilities
                        .as_array_mut()
                        .unwrap()
                        .push(json!(format!("article.{action}")));
                }
                admin.call(
                    "POST",
                    "roles",
                    json!({"name":name,"abilities":abilities}),
                    201,
                )
            });
        let id = role["id"].as_u64().unwrap();
        for user in users {
            admin.call("PUT", &format!("roles/{id}/users/{user}"), json!({}), 204);
        }
    }
    let mut author = login("author");
    let mut other = login("other");
    let mut editor = login("editor");
    let draft = |title: &str| json!({"title":title,"content":"正文仅详情可读"});
    assert!(
        author.envelope("POST", "articles", draft(""), 422)["errors"]
            .get("title")
            .is_some()
    );
    let id = author.call("POST", "articles", draft("联调草稿"), 201)["id"]
        .as_u64()
        .unwrap();
    let path = format!("articles/{id}");
    let action = format!("{path}/actions/publish");
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("search", "联调草稿")
        .finish();
    let listing = author.envelope(
        "GET",
        &format!("articles?{query}&filter[status]=draft&sort=-title&per_page=1"),
        Null,
        200,
    );
    assert_eq!(listing["meta"]["total"], 1);
    assert_eq!(
        listing["data"],
        json!([{"title":"联调草稿","id":id,"status":"draft","author":"author"}])
    );
    assert_eq!(
        other.envelope("GET", "articles", Null, 200)["meta"]["total"],
        0
    );
    other.call("GET", &path, Null, 404);
    other.call("PATCH", &path, json!({"title":"越权"}), 404);
    other.call("DELETE", &path, Null, 404);
    author.call("PATCH", &path, json!({"status":"published"}), 422);
    author.call("PATCH", &path, json!({"title":"联调修改"}), 200);
    assert_eq!(editor.call("GET", &path, Null, 200)["title"], "联调修改");
    assert_eq!(
        editor.call("GET", &path, Null, 200)["content"],
        "正文仅详情可读"
    );
    author.call("POST", &action, json!({}), 403);
    editor.call("POST", &action, json!({}), 200);
    assert_eq!(author.call("GET", &path, Null, 200)["status"], "published");
    let bulk = "articles/bulk/publish";
    let pending = ["批量草稿甲", "批量草稿乙"].map(|title| {
        author.call("POST", "articles", draft(title), 201)["id"]
            .as_u64()
            .unwrap()
    });
    author.call("POST", bulk, json!({"ids":pending}), 403);
    editor.call("POST", bulk, json!({"ids":[pending[0],999999]}), 404);
    assert_eq!(
        author.call("GET", &format!("articles/{}", pending[0]), Null, 200)["status"],
        "draft"
    );
    assert_eq!(
        editor.call("POST", bulk, json!({"ids":pending}), 200)["ids"],
        json!(pending)
    );
    for key in pending {
        let item = format!("articles/{key}");
        assert_eq!(author.call("GET", &item, Null, 200)["status"], "published");
        author.call("DELETE", &item, Null, 200);
    }
    let roles = admin.call("GET", "roles", Null, 200);
    let role = roles
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["name"] == "编辑")
        .unwrap();
    let target = format!("roles/{}", role["id"]);
    let mut reduced = role["abilities"].as_array().unwrap().clone();
    let count = reduced.len();
    reduced.retain(|v| v != "article.publish");
    assert!(reduced.len() < count);
    admin.call(
        "PUT",
        &target,
        json!({"name":"编辑","abilities":reduced}),
        200,
    );
    editor.call("POST", "articles/1/actions/publish", json!({}), 403);
    editor.call("POST", bulk, json!({"ids":[1]}), 403);
    assert_eq!(
        author.call("GET", "articles/1", Null, 200)["status"],
        "draft"
    );
    admin.call(
        "PUT",
        &target,
        json!({"name":"编辑","abilities":role["abilities"]}),
        200,
    );
    author.call("DELETE", &path, Null, 200);
    author.call("GET", &path, Null, 404);
    for mut session in [admin, author, other, editor] {
        session.call("POST", "logout", json!({}), 204);
        session.call("GET", "me", Null, 401);
    }
}
