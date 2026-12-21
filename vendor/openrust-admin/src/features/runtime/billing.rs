use openrust::http::HttpError;
use serde_json::Value;

#[cfg(feature = "cashier")]
pub(crate) mod cashier_billing;
#[cfg(feature = "pay")]
pub(crate) mod pay_orders;

fn billing_input(value: &Value) -> Result<&str, HttpError> {
    value
        .as_str()
        .map(str::trim)
        .filter(|value| !value.is_empty() && !value.chars().any(char::is_control))
        .ok_or_else(|| openrust::abort(422).into())
}
