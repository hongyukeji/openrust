use super::{CommandIo, PromptError, testing};
use std::{
    any::Any,
    future::{Future, IntoFuture},
    pin::Pin,
};

#[derive(Clone, Debug)]
pub struct Choice<T = String> {
    value: T,
    label: String,
    hint: Option<String>,
}

impl<T> Choice<T> {
    pub fn new(value: T, label: impl Into<String>) -> Self {
        Self {
            value,
            label: label.into(),
            hint: None,
        }
    }

    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

impl<S: AsRef<str>> From<S> for Choice {
    fn from(label: S) -> Self {
        Self::new(label.as_ref().to_owned(), label.as_ref())
    }
}

type Answer<'a, T> = Pin<Box<dyn Future<Output = Result<T, PromptError>> + Send + 'a>>;
type Ask<'a> = Box<
    dyn FnOnce(String, Vec<String>, bool, bool, Option<Vec<usize>>) -> Answer<'a, Vec<usize>>
        + Send
        + 'a,
>;
type Validator<T> = Box<dyn Fn(&[T]) -> Result<(), String> + Send + Sync>;

struct Menu<'a, T> {
    question: String,
    choices: Vec<Choice<T>>,
    default: Option<Vec<T>>,
    ask: Ask<'a>,
    searchable: bool,
    no_interaction: bool,
    required: Option<fn(&[T]) -> bool>,
    validator: Option<Validator<T>>,
}

#[must_use]
pub struct ChoicePrompt<'a, T>(Menu<'a, T>);
#[must_use]
pub struct MultiselectPrompt<'a, T>(Menu<'a, T>);

impl CommandIo<'_> {
    pub fn choice<T: Clone + Eq + Send + 'static>(
        &mut self,
        question: impl Into<String>,
        choices: impl IntoIterator<Item = impl Into<Choice<T>>>,
    ) -> ChoicePrompt<'_, T> {
        ChoicePrompt(self.menu(question.into(), choices))
    }

    pub fn multiselect<T: Clone + Eq + Send + 'static>(
        &mut self,
        question: impl Into<String>,
        choices: impl IntoIterator<Item = impl Into<Choice<T>>>,
    ) -> MultiselectPrompt<'_, T> {
        MultiselectPrompt(self.menu(question.into(), choices))
    }

    fn menu<T>(
        &mut self,
        question: String,
        choices: impl IntoIterator<Item = impl Into<Choice<T>>>,
    ) -> Menu<'_, T> {
        Menu {
            question,
            choices: choices.into_iter().map(Into::into).collect(),
            default: None,
            searchable: false,
            no_interaction: self.no_interaction(),
            required: None,
            validator: None,
            ask: Box::new(move |question, labels, multiple, searchable, default| {
                Box::pin(async move {
                    if !self.can_prompt() {
                        return default.ok_or(PromptError::NonInteractive(question));
                    }
                    let filter = if searchable {
                        self.ask_optional("筛选选项（留空显示全部）")
                            .await
                            .map_err(|error| PromptError::terminal(&question, error))?
                            .unwrap_or_default()
                            .to_lowercase()
                    } else {
                        String::new()
                    };
                    // 终端只传递编号；标签可以重复，选项值无需实现序列化。
                    let mut visible = Vec::new();
                    for (i, label) in labels.into_iter().enumerate() {
                        if label.to_lowercase().contains(&filter) {
                            visible.push(i);
                            let marker = if default.as_ref().is_some_and(|items| items.contains(&i))
                            {
                                "*"
                            } else {
                                " "
                            };
                            self.line(format!("{marker}[{}] {label}", i + 1));
                            self.ensure_written()?;
                        }
                    }
                    let Some(answer) = self
                        .ask_optional(&question)
                        .await
                        .map_err(|error| PromptError::terminal(&question, error))?
                        .filter(|s| !s.trim().is_empty())
                    else {
                        return default.ok_or(PromptError::NonInteractive(question));
                    };
                    if !multiple && answer.contains(',') {
                        return Err(PromptError::InvalidChoice {
                            question,
                            reason: "只能选择一个选项".into(),
                        });
                    }
                    answer
                        .split(',')
                        .map(|part| {
                            part.trim()
                                .parse::<usize>()
                                .ok()
                                .and_then(|n| n.checked_sub(1))
                                .filter(|i| visible.contains(i))
                                .ok_or_else(|| PromptError::InvalidChoice {
                                    question: question.clone(),
                                    reason: "选项编号无效".into(),
                                })
                        })
                        .collect()
                })
            }),
        }
    }
}

fn text(value: &dyn Any) -> Option<&str> {
    value
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| value.downcast_ref::<&str>().copied())
}

impl<T: Eq + Send + 'static> Menu<'_, T> {
    async fn run(self, multiple: bool) -> Result<Vec<T>, PromptError> {
        let Self {
            question,
            choices,
            default,
            ask,
            searchable,
            required,
            validator,
            no_interaction,
        } = self;
        let invalid = |reason: String| PromptError::InvalidChoice {
            question: question.clone(),
            reason,
        };
        if choices.is_empty()
            || choices
                .iter()
                .enumerate()
                .any(|(i, c)| choices[..i].iter().any(|other| c.value == other.value))
        {
            return Err(invalid("菜单不能为空，选项值必须唯一".into()));
        }
        let defaults = default
            .map(|values| {
                let mut indices = Vec::new();
                for value in values {
                    let i = choices
                        .iter()
                        .position(|c| c.value == value)
                        .filter(|i| !indices.contains(i))
                        .ok_or_else(|| invalid("菜单默认值不存在或重复".into()))?;
                    indices.push(i);
                }
                Ok::<_, PromptError>(indices)
            })
            .transpose()?;
        let script = testing::scripted_menu(&question, multiple, no_interaction)
            .transpose()
            .map_err(|error| invalid(error.to_string()))?;
        let scripted = matches!(script, Some(Some(_)));
        let rejected = |reason| {
            PromptError::InvalidAnswer {
                question: question.clone(),
                reason,
            }
            .scripted(scripted)
        };
        let indices = match script {
            Some(Some(answers)) => answers
                .into_iter()
                .map(|answer| {
                    choices
                        .iter()
                        .position(|c| {
                            answer.downcast_ref::<T>().is_some_and(|v| *v == c.value)
                                || text(&*answer).is_some_and(|v| text(&c.value) == Some(v))
                        })
                        .ok_or_else(|| invalid("应答不是有效的选项值".into()).scripted(true))
                })
                .collect::<Result<Vec<_>, _>>()?,
            Some(None) => defaults.ok_or_else(|| PromptError::NonInteractive(question.clone()))?,
            None if no_interaction => {
                defaults.ok_or_else(|| PromptError::NonInteractive(question.clone()))?
            }
            None => {
                let labels = choices
                    .iter()
                    .map(|c| match &c.hint {
                        Some(hint) => format!("{} ({hint})", c.label),
                        None => c.label.clone(),
                    })
                    .collect();
                ask(question.clone(), labels, multiple, searchable, defaults).await?
            }
        };
        let values: Vec<T> = choices
            .into_iter()
            .enumerate()
            .filter_map(|(i, choice)| indices.contains(&i).then_some(choice.value))
            .collect();
        if values.len() != indices.len() {
            return Err(invalid("不能重复选择同一个选项".into()).scripted(scripted));
        }
        if required.is_some_and(|missing| missing(&values)) {
            return Err(rejected("必须选择非空值".into()));
        }
        if let Some(validate) = validator {
            validate(&values).map_err(rejected)?;
        }
        Ok(values)
    }
}

impl<T> ChoicePrompt<'_, T> {
    pub fn default(mut self, value: impl Into<T>) -> Self {
        self.0.default = Some(vec![value.into()]);
        self
    }

    pub fn searchable(mut self) -> Self {
        self.0.searchable = true;
        self
    }

    pub fn required(mut self, required: bool) -> Self
    where
        T: AsRef<str>,
    {
        self.0.required = if required {
            Some(|items| items[0].as_ref().trim().is_empty())
        } else {
            None
        };
        self
    }

    pub fn validate<E: ToString>(
        mut self,
        validator: impl Fn(&T) -> Result<(), E> + Send + Sync + 'static,
    ) -> Self {
        self.0.validator = Some(Box::new(move |items| {
            validator(&items[0]).map_err(|e| e.to_string())
        }));
        self
    }
}

impl<T> MultiselectPrompt<'_, T> {
    pub fn default(mut self, values: impl IntoIterator<Item = impl Into<T>>) -> Self {
        self.0.default = Some(values.into_iter().map(Into::into).collect());
        self
    }

    pub fn searchable(mut self) -> Self {
        self.0.searchable = true;
        self
    }

    pub fn required(mut self, required: bool) -> Self {
        self.0.required = required.then_some(<[T]>::is_empty);
        self
    }

    pub fn validate<E: ToString>(
        mut self,
        validator: impl Fn(&[T]) -> Result<(), E> + Send + Sync + 'static,
    ) -> Self {
        self.0.validator = Some(Box::new(move |items| {
            validator(items).map_err(|e| e.to_string())
        }));
        self
    }
}

impl<'a, T: Eq + Send + 'static> IntoFuture for ChoicePrompt<'a, T> {
    type Output = Result<T, PromptError>;
    type IntoFuture = Answer<'a, T>;
    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            Ok(self
                .0
                .run(false)
                .await?
                .pop()
                .expect("单选必须返回一个选项"))
        })
    }
}

impl<'a, T: Eq + Send + 'static> IntoFuture for MultiselectPrompt<'a, T> {
    type Output = Result<Vec<T>, PromptError>;
    type IntoFuture = Answer<'a, Vec<T>>;
    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.0.run(true))
    }
}
