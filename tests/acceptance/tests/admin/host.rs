//! 仅在 acceptance::source() 校验通过的独占快照内替换，作用域结束时还原。
use std::{fs, io::Write, path::PathBuf};

pub struct HostFile(PathBuf, Option<String>);

impl HostFile {
    pub fn edit(path: PathBuf, changes: &[(&str, &str)]) -> Self {
        let original = fs::read_to_string(&path).unwrap();
        let mut updated = original.clone();
        for (from, to) in changes {
            assert_eq!(updated.matches(from).count(), 1, "宿主模板有变动 {path:?}");
            updated = updated.replace(from, to);
        }
        let guard = Self(path, Some(original));
        fs::write(&guard.0, updated).unwrap();
        guard
    }

    pub fn create(path: PathBuf, bytes: &[u8]) -> Self {
        let mut file = fs::File::create_new(&path).expect("隔离宿主中不应已有同名文件");
        let guard = Self(path, None);
        file.write_all(bytes).unwrap();
        guard
    }
}

impl Drop for HostFile {
    fn drop(&mut self) {
        match &self.1 {
            Some(original) => fs::write(&self.0, original).expect("还原隔离宿主配置"),
            None => fs::remove_file(&self.0).expect("移除隔离宿主新增文件"),
        }
    }
}
