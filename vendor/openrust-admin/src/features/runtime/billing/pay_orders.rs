use crate::{Block, Field, Page, ToolForm};
use openrust::{
    http::{HttpError, HttpFuture, Request},
    support::facades::Config,
};
use openrust_pay::{Amount, Error, ExpectedPayment, Refund, facades::Pay};
use serde_json::Value;
use std::marker::PhantomData;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PayOperation {
    Order,
    RefundStatus,
    Refund,
}

/// 从已鉴权的业务记录读取预期金额、商户和稳定退款单号。
pub struct PayOrder {
    pub merchant: String,
    pub payment: ExpectedPayment,
    pub refund: Option<Refund>,
}

/// 每次操作由宿主重新检查业务归属。退款操作应另外检查退款授权及可退余额。
pub trait PayScope: Send + Sync + 'static {
    const PATH: &'static str = "pay-orders";
    const MERCHANTS: &'static [&'static str];

    fn authorize<'a>(
        request: &'a mut Request,
        reference: &'a str,
        operation: PayOperation,
    ) -> HttpFuture<'a, Result<PayOrder, HttpError>>;
}

pub struct PayOrders<S>(PhantomData<S>);

impl<S: PayScope> Page for PayOrders<S> {
    const PATH: &'static str = S::PATH;
    const LABEL: &'static str = "支付订单";
    const FORM: Option<ToolForm> = Some(ToolForm {
        fields: &[
            Field::new("operation", "操作")
                .options(&[
                    ("order", "对账"),
                    ("refund-status", "查询退款"),
                    ("refund", "提交已授权退款"),
                ])
                .writable("required|string|in:order,refund-status,refund"),
            Field::new("reference", "业务记录编号").writable("required|string|max:128"),
        ],
        handle: handle::<S>,
    });

    fn blocks(_: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
        Box::pin(async {
            let config = Config::get("pay.drivers")?.unwrap_or_default();
            let items = S::MERCHANTS
                .iter()
                .map(|&merchant| {
                    (
                        merchant.into(),
                        config[merchant]["driver"]
                            .as_str()
                            .unwrap_or("未登记")
                            .to_owned(),
                    )
                })
                .collect();
            Ok(vec![Block::Details {
                title: "支付商户".into(),
                items,
            }])
        })
    }
}

fn handle<S: PayScope>(
    request: &mut Request,
    input: Value,
) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
    Box::pin(async move {
        let operation = match input["operation"].as_str() {
            Some("order") => PayOperation::Order,
            Some("refund-status") => PayOperation::RefundStatus,
            Some("refund") => PayOperation::Refund,
            _ => return Err(openrust::abort(422).into()),
        };
        let record = S::authorize(
            request,
            super::billing_input(&input["reference"])?,
            operation,
        )
        .await?;
        if !S::MERCHANTS.contains(&record.merchant.as_str()) {
            return Err(HttpError::NotFound);
        }
        let gateway = Pay::driver(&record.merchant).map_err(error)?;
        let order = &record.payment.out_trade_no;
        if operation == PayOperation::Order {
            let row = gateway.find(order).await.map_err(error)?;
            let amount = order_amount(&row);
            return Ok(vec![Block::Details {
                title: "订单对账".into(),
                items: vec![
                    ("订单编号".into(), order.clone()),
                    (
                        "渠道状态".into(),
                        status(&row, &["trade_state", "trade_status"]),
                    ),
                    (
                        "本地金额（分）".into(),
                        record.payment.amount.fen().to_string(),
                    ),
                    (
                        "渠道金额（分）".into(),
                        amount.map_or("待核对".into(), |value| value.fen().to_string()),
                    ),
                    (
                        "金额对账".into(),
                        match amount {
                            Some(value) if value == record.payment.amount => "一致",
                            Some(_) => "不一致",
                            None => "待核对",
                        }
                        .into(),
                    ),
                ],
            }]);
        }

        let refund = record.refund.ok_or(HttpError::NotFound)?;
        if refund.out_trade_no != *order || refund.total != record.payment.amount {
            return Err(openrust::abort(409).into());
        }
        let row = if operation == PayOperation::Refund {
            let original = gateway.find(order).await.map_err(error)?;
            if order_amount(&original) != Some(record.payment.amount)
                || !matches!(
                    status(&original, &["trade_state", "trade_status"]).as_str(),
                    "SUCCESS" | "TRADE_SUCCESS" | "TRADE_FINISHED"
                )
            {
                return Err(openrust::abort(409).into());
            }
            gateway.refund(&refund).await
        } else {
            gateway.find_refund(order, &refund.out_refund_no).await
        }
        .map_err(error)?;
        Ok(vec![Block::Details {
            title: "退款记录".into(),
            items: vec![
                ("订单编号".into(), order.clone()),
                ("退款编号".into(), refund.out_refund_no),
                ("申请金额（分）".into(), refund.amount.fen().to_string()),
                (
                    "渠道状态".into(),
                    status(&row, &["status", "refund_status"]),
                ),
            ],
        }])
    })
}

fn order_amount(row: &Value) -> Option<Amount> {
    if row["amount"]["currency"] == "CNY" {
        row["amount"]["total"]
            .as_i64()
            .and_then(|value| Amount::from_fen(value).ok())
    } else {
        row["total_amount"]
            .as_str()
            .and_then(|value| Amount::from_yuan(value).ok())
    }
}

fn status(row: &Value, names: &[&str]) -> String {
    names
        .iter()
        .find_map(|&name| row[name].as_str())
        .filter(|state| {
            !state.is_empty()
                && state.len() <= 48
                && state.bytes().all(|c| c.is_ascii_uppercase() || c == b'_')
        })
        .unwrap_or("待核对")
        .into()
}

fn error(error: Error) -> HttpError {
    match error {
        Error::OutcomeUnknown | Error::OrderMismatch | Error::NotificationConflict => {
            openrust::abort(409).into()
        }
        Error::InvalidInput(_) => openrust::abort(422).into(),
        other => super::super::operations::unavailable(other),
    }
}
