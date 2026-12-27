use std::{
    fs::{self, File, OpenOptions},
    io,
    path::{Path, PathBuf},
};

use openrust::console::ConsoleError;
use tempfile::TempDir;
use toml_edit::{DocumentMut, Item, Value};

pub(super) struct Workspace {
    pub(super) root: PathBuf,
    pub(super) config: PathBuf,
    pub(super) seeded_lockfile: Option<PathBuf>,
    _session: Option<TempDir>,
    _history_lock: Option<File>,
}

impl Workspace {
    pub(super) fn prepared(root: PathBuf) -> Result<Self, ConsoleError> {
        let config = root.join("config");
        if !root.join("Cargo.toml").is_file() || !root.join("eval").is_dir() || !config.is_dir() {
            return Err(ConsoleError::new(format!(
                "求值工作区缺少 Cargo.toml、eval 或 config：{}",
                root.display()
            )));
        }
        Ok(Self {
            root,
            config,
            seeded_lockfile: None,
            _session: None,
            _history_lock: None,
        })
    }

    pub(super) fn generate(app: &Path, config: PathBuf) -> Result<Self, ConsoleError> {
        let manifest = app.join("Cargo.toml");
        let source = fs::read_to_string(&manifest).map_err(|error| file_error(&manifest, error))?;
        let mut source: DocumentMut = source
            .parse()
            .map_err(|error| file_error(&manifest, error))?;
        let mut generated = r#"[workspace]
resolver = "3"
members = ["eval"]
"#
        .parse::<DocumentMut>()
        .expect("内置求值工作区清单");
        if let Some(mut patch) = source.remove("patch") {
            rebase_patches(&mut patch, app)?;
            generated.insert("patch", patch);
        }

        fs::create_dir_all(&config).map_err(|error| file_error(&config, error))?;
        let lock_path = config.join("session.lock");
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&lock_path)
            .map_err(|error| file_error(&lock_path, error))?;
        lock.try_lock()
            .map_err(|error| file_error(&lock_path, error))?;

        let sessions = app.join("target/tmp/tinker");
        fs::create_dir_all(&sessions).map_err(|error| file_error(&sessions, error))?;
        let session = TempDir::new_in(&sessions).map_err(|error| file_error(&sessions, error))?;
        let root = session.path().to_owned();
        let evaluation = root.join("eval");
        fs::create_dir(&evaluation).map_err(|error| file_error(&evaluation, error))?;
        let output = root.join("Cargo.toml");
        fs::write(&output, generated.to_string()).map_err(|error| file_error(&output, error))?;
        let app_lock = app.join("Cargo.lock");
        let session_lockfile = root.join("Cargo.lock");
        let seeded_lockfile = match fs::copy(&app_lock, &session_lockfile) {
            Ok(_) => Some(session_lockfile),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(file_error(&app_lock, error)),
        };

        Ok(Self {
            root,
            config,
            seeded_lockfile,
            _session: Some(session),
            _history_lock: Some(lock),
        })
    }
}

fn rebase_patches(patch: &mut Item, app: &Path) -> Result<(), ConsoleError> {
    let Some(registries) = patch.as_table_like_mut() else {
        return Ok(());
    };
    for (_, registry) in registries.iter_mut() {
        let Some(crates) = registry.as_table_like_mut() else {
            continue;
        };
        for (_, dependency) in crates.iter_mut() {
            let Some(path) = dependency
                .as_table_like_mut()
                .and_then(|entry| entry.get_mut("path"))
                .and_then(Item::as_value_mut)
            else {
                continue;
            };
            if let Some(relative) = path.as_str() {
                let absolute = app.join(relative);
                let text = absolute.to_str().ok_or_else(|| {
                    ConsoleError::new(format!(
                        "Cargo 补丁路径不是有效 UTF-8：{}",
                        absolute.display()
                    ))
                })?;
                *path = Value::from(text);
            }
        }
    }
    Ok(())
}

fn file_error(path: &Path, error: impl std::fmt::Display) -> ConsoleError {
    ConsoleError::new(format!("{}：{error}", path.display()))
}
