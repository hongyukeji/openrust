/// Reverb 发布请求，data 是已经编码的 JSON 对象字符串。
#[derive(serde::Serialize)]
pub struct Event<'a> {
    pub name: &'a str,
    pub channels: &'a [String],
    pub data: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub socket_id: Option<&'a str>,
}

impl std::fmt::Debug for Event<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Event").finish_non_exhaustive()
    }
}
