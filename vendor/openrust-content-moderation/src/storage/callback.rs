use openrust::database::query::{Builder, Expression, UpdateValue};
use serde_json::json;

use crate::{ModerationError, ModerationResult, ReviewState, TaskId, VideoReview, VideoSubmission};

use super::{CHECKS, ModerationStore, REVIEWS, database_clock, decode, integer};

pub(crate) enum ProviderTask {
    Retired,
    Missing,
    Found(Box<VideoReview>),
    Ambiguous,
}

impl ModerationStore {
    fn provider_tasks(&self, driver: &str, account: &str, task: &TaskId) -> Builder<'_> {
        let matching_id = self
            .review_rows()
            .r#where("moderation_checks.remote_task_id", "=", task.as_str())
            .where_exact_text("moderation_checks.remote_task_id", task.as_str())
            .r#where("moderation_checks.submission", "=", "Submitted");
        // 供应商任务号只在对应账号内唯一，须在截取候选之前核对归属。
        match self.connection.get_driver_name() {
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
        }
    }

    pub(crate) async fn find_provider_task(
        &self,
        driver: &str,
        account: &str,
        task: &TaskId,
    ) -> ModerationResult<ProviderTask> {
        if self.has_video_tombstone(driver, account, task).await? {
            return Ok(ProviderTask::Retired);
        }
        let mut rows = self
            .provider_tasks(driver, account, task)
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
        self.prioritize_lookup(review, "confirmation_callback_id", receipt, None)
            .await
    }

    pub(crate) async fn request_lookup_hint(
        &self,
        review: &VideoReview,
        receipt: &str,
        expires_at: i64,
    ) -> ModerationResult<bool> {
        self.prioritize_lookup(review, "lookup_hint_id", receipt, Some(expires_at))
            .await
    }

    async fn prioritize_lookup(
        &self,
        review: &VideoReview,
        reference_column: &'static str,
        receipt: &str,
        hint_expiry: Option<i64>,
    ) -> ModerationResult<bool> {
        let now = database_clock(&self.connection);
        let row = self
            .connection
            .table(REVIEWS)
            .use_write_pdo()
            .select_raw(&format!("{now} as created_at"), Vec::new())
            .r#where("id", "=", review.id())
            .r#where("scope_key", "=", self.scope_key.as_str())
            .first_row()
            .await
            .map_err(|_| ModerationError::ReviewStorage)?;
        let Some(row) = row else {
            return Ok(false);
        };
        let timestamp = integer(&row, "created_at").ok_or(ModerationError::ReviewStorage)?;
        if hint_expiry.is_some_and(|expiry| expiry <= timestamp) {
            return Ok(false);
        }
        if review.deadline_at() <= timestamp {
            if reference_column == "confirmation_callback_id" {
                self.note_late_callback(review, receipt).await?;
                return Ok(true);
            }
            return Ok(false);
        }
        let mut current = self
            .connection
            .table(REVIEWS)
            .where_column("moderation_reviews.id", "=", "moderation_checks.review_id")
            .r#where("scope_key", "=", self.scope_key.as_str())
            .r#where("version", "=", review.version())
            .where_exact_text("profile_revision", &review.stored_profile)
            .r#where("state", "=", ReviewState::Running.as_str())
            .where_raw(&format!("deadline_at > {now}"), Vec::new());
        // 重新解析任务和版本重试都可能跨过提示截止时间，最终以更新语句的时钟为准。
        if let Some(expiry) = hint_expiry {
            current = current.where_raw(&format!("{now} < ?"), vec![expiry.into()]);
        }
        let VideoSubmission::Submitted(task) = review.submission() else {
            return Ok(false);
        };
        let driver = review.profile().driver();
        let account = review.profile().account();
        let mut tombstone = self.active_video_tombstone(driver, account, task);
        // 派生表限制为一行，避免 MySQL 合并子查询后直接读取更新目标表。
        let mut conflicts = self
            .provider_tasks(driver, account, task)
            .select(["moderation_checks.id"])
            .r#where("moderation_checks.id", "!=", review.check_id())
            .limit(1);
        let mut duplicate = self
            .connection
            .table(CHECKS)
            .from_sub(&mut conflicts, "conflicting_task")
            .map_err(|_| ModerationError::ReviewStorage)?;
        let changed = self
            .connection
            .table(CHECKS)
            .r#where("id", "=", review.check_id())
            .r#where("review_id", "=", review.id())
            .r#where("submission", "=", "Submitted")
            .where_exact_text("remote_task_id", task.as_str())
            .where_null(reference_column)
            .where_exists(&mut current)
            .and_then(|query| query.where_not_exists(&mut tombstone))
            .and_then(|query| query.where_not_exists(&mut duplicate))
            .map_err(|_| ModerationError::ReviewStorage)?
            .update_with(
                [
                    (reference_column.into(), UpdateValue::from(receipt)),
                    (
                        "available_at".into(),
                        Expression::new(format!(
                            "CASE WHEN query_failure IS NOT NULL OR provider_retry_at > {now} \
                             OR available_at <= {now} THEN available_at ELSE {now} END"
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
