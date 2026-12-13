//! Artisan schedules, due events, and scheduling mutexes.

mod cache_event_mutex;
mod cache_scheduling_mutex;
mod callback_event;
mod cron_expression_timezone_converter;
mod event;
mod event_mutex;
mod filter;
mod pending_event_attributes;
mod schedule;
mod schedule_list_output;
mod schedule_run_command;
mod scheduled_job;
mod scheduling_mutex;
mod task_output;
mod task_process;
mod task_result;

pub use crate::time::Weekday;
pub use cache_event_mutex::CacheEventMutex;
pub use cache_scheduling_mutex::CacheSchedulingMutex;
pub use callback_event::CallbackEvent;
pub use event::{Event, IntoOverlapDuration};
pub use event_mutex::EventMutex;
pub use filter::FilterResult;
pub use schedule::{Schedule, ScheduleFacade};
pub use schedule_run_command::ScheduleRunCommand;
pub(crate) use schedule_run_command::register;
pub use scheduling_mutex::SchedulingMutex;
pub use task_result::{TaskInfo, TaskOutput, TaskResult};

fn error(error: impl std::fmt::Display) -> crate::console::ConsoleError {
    crate::console::ConsoleError::new(error.to_string())
}

mod long_task_listener;
