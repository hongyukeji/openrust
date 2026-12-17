use serde_json::Value;

use crate::http::{HttpError, Request};

struct FlashBudget {
    bytes: usize,
    units: usize,
}

impl FlashBudget {
    fn copy(&mut self, key: usize, value: &Value) -> Option<Value> {
        let (units, bytes) = match value {
            Value::Object(fields) if !fields.is_empty() => (8, 0),
            Value::Array(items) if !items.is_empty() => (2, 0),
            Value::Object(_) | Value::Array(_) => (1, 0),
            Value::String(text) => (1, text.len()),
            Value::Number(number) => (1, number.to_string().len()),
            Value::Bool(false) => (1, 5),
            Value::Null | Value::Bool(true) => (1, 4),
        };
        let left = self.bytes.checked_sub(key.checked_add(bytes)?)?;
        self.units = self.units.checked_sub(units)?;
        self.bytes = left;
        match value {
            Value::Object(fields) => {
                let selected = self.fields(fields);
                (fields.is_empty() || !selected.is_empty()).then_some(Value::Object(selected))
            }
            Value::Array(items) => {
                // 不压缩下标，保持按路径脱敏时使用的原始位置。
                let mut selected = Vec::new();
                for item in items {
                    let Some(value) = self.copy(0, item) else {
                        break;
                    };
                    selected.push(value);
                }
                (items.is_empty() || !selected.is_empty()).then_some(Value::Array(selected))
            }
            _ => Some(value.clone()),
        }
    }

    fn fields(
        &mut self,
        fields: &serde_json::Map<String, Value>,
    ) -> serde_json::Map<String, Value> {
        let mut selected = serde_json::Map::new();
        for (key, value) in fields {
            if self.units == 0 {
                break;
            }
            if let Some(value) = self.copy(key.len(), value) {
                selected.insert(key.clone(), value);
            }
        }
        selected
    }
}

impl Request {
    pub(super) fn bounded_snapshot(&self) -> Option<Value> {
        let mut budget = FlashBudget {
            bytes: 256 * 1024,
            units: 4096,
        };
        self.snapshot_with(|value| match value {
            Value::Object(fields) => Value::Object(budget.fields(fields)),
            _ => budget.copy(0, value).unwrap_or_else(empty),
        })
    }

    pub(crate) fn old_input_snapshot(&self) -> serde_json::Map<String, Value> {
        let Some(mut input @ Value::Object(_)) = self.bounded_snapshot() else {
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
        let mut input = self.old_input().await?;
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
