use openrust::{
    database::migrations::MigrationEntry,
    queue::{
        self,
        outbox::{self, Outbox},
    },
    support::facades::Db,
    testing::TestApp,
};
use serde_json::json;

fn application() -> TestApp {
    static TABLES: &[MigrationEntry] = &[
        MigrationEntry::new("database/migrations/0001_queue.rs", &queue::QueueTables),
        MigrationEntry::new("database/migrations/0002_inbox.rs", &outbox::InboxTable),
        MigrationEntry::new(
            "database/migrations/0003_receipts.rs",
            &outbox::ReceiptTable,
        ),
        MigrationEntry::new("database/migrations/0004_replay.rs", &outbox::ReplayTable),
    ];
    TestApp::create(|builder| builder.with_config(|root,_| {
    let path = std::env::var_os("RELAY_DB").map(std::path::PathBuf::from).unwrap_or_else(|| root.join("relay.sqlite"));
    std::fs::OpenOptions::new().create(true).append(true).open(&path).unwrap();
    let database = std::env::var("TEST_MYSQL_URL")
        .or_else(|_| std::env::var("TEST_POSTGRES_URL"))
        .map(|url| json!({"url":url,"prefix":"relay_"}))
        .unwrap_or_else(|_| json!({"driver":"sqlite","database":path}));
    Ok([
        ("app".into(),json!({"locale":"en"})),
        ("database".into(),json!({"default":"test","connections":{"test":database.clone()},"migrations":{"table":"history"}})),
        ("queue".into(),json!({"default":"database","connections":{"database":{"driver":"database","after_commit":true,"retry_after":30}}})),
        ("cache".into(),json!({"default":"array","stores":{"array":{"driver":"array"}}})),
    ].into())}).with_migrations(TABLES)).unwrap()
}

#[tokio::test]
#[ignore = "独立中继进程"]
async fn relay_worker() {
    let mut app = application();
    app.app()
        .scope(async {
            Outbox::register(
                &queue::QueueFacade::manager().unwrap(),
                "database",
                "relay",
                "database",
                "orders",
                "order.created",
            )
            .unwrap();
        })
        .await;
    let result = app
        .artisan([
            "queue:work",
            "database",
            "--queue=relay",
            "--once",
            "--force",
            "--json",
        ])
        .await;
    result.assert_successful();
    assert!(
        result.stdout.contains("processed") || result.stdout.contains("success"),
        "{}",
        result.stdout
    );
}

#[tokio::test]
async fn transaction_rollback_restart_and_duplicate_delivery() {
    let mut app = application();
    let file = app.root().join("relay.sqlite");
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let (db, queue, id) = app
        .app()
        .scope(async {
            let manager = queue::QueueFacade::manager().unwrap();
            let outbox = Outbox::register(
                &manager,
                "database",
                "relay",
                "database",
                "orders",
                "order.created",
            )
            .unwrap();
            let db = Db::connection(None).unwrap();
            let queue = manager.connection(None).unwrap();
            let mut tx = db.begin_transaction().await.unwrap();
            outbox.stage(&mut tx, 42).await.unwrap();
            assert_eq!(tx.table("jobs").count().await.unwrap(), 1);
            tx.rollback().await.unwrap();
            assert_eq!(queue.size(Some("relay")).await.unwrap(), 0);
            let mut tx = db.begin_transaction().await.unwrap();
            use outbox::Staged;
            let key = "tenant:1:order:43:created";
            assert!(matches!(
                outbox.stage_once(&mut tx, key, 43).await.unwrap(),
                Staged::New(_)
            ));
            tx.rollback().await.unwrap();
            assert_eq!(outbox.receipt(key, 43).await.unwrap(), None);
            let stage = || async {
                let mut tx = db.begin_transaction().await.unwrap();
                let result = outbox.stage_once(&mut tx, key, 43).await.unwrap();
                tx.commit().await.unwrap();
                result
            };
            let id = match tokio::join!(stage(), stage()) {
                (Staged::New(a), Staged::Existing(b)) | (Staged::Existing(b), Staged::New(a))
                    if a == b =>
                {
                    a
                }
                pair => panic!("重复提交未收敛到同一收据：{pair:?}"),
            };
            let mut tx = db.begin_transaction().await.unwrap();
            assert!(matches!(
                outbox.stage_once(&mut tx, key, 44).await,
                Err(queue::QueueError::OutboxKeyConflict)
            ));
            tx.commit().await.unwrap();
            assert_eq!(outbox.receipt(key, 43).await.unwrap(), Some(id));
            assert!(matches!(
                outbox.receipt(key, 44).await,
                Err(queue::QueueError::OutboxKeyConflict)
            ));
            let changed = Outbox::register(
                &manager,
                "database",
                "relay",
                "database",
                "other",
                "order.created",
            )
            .unwrap();
            assert!(matches!(
                changed.receipt(key, 43).await,
                Err(queue::QueueError::OutboxKeyConflict)
            ));
            let backlog = outbox.backlog().await.unwrap().unwrap();
            assert_eq!(backlog.pending, 1);
            assert!(backlog.oldest_pending.is_some());
            let replay = || outbox.replay_once(key, 43, "request-1", "operator", "reconcile");
            assert!(matches!(
                outbox
                    .replay_once(key, 44, "request-1", "operator", "reconcile")
                    .await,
                Err(queue::QueueError::OutboxKeyConflict)
            ));
            assert!(matches!(
                outbox
                    .replay_once("missing", 43, "request-1", "operator", "reconcile")
                    .await,
                Err(queue::QueueError::OutboxKeyConflict)
            ));
            match tokio::join!(replay(), replay()) {
                (Ok(Staged::New(a)), Ok(Staged::Existing(b)))
                | (Ok(Staged::Existing(a)), Ok(Staged::New(b))) => assert_eq!((a, b), (id, id)),
                pair => panic!("重放请求未按审计键去重：{pair:?}"),
            }
            assert!(matches!(
                outbox
                    .replay_once(key, 43, "request-1", "another", "reconcile")
                    .await,
                Err(queue::QueueError::OutboxKeyConflict)
            ));
            assert_eq!(db.table("queue_outbox_replays").count().await.unwrap(), 1);
            assert_eq!(queue.size(Some("relay")).await.unwrap(), 2);
            let mut first = queue.pop(Some("relay")).await.unwrap().unwrap();
            queue.push(first.payload(), Some("relay")).await.unwrap();
            first.release(std::time::Duration::ZERO).await.unwrap();
            (db, queue, id)
        })
        .await;
    for _ in 0..3 {
        assert!(
            std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--ignored", "--exact", "relay_worker"])
                .env("RELAY_DB", &file)
                .status()
                .unwrap()
                .success()
        );
    }
    assert_eq!(queue.size(Some("relay")).await.unwrap(), 0);
    assert_eq!(db.table("queue_outbox_receipts").count().await.unwrap(), 1);
    for expected in [true, false, false] {
        let mut job = queue.pop(Some("orders")).await.unwrap().unwrap();
        let message = job.payload();
        assert_eq!(message.uuid(), id.to_string());
        assert_eq!(message.data(), 43);
        if expected {
            let mut tx = db.begin_transaction().await.unwrap();
            assert!(outbox::claim(&mut tx, "orders", message).await.unwrap());
            tx.rollback().await.unwrap();
        }
        let mut tx = db.begin_transaction().await.unwrap();
        assert_eq!(
            outbox::claim(&mut tx, "orders", message).await.unwrap(),
            expected
        );
        tx.commit().await.unwrap();
        job.delete().await.unwrap();
    }
    assert_eq!(db.table("queue_inbox").count().await.unwrap(), 1);
    db.table("queue_inbox").delete().await.unwrap();
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_failed();
    db.table("queue_outbox_replays").delete().await.unwrap();
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_failed();
    db.table("queue_outbox_receipts").delete().await.unwrap();
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}
