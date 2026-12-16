use super::*;

#[test]
fn parses_delay_and_http_dates_without_wall_clock() {
    let parse = |value| RetryAfter::from_header(&HeaderValue::from_static(value));
    assert_eq!(parse("00030"), Some(RetryAfter::Seconds(30)));
    assert_eq!(
        parse("Sun, 06 Nov 1994 08:49:37 GMT"),
        Some(RetryAfter::Timestamp(784_111_777))
    );
    assert_eq!(
        parse("Sunday, 06-Nov-94 08:49:37 GMT"),
        parse("Sun Nov  6 08:49:37 1994")
    );
    assert_eq!(parse("-1"), None);
    assert_eq!(parse("1, 2"), None);
    assert_eq!(parse("9223372036854775808"), None);
    assert_eq!(RetryAfter::Seconds(30).earliest_at(100), 130);
    assert_eq!(RetryAfter::Timestamp(400).earliest_at(100), 400);
    assert_eq!(RetryAfter::Seconds(30).earliest_at(i64::MAX), i64::MAX);
}
