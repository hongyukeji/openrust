use crate::localization::text;

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use aws_lc_rs::hmac;
use rayon::prelude::*;
use zeroize::Zeroizing;

use crate::{
    Error, PrivateKeySigner, invalid,
    storage::{BATCH_SIZE, Store, Task},
};

pub(crate) struct Options {
    pub threads: usize,
    pub interval: Duration,
    pub limit: Option<Duration>,
}

pub(crate) enum Report {
    Line(String),
    Hits(String),
    Progress(String),
    Details(Vec<(&'static str, String)>),
}

fn candidate(seed: &hmac::Key, index: i64) -> Option<PrivateKeySigner> {
    let tag = hmac::sign(seed, &index.to_be_bytes());
    PrivateKeySigner::from_slice(tag.as_ref()).ok()
}

async fn interrupt() -> std::io::Result<()> {
    #[cfg(windows)]
    {
        let mut ctrl_break = tokio::signal::windows::ctrl_break()?;
        tokio::select! {
            result = tokio::signal::ctrl_c() => result,
            _ = ctrl_break.recv() => Ok(()),
        }
    }
    #[cfg(all(not(windows), feature = "framework"))]
    {
        openrust::console::ctrl_c().await
    }
    #[cfg(all(not(windows), not(feature = "framework")))]
    tokio::signal::ctrl_c().await
}

pub(crate) async fn run(
    store: &mut Store,
    mut task: Task,
    password: &str,
    options: Options,
    desktop: bool,
    mut report: impl FnMut(Report),
) -> Result<i32, Error> {
    report(Report::Line(format!("{} {}", text("task_id"), task.id)));
    if task.target.is_some_and(|target| task.saved >= target) {
        report(Report::Line(text("completed")));
        return Ok(0);
    }
    if desktop {
        report(Report::Line(format!("\n{}", text("searching"))));
    }

    let matcher = Arc::new(task.rule.compile()?);
    let pool = Arc::new(
        rayon::ThreadPoolBuilder::new()
            .num_threads(options.threads)
            .build()
            .map_err(|_| invalid(text("thread_creation")))?,
    );
    let signal = interrupt();
    tokio::pin!(signal);
    let start = Instant::now();
    let mut last_save = start;
    let initial = task.cursor;
    let mut last_sample = (start, initial);
    let mut durable = initial;
    let mut exit = None;
    let mut cached = None;

    // 批号与候选号独立于线程数，恢复时可精确重放。
    while exit.is_none() && task.target.is_none_or(|target| task.saved < target) {
        let cursor = task.cursor;
        let batch = cursor / BATCH_SIZE;
        let end = cursor
            .checked_add(256)
            .ok_or_else(|| invalid(text("candidate_limit")))?
            .min(cursor.saturating_add(BATCH_SIZE - cursor % BATCH_SIZE));
        if cached.as_ref().is_none_or(|(number, _)| *number != batch) {
            let seed = store.batch_seed(&task, batch).await.map_err(|error| {
                invalid(format!("{}: {durable}. {error}", text("batch_failure")))
            })?;
            cached = Some((
                batch,
                Arc::new(hmac::Key::new(hmac::HMAC_SHA256, seed.as_ref())),
            ));
        }
        let key = Arc::clone(&cached.as_ref().expect("当前批次已加载").1);
        let matcher_for_round = Arc::clone(&matcher);
        let pool = Arc::clone(&pool);
        let mut round = tokio::task::spawn_blocking(move || {
            pool.install(|| {
                (cursor..end)
                    .into_par_iter()
                    .filter_map(|index| {
                        let signer = candidate(&key, index)?;
                        matcher_for_round
                            .matches(signer.address())
                            .then_some((index, signer))
                    })
                    .collect::<Vec<_>>()
            })
        });
        let result = tokio::select! {
            result = &mut round => result,
            interrupted = &mut signal => {
                interrupted?;
                exit = Some(130);
                round.await
            }
        };
        let mut matches = result.map_err(|_| invalid(text("thread_failure")))?;
        matches.sort_unstable_by_key(|(index, _)| *index);
        let remaining = task.target.map(|target| target - task.saved);
        let mut hits = Vec::new();
        task.cursor = end;
        for (index, signer) in matches.into_iter().take(
            remaining
                .and_then(|count| usize::try_from(count).ok())
                .unwrap_or(usize::MAX),
        ) {
            // 保存前从私钥重新派生地址，验证匹配结果。
            let secret = Zeroizing::new(signer.to_bytes().0);
            let verified =
                PrivateKeySigner::from_slice(secret.as_ref()).map_err(|_| Error::Crypto)?;
            if verified.address() != signer.address() || !matcher.matches(verified.address()) {
                return Err(Error::Crypto);
            }
            hits.push(store.keystore(&verified, password)?);
            if remaining == Some(hits.len() as i64) {
                task.cursor = index + 1;
            }
        }
        if options.limit.is_some_and(|limit| start.elapsed() >= limit) {
            exit = exit.or(Some(0));
        }
        if !hits.is_empty() || last_save.elapsed() >= options.interval || exit.is_some() {
            let saved = store.checkpoint(&mut task, hits).await.map_err(|error| {
                invalid(format!(
                    "{}: {durable}. {error}",
                    text("checkpoint_failure")
                ))
            })?;
            durable = task.cursor;
            last_save = Instant::now();
            if !saved.is_empty() {
                let label = text("saved");
                let lines = saved
                    .iter()
                    .map(|address| format!("{label} {address}"))
                    .collect::<Vec<_>>();
                report(Report::Hits(lines.join("\n")));
            }
        }
        let completed = task.target.is_some_and(|target| task.saved >= target);
        let stopping = exit.is_some() || completed;
        let now = Instant::now();
        let sample_elapsed = now.duration_since(last_sample.0);
        if stopping || sample_elapsed >= Duration::from_secs(5) {
            let elapsed = now.duration_since(start);
            let seconds = elapsed.as_secs();
            let (speed_label, candidates, duration) = if stopping {
                (text("average_speed"), task.cursor - initial, elapsed)
            } else {
                (text("speed"), task.cursor - last_sample.1, sample_elapsed)
            };
            let speed = candidates as f64 / duration.as_secs_f64().max(f64::EPSILON);
            let rate = format!("{speed:.0} {}", text("per_second"));
            let duration = format!(
                "{:02}:{:02}:{:02}",
                seconds / 3600,
                seconds / 60 % 60,
                seconds % 60,
            );
            if stopping {
                let status = text(if completed { "completed" } else { "paused" });
                report(Report::Line(format!("\n{status}")));
                report(Report::Details(vec![
                    ("average_speed", rate),
                    ("checked", task.cursor.to_string()),
                    ("saved", task.saved.to_string()),
                    ("elapsed", duration),
                ]));
            } else {
                report(Report::Progress(format!(
                    "  {}  ·  {speed_label} {rate}  ·  {} {}  ·  {} {}  ·  {} {duration}",
                    text("search_status"),
                    text("checked"),
                    task.cursor,
                    text("saved"),
                    task.saved,
                    text("elapsed"),
                )));
                last_sample = (now, task.cursor);
            }
        }
    }
    Ok(exit.unwrap_or(0))
}
