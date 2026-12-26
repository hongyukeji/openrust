use std::{error::Error, time::Duration};

use jiff::Timestamp;
use openrust::{
    console::{
        Application as Artisan, ArtisanCommand as Command, CommandDefinition, ConsoleError,
        ConsoleFuture, Input, Output,
    },
    database::{
        Value,
        eloquent::{Attributes, Model, ModelMetadata, ModelState},
    },
    foundation::{Application, configuration::Routing},
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::{Db, Facade, Route},
    support::{Date as DateValue, facades::Date},
    testing::TestApp,
};

type TestResult<T = ()> = Result<T, Box<dyn Error + Send + Sync>>;

fn instant(text: &str) -> DateValue {
    DateValue::from_utc(text.parse::<Timestamp>().unwrap(), jiff::tz::TimeZone::UTC)
}

fn date_text() -> Result<String, openrust::support::DateError> {
    Ok(Date::now(None)?
        .as_date_time()
        .strftime("%Y-%m-%dT%H:%M:%S%.f%:z")
        .to_string())
}

fn clock_route(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let now = date_text().map_err(internal)?;
        let midnight = Date::today(None).map_err(internal)?;
        Response::json(
            StatusCode::OK,
            (
                now,
                midnight
                    .as_date_time()
                    .strftime("%Y-%m-%dT%H:%M:%S%.f%:z")
                    .to_string(),
            ),
        )
    })
}

async fn native_clock() -> openrust::http::Json<serde_json::Value> {
    use openrust::time::{ToSpan, today, tz::TimeZone};
    let now = openrust::now();
    let next = now.checked_add(1.month()).unwrap();
    openrust::http::Json(serde_json::json!({
        "timestamp": now.timestamp().to_string(),
        "utc": now.time_zone() == &TimeZone::UTC,
        "date": today().to_string(),
        "next": next.date().to_string()
    }))
}

async fn native_duration() -> openrust::http::Json<serde_json::Value> {
    use openrust::time::{ExactDuration, Moment, ToSpan};
    let month: ExactDuration = 1.month().into();
    let delay = Moment::from(5.minutes());
    let deadline = Moment::from(openrust::now().checked_add(5.minutes()).unwrap());
    let earlier_out_of_range = (-15_000).years();
    openrust::http::Json(serde_json::json!({
        "month_seconds": month.as_secs(),
        "relative_seconds": delay.remaining().as_secs(),
        "absolute_seconds": deadline.remaining().as_secs(),
        "same_deadline": delay.time() == deadline.time(),
        "format": ExactDuration::from(5.minutes()).to_string(),
        "negative_is_zero": ExactDuration::from((-1).day()) == Duration::ZERO,
        "underflow_saturates": ExactDuration::from(earlier_out_of_range) == Duration::MAX,
        "overflow_saturates": ExactDuration::from(15_000.years()) == Duration::MAX,
        "moment_underflow_saturates": Moment::from(earlier_out_of_range).remaining() == Duration::MAX
    }))
}

async fn absolute_sleep() -> openrust::http::Json<Vec<u128>> {
    use openrust::support::Sleep;
    use std::time::SystemTime;

    let deadline = SystemTime::from("2020-01-01T12:00:01Z".parse::<Timestamp>().unwrap());
    let fake = Sleep::fake();
    Sleep::until(deadline).using(&fake).wait().await;
    Sleep::r#for(Duration::from_millis(100))
        .using(&fake)
        .wait()
        .await;
    openrust::http::Json(fake.sequence().iter().map(Duration::as_micros).collect())
}

async fn native_date_view() -> openrust::Result<openrust::http::Html> {
    use openrust::view::{Blade, ViewData};
    let data = ViewData::from([
        ("time".into(), "2026-10-05T02:57:00Z".into()),
        ("day".into(), "2026-10-05".into()),
        ("seconds".into(), 0_i64.into()),
    ]);
    let rendered = Blade::render(
        "{{ date($time) }}|{{ date($time, '%Y-%m-%d %H:%M', 'America/Chicago') }}|{{ for_humans($time) }}|{{ compact_for_humans($time) }}|{{ for_humans($day) }}|{{ date($seconds, '%Y-%m-%d') }}|{{ date(null) }}",
        &data,
    )?;
    Ok(openrust::http::Html::raw(rendered))
}

async fn native_dates() -> openrust::http::Json<serde_json::Value> {
    use openrust::prelude::*;
    use openrust::time::{
        Timestamp,
        civil::{Date, date},
    };

    let previous: Timestamp = "2026-10-04T23:00:00Z".parse().unwrap();
    let now = openrust::now();
    let local = previous.in_tz("America/Chicago").unwrap();
    let today = openrust::time::today();
    let before_dst = date(2026, 3, 7)
        .at(12, 0, 0, 0)
        .in_tz("America/Chicago")
        .unwrap();
    let after_dst = before_dst.plus(1.day());
    let zoned_limit = Timestamp::MAX.in_tz("America/Chicago").unwrap();
    openrust::http::Json(serde_json::json!({
        "utc_yesterday": previous.is_yesterday(),
        "local_today": local.is_today(),
        "local_weekend": local.is_weekend(),
        "today": today.is_today() && !today.is_future() && !today.is_past(),
        "future": today.plus(1.day()).is_tomorrow(),
        "past": previous.is_past(),
        "same_day": local.is_same_day(&now),
        "inclusive": previous.is_between(&previous, &now.timestamp()),
        "seconds": previous.diff_in_seconds(&now.timestamp()),
        "days": before_dst.diff_in_days(&after_dst),
        "hours": before_dst.diff_in_hours(&after_dst),
        "minutes": before_dst.diff_in_minutes(&after_dst),
        "relative": previous.for_humans(),
        "compact": previous.compact_for_humans(),
        "calendar_relative": today.minus(7.days()).for_humans(),
        "minimum_date": Date::MIN.for_humans(),
        "maximum_date_compact": Date::MAX.compact_for_humans(),
        "unrepresentable_relative": zoned_limit.for_humans(),
        "unrepresentable_compact": zoned_limit.compact_for_humans(),
        "formatted": previous.format("%Y-%m-%d"),
        "date_format": today.format("%Y-%m-%d")
    }))
}

fn internal(source: impl Error + Send + Sync + 'static) -> HttpError {
    HttpError::Internal {
        source: Box::new(source),
    }
}

struct ClockCommand(CommandDefinition);

impl Command for ClockCommand {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }

    fn handle<'a>(
        &'a self,
        _: &'a Application,
        _: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let now = date_text().map_err(|error| ConsoleError::new(error.to_string()))?;
            output.stdout.push_str(&format!("{now}\n"));
            Ok(0)
        })
    }
}

fn commands(artisan: &mut Artisan) -> Result<(), ConsoleError> {
    artisan.add_command(Box::new(ClockCommand(CommandDefinition::new(
        clap::Command::new("clock:probe"),
    ))))
}

fn app() -> TestResult<TestApp> {
    TestApp::sqlite(|builder| {
        builder
            .with_config(|_, _| {
                Ok([(
                    "app".into(),
                    serde_json::json!({"env":"testing", "timezone":"America/New_York", "locale":"en"}),
                )]
                .into())
            })
            .with_artisan_commands(commands)
            .with_route_files(Routing::default().web(|| {
                Route::get("/clock", clock_route)?;
                Route::get("/native-clock", native_clock)?;
                Route::get("/native-dates", native_dates)?;
                Route::get("/native-duration", native_duration)?;
                Route::get("/absolute-sleep", absolute_sleep)?;
                Route::get("/native-date-view", native_date_view)?;
                Route::get("/stamp", stamp_route)?;
                Ok(())
            }))
    })
}

#[tokio::test]
async fn native_date_template_helpers_render_with_application_clock() -> TestResult {
    let mut fixture = app()?;
    fixture
        .app()
        .travel_to("2026-10-05T03:00:00Z".parse::<Timestamp>()?);
    let response = fixture.get("/native-date-view").await?;
    response
        .assert_ok()
        .assert_see_html("October 5, 2026|2026-10-04 21:57|3 minutes ago|3m ago|today|1970-01-01|");
    fixture
        .app()
        .scope(async {
            use openrust::view::{Blade, ViewData};
            for invalid in [
                "{{ date('unknown') }}",
                "{{ date('2026-10-05', '%Y', 'INVALID') }}",
                "{{ date('2026-10-05', '%') }}",
                "{{ for_humans(true) }}",
            ] {
                assert!(
                    Blade::render(invalid, &ViewData::new()).is_err(),
                    "{invalid}"
                );
            }
        })
        .await;
    Ok(())
}

#[tokio::test]
async fn exact_duration_and_moment_use_calendar_clock_and_native_queue_delay() -> TestResult {
    use openrust::{
        queue::Delay,
        time::{ExactDuration, Moment, SignedDuration, ToSpan},
    };
    let mut fixture = app()?;
    fixture.travel_to(instant("2026-01-31T23:00:00Z"));
    fixture
        .get("/native-duration")
        .await?
        .assert_ok()
        .assert_exact_json(serde_json::json!({
            "month_seconds":2419200, "relative_seconds":300, "absolute_seconds":300,
            "same_deadline":true, "format":"5m", "negative_is_zero":true,
            "underflow_saturates":true, "overflow_saturates":true,
            "moment_underflow_saturates":true
        }));
    fixture.app().scope(async {
        let duration = ExactDuration::from(Duration::from_secs(300));
        assert_eq!(duration, 5.minutes());
        assert!(duration > 100.seconds());
        assert_eq!(duration + Duration::from_secs(60), 6.minutes());
        assert_eq!([duration, duration].into_iter().sum::<ExactDuration>(), 10.minutes());
        assert_eq!(ExactDuration::from((-1).day()), Duration::ZERO);
        assert_eq!(ExactDuration::from(SignedDuration::from_secs(-1)), Duration::ZERO);
        assert_eq!(serde_json::to_value(duration).unwrap(), serde_json::to_value(Duration::from_secs(300)).unwrap());
        assert_eq!(serde_json::from_value::<ExactDuration>(serde_json::to_value(duration).unwrap()).unwrap(), duration);
        let relative = Moment::from(5.minutes());
        let absolute = Moment::from(openrust::now().checked_add(5.minutes()).unwrap());
        assert!(matches!(Delay::from(relative), Delay::For(value) if value == Duration::from_secs(300)));
        assert!(matches!(Delay::from(absolute), Delay::Until(value) if value == absolute.time()));
        let past = Moment::from(openrust::now().checked_sub(1.second()).unwrap());
        assert_eq!(past.remaining(), Duration::ZERO);
    }).await;
    Ok(())
}

#[tokio::test]
async fn native_date_helpers_use_application_clock_and_calendar_timezone() -> TestResult {
    let mut fixture = app()?;
    fixture.travel_to(instant("2026-10-05T03:00:00Z"));
    fixture
        .get("/native-dates")
        .await?
        .assert_ok()
        .assert_exact_json(serde_json::json!({
            "utc_yesterday":true, "local_today":true, "local_weekend":true, "today":true,
            "future":true,"past":true,"same_day":true,"inclusive":true,"seconds":14400,
            "days":1,"hours":23,"minutes":1380,"relative":"4 hours ago","compact":"4h ago",
            "calendar_relative":"1 week ago","minimum_date":"12025 years ago",
            "maximum_date_compact":"in 7973y","unrepresentable_relative":"",
            "unrepresentable_compact":"","formatted":"2026-10-04","date_format":"2026-10-05"
        }));
    use openrust::time::{Dates, ToSpan, civil::date};
    assert_eq!(date(2026, 1, 31).plus(1.month()), date(2026, 2, 28));
    assert_eq!(date(2026, 2, 1).diff_in_days(&date(2026, 1, 31)), -1);
    assert!(std::panic::catch_unwind(|| date(2026, 1, 1).format("%H")).is_err());
    Ok(())
}

#[tokio::test]
async fn absolute_sleep_uses_the_request_application_clock() -> TestResult {
    let mut first = app()?;
    let mut second = app()?;
    first.travel_to(instant("2020-01-01T12:00:00.75Z"));
    second.travel_to(instant("2020-01-01T12:00:01.25Z"));

    let (first, second) = tokio::join!(first.get("/absolute-sleep"), second.get("/absolute-sleep"));
    first?
        .assert_ok()
        .assert_exact_json(serde_json::json!([250_000, 100_000]));
    second?
        .assert_ok()
        .assert_exact_json(serde_json::json!([0, 100_000]));
    Ok(())
}

#[tokio::test]
async fn application_time_travel_works_before_boot_and_across_http() -> TestResult {
    use openrust::time::{Timestamp, ToSpan};

    let mut first = app()?;
    let mut second = app()?;
    let time: Timestamp = "2026-01-31T23:00:00.9Z".parse()?;
    first
        .app()
        .travel_to(time)
        .travel(1.month())
        .freeze_second();
    second.app().travel_to(Timestamp::UNIX_EPOCH).freeze_time();
    let (left, right) = tokio::join!(first.get("/native-clock"), second.get("/native-clock"));
    left?.assert_ok().assert_exact_json(serde_json::json!({
        "timestamp":"2026-02-28T23:00:00Z","utc":true,"date":"2026-02-28","next":"2026-03-28"
    }));
    right?.assert_ok().assert_exact_json(serde_json::json!({
        "timestamp":"1970-01-01T00:00:00Z","utc":true,"date":"1970-01-01","next":"1970-02-01"
    }));
    let bad_time = Timestamp::from_second(-1)?;
    assert!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| first
            .app()
            .travel_to(bad_time)))
        .is_err()
    );
    assert_eq!(
        first
            .app()
            .scope(async { openrust::now().timestamp() })
            .await,
        "2026-02-28T23:00:00Z".parse::<Timestamp>()?
    );
    first.app().travel(Duration::from_secs(3600));
    assert_eq!(
        first.app().scope(async { openrust::now().date() }).await,
        openrust::time::civil::date(2026, 3, 1)
    );
    first.app().travel_back();
    let before = Timestamp::now();
    let actual = first
        .app()
        .scope(async { openrust::now().timestamp() })
        .await;
    assert!((before..=Timestamp::now()).contains(&actual));
    Ok(())
}

#[tokio::test]
async fn native_application_clock_is_utc_and_uses_the_existing_test_clock() -> TestResult {
    let mut first = app()?;
    let mut second = app()?;
    first.travel_to(instant("2026-01-31T23:59:59Z"));
    second.travel_to(instant("2026-10-05T03:00:00Z"));
    let (left, right) = tokio::join!(first.get("/native-clock"), second.get("/native-clock"));
    left?.assert_ok().assert_exact_json(serde_json::json!({
        "timestamp":"2026-01-31T23:59:59Z", "utc":true, "date":"2026-01-31", "next":"2026-02-28"
    }));
    right?.assert_ok().assert_exact_json(serde_json::json!({
        "timestamp":"2026-10-05T03:00:00Z", "utc":true, "date":"2026-10-05", "next":"2026-11-05"
    }));
    first
        .app()
        .scope(async {
            use openrust::prelude::*;
            let now = openrust::now();
            assert_eq!(
                now.checked_add(1.day()).unwrap().date(),
                openrust::time::civil::date(2026, 2, 1)
            );
        })
        .await;
    let timestamp = Timestamp::now();
    first.travel_back().await?;
    assert!(
        first
            .app()
            .scope(async {
                let actual = openrust::now().timestamp();
                (timestamp..=Timestamp::now()).contains(&actual)
            })
            .await
    );
    Ok(())
}

#[tokio::test]
async fn fixture_time_is_visible_to_http_artisan_and_model_timestamps() -> TestResult {
    let mut first = app()?;
    let mut second = app()?;
    let before = instant("2024-03-09T17:00:00.123456Z");
    first.boot().await?;
    openrust::support::facades::App::set_facade_application(Some(first.app()), async {
        Date::set_test_now(Some(before.clone()))
    })
    .await?;
    second.travel_to(instant("2024-11-19T01:00:00Z"));
    let (left, right) = tokio::join!(first.get("/clock"), second.get("/clock"));
    left?.assert_ok().assert_exact_json(serde_json::json!([
        "2024-03-09T12:00:00.123456-05:00",
        "2024-03-09T00:00:00-05:00"
    ]));
    right?.assert_ok().assert_exact_json(serde_json::json!([
        "2024-11-18T20:00:00-05:00",
        "2024-11-18T00:00:00-05:00"
    ]));

    let after = first.travel(1).day().await?;
    assert_eq!(
        after.as_date_time().timestamp(),
        instant("2024-03-10T16:00:00.123456Z")
            .as_date_time()
            .timestamp()
    );
    assert_eq!(first.freeze_time().await?, after);
    assert_eq!(
        first
            .freeze_second()
            .await?
            .as_date_time()
            .subsec_nanosecond(),
        0
    );
    first
        .artisan(["clock:probe"])
        .await
        .assert_successful()
        .expects_output("2024-03-10T12:00:00-04:00");
    first.database().await?.statement("CREATE TABLE stamps (id INTEGER PRIMARY KEY, label TEXT, created_at DATETIME, updated_at DATETIME)", &[]).await?;
    first
        .get("/stamp")
        .await?
        .assert_ok()
        .assert_exact_json(serde_json::json!([
            "2024-03-10 12:00:00",
            "2024-03-10 12:00:00"
        ]));

    first.travel(-1).minute().await?;
    let connection = first.database().await?;
    let model = Stamp::query_on(&connection)
        .create(Attributes::from([("label".into(), "direct".into())]))
        .await?;
    assert_eq!(
        model.get_raw_original("created_at"),
        Some(&Value::from("2024-03-10 11:59:00"))
    );
    assert!(first.travel(i64::MAX).milliseconds().await.is_err());
    let wall_clock = Timestamp::now();
    let restored = first.travel_back().await?.as_date_time().timestamp();
    assert!((wall_clock..=Timestamp::now()).contains(&restored));
    Ok(())
}

#[tokio::test]
async fn scoped_time_restores_after_nested_errors_and_cancellation() -> TestResult {
    let mut fixture = app()?;
    let outer = instant("2024-01-31T17:00:00.525Z");
    fixture.travel_to(outer.clone());
    let value = fixture
        .freeze_second_for(async |fixture, time| {
            assert_eq!(Date::now(None)?, time);
            let shifted = fixture.travel(1).month().await?;
            assert_eq!(
                shifted
                    .as_date_time()
                    .strftime("%Y-%m-%dT%H:%M:%S%.f%:z")
                    .to_string(),
                "2024-03-02T12:00:00-05:00"
            );
            let rejected = fixture
                .travel_to_for(outer.clone(), async |_, _| -> TestResult {
                    Err(std::io::Error::other("scope failed").into())
                })
                .await;
            assert!(rejected.is_err());
            assert_eq!(Date::now(None)?, shifted);
            Ok(42)
        })
        .await?;
    assert_eq!(value, 42);
    assert_eq!(
        fixture
            .freeze_time_for(async |_, time| Ok(time))
            .await?
            .as_date_time()
            .timestamp(),
        outer.as_date_time().timestamp()
    );

    let cancelled = tokio::time::timeout(
        Duration::ZERO,
        fixture.travel_to_for(instant("2030-01-01T12:00:00Z"), async |_, _| {
            std::future::pending::<TestResult>().await
        }),
    )
    .await;
    assert!(cancelled.is_err());
    fixture
        .artisan(["clock:probe"])
        .await
        .assert_successful()
        .expects_output("2024-01-31T12:00:00.525-05:00");
    Ok(())
}

struct Stamp(ModelState);

impl Model for Stamp {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static METADATA: ModelMetadata = ModelMetadata::new("stamps").fillable(&["label"]);
        &METADATA
    }

    fn from_state(state: ModelState) -> Self {
        Self(state)
    }
    fn state(&self) -> &ModelState {
        &self.0
    }
    fn state_mut(&mut self) -> &mut ModelState {
        &mut self.0
    }
}

fn stamp_route(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let database = Db::connection(None)?;
        let row = Stamp::query_on(&database)
            .create(Attributes::from([("label".into(), "test".into())]))
            .await?;
        let timestamps =
            ["created_at", "updated_at"].map(|name| match row.get_raw_original(name) {
                Some(Value::Text(value)) => Some(value.as_str()),
                _ => None,
            });
        Response::json(StatusCode::OK, timestamps)
    })
}

#[tokio::test]
async fn freezing_seconds_before_the_epoch_keeps_the_beginning_of_the_second() -> TestResult {
    let mut fixture = app()?;
    let fractional = instant("1969-12-31T23:59:59.900Z");
    let expected: Timestamp = "1969-12-31T23:59:59Z".parse()?;
    fixture.travel_to(fractional.clone());
    assert_eq!(
        fixture.freeze_second().await?.as_date_time().timestamp(),
        expected
    );
    fixture.travel_to(fractional);
    fixture
        .freeze_second_for(async |_, now| {
            assert_eq!(now.as_date_time().timestamp(), expected);
            assert_eq!(Date::now(None)?.as_date_time().timestamp(), expected);
            Ok(())
        })
        .await?;
    Ok(())
}
