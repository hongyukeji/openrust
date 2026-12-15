use std::{cell::RefCell, collections::VecDeque, future::Future};

use serde_json::Value;
use zeroize::Zeroizing;

use super::{ConsoleError, ConsoleQuestionError, Question, QuestionKind};

pub(crate) enum Answer {
    Text(String),
    Confirmation(bool),
    Choice(Selection),
    Multiple(Vec<Selection>),
    Password(Zeroizing<String>),
}

pub(super) type Selection = Box<dyn std::any::Any + Send>;

pub(super) fn json_choice(answer: Selection) -> Result<Value, ConsoleError> {
    macro_rules! convert {
        ($($ty:ty),*) => {
            $(if let Some(value) = answer.downcast_ref::<$ty>() {
                return Ok(Value::from(value.clone()));
            })*
        };
    }
    convert!(
        Value,
        String,
        &'static str,
        bool,
        u8,
        u16,
        u32,
        u64,
        usize,
        i8,
        i16,
        i32,
        i64,
        isize,
        f32,
        f64
    );
    Err(ConsoleError::new("旧版选择题需要 JSON 应答"))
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

pub(super) fn take_answer(
    label: &str,
    no_interaction: bool,
    matches: impl FnOnce(&Answer) -> bool,
) -> Option<Result<Option<Answer>, ConsoleError>> {
    let next = PROMPTS
        .try_with(|prompts| {
            let mut prompts = prompts.borrow_mut();
            prompts.asked.push(label.into());
            if no_interaction || !prompts.strict {
                return Ok(None);
            }
            match prompts.expected.front() {
                Some(expected) if expected.question != label => Err(format!(
                    "预期问题 {:?}，实际问题 {label:?}",
                    expected.question
                )),
                Some(expected) if !matches(&expected.answer) => {
                    Err(format!("问题 {label:?} 的应答类型不匹配"))
                }
                Some(_) => Ok(prompts.expected.pop_front().map(|prompt| prompt.answer)),
                None => Err(format!("出现未预期的问题 {label:?}")),
            }
        })
        .ok()?;

    Some(next.map_err(prompt_failed))
}

pub(super) fn scripted_menu(
    label: &str,
    multiple: bool,
    no_interaction: bool,
) -> Option<Result<Option<Vec<Selection>>, ConsoleError>> {
    Some(
        take_answer(label, no_interaction, |answer| {
            matches!(
                (multiple, answer),
                (true, Answer::Multiple(_)) | (false, Answer::Choice(_))
            )
        })?
        .map(|answer| {
            answer.map(|answer| match answer {
                Answer::Choice(value) => vec![value],
                Answer::Multiple(values) => values,
                _ => unreachable!(),
            })
        }),
    )
}

pub(super) async fn scripted_answer(
    question: &Question,
    no_interaction: bool,
) -> Option<Result<Value, ConsoleError>> {
    Some(
        match take_answer(question.get_question(), no_interaction, |answer| {
            answer.matches(question)
        })? {
            Err(error) => Err(error),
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
        },
    )
}

pub(super) fn prompt_failed(message: String) -> ConsoleError {
    PROMPTS.with(|prompts| prompts.borrow_mut().failures.push(message.clone()));
    ConsoleError::new(message)
}
