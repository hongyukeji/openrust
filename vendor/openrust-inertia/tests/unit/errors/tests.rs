use serde_json::json;

use super::*;

fn bags() -> ErrorBags {
    let mut bags = ErrorBags::default();
    bags.add(
        "default",
        ValidationErrors::from_iter([("name", "Required."), ("name", "Too short.")]),
    );
    bags
}

#[test]
fn the_default_bag_is_shared_on_its_own() {
    assert_eq!(bags().to_prop(None, false), json!({ "name": "Required." }));
    assert_eq!(
        bags().to_prop(None, true),
        json!({ "name": ["Required.", "Too short."] })
    );
}

#[test]
fn the_default_bag_is_scoped_to_the_requested_error_bag() {
    assert_eq!(
        bags().to_prop(Some("createUser"), false),
        json!({ "createUser": { "name": "Required." } })
    );
}

#[test]
fn named_bags_are_shared_by_name() {
    let mut bags = ErrorBags::default();
    bags.add("login", ValidationErrors::new().with("email", "Invalid."));

    assert_eq!(bags.to_prop(None, false), json!({ "login": { "email": "Invalid." } }));
}
