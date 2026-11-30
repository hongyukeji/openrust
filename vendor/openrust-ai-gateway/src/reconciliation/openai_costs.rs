use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

use openrust::{
    console::ConsoleError,
    database::{Connection, query::Record},
    support::{Str, facades::Http},
};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use crate::{
    aggregate_costs::CostTotal,
    billing::Amount,
    localization::{error as localized_error, error_with},
    managed_keys::text,
};

use super::{CostReport, valid};

const ENDPOINT: &str = "https://api.openai.com/v1/organization/costs";
const CHECKPOINTS: &str = "ai_gateway_cost_pull_checkpoints";
pub(crate) const DAY: i64 = 86_400;

#[derive(Deserialize)]
struct Page {
    data: Vec<Bucket>,
    has_more: bool,
    next_page: Option<String>,
}

#[derive(Deserialize)]
struct Bucket {
    start_time: i64,
    end_time: i64,
    results: Vec<Cost>,
}

#[derive(Deserialize)]
struct Cost {
    project_id: Option<String>,
    amount: MonetaryValue,
}

#[derive(Deserialize)]
struct MonetaryValue {
    currency: String,
    value: Box<RawValue>,
}

#[derive(Default, Deserialize, Serialize)]
struct Checkpoint {
    totals: BTreeMap<String, i128>,
    seen: BTreeSet<String>,
    cursor: Option<String>,
    done: bool,
}

pub(crate) struct Pull<'a> {
    pub(crate) token: &'a str,
    pub(crate) project: &'a str,
    pub(crate) provider: &'a str,
    pub(crate) day: i64,
    pub(crate) revision: i64,
    pub(crate) complete: bool,
    pub(crate) restart: bool,
}

fn invalid() -> ConsoleError {
    ConsoleError::new(localized_error(
        "billing_upstream_invalid",
        "OpenAI 组织成本报表包含无效时间桶、项目或金额",
    ))
}

// 按供应商 JSON 原始数字计算，避免经过二进制浮点数。
fn signed_amount(value: &str) -> Option<Amount> {
    let (negative, value) = value
        .strip_prefix('-')
        .map_or((false, value), |v| (true, v));
    let (digits, exponent) = match value.split_once(['e', 'E']) {
        Some((digits, exponent)) => (digits, exponent.parse::<i32>().ok()?),
        None => (value, 0),
    };
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    let digits = format!("{whole}{fraction}");
    let digits = digits.trim_start_matches('0').trim_end_matches('0');
    if digits.is_empty() {
        return Some(Amount::ZERO);
    }
    let trailing = whole
        .bytes()
        .chain(fraction.bytes())
        .rev()
        .take_while(|byte| *byte == b'0')
        .count();
    let scale = 12_i32
        .checked_add(exponent)?
        .checked_sub(i32::try_from(fraction.len()).ok()?)?
        .checked_add(i32::try_from(trailing).ok()?)?;
    let atoms = digits
        .parse::<i128>()
        .ok()?
        .checked_mul(10_i128.checked_pow(u32::try_from(scale).ok()?)?)?;
    let atoms = if negative { -atoms } else { atoms };
    Some(Amount::from_wide_atoms(atoms))
}

pub(crate) async fn fetch_and_import(
    connection: &Connection,
    pull: Pull<'_>,
    actor: String,
) -> Result<super::ImportResult, ConsoleError> {
    let Pull {
        token,
        project,
        provider,
        day,
        revision,
        complete,
        restart,
    } = pull;
    let end = day.checked_add(DAY).ok_or_else(invalid)?;
    let id = super::fingerprint(&(project, provider, day, revision, complete));
    let storage_error = |_| {
        ConsoleError::new(localized_error(
            "billing_checkpoint_storage_failed",
            "无法保存或读取组织成本分页断点",
        ))
    };
    let row = || {
        connection
            .table(CHECKPOINTS)
            .use_write_pdo()
            .r#where("id", "=", id.as_str())
    };
    let mut restart = restart;
    let (totals, version) = loop {
        let mut version = Str::ulid().to_string();
        let mut checkpoint = if let Some(saved) = row().first().await.map_err(storage_error)? {
            version = text(&saved, "version").map_err(storage_error)?;
            serde_json::from_str::<Checkpoint>(&text(&saved, "payload").map_err(storage_error)?)
                .map_err(|_| {
                    ConsoleError::new(localized_error(
                        "billing_checkpoint_invalid",
                        "组织成本分页断点内容无效",
                    ))
                })?
        } else {
            let empty = Checkpoint::default();
            let payload = serde_json::to_string(&empty).map_err(|_| invalid())?;
            let inserted = row()
                .insert_or_ignore(&[Record::from([
                    ("id".into(), id.as_str().into()),
                    ("version".into(), version.as_str().into()),
                    ("payload".into(), payload.into()),
                ])])
                .await
                .map_err(storage_error)?;
            if inserted == 0 {
                continue;
            }
            empty
        };
        if restart && (checkpoint.done || checkpoint.cursor.is_some()) {
            let removed = row()
                .r#where("version", "=", version.as_str())
                .delete()
                .await
                .map_err(storage_error)?;
            restart = removed == 0;
            continue;
        }
        restart = false;
        if checkpoint.done {
            break (checkpoint.totals, version);
        }
        let parameters = [
            ("start_time".into(), day.to_string()),
            ("end_time".into(), end.to_string()),
            ("bucket_width".into(), "1d".into()),
            ("project_ids[]".into(), project.into()),
            ("group_by[]".into(), "project_id".into()),
        ];
        let request = Http::pending_request()
            .map_err(|_| {
                ConsoleError::new(localized_error(
                    "billing_upstream_client_failed",
                    "无法初始化组织报表客户端",
                ))
            })?
            .with_token(token)
            .timeout(Duration::from_secs(20))
            .without_redirecting()
            .max_response_bytes(4 * 1024 * 1024)
            .with_query_parameters(parameters);
        let request = match checkpoint.cursor.take() {
            Some(cursor) => request.with_query_parameters([("page".into(), cursor)]),
            None => request,
        };
        let response = request.get(ENDPOINT).await.map_err(|_| {
            ConsoleError::new(localized_error(
                "billing_upstream_fetch_failed",
                "无法读取 OpenAI 组织成本报表",
            ))
        })?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            return Err(ConsoleError::new(error_with(
                "billing_upstream_status",
                &[("status".into(), status.to_string())].into(),
                &format!("OpenAI 组织成本接口返回 {status}"),
            )));
        }
        let page: Page = response.json().map_err(|_| invalid())?;
        for bucket in page.data {
            if bucket.start_time != day || bucket.end_time != end {
                return Err(invalid());
            }
            for cost in bucket.results {
                if cost.project_id.as_deref() != Some(project)
                    || cost.amount.currency.len() != 3
                    || !cost
                        .amount
                        .currency
                        .bytes()
                        .all(|byte| byte.is_ascii_alphabetic())
                {
                    return Err(invalid());
                }
                let amount = signed_amount(cost.amount.value.get()).ok_or_else(invalid)?;
                let total = checkpoint
                    .totals
                    .entry(cost.amount.currency.to_ascii_uppercase())
                    .or_default();
                *total = total.checked_add(amount.wide_atoms()).ok_or_else(invalid)?;
            }
        }
        match (page.has_more, page.next_page) {
            (false, None) => checkpoint.done = true,
            (true, Some(next))
                if valid(&next, 4096)
                    && checkpoint.seen.len() < 180
                    && checkpoint.seen.insert(next.clone()) =>
            {
                checkpoint.cursor = Some(next);
            }
            _ => {
                return Err(ConsoleError::new(localized_error(
                    "billing_upstream_cursor_invalid",
                    "OpenAI 组织成本报表分页游标无效",
                )));
            }
        }
        let payload = serde_json::to_string(&checkpoint).map_err(|_| invalid())?;
        row()
            .r#where("version", "=", version.as_str())
            .update(Record::from([
                ("version".into(), Str::ulid().to_string().into()),
                ("payload".into(), payload.into()),
            ]))
            .await
            .map_err(storage_error)?;
    };
    let totals = totals
        .into_iter()
        .map(|(currency, amount)| {
            CostTotal::organization_cost(provider, currency, Amount::from_wide_atoms(amount))
        })
        .collect();
    let report = CostReport {
        source: "openai-organization-costs".into(),
        statement_id: super::fingerprint(&(project, provider)),
        revision,
        complete,
        starts_at: day,
        ends_at: end,
        page: None,
        entries: Vec::new(),
        totals,
    };
    let imported = super::import(connection, report, actor)
        .await
        .map_err(|error| match error {
            openrust::database::DatabaseError::InvalidQuery(reason) => ConsoleError::new(reason),
            _ => ConsoleError::new(localized_error("billing_import_failed", "无法导入网关账单")),
        })?;
    row()
        .r#where("version", "=", version.as_str())
        .delete()
        .await
        .map_err(storage_error)?;
    Ok(imported)
}
