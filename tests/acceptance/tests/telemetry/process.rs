use super::{
    App,
    records::{attrs, code, histogram},
};
use std::{
    fs, thread,
    time::{Duration, Instant},
};
const NAME: &str = "NEW_RELIC_APP_NAME";
pub(super) fn artisan(app: &App) {
    let c = &app.collector;
    let service = [(NAME, "acceptance-artisan")];
    for (status, expected) in [(400, &[400][..]), (429, &[429, 200])] {
        let start = c.len();
        c.respond("/v1/traces", &[status]);
        app.cli(true, &service, &["telemetry:probe"], 0);
        assert_eq!(
            c.state().records[start..]
                .iter()
                .filter(|r| r.path == "/v1/traces")
                .map(|r| r.status)
                .collect::<Vec<_>>(),
            expected
        );
    }
    app.cli(
        true,
        &service,
        &["telemetry:probe", "private-command-input", "--fail"],
        1,
    );
    let start = c.len();
    for args in [
        &[][..],
        &["list"],
        &["help", "telemetry:probe"],
        &["telemetry:probe", "--help"],
        &["--version"],
    ] {
        app.cli(true, &service, args, 0);
    }
    let mut names: Vec<_> = c
        .signals(start)
        .spans
        .into_iter()
        .map(|(_, s)| s.name)
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "artisan help",
            "artisan help",
            "artisan list",
            "artisan list",
            "artisan version"
        ]
    );
}
pub(super) fn overload(app: &App) {
    let c = &app.collector;
    let start = c.len();
    for path in ["/v1/traces", "/v1/logs"] {
        c.respond(path, &[298]);
    }
    let output = app.cli(true, &[], &["telemetry:overload"], 0);
    let drops: Vec<_> = output
        .lines()
        .find_map(|l| l.strip_prefix("drops "))
        .unwrap()
        .split_whitespace()
        .map(|s| s.parse::<usize>().unwrap())
        .collect();
    assert_eq!(drops.len(), 2);
    assert!(drops.iter().all(|n| *n > 0));
    let data = c.signals(start);
    assert_eq!(
        data.spans
            .iter()
            .filter(|(_, s)| s.name == "log error")
            .count()
            + drops[0],
        4096
    );
    assert_eq!(data.logs.len() + drops[1], 4096);
}
pub(super) fn worker(app: &App) {
    app.cli(
        true,
        &[(NAME, "acceptance-producer")],
        &["telemetry:enqueue"],
        0,
    );
    app.cli(true, &[(NAME, "acceptance-batch")], &["telemetry:batch"], 0);
    app.cli(
        true,
        &[(NAME, "acceptance-worker")],
        &[
            "queue:work",
            app.queue,
            "--queue=telemetry",
            "--stop-when-empty",
            "--tries=1",
        ],
        0,
    );
    let signals = app.collector.signals(0);
    let spans = &signals.spans;
    assert!(spans.iter().any(|(n, s)| n == "acceptance-artisan"
        && s.name == "artisan telemetry:probe"
        && code(s) == 2));
    let work: Vec<_> = spans
        .iter()
        .filter(|(n, _)| n == "acceptance-worker")
        .map(|(_, s)| s)
        .collect();
    assert!(
        work.iter()
            .any(|s| s.kind == 5 && attrs(&s.attributes)["queue.result"] == "success")
    );
    assert!(
        work.iter().any(|s| s.kind == 5
            && code(s) == 2
            && attrs(&s.attributes)["queue.result"] == "error")
    );
    assert!(
        signals
            .metrics
            .iter()
            .any(|(name, m)| name == "acceptance-worker" && m.name == "queue.job.duration")
    );
    assert!(work.iter().all(|s| s.name != "artisan queue:work"));
    assert!(work.iter().any(|s| {
        s.name == "artisan telemetry:probe"
            && work
                .iter()
                .any(|j| j.name.starts_with("queue ") && j.span_id == s.parent_span_id)
    }));
    let (_, prod) = spans
        .iter()
        .find(|(n, s)| n == "acceptance-producer" && s.kind == 4)
        .unwrap();
    assert!(work.iter().any(|s| {
        s.kind == 5
            && s.links
                .iter()
                .any(|l| l.trace_id == prod.trace_id && l.span_id == prod.span_id)
    }));
    let links: std::collections::HashSet<_> = spans
        .iter()
        .filter(|(n, s)| n == "acceptance-batch" && s.name == "queue create")
        .map(|(_, s)| (&s.trace_id, &s.span_id))
        .collect();
    assert_eq!(links.len(), 2);
    for (trace, id) in links {
        assert!(
            work.iter()
                .flat_map(|s| &s.links)
                .any(|l| &l.trace_id == trace && &l.span_id == id)
        );
    }
    let isolated = work
        .iter()
        .find(|s| s.name == "queue execute telemetry.batch.item")
        .unwrap();
    assert!(work.iter().any(|s| s.kind == 5
        && s.span_id == isolated.parent_span_id
        && s.trace_id == isolated.trace_id));
}
pub(super) fn lifecycle(app: &App) {
    let c = &app.collector;
    let start = c.len();
    let service = "acceptance-lifecycle-worker";
    for (case, tries, exit) in [
        ("release-once", "--tries=2", 0),
        ("hard-timeout", "--tries=1", 77),
        ("after-restart", "--tries=1", 0),
    ] {
        app.cli(
            true,
            &[(NAME, "acceptance-lifecycle-producer")],
            &["telemetry:lifecycle", case],
            0,
        );
        app.cli(
            true,
            &[(NAME, service), ("QUEUE_WORKER_TIMED_OUT_EXIT_CODE", "77")],
            &[
                "queue:work",
                app.queue,
                "--queue=telemetry",
                "--stop-when-empty",
                tries,
            ],
            exit,
        );
    }
    let events = c.signals(start);
    let mut results: Vec<_> = events
        .spans
        .iter()
        .filter(|(n, s)| n == service && s.kind == 5)
        .map(|(_, s)| {
            (
                attrs(&s.attributes)["queue.outcome"]
                    .as_str()
                    .unwrap()
                    .to_owned(),
                s,
            )
        })
        .collect();
    results.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        results.iter().map(|(r, _)| r.as_str()).collect::<Vec<_>>(),
        ["processed", "processed", "released", "timed_out"]
    );
    let links = &results[2].1.links;
    assert!(!links.is_empty() && results[..2].iter().any(|(_, s)| &s.links == links));
    assert!(events.metrics.iter().any(|(_, m)| {
        m.name == "queue.job.duration"
            && histogram(m)
                .iter()
                .any(|p| p["queue.outcome"] == "timed_out")
    }));
    assert!(
        events
            .spans
            .iter()
            .all(|(_, s)| s.name != "queue execute telemetry.batch.item")
    );
    for case in ["deferred", "background", "null", "failover", "fallback"] {
        let start = c.len();
        let mut vars = vec![(
            "NEW_RELIC_TEST_QUEUE",
            if case == "fallback" { "failover" } else { case },
        )];
        if case == "fallback" {
            vars.push(("NEW_RELIC_TEST_FAILOVER", "true"));
        }
        app.cli(true, &vars, &["telemetry:lifecycle", "lifecycle-driver"], 0);
        if case == "failover" {
            app.cli(
                true,
                &vars,
                &[
                    "queue:work",
                    "database",
                    "--queue=telemetry",
                    "--stop-when-empty",
                ],
                0,
            );
        }
        let until = Instant::now() + Duration::from_secs(8);
        let events = loop {
            let current = c.signals(start);
            if case != "background" || current.spans.iter().any(|(_, s)| s.kind == 5) {
                break current;
            }
            assert!(Instant::now() < until);
            thread::sleep(Duration::from_millis(50));
        };
        let selected = |kind| {
            events
                .spans
                .iter()
                .filter(|(_, s)| s.kind == kind)
                .map(|(_, s)| s)
                .collect::<Vec<_>>()
        };
        let sends = selected(4);
        let jobs = selected(5);
        assert_eq!(sends.len(), 1);
        assert_eq!(jobs.len(), usize::from(case != "null"));
        for s in jobs {
            let sent = sends[0];
            assert!(
                s.parent_span_id == sent.span_id
                    || s.links
                        .iter()
                        .any(|l| l.span_id == sent.span_id && l.trace_id == sent.trace_id)
            );
        }
    }
}
pub(super) fn configuration(app: &App) {
    let c = &app.collector;
    let start = c.len();
    app.cli(
        true,
        &[("NEW_RELIC_TEST_QUEUE", "sync")],
        &["telemetry:enqueue"],
        0,
    );
    let spans = c.signals(start).spans;
    let (_, sender) = spans.iter().find(|(_, s)| s.kind == 4).unwrap();
    assert!(
        spans
            .iter()
            .any(|(_, s)| s.kind == 5 && s.parent_span_id == sender.span_id)
    );
    for (key, value, path) in [
        ("NEW_RELIC_TRACE_SAMPLE_RATIO", "0", "/v1/metrics"),
        ("NEW_RELIC_METRICS_ENABLED", "false", "/v1/traces"),
        ("NEW_RELIC_TRACES_ENABLED", "false", "/v1/metrics"),
    ] {
        let start = c.len();
        app.cli(true, &[(key, value)], &["telemetry:probe"], 0);
        assert!(c.len() > start && c.state().records[start..].iter().all(|r| r.path == path));
    }
    for (endpoint, reason) in [
        ("", "NEW_RELIC_LICENSE_KEY"),
        ("http://example.test", "new_relic.collector_endpoint"),
    ] {
        let mut cmd = app.command(true);
        cmd.env_remove("NEW_RELIC_COLLECTOR_ENDPOINT")
            .env_remove("NEW_RELIC_LICENSE_KEY");
        if !endpoint.is_empty() {
            cmd.env("NEW_RELIC_COLLECTOR_ENDPOINT", endpoint);
        }
        let (out, err) = app.invoke(&mut cmd, &["telemetry:probe"], 1);
        assert!(format!("{out}{err}").contains(reason));
    }
    app.cli(true, &[], &["config:cache"], 0);
    assert!(
        !fs::read_to_string(app.root.path().join("configuration.json"))
            .unwrap()
            .contains("private-license")
    );
    app.cli(false, &[], &["telemetry:probe"], 0);
    let start = c.len();
    c.respond("/v1/traces", &[0]);
    let when = Instant::now();
    app.cli(true, &[], &["telemetry:probe"], 0);
    assert!(when.elapsed() < Duration::from_secs(12));
    assert!(c.state().records[start..].iter().any(|r| r.status == 0));
}
