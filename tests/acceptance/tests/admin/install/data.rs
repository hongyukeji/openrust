//! 使用隔离数据库记录宿主迁移、权限和消息状态。SQL 值均通过 SQLite 参数绑定。
use super::*;
use rusqlite::{
    Connection, params_from_iter,
    types::{Value as Param, ValueRef},
};
fn params(values: &Value) -> Vec<Param> {
    values
        .as_array()
        .unwrap()
        .iter()
        .map(|v| match v {
            Value::Number(n) => Param::Integer(n.as_i64().unwrap()),
            Value::String(s) => Param::Text(s.to_owned()),
            Value::Bool(b) => Param::Integer(i64::from(*b)),
            Null => Param::Null,
            _ => panic!("仅接受 SQLite 标量参数"),
        })
        .collect()
}
impl Host {
    pub(super) fn db(&self) -> Connection {
        Connection::open(&self.db).unwrap()
    }
    pub(super) fn change(&self, sql: &str, rows: &Value) -> i64 {
        let mut db = self.db();
        let tx = db.transaction().unwrap();
        for values in rows.as_array().unwrap() {
            tx.execute(sql, params_from_iter(params(values))).unwrap();
        }
        tx.commit().unwrap();
        db.last_insert_rowid()
    }
    pub(super) fn query(&self, sql: &str, values: &Value) -> Value {
        Self::select(&self.db(), sql, values)
    }
    fn select(db: &Connection, sql: &str, values: &Value) -> Value {
        let mut stmt = db.prepare(sql).unwrap();
        assert!(stmt.readonly());
        let n = stmt.column_count();
        let rows = stmt
            .query_map(params_from_iter(params(values)), |row| {
                Ok(Value::Array(
                    (0..n)
                        .map(|i| match row.get_ref(i).unwrap() {
                            ValueRef::Integer(i) => json!(i),
                            ValueRef::Real(r) => json!(r),
                            ValueRef::Text(t) => json!(std::str::from_utf8(t).unwrap()),
                            ValueRef::Null => Null,
                            ValueRef::Blob(_) => panic!("二进制列需要显式转换"),
                        })
                        .collect(),
                ))
            })
            .unwrap();
        Value::Array(rows.collect::<Result<_, _>>().unwrap())
    }
    pub(super) fn rows(&self, sql: &str) -> Value {
        self.query(sql, &json!([]))
    }
    pub(super) fn sql(&self, sql: &str) {
        self.db().execute_batch(sql).unwrap()
    }
    fn legacy(&self) {
        let legacy = self.root.join("legacy-organization.sqlite");
        let legacy_cache = self.root.join("legacy-config.json");
        let path = legacy.to_str().unwrap();
        self.db().execute("VACUUM INTO ?1", [path]).unwrap();
        let old = Connection::open(&legacy).unwrap();
        old.execute("INSERT INTO notifications(id,type,notifiable_type,notifiable_id,data) VALUES ('00000000-0000-4000-8000-000000000001','host','users',1,'{}')",[]).unwrap();
        let steps:i64=old.query_row("SELECT COUNT(*) FROM migrations WHERE id >= (SELECT id FROM migrations WHERE migration='2026_12_19_000018_default_admin_organization')",[],|r|r.get(0)).unwrap();
        assert!(steps >= 2);
        let upgrade = |args: &[&str]| {
            assert!(
                run(
                    self.command()
                        .env("DB_DATABASE", path)
                        .env("APP_CONFIG_CACHE", &legacy_cache)
                        .arg("artisan")
                        .args(args)
                        .arg("--force"),
                    30
                )
                .success()
            )
        };
        upgrade(&["migrate:rollback", &format!("--step={steps}")]);
        let count = |q: &str| old.query_row(q, [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!(
            count(
                "SELECT COUNT(*) FROM pragma_table_info('admin_organizations') WHERE name='leader_id'"
            ),
            0
        );
        assert_eq!(
            count("SELECT COUNT(*) FROM pragma_table_info('admin_roles') WHERE name='code'"),
            0
        );
        old.execute_batch(
            "BEGIN;
    INSERT INTO admin_roles(name) VALUES ('Legacy');
    INSERT INTO admin_role_permissions(role_id,ability) VALUES(1,'admin.access');
    INSERT INTO admin_departments(name) VALUES ('Support'),('Review');
    INSERT INTO admin_positions(name) VALUES ('Assistant');
    INSERT INTO admin_assignments VALUES (2,1,1),(2,2,1);
    COMMIT;",
        )
        .unwrap();
        upgrade(&["migrate"]);
        upgrade(&["migrate"]);
        let expect = |sql: &str, expected: Value| {
            assert_eq!(Self::select(&old, sql, &json!([])), expected, "{sql}")
        };
        expect("SELECT type FROM notifications", json!([["host"]]));
        expect(
            "SELECT name,code,description,ability FROM admin_roles JOIN admin_role_permissions ON role_id=id",
            json!([["Legacy", null, "", "admin.access"]]),
        );
        expect(
            "SELECT DISTINCT leader_id FROM admin_organizations",
            json!([[0]]),
        );
        assert_eq!(
            count("SELECT COUNT(*) FROM admin_organizations WHERE is_default=1"),
            1
        );
        let seeded = count("SELECT id FROM admin_organizations WHERE is_default=1");
        assert_ne!(seeded, 1);
        expect(
            "SELECT DISTINCT organization_id FROM admin_departments",
            json!([[seeded]]),
        );
        expect(
            "SELECT shared_organization_id FROM admin_positions",
            json!([[seeded]]),
        );
        expect(
            "SELECT user_id,department_id,position_id,is_primary FROM admin_assignments ORDER BY department_id",
            json!([[2, 1, 1, null], [2, 2, 1, null]]),
        );
    }
    fn retry(&self) {
        let worker = [
            "queue:work",
            "database",
            "--queue=admin-inbox",
            "--once",
            "--tries=2",
            "--backoff=0",
        ];
        self.cli(&["fixture:notify"]);
        assert_eq!(
            self.rows("SELECT queue, attempts FROM jobs"),
            json!([["admin-inbox", 0]])
        );
        self.sql("CREATE TRIGGER unavailable BEFORE INSERT ON notifications BEGIN SELECT RAISE(ABORT, 'retry'); END");
        self.cli(&worker);
        assert_eq!(self.rows("SELECT attempts FROM jobs"), json!([[1]]));
        assert_eq!(
            self.rows("SELECT COUNT(*) FROM notifications"),
            json!([[0]])
        );
        self.sql("DROP TRIGGER unavailable");
        self.cli(&worker);
        for table in ["jobs", "failed_jobs"] {
            assert_eq!(
                self.rows(&format!("SELECT COUNT(*) FROM {table}")),
                json!([[0]])
            );
        }
        assert_eq!(
            self.rows("SELECT notifiable_type,notifiable_id FROM notifications"),
            json!([["openrust.admin", 1]])
        );
    }
    pub(super) fn install(&self) {
        if self.mode.page {
            self.cli(&["config:cache"]);
        }
        self.cli(&["migrate", "--force"]);
        if self.mode.api {
            self.legacy();
        }
        if self.mode.interactive {
            #[cfg(unix)]
            operator::dialogue(
                self.command(),
                ["admin:user", "--create"],
                &[
                    ("姓名", "Fixture"),
                    ("邮箱", "admin@example.test"),
                    ("密码", "Six!42"),
                    ("确认密码", "Six!42"),
                    ("创建用户", "yes"),
                ],
                "授予后台管理角色",
                true,
                || {},
            );
            #[cfg(not(unix))]
            panic!("此用例需要 POSIX 伪终端");
        } else {
            self.sql(site::ACCOUNT);
        }
        self.sql("INSERT INTO users(name,email,password) SELECT 'Reader','reader@example.test',password FROM users WHERE id=1");
        if !self.mode.interactive {
            self.cli(&["admin:user", "1"]);
        }
        if self.mode.inbox {
            self.retry();
        }
    }
}
