//! Watched files are read on each render; otherwise their first result is
//! cached for the process lifetime.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, PoisonError, RwLock};

static CONTENTS: LazyLock<RwLock<HashMap<PathBuf, Option<Arc<str>>>>> = LazyLock::new(RwLock::default);
static EXISTS: LazyLock<RwLock<HashMap<PathBuf, bool>>> = LazyLock::new(RwLock::default);

/// The file's contents, or `None` when it can't be read.
pub(crate) fn read(path: &Path, watch: bool) -> Option<Arc<str>> {
    let read = || std::fs::read_to_string(path).ok().map(Arc::from);

    if watch { read() } else { remember(&CONTENTS, path, read) }
}

/// Whether the file exists.
pub(crate) fn exists(path: &Path, watch: bool) -> bool {
    let exists = || path.exists();

    if watch {
        exists()
    } else {
        remember(&EXISTS, path, exists)
    }
}

fn remember<T: Clone>(cache: &RwLock<HashMap<PathBuf, T>>, path: &Path, load: impl FnOnce() -> T) -> T {
    if let Some(value) = cache.read().unwrap_or_else(PoisonError::into_inner).get(path) {
        return value.clone();
    }

    let value = load();
    cache
        .write()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(path.to_owned())
        .or_insert(value)
        .clone()
}

#[cfg(test)]
#[path = "../tests/unit/files/tests.rs"]
mod tests;
