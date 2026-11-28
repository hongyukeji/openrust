use crate::localization::text;

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use clap::{Arg, ArgAction, Command as Syntax};
use uuid::Uuid;

use crate::{
    Error, invalid,
    search::{self, Options},
    storage::Store,
    vanity::{Matcher, Rule},
};

pub(crate) fn syntax(name: &'static str) -> Syntax {
    Syntax::new(name)
        .about(text("about"))
        .arg(Arg::new("prefix").long("prefix").help(text("prefix")))
        .arg(Arg::new("suffix").long("suffix").help(text("suffix")))
        .arg(Arg::new("exclude").long("exclude").help(text("exclude")))
        .arg(
            Arg::new("password")
                .long("password")
                .action(ArgAction::SetTrue)
                .conflicts_with("estimate")
                .help(text("help_password")),
        )
        .arg(
            Arg::new("estimate")
                .long("estimate")
                .action(ArgAction::SetTrue)
                .conflicts_with_all([
                    "resume",
                    "export",
                    "count",
                    "threads",
                    "max-runtime",
                    "checkpoint-interval",
                ])
                .help(text("help_estimate")),
        )
        .arg(
            Arg::new("resume")
                .long("resume")
                .conflicts_with_all(["export", "prefix", "suffix", "exclude", "count"])
                .help(text("help_resume")),
        )
        .arg(
            Arg::new("export")
                .long("export")
                .requires("output")
                .conflicts_with_all([
                    "prefix",
                    "suffix",
                    "exclude",
                    "count",
                    "threads",
                    "max-runtime",
                    "checkpoint-interval",
                ])
                .help(text("help_export")),
        )
        .arg(
            Arg::new("output")
                .long("output")
                .requires("export")
                .help(text("output")),
        )
        .arg(Arg::new("count").long("count").help(text("help_count")))
        .arg(
            Arg::new("threads")
                .long("threads")
                .help(text("help_threads")),
        )
        .arg(
            Arg::new("max-runtime")
                .long("max-runtime")
                .help(text("help_runtime")),
        )
        .arg(
            Arg::new("checkpoint-interval")
                .long("checkpoint-interval")
                .help(text("help_interval")),
        )
}

fn positive<T: std::str::FromStr + Default + PartialOrd>(value: &str) -> Result<T, Error> {
    let value = value.parse::<T>().map_err(|_| invalid(text("positive")))?;
    if value <= T::default() {
        return Err(invalid(text("positive")));
    }
    Ok(value)
}

fn duration(value: &str) -> Result<Duration, Error> {
    let units = match value.as_bytes().last() {
        Some(b's') => 1,
        Some(b'm') => 60,
        Some(b'h') => 3600,
        _ => return Err(invalid(text("time_unit"))),
    };
    positive::<u64>(&value[..value.len() - 1])?
        .checked_mul(units)
        .map(Duration::from_secs)
        .ok_or_else(|| invalid(text("time_range")))
}

fn task_id(value: &str) -> Result<Uuid, Error> {
    value.parse().map_err(|_| invalid(text("invalid_id")))
}

pub(crate) enum Request {
    Estimate(Rule, Matcher),
    Start {
        rule: Rule,
        target: Option<i64>,
        options: Options,
    },
    Resume {
        id: Uuid,
        options: Options,
    },
    Export {
        id: Uuid,
        destination: PathBuf,
    },
}

impl Request {
    pub fn parse(
        get: impl Fn(&str) -> Option<String>,
        estimate: bool,
        load_rule: impl FnOnce() -> Result<Rule, Error>,
    ) -> Result<Self, Error> {
        if let Some(id) = get("export") {
            let destination = get("output").ok_or_else(|| invalid(text("required_output")))?;
            return Ok(Self::Export {
                id: task_id(&id)?,
                destination: destination.into(),
            });
        }
        let options = Options {
            threads: get("threads")
                .map(|value| positive(&value))
                .transpose()?
                .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, usize::from)),
            interval: get("checkpoint-interval")
                .map(|value| duration(&value))
                .transpose()?
                .unwrap_or(Duration::from_secs(3600)),
            limit: get("max-runtime")
                .map(|value| duration(&value))
                .transpose()?,
        };
        if let Some(id) = get("resume") {
            return Ok(Self::Resume {
                id: task_id(&id)?,
                options,
            });
        }
        let mut rule = load_rule()?;
        for (key, field) in [
            ("prefix", &mut rule.prefix),
            ("suffix", &mut rule.suffix),
            ("exclude", &mut rule.exclude_middle),
        ] {
            if let Some(value) = get(key) {
                *field = value;
            }
        }
        let matcher = rule.compile()?;
        if estimate {
            return Ok(Self::Estimate(rule, matcher));
        }
        let target = get("count").map(|value| positive(&value)).transpose()?;
        Ok(Self::Start {
            rule,
            target,
            options,
        })
    }

    pub fn password_confirmation(&self) -> Option<bool> {
        match self {
            Self::Start { .. } => Some(true),
            Self::Resume { .. } | Self::Export { .. } => Some(false),
            _ => None,
        }
    }

    pub async fn execute(
        self,
        dir: &Path,
        password: &str,
        export_after: Option<&Path>,
        mut report: impl FnMut(String),
    ) -> Result<i32, Error> {
        let (new, resume, options) = match self {
            Self::Estimate(rule, matcher) => {
                let probability = matcher.probability();
                report(format!(
                    "{} {:?}，{} {:?}，{} {:?}",
                    text("prefix"),
                    rule.prefix,
                    text("suffix"),
                    rule.suffix,
                    text("exclude"),
                    rule.exclude_middle
                ));
                report(format!(
                    "{} {probability:e}，{} {:.6e}",
                    text("probability"),
                    text("attempts"),
                    probability.recip()
                ));
                return Ok(0);
            }
            Self::Export { id, destination } => {
                let count = Store::open(dir, false)
                    .await?
                    .export(id, &destination, password)
                    .await?;
                report(format!(
                    "{} {count}\n{} {}",
                    text("exported"),
                    text("csv"),
                    destination.join(format!("{id}.csv")).display()
                ));
                return Ok(0);
            }
            Self::Start {
                rule,
                target,
                options,
            } => (Some((rule, target)), None, options),
            Self::Resume { id, options } => (None, Some(id), options),
        };
        let mut store = Store::open(dir, new.is_some()).await?;
        let _desktop_lock = if export_after.is_some() {
            Some(store.lock_desktop().await?)
        } else {
            None
        };
        let tracked = match (&new, export_after) {
            (Some((rule, target)), Some(_)) => store.desktop_task(rule, *target).await?,
            _ => None,
        };
        let previous = if let Some(id) = resume.or(tracked) {
            let lock = store.lock(id)?;
            let task = store.load(id, password).await?;
            let exported =
                export_after.is_some_and(|path| path.join(format!("{id}.csv")).is_file());
            if resume.is_some() || !exported || task.target.is_none_or(|target| task.saved < target)
            {
                if export_after.is_some() && resume.is_some() {
                    store.remember_desktop_task(id).await?;
                }
                Some((task, lock))
            } else {
                None
            }
        } else {
            None
        };
        let continuing = previous.is_some();
        let (task, _lock) = if let Some(previous) = previous {
            previous
        } else {
            let (rule, target) = new.ok_or_else(|| invalid(text("missing_rule")))?;
            let id = Uuid::new_v4();
            let lock = store.lock(id)?;
            let task = store
                .create(id, rule, target, password, export_after.is_some())
                .await?;
            (task, lock)
        };
        let id = task.id;
        let desktop = export_after.is_some();
        if desktop {
            let rule_value = |value: &str| {
                if value.is_empty() {
                    text("unlimited").into()
                } else {
                    value.to_owned()
                }
            };
            let target = task
                .target
                .map_or_else(|| text("unlimited").into(), |count| count.to_string());
            let mode = if continuing {
                text("resume")
            } else {
                text("new_task")
            };
            report(format!(
                "{mode}\n{}  {}\n{}  {}\n{}  {}\n{}  {target}    {}  {}",
                text("prefix"),
                rule_value(&task.rule.prefix),
                text("suffix"),
                rule_value(&task.rule.suffix),
                text("exclude"),
                rule_value(&task.rule.exclude_middle),
                text("target"),
                text("saved"),
                task.saved,
            ));
        }
        let code = search::run(&mut store, task, password, options, desktop, &mut report).await?;
        if let Some(destination) = export_after {
            let count = store.export_locked(id, destination, password).await?;
            let status = if code == 130 {
                text("paused")
            } else {
                text("completed")
            };
            report(format!(
                "\n{status}\n{}  {count}\n{}\n  {}",
                text("exported"),
                text("csv"),
                destination.join(format!("{id}.csv")).display()
            ));
        }
        Ok(code)
    }
}
