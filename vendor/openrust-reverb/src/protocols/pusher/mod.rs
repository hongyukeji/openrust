pub mod channels;
#[cfg(feature = "redis")]
mod scaling;
pub mod server;
pub mod signatures;

#[derive(Clone, serde::Deserialize, serde::Serialize)]
struct Delivery {
    app_id: String,
    channels: Vec<String>,
    event: String,
    data: serde_json::Value,
    excluded: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    user_id: Option<String>,
}
