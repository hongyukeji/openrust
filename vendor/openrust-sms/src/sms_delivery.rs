use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    openrust::cache::{Cache, CacheError, Value as CacheValue},
    openrust::contracts::cache::Store,
    openrust::support::facades::Config,
};

use super::{
    NotificationResult, delivery, new_id,
    openrust::notifications::channels::ChannelResponse,
    transport::{SmsFailure, SmsFailureKind, SmsSubmission},
};

/// 已持久化的队列短信投递状态。
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QueuedSmsStatus {
    Ready,
    Submitting,
    Accepted,
    Retryable,
    Rejected,
    Unknown,
}

pub(super) use QueuedSmsStatus as Status;

#[derive(Deserialize, Serialize)]
struct Record {
    status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    owner: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    submission: Option<Value>,
}

impl Record {
    fn finished(status: Status, submission: Option<Value>) -> Self {
        Self {
            status,
            owner: None,
            submission,
        }
    }
}

#[derive(Deserialize, Serialize)]
pub(super) struct SmsTicket {
    id: uuid::Uuid,
}

impl SmsTicket {
    pub(super) async fn admit() -> NotificationResult<Self> {
        let ticket = Self {
            id: uuid::Uuid::parse_str(&new_id()?).map_err(delivery)?,
        };
        let created = ticket
            .ledger()?
            .change(|record| {
                record
                    .is_none()
                    .then(|| Record::finished(Status::Ready, None))
            })
            .await?;
        if !created {
            return Err(delivery("短信投递记录已存在。"));
        }
        Ok(ticket)
    }

    pub(super) fn ledger(&self) -> NotificationResult<SmsDelivery> {
        SmsDelivery::new(self.id)
    }
}

pub(super) struct SmsDelivery {
    store: Arc<dyn Store>,
    key: String,
    id: uuid::Uuid,
}

impl SmsDelivery {
    pub(super) fn new(id: uuid::Uuid) -> NotificationResult<Self> {
        let configured = Config::get("sms.delivery_store").map_err(delivery)?;
        let name = match configured.as_ref() {
            None | Some(Value::Null) => None,
            Some(Value::String(name)) if !name.trim().is_empty() => Some(name.as_str()),
            _ => return Err(delivery("短信投递缓存仓储必须是有效的仓储名称。")),
        };
        let store = Cache::store(name).map_err(delivery)?.get_store();
        Ok(Self {
            store,
            key: format!("sms:delivery:{id}"),
            id,
        })
    }

    pub(super) fn id(&self) -> uuid::Uuid {
        self.id
    }

    pub(super) async fn status(&self) -> NotificationResult<Option<Status>> {
        let (_, record) = self.read().await?;
        Ok(record.map(|record| record.status))
    }

    /// 只有原子领取成功，才允许向供应商提交。
    pub(super) async fn claim(&self, previous: Status, owner: &str) -> NotificationResult<bool> {
        let owner = owner.to_owned();
        self.change(move |record| {
            if !record.is_some_and(|record| record.status == previous) {
                return None;
            }
            Some(Record {
                status: Status::Submitting,
                owner: Some(owner),
                submission: None,
            })
        })
        .await
    }

    pub(super) async fn finish(
        &self,
        owner: &str,
        result: &NotificationResult<Option<ChannelResponse>>,
    ) -> NotificationResult<Status> {
        let (status, submission) = match result {
            Ok(response) => {
                let submission = match response {
                    Some(ChannelResponse::Sms(submission)) => {
                        Some(serde_json::to_value(submission).map_err(delivery)?)
                    }
                    _ => None,
                };
                (Status::Accepted, submission)
            }
            Err(error) => {
                let failure = SmsFailure::from_notification(error);
                let state = match failure {
                    Some(failure) if failure.can_retry_submission() => Status::Retryable,
                    Some(failure) if failure.kind == SmsFailureKind::Rejected => Status::Rejected,
                    _ => Status::Unknown,
                };
                let submission = failure
                    .and_then(|failure| failure.code.as_deref())
                    .map(|code| serde_json::json!({"code": code}));
                (state, submission)
            }
        };
        let owner = owner.to_owned();
        let changed = self
            .change(move |record| {
                if !record.is_some_and(|record| {
                    record.status == Status::Submitting
                        && record.owner.as_deref() == Some(owner.as_str())
                }) {
                    return None;
                }
                Some(Record::finished(status, submission))
            })
            .await?;
        if !changed {
            return Err(delivery(format!(
                "无法确认短信投递结果，请核对投递 ID {}。",
                self.id
            )));
        }
        Ok(status)
    }

    pub(super) async fn accept_verified(
        &self,
        submission: &SmsSubmission,
    ) -> NotificationResult<bool> {
        let submission = serde_json::to_value(submission).map_err(delivery)?;
        self.change(move |record| {
            if !record
                .is_some_and(|record| matches!(record.status, Status::Submitting | Status::Unknown))
            {
                return None;
            }
            Some(Record::finished(Status::Accepted, Some(submission)))
        })
        .await
    }

    async fn read(&self) -> NotificationResult<(Option<CacheValue>, Option<Record>)> {
        let value = self.store.get(&self.key).await.map_err(delivery)?;
        let record = match value.as_ref() {
            Some(CacheValue::Json(value)) => {
                Some(serde_json::from_value(value.clone()).map_err(delivery)?)
            }
            Some(CacheValue::Bytes(_)) => return Err(delivery(CacheError::InvalidValue)),
            None => None,
        };
        Ok((value, record))
    }

    async fn change(
        &self,
        update: impl FnOnce(Option<Record>) -> Option<Record> + Send,
    ) -> NotificationResult<bool> {
        let (previous, record) = self.read().await?;
        let Some(record) = update(record) else {
            return Ok(false);
        };
        let value = CacheValue::Json(serde_json::to_value(record).map_err(delivery)?);
        self.store
            .compare_and_set(&self.key, previous.as_ref(), &value)
            .await
            .map_err(delivery)
    }
}
