use super::{
    CommandIo, CompletionCallback, ConsoleError, ConsoleFuture, ConsoleQuestionError, Question,
    testing::{self, Answer},
};
use std::{fmt, future::IntoFuture};

#[derive(Debug)]
#[non_exhaustive]
pub enum PromptError {
    Cancelled,
    NonInteractive(String),
    InvalidChoice { question: String, reason: String },
    InvalidAnswer { question: String, reason: String },
    InvalidConfiguration { question: String, reason: String },
    Io(std::io::Error),
}

impl fmt::Display for PromptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled => f.write_str("已取消输入"),
            Self::NonInteractive(question) => write!(
                f,
                "非交互模式下无法询问 {question:?}，请提供默认值或命令行参数"
            ),
            Self::InvalidChoice { question, reason } => {
                write!(f, "问题 {question:?} 的选项无效：{reason}")
            }
            Self::InvalidAnswer { question, reason } => {
                write!(f, "问题 {question:?} 的应答无效：{reason}")
            }
            Self::InvalidConfiguration { question, reason } => {
                write!(f, "问题 {question:?} 的配置无效：{reason}")
            }
            Self::Io(error) => fmt::Display::fmt(error, f),
        }
    }
}

impl std::error::Error for PromptError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<std::io::Error> for PromptError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<PromptError> for ConsoleError {
    fn from(error: PromptError) -> Self {
        Self::from_source(error)
    }
}

impl PromptError {
    pub(super) fn terminal(question: &str, error: ConsoleError) -> Self {
        if error.command_exit_code() == 130 {
            return Self::Cancelled;
        }
        let mut cause = std::error::Error::source(&error);
        while let Some(source) = cause {
            if source.downcast_ref::<ConsoleQuestionError>()
                == Some(&ConsoleQuestionError::MissingInput)
            {
                return Self::NonInteractive(question.into());
            }
            cause = source.source();
        }
        Self::Io(std::io::Error::other(error))
    }

    pub(super) fn scripted(self, scripted: bool) -> Self {
        if scripted {
            testing::prompt_failed(self.to_string());
        }
        self
    }
}

pub trait Suggest: Send + Sync + 'static {
    fn suggest(&self, input: &str) -> Vec<String>;
}

fn suggestions<S: AsRef<str>>(items: &[S], input: &str) -> Vec<String> {
    let prefix = input.to_lowercase();
    items
        .iter()
        .map(AsRef::as_ref)
        .filter(|item| item.to_lowercase().starts_with(&prefix))
        .map(str::to_owned)
        .collect()
}

impl<S: AsRef<str> + Send + Sync + 'static> Suggest for Vec<S> {
    fn suggest(&self, input: &str) -> Vec<String> {
        suggestions(self, input)
    }
}

impl<S: AsRef<str> + Send + Sync + 'static, const N: usize> Suggest for [S; N] {
    fn suggest(&self, input: &str) -> Vec<String> {
        suggestions(self, input)
    }
}

impl<F: Fn(&str) -> Vec<String> + Send + Sync + 'static> Suggest for F {
    fn suggest(&self, input: &str) -> Vec<String> {
        self(input)
    }
}

type Validate<T> = Box<dyn Fn(&T) -> Result<(), String> + Send + Sync>;
type Read<'a, T> = Box<
    dyn FnOnce(String, Options, Option<T>) -> ConsoleFuture<'a, Result<T, ConsoleError>>
        + Send
        + 'a,
>;

#[derive(Default)]
struct Options {
    multiline: bool,
    placeholder: Option<String>,
    completion: Option<CompletionCallback>,
}

#[must_use]
pub struct Prompt<'a, T> {
    question: String,
    default: Option<T>,
    required: bool,
    validator: Option<Validate<T>>,
    options: Options,
    read: Read<'a, T>,
    hidden: bool,
    no_interaction: bool,
}

#[must_use]
pub struct PasswordPrompt<'a>(Prompt<'a, String>);

impl<T> fmt::Debug for Prompt<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(if self.hidden {
            "PasswordPrompt"
        } else {
            "Prompt"
        })
        .field("question", &self.question)
        .finish_non_exhaustive()
    }
}

impl fmt::Debug for PasswordPrompt<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}

impl CommandIo<'_> {
    pub fn ask(&mut self, question: impl Into<String>) -> Prompt<'_, String> {
        self.text_prompt(question.into(), false)
    }

    pub fn password(&mut self, question: impl Into<String>) -> PasswordPrompt<'_> {
        PasswordPrompt(self.text_prompt(question.into(), true))
    }

    fn text_prompt(&mut self, question: String, hidden: bool) -> Prompt<'_, String> {
        Prompt::new(
            question,
            hidden,
            self.no_interaction(),
            Box::new(move |label, options, default| {
                Box::pin(async move {
                    if !self.can_prompt() {
                        return default.ok_or_else(missing);
                    }
                    let label = match options.placeholder {
                        Some(hint) => format!("{label} ({hint})"),
                        None => label,
                    };
                    // 隐藏提示的默认值不交给问题渲染器。
                    let mut question = Question::new(label, None)?;
                    question
                        .set_trimmable(false)
                        .set_multiline(options.multiline);
                    question.set_autocompleter_callback(options.completion)?;
                    if hidden {
                        question.set_hidden(true)?.set_hidden_fallback(false);
                    }
                    let answer = self.get_output().ask_question(&question).await?;
                    let text = answer.as_str().unwrap_or_default();
                    // 单行读取保留了提交用的行尾，密码及正文中的空白仍属于用户输入。
                    let text = if options.multiline {
                        text
                    } else {
                        text.strip_suffix("\r\n")
                            .or_else(|| text.strip_suffix('\n'))
                            .unwrap_or(text)
                    };
                    Ok(if text.is_empty() {
                        default.unwrap_or_default()
                    } else {
                        text.to_owned()
                    })
                })
            }),
        )
    }

    pub fn confirm(&mut self, question: impl Into<String>) -> Prompt<'_, bool> {
        Prompt::new(
            question.into(),
            false,
            self.no_interaction(),
            Box::new(move |label, _, default| {
                Box::pin(async move {
                    if !self.can_prompt() {
                        return default.ok_or_else(missing);
                    }
                    self.confirm_with(&label, default.unwrap_or(false)).await
                })
            }),
        )
    }
}

fn missing() -> ConsoleError {
    ConsoleError::from_source(ConsoleQuestionError::MissingInput)
}

impl<'a, T> Prompt<'a, T> {
    fn new(question: String, hidden: bool, no_interaction: bool, read: Read<'a, T>) -> Self {
        Self {
            question,
            hidden,
            no_interaction,
            read,
            validator: None,
            required: false,
            default: None,
            options: Options::default(),
        }
    }

    pub const fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    pub fn validate<E: ToString>(
        mut self,
        validator: impl Fn(&T) -> Result<(), E> + Send + Sync + 'static,
    ) -> Self {
        self.validator = Some(Box::new(move |answer| {
            validator(answer).map_err(|error| error.to_string())
        }));
        self
    }

    async fn run(
        self,
        accepts: impl FnOnce(&Answer) -> bool,
        decode: impl FnOnce(Answer, Option<T>) -> T,
        blank: impl FnOnce(&T) -> bool,
    ) -> Result<T, PromptError> {
        let script = testing::take_answer(&self.question, self.no_interaction, accepts)
            .transpose()
            .map_err(|error| PromptError::InvalidAnswer {
                question: self.question.clone(),
                reason: error.to_string(),
            })?;
        let scripted = matches!(script, Some(Some(_)));
        let fail = |reason: String| {
            PromptError::InvalidAnswer {
                question: self.question.clone(),
                reason,
            }
            .scripted(scripted)
        };
        if self.options.multiline && self.options.completion.is_some() {
            return Err(PromptError::InvalidConfiguration {
                question: self.question,
                reason: "多行输入不能同时使用自动补全".into(),
            }
            .scripted(scripted));
        }
        let absent = || PromptError::NonInteractive(self.question.clone());
        let value = match script {
            Some(Some(answer)) => decode(answer, self.default),
            Some(None) => self.default.ok_or_else(absent)?,
            None if self.no_interaction => self.default.ok_or_else(absent)?,
            None => (self.read)(self.question.clone(), self.options, self.default)
                .await
                .map_err(|error| PromptError::terminal(&self.question, error))?,
        };
        if self.required && blank(&value) {
            return Err(fail("必须提供有效应答".into()));
        }
        if let Some(check) = self.validator {
            check(&value).map_err(|message| {
                fail(if self.hidden {
                    "密码校验失败".into()
                } else {
                    message
                })
            })?;
        }
        Ok(value)
    }
}

impl Prompt<'_, String> {
    pub fn default(mut self, value: impl Into<String>) -> Self {
        self.default = Some(value.into());
        self
    }

    pub const fn multiline(mut self) -> Self {
        self.options.multiline = true;
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.options.placeholder = Some(placeholder.into());
        self
    }

    pub fn autocomplete(mut self, suggestions: impl Suggest) -> Self {
        self.options.completion = Some(CompletionCallback::sync(move |text| {
            Ok(suggestions.suggest(&text))
        }));
        self
    }
}

impl Prompt<'_, bool> {
    pub const fn default(mut self, value: bool) -> Self {
        self.default = Some(value);
        self
    }
}

impl PasswordPrompt<'_> {
    pub fn default(mut self, value: impl Into<String>) -> Self {
        self.0.default = Some(value.into());
        self
    }

    pub const fn required(mut self, required: bool) -> Self {
        self.0.required = required;
        self
    }

    pub fn validate<E: ToString>(
        mut self,
        validator: impl Fn(&String) -> Result<(), E> + Send + Sync + 'static,
    ) -> Self {
        self.0 = self.0.validate(validator);
        self
    }
}

impl<'a> IntoFuture for Prompt<'a, String> {
    type Output = Result<String, PromptError>;
    type IntoFuture = ConsoleFuture<'a, Self::Output>;
    fn into_future(self) -> Self::IntoFuture {
        let hidden = self.hidden;
        Box::pin(self.run(
            move |answer| {
                matches!(
                    (hidden, answer),
                    (true, Answer::Password(_)) | (false, Answer::Text(_))
                )
            },
            |answer, default| {
                let text = match answer {
                    Answer::Text(text) => text,
                    Answer::Password(mut secret) => std::mem::take(&mut *secret),
                    _ => unreachable!(),
                };
                if text.is_empty() {
                    default.unwrap_or_default()
                } else {
                    text
                }
            },
            |text| text.trim().is_empty(),
        ))
    }
}

impl<'a> IntoFuture for PasswordPrompt<'a> {
    type Output = Result<String, PromptError>;
    type IntoFuture = ConsoleFuture<'a, Self::Output>;
    fn into_future(self) -> Self::IntoFuture {
        self.0.into_future()
    }
}

impl<'a> IntoFuture for Prompt<'a, bool> {
    type Output = Result<bool, PromptError>;
    type IntoFuture = ConsoleFuture<'a, Self::Output>;
    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.run(
            |answer| matches!(answer, Answer::Confirmation(_)),
            |answer, _| match answer {
                Answer::Confirmation(value) => value,
                _ => unreachable!(),
            },
            |value| !*value,
        ))
    }
}
