use openrust::{
    support::{
        Date as DateValue, DateError,
        facades::{App, Date, Facade},
    },
    testing::TestApp,
};
use serde_json::{Value, json};
async fn app() -> TestApp {
    let mut app = TestApp::create(|b| {
        b.with_config(|_, _| Ok([("app".into(), json!({"timezone":"UTC"}))].into()))
    })
    .unwrap();
    app.boot().await.unwrap();
    app
}
#[tokio::test]
async fn actual_original_format_creators_cover_mock_timezone_resets_strictness_and_nul_errors() {
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("fixtures/date/format-creation-contract.json")).unwrap();
    assert_eq!(cases.len(), 276);
    let app = app().await;
    App::set_facade_application(Some(app.app()), async {
        let mock = Date::parse(
            "2024-03-10 08:09:10.123456",
            Some(DateValue::timezone("America/New_York").unwrap()),
        )
        .unwrap();
        Date::set_test_now(Some(mock)).unwrap();
        let factory = Date::get_facade_root().unwrap();
        assert!(Date::is_strict_mode_enabled().unwrap());
        for case in cases {
            Date::use_strict_mode(case["strict"].as_bool().unwrap()).unwrap();
            assert_eq!(factory.is_strict_mode_enabled(), case["strict"]);
            let zone = case["timezone"]
                .as_str()
                .map(|zone| DateValue::timezone(zone).unwrap());
            let format = case["format"].as_str().unwrap();
            let input = case["input"].as_str().unwrap();
            let result = if case["method"] == "createFromFormat" {
                Date::create_from_format(format, input, zone.clone())
            } else {
                Date::raw_create_from_format(format, input, zone.clone())
            };
            let direct = if case["method"] == "createFromFormat" {
                factory.create_from_format(format, input, zone)
            } else {
                factory.raw_create_from_format(format, input, zone)
            };
            if case["result"].get("error").is_some() {
                assert_eq!(result, Err(DateError::InvalidExpression), "{case}");
                assert!(direct.is_err());
            } else if case["result"].is_null() {
                assert_eq!(result, Ok(None), "{case}");
                assert_eq!(direct, Ok(None));
            } else {
                let date = result
                    .unwrap_or_else(|e| panic!("{case}: {e}"))
                    .unwrap_or_else(|| panic!("{case}: None"));
                assert_eq!(
                    date.format("Y-m-d H:i:s.uP").unwrap(),
                    case["result"]["date"],
                    "{case}"
                );
                assert_eq!(date.timezone_name(), case["result"]["zone"], "{case}");
                assert_eq!(
                    direct.unwrap().unwrap().format("Y-m-d H:i:s.uP").unwrap(),
                    case["result"]["date"]
                );
            }
        }
        Date::use_strict_mode(None).unwrap();
        assert!(Date::is_strict_mode_enabled().unwrap());
    })
    .await;
}
#[tokio::test]
async fn formatted_minutes_and_seconds_require_two_digits() {
    let app = app().await;
    App::set_facade_application(Some(app.app()), async {
        for (format, input) in [
            ("!i", "7"),
            ("!s", "7"),
            ("!G:i:s", "1:7:09"),
            ("!G:i:s", "1:07:9"),
        ] {
            assert_eq!(
                Date::create_from_format(format, input, None),
                Err(DateError::InvalidExpression),
                "{format}: {input}"
            );
        }
        for (format, input, expected) in [
            ("!i", "07", "00:07:00"),
            ("!s", "07", "00:00:07"),
            ("!G:i:s", "1:07:09", "01:07:09"),
        ] {
            let date = Date::raw_create_from_format(format, input, None)
                .unwrap()
                .unwrap();
            assert_eq!(date.format("H:i:s").unwrap(), expected);
        }
    })
    .await;
}

#[tokio::test]
async fn formatted_meridians_apply_in_scan_order() {
    let factory = openrust::support::DateFactory::default();
    factory.use_strict_mode(false);
    let zone = DateValue::timezone("UTC").unwrap();
    for (format, input, expected) in [
        ("!h:i A", "00:15 AM", Some("1970-01-01 00:15:00")),
        ("!g:i a", "0:15 pm", Some("1970-01-01 12:15:00")),
        ("!H:i A", "13:15 AM", Some("1970-01-01 13:15:00")),
        ("!H:i A", "13:15 PM", Some("1970-01-02 01:15:00")),
        ("!A h:i", "PM 03:30", Some("1970-01-01 03:30:00")),
        ("A h:i", "PM 03:30", None),
        ("|a", "pm", Some("1970-01-01 12:00:00")),
        ("!h A H", "03 PM 20", Some("1970-01-01 20:00:00")),
        ("!h A!", "03 PM", Some("1970-01-01 00:00:00")),
        ("!h AX", "03 PM+2024", Some("2024-01-01 15:00:00")),
        ("!h a", "03 _p.m.", Some("1970-01-01 15:00:00")),
        ("!h a", "03 p.m", None),
        ("!h a", "13 pm", None),
    ] {
        let date = factory
            .raw_create_from_format(format, input, Some(zone.clone()))
            .unwrap();
        let actual = date.map(|date| date.format("Y-m-d H:i:s").unwrap());
        assert_eq!(actual.as_deref(), expected, "{format}: {input}");
    }
}

#[tokio::test]
async fn formatted_dates_require_remaining_input_for_space_tokens() {
    let factory = openrust::support::DateFactory::default();
    factory.use_strict_mode(false);
    let zone = DateValue::timezone("UTC").unwrap();
    for (format, input, expected) in [
        ("!Y ", "2024", None),
        ("!Y +", "2024", None),
        ("!Y  !", "2024 ", None),
        ("!Y ", "2024 ", Some("2024-01-01")),
        ("!Y m", "202402", Some("2024-02-01")),
        ("!Y+", "2024", Some("2024-01-01")),
        ("!Y!", "2024", Some("1970-01-01")),
        ("Y|", "2024", Some("2024-01-01")),
    ] {
        let date = factory
            .raw_create_from_format(format, input, Some(zone.clone()))
            .unwrap();
        let actual = date.map(|date| date.format("Y-m-d").unwrap());
        assert_eq!(actual.as_deref(), expected, "{format:?}: {input:?}");
    }
}

#[tokio::test]
async fn formatted_day_of_year_normalizes_before_later_fields() {
    let factory = openrust::support::DateFactory::default();
    factory.use_strict_mode(false);
    let zone = DateValue::timezone("UTC").unwrap();
    for (format, input, expected) in [
        ("!Y-z-d", "2024-059-02", Some("2024-02-02 00:00:00")),
        ("!Y-z-m", "2024-059-03", Some("2024-03-29 00:00:00")),
        ("!Y-z Y", "2023-365 2020", Some("2020-01-01 00:00:00")),
        ("!Y-z", "2024-059", Some("2024-02-29 00:00:00")),
        ("!Y-z", "2023-365", Some("2024-01-01 00:00:00")),
        ("z", "59", None),
        ("!z", "59", Some("1970-03-01 00:00:00")),
        ("!Y H z d", "2024 25 59 02", Some("2024-03-02 01:00:00")),
    ] {
        let date = factory
            .raw_create_from_format(format, input, Some(zone.clone()))
            .unwrap();
        let actual = date.map(|date| date.format("Y-m-d H:i:s").unwrap());
        assert_eq!(actual.as_deref(), expected, "{format}: {input}");
    }
}

#[tokio::test]
async fn formatted_month_names_leave_literals_for_following_tokens() {
    let factory = openrust::support::DateFactory::default();
    factory.use_strict_mode(false);
    let zone = DateValue::timezone("UTC").unwrap();
    for (format, input, expected) in [
        ("!Y-M-d", "2024-Jan.-01", None),
        ("!Y-M.-d", "2024-Jan.-01", Some("2024-01-01")),
        ("!Y-F.-d", "2024-September.-01", Some("2024-09-01")),
        ("!Y-M-d", "2024-I-01", Some("2024-01-01")),
        ("!Y-M-d", "2024-Sept-01", Some("2024-09-01")),
        (r"!M\é", "Jané", Some("1970-01-01")),
        ("!M", "Jané", None),
    ] {
        let date = factory
            .raw_create_from_format(format, input, Some(zone.clone()))
            .unwrap();
        let actual = date.map(|date| date.format("Y-m-d").unwrap());
        assert_eq!(actual.as_deref(), expected, "{format}: {input}");
    }
}

#[tokio::test]
async fn formatted_weekdays_leave_separators_for_following_tokens() {
    let factory = openrust::support::DateFactory::default();
    factory.use_strict_mode(false);
    let zone = DateValue::timezone("UTC").unwrap();
    for (format, input, expected) in [
        ("!Y-m-d D", "2024-01-01 tue.", None),
        ("!Y-m-d D.", "2024-01-01 tue.", Some("2024-01-02")),
        ("!Y-m-d (l)", "2024-01-01 (Thursday)", Some("2024-01-04")),
        (
            "!Y-m-d l/l",
            "2024-01-01 Tuesday/Friday",
            Some("2024-01-05"),
        ),
        ("!Y-m-d D", "2024-01-02 Mondays", Some("2024-01-08")),
        ("!Y-m-d l", "2024-01-01 Monday", Some("2024-01-01")),
        (r"!Y-m-d D\!", "2024-01-01 Tue!", None),
    ] {
        let date = factory
            .raw_create_from_format(format, input, Some(zone.clone()))
            .unwrap();
        let actual = date.map(|date| date.format("Y-m-d").unwrap());
        assert_eq!(actual.as_deref(), expected, "{format}: {input}");
    }
}

#[tokio::test]
async fn formatted_named_timezones_leave_colons_for_following_tokens() {
    let factory = openrust::support::DateFactory::default();
    factory.use_strict_mode(false);
    let zone = DateValue::timezone("UTC").unwrap();
    for (format, input, expected) in [
        ("!Y-m-d e:H", "2024-01-01 UTC:13", Some("13:00:00 UTC")),
        ("!Y-m-d T:H", "2024-01-01 EST:13", Some("13:00:00 EST")),
        (
            "!Y-m-d e:H",
            "2024-01-01 America/New_York:13",
            Some("13:00:00 America/New_York"),
        ),
        (
            "!Y-m-d e:H",
            "2024-01-01 Etc/GMT+5:13",
            Some("13:00:00 Etc/GMT+5"),
        ),
        (
            "!Y-m-d P",
            "2024-01-01 +05:30:45",
            Some("00:00:00 +05:30:45"),
        ),
        (
            "!Y-m-d P-H",
            "2024-01-01 +05:30-13",
            Some("13:00:00 +05:30"),
        ),
        ("!Y-m-d e", "2024-01-01 UTC:13", None),
    ] {
        let date = factory
            .raw_create_from_format(format, input, Some(zone.clone()))
            .unwrap();
        let actual = date.map(|date| date.format("H:i:s e").unwrap());
        assert_eq!(actual.as_deref(), expected, "{format}: {input}");
    }
}

#[tokio::test]
async fn formatted_timezones_handle_parenthesized_names_and_offsets() {
    let factory = openrust::support::DateFactory::default();
    factory.use_strict_mode(false);
    let zone = DateValue::timezone("UTC").unwrap();
    for (format, input, expected) in [
        ("!e", "(EST)", Some("EST")),
        ("!e", "((UTC))", Some("UTC")),
        ("!e", "(UTC", Some("UTC")),
        ("!e", "UTC)", None),
        ("!e", "( UTC)", Some("UTC")),
        ("!e", "  UTC", Some("UTC")),
        ("!e", "(UTC )", None),
        ("!e", "(GMT+02:00)", Some("+02:00")),
        (r"!P\X", "(GMT+02:00)X", Some("+02:00")),
        ("!e", "(gmt+02:00)", None),
    ] {
        let date = factory
            .raw_create_from_format(format, input, Some(zone.clone()))
            .unwrap();
        let actual = date.map(|date| date.format("e").unwrap());
        assert_eq!(actual.as_deref(), expected, "{format}: {input}");
    }
}

#[tokio::test]
async fn formatted_numeric_offsets_use_the_scanned_width() {
    let factory = openrust::support::DateFactory::default();
    factory.use_strict_mode(false);
    let zone = DateValue::timezone("UTC").unwrap();
    for (input, expected) in [
        ("+5", Some("+05:00")),
        ("+5:3", Some("+05:03")),
        ("+053", Some("+00:53")),
        ("+05:30:12", Some("+05:30:12")),
        ("+05:301", Some("+00:00:05")),
        ("+0530:7", Some("+00:05:30")),
        ("-05:301", Some("-00:00:05")),
        ("+05:30:123", None),
        ("+12345", None),
    ] {
        let result = factory
            .raw_create_from_format("!O", input, Some(zone.clone()))
            .unwrap();
        assert_eq!(
            result.map(|date| date.format("e").unwrap()).as_deref(),
            expected,
            "{input}"
        );
    }
}

#[tokio::test]
async fn formatted_reset_restores_the_default_after_named_timezones() {
    let factory = openrust::support::DateFactory::default();
    let zone = DateValue::timezone("Asia/Tokyo").unwrap();
    for (format, input, expected) in [
        (
            "e! Y-m-d",
            "America/New_York 2024-04-03",
            "Asia/Tokyo +09:00",
        ),
        ("e! Y-m-d", "Etc/UTC 2024-04-03", "Asia/Tokyo +09:00"),
        ("e! Y-m-d", "UTC 2024-04-03", "Asia/Tokyo +09:00"),
        ("e! Y-m-d", "GMT 2024-04-03", "GMT +00:00"),
        ("e! Y-m-d", "EST 2024-04-03", "EST -05:00"),
        ("e! Y-m-d", "+0530 2024-04-03", "+05:30 +05:30"),
        (
            "e| Y-m-d",
            "America/New_York 2024-04-03",
            "America/New_York -04:00",
        ),
        ("U! Y-m-d", "0 2024-04-03", "+00:00 +00:00"),
    ] {
        let date = factory
            .raw_create_from_format(format, input, Some(zone.clone()))
            .unwrap()
            .unwrap();
        assert_eq!(date.format("Y-m-d H:i:s").unwrap(), "2024-04-03 00:00:00");
        assert_eq!(date.format("e P").unwrap(), expected, "{format}, {input}");
    }
}

#[tokio::test]
async fn application_and_standalone_factories_own_strict_mode_and_accept_numeric_units() {
    let a = app().await;
    let b = app().await;
    App::set_facade_application(Some(a.app()), async {
        Date::use_strict_mode(false).unwrap();
        assert_eq!(
            Date::create_from_format("Y-m-d", "wrong", None).unwrap(),
            None
        );
        App::set_facade_application(Some(b.app()), async {
            assert!(Date::is_strict_mode_enabled().unwrap());
            assert!(Date::create_from_format("Y-m-d", "wrong", None).is_err());
        })
        .await;
        assert!(!Date::is_strict_mode_enabled().unwrap());
        let date = Date::create_from_format("!Y", 2024, None).unwrap().unwrap();
        assert_eq!(date.format("Y-m-d H:i:s").unwrap(), "2024-01-01 00:00:00");
        assert_eq!(
            Date::raw_create_from_format("U", 0, None)
                .unwrap()
                .unwrap()
                .format("U")
                .unwrap(),
            "0"
        );
        assert_eq!(
            Date::create_from_format("Y", json!(true), None),
            Err(DateError::InvalidExpression)
        );
    })
    .await;
    let one = openrust::support::DateFactory::default();
    let two = openrust::support::DateFactory::default();
    one.use_strict_mode(false);
    assert!(!one.is_strict_mode_enabled());
    assert!(two.is_strict_mode_enabled());
}

struct FormatJob(std::sync::Arc<std::sync::Mutex<Vec<String>>>);
impl openrust::contracts::queue::JobHandler for FormatJob {
    fn handle<'a>(
        &'a self,
        _: &'a mut openrust::queue::JobContext<'_>,
        _: &'a openrust::queue::Payload,
    ) -> openrust::queue::QueueFuture<'a, openrust::queue::QueueResult<()>> {
        Box::pin(async move {
            let result = (|| -> Result<String, DateError> {
                assert!(!Date::is_strict_mode_enabled()?);
                assert!(Date::create_from_format("Y-m-d", "wrong", None)?.is_none());
                Date::create_from_format("Y-m-d", "2024-01-02", None)?
                    .unwrap()
                    .format("Y-m-d H:i:s.uP e")
            })()
            .map_err(openrust::queue::QueueError::execution)?;
            self.0.lock().unwrap().push(result);
            Ok(())
        })
    }
}
#[tokio::test]
async fn actual_artisan_worker_consumes_formatted_dates_with_its_application_clock_and_strict_mode()
{
    use openrust::{
        queue::{DispatchOptions, Payload},
        support::facades::Queue,
    };
    let mut app=TestApp::sqlite(|b|b.with_config(|_,_|Ok([
        ("app".into(),json!({"env":"testing","timezone":"Asia/Tokyo"})),
        ("queue".into(),json!({"default":"database","connections":{"database":{"driver":"database","table":"date_jobs","retry_after":30}},"failed":{"driver":"null"}})),
    ].into()))).unwrap();
    app.travel_to(DateValue::from_utc(
        "2024-12-31T23:41:22.123456Z".parse().unwrap(),
        DateValue::timezone("America/New_York").unwrap(),
    ));
    app.boot().await.unwrap();
    let db = app.database().await.unwrap();
    db.get_schema_builder()
        .create("date_jobs", |t| {
            t.id();
            t.string("queue", 255).index();
            t.long_text("payload");
            t.unsigned_integer("attempts");
            t.unsigned_big_integer("reserved_at").nullable();
            t.unsigned_big_integer("available_at");
            t.unsigned_big_integer("created_at");
        })
        .await
        .unwrap();
    let completed = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    App::set_facade_application(Some(app.app()), async {
        Date::use_strict_mode(false).unwrap();
        Queue::register(
            "date-format",
            std::sync::Arc::new(FormatJob(completed.clone())),
        )
        .unwrap();
        Queue::without_interruption_polling().unwrap();
        for _ in 0..2 {
            Queue::dispatch(
                Payload::new("date-format", ()).unwrap(),
                DispatchOptions {
                    queue: Some("date-isolated".into()),
                    ..Default::default()
                },
                None,
            )
            .await
            .unwrap();
        }
    })
    .await;
    app.artisan([
        "queue:work",
        "database",
        "--queue=date-isolated",
        "--stop-when-empty",
        "--sleep=0",
        "--timeout=0",
        "--tries=1",
    ])
    .await
    .assert_successful();
    assert_eq!(
        *completed.lock().unwrap(),
        vec!["2024-01-02 18:41:22.123456-05:00 America/New_York"; 2]
    );
    App::set_facade_application(Some(app.app()), async {
        assert_eq!(
            Queue::connection(None)
                .unwrap()
                .size(Some("date-isolated"))
                .await
                .unwrap(),
            0
        );
    })
    .await;
}
