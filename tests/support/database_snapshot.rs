//! 使用数据库原生工具备份和恢复本次独占验收库。
use crate::db::Database;
use acceptance::run;
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::File,
    io::{self, Read, Seek},
    path::{Path, PathBuf},
    process::Command,
};

pub(crate) struct Snapshot<'a> {
    database: &'a Database,
    pub(crate) path: PathBuf,
    checksum: [u8; 32],
}

impl<'a> Snapshot<'a> {
    pub(crate) fn capture(database: &'a Database, sqlite_file: &Path, path: PathBuf) -> Self {
        match database.driver {
            "sqlite" => {
                rusqlite::Connection::open_with_flags(
                    sqlite_file,
                    rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
                )
                .unwrap()
                .execute("VACUUM INTO ?1", [path.to_str().unwrap()])
                .unwrap();
            }
            driver => {
                let (engine, backup) = match driver {
                    "mysql" => (
                        "MYSQL",
                        r#"export MYSQL_PWD="$MYSQL_ROOT_PASSWORD"
exec mysqldump -uroot --single-transaction --quick --no-tablespaces --hex-blob --set-gtid-purged=OFF --skip-add-drop-table "$MYSQL_DATABASE""#,
                    ),
                    "pgsql" => (
                        "POSTGRES",
                        r#"export PGPASSWORD="$POSTGRES_PASSWORD"
exec pg_dump -h 127.0.0.1 -U "$POSTGRES_USER" -Fc "$POSTGRES_DB""#,
                    ),
                    _ => unreachable!(),
                };
                assert!(
                    run(
                        docker(engine, backup).stdout(File::create_new(&path).unwrap()),
                        60
                    )
                    .success()
                );
            }
        }
        let mut file = File::open(&path).unwrap();
        assert!(file.metadata().unwrap().len() > 0);
        let checksum = checksum(&mut file).unwrap();
        Self {
            database,
            path,
            checksum,
        }
    }

    fn verified(&self, source: &Path) -> io::Result<File> {
        let mut file = File::open(source)?;
        if checksum(&mut file)? != self.checksum {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "数据库快照摘要不匹配",
            ));
        }
        file.rewind()?;
        Ok(file)
    }

    /// 只恢复到新建隔离目标。校验快照之前不连接目标，也不初始化任何文件。
    pub(crate) fn restore(
        &self,
        source: &Path,
        target: &Path,
        app: &mut Command,
        tables: &[&str],
    ) -> io::Result<()> {
        let mut snapshot = self.verified(source)?;
        if self.database.driver == "sqlite" {
            let db = target.join("restored.sqlite");
            io::copy(&mut snapshot, &mut File::create_new(&db)?)?;
            let restored = rusqlite::Connection::open(&db).unwrap();
            assert_eq!(
                restored
                    .query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))
                    .unwrap(),
                "ok"
            );
            assert!(
                !restored
                    .prepare("PRAGMA foreign_key_check")
                    .unwrap()
                    .exists([])
                    .unwrap()
            );
            for &table in tables {
                let query = count(table);
                let size: i64 = restored.query_row(&query, [], |row| row.get(0)).unwrap();
                assert_eq!(self.database.column(&query), [size.to_string()], "{table}");
            }
            app.env("DB_CONNECTION", "sqlite").env("DB_DATABASE", db);
            return Ok(());
        }

        // 目标名来自固定夹具目录。即使参数来自隔离源码，也仅允许创建新数据库。
        let name = target.file_name().and_then(|name| name.to_str()).unwrap();
        assert!(
            name.starts_with("restore_")
                && name.len() <= 48
                && name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
        );
        let (engine, restore, query) = match self.database.driver {
            "mysql" => (
                "MYSQL",
                r#"export MYSQL_PWD="$MYSQL_ROOT_PASSWORD"
mysql -uroot -e "CREATE DATABASE $1"
exec mysql -uroot --default-character-set=utf8mb4 "$1""#,
                r#"MYSQL_PWD="$MYSQL_ROOT_PASSWORD" exec mysql -uroot --batch --skip-column-names "$1" -e "$2""#,
            ),
            "pgsql" => (
                "POSTGRES",
                r#"export PGPASSWORD="$POSTGRES_PASSWORD"
createdb -h 127.0.0.1 -U "$POSTGRES_USER" -- "$1"
exec pg_restore -h 127.0.0.1 -U "$POSTGRES_USER" -d "$1" --no-owner --no-privileges --single-transaction"#,
                r#"PGPASSWORD="$POSTGRES_PASSWORD" exec psql -h 127.0.0.1 -U "$POSTGRES_USER" -d "$1" -Atc "$2""#,
            ),
            _ => unreachable!(),
        };
        assert!(
            docker(engine, restore)
                .args(["sh", name])
                .stdin(snapshot)
                .status()?
                .success()
        );
        for &table in tables {
            let sql = count(table);
            let output = docker(engine, query).args(["sh", name, &sql]).output()?;
            assert!(
                output.status.success(),
                "还原后无法查询 {table}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert_eq!(
                self.database.column(&sql),
                [String::from_utf8(output.stdout).unwrap().trim()],
                "{table}"
            );
        }
        let url = env::var(format!("TEST_{engine}_URL")).unwrap();
        let prefix = url.strip_suffix("/acceptance_fixture").unwrap();
        app.env("DB_CONNECTION", self.database.driver)
            .env("DB_DATABASE", name)
            .env("DB_URL", format!("{prefix}/{name}"));
        Ok(())
    }
}

fn docker(engine: &str, script: &str) -> Command {
    // Database::new 已核对 Docker tmpfs、验收标签、URL 和同一容器的映射端口。
    let container = env::var(format!("ACCEPTANCE_{engine}_CONTAINER")).unwrap();
    let mut command = Command::new("docker");
    command.args(["exec", "-i", &container, "sh", "-ec", script]);
    command
}

fn checksum(file: &mut File) -> io::Result<[u8; 32]> {
    let mut digest = Sha256::new();
    let mut buf = [0; 16 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            return Ok(digest.finalize().into());
        }
        digest.update(&buf[..n]);
    }
}

fn count(table: &str) -> String {
    assert!(!table.is_empty() && table.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'));
    format!("SELECT COUNT(*) FROM {table}")
}
