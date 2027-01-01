use std::{
    ffi::OsString,
    fs::File,
    io::{self, Read as _, Seek as _, SeekFrom},
    path::{Path, PathBuf},
    process::{Output, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, UNIX_EPOCH},
};

use openrust::{
    console::{
        ConsoleError, ConsoleFuture, Output as ConsoleOutput,
        events::{
            SchedulePaused, ScheduleResumed, ScheduledTaskFailed, ScheduledTaskFinished,
            ScheduledTaskSkipped, ScheduledTaskStarting,
        },
    },
    contracts::{
        events::{Event as EventPayload, Listener},
        foundation::Application as _,
        queue::JobHandler,
    },
    database::migrations::MigrationEntry,
    events::{Delivery, EventContext, EventError, EventFuture, EventResult, ListenerResponse},
    foundation::{
        Application,
        configuration::{ReportDecision, Routing},
    },
    queue::{JobContext, Payload, QueueFuture, QueueResult},
    support::facades::{Artisan, Event, Queue, Schedule},
};
use serde_json::{Value, json};
use tokio::{
    process::Command,
    time::{sleep, timeout},
};

const MONDAY: u64 = 1_767_600_000; // 2026-01-05 08:00 UTC

struct ScheduledJob;
impl JobHandler for ScheduledJob {
    fn handle<'a>(
        &'a self,
        context: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            assert_eq!(context.queue(), "scheduled");
            assert_eq!(payload.data(), &json!({"id": 1}));
            println!("queued {}", payload.uuid());
            Ok(())
        })
    }
}

struct PauseEvents;

impl Listener for PauseEvents {
    fn handle<'a>(
        &'a self,
        event: &'a dyn EventPayload,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            if let Some(skipped) = event.downcast_ref::<ScheduledTaskSkipped>() {
                println!("skipped {}", skipped.task.get_summary_for_display());
            } else {
                assert!(
                    event.downcast_ref::<SchedulePaused>().is_some()
                        || event.downcast_ref::<ScheduleResumed>().is_some()
                );
                println!("event {}", event.name());
            }
            Ok(None)
        })
    }
}

#[derive(Default)]
struct ScheduleEvents {
    task: Mutex<Option<Arc<openrust::console::scheduling::Event>>>,
}

impl Listener for ScheduleEvents {
    fn handle<'a>(
        &'a self,
        event: &'a dyn EventPayload,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            if let Some(starting) = event.downcast_ref::<ScheduledTaskStarting>() {
                *self.task.lock().unwrap() = Some(starting.task.clone());
                println!("starting {}", starting.task.get_summary_for_display());
            } else if let Some(finished) = event.downcast_ref::<ScheduledTaskFinished>() {
                assert!(Arc::ptr_eq(
                    self.task.lock().unwrap().as_ref().unwrap(),
                    &finished.task
                ));
                assert!(finished.runtime < Duration::from_secs(10));
                let task = finished.task.get_summary_for_display();
                println!("finished {task}");
                if task == "listener-error" {
                    return Err(EventError::Listener {
                        source: Box::new(ConsoleError::new("finished listener error")),
                    });
                }
            } else if let Some(failed) = event.downcast_ref::<ScheduledTaskFailed>() {
                assert!(Arc::ptr_eq(
                    self.task.lock().unwrap().as_ref().unwrap(),
                    &failed.task
                ));
                assert!(
                    failed
                        .runtime
                        .is_some_and(|runtime| runtime < Duration::from_secs(10))
                );
                if failed.task.get_summary_for_display() == "listener-error" {
                    assert_eq!(
                        failed.exception.source().unwrap().to_string(),
                        "finished listener error"
                    );
                }
                println!(
                    "failed {}: {}",
                    failed.task.get_summary_for_display(),
                    failed.exception
                );
            } else if let Some(skipped) = event.downcast_ref::<ScheduledTaskSkipped>() {
                println!("skipped {}", skipped.task.get_summary_for_display());
            }
            Ok(None)
        })
    }
}

fn routes() -> Result<(), ConsoleError> {
    Artisan::command("fixture:hello", |output| output.comment("artisan command"))?;
    Artisan::command("inspire", |output| {
        output.comment("maintenance example ran")
    })?;
    Queue::register("fixture.job", Arc::new(ScheduledJob))
        .map_err(|error| ConsoleError::new(error.to_string()))?;
    let profile = std::env::var("SCHEDULING_PROFILE").unwrap();
    if profile.starts_with("pause")
        || matches!(
            profile.as_str(),
            "basic" | "election" | "runner" | "overlap" | "overlap-election" | "renewing"
        )
    {
        for name in [
            SchedulePaused.name(),
            ScheduleResumed.name(),
            "console.scheduled_task_skipped",
        ] {
            Event::listen(name, Arc::new(PauseEvents), Delivery::Sync).map_err(console_error)?;
        }
    }
    if matches!(profile.as_str(), "events" | "hooks") {
        let listener = Arc::new(ScheduleEvents::default());
        for name in [
            "console.scheduled_task_starting",
            "console.scheduled_task_finished",
            "console.scheduled_task_failed",
            "console.scheduled_task_skipped",
        ] {
            Event::listen(name, listener.clone(), Delivery::Sync).map_err(console_error)?;
        }
    }
    Schedule::configure(|schedule| {
        let at = std::env::var("SCHEDULING_TIME").unwrap().parse().unwrap();
        if profile == "windows" || profile == "window-invalid" || profile == "window-snapshot" {
            let clock = Arc::new(AtomicU64::new(at));
            let current = clock.clone();
            schedule.use_clock(move || {
                UNIX_EPOCH + Duration::from_secs(current.load(Ordering::Relaxed))
            });
            if profile == "window-invalid" {
                schedule
                    .command_args("fixture:hello", [])
                    .between("24:00", "08:00");
                return Ok(());
            }
            if profile == "window-snapshot" {
                schedule.call_with_output(move |_, _| {
                    clock.fetch_add(60, Ordering::Relaxed);
                    Box::pin(async { Ok(()) })
                });
                schedule
                    .call_with_output(|_, output| {
                        output.comment("snapshot marker");
                        Box::pin(async { Ok(()) })
                    })
                    .between("08:00", "08:00")
                    .timezone(jiff::tz::TimeZone::UTC)
                    .daily_at("08:00")?;
                schedule
                    .call_with_output(|_, output| {
                        output.comment("unexpected next minute");
                        Box::pin(async { Ok(()) })
                    })
                    .timezone(jiff::tz::TimeZone::UTC)
                    .daily_at("08:01")?;
                return Ok(());
            }
            schedule
                .call_with_output(|_, output| {
                    output.comment("night marker");
                    Box::pin(async { Ok(()) })
                })
                .between("23:00", "04:00")
                .timezone(jiff::tz::TimeZone::get("Asia/Shanghai").unwrap());
            schedule
                .call_with_output(|_, output| {
                    output.comment("day marker");
                    Box::pin(async { Ok(()) })
                })
                .unless_between("23:00", "04:00");
            schedule.between("23:00", "04:00").group(|schedule| {
                schedule
                    .call_with_output(|_, output| {
                        output.comment("group marker");
                        Box::pin(async { Ok(()) })
                    })
                    .unless_between("23:00", "23:59");
                Ok(())
            })?;
            return Ok(());
        }
        schedule.use_clock(move || UNIX_EPOCH + Duration::from_secs(at));
        if profile == "frequencies" {
            schedule
                .command_args("fixture:hello", [])
                .name("hourly-weekdays")
                .weekdays()
                .hourly_at(0)
                .timezone(jiff::tz::TimeZone::UTC);
            schedule
                .command_args("fixture:hello", [])
                .name("five-minute-weekends")
                .every_five_minutes()
                .weekends()
                .timezone(jiff::tz::TimeZone::UTC);
            schedule.mondays().group(|schedule| {
                schedule
                    .command_args("fixture:hello", [])
                    .name("two-hour-monday")
                    .every_two_hours()
                    .timezone(jiff::tz::TimeZone::UTC);
                schedule
                    .command_args("fixture:hello", [])
                    .name("tuesday-override")
                    .tuesdays()
                    .daily_at("08:00")?
                    .timezone(jiff::tz::TimeZone::UTC);
                Ok(())
            })?;
            return Ok(());
        }
        if profile == "frequency-invalid" {
            schedule.command_args("fixture:hello", []).hourly_at(60);
            return Ok(());
        }
        if profile == "calendar-invalid" {
            schedule
                .command_args("fixture:hello", [])
                .yearly_on(13, 1, "00:00");
            return Ok(());
        }
        if profile == "calendar" {
            use openrust::console::scheduling::Weekday;
            schedule
                .timezone(jiff::tz::TimeZone::UTC)
                .group(|schedule| {
                    schedule
                        .command_args("fixture:hello", [])
                        .name("daily-pair")
                        .twice_daily(8, 20);
                    schedule
                        .command_args("fixture:hello", [])
                        .name("daily-at-pair")
                        .twice_daily_at(8, 20, 15);
                    schedule
                        .command_args("fixture:hello", [])
                        .name("weekly")
                        .weekly();
                    schedule
                        .command_args("fixture:hello", [])
                        .name("weekly-on")
                        .weekly_on(Weekday::Monday, "08:00");
                    schedule
                        .days([Weekday::Monday, Weekday::Wednesday])
                        .group(|schedule| {
                            schedule
                                .command_args("fixture:hello", [])
                                .name("days")
                                .at("08:00");
                            Ok(())
                        })?;
                    schedule
                        .command_args("fixture:hello", [])
                        .name("monthly")
                        .monthly();
                    schedule
                        .command_args("fixture:hello", [])
                        .name("monthly-on")
                        .monthly_on(29, "08:00");
                    schedule
                        .command_args("fixture:hello", [])
                        .name("days-of-month")
                        .days_of_month([1, 15])
                        .at("09:30");
                    schedule
                        .command_args("fixture:hello", [])
                        .name("twice-monthly")
                        .twice_monthly(1, 15, "08:00");
                    schedule
                        .command_args("fixture:hello", [])
                        .name("last-day")
                        .last_day_of_month("08:00");
                    schedule
                        .command_args("fixture:hello", [])
                        .name("quarterly")
                        .quarterly();
                    schedule
                        .command_args("fixture:hello", [])
                        .name("quarterly-on")
                        .quarterly_on(1, "08:00");
                    schedule
                        .command_args("fixture:hello", [])
                        .name("yearly")
                        .yearly();
                    schedule.yearly_on(2, 29, "08:00").group(|schedule| {
                        schedule.command_args("fixture:hello", []).name("leap-day");
                        Ok(())
                    })?;
                    Ok(())
                })?;
            return Ok(());
        }
        if profile == "output-mail" {
            schedule
                .command_args("fixture:hello", [])
                .name("Scheduled success")
                .email_output_to(["success@example.test"]);
            schedule
                .command_args("fixture:missing", [])
                .name("Scheduled failure")
                .email_output_on_failure(["failure@example.test"]);
            schedule
                .command_args("fixture:hello", [])
                .email_output_on_failure(["unexpected@example.test"]);
            return Ok(());
        }
        if profile == "output" {
            schedule
                .command_args("fixture:hello", [])
                .send_output_to("overwrite.log");
            schedule
                .command_args("fixture:hello", [])
                .append_output_to("append.log");
            schedule
                .command_args("fixture:missing", [])
                .send_output_to("failure.log")
                .on_failure_with_output(
                    |app, _, bytes| {
                        Box::pin(async move {
                            std::fs::write(app.base_path().join("failure-hook.log"), bytes)
                                .map_err(console_error)
                        })
                    },
                    true,
                );
            return Ok(());
        }
        if profile == "listing" {
            schedule
                .command_args("listed:general", ["--force".into()])
                .name("General maintenance")
                .daily_at("18:00")?;
            schedule
                .command_args("listed:staging", [])
                .daily_at("17:30")?
                .environments(["staging"]);
            schedule
                .command_args("listed:production", [])
                .daily_at("08:30")?
                .timezone(jiff::tz::TimeZone::UTC)
                .environments(["production"]);
            return Ok(());
        }

        if profile == "basic" {
            schedule
                .command_args("fixture:hello", [])
                .daily_at("17:00")?;
            schedule
                .call_with_output(|_, output| {
                    Box::pin(async move {
                        output.comment("local timezone and cron day OR");
                        Ok(())
                    })
                })
                .cron("0 3 31 * MON")?
                .timezone(openrust::support::Date::timezone("America/New_York").unwrap());
            schedule
                .call_with_output(|_, output| {
                    Box::pin(async move {
                        output.comment("calendar should not run");
                        Ok(())
                    })
                })
                .daily_at("08:00")?;
            schedule
                .call_with_output(|_, output| {
                    Box::pin(async move {
                        output.comment("environment should not run");
                        Ok(())
                    })
                })
                .environments(["production"]);
            schedule
                .call_with_output(|_, output| {
                    Box::pin(async move {
                        output.comment("condition should not run");
                        Ok(())
                    })
                })
                .name("filtered task")
                .skip_app(|_| true);
            schedule
                .exec(std::env::current_exe().map_err(console_error)?)
                .args([
                    "--ignored",
                    "--exact",
                    "--nocapture",
                    "scheduler_external_fixture",
                    "literal argument",
                ]);
            schedule
                .call_with_output(|_, _| {
                    Box::pin(async { Err(ConsoleError::new("scheduled callback error")) })
                })
                .name("failing callback");
            schedule.job_payload(
                Payload::new("fixture.job", json!({"id":1})).unwrap(),
                Some("scheduled"),
                Some("sync"),
            );
            return Ok(());
        }

        #[cfg(target_os = "linux")]
        if profile == "system-user" {
            schedule
                .exec("/usr/bin/id")
                .args(["-un"])
                .user("nobody")
                .send_output_to("system-user.txt");
            return Ok(());
        }

        if profile == "hooks" {
            schedule
                .blocking()
                .before_io(hook("group-before"))
                .after_io(hook("group-after"))
                .on_success_io(hook("group-success"))
                .on_failure_io(hook("group-failure"))
                .group(|schedule| {
                    schedule
                        .before_io(hook("nested-before"))
                        .group(|schedule| {
                            schedule
                                .command_args("fixture:hello", [])
                                .name("hook-success")
                                .before_io(hook("task-before"))
                                .then(hook("task-then"));
                            Ok(())
                        })?;
                    schedule
                        .command_args("fixture:missing", [])
                        .name("hook-nonzero");
                    schedule
                        .call_with_output(|_, _| {
                            Box::pin(async { Err(ConsoleError::new("scheduled callback error")) })
                        })
                        .name("hook-callback-error");
                    Ok(())
                })?;

            group_task(schedule, "before-error")
                .blocking()
                .before_io(|_, _| Box::pin(async { Err(ConsoleError::new("before hook error")) }))
                .after_io(hook("unreachable-after"));
            group_task(schedule, "after-error")
                .blocking()
                .after_io(|_, _| Box::pin(async { Err(ConsoleError::new("after hook error")) }))
                .then(hook("unreachable-then"));
            group_task(schedule, "outside");
            return Ok(());
        }

        if matches!(profile.as_str(), "events" | "events-isolated") {
            schedule.blocking().group(|schedule| {
                schedule.command_args("fixture:hello", []).name("success");
                schedule.command_args("fixture:missing", []).name("nonzero");
                schedule
                    .call_with_output(|_, _| {
                        Box::pin(async { Err(ConsoleError::new("scheduled callback error")) })
                    })
                    .name("exception");
                schedule
                    .exec("fixture-executable-that-does-not-exist")
                    .name("spawn-error");
                group_task(schedule, "filtered").skip_app(|_| true);
                group_task(schedule, "listener-error");
                group_task(schedule, "last");
                Ok(())
            })?;
            return Ok(());
        }

        if profile == "groups" {
            use openrust::time::ToSpan;
            assert!(schedule.group(|_| Ok(())).is_err());
            assert!(schedule.cron("bad").is_err());
            assert!(schedule.without_overlapping_for(0.seconds()).is_err());
            schedule
                .without_overlapping_for(10.minutes())?
                .timezone(openrust::support::Date::timezone("Asia/Tokyo").unwrap())
                .daily_at("17:00")?
                .group(|schedule| {
                    schedule.command_args("inspire", []);
                    Ok(())
                })?;

            schedule
                .daily_at("17:00")?
                .timezone(openrust::support::Date::timezone("Asia/Tokyo").unwrap())
                .environments(["testing"])
                .even_in_maintenance_mode()
                .even_when_paused()
                .with_attributes([("team".into(), json!("outer"))])
                .group(|schedule| {
                    group_task(schedule, "inherited");
                    schedule
                        .timezone(jiff::tz::TimeZone::UTC)
                        .with_attributes([("team".into(), json!("inner"))])
                        .group(|schedule| {
                            group_task(schedule, "nested-not-due");
                            let event = group_task(schedule, "nested-due").daily_at("08:00")?;
                            assert_eq!(event.attributes()["team"], json!(["outer", "inner"]));
                            Ok(())
                        })?;
                    schedule.skip_app(|_| true);
                    group_task(schedule, "filtered");
                    schedule.daily_at("18:00")?;
                    group_task(schedule, "one-shot");
                    let sibling = group_task(schedule, "sibling");
                    assert_eq!(sibling.attributes()["team"], "outer");
                    assert!(
                        schedule
                            .timezone(jiff::tz::TimeZone::UTC)
                            .group(|_| Err(ConsoleError::new("group callback failed")))
                            .is_err()
                    );
                    group_task(schedule, "after-error");
                    Ok(())
                })?;
            schedule
                .environments(["production"].as_slice())
                .group(|schedule| {
                    group_task(schedule, "wrong-environment");
                    Ok(())
                })?;
            schedule
                .environments(Vec::<String>::new())
                .group(|schedule| {
                    group_task(schedule, "any-environment");
                    Ok(())
                })?;
            assert!(group_task(schedule, "outside").attributes().is_empty());
            return Ok(());
        }

        if profile == "groups-repeat" {
            schedule.every_second().group(|schedule| {
                group_task(schedule, "repeated");
                group_task(schedule, "once").every_minute();
                Ok(())
            })?;
            return Ok(());
        }

        let pause = profile.starts_with("pause");
        if pause || matches!(profile.as_str(), "maintenance" | "maintenance-repeat") {
            if pause {
                schedule.use_cache("array");
                if profile == "pause-disabled" {
                    schedule.do_not_allow_pausing();
                }
                if profile != "pause-repeat" {
                    schedule.command_args("inspire", []).even_when_paused();
                }
            }
            if profile == "maintenance" {
                schedule
                    .command_args("inspire", [])
                    .even_in_maintenance_mode();
            }
            for (name, exempt) in [("ordinary", false), ("exempt", true)] {
                let waits = profile == "pause-repeat" && !exempt;
                let event = schedule.call_with_output(move |app, output| {
                    Box::pin(async move {
                        let mut receipt = tokio::fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(app.base_path().join(name))
                            .await
                            .map_err(console_error)?;
                        use tokio::io::AsyncWriteExt as _;
                        receipt.write_all(b"ran\n").await.map_err(console_error)?;
                        if waits {
                            timeout(Duration::from_secs(4), async {
                                while !app.base_path().join("release").exists() {
                                    sleep(Duration::from_millis(10)).await;
                                }
                            })
                            .await
                            .map_err(console_error)?;
                        }
                        output.comment(name);
                        Ok(())
                    })
                });
                event.name(name);
                if waits {
                    event.blocking();
                }
                if exempt {
                    if pause {
                        event.even_when_paused();
                    } else {
                        event.even_in_maintenance_mode();
                    }
                }
                if profile.ends_with("-repeat") {
                    event.every_second();
                }
            }
            return Ok(());
        }

        let event = schedule
            .call_with_output(move |app, output| {
                let repeat = profile == "repeat";
                let fail = profile == "overlap";
                Box::pin(async move {
                    let root = app.base_path();
                    let receipt = root.join("receipts");
                    use tokio::io::AsyncWriteExt as _;
                    let mut file = tokio::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(receipt)
                        .await
                        .map_err(console_error)?;
                    file.write_all(b"ran\n").await.map_err(console_error)?;
                    if !repeat {
                        timeout(Duration::from_secs(9), async {
                            while !root.join("release").exists() {
                                sleep(Duration::from_millis(10)).await;
                            }
                        })
                        .await
                        .map_err(console_error)?;
                    }
                    output.comment("lock winner");
                    if fail {
                        return Err(ConsoleError::new("overlap holder failed"));
                    }
                    Ok(())
                })
            })
            .name("shared")
            .when_app(|_| true);
        match std::env::var("SCHEDULING_PROFILE").unwrap().as_str() {
            "renewing" => {
                event.without_overlapping_renewing(Duration::from_millis(600))?;
            }
            "overlap" => {
                use openrust::time::ToSpan;
                assert!(event.without_overlapping_for(0u32).is_err());
                assert!(event.without_overlapping_for((-1).seconds()).is_err());
                event.without_overlapping_for(1u32)?;
                event.without_overlapping_for(90.seconds())?;
            }
            "election" => {
                event.on_one_server();
            }
            "runner" => {
                event.on_one_runner();
            }
            "overlap-election" => {
                event.without_overlapping().on_one_runner();
            }
            "repeat" => {
                event.every_second().on_one_server();
            }
            _ => unreachable!(),
        }
        Ok(())
    })
}

fn hook(
    label: &'static str,
) -> impl for<'a> Fn(&'a Application, &'a mut ConsoleOutput) -> ConsoleFuture<'a, Result<(), ConsoleError>>
{
    move |_, output| {
        // Emit immediately so the fixture can compare hooks and synchronous events.
        Box::pin(async move {
            println!("hook {label}");
            output.comment(label);
            Ok(())
        })
    }
}

fn group_task<'a>(
    schedule: &'a mut openrust::console::scheduling::Schedule,
    name: &'static str,
) -> &'a mut openrust::console::scheduling::CallbackEvent {
    let task = schedule.call_with_output(move |_, output| {
        Box::pin(async move {
            output.comment(name);
            Ok(())
        })
    });
    task.name(name);
    task
}

fn console_error(error: impl std::fmt::Display) -> ConsoleError {
    ConsoleError::new(error.to_string())
}

#[tokio::test]
#[ignore = "Spawned by the scheduler integration tests"]
async fn scheduler_artisan_fixture() {
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_cache.rs",
        &openrust::cache::CacheTables,
    )];
    let root = PathBuf::from(std::env::var_os("SCHEDULING_ROOT").unwrap());
    let arguments: Vec<String> =
        serde_json::from_str(&std::env::var("SCHEDULING_ARGS").unwrap()).unwrap();
    let arguments = arguments
        .into_iter()
        .map(OsString::from)
        .collect::<Vec<_>>();
    let app = Application::configure_at(root)
        .with_config(|base, _| {
            let config: serde_json::Map<String, Value> =
                serde_json::from_slice(&std::fs::read(base.join("config.json")).unwrap()).unwrap();
            Ok(config.into_iter().collect())
        })
        .with_migrations(MIGRATIONS)
        .with_route_files(Routing::default().commands(routes))
        .with_exceptions(|exceptions| {
            exceptions.report::<ConsoleError>(|error| {
                if error.to_string().contains("scheduled callback error") {
                    println!("scheduled failure reported");
                }
                ReportDecision::Stop
            });
        })
        .create();
    let status = app.handle_command(&arguments).await.unwrap();
    if status != 0 {
        std::process::exit(status);
    }
}

#[test]
#[ignore = "Spawned as an external executable by schedule:run"]
fn scheduler_external_fixture() {
    let argument = std::env::args().next_back().unwrap();
    assert_eq!(argument, "literal argument");
    println!("{argument}");
    std::process::exit(7);
}

fn root(port: Option<u16>) -> PathBuf {
    static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);
    let sequence = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
    let timestamp = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let id = format!("{}-{timestamp}-{sequence}", std::process::id());
    let root = std::env::temp_dir().join(format!("openrust-scheduling-{id}"));
    std::fs::create_dir(&root).unwrap();
    let config = json!({
        "app":{"env":"testing", "timezone":"UTC", "schedule_timezone":"Asia/Tokyo"},
        "database":{"redis":{"default":{"host":"127.0.0.1","port":port.unwrap_or(6379)}}},
        "cache":{"default":if port.is_some() {"redis"} else {"array"}, "prefix":format!("schedule:{id}:"),
                 "stores":{"redis":{"driver":"redis","connection":"default"},"array":{"driver":"array"}}},
        "mail":{"default":"log","from":{"address":"scheduler@example.test"},"mailers":{"log":{"transport":"log"}}},
        "queue":{"default":"sync","connections":{"sync":{"driver":"sync"}}},
        "logging":{"default":"stderr","channels":{"stderr":{"driver":"stderr"}}}
    });
    std::fs::write(root.join("config.json"), config.to_string()).unwrap();
    root
}

fn artisan(root: &Path, profile: &str, at: u64, args: &[&str]) -> Command {
    let mut process = Command::new(std::env::current_exe().unwrap());
    process
        .args([
            "--exact",
            "scheduler_artisan_fixture",
            "--ignored",
            "--nocapture",
            "--format=terse",
        ])
        .env("SCHEDULING_ROOT", root)
        .env("SCHEDULING_PROFILE", profile)
        .env("SCHEDULING_TIME", at.to_string())
        .env("SCHEDULING_ARGS", serde_json::to_string(args).unwrap())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    process
}

struct RunningScheduler {
    child: tokio::process::Child,
    stdout: File,
    stderr: File,
}

impl RunningScheduler {
    fn start(mut command: Command) -> Self {
        // Use files so waiting for this process never depends on another
        // concurrently launched fixture closing a pipe.
        let stdout = tempfile::tempfile().unwrap();
        let stderr = tempfile::tempfile().unwrap();
        let child = command
            .stdout(stdout.try_clone().unwrap())
            .stderr(stderr.try_clone().unwrap())
            .spawn()
            .unwrap();
        Self {
            child,
            stdout,
            stderr,
        }
    }

    async fn wait_with_output(mut self) -> io::Result<Output> {
        let status = self.child.wait().await?;
        let read = |mut file: File| -> io::Result<Vec<u8>> {
            file.seek(SeekFrom::Start(0))?;
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)?;
            Ok(bytes)
        };
        Ok(Output {
            status,
            stdout: read(self.stdout)?,
            stderr: read(self.stderr)?,
        })
    }
}

async fn run(root: &Path, profile: &str, at: u64, args: &[&str]) -> Output {
    run_with_code(root, profile, at, args, 0).await
}

async fn run_with_code(root: &Path, profile: &str, at: u64, args: &[&str], code: i32) -> Output {
    let output = timeout(
        Duration::from_secs(12),
        artisan(root, profile, at, args).output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        output.status.code(),
        Some(code),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn assert_success(output: &Output) {
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn schedule_json_rows(output: &str) -> Vec<Value> {
    let json = output.lines().find(|line| line.starts_with('[')).unwrap();
    serde_json::from_str(json).unwrap()
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn artisan_creates_scheduled_output_as_the_configured_linux_user() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    if std::env::var_os("TEST_SCHEDULER_LINUX_USER").is_none() {
        return;
    }
    let root = root(None);
    // 允许切换后的用户在隔离目录内创建输出文件。
    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o777)).unwrap();
    let account = Command::new("/usr/bin/id")
        .args(["-u", "nobody"])
        .output()
        .await
        .unwrap();
    assert_success(&account);
    let uid: u32 = String::from_utf8(account.stdout)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    run(&root, "system-user", MONDAY, &["schedule:run"]).await;
    let output = root.join("system-user.txt");
    assert_eq!(std::fs::read_to_string(&output).unwrap(), "nobody\n");
    assert_eq!(std::fs::metadata(output).unwrap().uid(), uid);
}

#[tokio::test]
async fn artisan_runs_due_tasks_and_reports_failures_without_stopping_the_schedule() {
    let root = root(None);
    let first = run_with_code(&root, "basic", MONDAY, &["schedule:run"], 1).await;
    let second = run_with_code(&root, "basic", MONDAY, &["schedule:run"], 1).await;
    let stdout = String::from_utf8(first.stdout).unwrap();
    let stderr = String::from_utf8(first.stderr).unwrap();
    for expected in [
        "artisan command",
        "local timezone and cron day OR",
        "literal argument",
        "scheduled failure reported",
        "queued ",
    ] {
        assert!(stdout.contains(expected), "{expected}: {stdout}\n{stderr}");
    }
    assert!(!stdout.contains("should not run"));
    assert!(stdout.contains("skipped filtered task"));
    let exit = if cfg!(windows) {
        "exit code: 7"
    } else {
        "exit status: 7"
    };
    assert!(stderr.contains(exit), "{stderr}");
    assert!(stderr.contains("scheduled callback error"), "{stderr}");
    let uuid = stdout
        .lines()
        .find_map(|line| line.strip_prefix("queued "))
        .unwrap();
    assert!(!String::from_utf8(second.stdout).unwrap().contains(uuid));
    let output = run(&root, "basic", MONDAY, &["schedule:list", "-v"]).await;
    let listing = String::from_utf8(output.stdout).unwrap();
    assert!(
        listing.contains("fixture:hello") && listing.contains("+00:00"),
        "{listing}"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn artisan_lists_environments_and_sorts_by_next_due_in_the_display_timezone() {
    let root = root(None);
    let stdout = |output: Output| String::from_utf8(output.stdout).unwrap();
    let default = stdout(run(&root, "listing", MONDAY, &["schedule:list"]).await);
    assert!(default.find("listed:general").unwrap() < default.find("listed:staging").unwrap());
    assert!(default.contains("Next Due: 1 hour from now"));
    assert!(!default.contains("General maintenance"));

    let selected = stdout(
        run(
            &root,
            "listing",
            MONDAY,
            &["schedule:list", "--environment=production", "--next"],
        )
        .await,
    );
    assert!(!selected.contains("listed:staging"));
    assert!(selected.find("listed:production").unwrap() < selected.find("listed:general").unwrap());

    let sorted = stdout(
        run(
            &root,
            "listing",
            MONDAY,
            &[
                "schedule:list",
                "--environment=production",
                "--environment=staging",
                "--next",
                "--timezone=Asia/Kolkata",
                "-v",
            ],
        )
        .await,
    );
    let tasks: Vec<_> = sorted
        .lines()
        .filter(|row| row.contains("listed:"))
        .collect();
    assert_eq!(tasks.len(), 3, "{sorted}");
    for (row, command, time) in [
        (tasks[0], "listed:staging", "14:00:00"),
        (tasks[1], "listed:production", "14:00:00"),
        (tasks[2], "listed:general", "14:30:00"),
    ] {
        assert!(row.contains(command), "{row}");
        assert!(
            row.ends_with(&format!("Next Due: 2026-01-05 {time} +05:30")),
            "{row}"
        );
    }
    assert!(sorted.contains("⇁ General maintenance"));
    assert!(sorted.contains(&format!(
        "{} artisan listed:general",
        std::env::current_exe().unwrap().display()
    )));

    let invalid = artisan(
        &root,
        "listing",
        MONDAY,
        &["schedule:list", "--timezone=not-a-zone"],
    )
    .output()
    .await
    .unwrap();
    assert!(!invalid.status.success());
    assert!(!stdout(invalid).contains("listed:"));
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn artisan_schedule_list_styles_columns_and_keeps_json_plain() {
    let root = root(None);
    let styled = artisan(&root, "listing", MONDAY, &["schedule:list", "--ansi"])
        .env("COLUMNS", "90")
        .output()
        .await
        .unwrap();
    assert_success(&styled);
    let styled = String::from_utf8(styled.stdout).unwrap();
    assert!(styled.contains("\x1b[33m0  9"));
    assert!(styled.contains("\x1b[33;1m--force\x1b[39;22m"));

    let plain = artisan(&root, "listing", MONDAY, &["schedule:list", "--no-ansi"])
        .env("FORCE_COLOR", "1")
        .env("COLUMNS", "90")
        .output()
        .await
        .unwrap();
    assert_success(&plain);
    let plain = String::from_utf8(plain.stdout).unwrap();
    assert!(!plain.contains('\x1b'));
    let row = plain
        .lines()
        .find(|line| line.contains("listed:general"))
        .unwrap();
    assert!(row.contains(".... Next Due: 1 hour from now"), "{row}");
    assert_eq!(::console::measure_text_width(row), 88);

    let json = run(
        &root,
        "listing",
        MONDAY,
        &["schedule:list", "--json", "-v", "--ansi"],
    )
    .await;
    let stdout = String::from_utf8(json.stdout).unwrap();
    assert!(!stdout.contains('\x1b'));
    let rows = schedule_json_rows(&stdout);
    assert!(
        rows[0]["command"]
            .as_str()
            .unwrap()
            .ends_with(" artisan listed:general --force")
    );
    assert_eq!(rows[0]["description"], "General maintenance");
    std::fs::remove_dir_all(root).unwrap();
}

async fn wait_for_receipts(root: &Path, count: usize) {
    timeout(Duration::from_secs(8), async {
        while std::fs::read_to_string(root.join("receipts"))
            .unwrap_or_default()
            .lines()
            .count()
            < count
        {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
#[cfg(feature = "redis")]
async fn artisan_overlap_leaves_the_next_minute_election_open_on_redis() {
    let Ok(port) = std::env::var("TEST_REDIS_PORT") else {
        assert!(
            std::env::var_os("REQUIRE_REDIS").is_none(),
            "Redis fixture is required"
        );
        return;
    };
    let root = root(Some(port.parse().unwrap()));
    assert_overlap_leaves_election_open(&root).await;
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn artisan_overlap_leaves_the_next_minute_election_open_on_file_cache() {
    let root = root(None);
    let path = root.join("config.json");
    let mut config: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    config["cache"]["default"] = json!("file");
    config["cache"]["stores"]["file"] = json!({"driver":"file","path":"cache"});
    std::fs::write(path, config.to_string()).unwrap();
    assert_overlap_leaves_election_open(&root).await;
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn artisan_overlap_leaves_the_next_minute_election_open_on_database_cache() {
    let root = root(None);
    let path = root.join("config.json");
    let mut config: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let connection =
        match std::env::var("TEST_MYSQL_URL").or_else(|_| std::env::var("TEST_POSTGRES_URL")) {
            Ok(url) => {
                let id = uuid::Uuid::new_v4().simple();
                json!({"url":url,"prefix":format!("schedule_{id}_")})
            }
            Err(_) => {
                let database = root.join("schedule.sqlite");
                File::create(&database).unwrap();
                json!({"driver":"sqlite","database":database})
            }
        };
    config["database"]["default"] = json!("scheduler");
    config["database"]["connections"] = json!({"scheduler":connection});
    config["app"]["locale"] = json!("en");
    config["app"]["fallback_locale"] = json!("en");
    config["cache"]["default"] = json!("database");
    config["cache"]["stores"]["database"] = json!({"driver":"database"});
    std::fs::write(path, config.to_string()).unwrap();
    run(&root, "overlap-election", MONDAY, &["migrate", "--force"]).await;
    assert_overlap_leaves_election_open(&root).await;
    run(
        &root,
        "overlap-election",
        MONDAY,
        &["migrate:rollback", "--force"],
    )
    .await;
    std::fs::remove_dir_all(root).unwrap();
}

async fn assert_overlap_leaves_election_open(root: &Path) {
    let profile = "overlap-election";
    let command = ["schedule:run"];
    let holder = RunningScheduler::start(artisan(root, profile, MONDAY, &command));
    wait_for_receipts(root, 1).await;

    let next_minute = MONDAY + 60;
    let skipped =
        String::from_utf8(run(root, profile, next_minute, &command).await.stdout).unwrap();
    assert!(skipped.contains("skipped shared"), "{skipped}");
    assert!(!skipped.contains("lock winner"), "{skipped}");

    std::fs::write(root.join("release"), "").unwrap();
    let finished = timeout(Duration::from_secs(5), holder.wait_with_output())
        .await
        .unwrap()
        .unwrap();
    assert!(finished.status.success(), "{finished:?}");

    let winner = String::from_utf8(run(root, profile, next_minute, &command).await.stdout).unwrap();
    assert!(winner.contains("lock winner"), "{winner}");
    let other = String::from_utf8(run(root, profile, next_minute, &command).await.stdout).unwrap();
    assert!(other.contains("skipped shared"), "{other}");
    assert!(!other.contains("lock winner"), "{other}");
    assert_eq!(
        std::fs::read_to_string(root.join("receipts")).unwrap(),
        "ran\nran\n"
    );
}

#[tokio::test]
#[cfg(feature = "redis")]
async fn artisan_instances_coordinate_overlap_election_and_interrupt_on_redis() {
    let Ok(port) = std::env::var("TEST_REDIS_PORT") else {
        assert!(
            std::env::var_os("REQUIRE_REDIS").is_none(),
            "Redis fixture is required"
        );
        return;
    };
    let port = port.parse().unwrap();
    for profile in ["overlap", "election", "renewing"] {
        let root = root(Some(port));
        let winner = RunningScheduler::start(artisan(&root, profile, MONDAY, &["schedule:run"]));
        wait_for_receipts(&root, 1).await;
        if profile == "renewing" {
            sleep(Duration::from_millis(1500)).await;
        }
        if profile == "overlap" {
            let config: Value =
                serde_json::from_slice(&std::fs::read(root.join("config.json")).unwrap()).unwrap();
            let prefix = config["cache"]["prefix"].as_str().unwrap();
            let client = redis::Client::open(format!("redis://127.0.0.1:{port}/0")).unwrap();
            let mut connection = client.get_multiplexed_async_connection().await.unwrap();
            let keys: Vec<String> = redis::cmd("KEYS")
                .arg(format!("{prefix}*"))
                .query_async(&mut connection)
                .await
                .unwrap();
            let mut durations = Vec::new();
            for key in keys {
                let ttl: i64 = redis::cmd("PTTL")
                    .arg(key)
                    .query_async(&mut connection)
                    .await
                    .unwrap();
                durations.push(ttl);
            }
            assert!(
                durations.iter().any(|ttl| (80_000..=90_000).contains(ttl)),
                "{durations:?}"
            );
        }
        // 旧入口赢得本分钟的选举，新入口也必须读到同一把锁。
        let next = if profile == "election" {
            "runner"
        } else {
            profile
        };
        let contender = run(&root, next, MONDAY, &["schedule:run", "--whisper"]).await;
        let stdout = String::from_utf8(contender.stdout).unwrap();
        assert!(!stdout.contains("lock winner") && !stdout.contains("No scheduled commands"));
        assert!(stdout.contains("skipped shared"), "{stdout}");
        std::fs::write(root.join("release"), "").unwrap();
        let winner = timeout(Duration::from_secs(5), winner.wait_with_output())
            .await
            .unwrap()
            .unwrap();
        let code = i32::from(profile == "overlap");
        assert_eq!(winner.status.code(), Some(code));

        let after = run_with_code(&root, next, MONDAY, &["schedule:run"], code).await;
        let stdout = String::from_utf8(after.stdout).unwrap();
        assert_eq!(stdout.contains("lock winner"), profile != "election");
        assert_eq!(
            stdout.contains("No scheduled commands"),
            profile == "election"
        );
        run_with_code(&root, next, MONDAY + 60, &["schedule:run"], code).await;
        let count = if profile == "election" { 2 } else { 3 };
        assert_eq!(
            std::fs::read_to_string(root.join("receipts"))
                .unwrap()
                .lines()
                .count(),
            count
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    let takeover = root(Some(port));
    let holder = RunningScheduler::start(artisan(&takeover, "renewing", MONDAY, &["schedule:run"]));
    wait_for_receipts(&takeover, 1).await;
    run(&takeover, "renewing", MONDAY, &["schedule:clear-cache"]).await;
    let successor =
        RunningScheduler::start(artisan(&takeover, "renewing", MONDAY, &["schedule:run"]));
    wait_for_receipts(&takeover, 2).await;
    let lost = timeout(Duration::from_secs(3), holder.wait_with_output())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(lost.status.code(), Some(1));
    assert!(!String::from_utf8_lossy(&lost.stdout).contains("lock winner"));
    let contender = run(&takeover, "renewing", MONDAY, &["schedule:run"]).await;
    assert!(String::from_utf8_lossy(&contender.stdout).contains("skipped shared"));
    std::fs::write(takeover.join("release"), "").unwrap();
    assert_success(&successor.wait_with_output().await.unwrap());
    std::fs::remove_dir_all(takeover).unwrap();

    let root = root(Some(port));
    let winner = RunningScheduler::start(artisan(&root, "repeat", MONDAY + 54, &["schedule:run"]));
    wait_for_receipts(&root, 2).await;
    let reload = run(&root, "repeat", MONDAY + 54, &["reload", "--except=queue"]).await;
    let output = String::from_utf8(reload.stdout).unwrap();
    assert!(output.contains("schedule ... DONE") && !output.contains("queue ..."));
    assert_success(
        &timeout(Duration::from_secs(3), winner.wait_with_output())
            .await
            .unwrap()
            .unwrap(),
    );
    assert_eq!(
        std::fs::read_to_string(root.join("receipts"))
            .unwrap()
            .lines()
            .count(),
        2
    );
    std::fs::remove_dir_all(root).unwrap();
}

fn pause_root(port: Option<u16>) -> PathBuf {
    let root = root(port);
    if port.is_none() {
        let config_path = root.join("config.json");
        let mut config: Value =
            serde_json::from_slice(&std::fs::read(&config_path).unwrap()).unwrap();
        config["cache"]["default"] = json!("file");
        config["cache"]["stores"]["file"] = json!({"driver":"file","path":"scheduler-cache"});
        std::fs::write(config_path, config.to_string()).unwrap();
    }
    root
}

#[tokio::test]
async fn artisan_pauses_and_resumes_scheduler_with_typed_events_and_isolation() {
    let redis = std::env::var("TEST_REDIS_PORT")
        .ok()
        .map(|port| port.parse().unwrap());
    for port in std::iter::once(None).chain(redis.map(Some)) {
        let active = pause_root(port);
        let other = pause_root(port);
        let pause = run(&active, "pause", MONDAY, &["schedule:pause"]).await;
        assert!(String::from_utf8_lossy(&pause.stdout).contains("event console.schedule_paused"));
        let list = run(&active, "pause", MONDAY, &["schedule:list"]).await;
        assert!(String::from_utf8_lossy(&list.stdout).contains("ordinary"));

        let (paused, _) = tokio::join!(
            run(&active, "pause", MONDAY, &["schedule:run"]),
            run(&other, "pause", MONDAY, &["schedule:run"]),
        );
        let stdout = String::from_utf8_lossy(&paused.stdout);
        assert!(stdout.contains("skipped ordinary"), "{stdout}");
        assert!(stdout.contains("maintenance example ran"), "{stdout}");
        assert_eq!(maintenance_receipts(&active, "ordinary"), 0);
        assert_eq!(maintenance_receipts(&active, "exempt"), 1);
        assert_eq!(maintenance_receipts(&other, "ordinary"), 1);

        run(&active, "pause", MONDAY, &["down"]).await;
        let maintenance = run(&active, "pause", MONDAY, &["schedule:run"]).await;
        assert!(String::from_utf8_lossy(&maintenance.stdout).contains("No scheduled commands"));
        assert_eq!(maintenance_receipts(&active, "exempt"), 1);
        run(&active, "pause", MONDAY, &["up"]).await;

        let refused = artisan(&active, "pause-disabled", MONDAY, &["schedule:pause"])
            .output()
            .await
            .unwrap();
        assert_eq!(refused.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&refused.stderr).contains("pausing is currently disabled"));
        assert!(
            !String::from_utf8_lossy(&refused.stdout).contains("event console.schedule_paused")
        );
        run(&active, "pause-disabled", MONDAY, &["schedule:run"]).await;
        assert_eq!(maintenance_receipts(&active, "ordinary"), 1);

        for (command, profile) in [
            ("schedule:continue", "pause-disabled"),
            ("schedule:resume", "pause"),
        ] {
            let resume = run(&active, profile, MONDAY, &[command]).await;
            assert!(
                String::from_utf8_lossy(&resume.stdout).contains("event console.schedule_resumed")
            );
            run(&active, "pause", MONDAY, &["schedule:run"]).await;
            run(&active, "pause", MONDAY, &["schedule:pause"]).await;
        }
        assert_eq!(maintenance_receipts(&active, "ordinary"), 3);
        run(&active, "pause", MONDAY, &["schedule:resume"]).await;
        std::fs::remove_dir_all(active).unwrap();
        std::fs::remove_dir_all(other).unwrap();
    }
}

#[tokio::test]
async fn artisan_sub_minute_scheduler_observes_pause_and_resume_in_same_run() {
    let root = pause_root(None);
    let at = MONDAY + 53;
    let profile = "pause-repeat";
    let runner = RunningScheduler::start(artisan(&root, profile, at, &["schedule:run"]));
    let wait_for = |name, count| {
        let root = &root;
        async move {
            timeout(Duration::from_secs(4), async {
                while maintenance_receipts(root, name) < count {
                    sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap();
        }
    };
    wait_for("ordinary", 1).await;
    run(&root, profile, at, &["schedule:pause"]).await;
    assert_eq!(maintenance_receipts(&root, "exempt"), 0);
    std::fs::write(root.join("release"), "").unwrap();
    wait_for("exempt", 2).await;
    assert_eq!(maintenance_receipts(&root, "ordinary"), 1);
    run(&root, profile, at, &["schedule:resume"]).await;
    wait_for("ordinary", 2).await;
    let output = timeout(Duration::from_secs(8), runner.wait_with_output())
        .await
        .unwrap()
        .unwrap();
    assert_success(&output);
    assert!(String::from_utf8_lossy(&output.stdout).contains("skipped ordinary"));
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn artisan_pause_reports_cache_errors_without_emitting_success_events() {
    let root = pause_root(None);
    let config_path = root.join("config.json");
    let mut config: Value = serde_json::from_slice(&std::fs::read(&config_path).unwrap()).unwrap();
    config["cache"]["default"] = json!("unconfigured");
    std::fs::write(config_path, config.to_string()).unwrap();
    for command in ["schedule:pause", "schedule:resume"] {
        let output = artisan(&root, "pause", MONDAY, &[command])
            .output()
            .await
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&output.stderr).contains("unconfigured"));
        assert!(!String::from_utf8_lossy(&output.stdout).contains("event console.schedule_"));
    }
    std::fs::remove_dir_all(root).unwrap();
}

fn maintenance_receipts(root: &Path, name: &str) -> usize {
    std::fs::read_to_string(root.join(name))
        .unwrap_or_default()
        .lines()
        .count()
}

#[tokio::test]
async fn artisan_maintenance_skips_ordinary_tasks_and_keeps_apps_isolated() {
    let redis = std::env::var("TEST_REDIS_PORT")
        .ok()
        .map(|port| port.parse().unwrap());
    for port in std::iter::once(None).chain(redis.map(Some)) {
        let active = root(port);
        let other = root(port);
        if port.is_some() {
            for base in [&active, &other] {
                let path = base.join("config.json");
                let mut config: Value =
                    serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
                config["app"]["maintenance"] = json!({"driver":"cache","store":"redis"});
                std::fs::write(path, config.to_string()).unwrap();
            }
        }
        run(&active, "maintenance", MONDAY, &["down"]).await;
        let (down, _) = tokio::join!(
            run(&active, "maintenance", MONDAY, &["schedule:run"]),
            run(&other, "maintenance", MONDAY, &["schedule:run"]),
        );
        let stdout = String::from_utf8_lossy(&down.stdout);
        assert!(stdout.contains("maintenance example ran"));
        assert!(!stdout.contains("No scheduled commands"));
        assert_eq!(maintenance_receipts(&active, "ordinary"), 0);
        assert_eq!(maintenance_receipts(&active, "exempt"), 1);
        assert_eq!(maintenance_receipts(&other, "ordinary"), 1);
        assert_eq!(maintenance_receipts(&other, "exempt"), 1);
        run(&active, "maintenance", MONDAY, &["up"]).await;
        run(&active, "maintenance", MONDAY, &["schedule:run"]).await;
        assert_eq!(maintenance_receipts(&active, "ordinary"), 1);
        assert_eq!(maintenance_receipts(&active, "exempt"), 2);
        std::fs::remove_dir_all(active).unwrap();
        std::fs::remove_dir_all(other).unwrap();
    }
}

#[tokio::test]
async fn artisan_sub_minute_tasks_remember_maintenance_until_the_next_run() {
    let root = root(None);
    let at = MONDAY + 53;
    let profile = "maintenance-repeat";
    let runner = RunningScheduler::start(artisan(&root, profile, at, &["schedule:run"]));
    let wait_for_exempt = |count| {
        let root = &root;
        async move {
            timeout(Duration::from_secs(4), async {
                while maintenance_receipts(root, "exempt") < count {
                    sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap();
        }
    };
    wait_for_exempt(1).await;
    run(&root, profile, at, &["down"]).await;
    wait_for_exempt(2).await;
    assert_eq!(maintenance_receipts(&root, "ordinary"), 1);
    run(&root, profile, at, &["up"]).await;
    wait_for_exempt(3).await;
    assert_eq!(maintenance_receipts(&root, "ordinary"), 1);
    assert_success(
        &timeout(Duration::from_secs(8), runner.wait_with_output())
            .await
            .unwrap()
            .unwrap(),
    );
    assert_eq!(maintenance_receipts(&root, "ordinary"), 1);
    run(&root, "maintenance", MONDAY + 60, &["schedule:run"]).await;
    assert_eq!(maintenance_receipts(&root, "ordinary"), 2);
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn artisan_schedule_calendar_frequencies_run_on_the_correct_dates() {
    let root = root(None);
    let output = run(
        &root,
        "calendar",
        MONDAY,
        &["schedule:list", "--json", "--timezone=UTC"],
    )
    .await;
    let text = String::from_utf8(output.stdout).unwrap();
    let rows = schedule_json_rows(&text);
    for (name, expression) in [
        ("daily-pair", "0 8,20 * * *"),
        ("daily-at-pair", "15 8,20 * * *"),
        ("weekly", "0 0 * * 0"),
        ("weekly-on", "0 8 * * 1"),
        ("days", "0 8 * * 1,3"),
        ("monthly", "0 0 1 * *"),
        ("monthly-on", "0 8 29 * *"),
        ("days-of-month", "30 9 1,15 * *"),
        ("twice-monthly", "0 8 1,15 * *"),
        ("last-day", "0 8 L * *"),
        ("quarterly", "0 0 1 1,4,7,10 *"),
        ("quarterly-on", "0 8 1 1,4,7,10 *"),
        ("yearly", "0 0 1 1 *"),
        ("leap-day", "0 8 29 2 *"),
    ] {
        let row = rows.iter().find(|row| row["description"] == name).unwrap();
        assert_eq!(row["expression"], expression, "{name}");
    }
    for (date, expected) in [
        ("2026-01-01T00:00:00Z", 3),
        ("2026-04-01T08:00:00Z", 4),
        ("2026-02-28T08:00:00Z", 2),
        ("2028-02-29T08:00:00Z", 4),
        ("2026-01-05T08:15:00Z", 1),
    ] {
        let at: jiff::Timestamp = date.parse().unwrap();
        let output = run(&root, "calendar", at.as_second() as u64, &["schedule:run"]).await;
        let text = String::from_utf8(output.stdout).unwrap();
        assert_eq!(
            text.matches("artisan command").count(),
            expected,
            "{date}: {text}"
        );
    }
    let invalid = artisan(&root, "calendar-invalid", MONDAY, &["schedule:run"])
        .output()
        .await
        .unwrap();
    assert!(!invalid.status.success());
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn artisan_schedule_frequency_fields_compose_with_weekday_constraints() {
    let root = root(None);
    let output = run(
        &root,
        "frequencies",
        MONDAY,
        &["schedule:list", "--json", "--timezone=UTC"],
    )
    .await;
    let text = String::from_utf8(output.stdout).unwrap();
    let rows = schedule_json_rows(&text);
    for (name, expression) in [
        ("hourly-weekdays", "0 * * * 1-5"),
        ("five-minute-weekends", "*/5 * * * 0,6"),
        ("two-hour-monday", "0 */2 * * 1"),
        ("tuesday-override", "0 8 * * 2"),
    ] {
        let row = rows.iter().find(|row| row["description"] == name).unwrap();
        assert_eq!(row["expression"], expression);
    }
    let output = run(&root, "frequencies", MONDAY, &["schedule:run"]).await;
    assert_eq!(
        String::from_utf8(output.stdout)
            .unwrap()
            .matches("artisan command")
            .count(),
        2
    );
    let invalid = artisan(&root, "frequency-invalid", MONDAY, &["schedule:run"])
        .output()
        .await
        .unwrap();
    assert!(!invalid.status.success());
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn artisan_schedule_time_windows_use_the_starting_utc_minute() {
    let root = root(None);
    let stdout = |output: Output| String::from_utf8(output.stdout).unwrap();
    let midnight = MONDAY + 16 * 3600;
    for (at, night, group) in [
        (midnight - 3601, false, false),
        (midnight - 3600, true, false),
        (midnight, true, true),
        (midnight + 4 * 3600 + 59, true, true),
        (midnight + 4 * 3600 + 60, false, false),
    ] {
        let out = stdout(run(&root, "windows", at, &["schedule:run"]).await);
        assert_eq!(out.contains("night marker"), night, "{out}");
        assert_eq!(out.contains("day marker"), !night, "{out}");
        assert_eq!(out.contains("group marker"), group, "{out}");
    }
    let out = stdout(run(&root, "window-snapshot", MONDAY, &["schedule:run"]).await);
    assert!(out.contains("snapshot marker"), "{out}");
    assert!(!out.contains("unexpected next minute"), "{out}");
    let invalid = artisan(&root, "window-invalid", MONDAY, &["schedule:run"])
        .output()
        .await
        .unwrap();
    assert!(!invalid.status.success());
    assert!(
        String::from_utf8_lossy(&invalid.stderr).contains("24:00"),
        "{invalid:?}"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn artisan_schedule_groups_inherit_and_restore_attributes() {
    let root = pause_root(None);
    let profile = "groups";
    let run_output = run(&root, profile, MONDAY, &["schedule:run"]).await;
    let stdout = String::from_utf8_lossy(&run_output.stdout);
    assert!(stdout.contains("maintenance example ran"), "{stdout}");
    assert!(
        stdout.lines().any(|line| line.trim() == "any-environment"),
        "{stdout}"
    );
    assert!(
        !stdout
            .lines()
            .any(|line| line.trim() == "wrong-environment"),
        "{stdout}"
    );
    assert!(stdout.contains("outside"), "{stdout}");

    run(&root, profile, MONDAY, &["down"]).await;
    run(&root, profile, MONDAY, &["schedule:pause"]).await;
    let run_output = run(&root, profile, MONDAY, &["schedule:run"]).await;
    let stdout = String::from_utf8_lossy(&run_output.stdout);
    let task_lines = || stdout.lines().map(str::trim);
    for name in ["inherited", "nested-due", "sibling", "after-error"] {
        assert!(task_lines().any(|line| line == name), "{name}: {stdout}");
    }
    for name in [
        "nested-not-due",
        "filtered",
        "one-shot",
        "outside",
        "maintenance example ran",
    ] {
        assert!(!task_lines().any(|line| line == name), "{name}: {stdout}");
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn artisan_schedule_groups_inherit_sub_minute_frequency_with_task_override() {
    let root = root(None);
    let run_output = run(&root, "groups-repeat", MONDAY + 56, &["schedule:run"]).await;
    let stdout = String::from_utf8_lossy(&run_output.stdout);
    assert!(
        stdout
            .lines()
            .filter(|line| line.trim() == "repeated")
            .count()
            > 1,
        "{stdout}"
    );
    assert_eq!(
        stdout.lines().filter(|line| line.trim() == "once").count(),
        1,
        "{stdout}"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn artisan_dispatches_foreground_task_events_in_order() {
    let active = root(None);
    let isolated = root(None);
    let (with_events, without_events) = tokio::join!(
        run_with_code(&active, "events", MONDAY, &["schedule:run"], 1),
        run_with_code(&isolated, "events-isolated", MONDAY, &["schedule:run"], 1),
    );
    let stdout = String::from_utf8_lossy(&with_events.stdout);
    let events: Vec<_> = stdout
        .lines()
        .filter(|line| {
            ["starting ", "finished ", "failed ", "skipped "]
                .iter()
                .any(|prefix| line.starts_with(prefix))
        })
        .map(|line| line.split_once(':').map_or(line, |(name, _)| name))
        .collect();
    assert_eq!(
        events,
        [
            "starting success",
            "finished success",
            "starting nonzero",
            "finished nonzero",
            "failed nonzero",
            "starting exception",
            "failed exception",
            "starting spawn-error",
            "failed spawn-error",
            "skipped filtered",
            "starting listener-error",
            "finished listener-error",
            "failed listener-error",
            "starting last",
            "finished last",
        ],
        "{stdout}"
    );
    assert!(stdout.contains("failed exception: scheduled callback error"));
    assert!(stdout.contains("failed listener-error: event listener failed"));
    assert!(
        stdout.find("failed exception:").unwrap()
            < stdout.find("scheduled failure reported").unwrap()
    );
    let other = String::from_utf8_lossy(&without_events.stdout);
    assert!(!other.contains("starting success"), "{other}");
    assert!(other.lines().any(|line| line.trim() == "last"), "{other}");
    std::fs::remove_dir_all(active).unwrap();
    std::fs::remove_dir_all(isolated).unwrap();
}

#[tokio::test]
async fn artisan_runs_task_hooks_in_order_with_group_inheritance() {
    let root = root(None);
    let result = run_with_code(&root, "hooks", MONDAY, &["schedule:run"], 1).await;
    let stdout = String::from_utf8_lossy(&result.stdout);
    let trace: Vec<_> = stdout
        .lines()
        .filter(|line| {
            ["starting ", "hook ", "finished ", "failed "]
                .iter()
                .any(|prefix| line.starts_with(prefix))
        })
        .map(|line| line.split_once(':').map_or(line, |(name, _)| name))
        .collect();
    assert_eq!(
        trace,
        [
            "starting hook-success",
            "hook group-before",
            "hook nested-before",
            "hook task-before",
            "hook group-after",
            "hook group-success",
            "hook task-then",
            "finished hook-success",
            "starting hook-nonzero",
            "hook group-before",
            "hook group-after",
            "hook group-failure",
            "finished hook-nonzero",
            "failed hook-nonzero",
            "starting hook-callback-error",
            "hook group-before",
            "hook group-after",
            "hook group-failure",
            "failed hook-callback-error",
            "starting before-error",
            "failed before-error",
            "starting after-error",
            "failed after-error",
            "starting outside",
            "finished outside",
        ],
        "{stdout}"
    );
    assert!(stdout.contains("failed before-error: before hook error"));
    assert!(stdout.contains("failed after-error: after hook error"));
    assert!(!stdout.lines().any(|line| line == "before-error"));
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn artisan_redirects_scheduled_output_and_passes_failed_output_to_hooks() {
    let root = root(None);
    for name in ["overwrite.log", "append.log"] {
        std::fs::write(root.join(name), b"existing\n").unwrap();
    }
    for _ in 0..2 {
        let result = run_with_code(&root, "output", MONDAY, &["schedule:run"], 1).await;
        assert!(!String::from_utf8_lossy(&result.stdout).contains("artisan command"));
    }
    assert_eq!(
        std::fs::read(root.join("overwrite.log")).unwrap(),
        b"artisan command\n"
    );
    assert_eq!(
        std::fs::read(root.join("append.log")).unwrap(),
        b"existing\nartisan command\nartisan command\n"
    );
    let failure = std::fs::read(root.join("failure.log")).unwrap();
    assert!(!failure.is_empty());
    assert_eq!(
        std::fs::read(root.join("failure-hook.log")).unwrap(),
        failure
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn artisan_emails_scheduled_output_and_manually_runs_selected_commands() {
    let root = root(None);
    let scheduled = run_with_code(&root, "output-mail", MONDAY, &["schedule:run"], 1).await;
    let delivered = String::from_utf8_lossy(&scheduled.stderr);
    assert!(delivered.contains("success@example.test"), "{scheduled:?}");
    assert!(delivered.contains("failure@example.test"), "{scheduled:?}");
    assert!(
        delivered.contains("Scheduled success") && delivered.contains("artisan command"),
        "{scheduled:?}"
    );
    assert!(
        !delivered.contains("unexpected@example.test"),
        "{scheduled:?}"
    );
    let selected = run(
        &root,
        "basic",
        MONDAY + 3600,
        &["schedule:test", "--name=fixture:hello"],
    )
    .await;
    let selected = String::from_utf8_lossy(&selected.stdout);
    assert!(
        selected.contains("Running [fixture:hello]") && selected.contains("artisan command"),
        "{selected}"
    );
    let missing = run(&root, "basic", MONDAY, &["schedule:test", "--name=unknown"]).await;
    assert!(String::from_utf8_lossy(&missing.stdout).contains("No matching scheduled command"));
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
#[cfg(feature = "redis")]
async fn artisan_clears_redis_schedule_mutexes_for_registered_tasks() {
    let Ok(port) = std::env::var("TEST_REDIS_PORT") else {
        assert!(std::env::var_os("REQUIRE_REDIS").is_none());
        return;
    };
    let root = root(Some(port.parse().unwrap()));
    let winner = RunningScheduler::start(artisan(&root, "overlap", MONDAY, &["schedule:run"]));
    wait_for_receipts(&root, 1).await;
    let list_mutex = async || {
        let output = run(&root, "overlap", MONDAY, &["schedule:list", "--json"]).await;
        let stdout = String::from_utf8(output.stdout).unwrap();
        let rows = schedule_json_rows(&stdout);
        rows.into_iter()
            .find(|row| row["command"] == "shared")
            .unwrap()["has_mutex"]
            .clone()
    };
    assert_eq!(list_mutex().await, true);
    let held = run(&root, "overlap", MONDAY, &["schedule:list"]).await;
    assert!(String::from_utf8_lossy(&held.stdout).contains("Has Mutex › Next Due:"));
    let cleared = run(&root, "overlap", MONDAY, &["schedule:clear-cache"]).await;
    assert!(String::from_utf8_lossy(&cleared.stdout).contains("Deleting mutex for [shared]"));
    let empty = run(&root, "overlap", MONDAY, &["schedule:clear-cache"]).await;
    assert!(String::from_utf8_lossy(&empty.stdout).contains("No mutex files were found"));
    assert_eq!(list_mutex().await, false);
    let cleared = run(&root, "overlap", MONDAY, &["schedule:list"]).await;
    assert!(!String::from_utf8_lossy(&cleared.stdout).contains("Has Mutex ›"));
    std::fs::write(root.join("release"), "").unwrap();
    let winner = timeout(Duration::from_secs(5), winner.wait_with_output())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(winner.status.code(), Some(1));
    run_with_code(&root, "overlap", MONDAY, &["schedule:run"], 1).await;
    wait_for_receipts(&root, 2).await;
    std::fs::remove_dir_all(root).unwrap();
}
