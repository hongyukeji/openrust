use crate::File;
use std::{fs, io, path::PathBuf, time::SystemTime};

/// Finds active sessions belonging to one application's storage directory.
pub struct Files(PathBuf);

impl Files {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self(path.into())
    }
    /// 从最近更新且仍活动的捕获中选取最多 20 条完整记录，最新的在前。
    /// 调用方按展示权限自行选择可公开字段。
    pub fn recent(&self) -> io::Result<Option<Vec<crate::value_objects::MessageLogged>>> {
        let mut newest = None;
        let now = SystemTime::now();
        for file in self.all()? {
            let metadata = match fs::symlink_metadata(file.path()) {
                Ok(value) if value.is_file() => value,
                Ok(_) => continue,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            };
            let modified = metadata.modified()?;
            if now
                .duration_since(modified)
                .is_ok_and(|age| age > crate::file::MAX_IDLE)
            {
                continue;
            }
            if newest.as_ref().is_none_or(|(at, _)| modified > *at) {
                newest = Some((modified, file));
            }
        }
        match newest.map(|(_, file)| file.recent()) {
            Some(Err(error)) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Some(value) => value.map(Some),
            None => Ok(None),
        }
    }

    pub fn all(&self) -> io::Result<Vec<File>> {
        let entries = match fs::read_dir(&self.0) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut paths = Vec::new();
        for entry in entries {
            let entry = entry?;
            let path = entry.path();
            if path
                .extension()
                .is_some_and(|extension| extension == "pail")
                && !entry.file_name().to_string_lossy().starts_with('.')
            {
                paths.push(path);
            }
        }
        paths.sort();
        Ok(paths.into_iter().map(File::new).collect())
    }
}
