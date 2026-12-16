use super::*;

#[test]
fn selects_scheme_and_normalizes_exclusions_on_host_boundaries() {
    let map = ProxyMap::new(
        Some("egress-http".into()),
        Some("egress-tls".into()),
        vec![
            ".example.net".into(),
            "example.org".into(),
            "127.0.0.1".into(),
            "::1".into(),
        ],
    );
    let select = |url| map.select(&Url::parse(url).unwrap()).unwrap();
    assert_eq!(select("http://outside.invalid"), Some("egress-http"));
    assert_eq!(select("https://outside.invalid"), Some("egress-tls"));
    assert_eq!(select("https://EXAMPLE.ORG:8443/"), None);
    assert_eq!(select("https://a.example.org./"), None);
    assert_eq!(select("https://a.example.net/"), None);
    assert_eq!(select("https://example.net/"), Some("egress-tls"));
    assert_eq!(select("https://notexample.org/"), Some("egress-tls"));
    assert_eq!(select("https://example.org.invalid/"), Some("egress-tls"));
    assert_eq!(select("https://127.0.0.1:8443/"), None);
    assert_eq!(select("https://[::1]:8443/"), None);
    let all = ProxyMap::new(None, Some("egress-tls".into()), vec!["*".into()]);
    assert_eq!(
        all.select(&Url::parse("https://outside.invalid").unwrap())
            .unwrap(),
        None
    );
}

#[test]
fn rejects_invalid_names_and_rules_even_on_excluded_targets() {
    let url = Url::parse("https://example.test").unwrap();
    for invalid in [
        "",
        "example.test/path",
        "https://example.test",
        "example.test:443",
        "*example.test",
    ] {
        let map = ProxyMap::new(
            None,
            Some("egress".into()),
            vec!["*".into(), invalid.into()],
        );
        assert!(
            matches!(map.select(&url), Err(Error::InvalidConfig("proxy.no"))),
            "{invalid}"
        );
    }
    let map = ProxyMap::new(None, Some("http://proxy.invalid".into()), vec!["*".into()]);
    assert!(matches!(
        map.select(&url),
        Err(Error::InvalidConfig("proxy"))
    ));
}
