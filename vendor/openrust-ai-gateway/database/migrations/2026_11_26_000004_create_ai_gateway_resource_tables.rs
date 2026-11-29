use std::time::{SystemTime, UNIX_EPOCH};

use openrust::{
    contracts::config::Repository,
    database::{
        DatabaseError, DatabaseFuture, DatabaseResult,
        migrations::{Migration, MigrationContext},
    },
};

pub struct Definition;

impl Migration for Definition {
    fn get_connection(&self, config: &dyn Repository) -> DatabaseResult<Option<String>> {
        match config.get("ai_gateway.usage.connection") {
            None | Some(serde_json::Value::Null) => Ok(None),
            Some(serde_json::Value::String(name)) if !name.trim().is_empty() => Ok(Some(name)),
            _ => Err(DatabaseError::InvalidConfiguration(
                "ai_gateway.usage.connection",
            )),
        }
    }

    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let deployed_at = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| DatabaseError::InvalidScalar)?;
            let expires_at = i64::try_from(deployed_at.as_secs())
                .map_err(|_| DatabaseError::InvalidScalar)?
                + 48 * 60 * 60;
            let mut schema = context.get_schema_builder();
            schema
                .create("ai_gateway_gemini_batches", |table| {
                    table.string("id", 26).primary();
                    table.string("owner", 64);
                    table.string("scope", 64);
                    table.string("provider", 255);
                    table.string("model", 255);
                    table.string("upstream_model", 255);
                    table.string("upstream_name", 136).nullable();
                    table.string("upstream_identity", 64).nullable().unique();
                    table.string("endpoint", 32);
                    table.integer("item_count");
                    table.big_integer("deleted_at").nullable();
                    table.index(
                        &["owner", "id"],
                        Some("ai_gateway_gemini_batches_owner_idx"),
                    );
                    table.string("idempotency_scope", 64).nullable();
                    table.string("request_digest", 64).nullable();
                    table.unique(
                        &["idempotency_scope"],
                        Some("ai_gateway_gemini_batch_idempotency"),
                    );
                    table.big_integer("downloaded_at").nullable();
                    table.big_integer("output_deleted_at").nullable();
                    table.string("parent_id", 26).nullable();
                })
                .await?;
            schema
                .create("ai_gateway_gemini_batch_files", |table| {
                    table.string("id", 32).primary();
                    table.string("owner", 64);
                    table.string("display_name", 255);
                    table.string("mime", 64);
                    table.big_integer("size_bytes");
                    table.string("object_path", 255).nullable();
                    table.string("sha256", 64).nullable();
                    table.big_integer("deleted_at").nullable();
                    table.big_integer("expires_at").default(expires_at);
                    table.index(
                        &["expires_at", "id"],
                        Some("ai_gateway_gemini_batch_files_expiry_idx"),
                    );
                    table.big_integer("received_bytes").default(0);
                    table.text("upload_parts").nullable();
                    table.boolean("finalized").default(false);
                })
                .await?;
            schema
                .create("ai_gateway_gemini_caches", |table| {
                    table.string("id", 26).primary();
                    table.string("owner", 64);
                    table.string("scope", 64);
                    table.string("provider", 255);
                    table.string("model", 255);
                    table.string("upstream_model", 255);
                    table.string("upstream_name", 160).nullable();
                    table.string("upstream_identity", 64).nullable().unique();
                    table.big_integer("created_at");
                    table.big_integer("deleted_at").nullable();
                    table.index(&["owner", "id"], Some("ai_gateway_gemini_caches_owner_idx"));
                })
                .await?;
            schema
                .create("ai_gateway_xai_custom_voices", |table| {
                    table.string("id", 8).primary();
                    table.string("position", 26).unique();
                    table.string("owner", 64);
                    table.string("scope", 64);
                    table.string("upstream_id", 8).nullable();
                    table.index(&["owner", "position"], Some("ai_voice_owner_page"));
                    table.unique(
                        &["scope", "upstream_id"],
                        Some("ai_voice_upstream_identity"),
                    );
                })
                .await?;
            schema
                .create("ai_gateway_live_calls", |table| {
                    table.string("id", 26).primary();
                    table.string("owner", 64);
                    table.string("scope", 64);
                    table.string("model", 255);
                    table.string("upstream_id", 128).nullable();
                    table.string("controller", 26).nullable();
                    table.big_integer("controller_until").default(0);
                    table.big_integer("expires_at").index();
                    table.string("usage_id", 26).nullable();
                    table.big_integer("started_at").nullable();
                    table.boolean("observing").default(false);
                    table.big_integer("handoff_until").default(0);
                })
                .await?;
            schema
                .create("ai_gateway_image_tasks", |table| {
                    table.string("id", 34).primary();
                    table.string("owner", 64);
                    table.string("status", 16);
                    table.big_integer("created_at");
                    table.big_integer("completed_at").nullable();
                    table.big_integer("expires_at").index();
                    table.integer("http_status").nullable();
                    table.text("response").nullable();
                    table.big_integer("claim_deadline").nullable();
                    table.index(
                        &["status", "claim_deadline"],
                        Some("ai_gateway_image_claim_index"),
                    );
                    table.text("budget_hold").nullable();
                })
                .await?;
            schema
                .create("ai_gateway_xai_video_tasks", |table| {
                    table.string("id", 26).primary();
                    table.string("model", 255);
                    table.string("owner", 64);
                    table.string("scope", 64);
                    table.string("upstream_id", 128).nullable();
                    table.string("operation", 16);
                    table.unique(
                        &["scope", "upstream_id"],
                        Some("ai_video_upstream_identity"),
                    );
                })
                .await?;
            schema
                .create("ai_gateway_ark_video_tasks", |table| {
                    table.string("id", 26).primary();
                    table.string("model", 255);
                    table.string("owner", 64);
                    table.string("scope", 64);
                    table.string("upstream_id", 128).nullable();
                    table.unique(
                        &["scope", "upstream_id"],
                        Some("ai_ark_video_upstream_identity"),
                    );
                })
                .await
        })
    }

    fn down<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = context.get_schema_builder();
            schema.drop_if_exists("ai_gateway_ark_video_tasks").await?;
            schema.drop_if_exists("ai_gateway_xai_video_tasks").await?;
            schema.drop_if_exists("ai_gateway_image_tasks").await?;
            schema.drop_if_exists("ai_gateway_live_calls").await?;
            schema
                .drop_if_exists("ai_gateway_xai_custom_voices")
                .await?;
            schema.drop_if_exists("ai_gateway_gemini_caches").await?;
            schema
                .drop_if_exists("ai_gateway_gemini_batch_files")
                .await?;
            schema.drop_if_exists("ai_gateway_gemini_batches").await
        })
    }
}
