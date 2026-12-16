use super::TestResponse;
use serde_json::json;

#[test]
fn only_an_unresolved_guard_uses_the_web_session_key() {
    let response = || {
        let (parts, _) = ::http::Response::new(()).into_parts();
        TestResponse::from_parts(parts, Default::default(), std::time::SystemTime::now())
    };
    let session = json!({"_auth":{"web":{"id":"001"}}});
    response()
        .with_session(session.clone(), None)
        .assert_authenticated();
    response()
        .with_session(session, Some("login_staff".into()))
        .assert_guest();
}
