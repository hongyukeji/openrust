use std::{ffi::OsString, fmt::Write, path::PathBuf, sync::Arc, time::Duration};

use croner::{
    Cron,
    parser::{CronParser, Seconds, Year},
};
use jiff::{
    Timestamp,
    civil::{Time, Weekday},
    tz::TimeZone,
};
use serde_json::{Map, Value};

use crate::{
    console::{ConsoleError, ConsoleFuture, Output},
    container::{CallbackResult, Container, TypedCallback},
    event::{Event as TypedEvent, Listener},
    foundation::Application,
    queue::DispatchOptions,
};

use super::{
    FilterResult, TaskResult,
    filter::{Predicate, boxed_filter},
    scheduled_job::ScheduledJob,
};

/// 将调度重叠锁的租期转换为精确时长。
pub trait IntoOverlapDuration {
    fn into_overlap_duration(self) -> Duration;
}

impl<T: Into<crate::time::ExactDuration>> IntoOverlapDuration for T {
    fn into_overlap_duration(self) -> Duration {
        self.into().into()
    }
}

impl IntoOverlapDuration for u32 {
    fn into_overlap_duration(self) -> Duration {
        Duration::from_secs(u64::from(self) * 60)
    }
}

pub(super) fn overlap_duration(
    duration: impl IntoOverlapDuration,
) -> Result<Duration, ConsoleError> {
    let duration = duration.into_overlap_duration();
    if duration.is_zero() {
        return Err(ConsoleError::new("重叠锁的租期必须大于零。"));
    }
    Ok(duration)
}

pub(super) type Callback = dyn for<'a> Fn(&'a Application, &'a mut Output) -> ConsoleFuture<'a, Result<(), ConsoleError>>
    + Send
    + Sync;
pub(super) type CompletionHook =
    dyn Fn(TypedEvent<TaskResult>) -> ConsoleFuture<'static, crate::Result<()>> + Send + Sync;
pub(super) type DependencyCheck = fn(&Container) -> Option<&'static str>;

pub(super) fn console_error(error: crate::Error) -> ConsoleError {
    let source: Box<dyn std::error::Error + Send + Sync> = error.into();
    ConsoleError(crate::console::ConsoleFailure::Source(source.into()))
}

pub(super) fn box_callback<H, Args>(callback: H) -> Arc<Callback>
where
    H: TypedCallback<Args>,
    H::Output: CallbackResult,
{
    let callback = Arc::new(callback);
    Arc::new(move |_, _| {
        let callback = callback.clone();
        Box::pin(async move {
            callback
                .call()
                .await
                .and_then(CallbackResult::into_result)
                .map_err(console_error)
        })
    })
}

pub(super) fn box_listener<H: Listener<TaskResult, Args>, Args>(
    listener: H,
) -> Arc<CompletionHook> {
    let listener = Arc::new(listener);
    Arc::new(move |event| {
        let listener = listener.clone();
        Box::pin(async move { listener.call(event).await })
    })
}
type OutputHook = dyn for<'a> Fn(
        &'a Application,
        &'a mut Output,
        &'a [u8],
    ) -> ConsoleFuture<'a, Result<(), ConsoleError>>
    + Send
    + Sync;

enum AfterHook {
    Email {
        recipients: Vec<crate::mail::mailables::Address>,
        only_if_output: bool,
    },
    Plain(Arc<Callback>),
    Typed(Arc<CompletionHook>),
    WithOutput {
        callback: Arc<OutputHook>,
        only_if_output: bool,
    },
}

struct TimeWindow {
    start: Time,
    end: Time,
    inside: bool,
}

impl TimeWindow {
    fn admits(&self, time: Time) -> bool {
        let within = if self.start <= self.end {
            self.start <= time && time <= self.end
        } else {
            self.start <= time || time <= self.end
        };
        within == self.inside
    }
}

#[derive(Clone, Copy)]
pub(super) enum HookKind {
    Before,
    After,
    Success,
    Failure,
}

pub(super) enum Action {
    Callback(Box<Callback>, &'static std::panic::Location<'static>),
    Command(Vec<OsString>),
    Exec(Vec<OsString>),
    Shell(String),
    Job(ScheduledJob, DispatchOptions),
}

/// A scheduled task with a frequency, time zone, and execution constraints.
pub struct Event {
    pub(super) action: Action,
    pub(super) expression: Cron,
    pub(super) cron_text: String,
    pub(super) zone: Option<TimeZone>,
    pub(super) interval: Option<Duration>,
    pub(super) overlap: Option<Duration>,
    pub(super) renew_overlap: bool,
    pub(super) one_server: bool,
    pub(super) description: Option<String>,
    pub(super) command_line: Option<String>,
    user: Option<String>,
    even_in_maintenance_mode: bool,
    even_when_paused: bool,
    pub(super) manual: bool,
    pub(super) environments: Vec<String>,
    windows: Vec<TimeWindow>,
    pub(super) invalid_configuration: Option<ConsoleError>,
    pub(super) dependency_checks: Vec<DependencyCheck>,
    filters: Vec<Arc<Predicate>>,
    skips: Vec<Arc<Predicate>>,
    attributes: Map<String, Value>,
    before_hooks: Vec<Arc<Callback>>,
    after_hooks: Vec<(HookKind, AfterHook)>,
    pub(super) destination: Option<super::task_output::Destination>,
    pub(super) background: bool,
    pub(super) blocking: bool,
}

impl Event {
    pub(super) fn new(action: Action) -> Self {
        Self {
            action,
            expression: "* * * * *".parse().expect("valid default cron"),
            cron_text: "* * * * *".into(),
            zone: None,
            interval: None,
            overlap: None,
            renew_overlap: false,
            one_server: false,
            description: None,
            command_line: None,
            user: None,
            even_in_maintenance_mode: false,
            even_when_paused: false,
            manual: false,
            environments: Vec::new(),
            windows: Vec::new(),
            invalid_configuration: None,
            dependency_checks: Vec::new(),
            filters: Vec::new(),
            skips: Vec::new(),
            attributes: Map::new(),
            before_hooks: Vec::new(),
            after_hooks: Vec::new(),
            destination: None,
            background: false,
            blocking: false,
        }
    }

    pub fn before<H, Args>(&mut self, hook: H) -> &mut Self
    where
        H: TypedCallback<Args>,
        H::Output: CallbackResult,
    {
        self.add_typed_before(box_callback(hook), H::missing_dependency);
        self
    }

    pub fn after<H: Listener<TaskResult, Args>, Args>(&mut self, hook: H) -> &mut Self {
        self.add_completion(HookKind::After, box_listener(hook));
        self
    }

    pub fn on_success<H: Listener<TaskResult, Args>, Args>(&mut self, hook: H) -> &mut Self {
        self.add_completion(HookKind::Success, box_listener(hook));
        self
    }

    pub fn on_failure<H: Listener<TaskResult, Args>, Args>(&mut self, hook: H) -> &mut Self {
        self.add_completion(HookKind::Failure, box_listener(hook));
        self
    }

    pub fn before_io(
        &mut self,
        hook: impl for<'a> Fn(
            &'a Application,
            &'a mut Output,
        ) -> ConsoleFuture<'a, Result<(), ConsoleError>>
        + Send
        + Sync
        + 'static,
    ) -> &mut Self {
        self.add_hook(HookKind::Before, Arc::new(hook));
        self
    }

    pub fn after_io(
        &mut self,
        hook: impl for<'a> Fn(
            &'a Application,
            &'a mut Output,
        ) -> ConsoleFuture<'a, Result<(), ConsoleError>>
        + Send
        + Sync
        + 'static,
    ) -> &mut Self {
        self.add_hook(HookKind::After, Arc::new(hook));
        self
    }

    pub fn then(
        &mut self,
        hook: impl for<'a> Fn(
            &'a Application,
            &'a mut Output,
        ) -> ConsoleFuture<'a, Result<(), ConsoleError>>
        + Send
        + Sync
        + 'static,
    ) -> &mut Self {
        self.after_io(hook)
    }

    pub fn on_success_io(
        &mut self,
        hook: impl for<'a> Fn(
            &'a Application,
            &'a mut Output,
        ) -> ConsoleFuture<'a, Result<(), ConsoleError>>
        + Send
        + Sync
        + 'static,
    ) -> &mut Self {
        self.add_hook(HookKind::Success, Arc::new(hook));
        self
    }

    pub fn on_failure_io(
        &mut self,
        hook: impl for<'a> Fn(
            &'a Application,
            &'a mut Output,
        ) -> ConsoleFuture<'a, Result<(), ConsoleError>>
        + Send
        + Sync
        + 'static,
    ) -> &mut Self {
        self.add_hook(HookKind::Failure, Arc::new(hook));
        self
    }

    pub(super) fn add_hook(&mut self, kind: HookKind, hook: Arc<Callback>) {
        match kind {
            HookKind::Before => self.before_hooks.push(hook),
            _ => self.after_hooks.push((kind, AfterHook::Plain(hook))),
        }
    }

    pub(super) fn add_typed_before(&mut self, hook: Arc<Callback>, check: DependencyCheck) {
        self.before_hooks.push(hook);
        self.dependency_checks.push(check);
    }

    pub(super) fn add_completion(&mut self, kind: HookKind, hook: Arc<CompletionHook>) {
        self.after_hooks.push((kind, AfterHook::Typed(hook)));
    }

    pub(super) async fn call_before_hooks(
        &self,
        app: &Application,
        output: &mut Output,
    ) -> Result<(), ConsoleError> {
        for hook in &self.before_hooks {
            hook(app, output).await?;
        }
        Ok(())
    }

    pub(super) async fn call_after_hooks(
        &self,
        app: &Application,
        output: &mut Output,
        result: &TypedEvent<TaskResult>,
        legacy_output: Option<&[u8]>,
        recorded_timezone: Option<&TimeZone>,
        scheduler_command: &'static str,
    ) -> Result<(), ConsoleError> {
        let run_legacy = legacy_output.is_some();
        let captured = legacy_output.unwrap_or_default();
        let succeeded = result.succeeded();
        let mut legacy_failure = Ok(());
        let mut typed_failure = Ok(());
        for (kind, hook) in &self.after_hooks {
            let applies = match kind {
                HookKind::Before => unreachable!("before hooks are stored separately"),
                HookKind::After => true,
                HookKind::Success => succeeded,
                HookKind::Failure => !succeeded,
            };
            if applies {
                match hook {
                    AfterHook::Typed(hook) => {
                        let attempt = crate::errors::panic::catch(false, async {
                            hook(result.clone()).await
                        })
                        .await;
                        let error = match attempt {
                            Ok(Ok(())) => continue,
                            Ok(Err(error)) => error,
                            Err(panic) => panic.into_error(),
                        };
                        let error = console_error(error);
                        if typed_failure.is_ok() && succeeded {
                            typed_failure = Err(error);
                        } else {
                            let _ = app.report(&error).await;
                        }
                    }
                    AfterHook::Plain(hook) if run_legacy && legacy_failure.is_ok() => {
                        legacy_failure = hook(app, output).await;
                    }
                    AfterHook::WithOutput {
                        callback,
                        only_if_output,
                    } if run_legacy
                        && legacy_failure.is_ok()
                        && (!only_if_output || !captured.is_empty()) =>
                    {
                        legacy_failure = callback(app, output, captured).await;
                    }
                    AfterHook::Email {
                        recipients,
                        only_if_output,
                    } if run_legacy
                        && legacy_failure.is_ok()
                        && (!only_if_output || !captured.is_empty()) =>
                    {
                        let subject = self.description.clone().unwrap_or_else(|| {
                            format!(
                                "Scheduled Job Output For [{}]",
                                self.get_summary_for_display()
                            )
                        });
                        legacy_failure =
                            super::task_output::email(recipients, subject, captured).await;
                    }
                    _ => {}
                }
            }
        }
        legacy_failure?;
        if !run_legacy {
            return typed_failure;
        }
        use crate::{
            contracts::{events::Dispatcher as _, foundation::Application as _},
            events::EventContext,
            support::facades::Event as Events,
        };
        let description = self.description.clone().or_else(|| match &self.action {
            Action::Job(payload, _) => Some(payload.display_name().to_owned()),
            _ => None,
        });
        let completed = Arc::new(crate::console::events::ScheduledTaskCompleted {
            command: match self.action {
                Action::Callback(..) | Action::Job(..) => "Closure".into(),
                _ => self.command_name(),
            },
            description,
            expression: self.cron_text.clone(),
            timezone: recorded_timezone.map(|zone| {
                zone.iana_name()
                    .map(str::to_owned)
                    .unwrap_or_else(|| zone.to_offset(Timestamp::now()).to_string())
            }),
            user: self.user.clone(),
            output: self
                .destination
                .as_ref()
                .map(|destination| app.base_path().join(&destination.path)),
            should_append_output: self
                .destination
                .as_ref()
                .is_some_and(|destination| destination.append),
        });
        let arguments: [&(dyn std::any::Any + Send + Sync); 1] = [&scheduler_command];
        let mut context = EventContext::with_arguments(completed.as_ref(), &arguments);
        Events::dispatcher()
            .map_err(super::error)?
            .dispatch(completed.clone(), &mut context)
            .await
            .map_err(super::error)?;
        typed_failure
    }

    /// 为 Unix 命令配置运行用户。回调和作业保留此属性用于报告。
    pub fn user(&mut self, user: impl Into<String>) -> &mut Self {
        self.user = Some(user.into());
        self
    }

    pub(super) fn execution_user(&self) -> Option<&str> {
        if cfg!(unix)
            && matches!(
                self.action,
                Action::Command(_) | Action::Exec(_) | Action::Shell(_)
            )
        {
            self.user
                .as_deref()
                .filter(|user| !matches!(*user, "" | "0"))
        } else {
            None
        }
    }

    pub fn send_output_to(&mut self, path: impl Into<PathBuf>) -> &mut Self {
        self.destination = Some(super::task_output::Destination {
            path: path.into(),
            append: false,
        });
        self
    }

    pub fn append_output_to(&mut self, path: impl Into<PathBuf>) -> &mut Self {
        self.send_output_to(path);
        self.destination
            .as_mut()
            .expect("destination just set")
            .append = true;
        self
    }

    pub fn run_in_background(&mut self) -> &mut Self {
        if self.renew_overlap {
            self.invalid_configuration = Some(ConsoleError::new("自动续租只支持前台回调"));
        }
        self.background = true;
        self
    }

    pub(super) fn captures_output(&self) -> bool {
        self.after_hooks
            .iter()
            .any(|(_, hook)| matches!(hook, AfterHook::WithOutput { .. } | AfterHook::Email { .. }))
    }

    fn output_hook(
        &mut self,
        kind: HookKind,
        only_if_output: bool,
        callback: impl for<'a> Fn(
            &'a Application,
            &'a mut Output,
            &'a [u8],
        ) -> ConsoleFuture<'a, Result<(), ConsoleError>>
        + Send
        + Sync
        + 'static,
    ) -> &mut Self {
        self.after_hooks.push((
            kind,
            AfterHook::WithOutput {
                callback: Arc::new(callback),
                only_if_output,
            },
        ));
        self
    }

    pub fn then_with_output(
        &mut self,
        callback: impl for<'a> Fn(
            &'a Application,
            &'a mut Output,
            &'a [u8],
        ) -> ConsoleFuture<'a, Result<(), ConsoleError>>
        + Send
        + Sync
        + 'static,
        only_if_output: bool,
    ) -> &mut Self {
        self.output_hook(HookKind::After, only_if_output, callback)
    }

    pub fn on_success_with_output(
        &mut self,
        callback: impl for<'a> Fn(
            &'a Application,
            &'a mut Output,
            &'a [u8],
        ) -> ConsoleFuture<'a, Result<(), ConsoleError>>
        + Send
        + Sync
        + 'static,
        only_if_output: bool,
    ) -> &mut Self {
        self.output_hook(HookKind::Success, only_if_output, callback)
    }

    pub fn on_failure_with_output(
        &mut self,
        callback: impl for<'a> Fn(
            &'a Application,
            &'a mut Output,
            &'a [u8],
        ) -> ConsoleFuture<'a, Result<(), ConsoleError>>
        + Send
        + Sync
        + 'static,
        only_if_output: bool,
    ) -> &mut Self {
        self.output_hook(HookKind::Failure, only_if_output, callback)
    }

    pub fn email_output_to(
        &mut self,
        recipients: impl IntoIterator<Item = impl Into<crate::mail::mailables::Address>>,
    ) -> &mut Self {
        self.email_output(HookKind::After, recipients, true)
    }

    pub fn email_written_output_to(
        &mut self,
        recipients: impl IntoIterator<Item = impl Into<crate::mail::mailables::Address>>,
    ) -> &mut Self {
        self.email_output_to(recipients)
    }

    pub fn email_output_on_failure(
        &mut self,
        recipients: impl IntoIterator<Item = impl Into<crate::mail::mailables::Address>>,
    ) -> &mut Self {
        self.email_output(HookKind::Failure, recipients, false)
    }

    fn email_output(
        &mut self,
        kind: HookKind,
        recipients: impl IntoIterator<Item = impl Into<crate::mail::mailables::Address>>,
        only_if_output: bool,
    ) -> &mut Self {
        let recipients = recipients.into_iter().map(Into::into).collect();
        self.after_hooks.push((
            kind,
            AfterHook::Email {
                recipients,
                only_if_output,
            },
        ));
        self
    }

    pub fn ping_before(&mut self, url: impl Into<String>) -> &mut Self {
        self.ping_before_if(true, url)
    }

    pub fn ping_before_if(&mut self, enabled: bool, url: impl Into<String>) -> &mut Self {
        if enabled {
            self.add_ping(HookKind::Before, url.into());
        }
        self
    }

    pub fn then_ping(&mut self, url: impl Into<String>) -> &mut Self {
        self.then_ping_if(true, url)
    }

    pub fn then_ping_if(&mut self, enabled: bool, url: impl Into<String>) -> &mut Self {
        if enabled {
            self.add_ping(HookKind::After, url.into());
        }
        self
    }

    pub fn ping_on_success(&mut self, url: impl Into<String>) -> &mut Self {
        self.ping_on_success_if(true, url)
    }

    pub fn ping_on_success_if(&mut self, enabled: bool, url: impl Into<String>) -> &mut Self {
        if enabled {
            self.add_ping(HookKind::Success, url.into());
        }
        self
    }

    pub fn ping_on_failure(&mut self, url: impl Into<String>) -> &mut Self {
        self.ping_on_failure_if(true, url)
    }

    pub fn ping_on_failure_if(&mut self, enabled: bool, url: impl Into<String>) -> &mut Self {
        if enabled {
            self.add_ping(HookKind::Failure, url.into());
        }
        self
    }

    fn add_ping(&mut self, kind: HookKind, url: String) {
        let url: Arc<str> = Arc::from(url);
        self.add_hook(
            kind,
            Arc::new(move |app, _| {
                let url = url.clone();
                Box::pin(async move {
                    let result = async {
                        crate::support::facades::Http::pending_request()?
                            .timeout(Duration::from_secs(10))
                            .get(&url)
                            .await?
                            .throw()
                    }
                    .await;
                    if let Err(error) = result {
                        let _ = app.report(&error).await;
                    }
                    Ok(())
                })
            }),
        );
    }

    pub fn cron(&mut self, expression: &str) -> Result<&mut Self, ConsoleError> {
        let cron = parse_cron(expression)?;
        self.set_frequency(cron, expression, None);
        Ok(self)
    }

    pub fn every_minute(&mut self) -> &mut Self {
        self.change_frequency(&[(0, "*")], None)
    }

    pub fn daily(&mut self) -> &mut Self {
        self.change_frequency(&[(0, "0"), (1, "0")], None)
    }

    pub fn twice_daily(&mut self, first: u8, second: u8) -> &mut Self {
        self.twice_daily_at(first, second, 0)
    }

    pub fn twice_daily_at(&mut self, first: u8, second: u8, minute: u8) -> &mut Self {
        self.change_frequency(
            &[(0, &minute.to_string()), (1, &format!("{first},{second}"))],
            None,
        )
    }

    pub fn daily_at(&mut self, time: &str) -> Result<&mut Self, ConsoleError> {
        let time = parse_window_time(time)?;
        Ok(self.change_frequency(
            &[
                (0, &time.minute().to_string()),
                (1, &time.hour().to_string()),
            ],
            None,
        ))
    }

    pub fn at(&mut self, time: impl AsRef<str>) -> &mut Self {
        if let Err(error) = self.daily_at(time.as_ref()) {
            self.invalid_configuration = Some(error);
        }
        self
    }

    pub fn weekly(&mut self) -> &mut Self {
        self.daily().sundays()
    }

    pub fn weekly_on(&mut self, day: Weekday, time: impl AsRef<str>) -> &mut Self {
        self.days([day]).at(time)
    }

    pub fn days(&mut self, days: impl IntoIterator<Item = Weekday>) -> &mut Self {
        let days = frequency_list(days.into_iter().map(|day| match day {
            Weekday::Sunday => 0,
            Weekday::Monday => 1,
            Weekday::Tuesday => 2,
            Weekday::Wednesday => 3,
            Weekday::Thursday => 4,
            Weekday::Friday => 5,
            Weekday::Saturday => 6,
        }));
        self.change_frequency(&[(4, &days)], self.interval)
    }

    pub fn monthly(&mut self) -> &mut Self {
        self.monthly_on(1, "00:00")
    }

    pub fn monthly_on(&mut self, day: u8, time: impl AsRef<str>) -> &mut Self {
        self.change_frequency(&[(2, &day.to_string())], None)
            .at(time)
    }

    pub fn days_of_month(&mut self, days: impl IntoIterator<Item = u8>) -> &mut Self {
        self.change_frequency(&[(0, "0"), (1, "0"), (2, &frequency_list(days))], None)
    }

    pub fn twice_monthly(&mut self, first: u8, second: u8, time: impl AsRef<str>) -> &mut Self {
        self.days_of_month([first, second]).at(time)
    }

    pub fn last_day_of_month(&mut self, time: impl AsRef<str>) -> &mut Self {
        self.change_frequency(&[(2, "L")], None).at(time)
    }

    pub fn quarterly(&mut self) -> &mut Self {
        self.quarterly_on(1, "00:00")
    }

    pub fn quarterly_on(&mut self, day: u8, time: impl AsRef<str>) -> &mut Self {
        self.monthly_on(day, time)
            .change_frequency(&[(3, "1,4,7,10")], None)
    }

    pub fn yearly(&mut self) -> &mut Self {
        self.yearly_on(1, 1, "00:00")
    }

    pub fn yearly_on(&mut self, month: u8, day: u8, time: impl AsRef<str>) -> &mut Self {
        self.monthly_on(day, time)
            .change_frequency(&[(3, &month.to_string())], None)
    }

    pub fn every_seconds(&mut self, seconds: u32) -> Result<&mut Self, ConsoleError> {
        let interval = repeat_interval(seconds)?;
        self.every_minute();
        self.interval = Some(interval);
        Ok(self)
    }

    pub(super) fn set_frequency(&mut self, cron: Cron, text: &str, interval: Option<Duration>) {
        self.expression = cron;
        self.cron_text = text.into();
        self.interval = interval;
    }

    pub fn every_second(&mut self) -> &mut Self {
        self.repeat(1)
    }
    pub fn every_two_seconds(&mut self) -> &mut Self {
        self.repeat(2)
    }
    pub fn every_five_seconds(&mut self) -> &mut Self {
        self.repeat(5)
    }
    pub fn every_ten_seconds(&mut self) -> &mut Self {
        self.repeat(10)
    }
    pub fn every_fifteen_seconds(&mut self) -> &mut Self {
        self.repeat(15)
    }
    pub fn every_twenty_seconds(&mut self) -> &mut Self {
        self.repeat(20)
    }
    pub fn every_thirty_seconds(&mut self) -> &mut Self {
        self.repeat(30)
    }

    fn repeat(&mut self, seconds: u32) -> &mut Self {
        self.every_seconds(seconds).expect("valid repeat frequency")
    }

    pub fn every_two_minutes(&mut self) -> &mut Self {
        self.change_frequency(&[(0, "*/2")], None)
    }

    pub fn every_three_minutes(&mut self) -> &mut Self {
        self.change_frequency(&[(0, "*/3")], None)
    }

    pub fn every_four_minutes(&mut self) -> &mut Self {
        self.change_frequency(&[(0, "*/4")], None)
    }

    pub fn every_five_minutes(&mut self) -> &mut Self {
        self.change_frequency(&[(0, "*/5")], None)
    }

    pub fn every_ten_minutes(&mut self) -> &mut Self {
        self.change_frequency(&[(0, "*/10")], None)
    }

    pub fn every_fifteen_minutes(&mut self) -> &mut Self {
        self.change_frequency(&[(0, "*/15")], None)
    }

    pub fn every_thirty_minutes(&mut self) -> &mut Self {
        self.change_frequency(&[(0, "*/30")], None)
    }

    pub fn weekdays(&mut self) -> &mut Self {
        self.change_frequency(&[(4, "1-5")], self.interval)
    }

    pub fn weekends(&mut self) -> &mut Self {
        self.change_frequency(&[(4, "0,6")], self.interval)
    }

    pub fn sundays(&mut self) -> &mut Self {
        self.change_frequency(&[(4, "0")], self.interval)
    }

    pub fn mondays(&mut self) -> &mut Self {
        self.change_frequency(&[(4, "1")], self.interval)
    }

    pub fn tuesdays(&mut self) -> &mut Self {
        self.change_frequency(&[(4, "2")], self.interval)
    }

    pub fn wednesdays(&mut self) -> &mut Self {
        self.change_frequency(&[(4, "3")], self.interval)
    }

    pub fn thursdays(&mut self) -> &mut Self {
        self.change_frequency(&[(4, "4")], self.interval)
    }

    pub fn fridays(&mut self) -> &mut Self {
        self.change_frequency(&[(4, "5")], self.interval)
    }

    pub fn saturdays(&mut self) -> &mut Self {
        self.change_frequency(&[(4, "6")], self.interval)
    }

    pub fn hourly(&mut self) -> &mut Self {
        self.hourly_at(0)
    }

    pub fn hourly_at(&mut self, minute: u8) -> &mut Self {
        self.change_frequency(&[(0, &minute.to_string()), (1, "*")], None)
    }

    pub fn every_two_hours(&mut self) -> &mut Self {
        self.change_frequency(&[(0, "0"), (1, "*/2")], None)
    }

    pub fn every_three_hours(&mut self) -> &mut Self {
        self.change_frequency(&[(0, "0"), (1, "*/3")], None)
    }

    pub fn every_four_hours(&mut self) -> &mut Self {
        self.change_frequency(&[(0, "0"), (1, "*/4")], None)
    }

    pub fn every_six_hours(&mut self) -> &mut Self {
        self.change_frequency(&[(0, "0"), (1, "*/6")], None)
    }

    fn change_frequency(
        &mut self,
        updates: &[(usize, &str)],
        interval: Option<Duration>,
    ) -> &mut Self {
        let mut fields: Vec<_> = self
            .cron_text
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        if fields.len() != 5 {
            self.invalid_configuration = Some(ConsoleError::new("调度表达式必须包含五个字段。"));
            return self;
        }
        for (index, value) in updates {
            fields[*index] = (*value).to_owned();
        }
        let expression = fields.join(" ");
        match parse_cron(&expression) {
            Ok(cron) => self.set_frequency(cron, &expression, interval),
            Err(error) => self.invalid_configuration = Some(error),
        }
        self
    }

    pub fn timezone(&mut self, zone: TimeZone) -> &mut Self {
        self.zone = Some(zone);
        self
    }

    pub fn environments(&mut self, names: impl IntoIterator<Item = impl AsRef<str>>) -> &mut Self {
        self.environments = names
            .into_iter()
            .map(|name| name.as_ref().to_owned())
            .collect();
        self
    }

    /// Allows this event to run while the application is in maintenance mode.
    pub fn even_in_maintenance_mode(&mut self) -> &mut Self {
        self.even_in_maintenance_mode = true;
        self
    }

    pub fn runs_in_maintenance_mode(&self) -> bool {
        self.even_in_maintenance_mode
    }

    /// Allows this event to run while the scheduler is paused.
    pub fn even_when_paused(&mut self) -> &mut Self {
        self.even_when_paused = true;
        self
    }

    pub fn runs_when_paused(&self) -> bool {
        self.even_when_paused
    }

    pub fn when<H, Args>(&mut self, condition: H) -> &mut Self
    where
        H: TypedCallback<Args>,
        H::Output: FilterResult,
    {
        self.add_filter(boxed_filter(condition), H::missing_dependency, false)
    }

    pub fn skip<H, Args>(&mut self, condition: H) -> &mut Self
    where
        H: TypedCallback<Args>,
        H::Output: FilterResult,
    {
        self.add_filter(boxed_filter(condition), H::missing_dependency, true)
    }

    pub(super) fn add_filter(
        &mut self,
        condition: Arc<Predicate>,
        check: DependencyCheck,
        skip: bool,
    ) -> &mut Self {
        self.dependency_checks.push(check);
        if skip {
            self.skips.push(condition);
        } else {
            self.filters.push(condition);
        }
        self
    }

    /// 使用接收应用引用的同步条件。
    pub fn when_app(
        &mut self,
        condition: impl Fn(&Application) -> bool + Send + Sync + 'static,
    ) -> &mut Self {
        self.filters.push(Arc::new(move |app| {
            let met = condition(app);
            Box::pin(std::future::ready(Ok(met)))
        }));
        self
    }

    /// 仅在 UTC 时间窗口内运行，包含开始和结束分钟，支持跨午夜。
    pub fn between(&mut self, start: impl AsRef<str>, end: impl AsRef<str>) -> &mut Self {
        self.window(start.as_ref(), end.as_ref(), true)
    }

    /// 跳过 UTC 时间窗口内的运行，包含开始和结束分钟。
    pub fn unless_between(&mut self, start: impl AsRef<str>, end: impl AsRef<str>) -> &mut Self {
        self.window(start.as_ref(), end.as_ref(), false)
    }

    fn window(&mut self, start: &str, end: &str, inside: bool) -> &mut Self {
        match (parse_window_time(start), parse_window_time(end)) {
            (Ok(start), Ok(end)) => self.windows.push(TimeWindow { start, end, inside }),
            (Err(error), _) | (_, Err(error)) => self.invalid_configuration = Some(error),
        }
        self
    }

    pub fn skip_app(
        &mut self,
        condition: impl Fn(&Application) -> bool + Send + Sync + 'static,
    ) -> &mut Self {
        self.when_app(move |app| !condition(app))
    }

    pub fn with_attributes(
        &mut self,
        attributes: impl IntoIterator<Item = (String, Value)>,
    ) -> &mut Self {
        merge_attributes(&mut self.attributes, attributes);
        self
    }

    pub fn attributes(&self) -> &Map<String, Value> {
        &self.attributes
    }

    pub fn name(&mut self, name: impl Into<String>) -> &mut Self {
        self.description = Some(name.into());
        self
    }

    /// 等待此任务和钩子完成后再启动后续任务。
    pub const fn blocking(&mut self) -> &mut Self {
        self.blocking = true;
        self
    }

    /// 追加字面参数，保留参数边界及原始操作系统编码。
    pub fn args<I, S>(&mut self, arguments: I) -> &mut Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        let mut arguments = arguments.into_iter();
        if let Some(first) = arguments.next() {
            match &mut self.action {
                Action::Command(existing) | Action::Exec(existing) => {
                    existing.push(first.into());
                    existing.extend(arguments.map(Into::into));
                }
                _ => {
                    self.invalid_configuration =
                        Some(ConsoleError::new("只有 Artisan 命令和外部程序可以追加参数"))
                }
            }
        }
        self
    }

    /// 覆盖计划任务的队列名称。
    pub fn on_queue(&mut self, queue: impl Into<String>) -> &mut Self {
        match &mut self.action {
            Action::Job(_, options) => options.queue = Some(queue.into()),
            _ => {
                self.invalid_configuration =
                    Some(ConsoleError::new("on_queue 只能用于调度队列任务"))
            }
        }
        self
    }

    /// 覆盖计划任务的队列连接。
    pub fn on_connection(&mut self, connection: impl Into<String>) -> &mut Self {
        match &mut self.action {
            Action::Job(_, options) => options.connection = Some(connection.into()),
            _ => {
                self.invalid_configuration =
                    Some(ConsoleError::new("on_connection 只能用于调度队列任务"))
            }
        }
        self
    }

    pub fn without_overlapping(&mut self) -> &mut Self {
        self.renew_overlap = false;
        self.overlap = Some(Duration::from_secs(1440 * 60));
        self
    }

    pub fn without_overlapping_for(
        &mut self,
        duration: impl IntoOverlapDuration,
    ) -> Result<&mut Self, ConsoleError> {
        self.overlap = Some(overlap_duration(duration)?);
        self.renew_overlap = false;
        Ok(self)
    }

    /// 前台异步回调按租期的三分之一续租。无法确认所有权时停止轮询回调。
    pub fn without_overlapping_renewing(
        &mut self,
        duration: impl IntoOverlapDuration,
    ) -> Result<&mut Self, ConsoleError> {
        let ttl = overlap_duration(duration)?;
        if !matches!(self.action, Action::Callback(..)) || self.background || (ttl / 3).is_zero() {
            return Err(ConsoleError::new(
                "自动续租需要前台回调和可分为三段的正租期",
            ));
        }
        self.overlap = Some(ttl);
        self.renew_overlap = true;
        Ok(self)
    }

    /// 每个调度分钟只允许一个运行器取得执行权。
    pub const fn on_one_runner(&mut self) -> &mut Self {
        self.one_server = true;
        self
    }

    pub fn on_one_server(&mut self) -> &mut Self {
        self.on_one_runner()
    }

    pub(super) fn due(&self, now: Timestamp, zone: TimeZone) -> Result<bool, ConsoleError> {
        let minute = now
            .to_zoned(TimeZone::UTC)
            .with()
            .second(0)
            .build()
            .map_err(super::error)?;
        self.expression
            .is_time_matching(&minute.with_time_zone(self.zone.clone().unwrap_or(zone)))
            .map_err(super::error)
    }

    pub(super) fn runs_in_environment(&self, environment: &str) -> bool {
        self.environments.is_empty() || self.environments.iter().any(|name| name == environment)
    }

    pub(super) async fn filters_pass(
        &self,
        app: &Application,
        minute: Timestamp,
    ) -> crate::Result<bool> {
        let utc = minute.to_zoned(TimeZone::UTC).time();
        let minute = jiff::civil::time(utc.hour(), utc.minute(), 0, 0);
        if !self.windows.iter().all(|window| window.admits(minute)) {
            return Ok(false);
        }
        for condition in &self.filters {
            if !condition(app).await? {
                return Ok(false);
            }
        }
        for condition in &self.skips {
            if condition(app).await? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub(super) fn command_name(&self) -> String {
        match &self.action {
            Action::Command(args) | Action::Exec(args) => args
                .iter()
                .map(|arg| arg.to_string_lossy())
                .collect::<Vec<_>>()
                .join(" "),
            _ => self.get_summary_for_display(),
        }
    }

    /// 允许通过登记标识单次触发。自动与手动执行共用防重叠锁。
    pub fn allow_manual_run(&mut self) -> &mut Self {
        self.manual = true;
        if self.overlap.is_none() {
            self.without_overlapping();
        }
        self
    }

    /// 使用调度锁的任务指纹，避免在管理接口传输命令及参数。
    pub fn schedule_id(&self) -> String {
        self.mutex_key()[9..].to_owned()
    }

    pub fn get_summary_for_display(&self) -> String {
        self.description
            .clone()
            .unwrap_or_else(|| match &self.action {
                Action::Callback(..) => "Closure".into(),
                Action::Command(args) | Action::Exec(args) => args
                    .iter()
                    .map(|arg| arg.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join(" "),
                Action::Job(payload, _) => payload.name().into(),
                Action::Shell(script) => script.clone(),
            })
    }

    pub(super) fn mutex_key(&self) -> String {
        let mut digest = aws_lc_rs::digest::Context::new(&aws_lc_rs::digest::SHA256);
        let mut field = |bytes: &[u8]| {
            digest.update(&(bytes.len() as u64).to_be_bytes());
            digest.update(bytes);
        };
        field(self.cron_text.as_bytes());
        // 五段 cron 无法区分同一分钟内不同的重复频率。
        field(&[self.interval.map_or(0, |interval| interval.as_secs() as u8)]);
        match &self.action {
            Action::Callback(..) => field(b"callback"),
            Action::Command(_) => field(b"command"),
            Action::Exec(_) => field(b"exec"),
            Action::Shell(script) => {
                field(b"shell");
                field(script.as_bytes());
            }
            Action::Job(payload, options) => {
                field(b"job");
                field(payload.name().as_bytes());
                field(options.connection.as_deref().unwrap_or_default().as_bytes());
                field(options.queue.as_deref().unwrap_or_default().as_bytes());
            }
        }
        if let Action::Command(args) | Action::Exec(args) = &self.action {
            for arg in args {
                field(arg.as_encoded_bytes());
            }
        }
        if let Some(name) = &self.description {
            field(name.as_bytes());
        }
        digest
            .finish()
            .as_ref()
            .iter()
            .fold(String::from("schedule:"), |mut key, byte| {
                write!(&mut key, "{byte:02x}").expect("writing to a String");
                key
            })
    }
}

pub(super) fn parse_cron(expression: &str) -> Result<Cron, ConsoleError> {
    CronParser::builder()
        .seconds(Seconds::Disallowed)
        .year(Year::Disallowed)
        .sloppy_ranges(true)
        .build()
        .parse(expression)
        .map_err(super::error)
}

pub(super) fn parse_window_time(value: &str) -> Result<Time, ConsoleError> {
    let invalid = || ConsoleError::new(format!("无效的调度时间窗口 `{value}`，应为 HH:MM。"));
    let (hour, minute) = value.split_once(':').ok_or_else(invalid)?;
    let hour = hour.parse::<i8>().map_err(|_| invalid())?;
    let minute = minute.parse::<i8>().map_err(|_| invalid())?;
    Time::new(hour, minute, 0, 0).map_err(|_| invalid())
}

fn frequency_list(values: impl IntoIterator<Item = u8>) -> String {
    values
        .into_iter()
        .map(|value| value.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

pub(super) fn repeat_interval(seconds: u32) -> Result<Duration, ConsoleError> {
    if seconds == 0 || seconds >= 60 || !60_u32.is_multiple_of(seconds) {
        return Err(ConsoleError::new(
            "A repeat interval must divide one minute and be less than 60 seconds.",
        ));
    }
    Ok(Duration::from_secs(seconds.into()))
}

fn merge_attributes(
    target: &mut Map<String, Value>,
    source: impl IntoIterator<Item = (String, Value)>,
) {
    for (key, value) in source {
        match target.entry(key) {
            serde_json::map::Entry::Vacant(entry) => {
                entry.insert(value);
            }
            serde_json::map::Entry::Occupied(mut entry) => {
                let previous = std::mem::take(entry.get_mut());
                *entry.get_mut() = merge_attribute(previous, value);
            }
        }
    }
}

fn merge_attribute(left: Value, right: Value) -> Value {
    fn list(value: Value) -> Vec<Value> {
        match value {
            Value::Array(items) => items,
            item => vec![item],
        }
    }

    fn append(object: &mut Map<String, Value>, values: Vec<Value>) {
        let mut index = 0;
        for value in values {
            while object.contains_key(&index.to_string()) {
                index += 1;
            }
            object.insert(index.to_string(), value);
            index += 1;
        }
    }

    match (left, right) {
        (Value::Object(mut left), Value::Object(right)) => {
            merge_attributes(&mut left, right);
            Value::Object(left)
        }
        (Value::Object(mut left), right) => {
            append(&mut left, list(right));
            Value::Object(left)
        }
        (left, Value::Object(right)) => {
            let mut result = Map::new();
            append(&mut result, list(left));
            merge_attributes(&mut result, right);
            Value::Object(result)
        }
        (left, right) => Value::Array(list(left).into_iter().chain(list(right)).collect()),
    }
}
