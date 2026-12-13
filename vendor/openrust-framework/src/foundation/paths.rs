use std::{
    ffi::OsString,
    path::{MAIN_SEPARATOR, MAIN_SEPARATOR_STR, Path, PathBuf},
    sync::{Arc, RwLock},
};

use crate::config::Environment;

/// Shared application path state for compiled providers and path helpers.
pub struct Paths {
    base: PathBuf,
    initial_storage: Option<OsString>,
    state: RwLock<State>,
}

#[derive(Default)]
struct State {
    storage_path: Option<PathBuf>,
    lang_path: PathBuf,
    environment: Option<Arc<Environment>>,
}

impl Paths {
    pub(crate) fn new(base: PathBuf) -> Self {
        let lang = crate::localization::language_path(&base);
        Self {
            base,
            initial_storage: std::env::var_os("APP_STORAGE_PATH"),
            state: RwLock::new(State {
                lang_path: lang,
                ..State::default()
            }),
        }
    }

    pub fn storage_path(&self, path: &str) -> PathBuf {
        let state = self
            .state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let configured = match &state.environment {
            Some(environment) => environment.values.get("APP_STORAGE_PATH"),
            None => self.initial_storage.as_ref(),
        };
        self.storage_path_from(&state, configured, path)
    }

    pub(crate) fn storage_path_for(&self, environment: &Environment, path: &str) -> PathBuf {
        let state = self
            .state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.storage_path_from(&state, environment.values.get("APP_STORAGE_PATH"), path)
    }

    fn storage_path_from(
        &self,
        state: &State,
        configured: Option<&OsString>,
        path: &str,
    ) -> PathBuf {
        let base = state
            .storage_path
            .as_ref()
            .filter(|value| !value.as_os_str().is_empty() && value.as_os_str() != "0")
            .cloned()
            .or_else(|| configured.map(PathBuf::from))
            .unwrap_or_else(|| self.base.join("storage"));
        join(&base, path)
    }

    /// 返回应用级语言目录，不创建目录。
    pub fn lang_path(&self, path: &str) -> PathBuf {
        let state = self
            .state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        join(&state.lang_path, path)
    }

    pub(crate) fn use_lang_path(&self, path: PathBuf) {
        self.state
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .lang_path = path;
    }

    pub(crate) fn use_storage_path(&self, path: PathBuf) {
        self.state
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .storage_path = Some(path);
    }

    pub(crate) fn environment(&self, environment: Arc<Environment>) {
        self.state
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .environment = Some(environment);
    }
}

// the framework join_paths appends without normalizing the base or resolving traversal.
pub(crate) fn join(base: &Path, path: &str) -> PathBuf {
    if path.is_empty() {
        return base.into();
    }
    // Verbatim Windows paths do not accept forward slashes. Preserve the base
    // and traversal segments while using native separators for the suffix.
    #[cfg(windows)]
    let path = path.replace('/', MAIN_SEPARATOR_STR);
    let mut result = base.as_os_str().to_owned();
    result.push(MAIN_SEPARATOR_STR);
    result.push(path.trim_start_matches(MAIN_SEPARATOR));
    result.into()
}
