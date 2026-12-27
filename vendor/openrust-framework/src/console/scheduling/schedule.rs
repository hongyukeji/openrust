use std::{cell::RefCell, ffi::OsString, sync::Arc, time::SystemTime};

use crate::{
    console::{ConsoleError, ConsoleFuture, Output},
    container::{CallbackResult, Container, TypedCallback},
    event::Listener,
    foundation::Application,
    queue::{DispatchOptions, Job, Payload},
    support::frozen_utc_now,
};

use super::{
    CallbackEvent, Event, FilterResult, IntoOverlapDuration, TaskResult,
    event::{
        Action, Callback, HookKind, box_callback, box_listener, overlap_duration, parse_cron,
        parse_window_time, repeat_interval,
    },
    filter::boxed_filter,
    pending_event_attributes::PendingEventAttributes,
    scheduled_job::ScheduledJob,
};

enum Registration {
    Event(Arc<Event>),
    Callback(CallbackEvent),
}

impl Registration {
    fn event(&self) -> &Arc<Event> {
        match self {
            Self::Event(event) => event,
            Self::Callback(event) => &event.0,
        }
    }
}

/// Registers tasks and selects events due at a given time.
pub struct Schedule {
    events: Vec<Registration>,
    pending_attributes: Option<PendingEventAttributes>,
    groups: Vec<PendingEventAttributes>,
    pub(super) store: Option<String>,
    pub(super) pausable: bool,
    clock: Option<Arc<dyn Fn() -> SystemTime + Send + Sync>>,
}

tokio::task_local! {
    static REGISTRATION: RefCell<Schedule>;
}

impl Default for Schedule {
    fn default() -> Self {
        Self {
            events: Vec::new(),
            pending_attributes: None,
            groups: Vec::new(),
            store: None,
            pausable: true,
            clock: None,
        }
    }
}

impl Schedule {
    /// 阈值与回调耗时均用 Duration 表达，避免秒和毫秒混淆。
    pub fn when_task_runs_longer_than(
        &self,
        threshold: std::time::Duration,
        handler: impl Fn(&Arc<Event>, std::time::Duration) -> crate::events::EventResult<()>
        + Send
        + Sync
        + 'static,
    ) -> crate::events::EventResult<()> {
        use crate::support::facades::Facade as _;
        let events = crate::support::facades::Event::get_facade_root()?;
        let listener = Arc::new(super::long_task_listener::LongTaskListener {
            threshold,
            handler: Arc::new(handler),
        });
        events.register(|registry| {
            registry.listen(
                "console.scheduled_task_finished",
                listener.clone(),
                crate::events::Delivery::Sync,
            )?;
            registry.listen(
                "console.scheduled_task_failed",
                listener,
                crate::events::Delivery::Sync,
            )
        })
    }

    /// 运行一个可注入 `Inject<T>` 和 `Section<T>` 的异步回调。
    #[track_caller]
    pub fn call<H, Args>(&mut self, callback: H) -> &mut CallbackEvent
    where
        H: TypedCallback<Args>,
        H::Output: CallbackResult,
    {
        let callback = box_callback(callback);
        let event = self.call_with_output(move |app, output| callback(app, output));
        let name = std::any::type_name::<H>();
        if event.description.is_none() && !name.ends_with("{{closure}}") {
            event.name(name);
        }
        event.dependency_checks.push(H::missing_dependency);
        event
    }

    /// 运行直接使用应用和 Artisan 输出流的回调。
    #[track_caller]
    pub fn call_with_output(
        &mut self,
        callback: impl for<'a> Fn(
            &'a Application,
            &'a mut Output,
        ) -> ConsoleFuture<'a, Result<(), ConsoleError>>
        + Send
        + Sync
        + 'static,
    ) -> &mut CallbackEvent {
        self.callback(Action::Callback(
            Box::new(callback),
            std::panic::Location::caller(),
        ))
    }

    /// 按 POSIX 词法拆分 Artisan 命令，不执行展开或命令替换。
    pub fn command(&mut self, command: impl Into<String>) -> &mut Event {
        let command = command.into();
        let command = command.trim();
        let words = shlex::split(command);
        let invalid = match &words {
            None => Some("调度命令包含未闭合的引号或转义"),
            Some(words) if words.first().is_none_or(String::is_empty) => Some("调度命令名不能为空"),
            Some(_) => None,
        };
        let arguments = words
            .unwrap_or_default()
            .into_iter()
            .map(OsString::from)
            .collect();
        let task = self.event(Action::Command(arguments));
        task.command_line = Some(command.to_owned());
        if task.description.is_none() {
            task.name(command);
        }
        if let Some(error) = invalid {
            task.invalid_configuration = Some(ConsoleError::new(error));
        }
        task
    }

    /// 调度已经拆分为字面参数的 Artisan 调用，并在调度进程内执行。
    pub fn command_args(
        &mut self,
        command: impl Into<OsString>,
        args: impl IntoIterator<Item = OsString>,
    ) -> &mut Event {
        self.event(Action::Command(
            std::iter::once(command.into()).chain(args).collect(),
        ))
    }

    /// 直接执行程序，参数由 `Event::args` 追加。
    pub fn exec(&mut self, program: impl Into<OsString>) -> &mut Event {
        let program = program.into();
        let invalid = program.is_empty();
        let task = self.event(Action::Exec(vec![program]));
        if invalid {
            task.invalid_configuration = Some(ConsoleError::new("调度程序名不能为空"));
        }
        task
    }

    /// 通过系统 Shell 运行受信任的脚本。
    pub fn shell(&mut self, script: impl Into<String>) -> &mut Event {
        self.event(Action::Shell(script.into()))
    }

    /// 每次运行时以新的任务 ID 派发类型化任务。
    #[track_caller]
    pub fn job<J: Job>(&mut self, job: J) -> &mut CallbackEvent {
        let event = self.callback(Action::Job(
            ScheduledJob::typed(job),
            DispatchOptions::default(),
        ));
        if event.description.is_none() {
            event.name(J::NAME);
        }
        event
    }

    /// 通过显式载荷调度动态注册的任务。
    pub fn job_payload(
        &mut self,
        payload: Payload,
        queue: Option<&str>,
        connection: Option<&str>,
    ) -> &mut CallbackEvent {
        self.callback(Action::Job(
            ScheduledJob::Payload(Box::new(payload)),
            DispatchOptions {
                queue: queue.map(str::to_owned),
                connection: connection.map(str::to_owned),
                ..DispatchOptions::default()
            },
        ))
    }

    /// Disables pause controls for this application's scheduler.
    pub fn do_not_allow_pausing(&mut self) {
        self.pausable = false;
    }

    pub fn use_cache(&mut self, store: impl Into<String>) {
        self.store = Some(store.into());
    }

    pub fn use_clock(&mut self, clock: impl Fn() -> SystemTime + Send + Sync + 'static) {
        self.clock = Some(Arc::new(clock));
    }

    pub(super) fn current_time(&self) -> Result<SystemTime, ConsoleError> {
        if let Some(clock) = &self.clock {
            return Ok(clock());
        }
        let Some(frozen) = frozen_utc_now() else {
            return Ok(SystemTime::now());
        };
        Ok(frozen.into())
    }

    /// Applies the pending scheduling attributes to tasks registered in this group.
    pub fn group(
        &mut self,
        register: impl FnOnce(&mut Self) -> Result<(), ConsoleError>,
    ) -> Result<(), ConsoleError> {
        let attributes = self.pending_attributes.take().ok_or_else(|| {
            ConsoleError::new("Invoke a scheduling attribute before defining a schedule group.")
        })?;
        self.groups.push(attributes);
        let result = register(self);
        self.pending_attributes = None;
        self.groups.pop();
        result
    }

    pub fn before<H, Args>(&mut self, hook: H) -> &mut Self
    where
        H: TypedCallback<Args>,
        H::Output: CallbackResult,
    {
        let hook = box_callback(hook);
        self.with_pending(move |event| event.add_typed_before(hook.clone(), H::missing_dependency))
    }

    pub fn after<H: Listener<TaskResult, Args>, Args>(&mut self, hook: H) -> &mut Self {
        let hook = box_listener(hook);
        self.with_pending(move |event| event.add_completion(HookKind::After, hook.clone()))
    }

    pub fn on_success<H: Listener<TaskResult, Args>, Args>(&mut self, hook: H) -> &mut Self {
        let hook = box_listener(hook);
        self.with_pending(move |event| event.add_completion(HookKind::Success, hook.clone()))
    }

    pub fn on_failure<H: Listener<TaskResult, Args>, Args>(&mut self, hook: H) -> &mut Self {
        let hook = box_listener(hook);
        self.with_pending(move |event| event.add_completion(HookKind::Failure, hook.clone()))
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
        self.with_hook(HookKind::Before, Arc::new(hook))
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
        self.with_hook(HookKind::After, Arc::new(hook))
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
        self.with_hook(HookKind::Success, Arc::new(hook))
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
        self.with_hook(HookKind::Failure, Arc::new(hook))
    }

    fn with_hook(&mut self, kind: HookKind, hook: Arc<Callback>) -> &mut Self {
        self.with_pending(move |event| {
            event.add_hook(kind, hook.clone());
        })
    }

    pub fn cron(&mut self, expression: &str) -> Result<&mut Self, ConsoleError> {
        let cron = parse_cron(expression)?;
        let expression = expression.to_owned();
        Ok(self.with_pending(move |event| {
            event.set_frequency(cron.clone(), &expression, None);
        }))
    }

    pub fn every_minute(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.every_minute();
        })
    }

    pub fn daily(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.daily();
        })
    }

    pub fn twice_daily(&mut self, first: u8, second: u8) -> &mut Self {
        self.twice_daily_at(first, second, 0)
    }

    pub fn twice_daily_at(&mut self, first: u8, second: u8, minute: u8) -> &mut Self {
        self.with_pending(move |event| {
            event.twice_daily_at(first, second, minute);
        })
    }

    pub fn daily_at(&mut self, time: &str) -> Result<&mut Self, ConsoleError> {
        parse_window_time(time)?;
        let time = time.to_owned();
        Ok(self.with_pending(move |event| {
            event.daily_at(&time).expect("validated daily time");
        }))
    }

    pub fn at(&mut self, time: impl AsRef<str>) -> &mut Self {
        let time = time.as_ref().to_owned();
        self.with_pending(move |event| {
            event.at(&time);
        })
    }

    pub fn weekly(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.weekly();
        })
    }

    pub fn weekly_on(&mut self, day: super::Weekday, time: impl AsRef<str>) -> &mut Self {
        let time = time.as_ref().to_owned();
        self.with_pending(move |event| {
            event.weekly_on(day, &time);
        })
    }

    pub fn days(&mut self, days: impl IntoIterator<Item = super::Weekday>) -> &mut Self {
        let days: Vec<_> = days.into_iter().collect();
        self.with_pending(move |event| {
            event.days(days.iter().copied());
        })
    }

    pub fn monthly(&mut self) -> &mut Self {
        self.monthly_on(1, "00:00")
    }

    pub fn monthly_on(&mut self, day: u8, time: impl AsRef<str>) -> &mut Self {
        let time = time.as_ref().to_owned();
        self.with_pending(move |event| {
            event.monthly_on(day, &time);
        })
    }

    pub fn days_of_month(&mut self, days: impl IntoIterator<Item = u8>) -> &mut Self {
        let days: Vec<_> = days.into_iter().collect();
        self.with_pending(move |event| {
            event.days_of_month(days.iter().copied());
        })
    }

    pub fn twice_monthly(&mut self, first: u8, second: u8, time: impl AsRef<str>) -> &mut Self {
        let time = time.as_ref().to_owned();
        self.with_pending(move |event| {
            event.twice_monthly(first, second, &time);
        })
    }

    pub fn last_day_of_month(&mut self, time: impl AsRef<str>) -> &mut Self {
        let time = time.as_ref().to_owned();
        self.with_pending(move |event| {
            event.last_day_of_month(&time);
        })
    }

    pub fn quarterly(&mut self) -> &mut Self {
        self.quarterly_on(1, "00:00")
    }

    pub fn quarterly_on(&mut self, day: u8, time: impl AsRef<str>) -> &mut Self {
        let time = time.as_ref().to_owned();
        self.with_pending(move |event| {
            event.quarterly_on(day, &time);
        })
    }

    pub fn yearly(&mut self) -> &mut Self {
        self.yearly_on(1, 1, "00:00")
    }

    pub fn yearly_on(&mut self, month: u8, day: u8, time: impl AsRef<str>) -> &mut Self {
        let time = time.as_ref().to_owned();
        self.with_pending(move |event| {
            event.yearly_on(month, day, &time);
        })
    }

    pub fn every_seconds(&mut self, seconds: u32) -> Result<&mut Self, ConsoleError> {
        repeat_interval(seconds)?;
        Ok(self.with_pending(move |event| {
            event
                .every_seconds(seconds)
                .expect("validated repeat interval");
        }))
    }

    pub fn every_second(&mut self) -> &mut Self {
        self.every_seconds(1).expect("valid repeat frequency")
    }

    pub fn every_two_seconds(&mut self) -> &mut Self {
        self.every_seconds(2).expect("valid repeat frequency")
    }

    pub fn every_five_seconds(&mut self) -> &mut Self {
        self.every_seconds(5).expect("valid repeat frequency")
    }

    pub fn every_ten_seconds(&mut self) -> &mut Self {
        self.every_seconds(10).expect("valid repeat frequency")
    }

    pub fn every_fifteen_seconds(&mut self) -> &mut Self {
        self.every_seconds(15).expect("valid repeat frequency")
    }

    pub fn every_twenty_seconds(&mut self) -> &mut Self {
        self.every_seconds(20).expect("valid repeat frequency")
    }

    pub fn every_thirty_seconds(&mut self) -> &mut Self {
        self.every_seconds(30).expect("valid repeat frequency")
    }

    pub fn every_two_minutes(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.every_two_minutes();
        })
    }

    pub fn every_three_minutes(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.every_three_minutes();
        })
    }

    pub fn every_four_minutes(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.every_four_minutes();
        })
    }

    pub fn every_five_minutes(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.every_five_minutes();
        })
    }

    pub fn every_ten_minutes(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.every_ten_minutes();
        })
    }

    pub fn every_fifteen_minutes(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.every_fifteen_minutes();
        })
    }

    pub fn every_thirty_minutes(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.every_thirty_minutes();
        })
    }

    pub fn weekdays(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.weekdays();
        })
    }

    pub fn weekends(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.weekends();
        })
    }

    pub fn sundays(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.sundays();
        })
    }

    pub fn mondays(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.mondays();
        })
    }

    pub fn tuesdays(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.tuesdays();
        })
    }

    pub fn wednesdays(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.wednesdays();
        })
    }

    pub fn thursdays(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.thursdays();
        })
    }

    pub fn fridays(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.fridays();
        })
    }

    pub fn saturdays(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.saturdays();
        })
    }

    pub fn hourly(&mut self) -> &mut Self {
        self.hourly_at(0)
    }

    pub fn hourly_at(&mut self, minute: u8) -> &mut Self {
        self.with_pending(move |event| {
            event.hourly_at(minute);
        })
    }

    pub fn every_two_hours(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.every_two_hours();
        })
    }

    pub fn every_three_hours(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.every_three_hours();
        })
    }

    pub fn every_four_hours(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.every_four_hours();
        })
    }

    pub fn every_six_hours(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.every_six_hours();
        })
    }

    pub fn timezone(&mut self, zone: jiff::tz::TimeZone) -> &mut Self {
        self.with_pending(move |event| {
            event.timezone(zone.clone());
        })
    }

    pub fn user(&mut self, user: impl Into<String>) -> &mut Self {
        let user = user.into();
        self.with_pending(move |event| {
            event.user(user.clone());
        })
    }

    pub fn on_one_runner(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.on_one_runner();
        })
    }

    pub fn on_one_server(&mut self) -> &mut Self {
        self.on_one_runner()
    }

    pub fn without_overlapping(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.without_overlapping();
        })
    }

    pub fn even_in_maintenance_mode(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.even_in_maintenance_mode();
        })
    }

    pub fn even_when_paused(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.even_when_paused();
        })
    }

    pub fn without_overlapping_for(
        &mut self,
        duration: impl IntoOverlapDuration,
    ) -> Result<&mut Self, ConsoleError> {
        let duration = overlap_duration(duration)?;
        Ok(self.with_pending(move |event| {
            event
                .without_overlapping_for(duration)
                .expect("validated overlap expiry");
        }))
    }

    pub fn environments(&mut self, names: impl IntoIterator<Item = impl AsRef<str>>) -> &mut Self {
        let names: Vec<_> = names
            .into_iter()
            .map(|name| name.as_ref().to_owned())
            .collect();
        self.with_pending(move |event| {
            event.environments.clone_from(&names);
        })
    }

    pub fn when<H, Args>(&mut self, condition: H) -> &mut Self
    where
        H: TypedCallback<Args>,
        H::Output: FilterResult,
    {
        let condition = boxed_filter(condition);
        self.with_pending(move |event| {
            event.add_filter(condition.clone(), H::missing_dependency, false);
        })
    }

    pub fn skip<H, Args>(&mut self, condition: H) -> &mut Self
    where
        H: TypedCallback<Args>,
        H::Output: FilterResult,
    {
        let condition = boxed_filter(condition);
        self.with_pending(move |event| {
            event.add_filter(condition.clone(), H::missing_dependency, true);
        })
    }

    pub fn when_app(
        &mut self,
        condition: impl Fn(&Application) -> bool + Send + Sync + 'static,
    ) -> &mut Self {
        let condition = Arc::new(condition);
        self.with_pending(move |event| {
            let condition = condition.clone();
            event.when_app(move |app| condition(app));
        })
    }

    pub fn skip_app(
        &mut self,
        condition: impl Fn(&Application) -> bool + Send + Sync + 'static,
    ) -> &mut Self {
        let condition = Arc::new(condition);
        self.with_pending(move |event| {
            let condition = condition.clone();
            event.skip_app(move |app| condition(app));
        })
    }

    pub fn between(&mut self, start: impl AsRef<str>, end: impl AsRef<str>) -> &mut Self {
        let start = start.as_ref().to_owned();
        let end = end.as_ref().to_owned();
        self.with_pending(move |event| {
            event.between(&start, &end);
        })
    }

    pub fn unless_between(&mut self, start: impl AsRef<str>, end: impl AsRef<str>) -> &mut Self {
        let start = start.as_ref().to_owned();
        let end = end.as_ref().to_owned();
        self.with_pending(move |event| {
            event.unless_between(&start, &end);
        })
    }

    pub fn name(&mut self, name: impl Into<String>) -> &mut Self {
        let name = name.into();
        self.with_pending(move |event| {
            event.name(name.clone());
        })
    }

    /// 让组内任务逐个完成后再启动下一项。
    pub fn blocking(&mut self) -> &mut Self {
        self.with_pending(|event| {
            event.blocking();
        })
    }

    pub fn with_attributes(
        &mut self,
        attributes: impl IntoIterator<Item = (String, serde_json::Value)>,
    ) -> &mut Self {
        let attributes: Vec<_> = attributes.into_iter().collect();
        self.with_pending(move |event| {
            event.with_attributes(attributes.iter().cloned());
        })
    }

    fn with_pending(
        &mut self,
        configure: impl Fn(&mut Event) + Send + Sync + 'static,
    ) -> &mut Self {
        self.pending_attributes
            .get_or_insert_with(|| self.groups.last().cloned().unwrap_or_default())
            .push(configure);
        self
    }

    fn new_event(&mut self, action: Action) -> Arc<Event> {
        let mut event = Event::new(action);
        if let Some(attributes) = self.pending_attributes.take() {
            attributes.apply(&mut event);
        } else if let Some(attributes) = self.groups.last() {
            attributes.apply(&mut event);
        }
        Arc::new(event)
    }

    fn callback(&mut self, action: Action) -> &mut CallbackEvent {
        let event = self.new_event(action);
        self.events
            .push(Registration::Callback(CallbackEvent(event)));
        let Some(Registration::Callback(event)) = self.events.last_mut() else {
            unreachable!("just inserted a callback");
        };
        event
    }

    fn event(&mut self, action: Action) -> &mut Event {
        let event = self.new_event(action);
        self.events.push(Registration::Event(event));
        let Some(Registration::Event(event)) = self.events.last_mut() else {
            unreachable!("just inserted an event");
        };
        Arc::get_mut(event).expect("scheduled event is mutable during registration")
    }

    pub fn events(&self) -> impl Iterator<Item = &Event> {
        self.event_handles().map(Arc::as_ref)
    }

    pub(super) fn event_handles(&self) -> impl Iterator<Item = &Arc<Event>> {
        self.events.iter().map(Registration::event)
    }

    pub(crate) fn append_registered(&mut self, mut registered: Self) {
        self.events.append(&mut registered.events);
        if let Some(store) = registered.store {
            self.store = Some(store);
        }
        if let Some(clock) = registered.clock {
            self.clock = Some(clock);
        }
        self.pausable &= registered.pausable;
    }

    pub(crate) fn registration_snapshot(&self) -> Self {
        Self {
            events: self
                .event_handles()
                .map(|event| Registration::Event(Arc::clone(event)))
                .collect(),
            store: self.store.clone(),
            pausable: self.pausable,
            clock: self.clock.clone(),
            ..Self::default()
        }
    }

    pub(crate) fn validate(&self, container: &Container) -> Result<(), ConsoleError> {
        for event in self.events() {
            if let Some(error) = &event.invalid_configuration {
                return Err(error.clone());
            }
            if let Some(service) = event
                .dependency_checks
                .iter()
                .find_map(|required| required(container))
            {
                return Err(ConsoleError::new(format!(
                    "计划任务 {} 缺少已注册的服务 {service}",
                    event.get_summary_for_display(),
                )));
            }
            if matches!(event.action, Action::Callback(..) | Action::Job(..))
                && (event.one_server || event.overlap.is_some())
                && event
                    .description
                    .as_deref()
                    .is_none_or(|name| name.trim().is_empty())
            {
                return Err(ConsoleError::new(
                    "Give scheduled callbacks and jobs a name before enabling a scheduling mutex.",
                ));
            }
            let _ = super::schedule_run_command::checked_command_name(event)?;
        }
        Ok(())
    }

    pub(crate) fn collect(
        seed: Self,
        container: &Container,
        register: impl FnOnce() -> Result<(), ConsoleError>,
    ) -> Result<Self, ConsoleError> {
        REGISTRATION.sync_scope(RefCell::new(seed), || {
            register()?;
            let schedule = REGISTRATION.with(|current| current.take());
            schedule.validate(container)?;
            Ok(schedule)
        })
    }
}

/// Accesses the schedule being configured by the current Artisan application.
pub struct ScheduleFacade;

impl ScheduleFacade {
    pub fn configure(
        register: impl FnOnce(&mut Schedule) -> Result<(), ConsoleError>,
    ) -> Result<(), ConsoleError> {
        REGISTRATION
            .try_with(|schedule| {
                let mut schedule = schedule
                    .try_borrow_mut()
                    .map_err(|_| ConsoleError::new("Schedule is already being configured."))?;
                register(&mut schedule)
            })
            .map_err(|_| {
                ConsoleError::new("Schedule registration requires an Artisan application scope.")
            })?
    }
}
