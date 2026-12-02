use super::StatusCode;

/// 将整数或现有状态码转换为 HTTP 状态码。
pub trait IntoStatusCode {
    /// 返回状态码。整数不在 100 至 999 范围内时触发 panic。
    fn into_status_code(self) -> StatusCode;
}

impl IntoStatusCode for StatusCode {
    fn into_status_code(self) -> StatusCode {
        self
    }
}

impl IntoStatusCode for u16 {
    #[track_caller]
    fn into_status_code(self) -> StatusCode {
        StatusCode::from_u16(self).unwrap_or_else(|_| panic!("{self} 不是有效的 HTTP 状态码"))
    }
}
