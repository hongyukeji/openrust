//! 已发布内容始终来自审核快照；到期任务重新核对权限，两个独立调度器竞争执行。
use super::{
    DRAFTS, Host, REVIEWS, Session, assign, change, get, guest, id, notices, one, role, version,
};
use acceptance::{Scratch, run};
use serde_json::{Value::Null, json};
use std::{collections::BTreeSet, fs, path::Path, thread};
fn pending(editor: &mut Session, article: u64) -> u64 {
    let list = get(editor, REVIEWS);
    let mut records = list
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["article_id"] == article && v["review_state"] == "pending");
    let key = id(records.next().unwrap());
    assert!(records.next().is_none());
    key
}
fn action(editor: &mut Session, key: u64, kind: &str, n: u64, expected: u16) {
    editor.call(
        "POST",
        &format!("{REVIEWS}/{key}/actions/{kind}"),
        version(key, n),
        expected,
    );
}
fn tick(host: &Host, bin: &Path, revoked: bool) {
    let dir = Scratch::new("publish-schedule");
    let out = dir.path().join("stdout");
    let status = run(
        host.command(bin)
            .env("BLOG_PUBLIC_API", "true")
            .args(["artisan", "schedule:run"])
            .stdout(fs::File::create_new(&out).unwrap()),
        60,
    );
    let output = fs::read_to_string(out).unwrap();
    if revoked {
        assert!(
            status.code() == Some(1)
                || (status.success() && (output.contains("FAIL") || output.contains("失败"))),
            "{status} {output}"
        );
    } else {
        assert!(status.success(), "{status} {output}");
    }
}
pub(super) fn verify(
    host: &Host,
    bin: &Path,
    admin: &mut Session,
    alice: &mut Session,
    editor: &mut Session,
) {
    let first = alice.server;
    let second = editor.server;
    let api = "/api/v1/articles";
    let view = |port, path| guest(port, path, "GET", 200);
    guest(first, api, "POST", 405);
    guest(second, "/api/v1/articles/1", "DELETE", 405);
    guest(first, "/api/blog/articles", "GET", 404);
    assert_eq!(view(first, api)["data"], json!([]));
    guest(first, "/api/v1/articles?page=0", "GET", 422);
    guest(second, "/blog/700", "GET", 404);
    let mut abilities = vec!["admin.access".to_owned()];
    for resource in ["category", "tag"] {
        for action in ["view_any", "view", "create", "update"] {
            abilities.push(format!("blog.{resource}.{action}"));
        }
    }
    role(admin, "Taxonomy editor", json!(abilities), &[2]);
    let category = id(&alice.call("POST", "blog-categories", json!({"name":"Columns"}), 201));
    let tag = id(&alice.call("POST", "blog-tags", json!({"name":"Art & design"}), 201));
    let draft = json!({"title":"A & B","content":"<i>For readers</i>","summary":"Public introduction","category_id":category,"tag_ids":[tag]});
    let key = id(&alice.call("POST", DRAFTS, draft.clone(), 201));
    let path = format!("{DRAFTS}/{key}");
    let href = format!("/blog/{key}");
    let read = format!("{api}/{key}");
    let submit = format!("{path}/actions/submit");
    alice.call("POST", &submit, version(key, 1), 200);
    let initial = pending(editor, key);
    alice.call(
        "PATCH",
        &format!("blog-tags/{tag}"),
        change(tag, 1, "name", "Future tag"),
        200,
    );
    alice.call(
        "PATCH",
        &format!("blog-categories/{category}"),
        change(category, 1, "name", "Future category"),
        200,
    );
    let blocks =
        editor.envelope("GET", &format!("{REVIEWS}/{initial}?blocks=1"), Null, 200)["blocks"]
            .to_string();
    assert!(
        blocks.contains("Columns") && blocks.contains("Art & design") && !blocks.contains("Future"),
        "{blocks}"
    );
    action(editor, initial, "publish", 1, 403);
    let grant = role(
        admin,
        "Publishers",
        json!([
            "admin.access",
            "blog.review.view_any",
            "blog.review.view",
            "blog.review.publish",
            "blog.review.withdraw"
        ]),
        &[2, 4],
    );
    action(alice, initial, "publish", 1, 404);
    guest(first, &read, "GET", 404);
    guest(second, &href, "GET", 404);
    action(editor, initial, "publish", 1, 200);
    action(editor, initial, "publish", 1, 409);
    assert_eq!(notices(alice).len(), 3);
    for server in [first, second] {
        let result = view(server, &read)["data"].take();
        assert_eq!(
            result
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect::<BTreeSet<_>>(),
            BTreeSet::from([
                "id",
                "title",
                "content",
                "summary",
                "published_at",
                "category",
                "tags"
            ])
        );
        for key in ["title", "content", "summary"] {
            assert_eq!(result[key], draft[key]);
        }
        assert_eq!(result["category"], "Columns");
        assert_eq!(result["tags"], json!(["Art & design"]));
        let mut summary = result;
        summary.as_object_mut().unwrap().remove("content");
        assert_eq!(*one(&view(server, api)["data"]), summary);
        assert_eq!(view(server, "/api/v1/articles?page=2")["data"], json!([]));
        let page = view(server, &href);
        let html = page.as_str().unwrap();
        assert!(
            html.contains("A &amp; B")
                && html.contains("&lt;i&gt;For readers&lt;/i&gt;")
                && !html.contains("<i>For readers")
        );
        let index = view(server, "/blog");
        let index = index.as_str().unwrap();
        assert!(index.contains(&href));
        for page in [html, index] {
            assert!(
                page.contains("Columns")
                    && page.contains("Art &amp; design")
                    && !page.contains("Future")
            );
        }
    }
    alice.call("DELETE", &path, version(key, 2), 409);
    let mut revised = change(key, 2, "title", "Revised");
    revised["content"] = json!("New unpublished text");
    alice.call("PATCH", &path, revised, 200);
    assert!(!view(first, &href).as_str().unwrap().contains("Revised"));
    alice.call("POST", &submit, version(key, 3), 200);
    let latest = pending(editor, key);
    assert_eq!(view(second, &read)["data"]["title"], draft["title"]);
    assign(admin, grant, 4, false);
    action(editor, latest, "publish", 1, 403);
    assign(admin, grant, 4, true);
    let plan = |editor: &mut Session, n, at: &str, status| {
        editor.call(
            "POST",
            &format!("{REVIEWS}/{latest}/actions/schedule"),
            change(latest, n, "publish_at", at),
            status,
        );
    };
    assert!(
        host.artisan(bin, &["schedule:list"])
            .contains("blog.publish")
    );
    let at = "2090-08-17T16:30:00Z";
    plan(editor, 1, at, 403);
    role(
        admin,
        "Scheduler",
        json!([
            "admin.access",
            "blog.review.view_any",
            "blog.review.schedule",
            "blog.review.cancel"
        ]),
        &[4],
    );
    plan(editor, 1, "2000-01-01T00:00:00Z", 422);
    plan(editor, 1, "2090-02-30T01:00:00Z", 422);
    plan(editor, 1, at, 200);
    plan(editor, 1, at, 409);
    alice.call("PATCH", &path, change(key, 4, "title", "Too soon"), 409);
    action(editor, latest, "publish", 2, 409);
    plan(editor, 2, "2091-09-18T17:00:00Z", 200);
    tick(host, bin, false);
    assert_eq!(view(first, &read)["data"]["title"], draft["title"]);
    let row = get(editor, &format!("{REVIEWS}/{latest}"));
    assert_eq!(row["review_state"], "scheduled");
    assert!(
        row["publish_at"]
            .as_str()
            .unwrap()
            .starts_with("2091-09-18")
    );
    assert!(row.get("publication_context").is_none());
    action(editor, latest, "cancel", 3, 200);
    action(editor, latest, "cancel", 3, 409);
    assert_eq!(pending(editor, key), latest);
    assert_eq!(notices(alice).len(), 3);
    assign(admin, grant, 4, false);
    plan(editor, 4, at, 403);
    assign(admin, grant, 4, true);
    plan(editor, 4, at, 200);
    assign(admin, grant, 4, false);
    host.db.fixture_write(&format!(
        "UPDATE blog_article_revisions SET publish_at='2001-01-01T00:00:00Z' WHERE id={latest}"
    ));
    tick(host, bin, true);
    assert_eq!(view(second, &read)["data"]["title"], draft["title"]);
    assert_eq!(
        host.db.column(&format!(
            "SELECT review_version FROM blog_article_revisions WHERE id={latest}"
        )),
        ["5"]
    );
    assign(admin, grant, 4, true);
    thread::scope(|scope| {
        scope.spawn(|| tick(host, bin, false));
        tick(host, bin, false);
    });
    tick(host, bin, false);
    assert_eq!(host.db.column(&format!("SELECT review_version FROM blog_article_revisions WHERE id={latest} AND publication_context IS NULL")),["6"]);
    assert_eq!(notices(alice).len(), 4);
    assert_eq!(host.db.column(&format!("SELECT review_state FROM blog_article_revisions WHERE article_id={key} AND review_state IS NOT NULL ORDER BY revision")),["archived","published"]);
    let result = view(first, &read);
    assert_eq!(result["data"]["title"], "Revised");
    assert_eq!(result["data"]["tags"], json!(["Future tag"]));
    assert_eq!(result["data"]["category"], "Future category");
    assert_eq!(view(second, api)["meta"]["total"], 1);
    action(editor, initial, "withdraw", 2, 409);
    action(editor, latest, "withdraw", 6, 200);
    action(editor, latest, "withdraw", 6, 409);
    assert_eq!(notices(alice).len(), 5);
    assert!(notices(editor).is_empty());
    guest(first, &read, "GET", 404);
    guest(second, &href, "GET", 404);
    assert_eq!(view(first, api)["data"], json!([]));
    assert!(!view(second, "/blog").as_str().unwrap().contains("Revised"));
    assert_eq!(get(alice, &path)["revision"], 4);
}
