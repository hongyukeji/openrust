pub(crate) mod catalog;
pub(crate) mod menus;
#[cfg(feature = "ui")]
pub(crate) mod ui;
#[cfg(feature = "activitylog")]
pub use super::audit::{
    ActionInfo, OperationResults, ScopeInfo, index as audit_index, latest_logins,
};
pub use super::profile::{devices, editable, logout_others, password, password_path, show, update};
#[cfg(feature = "excel")]
pub use super::resources::excel::download;
pub use super::resources::{
    Registry, abilities, bulk_ids, dashboard, pagination, valid_path, visible,
};
pub use super::roles::new_user_values;
pub use super::session::{allowed, login_fields};
#[cfg(feature = "settings")]
pub use super::settings::index as settings_index;
pub use super::{api_group, me, register_resources};

use openrust::http::{HttpError, Request};

pub(crate) fn filter_date(
    request: &Request,
    key: &str,
) -> Result<Option<jiff::civil::Date>, HttpError> {
    request
        .query(Some(key))?
        .map(|value| {
            let text = value.as_str().ok_or_else(|| openrust::abort(422))?;
            text.parse::<jiff::civil::Date>()
                .ok()
                .filter(|d| d.year() >= 1 && d.to_string() == text)
                .ok_or_else(|| openrust::abort(422).into())
        })
        .transpose()
}
