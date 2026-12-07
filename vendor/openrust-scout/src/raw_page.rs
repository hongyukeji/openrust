use crate::engines::SearchResults;
use openrust::pagination::{Paginator, SimplePaginator};
use serde::{Serialize, Serializer};

/// Scout 引擎的当前页原始响应及分页元数据。
#[derive(Clone, Debug)]
pub struct RawPage<P> {
    pub(crate) results: SearchResults,
    pub(crate) pagination: P,
}

impl<P> RawPage<P> {
    pub const fn results(&self) -> &SearchResults {
        &self.results
    }

    /// 分页尺寸、范围和链接。页内容通过 `results` 读取。
    pub const fn pagination(&self) -> &P {
        &self.pagination
    }

    pub fn into_results(self) -> SearchResults {
        self.results
    }
}

impl Serialize for RawPage<Paginator<()>> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.pagination
            .serialize_with_data(serializer, &self.results.raw)
    }
}

impl Serialize for RawPage<SimplePaginator<()>> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.pagination
            .serialize_with_data(serializer, &self.results.raw)
    }
}
