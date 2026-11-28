use crate::localization::text;

use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io::Write,
    num::NonZeroU32,
    path::{Path, PathBuf},
};

use aws_lc_rs::{aead, pbkdf2};
use sqlx::{Connection, Row, SqliteConnection, sqlite::SqliteConnectOptions};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::{Error, PrivateKeySigner, alloy, invalid, vanity::Rule};

const VERSION: i64 = 1;
pub(crate) const BATCH_SIZE: i64 = 1 << 24;

pub(crate) struct Task {
    pub id: Uuid,
    pub rule: Rule,
    // SQLite 用 0 表示不限，保持既有任务表兼容。
    pub target: Option<i64>,
    pub cursor: i64,
    pub saved: i64,
    pub wrapping_key: Zeroizing<[u8; 32]>,
}

pub(crate) struct Store {
    path: PathBuf,
    db: SqliteConnection,
}

pub(crate) fn random<const N: usize>() -> Result<[u8; N], Error> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| Error::Crypto)?;
    Ok(bytes)
}

fn seed_key(password: &str, salt: &[u8]) -> Result<aead::LessSafeKey, Error> {
    let mut key = Zeroizing::new([0; 32]);
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        NonZeroU32::new(600_000).expect("正整数"),
        salt,
        password.as_bytes(),
        key.as_mut(),
    );
    let key = aead::UnboundKey::new(&aead::AES_256_GCM, key.as_ref()).map_err(|_| Error::Crypto)?;
    Ok(aead::LessSafeKey::new(key))
}

impl Store {
    pub async fn open(directory: &Path, create: bool) -> Result<Self, Error> {
        if create {
            let mut builder = fs::DirBuilder::new();
            builder.recursive(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            builder.create(directory)?;
        }
        let path = directory.join("vanity.sqlite");
        if !create && !path.is_file() {
            return Err(invalid(text("missing_database")));
        }
        let options = SqliteConnectOptions::new()
            .filename(&path)
            .create_if_missing(create)
            .synchronous(sqlx::sqlite::SqliteSynchronous::Full);
        let mut db = SqliteConnection::connect_with(&options).await?;
        if create {
            sqlx::raw_sql(
                "CREATE TABLE IF NOT EXISTS tasks (
                    id TEXT PRIMARY KEY, rule TEXT NOT NULL, version INTEGER NOT NULL,
                    target INTEGER NOT NULL, cursor INTEGER NOT NULL DEFAULT 0,
                    saved INTEGER NOT NULL DEFAULT 0, salt BLOB NOT NULL,
                    nonce BLOB NOT NULL, seed BLOB NOT NULL
                );
                CREATE TABLE IF NOT EXISTS batches (
                    task TEXT NOT NULL REFERENCES tasks(id), batch INTEGER NOT NULL,
                    nonce BLOB NOT NULL, seed BLOB NOT NULL, PRIMARY KEY (task, batch)
                );
                CREATE TABLE IF NOT EXISTS wallets (
                    task TEXT NOT NULL REFERENCES tasks(id), address TEXT NOT NULL,
                    keystore TEXT NOT NULL, PRIMARY KEY (task, address)
                );",
            )
            .execute(&mut db)
            .await?;
        }
        Ok(Self {
            path: directory.to_owned(),
            db,
        })
    }

    pub fn lock(&self, id: Uuid) -> Result<File, Error> {
        self.lock_file(&format!("{id}.lock"), text("task_busy"))
    }

    pub async fn lock_desktop(&mut self) -> Result<File, Error> {
        let lock = self.lock_file("desktop.lock", text("window_busy"))?;
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS desktop_task (
            slot INTEGER PRIMARY KEY CHECK (slot = 1),
            task TEXT NOT NULL REFERENCES tasks(id)
        )",
        )
        .execute(&mut self.db)
        .await?;
        Ok(lock)
    }

    fn lock_file(&self, name: &str, busy: String) -> Result<File, Error> {
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.path.join(name))?;
        match file.try_lock() {
            Ok(()) => Ok(file),
            Err(TryLockError::WouldBlock) => Err(invalid(busy)),
            Err(TryLockError::Error(error)) => Err(error.into()),
        }
    }

    pub async fn desktop_task(
        &mut self,
        rule: &Rule,
        target: Option<i64>,
    ) -> Result<Option<Uuid>, Error> {
        let row = sqlx::query("SELECT id, rule, target FROM tasks JOIN desktop_task ON tasks.id = desktop_task.task WHERE slot = 1")
            .fetch_optional(&mut self.db)
            .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let previous_rule: Rule = serde_json::from_str(row.try_get("rule")?)?;
        if row.try_get::<i64, _>("target")? != target.unwrap_or(0)
            || previous_rule.compile()? != rule.compile()?
        {
            return Ok(None);
        }
        let id: &str = row.try_get("id")?;
        id.parse()
            .map(Some)
            .map_err(|_| invalid(text("previous_id")))
    }

    pub async fn remember_desktop_task(&mut self, id: Uuid) -> Result<(), Error> {
        Self::save_desktop_task(&mut self.db, id).await
    }

    async fn save_desktop_task(db: &mut SqliteConnection, id: Uuid) -> Result<(), Error> {
        sqlx::query("INSERT INTO desktop_task (slot, task) VALUES (1, ?) ON CONFLICT(slot) DO UPDATE SET task = excluded.task")
            .bind(id.to_string())
            .execute(db)
            .await?;
        Ok(())
    }

    pub async fn create(
        &mut self,
        id: Uuid,
        rule: Rule,
        target: Option<i64>,
        password: &str,
        desktop: bool,
    ) -> Result<Task, Error> {
        let seed = Zeroizing::new(random::<32>()?);
        let salt = random::<32>()?;
        let nonce = random::<12>()?;
        let mut encrypted = Zeroizing::new(seed.to_vec());
        let tag = seed_key(password, &salt)?
            .seal_in_place_separate_tag(
                aead::Nonce::assume_unique_for_key(nonce),
                aead::Aad::from(id.as_bytes()),
                encrypted.as_mut(),
            )
            .map_err(|_| Error::Crypto)?;
        encrypted.extend_from_slice(tag.as_ref());
        let mut tx = self.db.begin().await?;
        sqlx::query("INSERT INTO tasks (id, rule, version, target, salt, nonce, seed) VALUES (?, ?, ?, ?, ?, ?, ?)")
            .bind(id.to_string()).bind(serde_json::to_string(&rule)?).bind(VERSION)
            .bind(target.unwrap_or(0)).bind(salt.as_slice()).bind(nonce.as_slice()).bind(&encrypted[..])
            .execute(&mut *tx).await?;
        if desktop {
            Self::save_desktop_task(&mut tx, id).await?;
        }
        tx.commit().await?;
        Ok(Task {
            id,
            rule,
            target,
            cursor: 0,
            saved: 0,
            wrapping_key: seed,
        })
    }

    pub async fn load(&mut self, id: Uuid, password: &str) -> Result<Task, Error> {
        let row = sqlx::query("SELECT * FROM tasks WHERE id = ?")
            .bind(id.to_string())
            .fetch_optional(&mut self.db)
            .await?
            .ok_or_else(|| invalid(text("missing_task")))?;
        if row.try_get::<i64, _>("version")? != VERSION {
            return Err(invalid(text("unsupported_version")));
        }
        let salt: Vec<u8> = row.try_get("salt")?;
        let nonce: Vec<u8> = row.try_get("nonce")?;
        let mut encrypted = Zeroizing::new(row.try_get::<Vec<u8>, _>("seed")?);
        let plain = seed_key(password, &salt)?
            .open_in_place(
                aead::Nonce::try_assume_unique_for_key(&nonce).map_err(|_| Error::Crypto)?,
                aead::Aad::from(id.as_bytes()),
                encrypted.as_mut(),
            )
            .map_err(|_| Error::Crypto)?;
        let seed = Zeroizing::new(<[u8; 32]>::try_from(&*plain).map_err(|_| Error::Crypto)?);
        Ok(Task {
            id,
            rule: serde_json::from_str(row.try_get("rule")?)?,
            target: std::num::NonZeroI64::new(row.try_get("target")?)
                .map(std::num::NonZeroI64::get),
            cursor: row.try_get("cursor")?,
            saved: row.try_get("saved")?,
            wrapping_key: seed,
        })
    }

    pub async fn batch_seed(
        &mut self,
        task: &Task,
        batch: i64,
    ) -> Result<Zeroizing<[u8; 32]>, Error> {
        let row = sqlx::query("SELECT nonce, seed FROM batches WHERE task = ? AND batch = ?")
            .bind(task.id.to_string())
            .bind(batch)
            .fetch_optional(&mut self.db)
            .await?;
        let key = aead::UnboundKey::new(&aead::AES_256_GCM, task.wrapping_key.as_ref())
            .map_err(|_| Error::Crypto)?;
        let key = aead::LessSafeKey::new(key);
        if let Some(row) = row {
            let nonce: Vec<u8> = row.try_get("nonce")?;
            let mut seed = Zeroizing::new(row.try_get::<Vec<u8>, _>("seed")?);
            let plain = key
                .open_in_place(
                    aead::Nonce::try_assume_unique_for_key(&nonce).map_err(|_| Error::Crypto)?,
                    aead::Aad::from(batch.to_be_bytes()),
                    seed.as_mut(),
                )
                .map_err(|_| Error::Crypto)?;
            return Ok(Zeroizing::new(
                <[u8; 32]>::try_from(&*plain).map_err(|_| Error::Crypto)?,
            ));
        }

        if task.cursor % BATCH_SIZE != 0 {
            return Err(invalid(text("missing_seed")));
        }

        let seed = Zeroizing::new(random::<32>()?);
        let nonce = random::<12>()?;
        let mut ciphertext = Zeroizing::new(seed.to_vec());
        let tag = key
            .seal_in_place_separate_tag(
                aead::Nonce::assume_unique_for_key(nonce),
                aead::Aad::from(batch.to_be_bytes()),
                ciphertext.as_mut(),
            )
            .map_err(|_| Error::Crypto)?;
        ciphertext.extend_from_slice(tag.as_ref());
        sqlx::query("INSERT INTO batches (task, batch, nonce, seed) VALUES (?, ?, ?, ?)")
            .bind(task.id.to_string())
            .bind(batch)
            .bind(nonce.as_slice())
            .bind(&ciphertext[..])
            .execute(&mut self.db)
            .await?;
        Ok(seed)
    }

    pub async fn checkpoint(
        &mut self,
        task: &mut Task,
        hits: Vec<(String, String)>,
    ) -> Result<Vec<String>, Error> {
        let mut tx = self.db.begin().await?;
        let mut saved = Vec::new();
        for (address, keystore) in hits {
            if task
                .target
                .is_some_and(|target| task.saved + saved.len() as i64 >= target)
            {
                break;
            }
            let added = sqlx::query("INSERT INTO wallets (task, address, keystore) VALUES (?, ?, ?) ON CONFLICT(task,address) DO NOTHING")
                .bind(task.id.to_string()).bind(&address).bind(keystore)
                .execute(&mut *tx).await?.rows_affected();
            if added == 1 {
                saved.push(address);
            }
        }
        sqlx::query("UPDATE tasks SET cursor = ?, saved = saved + ? WHERE id = ?")
            .bind(task.cursor)
            .bind(saved.len() as i64)
            .bind(task.id.to_string())
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM batches WHERE task = ? AND batch < ?")
            .bind(task.id.to_string())
            .bind(task.cursor / BATCH_SIZE)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        task.saved += saved.len() as i64;
        Ok(saved)
    }

    pub fn keystore(
        &self,
        signer: &PrivateKeySigner,
        password: &str,
    ) -> Result<(String, String), Error> {
        let dir = tempfile::tempdir_in(&self.path)?;
        let key = Zeroizing::new(signer.to_bytes().0);
        PrivateKeySigner::encrypt_keystore(
            dir.path(),
            &mut rand::rngs::OsRng,
            key.as_ref(),
            password,
            Some("wallet.json"),
        )
        .map_err(|_| Error::Crypto)?;
        let address = signer.address();
        let mut json: serde_json::Value =
            serde_json::from_slice(&fs::read(dir.path().join("wallet.json"))?)?;
        json["address"] = serde_json::Value::String(alloy::primitives::hex::encode(address));
        Ok((address.to_checksum(None), serde_json::to_string(&json)?))
    }

    pub async fn export(
        &mut self,
        id: Uuid,
        output: &Path,
        password: &str,
    ) -> Result<usize, Error> {
        let _lock = self.lock(id)?;
        self.export_locked(id, output, password).await
    }

    // 调用者在整个导出期间持有任务锁。
    pub(crate) async fn export_locked(
        &mut self,
        id: Uuid,
        output: &Path,
        password: &str,
    ) -> Result<usize, Error> {
        self.load(id, password).await?;
        let wallets = sqlx::query_as::<_, (String, String)>(
            "SELECT address, keystore FROM wallets WHERE task = ? ORDER BY address",
        )
        .bind(id.to_string())
        .fetch_all(&mut self.db)
        .await?;

        fs::create_dir_all(output)?;
        let keystore = tempfile::NamedTempFile::new_in(&self.path)?;
        let mut csv = tempfile::NamedTempFile::new_in(output)?;
        writeln!(csv, "address,private_key")?;
        for (address, encoded) in &wallets {
            let address: alloy::primitives::Address = address
                .parse()
                .map_err(|_| invalid(text("invalid_address")))?;
            fs::write(keystore.path(), encoded)?;
            let signer = PrivateKeySigner::decrypt_keystore(keystore.path(), password)
                .map_err(|_| Error::Crypto)?;
            if signer.address() != address {
                return Err(invalid(text("key_mismatch")));
            }
            let key = Zeroizing::new(signer.to_bytes().0);
            let hex = Zeroizing::new(alloy::primitives::hex::encode(key.as_ref()));
            writeln!(csv, "{},0x{}", address.to_checksum(None), hex.as_str())?;
        }
        csv.as_file().sync_all()?;
        csv.persist(output.join(format!("{id}.csv")))
            .map_err(|error| error.error)?;
        Ok(wallets.len())
    }
}
