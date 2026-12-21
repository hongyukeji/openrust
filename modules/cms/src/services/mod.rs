pub(crate) mod assets;
mod catalog;
pub(crate) mod composition;
mod contact;
pub(crate) mod delivery;
pub(crate) mod locales;
pub(crate) mod models;
pub(crate) mod navigation;
pub(crate) mod publication;
pub(crate) mod relations;
pub(crate) mod schedules;
pub(crate) mod site;
pub(crate) mod urls;
mod vacancy;
pub(crate) mod validation;
pub(crate) mod versions;

use openrust::{
    http::HttpError,
    support::{MessageBag, facades::Lang},
    validation::ValidationException,
};
fn invalid(resource: &str, field: &str, reason: &str) -> HttpError {
    let mut errors = MessageBag::default();
    let key = format!("cms::admin.{resource}.errors.{reason}");
    let message = match Lang::get(&key, &Default::default(), None) {
        Ok(text) => text,
        Err(error) => return error.into(),
    };
    errors.add(field, message);
    HttpError::Validation(Box::new(ValidationException::new(errors)))
}
pub(crate) mod forms;
pub(crate) mod themes;
