use serde_json::Value;

use crate::http::{HttpError, Request};

impl Request {
    pub(crate) fn old_input_snapshot(&self) -> serde_json::Map<String, Value> {
        let Some(mut input @ Value::Object(_)) = self.input_snapshot() else {
            return Default::default();
        };
        self.sanitize_old_input(&mut input);
        match input {
            Value::Object(fields) => fields,
            _ => Default::default(),
        }
    }

    pub(crate) fn sanitize_old_input(&self, input: &mut Value) {
        use crate::contracts::container::Container as _;
        let exclusions = self
            .exceptions
            .as_ref()
            .and_then(std::sync::Weak::upgrade)
            .and_then(|owner| {
                owner
                    .make::<dyn crate::contracts::debug::ExceptionHandler>()
                    .ok()
            })
            .map(|handler| handler.flash_exclusions())
            .unwrap_or_default();
        crate::foundation::exceptions::sanitize_input(self, input, &exclusions);
    }

    /// Retrieves old input from the current session.
    pub fn old(&self, key: Option<&str>) -> Option<&Value> {
        self.session.as_ref()?.get_old_input(key)
    }

    /// Flashes the current input for the next request.
    pub async fn flash(&mut self) -> Result<(), HttpError> {
        self.session()?;
        let mut input = self.input(None).await?.unwrap_or_else(empty);
        self.sanitize_old_input(&mut input);
        Ok(self.session_mut()?.flash_input(input)?)
    }

    /// Flashes only the selected input paths.
    pub async fn flash_only(&mut self, keys: &[&str]) -> Result<(), HttpError> {
        self.session()?;
        let mut input = self.only_input(keys).await?;
        self.sanitize_old_input(&mut input);
        Ok(self.session_mut()?.flash_input(input)?)
    }

    /// Flashes the current input except for the supplied paths.
    pub async fn flash_except(&mut self, keys: &[&str]) -> Result<(), HttpError> {
        self.session()?;
        let mut input = self.except_input(keys).await?;
        self.sanitize_old_input(&mut input);
        Ok(self.session_mut()?.flash_input(input)?)
    }

    /// Replaces the old input with an empty flash value.
    pub fn flush(&mut self) -> Result<(), HttpError> {
        Ok(self.session_mut()?.flash_input(empty())?)
    }
}

fn empty() -> Value {
    Value::Array(Vec::new())
}
