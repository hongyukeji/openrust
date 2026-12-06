use std::collections::{BTreeMap, BTreeSet};

use openrust::database::{Connection, DatabaseError, DatabaseResult};
use serde::Serialize;

use crate::{
    managed_keys::{integer, text},
    reconciliation::optional_text,
};

use super::{Amount, TABLE};

#[derive(Serialize)]
pub(crate) struct Total {
    currency: String,
    direction: String,
    base: Amount,
    debits: Amount,
    credits: Amount,
    net: Amount,
    pending: usize,
}

pub(crate) async fn totals(
    connection: &Connection,
    start: i64,
    end: i64,
) -> DatabaseResult<Vec<Total>> {
    const FINISHED: &str = "ai_gateway_usage.finished_at";
    const ADJUSTED: &str = "ai_gateway_charge_adjustments.created_at";
    let rows = super::adjustments::with_adjustments(
        connection
            .table(TABLE)
            .use_write_pdo()
            .join_columns(
                "ai_gateway_usage",
                "ai_gateway_charges.attempt_id",
                "=",
                "ai_gateway_usage.id",
            )
            .select([
                "ai_gateway_charges.attempt_id",
                "ai_gateway_charges.direction",
                "ai_gateway_charges.currency",
                "ai_gateway_charges.amount",
                FINISHED,
            ]),
    )
    .where_nested(|conditions| {
        conditions
            .r#where(FINISHED, ">=", start)
            .r#where(FINISHED, "<", end)
    })
    .or_where_nested(|conditions| {
        conditions
            .r#where(ADJUSTED, ">=", start)
            .r#where(ADJUSTED, "<", end)
    })
    .get_rows()
    .await?;
    let mut totals = BTreeMap::new();
    let mut base_entries = BTreeSet::new();
    for row in &rows {
        let Some(currency) = optional_text(row, "currency")? else {
            continue;
        };
        let direction = text(row, "direction")?;
        let total = totals
            .entry((currency.clone(), direction.clone()))
            .or_insert_with(|| Total {
                currency,
                direction: direction.clone(),
                base: Amount::ZERO,
                debits: Amount::ZERO,
                credits: Amount::ZERO,
                net: Amount::ZERO,
                pending: 0,
            });
        if integer(row, "finished_at")?.is_some_and(|at| (start..end).contains(&at))
            && base_entries.insert((text(row, "attempt_id")?, direction))
        {
            if let Some(amount) = optional_text(row, "amount")? {
                total.base = total.base.add(Amount::ledger(&amount)?)?;
            } else {
                total.pending += 1;
            }
        }
        if integer(row, "adjustment_created_at")?.is_some_and(|at| (start..end).contains(&at)) {
            let amount = Amount::ledger(&text(row, "adjustment_amount")?)?;
            match text(row, "adjustment_kind")?.as_str() {
                "debit" => total.debits = total.debits.add(amount)?,
                "credit" => total.credits = total.credits.add(amount)?,
                _ => return Err(DatabaseError::InvalidScalar),
            }
        }
    }
    totals
        .into_values()
        .map(|mut total| {
            total.net = total.base.add(total.debits)?.difference(total.credits)?;
            Ok(total)
        })
        .collect()
}
