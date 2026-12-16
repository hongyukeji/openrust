use serde_json::json;

use super::*;

#[test]
fn a_minimal_page_only_has_the_required_fields() {
    let page = Page {
        component: "Home".into(),
        url: "/".into(),
        version: "1".into(),
        ..Page::default()
    };

    assert_eq!(
        serde_json::to_value(&page).unwrap(),
        json!({ "component": "Home", "props": {}, "url": "/", "version": "1" })
    );
}

#[test]
fn metadata_serializes_in_protocol_order() {
    let mut page = Page::default();
    page.metadata.once_props.insert(
        "plans".into(),
        OnceState {
            prop: "plans".into(),
            expires_at: None,
        },
    );
    page.metadata.merge_props.push("posts".into());
    page.metadata.live_props.insert("order".into(), LiveState::default());
    page.clear_history = true;

    let json = serde_json::to_string(&page).unwrap();

    assert!(json.find("mergeProps") < json.find("onceProps"));
    assert!(json.find("onceProps") < json.find("liveProps"));
    assert!(json.find("liveProps") < json.find("clearHistory"));
    assert!(json.contains(r#""expiresAt":null"#));
}

#[test]
fn round_trips_through_json() {
    let page: Page = serde_json::from_value(json!({
        "component": "Users/Index",
        "props": { "users": [] },
        "url": "/users",
        "version": "1",
        "deferredProps": { "default": ["stats"] },
        "scrollProps": {
            "users": { "pageName": "page", "previousPage": null, "nextPage": 2, "currentPage": 1, "reset": false }
        },
    }))
    .unwrap();

    assert_eq!(page.metadata.deferred_props["default"], ["stats"]);
    assert_eq!(page.metadata.scroll_props["users"].metadata.next_page, Some(json!(2)));
}
