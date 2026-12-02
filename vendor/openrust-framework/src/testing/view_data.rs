use serde_json::Value;

use crate::view::ViewValue;

use super::{TestResponse, json_assertions::value_at_path};

mod sealed {
    pub trait Key {}

    impl Key for &str {}
    impl Key for &String {}
    impl Key for Option<&str> {}
}

/// 选择以 JSON 路径读取局部视图值，或读取既有的原生视图快照。
pub trait ViewDataKey: sealed::Key {
    type Output<'response>;

    #[doc(hidden)]
    fn read<'response>(self, response: &'response TestResponse) -> Self::Output<'response>;
}

impl ViewDataKey for &str {
    type Output<'response> = Option<&'response Value>;

    fn read<'response>(self, response: &'response TestResponse) -> Self::Output<'response> {
        let view = response.original_view.as_deref()?;
        let (key, tail) = self.split_once('.').unwrap_or((self, ""));
        value_at_path(view.local_json().get(key)?, tail)
    }
}

impl ViewDataKey for &String {
    type Output<'response> = Option<&'response Value>;

    fn read<'response>(self, response: &'response TestResponse) -> Self::Output<'response> {
        self.as_str().read(response)
    }
}

impl ViewDataKey for Option<&str> {
    type Output<'response> = ViewValue;

    #[track_caller]
    fn read(self, response: &TestResponse) -> ViewValue {
        response.view_snapshot(self)
    }
}

impl TestResponse {
    /// 传入点路径读取视图自身的 JSON 值。传入 `Some(key)` 或 `None` 读取原生视图快照。
    #[track_caller]
    pub fn view_data<K: ViewDataKey>(&self, key: K) -> K::Output<'_> {
        key.read(self)
    }
}
