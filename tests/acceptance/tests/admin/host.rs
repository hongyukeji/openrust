//! 仅在 acceptance::source() 校验通过的独占快照内替换，作用域结束时还原。
use std::{fs, path::PathBuf};

pub struct HostFile(PathBuf, String);

impl HostFile {
    pub fn edit(path: PathBuf, changes: &[(&str, &str)]) -> Self {
        let original = fs::read_to_string(&path).unwrap();
        let mut updated = original.clone();
        for (from, to) in changes {
            assert_eq!(updated.matches(from).count(), 1, "宿主模板有变动 {path:?}");
            updated = updated.replace(from, to);
        }
        let guard = Self(path, original);
        fs::write(&guard.0, updated).unwrap();
        guard
    }
}

impl Drop for HostFile {
    fn drop(&mut self) {
        fs::write(&self.0, &self.1).expect("还原隔离宿主配置");
    }
}
