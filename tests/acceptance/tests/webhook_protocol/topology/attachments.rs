use super::*;
use sha2::{Digest, Sha256};
const SCOPE: &str = "webhook-acceptance";
fn key(id: &str) -> String {
    assert_eq!(Uuid::parse_str(id).unwrap().to_string(), id);
    format!(
        "/webhook-client/{}/{id}.multipart",
        hex::encode(Sha256::digest(SCOPE))
    )
}
fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let item = entry.unwrap();
        if item.file_type().unwrap().is_dir() {
            files(&item.path(), out);
        } else if item.path().extension().is_some_and(|s| s == "multipart") {
            out.push(item.path());
        }
    }
}
impl Site<'_> {
    fn attach(&self, status: u16, body: &[u8]) -> usize {
        self.send(
            "package/attachment-disk",
            body,
            status,
            "multipart/form-data; boundary=disk",
            &[],
        )
        .0
    }
    fn staging_cleanup(&self) {
        self.write("UPDATE webhook_attachment_staging SET created_at=1");
        let out = self.artisan(
            1,
            &[
                "webhook-client:prune",
                "--attachment-staging",
                &format!("--scope={SCOPE}"),
            ],
        );
        assert!(out.contains("0 个待重试"), "{out}");
        assert_eq!(
            self.sql("SELECT COUNT(*) FROM webhook_attachment_staging"),
            "0"
        );
    }
    pub(super) fn attachments(&mut self) {
        if let Some(bucket) = self.bucket {
            self.start(0, &[("FIXTURE_ATOMIC_CRASH", "after-enqueue")]);
            assert_eq!(self.attach(502, ATTACHMENT), 0);
            assert_eq!(self.processes[0].take().unwrap().wait(10), 78);
            assert_eq!(
                self.sql("SELECT COUNT(*) FROM webhook_calls WHERE name='attachment-disk'"),
                "0"
            );
            assert_eq!(self.jobs("database", "webhook-receipts"), 0);
            let orphan = key(&self.sql("SELECT id FROM webhook_attachment_staging"));
            assert_eq!(bucket.request(&orphan, None, true, 200), ATTACHMENT);
            self.staging_cleanup();
            bucket.request(&orphan, None, true, 404);
            self.router.reset();
        }
        self.start(0, &[("FIXTURE_CRASH_AFTER_DURABLE_COMMIT", "1")]);
        if self.count == 2 {
            self.start(1, &[]);
        }
        assert_eq!(self.attach(200, ATTACHMENT), 0);
        let id = self.receipt("attachment-disk", None);
        if self.count == 2 {
            assert_eq!(self.attach(200, ATTACHMENT), 1);
            assert_eq!(self.receipt("attachment-disk", None), id);
        }
        assert_eq!(self.jobs("database", "webhook-receipts"), 1);
        let mut stored = Vec::new();
        let disk = self.root.path().join("shared-private");
        files(&disk, &mut stored);
        let mut retry = ATTACHMENT.to_vec();
        let pos = retry.windows(6).position(|s| s == b"stored").unwrap();
        retry.splice(pos..pos + 6, b"offline".iter().copied());
        let path = key(&id);
        if let Some(bucket) = self.bucket {
            assert_eq!(bucket.request(&path, None, true, 200), ATTACHMENT);
            bucket.request(&path, None, false, 403);
            let meta = self.sql(&format!(
                "SELECT attachment_reference FROM webhook_calls WHERE id='{id}'"
            ));
            assert_eq!(
                serde_json::from_str::<Value>(&meta).unwrap(),
                json!({"disk":"s3","length":ATTACHMENT.len(),"digest":hex::encode(Sha256::digest(ATTACHMENT))})
            );
            assert_eq!(
                self.sql(&format!(
                    "SELECT length(raw_body) FROM webhook_calls WHERE id='{id}'"
                )),
                "0"
            );
            let denied = || {
                let result = self.nodes[1].run(
                    &mut self.command(1),
                    &["webhooks:record", &id, SCOPE],
                    false,
                );
                assert!(!result.contains("sample.bin"));
            };
            let mut altered = ATTACHMENT.to_vec();
            altered[0] = b'!';
            bucket.put(&path, &altered);
            denied();
            bucket.put(&path, ATTACHMENT);
            let storage = self.storage_gate.as_ref().unwrap();
            storage.cut();
            denied();
            let mut nodes = self.parallel(|_| self.attach(500, &retry));
            nodes.sort();
            assert_eq!(nodes, [0, 1]);
            assert_eq!(self.receipt("attachment-disk", None), id);
            assert_eq!(self.jobs("database", "webhook-receipts"), 1);
            assert_eq!(
                self.sql("SELECT COUNT(*) FROM webhook_attachment_staging"),
                "2"
            );
            storage.restore();
            self.staging_cleanup();
        } else {
            assert_eq!(stored.len(), 1);
            assert_eq!(fs::read(&stored[0]).unwrap(), ATTACHMENT);
        }
        let marker = self
            .nodes
            .last()
            .unwrap()
            .root
            .path()
            .join("attachment.json");
        self.work(
            self.count - 1,
            "webhook-receipts",
            "database",
            Some(&marker),
        );
        let record = read_json(&marker);
        assert_eq!(record["id"], id);
        assert_eq!(record["body"], json!(ATTACHMENT));
        assert_eq!(
            record["attachments"]["files"]["0"]["bytes"],
            json!(b"\x00\xffsample")
        );
        assert_eq!(self.jobs("database", "webhook-receipts"), 0);
        if let Some(bucket) = self.bucket {
            self.write(&format!(
                "UPDATE webhook_calls SET created_at=1,processed_at=1 WHERE id='{id}'"
            ));
            assert!(
                self.artisan(0, &["webhook-client:prune", &format!("--scope={SCOPE}")])
                    .contains("已清理 1 条")
            );
            assert_eq!(
                self.sql(&format!(
                    "SELECT COUNT(*) FROM webhook_calls WHERE id='{id}'"
                )),
                "0"
            );
            assert_eq!(bucket.request(&path, None, true, 200), ATTACHMENT);
            self.staging_cleanup();
            bucket.request(&path, None, true, 404);
            for i in 0..2 {
                assert_eq!(self.attach(200, &retry), i);
            }
            let again = self.receipt("attachment-disk", None);
            assert_ne!(id, again);
            assert_eq!(self.jobs("database", "webhook-receipts"), 1);
            assert_eq!(bucket.request(&key(&again), None, true, 200), retry);
            let retry_marker = marker.with_file_name("attachment-retry.json");
            self.work(1, "webhook-receipts", "database", Some(&retry_marker));
            let record = read_json(&retry_marker);
            assert_eq!(record["id"], again);
            assert_eq!(record["body"], json!(retry));
            files(&disk, &mut stored);
            assert!(stored.is_empty());
            println!("私有对象跨节点读取、断连、篡改、补偿和到期删除通过");
        }
    }
}
