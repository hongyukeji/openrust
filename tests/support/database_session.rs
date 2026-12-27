//! 为真实进程验收分配独立数据库。只接受本次夹具的 URL，不读取开发环境的数据库连接。
use super::service;
use acceptance::{Scratch, run, source};
use std::{env, fs, path::Path, process::Command};

pub fn isolated(test: &str, engine: &str, body: impl FnOnce()) {
    isolated_with_timeout(test, engine, 900, body);
}

pub fn isolated_with_timeout(test: &str, engine: &str, seconds: u64, body: impl FnOnce()) {
    assert!(matches!(engine, "mysql" | "postgres"));
    if env::var("DATABASE_SESSION_FIXTURE_CASE").as_deref() == Ok(test) {
        body();
        return;
    }
    let log = Scratch::new("fixture");
    let output = log.path().join("result");
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("py");
        c.arg("-3");
        c
    } else {
        Command::new("python3")
    };
    let status = run(
        cmd.current_dir(source())
            .args([
                "-B",
                &format!("scripts/fixtures/{engine}_acceptance.py"),
                "--",
            ])
            .arg(env::current_exe().unwrap())
            .args(["--exact", test, "--nocapture"])
            .env("DATABASE_SESSION_FIXTURE_CASE", test)
            .env("PYTHONIOENCODING", "utf-8")
            .stdout(fs::File::create_new(&output).unwrap()),
        seconds,
    );
    let result = fs::read_to_string(output).unwrap();
    print!("{result}");
    assert!(status.success() && result.contains("test result: ok. 1 passed; 0 failed; 0 ignored;"));
}

/// 资源生成器验收仅能创建预先定义的表结构。
pub enum GeneratorSchema {
    Preview,
    Articles,
    BulkArticles,
    CompositeKey,
    StringKey,
    ManualKey,
    Directory,
    ForeignKey { composite: bool },
    Search,
    DropUsers,
}

pub struct Database {
    pub driver: &'static str,
    database: String,
    external: Option<(String, String)>,
}
impl Database {
    pub fn new(driver: &'static str, root: &Path) -> Self {
        let (key, port, prefix) = match driver {
            "sqlite" => {
                let path = root.join("db.sqlite");
                fs::File::create_new(&path).unwrap();
                return Self {
                    driver,
                    database: path.to_str().unwrap().to_owned(),
                    external: None,
                };
            }
            "mysql" => ("MYSQL", 3306, "mysql://root:"),
            "pgsql" => ("POSTGRES", 5432, "postgresql://acceptance:"),
            _ => unreachable!(),
        };
        assert_eq!(env::var(format!("REQUIRE_{key}")).as_deref(), Ok("1"));
        let id = env::var(format!("ACCEPTANCE_{key}_CONTAINER")).unwrap();
        assert!(
            service::inspect(&id, "Config.Labels")["org.openrust.acceptance.run"]
                .as_str()
                .is_some_and(|s| !s.is_empty())
        );
        service::check_tmpfs(&id);
        let address = service::address(&id, port);
        let url = env::var(format!("TEST_{key}_URL")).unwrap();
        assert!(
            url.starts_with(prefix) && url.ends_with(&format!("@{address}/acceptance_fixture"))
        );
        Self {
            driver,
            database: "acceptance_fixture".into(),
            external: Some((id, url)),
        }
    }
    pub fn configure(&self, cmd: &mut Command) {
        cmd.env_remove("DATABASE_URL")
            .env_remove("DB_URL")
            .env("DB_CONNECTION", self.driver)
            .env("DB_DATABASE", &self.database);
        if let Some((_, url)) = &self.external {
            cmd.env("DB_URL", url);
        }
    }
    /// 单列只读查询，返回每一行的原始文本，供队列载荷与持久化状态核对。
    pub fn column(&self, sql: &str) -> Vec<String> {
        assert!(sql.starts_with("SELECT ") && !sql.contains(';'));
        let Some((id, _)) = &self.external else {
            let db = rusqlite::Connection::open_with_flags(
                &self.database,
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
            )
            .unwrap();
            return db
                .prepare(sql)
                .unwrap()
                .query_map([], |row| {
                    use rusqlite::types::ValueRef;
                    Ok(match row.get_ref(0)? {
                        ValueRef::Integer(i) => i.to_string(),
                        ValueRef::Text(s) => str::from_utf8(s).unwrap().to_owned(),
                        _ => panic!("预期文本或整数列"),
                    })
                })
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
        };
        self.execute_external(id, sql)
    }

    /// 只对本夹具分配的临时库注入故障，禁止多条语句和创建缺失文件。
    pub fn fixture_write(&self, sql: &str) {
        assert!(
            !sql.contains(';')
                && !sql.contains('\n')
                && ["INSERT INTO ", "UPDATE ", "DELETE FROM "]
                    .iter()
                    .any(|prefix| sql.starts_with(prefix)),
            "夹具只允许一条 DML 语句"
        );
        self.write(sql)
    }

    /// 在独占夹具中构造指定表结构或注入写入故障。
    pub fn fixture_schema(&self, sql: &str) {
        if matches!(
            sql,
            "CREATE TABLE article_index(article_id BIGINT PRIMARY KEY)"
                | "CREATE TABLE cms_test_receipts(entry_id BIGINT NOT NULL, revision BIGINT NOT NULL, PRIMARY KEY(entry_id,revision))"
                | "CREATE TABLE fixture_cleanup_entries (id INTEGER PRIMARY KEY, eligible INTEGER NOT NULL, deleted_at VARCHAR(40))"
                | "CREATE TABLE fixture_mass_entries (id INTEGER PRIMARY KEY, eligible INTEGER NOT NULL, kind INTEGER NOT NULL, visible INTEGER NOT NULL, deleted_at VARCHAR(40))"
                | "CREATE TABLE fixture_mass_first PARTITION OF fixture_mass_entries FOR VALUES FROM (MINVALUE) TO (6)"
                | "CREATE TABLE fixture_mass_second PARTITION OF fixture_mass_entries FOR VALUES FROM (6) TO (MAXVALUE)"
                | "CREATE TABLE fixture_mass_entries (id INTEGER PRIMARY KEY, eligible INTEGER NOT NULL, kind INTEGER NOT NULL, visible INTEGER NOT NULL, deleted_at VARCHAR(40)) PARTITION BY RANGE (id)"
                | "ALTER TABLE users ADD COLUMN username VARCHAR(64)"
                | "ALTER TABLE users ADD COLUMN phone VARCHAR(64)"
                | "CREATE UNIQUE INDEX users_username_index ON users (username)"
                | "CREATE UNIQUE INDEX users_phone_index ON users (phone)"
                | "CREATE UNIQUE INDEX tag_write_failure ON blog_article_tag (tag_id)"
                | "CREATE UNIQUE INDEX admin_test_position ON blog_references(article_id,position)"
                | "ALTER TABLE blog_article_revisions RENAME TO missing_revisions"
                | "ALTER TABLE missing_revisions RENAME TO blog_article_revisions"
                | "ALTER TABLE jobs RENAME TO missing_jobs"
                | "ALTER TABLE missing_jobs RENAME TO jobs"
                | "ALTER TABLE webhook_calls RENAME TO webhook_calls_unavailable"
                | "ALTER TABLE webhook_calls_unavailable RENAME TO webhook_calls"
        ) {
            return self.write(sql);
        }
        if self.driver == "sqlite" {
            assert!(
                matches!(
                    sql,
                    "ALTER TABLE moderation_account_rate_buckets RENAME TO moderation_rate_fixture_unavailable"
                        | "ALTER TABLE moderation_rate_fixture_unavailable RENAME TO moderation_account_rate_buckets"
                ) || (sql.starts_with("CREATE TRIGGER reject_")
                    && sql.ends_with("; END")
                    && sql.matches(';').count() == 1)
                    || (sql.starts_with("DROP TRIGGER reject_") && !sql.contains(';')),
                "只允许单个夹具触发器或指定的速率表更名"
            );
        } else {
            assert!(
                !sql.contains(';')
                    && [
                        "ALTER TABLE moderation_",
                        "CREATE TABLE moderation_",
                        "DROP TABLE moderation_"
                    ]
                    .iter()
                    .any(|prefix| sql.starts_with(prefix))
            );
        }
        self.write(sql)
    }
    pub fn generator_schema(&self, schema: GeneratorSchema) {
        use GeneratorSchema::*;
        let identity = match self.driver {
            "sqlite" => "INTEGER",
            "mysql" => "BIGINT AUTO_INCREMENT",
            "pgsql" => "BIGSERIAL",
            _ => unreachable!(),
        };
        match schema {
            BulkArticles => {
                self.write(&format!("CREATE TABLE articles(id {identity} PRIMARY KEY,title VARCHAR(100),content TEXT,status VARCHAR(20),author_id BIGINT)"));
                self.write("CREATE TABLE products(id INTEGER PRIMARY KEY,title TEXT,content TEXT)");
            }
            Articles => {
                assert_eq!(self.driver,"sqlite");
                self.write("CREATE TABLE articles (id INTEGER PRIMARY KEY, title VARCHAR(100) NOT NULL, content TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'draft', author_id INTEGER NOT NULL DEFAULT 1, api_key TEXT, internal TEXT, undeclared TEXT)");
                self.write("CREATE TABLE products (id INTEGER PRIMARY KEY, title VARCHAR(100), content TEXT)");
            }
            Preview => {
                let comment=if self.driver=="mysql"{" COMMENT '显示名称'"}else{""};
                self.write(&format!("CREATE TABLE users(id {identity} PRIMARY KEY, name VARCHAR(34){comment}, email VARCHAR(240) NOT NULL, password TEXT, remember_token TEXT)"));
                if self.driver=="pgsql"{self.write("COMMENT ON COLUMN users.name IS '显示名称'");}
            }
            CompositeKey => self.write(&format!("CREATE TABLE users (name VARCHAR(128), id {identity}, tenant INTEGER, PRIMARY KEY(id,tenant))")),
            StringKey => self.write("CREATE TABLE users (name VARCHAR(128), id VARCHAR(80) PRIMARY KEY)"),
            ManualKey => self.write("CREATE TABLE users (name VARCHAR(128), id BIGINT NOT NULL PRIMARY KEY)"),
            Directory => self.write("CREATE TABLE directory_entries (name VARCHAR(80), email VARCHAR(80), PRIMARY KEY(name,email), UNIQUE(email))"),
            ForeignKey { composite } => {
                let cols = if composite { "name,email" } else { "email" };
                self.write(&format!("CREATE TABLE users (id {identity} PRIMARY KEY, name VARCHAR(80), email VARCHAR(80), FOREIGN KEY ({cols}) REFERENCES directory_entries({cols}))"));
            }
            Search => self.write(&format!("CREATE TABLE users (id {identity} PRIMARY KEY, name VARCHAR(128), password TEXT)")),
            DropUsers => self.write("DROP TABLE users"),
        }
    }

    /// 在关联与子表完成后拒绝文章历史写入，验证整个事务回滚。
    pub fn reject_article_history(&self, active: bool) {
        match (self.driver,active){
            ("sqlite",true)=>self.write("CREATE TRIGGER reject_history BEFORE INSERT ON blog_article_revisions BEGIN SELECT RAISE(ABORT, 'fixture'); END"),
            ("mysql",true)=>self.write("CREATE TRIGGER reject_history BEFORE INSERT ON blog_article_revisions FOR EACH ROW SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT='fixture'"),
            ("pgsql",true)=>{
                self.write("CREATE FUNCTION history_failure() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'fixture'; END; $$");
                self.write("CREATE TRIGGER reject_history BEFORE INSERT ON blog_article_revisions FOR EACH ROW EXECUTE FUNCTION history_failure()");
            }
            ("pgsql",false)=>{
                self.write("DROP TRIGGER reject_history ON blog_article_revisions");
                self.write("DROP FUNCTION history_failure()");
            }
            ("mysql"|"sqlite",false)=>self.write("DROP TRIGGER reject_history"),
            _=>unreachable!()
        }
    }
    /// 只在临时库模拟独立模块的外键引用。
    pub fn article_reference(&self, active: bool) {
        if active {
            let ty = if self.driver == "mysql" {
                "BIGINT UNSIGNED"
            } else {
                "BIGINT"
            };
            self.write(&format!("CREATE TABLE external_links (article_id {ty} NOT NULL, FOREIGN KEY (article_id) REFERENCES blog_articles(id))"));
        } else {
            self.write("DROP TABLE external_links");
        }
    }

    /// 在本夹具的 users 写入点制造失败，验证重置令牌和密码处于同一事务。
    pub fn reject_password_updates(&self, active: bool) {
        match (self.driver, active) {
            ("sqlite", true) => self.write("CREATE TRIGGER reject_reset BEFORE UPDATE OF password ON users BEGIN SELECT RAISE(ABORT, 'fixture'); END"),
            ("mysql", true) => self.write("CREATE TRIGGER reject_reset BEFORE UPDATE ON users FOR EACH ROW SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT='fixture'"),
            ("pgsql", true) => {
                self.write("CREATE FUNCTION reset_failure() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'fixture'; END; $$");
                self.write("CREATE TRIGGER reject_reset BEFORE UPDATE OF password ON users FOR EACH ROW EXECUTE FUNCTION reset_failure()");
            }
            ("pgsql", false) => {
                self.write("DROP TRIGGER reject_reset ON users");
                self.write("DROP FUNCTION reset_failure()");
            }
            ("sqlite" | "mysql", false) => self.write("DROP TRIGGER reject_reset"),
            _ => unreachable!()
        }
    }

    fn write(&self, sql: &str) {
        if let Some((id, _)) = &self.external {
            self.execute_external(id, sql);
        } else {
            let conn = rusqlite::Connection::open_with_flags(
                &self.database,
                rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE,
            )
            .unwrap();
            conn.execute(sql, []).unwrap();
        }
    }

    // 临时库的 URL、映射端口、容器标签和 tmpfs 已在 new 中核对。
    fn client(&self, executable: std::ffi::OsString, sql: &str) -> Vec<String> {
        let (_, url) = self.external.as_ref().unwrap();
        let (_, target) = url.split_once("://").unwrap();
        let (credentials, destination) = target.split_once('@').unwrap();
        let (user, password) = credentials.split_once(':').unwrap();
        let (socket, db) = destination.split_once('/').unwrap();
        let addr: std::net::SocketAddr = socket.parse().unwrap();
        assert!(addr.ip().is_loopback() && addr.port() != 0 && db == "acceptance_fixture");
        let mut cmd = Command::new(fs::canonicalize(executable).unwrap());
        let host = addr.ip().to_string();
        let port = addr.port().to_string();
        if self.driver == "pgsql" {
            cmd.env("PGPASSWORD", password)
                .env("PGSSLMODE", "prefer")
                .args([
                    "-X",
                    "--no-password",
                    "-A",
                    "-t",
                    "-F",
                    "\t",
                    "-h",
                    &host,
                    "-p",
                    &port,
                    "-U",
                    user,
                    "-d",
                    db,
                    "-c",
                    sql,
                ]);
        } else {
            cmd.env("MYSQL_PWD", password).args([
                "--no-defaults",
                "--protocol=TCP",
                "--host",
                &host,
                "--port",
                &port,
                "--user",
                user,
                "--database",
                db,
                "--default-character-set=utf8mb4",
                "--batch",
                "--raw",
                "--skip-column-names",
                "--execute",
                sql,
            ]);
        }
        let tmp = Scratch::new("db-client");
        let out = tmp.path().join("output");
        assert!(run(cmd.stdout(fs::File::create_new(&out).unwrap()), 10).success());
        fs::read_to_string(out)
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// 交叉核对同一快照的多列值，不对正文做分隔符拆分。只允许受控的纯文本检查。
    pub fn text_rows(&self, sql: &str) -> Vec<String> {
        assert!(sql.starts_with("SELECT ") && !sql.contains(';'));
        if let Some((id, _)) = &self.external {
            return self.execute_delimited(id, sql, true);
        }
        let db = rusqlite::Connection::open_with_flags(
            &self.database,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap();
        let mut statement = db.prepare(sql).unwrap();
        let cols = statement.column_count();
        statement
            .query_map([], |row| {
                use rusqlite::types::ValueRef;
                let mut fields = Vec::with_capacity(cols);
                for i in 0..cols {
                    fields.push(match row.get_ref(i)? {
                        ValueRef::Integer(value) => value.to_string(),
                        ValueRef::Text(value) => str::from_utf8(value).unwrap().to_owned(),
                        ValueRef::Null => String::new(),
                        other => panic!("请先在 SQL 中显式转换字段 {other:?}"),
                    });
                }
                Ok(fields.join("\t"))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    }

    fn execute_external(&self, id: &str, sql: &str) -> Vec<String> {
        self.execute_delimited(id, sql, false)
    }

    fn execute_delimited(&self, id: &str, sql: &str, tabs: bool) -> Vec<String> {
        let key = if self.driver == "pgsql" {
            "TEST_ACCEPTANCE_PSQL"
        } else {
            "TEST_ACCEPTANCE_MYSQL"
        };
        if let Some(path) = env::var_os(key) {
            return self.client(path, sql);
        }
        let script = if self.driver == "pgsql" && tabs {
            r#"PGPASSWORD="$POSTGRES_PASSWORD" psql -h 127.0.0.1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -At -F "$(printf '\t')" -c "$1""#
        } else if self.driver == "pgsql" {
            r#"PGPASSWORD="$POSTGRES_PASSWORD" psql -h 127.0.0.1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -At -c "$1""#
        } else {
            r#"MYSQL_PWD="$MYSQL_ROOT_PASSWORD" mysql -uroot --default-character-set=utf8mb4 --batch --raw --skip-column-names "$MYSQL_DATABASE" -e "$1""#
        };
        let tmp = Scratch::new("db-column");
        let out = tmp.path().join("output");
        assert!(
            run(
                Command::new("docker")
                    .args(["exec", id, "sh", "-ec", script, "sh", sql])
                    .stdout(fs::File::create_new(&out).unwrap()),
                45
            )
            .success()
        );
        fs::read_to_string(out)
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

#[test]
#[should_panic(expected = "夹具只允许一条 DML 语句")]
fn rejects_multiple_fixture_statements_before_execution() {
    let scratch = Scratch::new("write-guard");
    let db = Database::new("sqlite", scratch.path());
    db.fixture_write("DELETE FROM jobs; DELETE FROM failed_jobs");
}

#[test]
#[should_panic(expected = "只允许单个夹具触发器或指定的速率表更名")]
fn rejects_unrelated_schema_changes() {
    let scratch = Scratch::new("schema-guard");
    let db = Database::new("sqlite", scratch.path());
    db.fixture_schema("DROP TABLE unrelated");
}
