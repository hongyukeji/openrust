use super::*;

const HTML: &str = r#"<html><body><script data-page="app" type="application/json">{"component":"Home","props":{"user":{"name":"Taylor","roles":["admin"]}},"url":"\/","version":"1"}</script><div id="app"></div></body></html>"#;

#[test]
fn reads_pages_from_html_documents() {
    AssertablePage::from_body(HTML)
        .component("Home")
        .url("/")
        .has("user.name")
        .equals("user.roles.0", "admin")
        .has_count("user.roles", 1)
        .missing("user.email");
}

fn failure(assertion: impl FnOnce(&AssertablePage)) -> String {
    let page = AssertablePage::from_body(
        r#"{"component":"Error","props":{"status":404,"message":"Not Found"},"url":"/users/1","version":"1"}"#,
    );
    let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| assertion(&page)))
        .expect_err("the assertion should fail");

    panic.downcast_ref::<String>().cloned().unwrap_or_default()
}

#[test]
fn page_failures_show_the_props_that_explain_them() {
    let props = "{\n  \"status\": 404,\n  \"message\": \"Not Found\"\n}";

    assert_eq!(
        failure(|page| {
            page.component("Users/Show");
        }),
        format!("expected the Inertia page component `Users/Show`, but it's `Error`\n\n{props}")
    );
    assert_eq!(
        failure(|page| {
            page.url("/users/2");
        }),
        format!("expected the Inertia page URL `/users/2`, but it's `/users/1`\n\n{props}")
    );
    assert_eq!(
        failure(|page| {
            page.version("2");
        }),
        format!("expected the Inertia asset version `2`, but it's `1`\n\n{props}")
    );
}

const USERS: &str =
    r#"{"component":"Users/Index","props":{"users":[],"filters":{}},"url":"/users?page=2","version":"abc"}"#;

/// A page whose reloads respond with the given body, and the reloads it sent.
fn reloading_to(body: &'static str) -> (AssertablePage, Arc<std::sync::Mutex<Vec<ReloadRequest>>>) {
    let sent: Arc<std::sync::Mutex<Vec<ReloadRequest>>> = Arc::default();
    let page = AssertablePage::from_body(USERS).reloads_with({
        let sent = Arc::clone(&sent);
        move |reload| {
            sent.lock().unwrap().push(reload);
            async move { AssertablePage::from_body(body) }
        }
    });

    (page, sent)
}

fn headers(reload: &ReloadRequest) -> Vec<(&str, &str)> {
    let mut headers: Vec<_> = reload
        .headers()
        .iter()
        .map(|(name, value)| (name.as_str(), value.to_str().unwrap()))
        .collect();
    headers.sort_unstable();
    headers
}

#[tokio::test]
async fn reloads_are_inertia_visits_to_the_page() {
    let (page, sent) = reloading_to(USERS);

    page.reload().await;
    page.reload_only(&["users", "filters"]).await;
    page.reload_except(&["filters.sort"]).await;

    let sent = sent.lock().unwrap();
    assert!(sent.iter().all(|reload| reload.url() == "/users?page=2"));
    assert_eq!(headers(&sent[0]), [("x-inertia", "true"), ("x-inertia-version", "abc")]);
    assert_eq!(
        headers(&sent[1]),
        [
            ("x-inertia", "true"),
            ("x-inertia-partial-component", "Users/Index"),
            ("x-inertia-partial-data", "users,filters"),
            ("x-inertia-version", "abc"),
        ]
    );
    assert_eq!(
        headers(&sent[2]),
        [
            ("x-inertia", "true"),
            ("x-inertia-partial-component", "Users/Index"),
            ("x-inertia-partial-except", "filters.sort"),
            ("x-inertia-version", "abc"),
        ]
    );
}

/// The panic message of a reload, and the line it names.
async fn reload_failure(reload: impl Future<Output = AssertablePage> + Send + 'static) -> (String, u32) {
    let panic = tokio::spawn(reload)
        .await
        .expect_err("the reload should fail")
        .into_panic();
    let message = panic.downcast_ref::<String>().cloned().unwrap_or_default();
    let (message, location) = message.rsplit_once("\n\nat ").expect("the failure names its location");
    let line = location
        .strip_prefix(concat!(file!(), ":"))
        .expect("the location is in the test");

    (message.to_owned(), line.split(':').next().unwrap().parse().unwrap())
}

#[tokio::test]
async fn reloads_fail_when_the_reloaded_page_differs() {
    let (page, _) =
        reloading_to(r#"{"component":"Error","props":{"status":409},"url":"/users?page=2","version":"abc"}"#);
    let line = line!() + 1;
    let (message, at) = reload_failure(page.reload()).await;

    assert_eq!(
        message,
        "expected the reloaded Inertia page component `Users/Index`, but it's `Error`\n\n{\n  \"status\": 409\n}"
    );
    assert_eq!(at, line);

    let (page, _) =
        reloading_to(r#"{"component":"Users/Index","props":{"users":[]},"url":"/users?page=2","version":"abc"}"#);
    let (message, _) = reload_failure(page.reload_only(&["users", "filters"])).await;
    assert_eq!(
        message,
        "expected the reloaded Inertia page to have prop `filters`\n\n{\n  \"users\": []\n}"
    );

    let (message, _) = reload_failure(page.reload_except(&["users"])).await;
    assert_eq!(
        message,
        "expected the reloaded Inertia page not to have prop `users`\n\n{\n  \"users\": []\n}"
    );
}

const POSTS: &str = r#"{"component":"Posts/Index","props":{"posts":[{"id":1,"title":"Hello","author":{"name":"Taylor","email":"taylor@example.com"}},{"id":2,"title":"World","author":{"name":"Abigail","email":"abigail@example.com"}}],"tags":["rust","laravel"],"total":2},"url":"/posts","version":"1","flash":{"toast":{"message":"Saved!"}}}"#;

/// The message of the assertion's failure on the posts page.
fn posts_failure(assertion: impl FnOnce(&AssertablePage)) -> String {
    let page = AssertablePage::from_body(POSTS);
    let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| assertion(&page)))
        .expect_err("the assertion should fail");

    panic.downcast_ref::<String>().cloned().unwrap_or_default()
}

#[test]
fn scopes_assert_on_every_prop_they_contain() {
    AssertablePage::from_body(POSTS)
        .first("posts", |post| {
            post.equals("id", 1)
                .has("title")
                .scope("author", |author| author.equals("name", "Taylor").has("email"))
        })
        .each("posts", |post| {
            post.has("author.email").missing("author.password").etc()
        })
        .scope("tags", |tags| tags.equals("0", "rust").etc());

    let message = posts_failure(|page| {
        page.first("posts", |post| {
            post.equals("id", 1).scope("author", |author| author.has("name").etc())
        });
    });
    assert_eq!(
        message.split_once("\n\n").unwrap().0,
        "unexpected props in Inertia prop `posts.0`: `title`. Assert on them, or call `etc()` to allow them"
    );

    let message = posts_failure(|page| {
        page.each("posts", |post| post.equals("author.name", "Taylor").etc());
    });
    assert!(
        message.contains("unexpected value of Inertia prop `posts.1.author.name`"),
        "{message}"
    );

    let message = posts_failure(|page| {
        page.scope("total", |total| total.etc());
    });
    assert_eq!(
        message,
        "expected Inertia prop `total` to be an array or object, but it's 2"
    );
}

#[test]
fn props_can_be_checked_by_type_and_closure() {
    AssertablePage::from_body(POSTS)
        .satisfies("total", |total: u64| total == 2)
        .satisfies("posts.0.author", |author: serde_json::Map<String, Value>| {
            author.len() == 2
        })
        .contains("tags", "rust")
        .contains("posts.1", "World")
        .has_any(&["missing", "tags"])
        .has_count_in("posts", 1..=2)
        .has_count_in("tags", 2..);

    assert!(
        posts_failure(|page| {
            page.satisfies("total", |total: String| !total.is_empty());
        })
        .starts_with("expected Inertia prop `total` to read as `alloc::string::String`: invalid type: integer `2`"),
    );
    assert_eq!(
        posts_failure(|page| {
            page.satisfies("total", |total: u64| total > 2);
        }),
        "Inertia prop `total` failed the check: 2"
    );
    assert_eq!(
        posts_failure(|page| {
            page.contains("tags", "php");
        }),
        "expected Inertia prop `tags` to contain \"php\"\n\n[\n  \"rust\",\n  \"laravel\"\n]"
    );
    assert!(
        posts_failure(|page| {
            page.has_any(&["users", "comments"]);
        })
        .starts_with("expected the Inertia page to have one of props `users`, `comments`"),
    );
    assert_eq!(
        posts_failure(|page| {
            page.has_count_in("posts", 3..=5);
        }),
        "expected Inertia prop `posts` to have 3..=5 items, but it has 2"
    );
    assert_eq!(
        posts_failure(|page| {
            page.has_count("tags", 3);
        }),
        "expected Inertia prop `tags` to have 3 items, but it has 2"
    );
}

#[test]
fn flash_data_is_read_by_path() {
    AssertablePage::from_body(POSTS)
        .flash("toast.message", "Saved!")
        .has_flash("toast")
        .missing_flash("toast.level")
        .missing_flash("error");

    assert_eq!(
        posts_failure(|page| {
            page.has_flash("error");
        }),
        "expected the Inertia page to have flash data `error`\n\n{\n  \"toast\": {\n    \"message\": \"Saved!\"\n  }\n}"
    );
}

#[test]
fn preserved_big_integers_read_as_numbers() {
    let body = r#"{"component":"Orders/Show","props":{"order":{"id":{"$bigint":"9007199254740993"}}},"url":"/","version":"1","preserveBigIntegers":true,"flash":{"refund":{"$bigint":"-9007199254740993"}}}"#;

    AssertablePage::from_body(body)
        .equals("order.id", 9_007_199_254_740_993_u64)
        .flash("refund", -9_007_199_254_740_993_i64);
}

#[test]
fn components_must_have_a_page_file_in_the_pages_directory() {
    let pages = std::env::temp_dir().join(format!("inertia-pages-{}", std::process::id()));
    std::fs::create_dir_all(pages.join("Posts")).unwrap();
    std::fs::write(pages.join("Posts/Index.vue"), "").unwrap();

    AssertablePage::from_body(POSTS)
        .pages_in(&pages)
        .component("Posts/Index");
    let page = AssertablePage::from_body(&POSTS.replace("Posts/Index", "Posts/Indx")).pages_in(&pages);
    let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        page.component("Posts/Indx");
    }))
    .expect_err("the page file is missing");
    std::fs::remove_dir_all(&pages).unwrap();

    assert_eq!(
        panic.downcast_ref::<String>().unwrap(),
        &format!(
            "the Inertia page component `Posts/Indx` has no page file in {}, such as `Posts/Indx.tsx` or `Posts/Indx.vue`",
            pages.display()
        )
    );
}

#[tokio::test]
async fn deferred_props_load_with_a_partial_reload() {
    let deferred = r#"{"component":"Users/Index","props":{"users":[],"filters":{}},"url":"/users?page=2","version":"abc","deferredProps":{"default":["stats"],"sidebar":["teams","tags"]}}"#;
    let loaded =
        r#"{"component":"Users/Index","props":{"stats":1,"teams":[],"tags":[]},"url":"/users?page=2","version":"abc"}"#;
    let sent: Arc<std::sync::Mutex<Vec<ReloadRequest>>> = Arc::default();
    let page = AssertablePage::from_body(deferred).reloads_with({
        let sent = Arc::clone(&sent);
        move |reload| {
            sent.lock().unwrap().push(reload);
            async move { AssertablePage::from_body(loaded) }
        }
    });

    page.load_deferred_props().await.equals("stats", 1);
    page.load_deferred_groups(&["sidebar"]).await.has("teams");

    let sent = sent.lock().unwrap();
    assert_eq!(sent[0].headers()["x-inertia-partial-data"], "stats,teams,tags");
    assert_eq!(sent[1].headers()["x-inertia-partial-data"], "teams,tags");
}
