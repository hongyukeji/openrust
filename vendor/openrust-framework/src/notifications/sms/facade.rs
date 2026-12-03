use crate::{container::ServiceKey, support::facades::Facade};

use super::{
    NotificationResult, QueuedSmsStatus, SmsManager, SmsSender, SmsSubmission, SmsSubmissionStatus,
    delivery,
};
use crate::notifications::sms_delivery::SmsDelivery;

/// Resolves SMS drivers for the current application.
pub struct Sms;

impl Facade for Sms {
    type Service = SmsManager;

    fn get_facade_accessor() -> ServiceKey {
        ServiceKey::typed::<SmsManager>()
    }
}

impl Sms {
    /// 读取同一投递 ID 的持久状态。缺失记录不授权重发。
    pub async fn queued_status(id: uuid::Uuid) -> NotificationResult<Option<QueuedSmsStatus>> {
        SmsDelivery::new(id)?.status().await
    }

    /// 业务侧已验证签名或查单身份，并确认供应商消息与投递 ID 唯一对应后，记录受理结果。
    pub async fn confirm_queued_acceptance(
        id: uuid::Uuid,
        submission: &SmsSubmission,
    ) -> NotificationResult<bool> {
        if submission.provider.trim().is_empty()
            || submission.message_ids.is_empty()
            || submission.message_ids.iter().any(|id| id.trim().is_empty())
            || submission.status == SmsSubmissionStatus::Logged
        {
            return Err(delivery("核对短信受理结果需要可匹配的供应商和消息 ID。"));
        }
        SmsDelivery::new(id)?.accept_verified(submission).await
    }

    pub fn get_default_driver() -> NotificationResult<String> {
        Self::get_facade_root()
            .map_err(delivery)?
            .get_default_driver()
    }

    pub fn forget_drivers() -> NotificationResult<()> {
        Self::get_facade_root().map_err(delivery)?.forget_drivers();
        Ok(())
    }

    pub fn driver(name: &str) -> NotificationResult<SmsSender> {
        Self::get_facade_root().map_err(delivery)?.driver(name)
    }

    pub fn default_driver() -> NotificationResult<SmsSender> {
        Self::get_facade_root().map_err(delivery)?.default_driver()
    }

    pub async fn send_text(
        to: impl Into<String>,
        content: impl Into<String>,
    ) -> NotificationResult<SmsSubmission> {
        Self::default_driver()?.send_text(to, content).await
    }

    pub async fn send_template<K: Into<String>, V: Into<String>>(
        to: impl Into<String>,
        name: impl Into<String>,
        parameters: impl IntoIterator<Item = (K, V)>,
    ) -> NotificationResult<SmsSubmission> {
        Self::default_driver()?
            .send_template(to, name, parameters)
            .await
    }
}
