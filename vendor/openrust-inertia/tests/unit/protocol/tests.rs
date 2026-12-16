use http::HeaderName;

use super::*;

fn request(method: Method, headers: &[(&'static str, &'static str)]) -> Request {
    let headers = headers
        .iter()
        .map(|(name, value)| (HeaderName::from_static(name), value.parse().unwrap()))
        .collect();

    Request::new(method, &"/users".parse().unwrap(), headers)
}

fn parts(status: StatusCode, location: Option<&'static str>) -> response::Parts {
    let mut response = HttpResponse::default();
    *response.status_mut() = status;
    if let Some(location) = location {
        response
            .headers_mut()
            .insert(header::LOCATION, HeaderValue::from_static(location));
    }
    response.into_parts().0
}

#[test]
fn outdated_clients_reload_the_page() {
    let config = Config::new().version("2");
    let request = request(
        Method::GET,
        &[("x-inertia", "true"), ("x-inertia-version", "1"), ("host", "app.test")],
    );

    let response = before(&request, &config).unwrap();

    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(response.headers()["x-inertia-location"], "http://app.test/users");
    assert_eq!(response.headers()["x-inertia-version"], "2");
}

#[test]
fn only_get_visits_are_checked_for_outdated_assets() {
    let config = Config::new().version("2");

    assert!(before(&request(Method::POST, &[("x-inertia", "true")]), &config).is_none());
    assert!(before(&request(Method::GET, &[]), &config).is_none());
}

#[test]
fn redirects_after_mutations_become_see_other() {
    let mut response = parts(StatusCode::FOUND, Some("/users"));

    assert!(after(&request(Method::PUT, &[("x-inertia", "true")]), &mut response, true).is_none());
    assert_eq!(response.status, StatusCode::SEE_OTHER);
    assert_eq!(response.headers["vary"], "X-Inertia");

    let query = Method::from_bytes(b"QUERY").unwrap();
    let mut response = parts(StatusCode::FOUND, Some("/users"));
    after(&request(query, &[("x-inertia", "true")]), &mut response, true);
    assert_eq!(response.status, StatusCode::SEE_OTHER);

    let mut response = parts(StatusCode::FOUND, Some("/users"));
    after(&request(Method::POST, &[("x-inertia", "true")]), &mut response, true);
    assert_eq!(response.status, StatusCode::FOUND);
}

#[test]
fn redirects_with_fragments_become_conflicts() {
    let request = request(Method::POST, &[("x-inertia", "true")]);
    let replacement = after(&request, &mut parts(StatusCode::FOUND, Some("/users#top")), true).unwrap();

    assert_eq!(replacement.status(), StatusCode::CONFLICT);
    assert_eq!(replacement.headers()["x-inertia-redirect"], "/users#top");
}

#[test]
fn empty_responses_redirect_back() {
    let request = request(Method::PATCH, &[("x-inertia", "true"), ("referer", "/users/1/edit")]);
    let replacement = after(&request, &mut parts(StatusCode::OK, None), true).unwrap();

    assert_eq!(replacement.status(), StatusCode::SEE_OTHER);
    assert_eq!(replacement.headers()["location"], "/users/1/edit");
}

#[test]
fn plain_requests_only_gain_the_vary_header() {
    let mut response = parts(StatusCode::FOUND, Some("/users#top"));

    assert!(after(&request(Method::PUT, &[]), &mut response, true).is_none());
    assert_eq!(response.status, StatusCode::FOUND);
    assert_eq!(response.headers["vary"], "X-Inertia");
}
