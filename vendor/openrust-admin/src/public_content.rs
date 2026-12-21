//! 供同一应用内的模块注册公开摘要。内容的可见性由来源模块负责。
use openrust::http::{HttpError, HttpFuture};
use serde::Serialize;
use std::{collections::BTreeMap, sync::RwLock};

#[derive(Serialize)]
pub struct PublicContent {
    pub id: i64,
    pub title: String,
    pub summary: Option<String>,
    pub url: String,
    pub published_at: Option<String>,
}

pub type ReadPublicContent = fn(u64) -> HttpFuture<'static, Result<Vec<PublicContent>, HttpError>>;

#[derive(Clone, Copy)]
pub struct PublicContentSource {
    pub label: &'static str,
    pub read: ReadPublicContent,
}

#[derive(Default)]
pub struct PublicContentSources(RwLock<BTreeMap<&'static str, PublicContentSource>>);

#[derive(Debug)]
pub struct PublicContentRegistrationError(&'static str);

impl std::fmt::Display for PublicContentRegistrationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "公开内容来源 {} 的名称无效或已注册", self.0)
    }
}
impl std::error::Error for PublicContentRegistrationError {}

impl PublicContentSources {
    pub fn register(
        &self,
        name: &'static str,
        source: PublicContentSource,
    ) -> Result<(), PublicContentRegistrationError> {
        if name.is_empty()
            || name.len() > 48
            || !name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(PublicContentRegistrationError(name));
        }
        let mut sources = self.0.write().expect("公开内容来源注册表锁中毒");
        match sources.entry(name) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(source);
                Ok(())
            }
            std::collections::btree_map::Entry::Occupied(_) => {
                Err(PublicContentRegistrationError(name))
            }
        }
    }

    pub fn source(&self, name: &str) -> Option<PublicContentSource> {
        self.0
            .read()
            .expect("公开内容来源注册表锁中毒")
            .get(name)
            .copied()
    }

    pub fn names(&self) -> Vec<&'static str> {
        self.0
            .read()
            .expect("公开内容来源注册表锁中毒")
            .keys()
            .copied()
            .collect()
    }
}
