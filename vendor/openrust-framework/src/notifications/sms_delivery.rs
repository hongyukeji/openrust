use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    cache::{CacheError, Value as CacheValue, change_durable_file},
    support::facades::{App, Facade},
};

use super::{
    NotificationResult,
    channels::ChannelResponse,
    delivery, new_id,
    sms::{SmsFailure, SmsFailureKind, SmsSubmission},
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
                if record.is_some() {
                    return (None, false);
                }
                (Some(Record::finished(Status::Ready, None)), true)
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
    directory: PathBuf,
    id: uuid::Uuid,
}

impl SmsDelivery {
    pub(super) fn new(id: uuid::Uuid) -> NotificationResult<Self> {
        let app = App::get_facade_root().map_err(delivery)?;
        Ok(Self {
            directory: app.storage_path("framework/sms-deliveries"),
            id,
        })
    }

    pub(super) fn id(&self) -> uuid::Uuid {
        self.id
    }

    pub(super) async fn status(&self) -> NotificationResult<Option<Status>> {
        self.change(|record| (None, record.map(|record| record.status)))
            .await
    }

    /// 只有原子领取成功并同步到磁盘，才允许向供应商提交。
    pub(super) async fn claim(&self, previous: Status, owner: &str) -> NotificationResult<bool> {
        let owner = owner.to_owned();
        self.change(move |record| {
            if !record.is_some_and(|record| record.status == previous) {
                return (None, false);
            }
            (
                Some(Record {
                    status: Status::Submitting,
                    owner: Some(owner),
                    submission: None,
                }),
                true,
            )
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
                    return (None, false);
                }
                (Some(Record::finished(status, submission)), true)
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
                return (None, false);
            }
            (
                Some(Record::finished(Status::Accepted, Some(submission))),
                true,
            )
        })
        .await
    }

    async fn change<T: Send + 'static>(
        &self,
        update: impl FnOnce(Option<Record>) -> (Option<Record>, T) + Send + 'static,
    ) -> NotificationResult<T> {
        change_durable_file(self.directory.clone(), self.id.to_string(), move |value| {
            let record = match value {
                Some(CacheValue::Json(value)) => {
                    Some(serde_json::from_value(value).map_err(cache_json)?)
                }
                Some(CacheValue::Bytes(_)) => return Err(CacheError::InvalidValue),
                None => None,
            };
            let (record, result) = update(record);
            let value = record
                .map(serde_json::to_value)
                .transpose()
                .map_err(cache_json)?;
            Ok((value.map(CacheValue::Json), result))
        })
        .await
        .map_err(delivery)
    }
}

fn cache_json(_: serde_json::Error) -> CacheError {
    CacheError::InvalidValue
}
