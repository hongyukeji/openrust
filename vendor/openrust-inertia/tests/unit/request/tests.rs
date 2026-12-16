use super::*;

fn request(headers: &[(&'static str, &'static str)]) -> Request {
    let headers = headers
        .iter()
        .map(|(name, value)| (HeaderName::from_static(name), value.parse().unwrap()))
        .collect();

    Request::new(Method::GET, &"/users?page=2".parse().unwrap(), headers)
}

#[test]
fn parses_the_protocol_headers() {
    let request = request(&[
        ("host", "example.com"),
        ("x-inertia", "true"),
        ("x-inertia-partial-component", "Users/Index"),
        ("x-inertia-partial-data", "users, stats,"),
        ("x-inertia-reset", "users"),
    ]);

    assert!(request.is_inertia());
    assert_eq!(request.url(), "/users?page=2");
    assert_eq!(request.path(), "/users");
    assert_eq!(request.full_url(), "http://example.com/users?page=2");
    assert!(request.is_partial_reload_of("Users/Index"));
    assert_eq!(request.only(), Some(&["users".to_owned(), "stats".to_owned()][..]));
    assert_eq!(request.except(), None);
    assert_eq!(request.reset(), ["users"]);
}

#[test]
fn a_plain_request_is_not_an_inertia_visit() {
    let request = request(&[]);

    assert!(!request.is_inertia());
    assert_eq!(request.partial_component(), None);
    assert_eq!(request.full_url(), "http://localhost/users?page=2");
}

#[test]
fn prefetch_headers_are_read_in_any_case() {
    assert!(request(&[("purpose", "prefetch")]).is_prefetch());
    assert!(request(&[("purpose", "Prefetch")]).is_prefetch());
    assert!(request(&[("sec-purpose", "prefetch")]).is_prefetch());
    assert!(request(&[("x-moz", "PREFETCH")]).is_prefetch());
    assert!(!request(&[("purpose", "prerender")]).is_prefetch());
    assert!(!request(&[]).is_prefetch());
}
