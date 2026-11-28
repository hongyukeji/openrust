use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

use openrust::{console::ConsoleError, support::facades::Http};
use serde::Deserialize;
use serde_json::value::RawValue;

use crate::{aggregate_costs::CostTotal, billing::Amount};

use super::{CostReport, valid};

const ENDPOINT: &str = "https://api.openai.com/v1/organization/costs";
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

fn invalid() -> ConsoleError {
    ConsoleError::new("OpenAI 组织成本报表包含无效时间桶、项目或金额")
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

pub(crate) async fn fetch(
    token: &str,
    project: &str,
    provider: &str,
    day: i64,
    revision: i64,
    complete: bool,
) -> Result<CostReport, ConsoleError> {
    let end = day.checked_add(DAY).ok_or_else(invalid)?;
    let mut totals = BTreeMap::<String, Amount>::new();
    let mut seen = BTreeSet::new();
    let mut cursor = None;
    loop {
        let parameters = [
            ("start_time".into(), day.to_string()),
            ("end_time".into(), end.to_string()),
            ("bucket_width".into(), "1d".into()),
            ("project_ids[]".into(), project.into()),
            ("group_by[]".into(), "project_id".into()),
        ];
        let request = Http::pending_request()
            .map_err(|_| ConsoleError::new("无法初始化组织报表客户端"))?
            .with_token(token)
            .timeout(Duration::from_secs(20))
            .without_redirecting()
            .max_response_bytes(4 * 1024 * 1024)
            .with_query_parameters(parameters);
        let request = match cursor.take() {
            Some(cursor) => request.with_query_parameters([("page".into(), cursor)]),
            None => request,
        };
        let response = request
            .get(ENDPOINT)
            .await
            .map_err(|_| ConsoleError::new("无法读取 OpenAI 组织成本报表"))?;
        if !response.status().is_success() {
            return Err(ConsoleError::new(format!(
                "OpenAI 组织成本接口返回 {}",
                response.status().as_u16()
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
                let total = totals
                    .entry(cost.amount.currency.to_ascii_uppercase())
                    .or_insert(Amount::ZERO);
                *total = total.add(amount).map_err(|_| invalid())?;
            }
        }
        match (page.has_more, page.next_page) {
            (false, None) => break,
            (true, Some(next))
                if valid(&next, 4096) && seen.len() < 180 && seen.insert(next.clone()) =>
            {
                cursor = Some(next);
            }
            _ => return Err(ConsoleError::new("OpenAI 组织成本报表分页游标无效")),
        }
    }
    let totals = totals
        .into_iter()
        .map(|(currency, amount)| CostTotal::organization_cost(provider, currency, amount))
        .collect();
    Ok(CostReport {
        source: "openai-organization-costs".into(),
        statement_id: super::fingerprint(&(project, provider)),
        revision,
        complete,
        starts_at: day,
        ends_at: end,
        page: None,
        entries: Vec::new(),
        totals,
    })
}
