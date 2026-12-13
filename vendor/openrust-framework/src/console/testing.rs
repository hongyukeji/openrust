use std::{cell::RefCell, collections::VecDeque, future::Future};

use serde_json::Value;
use zeroize::Zeroizing;

use super::{ConsoleError, ConsoleQuestionError, Question, QuestionKind};

pub(crate) enum Answer {
    Text(String),
    Confirmation(bool),
    Choice(Value),
    Multiple(Vec<Value>),
    Password(Zeroizing<String>),
}

impl Answer {
    fn matches(&self, question: &Question) -> bool {
        match (self, question.get_kind()) {
            (Self::Text(_), QuestionKind::Text) => !question.is_hidden(),
            (Self::Password(_), QuestionKind::Text) => question.is_hidden(),
            (Self::Confirmation(_), QuestionKind::Confirmation)
            | (
                Self::Choice(_),
                QuestionKind::Choice {
                    multiselect: false, ..
                },
            )
            | (
                Self::Multiple(_),
                QuestionKind::Choice {
                    multiselect: true, ..
                },
            ) => true,
            _ => false,
        }
    }
}

pub(crate) struct ExpectedPrompt {
    pub question: String,
    pub answer: Answer,
}

struct Prompts {
    expected: VecDeque<ExpectedPrompt>,
    strict: bool,
    asked: Vec<String>,
    failures: Vec<String>,
}

tokio::task_local! {
    static PROMPTS: RefCell<Prompts>;
}

pub(crate) async fn script_prompts<T>(
    expected: Vec<ExpectedPrompt>,
    command: impl Future<Output = T>,
) -> (T, Vec<String>, Vec<String>) {
    let prompts = Prompts {
        strict: !expected.is_empty(),
        expected: expected.into(),
        asked: Vec::new(),
        failures: Vec::new(),
    };
    PROMPTS
        .scope(RefCell::new(prompts), async {
            let result = command.await;
            PROMPTS.with(|prompts| {
                let mut prompts = prompts.borrow_mut();
                let unasked = prompts
                    .expected
                    .drain(..)
                    .map(|prompt| format!("命令未询问预期问题 {:?}", prompt.question))
                    .collect::<Vec<_>>();
                prompts.failures.extend(unasked);
                (
                    result,
                    std::mem::take(&mut prompts.asked),
                    std::mem::take(&mut prompts.failures),
                )
            })
        })
        .await
}

pub(super) async fn scripted_answer(question: &Question) -> Option<Result<Value, ConsoleError>> {
    let next = PROMPTS
        .try_with(|prompts| {
            let mut prompts = prompts.borrow_mut();
            let label = question.get_question();
            prompts.asked.push(label.into());
            if !prompts.strict {
                return Ok(None);
            }
            match prompts.expected.front() {
                Some(expected) if expected.question != label => Err(format!(
                    "预期问题 {:?}，实际问题 {label:?}",
                    expected.question
                )),
                Some(expected) if !expected.answer.matches(question) => {
                    Err(format!("问题 {label:?} 的应答类型不匹配"))
                }
                Some(_) => Ok(prompts.expected.pop_front().map(|prompt| prompt.answer)),
                None => Err(format!("出现未预期的问题 {label:?}")),
            }
        })
        .ok()?;

    Some(match next {
        Err(message) => Err(prompt_failed(message)),
        Ok(Some(answer)) => match question.answer_for_test(answer).await {
            Ok(value) => Ok(value),
            Err(error) => {
                let label = question.get_question();
                let message = if question.is_hidden() {
                    format!("隐藏问题 {label:?} 拒绝了测试应答")
                } else {
                    format!("问题 {label:?} 拒绝了测试应答：{error}")
                };
                Err(prompt_failed(message))
            }
        },
        Ok(None) => {
            if question.get_default().is_none_or(Value::is_null) {
                Err(ConsoleError::from_source(
                    ConsoleQuestionError::MissingInput,
                ))
            } else {
                question.default_answer().await
            }
        }
    })
}

fn prompt_failed(message: String) -> ConsoleError {
    PROMPTS.with(|prompts| prompts.borrow_mut().failures.push(message.clone()));
    ConsoleError::new(message)
}
