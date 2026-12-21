use super::{
    App,
    records::{attrs, code, metric},
};
use serde_json::Value;
use std::{
    fs, thread,
    time::{Duration, Instant},
};

pub(super) fn scheduled(app: &App) {
    let service = "acceptance-schedule";
    let trace = "9".repeat(32);
    let state = "example=value";
    let marker = app.root.path().join("release-scheduled");
    let start = app.collector.len();
    app.cli(
        true,
        &[
            ("NEW_RELIC_TEST_SCHEDULE", "1"),
            ("NEW_RELIC_APP_NAME", service),
            ("TRACEPARENT", &format!("00-{trace}-0123456789012345-01")),
            ("TRACESTATE", state),
        ],
        &["schedule:run"],
        0,
    );
    let first = app.collector.signals(start);
    fs::File::create_new(marker).unwrap();
    let initial: Vec<_> = first
        .spans
        .iter()
        .filter(|(name, _)| name == service)
        .collect();
    assert_eq!(initial.len(), 1);
    let parent = &initial[0].1;
    assert_eq!(parent.name, "artisan schedule:run");
    assert_eq!(hex::encode(&parent.trace_id), trace);
    assert_eq!(hex::encode(&parent.parent_span_id), "0123456789012345");
    assert_eq!(parent.trace_state, state);
    let until = Instant::now() + Duration::from_secs(10);
    let jobs = loop {
        let jobs: Vec<_> = app
            .collector
            .signals(start)
            .spans
            .into_iter()
            .filter(|(n, _)| n == service)
            .map(|(_, s)| s)
            .collect();
        if jobs
            .iter()
            .filter(|s| s.name == "artisan schedule:finish")
            .count()
            == 2
        {
            break jobs;
        }
        assert!(Instant::now() < until);
        thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(jobs.len(), 7);
    for (label, status) in [("ok", 0), ("fail", 7)] {
        let task = jobs
            .iter()
            .find(|s| s.name == format!("schedule telemetry-background-{label}"))
            .unwrap();
        let child = jobs
            .iter()
            .find(|s| s.name == "artisan schedule:finish" && s.span_id == task.parent_span_id)
            .unwrap();
        let command = jobs
            .iter()
            .find(|s| s.parent_span_id == task.span_id)
            .unwrap();
        assert_eq!(child.parent_span_id, parent.span_id);
        assert_eq!(command.name, "artisan telemetry:scheduled");
        for s in [child, task, command] {
            assert_eq!(s.trace_id, parent.trace_id);
            assert_eq!(s.trace_state, state);
            assert_eq!(attrs(&s.attributes)["process.exit.code"], status);
            assert_eq!(code(s), if status == 0 { 0 } else { 2 });
        }
    }
}
pub(super) fn outcomes(app: &App) {
    let reports = app.root.path().join("worker-reports");
    let log = app.root.path().join("parallel-logs.log");
    let worker = [
        ("NEW_RELIC_TEST_REPORTS", reports.to_str().unwrap()),
        ("NEW_RELIC_APP_NAME", "outcome-worker"),
        ("LOG_CHANNEL", "telemetry_file"),
    ];
    for isolated in [false, true] {
        for (case, expected) in [
            ("retry-once", &["retrying", "processed"][..]),
            ("release-once", &["released", "processed"]),
            ("terminal", &["retrying", "failed"]),
            ("missing", &["missing_models"]),
            ("replace", &["debounced", "deleted"]),
        ] {
            fs::write(&reports, []).unwrap();
            let label = if isolated {
                format!("isolated-{case}")
            } else {
                case.into()
            };
            app.cli(true, &[], &["telemetry:lifecycle", &label], 0);
            for (index, &result) in expected.iter().enumerate() {
                let start = app.collector.len();
                let offset = fs::metadata(&log).map_or(0, |m| m.len() as usize);
                let out = app.cli(
                    true,
                    &worker,
                    &[
                        "queue:work",
                        "database",
                        "--queue=telemetry",
                        "--once",
                        "--tries=2",
                        "--json",
                    ],
                    0,
                );
                let row: Value = serde_json::from_str(out.lines().last().unwrap()).unwrap();
                let failed = result == "failed";
                let retry = result == "retrying";
                assert_eq!(
                    row["status"],
                    match result {
                        "processed" => "success",
                        "retrying" => "released_after_exception",
                        v => v,
                    }
                );
                if matches!(result, "released" | "retrying") {
                    assert_eq!(row["retrying"], retry);
                }
                assert_eq!(
                    row["level"],
                    if retry || failed { "warning" } else { "info" }
                );
                assert_eq!(
                    fs::read(&reports).unwrap(),
                    if failed { &b"1"[..] } else { b"" }
                );
                let log = if log.exists() {
                    fs::read_to_string(&log).unwrap()
                } else {
                    String::new()
                };
                let warnings: Vec<_> = log[offset..]
                    .lines()
                    .filter(|l| l.contains("\"retry_in_ms\""))
                    .collect();
                assert_eq!(warnings.len(), usize::from(retry));
                for line in warnings {
                    assert!(line.contains(".WARNING:"));
                    let ctx: Value =
                        serde_json::from_str(&line[line.find('{').unwrap()..]).unwrap();
                    assert_eq!(ctx["job"], "telemetry.batch.item");
                    assert_eq!(ctx["attempt"], 1);
                    assert_eq!(ctx["retry_in_ms"], 0);
                }
                let signals = app.collector.signals(start);
                let consumers: Vec<_> = signals
                    .spans
                    .iter()
                    .filter(|(service, v)| service == "outcome-worker" && v.kind == 5)
                    .collect();
                assert_eq!(consumers.len(), 1);
                let consumer = &consumers[0].1;
                let fields = attrs(&consumer.attributes);
                assert_eq!(fields["queue.attempt"], row["attempts"]);
                assert_eq!(
                    row["attempts"],
                    if case == "replace" { 1 } else { index + 1 }
                );
                let label = if failed { "error" } else { "success" };
                assert_eq!(fields["queue.outcome"], result);
                assert_eq!(fields["queue.result"], label);
                assert_eq!(code(consumer) == 2, failed);
                let mut points = 0;
                for (name, m) in &signals.metrics {
                    if name != "outcome-worker" || m.name != "queue.job.duration" {
                        continue;
                    }
                    let Some(metric::Data::Histogram(h)) = &m.data else {
                        panic!()
                    };
                    for pt in &h.data_points {
                        let f = attrs(&pt.attributes);
                        assert_eq!(f["queue.outcome"], result);
                        assert_eq!(f["queue.result"], label);
                        assert_eq!(pt.count, 1);
                        points += 1;
                    }
                }
                assert_eq!(points, 1);
                let children: Vec<_> = signals
                    .spans
                    .iter()
                    .filter(|(_, s)| s.name.starts_with("queue execute "))
                    .collect();
                assert_eq!(
                    children.len(),
                    usize::from(isolated && !(case == "replace" && index == 1))
                );
                for (_, s) in children {
                    assert_eq!(s.parent_span_id, consumer.span_id);
                    assert_eq!(s.trace_id, consumer.trace_id);
                    assert_eq!(
                        attrs(&s.attributes)["queue.outcome"],
                        if retry { "failed" } else { result }
                    );
                }
            }
        }
    }
    let before = app.db.column("SELECT COUNT(*) FROM job_batches")[0]
        .parse::<usize>()
        .unwrap();
    app.cli(true, &[], &["telemetry:batch", "delete"], 0);
    let start = app.collector.len();
    app.cli(
        true,
        &worker,
        &[
            "queue:work",
            "database",
            "--queue=telemetry",
            "--stop-when-empty",
            "--json",
        ],
        0,
    );
    let outcomes: Vec<_> = app
        .collector
        .signals(start)
        .spans
        .into_iter()
        .filter(|(_, s)| s.kind == 5)
        .map(|(_, s)| attrs(&s.attributes)["queue.outcome"].clone())
        .collect();
    assert_eq!(outcomes, ["deleted", "deleted"]);
    assert_eq!(
        app.db
            .column("SELECT COUNT(*) FROM jobs WHERE queue='telemetry'"),
        ["0"]
    );
    assert_eq!(app.db.column("SELECT COUNT(*) FROM job_batches WHERE pending_jobs=0 AND failed_jobs=0 AND finished_at IS NOT NULL"),[(before+1).to_string()]);
}
