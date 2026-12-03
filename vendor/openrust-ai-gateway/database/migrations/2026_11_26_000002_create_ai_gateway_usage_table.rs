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
            context
                .get_schema_builder()
                .create("ai_gateway_usage", |table| {
                    table.string("id", 26).primary();
                    table.string("request_id", 26).index();
                    table.string("key_id", 26).nullable().index();
                    table.text("key_name");
                    table.text("group_name").nullable();
                    table.text("model");
                    table.text("provider");
                    table.text("upstream_model");
                    table.string("endpoint", 64);
                    table.string("upstream_endpoint", 64);
                    table.string("outcome", 48);
                    table.integer("status").nullable();
                    table.big_integer("input_tokens").nullable();
                    table.big_integer("output_tokens").nullable();
                    table.big_integer("cached_input_tokens").nullable();
                    table.big_integer("cache_write_input_tokens").nullable();
                    table.big_integer("reasoning_tokens").nullable();
                    table.big_integer("started_at");
                    table.big_integer("finished_at").nullable();
                    table.string("output_quota_id", 64).nullable().index();
                    table.big_integer("reserved_output_tokens").nullable();
                    table.string("static_key_scope", 64).nullable();
                    table.index(
                        &["static_key_scope", "started_at"],
                        Some("ai_usage_scope_started_index"),
                    );
                    table.string("usage_state", 24);
                    table.big_integer("dispatch_started_at").nullable();
                    table.string("upstream_request_id", 255).nullable();
                    table.string("reported_model", 255).nullable();
                    table.string("consumer_invocation", 26).nullable();
                    table.string("invocation_scope", 64).nullable();
                    table.big_integer("model_turn").nullable();
                    table.string("parent_invocation", 26).nullable();
                    table.string("parent_invocation_scope", 64).nullable();
                    table.big_integer("parent_model_turn").nullable();
                    table.string("parent_tool_invocation", 26).nullable();
                    table.index(
                        &["consumer_invocation", "started_at"],
                        Some("ai_gw_usage_invocation"),
                    );
                    table.string("budget_id", 64).nullable().index();
                    table.big_integer("reserved_receivable_atoms").nullable();
                    table.string("account_budget_id", 64).nullable().index();
                    table.big_integer("reserved_cost_atoms").nullable();
                    table.big_integer("output_images").nullable();
                    table.string("resource_id", 160).nullable();
                    table.text("resource_usage").nullable();
                    table.big_integer("audio_duration_ms").nullable();
                    table.big_integer("input_characters").nullable();
                    table.string("background_target", Some(64)).nullable();
                    table.big_integer("background_poll_at").nullable();
                    table.index(
                        &["outcome", "background_poll_at"],
                        Some("ai_gateway_background_poll_index"),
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
            context
                .get_schema_builder()
                .drop_if_exists("ai_gateway_usage")
                .await
        })
    }
}
