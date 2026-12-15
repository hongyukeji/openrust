use std::fmt;

use crate::support::MessageBag;

/// A validation rejection with the ordered field errors.
#[derive(Clone, Debug)]
pub struct ValidationException {
    errors: MessageBag,
    message: String,
    error_bag: Option<String>,
    typed_input: bool,
    redirect_target: Option<String>,
    redirect: bool,
    status: crate::http::StatusCode,
}

impl ValidationException {
    pub fn new(errors: MessageBag) -> Self {
        Self::localized(errors, None)
    }

    pub(super) fn localized(
        errors: MessageBag,
        localizer: Option<&crate::localization::Localizer>,
    ) -> Self {
        let message = Self::summarize(&errors, localizer);
        Self {
            errors,
            message,
            error_bag: None,
            typed_input: false,
            redirect_target: None,
            redirect: true,
            status: crate::http::StatusCode::UNPROCESSABLE_ENTITY,
        }
    }

    pub(super) fn summarize(
        errors: &MessageBag,
        localizer: Option<&crate::localization::Localizer>,
    ) -> String {
        const DEFAULT: &str = "The given data was invalid.";
        let translated = |key, replacements: &std::collections::BTreeMap<String, String>| {
            localizer.and_then(|localizer| localizer.string(key, replacements, None).ok())
        };
        let mut message = errors.first(None, None);
        if message.is_empty() {
            message = translated(DEFAULT, &Default::default()).unwrap_or_else(|| DEFAULT.into());
        }
        let more = errors.len().saturating_sub(1);
        if more > 0 {
            let key = if more == 1 {
                "(and :count more error)"
            } else {
                "(and :count more errors)"
            };
            let replacements =
                std::collections::BTreeMap::from([("count".into(), more.to_string())]);
            let suffix = translated(key, &replacements)
                .unwrap_or_else(|| key.replace(":count", &more.to_string()));
            message.push(' ');
            message.push_str(&suffix);
        }
        message
    }

    pub fn error_bag(&mut self, name: impl Into<String>) -> &mut Self {
        self.error_bag = Some(name.into());
        self
    }

    /// 显式指定错误所属的表单。
    pub fn for_form(mut self, name: impl Into<String>) -> Self {
        self.error_bag(name);
        self
    }

    pub fn redirect_to(&mut self, path: impl Into<String>) -> &mut Self {
        self.redirect_target = Some(path.into());
        self
    }

    pub(crate) fn selected_error_bag(&self) -> Option<&str> {
        self.error_bag.as_deref()
    }

    pub(super) fn with_input_form(mut self, form: Option<String>) -> Self {
        self.set_input_form(form);
        self
    }

    pub(super) fn set_input_form(&mut self, form: Option<String>) {
        self.error_bag = form;
        self.typed_input = true;
    }

    pub(crate) fn is_typed_input(&self) -> bool {
        self.typed_input
    }

    pub(crate) fn redirect_target(&self) -> Option<&str> {
        self.redirect_target.as_deref()
    }

    pub(crate) fn render_inline(mut self) -> Self {
        self.redirect = false;
        self
    }

    pub(crate) fn should_redirect(&self) -> bool {
        self.redirect
    }

    /// Selects the status used by the JSON validation response.
    pub fn status(&mut self, status: crate::http::StatusCode) -> &mut Self {
        self.status = status;
        self
    }

    pub fn status_code(&self) -> crate::http::StatusCode {
        self.status
    }

    pub fn errors(&self) -> &MessageBag {
        &self.errors
    }
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for ValidationException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ValidationException {}
