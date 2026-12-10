use crate::support::MessageBag;

pub(super) const MAX_FAILED_FIELDS: usize = 1_000;
pub(super) const MAX_ERROR_BYTES: usize = 256 * 1024;

/// 按 UTF-8 计算已保留字段和消息的字节数，同一字段的键只计一次。
#[derive(Default)]
pub(super) struct ErrorBudget {
    bytes: usize,
}

impl ErrorBudget {
    pub(super) fn from_errors(errors: &MessageBag) -> Self {
        let bytes = errors
            .messages()
            .iter()
            .map(|(field, messages)| field.len() + messages.iter().map(String::len).sum::<usize>())
            .sum();
        Self { bytes }
    }

    pub(super) fn is_full(&self, errors: &MessageBag) -> bool {
        errors.messages().len() >= MAX_FAILED_FIELDS || self.bytes >= MAX_ERROR_BYTES
    }

    pub(super) fn add(&mut self, errors: &mut MessageBag, field: String, message: String) {
        if self.is_full(errors) {
            return;
        }
        match errors.messages().get(&field) {
            Some(messages) if messages.contains(&message) => return,
            Some(_) => {}
            None => self.bytes += field.len(),
        }
        self.bytes += message.len();
        errors.append(field, message);
    }
}
