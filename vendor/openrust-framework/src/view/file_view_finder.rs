use std::{
    borrow::Cow,
    collections::HashMap,
    ffi::OsStr,
    io,
    path::{Path, PathBuf},
    sync::RwLock,
};

use super::{ViewError, ViewFinder, ViewOrigin, ViewResult};
use crate::embed::Embedded;

/// Resolves file names through ordered application roots and namespace hints.
pub struct FileViewFinder {
    paths: Vec<PathBuf>,
    hints: RwLock<HashMap<String, Namespace>>,
    extensions: RwLock<Vec<(String, ViewOrigin)>>,
    resolved: RwLock<HashMap<String, ViewLocation>>,
    debug: bool,
    #[cfg(feature = "minijinja")]
    revision: std::sync::atomic::AtomicU64,
}

#[derive(Default)]
struct Namespace {
    directories: Vec<PathBuf>,
    embedded: Option<Embedded>,
}

/// 命名空间使用的目录或编译嵌入的文件。
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum ViewSource {
    Directory(PathBuf),
    Embedded(Embedded),
}

impl From<Embedded> for ViewSource {
    fn from(files: Embedded) -> Self {
        Self::Embedded(files)
    }
}

impl From<PathBuf> for ViewSource {
    fn from(path: PathBuf) -> Self {
        Self::Directory(path)
    }
}

impl From<String> for ViewSource {
    fn from(path: String) -> Self {
        Self::Directory(path.into())
    }
}

impl<T: AsRef<OsStr> + ?Sized> From<&T> for ViewSource {
    fn from(path: &T) -> Self {
        Self::Directory(path.into())
    }
}

#[derive(Clone)]
struct ViewLocation {
    root: PathBuf,
    candidate: PathBuf,
    extension: String,
}

/// 查找到的模板文件及选择渲染引擎的扩展名。
#[derive(Debug)]
pub struct ViewFile {
    pub path: PathBuf,
    pub extension: String,
    contents: Contents,
}

#[derive(Debug)]
enum Contents {
    Disk { root: PathBuf, resolved: PathBuf },
    Embedded(&'static [u8]),
}

impl ViewFile {
    fn disk(location: ViewLocation, resolved: PathBuf) -> Self {
        Self {
            path: location.candidate,
            extension: location.extension,
            contents: Contents::Disk {
                root: location.root,
                resolved,
            },
        }
    }

    pub fn contents(&self) -> ViewResult<Cow<'static, str>> {
        match &self.contents {
            Contents::Disk { root, resolved } => super::engines::FileEngine
                .get(root, resolved)
                .map(Cow::Owned),
            Contents::Embedded(bytes) => {
                std::str::from_utf8(bytes)
                    .map(Cow::Borrowed)
                    .map_err(|error| {
                        ViewError::ReadFailed(io::Error::new(io::ErrorKind::InvalidData, error))
                    })
            }
        }
    }

    pub const fn is_embedded(&self) -> bool {
        matches!(self.contents, Contents::Embedded(_))
    }
}

impl FileViewFinder {
    pub fn new(paths: impl IntoIterator<Item = PathBuf>) -> Self {
        Self {
            paths: paths.into_iter().collect(),
            hints: RwLock::default(),
            extensions: RwLock::new(vec![(String::from("html"), ViewOrigin::Package)]),
            resolved: RwLock::default(),
            debug: false,
            #[cfg(feature = "minijinja")]
            revision: std::sync::atomic::AtomicU64::new(0),
        }
    }

    pub(super) fn with_debug(mut self, debug: bool) -> Self {
        self.debug = debug;
        self
    }

    pub(super) const fn debug(&self) -> bool {
        self.debug
    }

    #[cfg(feature = "minijinja")]
    pub(super) fn revision(&self) -> u64 {
        self.revision.load(std::sync::atomic::Ordering::Acquire)
    }

    fn find_in_paths(
        candidates: &[(PathBuf, &str)],
        paths: &[PathBuf],
    ) -> ViewResult<(ViewLocation, PathBuf)> {
        for directory in paths {
            let Some(root) = existing_path(directory)? else {
                continue;
            };
            for (relative, extension) in candidates {
                let candidate = root.join(relative);
                if let Some(path) = confined_file(&root, &candidate)? {
                    return Ok((
                        ViewLocation {
                            root,
                            candidate,
                            extension: (*extension).to_owned(),
                        },
                        path,
                    ));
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
            .chain(hints.values().flat_map(|namespace| &namespace.directories))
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
        hints
            .entry(namespace.to_owned())
            .or_default()
            .directories
            .extend(paths);
        self.flush();
        Ok(())
    }

    pub(super) fn source(&self, view: &str) -> ViewResult<ViewFile> {
        let extensions = self.extensions.read().unwrap();
        let extensions: Vec<_> = extensions
            .iter()
            .map(|(extension, _)| extension.as_str())
            .collect();
        self.search(view, &extensions, !self.debug)
    }

    pub(super) fn source_file(&self, path: &Path) -> ViewResult<ViewFile> {
        if path
            .components()
            .any(|part| part == std::path::Component::ParentDir)
        {
            return Err(ViewError::OutsideRoot);
        }
        let extensions = self.extensions.read().unwrap();
        let hints = self.hints.read().unwrap();
        let mut matched_root = false;
        for directory in self.paths.iter().chain(
            hints
                .values()
                .flat_map(|namespace| &namespace.directories)
                .filter(|_| path.is_absolute()),
        ) {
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
                let extension = candidate
                    .file_name()
                    .and_then(OsStr::to_str)
                    .and_then(|name| {
                        extensions
                            .iter()
                            .map(|(extension, _)| extension)
                            .filter(|extension| {
                                name.strip_suffix(extension.as_str())
                                    .is_some_and(|stem| stem.ends_with('.'))
                            })
                            .max_by_key(|extension| extension.len())
                    })
                    .cloned()
                    .unwrap_or_else(|| {
                        candidate
                            .extension()
                            .and_then(OsStr::to_str)
                            .unwrap_or_default()
                            .to_owned()
                    });
                return Ok(ViewFile::disk(
                    ViewLocation {
                        root,
                        candidate,
                        extension,
                    },
                    resolved,
                ));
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
            .directories
            .extend(paths);
        self.flush();
        Ok(())
    }

    pub(super) fn replace_hints(&self, namespace: &str, hints: &[&Path]) -> ViewResult<()> {
        let paths = owned_hints(namespace, hints)?;
        self.hints.write().unwrap().insert(
            namespace.to_owned(),
            Namespace {
                directories: paths,
                embedded: None,
            },
        );
        self.flush();
        Ok(())
    }

    pub(super) fn configure_namespace(
        &self,
        namespace: &str,
        source: ViewSource,
    ) -> ViewResult<()> {
        if !valid_segment(namespace) {
            return Err(ViewError::InvalidName);
        }
        let mut directories: Vec<_> = self
            .paths
            .iter()
            .map(|root| root.join("vendor").join(namespace))
            .collect();
        let embedded = match source {
            ViewSource::Directory(directory) => {
                directories.push(directory);
                None
            }
            ViewSource::Embedded(files) => Some(files),
        };
        self.hints.write().unwrap().insert(
            namespace.to_owned(),
            Namespace {
                directories,
                embedded,
            },
        );
        self.flush();
        Ok(())
    }

    /// 查找指定扩展名的模板，供渲染引擎解析模板引用。
    pub fn find_with(&self, view: &str, extensions: &[&str]) -> ViewResult<ViewFile> {
        if !extensions
            .iter()
            .all(|extension| valid_extension(extension))
        {
            return Err(ViewError::InvalidName);
        }
        self.search(view, extensions, false)
    }

    fn search(&self, view: &str, extensions: &[&str], cache: bool) -> ViewResult<ViewFile> {
        let view = view.trim();
        match view.split_once("::") {
            Some((namespace, name)) if valid_segment(namespace) => {
                let hints = self.hints.read().unwrap();
                let namespace = hints.get(namespace).ok_or(ViewError::NotFound)?;
                let candidates = candidates(name, extensions)?;
                match self.resolve_in(view, &candidates, &namespace.directories, cache) {
                    Err(ViewError::NotFound) => namespace
                        .embedded
                        .as_ref()
                        .map_or(Err(ViewError::NotFound), |files| {
                            self.find_embedded(&candidates, files)
                        }),
                    result => result,
                }
            }
            Some(_) => Err(ViewError::InvalidName),
            None => self.resolve_in(view, &candidates(view, extensions)?, &self.paths, cache),
        }
    }

    fn find_embedded(
        &self,
        candidates: &[(PathBuf, &str)],
        files: &Embedded,
    ) -> ViewResult<ViewFile> {
        let directory = files.directory();
        if self.debug && directory.is_dir() {
            let (location, resolved) =
                Self::find_in_paths(candidates, std::slice::from_ref(&directory.to_owned()))?;
            return Ok(ViewFile::disk(location, resolved));
        }
        for (relative, extension) in candidates {
            let key = relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            if let Some(contents) = files.get(&key) {
                return Ok(ViewFile {
                    path: directory.join(relative),
                    extension: (*extension).to_owned(),
                    contents: Contents::Embedded(contents),
                });
            }
        }
        Err(ViewError::NotFound)
    }

    fn resolve_in(
        &self,
        view: &str,
        candidates: &[(PathBuf, &str)],
        paths: &[PathBuf],
        cache: bool,
    ) -> ViewResult<ViewFile> {
        let cached = cache
            .then(|| self.resolved.read().unwrap().get(view).cloned())
            .flatten();
        if let Some(location) = cached
            && let Some(path) = confined_file(&location.root, &location.candidate)?
        {
            return Ok(ViewFile::disk(location, path));
        }

        let (location, path) = Self::find_in_paths(candidates, paths)?;
        if cache {
            self.resolved
                .write()
                .unwrap()
                .insert(view.to_owned(), location.clone());
        }
        Ok(ViewFile::disk(location, path))
    }

    pub(super) fn register_extension(&self, extension: &str, origin: ViewOrigin) -> ViewResult<()> {
        if !valid_extension(extension) {
            return Err(ViewError::InvalidName);
        }
        let mut extensions = self.extensions.write().unwrap();
        extensions.retain(|(existing, _)| existing != extension);
        let position = match origin {
            ViewOrigin::Application => 0,
            ViewOrigin::Package => extensions
                .iter()
                .take_while(|(_, origin)| *origin == ViewOrigin::Application)
                .count(),
        };
        extensions.insert(position, (extension.to_owned(), origin));
        self.flush();
        Ok(())
    }
}

impl ViewFinder for FileViewFinder {
    fn find(&self, view: &str) -> ViewResult<PathBuf> {
        self.source(view).map(|file| match file.contents {
            Contents::Disk { resolved, .. } => resolved,
            Contents::Embedded(_) => file.path,
        })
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
        let current = &mut self
            .hints
            .get_mut()
            .unwrap()
            .entry(namespace.to_owned())
            .or_default()
            .directories;
        hints.append(current);
        *current = hints;
        self.flush();
        Ok(())
    }

    fn replace_namespace(&mut self, namespace: &str, hints: &[&Path]) -> ViewResult<()> {
        self.replace_hints(namespace, hints)
    }

    fn add_extension(&mut self, extension: &str) -> ViewResult<()> {
        self.register_extension(extension, ViewOrigin::Package)
    }

    fn flush(&self) {
        #[cfg(feature = "minijinja")]
        self.revision
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        self.resolved.write().unwrap().clear();
    }
}

fn candidates<'a>(name: &str, extensions: &[&'a str]) -> ViewResult<Vec<(PathBuf, &'a str)>> {
    let explicit = extensions
        .iter()
        .filter_map(|extension| {
            let stem = name.strip_suffix(extension)?.strip_suffix('.')?;
            Some((stem, *extension))
        })
        .max_by_key(|(_, extension)| extension.len());
    if let Some((stem, extension)) = explicit {
        return Ok(vec![(
            relative_name(stem)?.with_extension(extension),
            extension,
        )]);
    }
    let name = relative_name(name)?;
    Ok(extensions
        .iter()
        .map(|extension| (name.with_extension(extension), *extension))
        .collect())
}

fn owned_hints(namespace: &str, hints: &[&Path]) -> ViewResult<Vec<PathBuf>> {
    if !valid_segment(namespace) {
        return Err(ViewError::InvalidName);
    }
    Ok(hints.iter().map(|path| path.to_path_buf()).collect())
}

fn valid_extension(extension: &str) -> bool {
    extension.split('.').all(valid_segment)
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
