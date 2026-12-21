use super::*;
const ARTICLES: &str = "blog-articles";
const TAGS: &str = "blog-tags";
const CATEGORIES: &str = "blog-categories";
const OPTIONS: &str = "blog-articles/options";
const BRANCH: &str = "blog-articles/options/category_id?parent=";
struct Choices {
    parent: u64,
    category: u64,
    ids: [u64; 3],
    other: u64,
    hidden: u64,
}
fn remove(peer: &mut Session, resource: &str, key: u64, status: u16) {
    peer.call(
        "DELETE",
        &format!("{resource}/{key}"),
        revision(key, 1),
        status,
    );
}
fn choices(client: &mut Session, peer: &mut Session, db: &Database) -> Choices {
    let parent = insert(client, CATEGORIES, json!({"name":"Guides"}));
    let category = insert(
        client,
        CATEGORIES,
        json!({"name":"Books","parent_id":parent}),
    );
    let ids = ["A", "B", "C"]
        .map(|suffix| insert(client, TAGS, json!({"name":format!("Lookup {suffix}")})));
    db.fixture_write("INSERT INTO blog_tags(author_id,name) VALUES (2,'Lookup Hidden')");
    let other = one(db, "SELECT id FROM blog_tags WHERE name='Lookup Hidden'")
        .parse()
        .unwrap();
    db.fixture_write("INSERT INTO blog_categories(author_id,name) VALUES (2,'Private')");
    let hidden = one(db, "SELECT id FROM blog_categories WHERE name='Private'")
        .parse()
        .unwrap();
    let search =
        |api: &mut Session, q: &str| get(api, &format!("{OPTIONS}/category_id?search={q}"));
    let level = |api: &mut Session, id: u64| get(api, &format!("{BRANCH}{id}"));
    assert_eq!(
        search(peer, "Books"),
        json!([{"id":category,"label":"Books"}])
    );
    assert_eq!(search(peer, "Private"), json!([]));
    assert!(
        level(peer, 0)
            .as_array()
            .unwrap()
            .contains(&json!({"id":parent,"label":"Guides","has_children":true}))
    );
    let books = json!([{"id":category,"label":"Books","has_children":false}]);
    assert_eq!(level(peer, parent), books);
    assert_eq!(level(peer, category), json!([]));
    for id in [hidden, i64::MAX as u64] {
        peer.call("GET", &format!("{BRANCH}{id}"), Null, 404);
    }
    for bad in ["-1", "01", "false", "9223372036854775808"] {
        peer.call("GET", &format!("{BRANCH}{bad}"), Null, 422);
    }
    for bad in [
        "category_id?parent[]=1",
        "tag_ids?parent=0",
        "tag_ids?search[]=bad",
        "tag_ids?per_page=101",
    ] {
        peer.call("GET", &format!("{OPTIONS}/{bad}"), Null, 422);
    }
    let branch = insert(
        client,
        CATEGORIES,
        json!({"name":"Archive","parent_id":parent}),
    );
    let leaf = insert(
        client,
        CATEGORIES,
        json!({"name":"Inside","parent_id":branch}),
    );
    assert_eq!(
        level(peer, branch),
        json!([{"id":leaf,"label":"Inside","has_children":false}])
    );
    assert_eq!(
        get(peer, &format!("{BRANCH}{parent}&page=2&per_page=1")),
        books
    );
    assert_eq!(
        get(peer, &format!("{BRANCH}{parent}&search=Inside")),
        json!([])
    );
    assert_eq!(
        search(peer, "Inside"),
        json!([{"id":leaf,"label":"Inside"}])
    );
    db.fixture_write(&format!(
        "UPDATE blog_categories SET author_id=2 WHERE id={leaf}"
    ));
    assert!(
        level(peer, parent)
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["has_children"] == false)
    );
    assert_eq!(level(peer, branch), json!([]));
    db.fixture_write(&format!(
        "UPDATE blog_categories SET author_id=1 WHERE id={leaf}"
    ));
    remove(peer, CATEGORIES, leaf, 200);
    remove(peer, CATEGORIES, branch, 200);
    assert_eq!(
        peer.envelope("GET", &format!("{OPTIONS}/tag_ids?search="), Null, 200)["meta"]["total"],
        3
    );
    let page = peer.envelope(
        "GET",
        &format!("{OPTIONS}/tag_ids?search=Lookup&page=2&per_page=1"),
        Null,
        200,
    );
    assert_eq!(page["meta"]["total"], 3);
    assert_eq!(page["data"], json!([{"id":ids[1],"label":"Lookup B"}]));
    peer.call("GET", &format!("{OPTIONS}/bad"), Null, 404);
    Choices {
        parent,
        category,
        ids,
        other,
        hidden,
    }
}
fn atomic_edit(client: &mut Session, peer: &mut Session, db: &Database, choices: &Choices) {
    let [a, b, c] = choices.ids;
    let id = insert(
        client,
        ARTICLES,
        json!({"title":"Race","content":"Original","tag_ids":[a,b],"category_id":choices.parent,"references":[{"kind":"book","title":"Source"}]}),
    );
    let path = format!("{ARTICLES}/{id}");
    let [child]: [Value; 1] =
        serde_json::from_value(get(client, &path)["references"].take()).unwrap();
    let edit = |title: &str, section: Value, labels: Value, reverse: bool| {
        let mut parts = [
            updated(&child, json!({"title":title})),
            json!({"title":format!("{title} extra"),"kind":"book","url":null}),
        ];
        if reverse {
            parts.reverse()
        }
        updated(
            &revision(id, 1),
            json!({"title":title,"category_id":section,"tag_ids":labels,"references":parts}),
        )
    };
    let winning = race(
        [client, peer],
        "PATCH",
        [&path; 2],
        [
            edit("Left", json!(choices.category), json!([a]), true),
            edit("Right", Null, json!([b, c]), false),
        ],
        200,
        &[409],
    );
    let latest = get(client, &path);
    assert_eq!(latest, get(peer, &path));
    assert_eq!(latest["revision"], 2);
    for field in ["title", "category_id", "tag_ids"] {
        assert_eq!(latest[field], winning[field]);
    }
    let refs = latest["references"].as_array().unwrap();
    assert_eq!(refs.len(), 2);
    for (i, row) in refs.iter().enumerate() {
        for (name, value) in winning["references"][i].as_object().unwrap() {
            assert_eq!(row.get(name), Some(value));
        }
    }
    assert_eq!(
        db.column(&format!(
            "SELECT title FROM blog_article_revisions WHERE article_id={id} ORDER BY revision"
        )),
        ["Race", winning["title"].as_str().unwrap()]
    );
    peer.call("DELETE", &path, revision(id, 2), 200);
    client.call("DELETE", &format!("{path}/force"), revision(id, 3), 200);
}
fn history_fault(
    client: &mut Session,
    peer: &mut Session,
    db: &Database,
    key: u64,
    choices: &Choices,
    initial: &Value,
) {
    let path = format!("{ARTICLES}/{key}");
    db.reject_article_history(true);
    let counts = || {
        [
            "blog_articles",
            "blog_references",
            "blog_article_tag",
            "admin_media_references",
            "blog_article_revisions",
        ]
        .map(|table| one(db, &format!("SELECT COUNT(*) FROM {table}")))
    };
    let baseline = counts();
    let attempt = json!({"title":"Rejected history","category_id":choices.parent,"tag_ids":[choices.ids[2]],"cover_id":1,"attachment_ids":[1],"references":[{"kind":"book","title":"Replacement"}]});
    peer.call(
        "POST",
        ARTICLES,
        updated(&attempt, json!({"content":"Rollback"})),
        500,
    );
    assert_eq!(counts(), baseline);
    peer.call("PATCH", &path, updated(&attempt, revision(key, 1)), 500);
    assert_eq!(counts(), baseline);
    let restored = client.envelope("GET", &path, Null, 200);
    assert_eq!(restored["data"], initial["data"]);
    assert_eq!(restored["related"], initial["related"]);
    db.reject_article_history(false);
}
fn permission(
    client: &mut Session,
    peer: &mut Session,
    db: &Database,
    key: u64,
    query: &str,
    choices: &Choices,
) {
    let path = format!("{ARTICLES}/{key}");
    let [a, b, _] = choices.ids;
    let role = one(db, "SELECT id FROM admin_roles WHERE name='administrator'");
    let revoke = |ability: &str| {
        db.fixture_write(&format!(
            "DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='{ability}'"
        ))
    };
    let restore = |ability: &str| {
        db.fixture_write(&format!(
            "INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'{ability}')"
        ))
    };
    db.fixture_write(&format!("DELETE FROM admin_role_permissions WHERE role_id={role} AND ability IN ('blog.article.create','blog.article.update')"));
    let clear = updated(&revision(key, 1), json!({"tag_ids":[]}));
    peer.call("GET", &format!("{OPTIONS}/tag_ids"), Null, 403);
    assert_eq!(
        get(peer, &format!("{OPTIONS}/tag_ids?filter=1&id={a}")),
        json!([{"id":a,"label":"Lookup A"}])
    );
    assert_eq!(
        client.envelope("GET", &format!("{ARTICLES}{query}"), Null, 200)["meta"]["total"],
        1
    );
    peer.call("PATCH", &path, clear.clone(), 403);
    for ability in ["blog.article.create", "blog.article.update"] {
        restore(ability);
    }
    revoke("blog.tag.view_any");
    peer.call("GET", &format!("{OPTIONS}/tag_ids"), Null, 403);
    peer.call("GET", &format!("{OPTIONS}/tag_ids?filter=1"), Null, 403);
    client.call("GET", &format!("{ARTICLES}{query}"), Null, 422);
    let snapshot = client.envelope("GET", &path, Null, 200);
    for area in ["data", "related"] {
        assert!(snapshot[area].get("tag_ids").is_none());
    }
    let schema = get(peer, "schemas/blog-articles");
    let selects = schema["selects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(selects, ["category_id", "cover_id", "attachment_ids"]);
    let organize = |api: &mut Session| {
        get(api, "schemas/blog-articles")["sections"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"] == "organize")
            .map(|s| s["fields"].clone())
    };
    assert_eq!(organize(peer), Some(json!(["category_id"])));
    revoke("blog.category.view_any");
    assert_eq!(organize(peer), None);
    restore("blog.category.view_any");
    peer.call("PATCH", &path, clear, 403);
    client.call(
        "PATCH",
        &path,
        updated(&revision(key, 1), json!({"title":"Still linked"})),
        200,
    );
    restore("blog.tag.view_any");
    assert_eq!(get(peer, &path)["tag_ids"], json!([a, b]));
    let owner = |table: &str, id, who| {
        db.fixture_write(&format!("UPDATE {table} SET author_id={who} WHERE id={id}"))
    };
    owner("blog_tags", b, 2);
    assert!(get(peer, &path).get("tag_ids").is_none());
    let restricted = format!("?related[tag_ids]={b}");
    assert_eq!(get(peer, &format!("{ARTICLES}{restricted}")), json!([]));
    assert!(!export::grid(client, ARTICLES, &restricted).contains("Lookup draft"));
    owner("blog_categories", choices.category, 2);
    assert_eq!(get(peer, &format!("{ARTICLES}{query}")), json!([]));
    owner("blog_categories", choices.category, 1);
    client.call(
        "PATCH",
        &path,
        updated(&revision(key, 2), json!({"tag_ids":[]})),
        422,
    );
    owner("blog_tags", b, 1);
}
pub(super) fn check(client: &mut Session, peer: &mut Session, db: &Database) {
    let choices = choices(client, peer, db);
    let Choices {
        category,
        parent,
        ids: [a, b, c],
        other,
        hidden,
    } = choices;
    let body = json!({"title":"Lookup draft","content":"Original"});
    for bad in [
        json!({"tag_ids":[a,a]}),
        json!({"tag_ids":[a.to_string()]}),
        json!({"tag_ids":null}),
        json!({"tag_ids":[other]}),
        json!({"tag_ids":(1..14).collect::<Vec<_>>()}),
        json!({"category_id":hidden}),
        json!({"category_id":0}),
        json!({"category_id":[category]}),
    ] {
        peer.call("POST", ARTICLES, updated(&body, bad), 422);
    }
    assert!(
        db.column("SELECT id FROM blog_articles WHERE title='Lookup draft'")
            .is_empty()
    );
    atomic_edit(client, peer, db, &choices);
    let key = insert(
        client,
        ARTICLES,
        updated(
            &body,
            json!({"tag_ids":[b,a],"category_id":category,"references":[{"kind":"book","title":"Guide"}]}),
        ),
    );
    let path = format!("{ARTICLES}/{key}");
    let change = |n, data: Value| updated(&revision(key, n), data);
    let initial = peer.envelope("GET", &path, Null, 200);
    assert_eq!(
        initial["related"]["category_id"],
        json!([{"id":category,"label":"Books"}])
    );
    assert_eq!(
        initial["related"]["tag_ids"],
        json!([{"id":a,"label":"Lookup A"},{"id":b,"label":"Lookup B"}])
    );
    assert_eq!(initial["data"]["tag_ids"], json!([a, b]));
    assert_eq!(initial["data"]["category_id"], category);
    let query = format!("?related[category_id]={category}&related[tag_ids]={a}");
    let filtered = get(peer, &format!("{ARTICLES}{query}"));
    assert_eq!(filtered.as_array().unwrap().len(), 1);
    assert_eq!(filtered[0]["id"], key);
    assert_eq!(
        get(client, &format!("{ARTICLES}{query}&match[title]=missing")),
        json!([])
    );
    assert_eq!(
        get(peer, &format!("{ARTICLES}?related[category_id]={parent}")),
        json!([])
    );
    assert!(export::grid(client, ARTICLES, &query).contains("Lookup draft"));
    assert!(
        !export::grid(client, ARTICLES, &format!("?related[tag_ids]={c}")).contains("Lookup draft")
    );
    assert_eq!(
        get(
            peer,
            &format!("{ARTICLES}?related[category_id]=+{category}+")
        )[0]["id"],
        key
    );
    for invalid in [
        "related=1",
        "related[tag_ids]=0",
        "related[category_id]=%2B1",
        "related[tag_ids][]=1",
        "related[tag_ids]=9223372036854775808",
        "related[title]=1",
        "related[tag_ids]=01",
    ] {
        peer.call("GET", &format!("{ARTICLES}?{invalid}"), Null, 422);
    }
    assert_eq!(
        get(peer, &format!("{OPTIONS}/tag_ids?filter=1&id={other}")),
        json!([])
    );
    peer.call("GET", &format!("{OPTIONS}/tag_ids?filter=0"), Null, 422);
    history_fault(client, peer, db, key, &choices, &initial);
    remove(peer, TAGS, b, 409);
    remove(peer, CATEGORIES, category, 409);
    peer.call("PATCH",&path,change(1,json!({"title":"Another","tag_ids":[c],"references":[{"id":999999,"kind":"book","title":"Invalid"}]})),422);
    assert_eq!(get(client, &path), initial["data"]);
    client.call(
        "PATCH",
        &path,
        change(1, json!({"tag_ids":[other],"references":[]})),
        422,
    );
    assert_eq!(get(peer, &path), initial["data"]);
    permission(client, peer, db, key, &query, &choices);
    peer.call(
        "PATCH",
        &path,
        change(2, json!({"tag_ids":[c,b],"category_id":null})),
        200,
    );
    client.call("PATCH", &path, change(2, json!({"tag_ids":[]})), 409);
    let changed = get(client, &path);
    assert_eq!(changed["tag_ids"], json!([b, c]));
    assert_eq!(changed.get("category_id"), Some(&Null));
    remove(peer, TAGS, a, 200);
    remove(peer, CATEGORIES, category, 200);
    remove(peer, CATEGORIES, parent, 200);
    peer.call("PATCH", &path, change(3, json!({"tag_ids":[]})), 200);
    let tags = || {
        db.column(&format!(
            "SELECT tag_id FROM blog_article_tag WHERE article_id={key}"
        ))
    };
    assert!(tags().is_empty());
    peer.call("PATCH", &path, change(4, json!({"tag_ids":[b]})), 200);
    client.call("DELETE", &path, revision(key, 5), 200);
    assert_eq!(
        get(peer, &format!("{ARTICLES}?related[tag_ids]={b}")),
        json!([])
    );
    assert_eq!(
        get(peer, &format!("{ARTICLES}/trash?related[tag_ids]={b}"))[0]["id"],
        key
    );
    remove(peer, TAGS, b, 409);
    peer.call("POST", &format!("{path}/restore"), revision(key, 6), 200);
    assert_eq!(get(client, &path)["tag_ids"], json!([b]));
    client.call("DELETE", &path, revision(key, 7), 200);
    db.article_reference(true);
    db.fixture_write(&format!("INSERT INTO external_links VALUES ({key})"));
    let force = format!("{path}/force");
    let response = client.envelope("DELETE", &force, revision(key, 8), 409);
    assert!(!response.to_string().contains("external_links"));
    assert_eq!(
        one(
            db,
            &format!("SELECT revision FROM blog_articles WHERE id={key}")
        ),
        "8"
    );
    assert_eq!(tags(), [b.to_string()]);
    assert_eq!(
        one(
            db,
            &format!("SELECT title FROM blog_references WHERE article_id={key}")
        ),
        "Guide"
    );
    db.article_reference(false);
    client.call("DELETE", &force, revision(key, 8), 200);
    assert!(tags().is_empty());
    remove(peer, TAGS, b, 200);
    remove(peer, TAGS, c, 200);
    db.fixture_write(&format!("DELETE FROM blog_tags WHERE id={other}"));
    db.fixture_write(&format!("DELETE FROM blog_categories WHERE id={hidden}"));
}
