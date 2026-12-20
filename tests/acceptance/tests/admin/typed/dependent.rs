use super::{Session, http};
use acceptance::{run, source};
use serde_json::{Value, Value::Null, json};
use std::{collections::BTreeSet, process::Command};

const ARTICLE: &str = "blog-articles";
const OPTIONS: &str = "blog-articles/options/sub_id";
fn category(api: &mut Session, name: &str, parent: u64) -> u64 {
    api.call(
        "POST",
        "blog-categories",
        json!({"name":name,"parent_id":parent}),
        201,
    )["id"]
        .as_u64()
        .unwrap()
}
fn choices(api: &mut Session, id: u64, query: &str) -> BTreeSet<u64> {
    api.call("GET", &format!("{OPTIONS}?source={id}{query}"), Null, 200)
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["id"].as_u64().unwrap())
        .collect()
}
pub(super) fn check(server: &http::Server, spec: &Value) {
    let parameters = spec["paths"]["/blog-articles/options/sub_id"]["get"]["parameters"]
        .as_array()
        .unwrap();
    assert!(parameters.iter().any(|p| p["name"] == "source"
        && p["required"] == true
        && p["x-admin-depends-on"] == "category_id"));
    let mut api = Session::login(server, "admin");
    let a = category(&mut api, "Library", 0);
    let b = category(&mut api, "Garden", 0);
    let a1 = category(&mut api, "Alpha", a);
    let a2 = category(&mut api, "Beta", a);
    let b1 = category(&mut api, "Basil", b);
    for (query, status) in [
        ("", 422),
        ("?source=0", 422),
        ("?source=999999", 404),
        (&format!("?source={a}&parent=0"), 422),
    ] {
        api.call("GET", &format!("{OPTIONS}{query}"), Null, status);
    }
    api.call(
        "GET",
        &format!("{ARTICLE}/options/category_id?source={a}"),
        Null,
        422,
    );
    assert_eq!(choices(&mut api, a, ""), BTreeSet::from([a1, a2]));
    assert_eq!(choices(&mut api, a, "&search=B"), BTreeSet::from([a2]));
    assert!(choices(&mut api, a, &format!("&id={b1}")).is_empty());
    assert_eq!(choices(&mut api, b, ""), BTreeSet::from([b1]));
    let mut data = json!({"title":"Dependent","content":"Article","formats":["pdf"],"sub_id":a1});
    api.call("POST", ARTICLE, data.clone(), 422);
    data["category_id"] = json!(b);
    api.call("POST", ARTICLE, data.clone(), 422);
    data["category_id"] = json!(a);
    let key = api.call("POST", ARTICLE, data, 201)["id"].as_u64().unwrap();
    let path = format!("{ARTICLE}/{key}");
    let patch = |api: &mut Session, version: u64, status: u16, mut fields: Value| {
        fields["versions"] = json!({(key.to_string()):version});
        api.call("PATCH", &path, fields, status);
    };
    let read = |api: &mut Session| {
        let row = api.call("GET", &path, Null, 200);
        json!([row["category_id"], row["sub_id"], row["revision"]])
    };
    for invalid in [
        json!({"category_id":b}),
        json!({"category_id":null}),
        json!({"sub_id":b1}),
    ] {
        patch(&mut api, 1, 422, invalid);
    }
    assert_eq!(read(&mut api), json!([a, a1, 1]));
    patch(&mut api, 1, 200, json!({"sub_id":a2}));
    patch(&mut api, 2, 200, json!({"category_id":b,"sub_id":b1}));
    assert_eq!(read(&mut api), json!([b, b1, 3]));
    patch(&mut api, 3, 200, json!({"category_id":null,"sub_id":null}));
    assert_eq!(read(&mut api), json!([null, null, 4]));
    let schema = api.call("GET", "schemas/blog-articles", Null, 200);
    let child = schema["selects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "sub_id")
        .unwrap();
    assert_eq!(child["depends_on"], "category_id");
    assert_eq!(child["tree"], false);
    assert!(
        run(
            Command::new("node")
                .current_dir(source())
                .arg("tests/admin/dependent.mjs")
                .arg(format!("http://localhost:{}/admin", server.address.port()))
                .args([key, b, b1].map(|v| v.to_string())),
            90
        )
        .success()
    );
    assert_eq!(read(&mut api), json!([b, b1, 5]));
}
