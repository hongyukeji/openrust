use crate::{Block, Field, Page, ToolForm};
use openrust::{
    http::{HttpError, HttpFuture, Request},
    support::facades::Db,
};
use openrust_cashier::{BillingStore, Error, Subscription, facades::Cashier};
use serde_json::Value;
use std::marker::PhantomData;

/// 对表单操作所涉及的账单主体重新鉴权。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CashierOperation {
    Subscription,
    Invoice,
    Synchronize,
}

/// 仅返回已完成业务归属检查的计费主体。驱动名和主体键来自宿主。
pub trait CashierScope: Send + Sync + 'static {
    const PATH: &'static str = "cashier-billing";
    const DATABASE: Option<&'static str> = None;
    const DRIVERS: &'static [&'static str];

    fn authorize<'a>(
        request: &'a mut Request,
        reference: &'a str,
        operation: CashierOperation,
    ) -> HttpFuture<'a, Result<CashierAccount, HttpError>>;
}

pub struct CashierAccount {
    pub driver: String,
    pub owner: String,
}

pub struct CashierBilling<S>(PhantomData<S>);

impl<S: CashierScope> Page for CashierBilling<S> {
    const PATH: &'static str = S::PATH;
    const LABEL: &'static str = "订阅与账单";
    const FORM: Option<ToolForm> = Some(ToolForm {
        fields: &[
            Field::new("operation", "操作")
                .options(&[
                    ("subscription", "查看订阅"),
                    ("invoice", "查看账单"),
                    ("synchronize", "向渠道核对订阅"),
                ])
                .writable("required|string|in:subscription,invoice,synchronize"),
            Field::new("reference", "业务主体编号").writable("required|string|max:128"),
            Field::new("name", "订阅名称").writable("nullable|string|max:128"),
            Field::new("invoice", "账单编号").writable("nullable|string|max:128"),
        ],
        handle: handle::<S>,
    });
    fn blocks(_: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
        Box::pin(async {
            let channels = S::DRIVERS
                .iter()
                .map(|&driver| {
                    let state = match Cashier::driver(driver) {
                        Ok(client) => client.provider().as_str().to_owned(),
                        Err(_) => "配置不可用".into(),
                    };
                    (driver.into(), state)
                })
                .collect();
            Ok(vec![Block::Details {
                title: "计费渠道".into(),
                items: channels,
            }])
        })
    }
}

fn handle<S: CashierScope>(
    request: &mut Request,
    input: Value,
) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
    Box::pin(async move {
        let operation = match input["operation"].as_str() {
            Some("subscription") => CashierOperation::Subscription,
            Some("invoice") => CashierOperation::Invoice,
            Some("synchronize") => CashierOperation::Synchronize,
            _ => return Err(openrust::abort(422).into()),
        };
        let reference = super::billing_input(&input["reference"])?;
        let account = S::authorize(request, reference, operation).await?;
        if !S::DRIVERS.contains(&account.driver.as_str()) {
            return Err(HttpError::NotFound);
        }
        let client = Cashier::driver(&account.driver).map_err(error)?;
        let store = BillingStore::new(Db::connection(S::DATABASE)?);
        if operation == CashierOperation::Invoice {
            let id = super::billing_input(&input["invoice"])?;
            let invoice = store
                .invoice(&client, &account.owner, id)
                .await
                .map_err(error)?
                .ok_or(HttpError::NotFound)?;
            return Ok(vec![Block::Details {
                title: "账单".into(),
                items: vec![
                    ("编号".into(), invoice.id),
                    ("状态".into(), invoice.status),
                    (
                        "账单金额（最小单位）".into(),
                        format!("{} {}", invoice.total, invoice.currency),
                    ),
                ],
            }]);
        }

        let name = input["name"].as_str().unwrap_or("default");
        let subscription = store
            .subscription(&client, &account.owner, name)
            .await
            .map_err(error)?
            .ok_or(HttpError::NotFound)?;
        let subscription = if operation == CashierOperation::Synchronize {
            store
                .sync_subscription(&client, &account.owner, &subscription.id)
                .await
                .map_err(error)?
        } else {
            subscription
        };
        Ok(subscription_blocks(subscription))
    })
}

fn subscription_blocks(subscription: Subscription) -> Vec<Block> {
    vec![
        Block::Details {
            title: "订阅".into(),
            items: vec![
                ("编号".into(), subscription.id),
                ("名称".into(), subscription.name),
                ("状态".into(), subscription.status),
            ],
        },
        Block::Details {
            title: "订阅价格".into(),
            items: subscription
                .items
                .into_iter()
                .map(|item| {
                    (
                        item.price,
                        item.quantity
                            .map_or_else(|| "按量".into(), |units| units.to_string()),
                    )
                })
                .collect(),
        },
    ]
}

fn error(error: Error) -> HttpError {
    match error {
        Error::NotFound | Error::Ownership => HttpError::NotFound,
        Error::InvalidInput(_) => openrust::abort(422).into(),
        Error::EventConflict | Error::OutcomeUnknown => openrust::abort(409).into(),
        other => super::super::operations::unavailable(other),
    }
}
