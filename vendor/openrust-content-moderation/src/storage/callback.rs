use openrust::database::query::{Expression, UpdateValue};
use serde_json::json;

use crate::{ModerationError, ModerationResult, ReviewState, TaskId, VideoReview};

use super::{CHECKS, ModerationStore, REVIEWS, database_clock, decode, integer};

pub(crate) enum ProviderTask {
    Missing,
    Found(Box<VideoReview>),
    Ambiguous,
}

impl ModerationStore {
    pub(crate) async fn find_provider_task(
        &self,
        driver: &str,
        account: &str,
        task: &TaskId,
    ) -> ModerationResult<ProviderTask> {
        let matching_id = self
            .review_rows()
            .r#where("moderation_checks.remote_task_id", "=", task.as_str())
            .where_exact_text("moderation_checks.remote_task_id", task.as_str())
            .r#where("moderation_checks.submission", "=", "Submitted");
        // 供应商任务号只在对应账号内唯一，须在截取候选之前核对归属。
        let matching_account = match self.connection.get_driver_name() {
            "sqlite" => matching_id
                .where_json_contains("moderation_reviews.profile_revision->driver", json!(driver))
                .where_json_contains(
                    "moderation_reviews.profile_revision->account",
                    json!(account),
                ),
            "sqlsrv" => matching_id.where_raw(
                "json_value(profile_revision, '$.driver') collate Latin1_General_100_BIN2 = ? \
                 and json_value(profile_revision, '$.account') collate Latin1_General_100_BIN2 = ?",
                vec![driver.into(), account.into()],
            ),
            _ => matching_id.where_json_contains(
                "moderation_reviews.profile_revision",
                json!({"driver": driver, "account": account}),
            ),
        };
        let mut rows = matching_account
            .limit(2)
            .get_rows()
            .await
            .map_err(|_| ModerationError::ReviewStorage)?
            .into_iter();
        match (rows.next(), rows.next()) {
            (None, None) => Ok(ProviderTask::Missing),
            (Some(row), None) => Ok(ProviderTask::Found(Box::new(decode(row)?))),
            _ => Ok(ProviderTask::Ambiguous),
        }
    }

    pub(crate) async fn request_confirmation(
        &self,
        review: &VideoReview,
        receipt: &str,
    ) -> ModerationResult<bool> {
        self.prioritize_lookup(review, "confirmation_callback_id", receipt)
            .await
    }

    pub(crate) async fn request_lookup_hint(
        &self,
        review: &VideoReview,
        receipt: &str,
    ) -> ModerationResult<bool> {
        self.prioritize_lookup(review, "lookup_hint_id", receipt)
            .await
    }

    async fn prioritize_lookup(
        &self,
        review: &VideoReview,
        reference_column: &'static str,
        receipt: &str,
    ) -> ModerationResult<bool> {
        let now = database_clock(&self.connection);
        let timestamp = self
            .connection
            .table(REVIEWS)
            .use_write_pdo()
            .select_raw(&format!("{now} as created_at"), Vec::new())
            .r#where("id", "=", review.id())
            .r#where("scope_key", "=", self.scope_key.as_str())
            .first_row()
            .await
            .map_err(|_| ModerationError::ReviewStorage)?
            .and_then(|row| integer(&row, "created_at"))
            .ok_or(ModerationError::ReviewStorage)?;
        if review.deadline_at() <= timestamp {
            if reference_column == "confirmation_callback_id" {
                self.note_late_callback(review, receipt).await?;
            }
            return Ok(true);
        }
        let mut current = self
            .connection
            .table(REVIEWS)
            .where_column("moderation_reviews.id", "=", "moderation_checks.review_id")
            .r#where("scope_key", "=", self.scope_key.as_str())
            .r#where("version", "=", review.version())
            .r#where("state", "=", ReviewState::Running.as_str())
            .where_raw(&format!("deadline_at > {now}"), Vec::new());
        let changed = self
            .connection
            .table(CHECKS)
            .r#where("id", "=", review.check_id())
            .r#where("review_id", "=", review.id())
            .r#where("submission", "=", "Submitted")
            .where_null(reference_column)
            .where_exists(&mut current)
            .map_err(|_| ModerationError::ReviewStorage)?
            .update_with(
                [
                    (reference_column.into(), UpdateValue::from(receipt)),
                    (
                        "available_at".into(),
                        Expression::new(format!(
                            "CASE WHEN provider_retry_at > {now} THEN available_at ELSE {now} END"
                        ))
                        .into(),
                    ),
                ]
                .into_iter()
                .collect(),
            )
            .await
            .map_err(|_| ModerationError::ReviewStorage)?;
        Ok(changed == 1)
    }
}
