use super::*;
use uuid::Uuid;
fn action(c: &Client, name: &str, body: Value, status: u16) -> Vec<String> {
    let result = c.write("POST", &format!("dashboard/{name}"), status, body);
    if status != 200 {
        return vec![];
    }
    array(&result["data"]["items"])
        .iter()
        .map(|v| text(&v["status"]).to_string())
        .collect()
}
pub(super) fn check(c: &Client) {
    let host = c.host;
    let monitor = |name: &str| c.get(&format!("dashboard/{name}"));
    assert_eq!(monitor("schedule")["heartbeat"]["status"], "unknown");
    host.cli(&["schedule:run"]);
    let beat = monitor("schedule")["heartbeat"].take();
    assert_eq!(beat["status"], "recent");
    assert_eq!(beat["exit_code"], 0);
    assert!(beat["duration_ms"].as_u64().is_some());
    assert_eq!(beat.as_object().unwrap().len(), 5);
    for key in ["window_seconds", "at"] {
        assert!(beat.get(key).is_some());
    }
    host.cli(&[
        "queue:work",
        "database",
        "--queue=other",
        "--stop-when-empty",
        "--memory=256",
    ]);
    assert_eq!(monitor("queue")["heartbeat"]["status"], "unknown");
    let other = monitor("queue?connection=database&queue=other&minutes=60");
    assert_eq!(other["workers"][0]["queues"], json!(["other"]));
    assert_eq!(array(&other["trend"]).len(), 60);
    c.deny(
        "dashboard/queue?connection=database&queue=unregistered",
        404,
    );
    let system = monitor("system");
    assert!(number(&system["metrics"]["memory_total"]) > 0);
    assert!(
        system["health"]
            .as_object()
            .unwrap()
            .values()
            .all(|item| item["status"] == "ok")
    );
    let paused = |global, queue| {
        let state = monitor("queue");
        assert_eq!(state["paused"], true);
        assert_eq!(state["global_paused"], global);
        assert_eq!(state["queue_paused"], queue);
        state
    };
    action(c, "queue/pause", json!({}), 204);
    host.cli(&["queue:pause", "--all"]);
    paused(true, true);
    action(c, "queue/resume", json!({}), 204);
    paused(true, false);
    action(c, "queue/pause", json!({}), 204);
    host.cli(&["queue:resume", "--all"]);
    let state = paused(false, true);
    let stamp = now() - 90;
    host.change("INSERT INTO jobs(queue,payload,attempts,available_at,created_at) VALUES(?, 'private-pending-fixture',0,?,?)",&json!([[state["queue"],stamp,stamp]]));
    host.cli(&[
        "queue:work",
        "database",
        &format!("--queue=other,{}", text(&state["queue"])),
        "--stop-when-empty",
        "--memory=256",
    ]);
    let state = monitor("queue");
    assert_eq!(state["heartbeat"]["status"], "recent");
    assert!(number(&state["sizes"]["oldest_pending_seconds"]) >= 90);
    assert_eq!(state["sizes"]["pending"], 1);
    assert!(!state.to_string().contains("private-pending-fixture"));
    assert_eq!(
        host.rows("SELECT attempts,reserved_at FROM jobs"),
        json!([[0, null]])
    );
    host.sql("DELETE FROM jobs WHERE payload='private-pending-fixture'");
    action(c, "queue/resume", json!({}), 204);
    assert_eq!(
        monitor("queue")["sizes"].get("oldest_pending_seconds"),
        Some(&Null)
    );
    let ids: [String; 4] = std::array::from_fn(|_| Uuid::new_v4().to_string());
    let batch = Uuid::new_v4().to_string();
    for id in &ids {
        let mut payload = json!({"version":1,"uuid":id,"name":"fixture.missing","data":{"private":"hidden-body"},"options":{"backoff":[],"max_tries":1}});
        if id == &ids[3] {
            payload["batch_id"] = json!(batch);
        }
        host.change("INSERT INTO failed_jobs(uuid,connection,queue,payload,exception,failed_at) VALUES(?,'database','other',?,'token=hidden-secret','2026-12-01 12:00:00')",&json!([[id,payload.to_string()]]));
    }
    host.change("INSERT INTO job_batches(id,name,total_jobs,pending_jobs,failed_jobs,failed_job_ids,options,created_at) VALUES(?,'Fixture batch',3,2,1,?,'{\"member_tracking\":true}',?)",&json!([[batch,json!([ids[3]]).to_string(),stamp]]));
    host.change(
        "INSERT INTO job_batch_jobs(batch_id,job_id,status) VALUES(?,?,?)",
        &json!([
            [batch, Uuid::new_v4().to_string(), "succeeded"],
            [batch, ids[3], "failed"]
        ]),
    );
    let failures = monitor("failures")["items"].take();
    assert_eq!(array(&failures).len(), 4);
    assert!(!failures.to_string().contains("hidden-"));
    let retry = "failures/retry";
    action(c, retry, json!({"ids":[ids[0],ids[0]]}), 422);
    assert_eq!(
        action(c, retry, json!({"ids":[ids[0],ids[1]]}), 200),
        ["queued", "queued"]
    );
    assert_eq!(action(c, retry, json!({"ids":[ids[0]]}), 200), ["missing"]);
    let pair = [c.fork(), c.fork()];
    let start = std::sync::Barrier::new(2);
    let results = std::thread::scope(|s| {
        pair.map(|user| {
            let start = &start;
            let key = &ids[2];
            s.spawn(move || {
                start.wait();
                let [value]: [String; 1] =
                    action(&user, "failures/retry", json!({"ids":[key]}), 200)
                        .try_into()
                        .unwrap();
                value
            })
        })
        .map(|task| task.join().unwrap())
    });
    assert_eq!(results.iter().filter(|s| *s == "queued").count(), 1);
    assert!(
        results
            .iter()
            .all(|s| matches!(s.as_str(), "queued" | "missing" | "busy"))
    );
    let receipts = c.get("audit?event=admin.api.failures.retry");
    assert!(array(&receipts["items"]).iter().any(|row| {
        row["actor"] == "1"
            && row["results"]
                .as_array()
                .is_some_and(|out| out.len() == 2 && out.iter().all(|v| v["status"] == "queued"))
    }));
    let record = monitor("batches")["items"][0].take();
    assert_eq!(record["progress"], 33);
    assert_eq!(record["succeeded"], 1);
    assert_eq!(record["failed"], 1);
    assert_eq!(
        action(c, &format!("batches/{batch}/retry"), json!({}), 200),
        ["queued"]
    );
    let cancel = format!("batches/{batch}/cancel");
    action(c, &cancel, json!({}), 204);
    assert!(!monitor("batches")["items"][0]["cancelled_at"].is_null());
    action(c, &cancel, json!({}), 409);
    assert_eq!(monitor("failures")["items"], json!([]));
    host.cli(&[
        "queue:work",
        "database",
        "--queue=other",
        "--stop-when-empty",
        "--tries=1",
        "--memory=256",
    ]);
    let failed = monitor("failures")["items"].take();
    assert_eq!(array(&failed).len(), 3);
    assert!(array(&failed).iter().all(|r| r["attempts"] == 1));
    let trend = monitor("queue?connection=database&queue=other");
    assert_eq!(
        array(&trend["trend"])
            .iter()
            .map(|r| if r["failed"].is_null() {
                0
            } else {
                number(&r["failed"])
            })
            .sum::<u64>(),
        3
    );
    assert_eq!(
        action(c, "failures/delete", json!({"ids":[failed[0]["id"]]}), 200),
        ["deleted"]
    );
    action(c, "queue/restart", json!({}), 204);
    assert_eq!(
        host.db()
            .execute(
                "DELETE FROM admin_role_permissions WHERE ability='admin.failures.retry'",
                []
            )
            .unwrap(),
        1
    );
    action(c, retry, json!({"ids":[failed[2]["id"]]}), 403);
    assert_eq!(
        array(&monitor("failures")["items"]).last().unwrap()["id"],
        failed[2]["id"]
    );
}
