use openrust::{
    contracts::{container::Container as _, foundation::Application as _},
    database::{DatabaseFuture, DatabaseResult, Db},
    foundation::Application,
    http::{HeaderMap, HttpError, HttpFuture, Request, Response},
    support::ProviderResult,
};
use openrust_admin::{
    CashierAccount, CashierBilling, CashierOperation, CashierScope, PayOperation, PayOrder,
    PayOrders, PayScope, register_page,
};
use openrust_cashier::{Billable, BillingStore, facades::Cashier};
use openrust_pay::{
    Amount, DriverNotification, Error, ExpectedPayment, Order, PayDriver, PayManager, Payment,
    Refund, Result, Scene,
};
use serde_json::{Value, json};
use std::{fs, path::PathBuf, sync::Arc};

struct Scope;

impl PayScope for Scope {
    const MERCHANTS: &'static [&'static str] = &["fixture"];

    fn authorize<'a>(
        _request: &'a mut Request,
        reference: &'a str,
        operation: PayOperation,
    ) -> HttpFuture<'a, std::result::Result<PayOrder, HttpError>> {
        Box::pin(async move {
            let sum = match reference {
                "payment-1" => 150,
                "amount-conflict" => 151,
                _ => return Err(HttpError::NotFound),
            };
            if operation == PayOperation::Refund
                && std::env::var_os("ADMIN_BILLING_FIXTURE_READ_ONLY").is_some()
            {
                return Err(openrust::abort(403).into());
            }
            let total = Amount::from_fen(sum).unwrap();
            Ok(PayOrder {
                merchant: "fixture".into(),
                payment: ExpectedPayment {
                    out_trade_no: "order-1".into(),
                    amount: total,
                },
                refund: Some(Refund {
                    out_trade_no: "order-1".into(),
                    out_refund_no: "refund-1".into(),
                    total,
                    amount: Amount::from_fen(40).unwrap(),
                    reason: None,
                }),
            })
        })
    }
}

impl CashierScope for Scope {
    const DRIVERS: &'static [&'static str] = &["fixture_stripe"];

    fn authorize<'a>(
        _request: &'a mut Request,
        reference: &'a str,
        operation: CashierOperation,
    ) -> HttpFuture<'a, std::result::Result<CashierAccount, HttpError>> {
        Box::pin(async move {
            if operation == CashierOperation::Synchronize
                && std::env::var_os("ADMIN_BILLING_FIXTURE_READ_ONLY").is_some()
            {
                return Err(openrust::abort(403).into());
            }
            let owner = match reference {
                "subscriber-1" => "customers:1",
                "subscriber-2" => "customers:2",
                _ => return Err(HttpError::NotFound),
            };
            Ok(CashierAccount {
                driver: "fixture_stripe".into(),
                owner: owner.into(),
            })
        })
    }
}

register_page!(PayOrders<Scope>);
register_page!(CashierBilling<Scope>);

pub(crate) fn register(app: &Application) -> ProviderResult {
    app.container()
        .make::<PayManager>()?
        .extend("admin_fixture", |profile| {
            let path = profile["receipt"]
                .as_str()
                .ok_or(Error::Configuration("receipt"))?;
            Ok(Arc::new(FixturePay(PathBuf::from(path))))
        })?;
    Ok(())
}

struct FixturePay(PathBuf);

impl PayDriver for FixturePay {
    fn pay<'a>(&'a self, _: Scene, _: &'a Order) -> HttpFuture<'a, Result<Payment>> {
        Box::pin(async { Err(Error::InvalidInput("fixture use")) })
    }

    fn find<'a>(&'a self, order: &'a str) -> HttpFuture<'a, Result<Value>> {
        Box::pin(async move {
            if order != "order-1" {
                return Err(Error::OrderMismatch);
            }
            Ok(
                json!({"trade_state":"SUCCESS","amount":{"total":150,"currency":"CNY"},
                "private":"provider-fixture-must-not-render"}),
            )
        })
    }

    fn close<'a>(&'a self, _: &'a str) -> HttpFuture<'a, Result<Value>> {
        Box::pin(async { Err(Error::InvalidInput("fixture use")) })
    }

    fn refund<'a>(&'a self, refund: &'a Refund) -> HttpFuture<'a, Result<Value>> {
        Box::pin(async move {
            if refund.out_trade_no != "order-1"
                || refund.out_refund_no != "refund-1"
                || refund.amount.fen() != 40
                || refund.total.fen() != 150
            {
                return Err(Error::OrderMismatch);
            }
            let snapshot = json!({"status":"SUCCESS","out_refund_no":refund.out_refund_no,
                "amount":{"refund":refund.amount.fen(),"total":refund.total.fen()}});
            match fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&self.0)
            {
                Ok(file) => {
                    serde_json::to_writer(file, &snapshot).map_err(|_| Error::OutcomeUnknown)?
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(_) => return Err(Error::OutcomeUnknown),
            }
            Ok(snapshot)
        })
    }

    fn find_refund<'a>(&'a self, order: &'a str, refund: &'a str) -> HttpFuture<'a, Result<Value>> {
        Box::pin(async move {
            if order != "order-1" || refund != "refund-1" {
                return Err(Error::OrderMismatch);
            }
            serde_json::from_slice(&fs::read(&self.0).map_err(|_| Error::OutcomeUnknown)?)
                .map_err(|_| Error::OutcomeUnknown)
        })
    }

    fn callback(&self, _: &HeaderMap, _: &[u8]) -> Result<DriverNotification> {
        // 本夹具只处理查询及退款，包内协议测试负责实际支付验签回调。
        Err(Error::Verification)
    }
}

pub(crate) fn attach(_: &mut Request) -> HttpFuture<'_, std::result::Result<Response, HttpError>> {
    Box::pin(async {
        let client = Cashier::driver("fixture_stripe").map_err(unavailable)?;
        let connection = Db::connection(None)?;
        connection
            .get_schema_builder()
            .create("billing_fixture_effects", |table| {
                table.string("event_id", 192).primary();
            })
            .await
            .map_err(unavailable)?;
        let billable = Billable::new(client, BillingStore::new(connection), "customers:1")
            .map_err(unavailable)?;
        billable
            .attach_customer("cus_fixture")
            .await
            .map_err(unavailable)?;
        Ok(Response::no_content())
    })
}

pub(crate) fn callback(
    request: &mut Request,
) -> HttpFuture<'_, std::result::Result<Response, HttpError>> {
    Box::pin(async move {
        let bytes = request.body_bytes().await?;
        let client = Cashier::driver("fixture_stripe").map_err(unavailable)?;
        let event = client
            .verify_webhook(request.headers(), &bytes)
            .map_err(|_| openrust::abort(400))?;
        BillingStore::new(Db::connection(None)?)
            .process(&client, &event, record_effect)
            .await
            .map_err(unavailable)?;
        Ok(Response::no_content())
    })
}

fn record_effect<'a>(
    tx: &'a mut openrust::database::Transaction,
    event: &'a openrust_cashier::VerifiedEvent,
) -> DatabaseFuture<'a, DatabaseResult<()>> {
    Box::pin(async move {
        tx.table("billing_fixture_effects")
            .insert(&[[("event_id".into(), event.id().to_owned().into())]
                .into_iter()
                .collect()])
            .await?;
        Ok(())
    })
}

fn unavailable(error: impl std::error::Error + Send + Sync + 'static) -> HttpError {
    HttpError::Internal {
        source: Box::new(error),
    }
}
