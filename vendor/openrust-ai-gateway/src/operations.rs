//! 网关运维的只读投影。连接、Key、账户认证与原始请求留在网关内部。
use crate::{gateway::Gateway, storage::StorageFeature};
use openrust::{
    http::HttpError,
    support::facades::{App, Config},
};

pub struct RouteSummary {
    pub model: String,
    pub targets: Vec<(String, String)>,
}

pub struct AttemptSummary {
    pub request_id: String,
    pub provider: String,
    pub model: String,
    pub outcome: String,
    pub status: Option<i64>,
    pub input_tokens: Option<i64>,
    pub output_tokens: Option<i64>,
}

pub struct GroupLimit {
    pub group: String,
    pub daily_output_tokens: Option<i64>,
    pub request_output_tokens: Option<i64>,
    pub daily_budget: Option<(String, String)>,
}

pub struct OperationalStatus {
    pub limits: Vec<GroupLimit>,
    pub models: Vec<RouteSummary>,
    pub billing: bool,
    pub budgets: bool,
    pub output_quota: bool,
    /// 未启用用量时返回 None。启用但没有记录时返回空列表。
    pub attempts: Option<Vec<AttemptSummary>>,
}

/// 查看当前应用解析出的网关路由和最近使用状态。
pub async fn operational_status() -> Result<Option<OperationalStatus>, HttpError> {
    if Config::get("ai_gateway.enabled")? != Some(serde_json::Value::Bool(true)) {
        return Ok(None);
    }
    let gateway = App::make::<Gateway>().await?;
    let usage = gateway.store_for(StorageFeature::Usage);
    let attempts = match usage {
        Some(store) => {
            let (records, _) = store
                .list(None, None, None, (None, None), 20, false)
                .await?;
            Some(
                records
                    .into_iter()
                    .map(|record| record.operational_summary())
                    .collect(),
            )
        }
        None => None,
    };
    Ok(Some(OperationalStatus {
        models: gateway.operational_routes(),
        limits: gateway.operational_limits(),
        billing: gateway.store_for(StorageFeature::Billing).is_some(),
        budgets: gateway.store_for(StorageFeature::Budgets).is_some(),
        output_quota: gateway.store_for(StorageFeature::OutputQuota).is_some(),
        attempts,
    }))
}
