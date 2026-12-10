use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    sync::RwLock,
};

use super::{ViewError, ViewFinder, ViewResult};

/// Resolves file names through ordered application roots and namespace hints.
pub struct FileViewFinder {
    paths: Vec<PathBuf>,
    hints: RwLock<HashMap<String, Vec<PathBuf>>>,
    extensions: Vec<String>,
    resolved: RwLock<HashMap<String, ViewLocation>>,
}

#[derive(Clone)]
struct ViewLocation {
    root: PathBuf,
    candidate: PathBuf,
}

pub(super) struct ViewSource {
    pub(super) path: PathBuf,
    pub(super) root: PathBuf,
    pub(super) resolved: PathBuf,
}

impl FileViewFinder {
    pub fn new(paths: impl IntoIterator<Item = PathBuf>) -> Self {
        Self {
            paths: paths.into_iter().collect(),
            hints: RwLock::default(),
            extensions: vec![String::from("html")],
            resolved: RwLock::default(),
        }
    }

    fn find_in_paths<'a>(
        name: &Path,
        paths: &[PathBuf],
        extensions: impl Iterator<Item = &'a str> + Clone,
    ) -> ViewResult<(ViewLocation, PathBuf)> {
        for directory in paths {
            let Some(root) = existing_path(directory)? else {
                continue;
            };
            for extension in extensions.clone() {
                let candidate = root.join(name.with_extension(extension));
                if let Some(path) = confined_file(&root, &candidate)? {
                    return Ok((ViewLocation { root, candidate }, path));
                }
            }
        }
        Err(ViewError::NotFound)
    }

    pub(super) fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    pub(super) fn cache_paths(&self) -> Vec<PathBuf> {
        let hints = self.hints.read().unwrap();
        let mut paths: Vec<_> = self
            .paths
            .iter()
            .chain(hints.values().flatten())
            .cloned()
            .collect();
        paths.sort_unstable();
        paths.dedup();
        paths
    }

    pub(crate) fn add_package_namespace(&self, namespace: &str, path: &Path) -> ViewResult<()> {
        if !valid_segment(namespace) {
            return Err(ViewError::InvalidName);
        }
        let mut hints = self.hints.write().unwrap();
        let mut paths: Vec<_> = self
            .paths()
            .iter()
            .map(|root| root.join("vendor").join(namespace))
            .collect();
        paths.push(path.to_owned());
        hints.entry(namespace.to_owned()).or_default().extend(paths);
        self.flush();
        Ok(())
    }

    pub(super) fn source(&self, view: &str) -> ViewResult<ViewSource> {
        let (location, resolved) = self.resolve(view)?;
        Ok(ViewSource {
            path: location.candidate,
            root: location.root,
            resolved,
        })
    }

    pub(super) fn source_file(&self, path: &Path) -> ViewResult<ViewSource> {
        if path
            .components()
            .any(|part| part == std::path::Component::ParentDir)
        {
            return Err(ViewError::OutsideRoot);
        }
        let hints = self.hints.read().unwrap();
        let mut matched_root = false;
        for directory in self
            .paths
            .iter()
            .chain(hints.values().flatten().filter(|_| path.is_absolute()))
        {
            let Some(root) = existing_path(directory)? else {
                continue;
            };
            let candidate = if path.is_absolute() {
                let Ok(relative) = path
                    .strip_prefix(directory)
                    .or_else(|_| path.strip_prefix(&root))
                else {
                    continue;
                };
                root.join(relative)
            } else {
                root.join(path)
            };
            matched_root = true;
            if let Some(resolved) = confined_file(&root, &candidate)? {
                return Ok(ViewSource {
                    root,
                    path: candidate,
                    resolved,
                });
            }
        }
        if path.is_absolute() && !matched_root {
            return Err(ViewError::OutsideRoot);
        }
        Err(ViewError::NotFound)
    }

    pub(super) fn append_hints(&self, namespace: &str, hints: &[&Path]) -> ViewResult<()> {
        let paths = owned_hints(namespace, hints)?;
        self.hints
            .write()
            .unwrap()
            .entry(namespace.to_owned())
            .or_default()
            .extend(paths);
        self.flush();
        Ok(())
    }

    pub(super) fn replace_hints(&self, namespace: &str, hints: &[&Path]) -> ViewResult<()> {
        let paths = owned_hints(namespace, hints)?;
        self.hints
            .write()
            .unwrap()
            .insert(namespace.to_owned(), paths);
        self.flush();
        Ok(())
    }

    fn resolve(&self, view: &str) -> ViewResult<(ViewLocation, PathBuf)> {
        let view = view.trim();
        self.with_paths(view, |name, paths| self.resolve_in(view, name, paths))
    }

    #[cfg(feature = "minijinja")]
    pub(super) fn html_source(&self, view: &str) -> ViewResult<ViewSource> {
        let (location, resolved) = self.with_paths(view.trim(), |name, paths| {
            Self::find_in_paths(&relative_name(name)?, paths, std::iter::once("html"))
        })?;
        Ok(ViewSource {
            path: location.candidate,
            root: location.root,
            resolved,
        })
    }

    fn with_paths<T>(
        &self,
        view: &str,
        lookup: impl FnOnce(&str, &[PathBuf]) -> ViewResult<T>,
    ) -> ViewResult<T> {
        match view.split_once("::") {
            Some((namespace, name)) if valid_segment(namespace) => {
                let hints = self.hints.read().unwrap();
                let paths = hints.get(namespace).ok_or(ViewError::NotFound)?;
                lookup(name, paths)
            }
            Some(_) => Err(ViewError::InvalidName),
            None => lookup(view, &self.paths),
        }
    }

    fn resolve_in(
        &self,
        view: &str,
        name: &str,
        paths: &[PathBuf],
    ) -> ViewResult<(ViewLocation, PathBuf)> {
        let name = relative_name(name)?;

        let cached = self.resolved.read().unwrap().get(view).cloned();
        if let Some(location) = cached
            && let Some(path) = confined_file(&location.root, &location.candidate)?
        {
            return Ok((location, path));
        }

        let (location, path) =
            Self::find_in_paths(&name, paths, self.extensions.iter().map(String::as_str))?;
        self.resolved
            .write()
            .unwrap()
            .insert(view.to_owned(), location.clone());
        Ok((location, path))
    }
}

impl ViewFinder for FileViewFinder {
    fn find(&self, view: &str) -> ViewResult<PathBuf> {
        self.resolve(view).map(|(_, path)| path)
    }

    fn add_location(&mut self, location: &Path) -> ViewResult<()> {
        self.paths.push(location.to_owned());
        self.flush();
        Ok(())
    }

    fn add_namespace(&mut self, namespace: &str, hints: &[&Path]) -> ViewResult<()> {
        self.append_hints(namespace, hints)
    }

    fn prepend_namespace(&mut self, namespace: &str, hints: &[&Path]) -> ViewResult<()> {
        let mut hints = owned_hints(namespace, hints)?;
        let current = self
            .hints
            .get_mut()
            .unwrap()
            .entry(namespace.to_owned())
            .or_default();
        hints.append(current);
        *current = hints;
        self.flush();
        Ok(())
    }

    fn replace_namespace(&mut self, namespace: &str, hints: &[&Path]) -> ViewResult<()> {
        self.replace_hints(namespace, hints)
    }

    fn add_extension(&mut self, extension: &str) -> ViewResult<()> {
        if !extension.split('.').all(valid_segment) {
            return Err(ViewError::InvalidName);
        }
        self.extensions.retain(|existing| existing != extension);
        self.extensions.insert(0, extension.to_owned());
        self.flush();
        Ok(())
    }

    fn flush(&self) {
        self.resolved.write().unwrap().clear();
    }
}

fn owned_hints(namespace: &str, hints: &[&Path]) -> ViewResult<Vec<PathBuf>> {
    if !valid_segment(namespace) {
        return Err(ViewError::InvalidName);
    }
    Ok(hints.iter().map(|path| path.to_path_buf()).collect())
}

pub(super) fn relative_name(name: &str) -> ViewResult<PathBuf> {
    let mut path = PathBuf::new();
    for segment in name.split(['.', '/']) {
        if !valid_segment(segment) {
            return Err(ViewError::InvalidName);
        }
        path.push(segment);
    }
    Ok(path)
}

pub(super) fn valid_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment
            .chars()
            .all(|character| character.is_alphanumeric() || matches!(character, '-' | '_'))
}

fn confined_file(root: &Path, candidate: &Path) -> ViewResult<Option<PathBuf>> {
    let Some(path) = existing_path(candidate)? else {
        return Ok(None);
    };
    if !path.starts_with(root) {
        return Err(ViewError::OutsideRoot);
    }
    match path.metadata() {
        Ok(metadata) if metadata.is_file() => Ok(Some(path)),
        Ok(_) => Ok(None),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(ViewError::ReadFailed(error)),
    }
}

fn existing_path(path: &Path) -> ViewResult<Option<PathBuf>> {
    match path.canonicalize() {
        Ok(path) => Ok(Some(path)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(ViewError::ReadFailed(error)),
    }
}
