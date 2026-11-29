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
            let mut schema = context.get_schema_builder();
            schema
                .create("ai_gateway_charges", |table| {
                    table.string("attempt_id", 26);
                    table.string("direction", 16);
                    table.string("version", 128);
                    table.string("currency", 3).nullable();
                    table.long_text("tariff").nullable();
                    table.string("amount", 48).nullable();
                    table.string("state", 24);
                    table.unique(
                        &["attempt_id", "direction"],
                        Some("ai_gw_charges_attempt_direction"),
                    );
                    table.string("reported_cost_usd", 48).nullable();
                })
                .await?;
            schema
                .create("ai_gateway_cost_reports", |table| {
                    table.string("id", 64).primary();
                    table.string("statement_scope", 64);
                    table.string("source", 128);
                    table.string("statement_id", 128);
                    table.big_integer("revision");
                    table.boolean("complete");
                    table.big_integer("starts_at");
                    table.big_integer("ends_at");
                    table.string("content_hash", 64);
                    table.string("actor", 128);
                    table.big_integer("imported_at");
                    table.index(
                        &["statement_scope", "revision"],
                        Some("ai_gw_cost_report_revisions"),
                    );
                })
                .await?;
            schema
                .create("ai_gateway_cost_evidence", |table| {
                    table.string("report_id", 64);
                    table.string("entry_id", 128);
                    table.string("entry_scope", 64);
                    table.string("attempt_id", 26).nullable();
                    table.string("provider", 255);
                    table.string("upstream_request_id", 255);
                    table.string("currency", 3);
                    table.string("amount", 48);
                    table.string("state", 24);
                    table.unique(
                        &["report_id", "entry_id"],
                        Some("ai_gw_cost_evidence_report_entry"),
                    );
                    table.index(&["attempt_id"], Some("ai_gw_cost_evidence_attempt"));
                    table.index(&["entry_scope"], Some("ai_gw_cost_evidence_scope"));
                })
                .await?;
            schema
                .create("ai_gateway_budgets", |table| {
                    table.string("id", 64).primary();
                    table.string("group_name", 128);
                    table.big_integer("window_start").index();
                    table.string("currency", 3);
                    table.big_integer("occupied_atoms");
                    table.big_integer("held_atoms");
                    table.boolean("overrun");
                    table.text("account_name").nullable();
                })
                .await?;
            schema
                .create("ai_gateway_cost_totals", |table| {
                    table.string("report_id", 64);
                    table.string("entry_id", 128);
                    table.long_text("result");
                    table.unique(
                        &["report_id", "entry_id"],
                        Some("ai_gw_cost_total_report_entry"),
                    );
                })
                .await?;
            schema
                .create("ai_gateway_cost_uploads", |table| {
                    table.string("id", 64).primary();
                    table.big_integer("expected_pages");
                    table.boolean("complete");
                })
                .await?;
            schema
                .create("ai_gateway_cost_pages", |table| {
                    table.string("report_id", 64);
                    table.big_integer("page_number");
                    table.long_text("payload");
                    table.string("actor", 128);
                    table.big_integer("imported_at");
                    table.unique(
                        &["report_id", "page_number"],
                        Some("ai_gw_cost_report_page"),
                    );
                })
                .await?;
            schema
                .create("ai_gateway_charge_adjustments", |table| {
                    table.string("id", 64).primary();
                    table.string("attempt_id", 26);
                    table.string("direction", 16);
                    table.string("currency", 3);
                    table.string("kind", 16);
                    table.string("amount", 48);
                    table.string("reference", 128);
                    table.long_text("reason");
                    table.string("report_id", 64).nullable();
                    table.string("actor", 128);
                    table.big_integer("created_at");
                    table.string("fingerprint", 64);
                    table.index(
                        &["attempt_id", "direction"],
                        Some("ai_gw_charge_adjustment_attempt"),
                    );
                })
                .await?;
            schema
                .create("ai_gateway_budget_settlements", |table| {
                    table.string("id", 64).primary();
                    table.string("attempt_id", 26);
                    table.string("direction", 16);
                    table.string("budget_id", 64);
                    table.big_integer("sequence");
                    table.string("currency", 3);
                    table.string("effective_amount", 48);
                    table.big_integer("booked_atoms").nullable();
                    table.big_integer("released_atoms");
                    table.string("reference", 128);
                    table.string("actor", 128);
                    table.big_integer("settled_at");
                    table.unique(
                        &["attempt_id", "direction", "sequence"],
                        Some("ai_gw_budget_attempt_sequence"),
                    );
                })
                .await?;
            schema
                .create("ai_gateway_cost_pull_checkpoints", |table| {
                    table.string("id", 64).primary();
                    table.string("version", 26);
                    table.long_text("payload");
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
            schema
                .drop_if_exists("ai_gateway_cost_pull_checkpoints")
                .await?;
            schema
                .drop_if_exists("ai_gateway_budget_settlements")
                .await?;
            schema
                .drop_if_exists("ai_gateway_charge_adjustments")
                .await?;
            schema.drop_if_exists("ai_gateway_cost_pages").await?;
            schema.drop_if_exists("ai_gateway_cost_uploads").await?;
            schema.drop_if_exists("ai_gateway_cost_totals").await?;
            schema.drop_if_exists("ai_gateway_budgets").await?;
            schema.drop_if_exists("ai_gateway_cost_evidence").await?;
            schema.drop_if_exists("ai_gateway_cost_reports").await?;
            schema.drop_if_exists("ai_gateway_charges").await
        })
    }
}
