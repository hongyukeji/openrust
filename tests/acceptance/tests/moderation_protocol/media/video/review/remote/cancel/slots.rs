//! 两个在途名额的竞争、释放、未知结果保护及重新迁移。
use super::*;
pub(super) fn migration(app: &App, remote: &Remote) {
    remote.quiet(|| {
        app.cli(&mut app.cmd(), &["migrate:rollback", "--force", LEASE]);
        let legacy = app.stage_remote("legacy-active", &remote.media.versions[0]);
        app.db.fixture_write(&format!(
            "UPDATE moderation_reviews SET state = 'Running' WHERE id = '{}'",
            id(&legacy)
        ));
        app.update_check(
            &legacy,
            "submission = 'Submitted', remote_task_id = 'med_legacy'",
        );
        app.run(&mut app.cmd(), &["migrate", "--force", LEASE], false);
        app.expire(&legacy);
        app.cli(&mut app.cmd(), &["migrate", "--force", LEASE]);
        assert_eq!(app.process("query", &legacy)["state"], "Expired");
    });
}
fn issued(n: usize) -> Reply {
    let mut response = submission("accepted");
    response.body["media"]["id"] = json!(format!("med_capacity{n}"));
    response
}
fn query_response(id: &str, status: &str) -> Reply {
    let mut response = lookup(status);
    response.body["output"]["media"]["id"] = json!(id);
    response.body["output"]["data"]["frames"] = json!([]);
    response
}
fn pending(v: &Value) {
    assert_eq!(v["state"], "Pending");
    assert_eq!(v["submission"]["state"], "Ready");
}
pub(super) fn check(app: &App, remote: &Remote) {
    let stage = |name: &str| app.stage_remote(name, &remote.media.versions[0]);
    let [first, second, delayed] = ["slot-first", "slot-second", "slot-delayed"].map(stage);
    let occupied = || app.single("SELECT COUNT(*) FROM moderation_remote_leases");
    let slot = |r: &Value| {
        app.single(&format!(
            "SELECT COUNT(*) FROM moderation_remote_leases WHERE check_id='{}'",
            check_id(r)
        ))
    };
    let (tx, rx) = mpsc::channel();
    let ((left,right),requests)=remote.supplier.respond(2,|i,_|{
    let (release,wait)=mpsc::channel();
    tx.send(release).unwrap();
    wait.recv_timeout(Duration::from_secs(20)).unwrap();
    issued(i+1)
 },||thread::scope(|s|{
    let a=s.spawn(||app.post("Submit",&first,200));
    let b=s.spawn(||app.worker("submit",&second,"tenant"));
    let gates=[0,1].map(|_|rx.recv_timeout(Duration::from_secs(8)).unwrap());
    assert_eq!(occupied(),"2");
    pending(&app.post("Submit",&delayed,200));
    assert_eq!(occupied(),"2");
    assert_eq!(app.single("SELECT used FROM moderation_account_rate_buckets WHERE operation = 'submit'"),"2");
    for release in gates{release.send(()).unwrap();}
    (a.join().unwrap(),b.join().unwrap())
 }));
    for request in requests {
        remote.verify(Action::Submit(0), &request);
    }
    let a = left["submission"]["task"].as_str().unwrap();
    let b = right["submission"]["task"].as_str().unwrap();
    assert_ne!(a, b);
    assert_eq!(occupied(), "2");
    remote.quiet(|| pending(&app.worker("submit", &delayed, "tenant")));
    assert_eq!(occupied(), "2");
    app.due(&first);
    let query = |state: &str| {
        remote.call(Action::Lookup(a), query_response(a, state), || {
            app.worker("query", &first, "tenant")
        })
    };
    assert_eq!(query("ongoing")["state"], "Running");
    assert_eq!(occupied(), "2");
    cancelled(
        &remote.call(Action::Cancel(b), ack(), || app.cancel(&second)),
        "acknowledged",
    );
    assert_eq!(slot(&second), "0");
    assert_eq!(occupied(), "1");
    app.due(&delayed);
    let sent = remote.call(Action::Submit(0), issued(3), || {
        app.worker("submit", &delayed, "tenant")
    });
    assert_eq!(sent["submission"]["state"], "Submitted");
    assert_eq!(occupied(), "2");
    app.due(&first);
    let completed = query("finished");
    assert_eq!(completed["state"], "Failed");
    assert_eq!(completed["query_failure"], "incomplete_coverage");
    assert_eq!(slot(&first), "0");
    assert_eq!(occupied(), "1");
    let unknown = stage("slot-crashed");
    interrupt(
        app,
        remote,
        &unknown,
        "submit",
        Action::Submit(0),
        issued(4),
        || {
            assert_eq!(slot(&unknown), "1");
            assert_eq!(occupied(), "2");
            app.update_check(&unknown, "submit_lease_until = 1");
            assert_eq!(
                app.process("submit", &unknown)["submission"]["state"],
                "Unknown"
            );
        },
    );
    remote.quiet(|| cancelled(&app.cancel(&unknown), "task_unknown"));
    assert_eq!(slot(&unknown), "1");
    assert_eq!(occupied(), "2");
    cancelled(
        &remote.call(Action::Cancel("med_capacity3"), failure(403), || {
            app.cancel(&delayed)
        }),
        "rejected",
    );
    let waiting = stage("slot-wait-expiry");
    remote.quiet(|| {
        assert_eq!(
            app.post("Submit", &waiting, 200)["submission"]["state"],
            "Ready"
        )
    });
    assert_eq!(occupied(), "2");
    app.db.fixture_write(&format!(
        "UPDATE moderation_remote_leases SET expires_at = 1 WHERE check_id = '{}'",
        check_id(&unknown)
    ));
    app.expire(&unknown);
    app.due(&waiting);
    assert_eq!(
        remote.call(Action::Submit(0), issued(5), || app
            .worker("submit", &waiting, "tenant"))["submission"]["state"],
        "Submitted"
    );
    assert_eq!(slot(&unknown), "0");
    assert_eq!(slot(&delayed), "1");
    assert_eq!(occupied(), "2");
    cancelled(
        &remote.call(Action::Cancel("med_capacity5"), ack(), || {
            app.cancel(&waiting)
        }),
        "acknowledged",
    );
    assert_eq!(slot(&waiting), "0");
    assert_eq!(occupied(), "1");
    let refused = stage("slot-provider-quota");
    let result = remote.call(Action::Submit(0), submission("quota"), || {
        app.post("Submit", &refused, 200)
    });
    assert_eq!(
        result["submission"],
        json!({"state":"Failed","reason":"throttled"})
    );
    assert_eq!(slot(&refused), "0");
    assert_eq!(occupied(), "1");
    for table in ["jobs", "failed_jobs"] {
        assert_eq!(app.single(&format!("SELECT COUNT(*) FROM {table}")), "0");
    }
    app.run(
        &mut app.cmd(),
        &["migrate:rollback", "--force", LEASE],
        false,
    );
}
