use std::{borrow::Cow, collections::BTreeMap, error::Error, future::Future, sync::Arc};

use crate::{
    contracts::validation::ValidationRule as ContextRule,
    database::DatabaseError,
    http::{HttpError, Request, UploadedFile},
};

use super::{
    Data, InputNumber, RequestRuleError, Rule, RuleContext, RuleFailure, ValidationError,
    ValidationFuture, ValidationResult, Value, path, rule::Kind,
};

/// 表单字段传给自定义规则的输入值。
#[derive(Clone, Copy)]
pub enum InputValue<'a> {
    Json(&'a Value),
    /// 包含文件或原始数值的数组或对象，附带规则输入及容器路径。
    Container(&'a Value, RuleInput<'a>, &'a str),
    /// 带原始数字字面量及普通 JSON 投影的数值。
    Number(&'a InputNumber, &'a Value),
    File(&'a UploadedFile),
}

impl<'a> InputValue<'a> {
    pub fn as_json(self) -> Option<&'a Value> {
        match self {
            Self::Json(value) | Self::Number(_, value) | Self::Container(value, ..) => Some(value),
            Self::File(_) => None,
        }
    }

    pub fn as_str(self) -> Option<&'a str> {
        match self {
            Self::Json(value) => value.as_str(),
            _ => None,
        }
    }

    pub fn as_bool(self) -> Option<bool> {
        self.as_json()?.as_bool()
    }

    pub fn as_i64(self) -> Option<i64> {
        match self {
            Self::Number(number, _) => number.as_i64(),
            _ => self.as_json()?.as_i64(),
        }
    }

    pub fn as_f64(self) -> Option<f64> {
        match self {
            Self::Number(number, _) => number.as_f64(),
            _ => self.as_json()?.as_f64(),
        }
    }

    pub fn is_null(self) -> bool {
        self.as_json().is_some_and(Value::is_null)
    }

    pub fn is_bool(self) -> bool {
        self.as_json().is_some_and(Value::is_boolean)
    }

    pub fn is_number(self) -> bool {
        matches!(self, Self::Number(..)) || self.as_json().is_some_and(Value::is_number)
    }

    pub fn is_string(self) -> bool {
        self.as_str().is_some()
    }

    pub fn is_file(self) -> bool {
        matches!(self, Self::File(_))
    }

    pub fn is_array(self) -> bool {
        self.as_json().is_some_and(Value::is_array)
    }

    pub fn is_object(self) -> bool {
        self.as_json().is_some_and(Value::is_object)
    }

    pub fn as_number(self) -> Option<&'a serde_json::Number> {
        self.as_json()?.as_number()
    }

    /// 读取 JSON 数值的原始拼写，独立构造的 JSON 数值使用其序列化形式。
    pub fn as_exact_number(self) -> Option<Cow<'a, InputNumber>> {
        match self {
            Self::Number(number, _) => Some(Cow::Borrowed(number)),
            _ => self
                .as_number()
                .map(|number| Cow::Owned(InputNumber::from(number.clone()))),
        }
    }

    /// 返回数组的 JSON 视图。读取其中的上传文件时使用 Self::array。
    pub fn as_array(self) -> Option<&'a [Value]> {
        self.as_json()?.as_array().map(Vec::as_slice)
    }

    /// 返回对象的 JSON 视图。读取其中的上传文件时使用 Self::object。
    pub fn as_object(self) -> Option<&'a serde_json::Map<String, Value>> {
        self.as_json()?.as_object()
    }

    /// 按字面键读取对象的直接成员，不解析点路径或通配符。
    pub fn get(self, key: &str) -> Option<Self> {
        Some(self.child(key, self.as_object()?.get(key)?))
    }

    /// 读取数组中的指定成员，保留上传文件和数字原文。
    pub fn at(self, index: usize) -> Option<Self> {
        Some(self.element(index, self.as_array()?.get(index)?))
    }

    /// 按数组顺序遍历类型化成员。
    pub fn array(self) -> Option<impl ExactSizeIterator<Item = Self>> {
        Some(
            self.as_array()?
                .iter()
                .enumerate()
                .map(move |(index, value)| self.element(index, value)),
        )
    }

    /// 遍历对象的字面键和类型化成员。
    pub fn object(self) -> Option<impl ExactSizeIterator<Item = (&'a str, Self)>> {
        Some(
            self.as_object()?
                .iter()
                .map(move |(key, value)| (key.as_str(), self.child(key, value))),
        )
    }

    fn element(self, index: usize, value: &'a Value) -> Self {
        match self {
            Self::Container(_, input, parent) => input.item(parent, &index.to_string(), value),
            _ => Self::Json(value),
        }
    }

    fn child(self, key: &str, value: &'a Value) -> Self {
        match self {
            Self::Container(_, input, parent) => input.item(parent, key, value),
            _ => Self::Json(value),
        }
    }

    pub fn as_file(self) -> Option<&'a UploadedFile> {
        match self {
            Self::File(file) => Some(file),
            Self::Json(_) | Self::Number(..) | Self::Container(..) => None,
        }
    }
}

/// 自定义规则可读取的完整验证输入。
#[derive(Clone, Copy)]
pub struct RuleInput<'a> {
    data: &'a Data,
    submitted: bool,
}

impl<'a> RuleInput<'a> {
    /// 读取类型转换和字段别名归一化之前的输入，按原始提交名查找。
    pub fn submitted(self) -> Self {
        Self {
            submitted: true,
            ..self
        }
    }

    /// 按点路径读取字段，缺失字段返回 None。
    pub fn get(self, name: &str) -> Option<InputValue<'a>> {
        let (canonical, value) = self.field(name)?;
        self.value_at(&canonical, value)
    }

    /// 按提交位置读取数组成员。上传项保留原文件对象。
    pub fn array(self, name: &str) -> Option<impl ExactSizeIterator<Item = InputValue<'a>>> {
        self.get(name)?.array()
    }

    /// 读取对象的键和直接子项，保留上传项。
    pub fn object(
        self,
        name: &str,
    ) -> Option<impl ExactSizeIterator<Item = (&'a str, InputValue<'a>)>> {
        self.get(name)?.object()
    }

    /// 读取输入根对象的字段。
    pub fn fields(self) -> Option<impl ExactSizeIterator<Item = (&'a str, InputValue<'a>)>> {
        Some(
            self.data
                .input_snapshot(self.submitted)
                .0
                .as_object()?
                .iter()
                .map(move |(key, value)| (key.as_str(), self.item("", key, value))),
        )
    }

    fn field(self, name: &str) -> Option<(String, Option<&'a Value>)> {
        let canonical = self.canonical_name(name)?;
        let segments = path::parse(&canonical).ok()?;
        if segments
            .iter()
            .any(|segment| matches!(segment, path::Segment::Any))
        {
            return None;
        }
        let fields = path::expand(
            self.data.input_snapshot(self.submitted).0,
            &segments,
            &mut path::Budget::default(),
        )
        .ok()?;
        fields.into_iter().next()
    }

    fn canonical_name<'name>(self, name: &'name str) -> Option<Cow<'name, str>> {
        if self.submitted || self.data.submitted_renames().next().is_none() {
            Some(Cow::Borrowed(name))
        } else {
            self.data.canonical_key(name).map(Cow::Owned)
        }
    }

    fn item(self, parent: &str, key: &str, value: &'a Value) -> InputValue<'a> {
        path::join(parent, key)
            .ok()
            .and_then(|path| self.value_at(&path, Some(value)))
            .unwrap_or(InputValue::Json(value))
    }

    fn value_at(self, path: &str, value: Option<&'a Value>) -> Option<InputValue<'a>> {
        if let Some(file) = self.data.input_snapshot(self.submitted).1.get(path) {
            return Some(InputValue::File(file));
        }
        let value = value?;
        if (value.is_object() || value.is_array())
            && let Some(parent) = self.data.input_container_path(self.submitted, path)
        {
            return Some(InputValue::Container(value, self, parent));
        }
        Some(
            self.data
                .input_number(self.submitted, path, value)
                .map_or(InputValue::Json(value), |number| {
                    InputValue::Number(number, value)
                }),
        )
    }
}

/// 当前校验字段与可供规则比较的输入。
pub struct Field<'a> {
    pub name: &'a str,
    pub value: Option<InputValue<'a>>,
    pub input: RuleInput<'a>,
    request: Option<&'a Request>,
    canonical: &'a str,
    labels: &'a (dyn Fn(&str) -> String + Sync),
}

impl<'a> Field<'a> {
    /// 获取正在验证的 HTTP 请求。独立验证时返回规则执行错误。
    pub fn request(&self, rule: &str) -> Result<&'a Request, HttpError> {
        self.request.ok_or_else(|| HttpError::Internal {
            source: std::io::Error::other(format!(
                "规则「{rule}」需要 HTTP 请求，请使用 Valid 或 request.validate 执行验证"
            ))
            .into(),
        })
    }

    /// 从与当前字段相同的对象读取其他字段。
    pub fn get(&self, name: &str) -> Option<InputValue<'a>> {
        self.input.get(&self.qualify(name))
    }

    /// 读取当前字段在类型转换前提交的值或文件。
    pub fn submitted_value(&self) -> Option<InputValue<'a>> {
        let name = self.input.data.submitted_key(self.canonical);
        self.input
            .submitted()
            .get(name.as_deref().unwrap_or(self.canonical))
    }

    pub fn label(&self) -> String {
        (self.labels)(self.canonical)
    }

    pub fn other_label(&self, name: &str) -> String {
        let path = self.qualify(name);
        let canonical = self.input.canonical_name(&path);
        (self.labels)(canonical.as_deref().unwrap_or(&path))
    }

    /// 拒绝字段。提示沿用验证器的字段标签、列表位置与模板替换。
    pub fn reject(&self, message: impl Into<Message>) -> RuleError {
        RuleError::Rejected(message.into())
    }

    fn qualify<'name>(&self, name: &'name str) -> Cow<'name, str> {
        match path::parent(self.canonical).ok().flatten() {
            Some(parent) => format!("{parent}.{name}").into(),
            None => name.into(),
        }
    }
}

/// 自定义规则的提示模板及其占位符。
#[derive(Debug)]
pub struct Message {
    template: String,
    replacements: BTreeMap<String, String>,
}

impl Message {
    pub fn new(template: impl Into<String>) -> Self {
        Self {
            template: template.into(),
            replacements: BTreeMap::new(),
        }
    }

    pub fn with(mut self, key: impl Into<String>, value: impl ToString) -> Self {
        self.replacements.insert(key.into(), value.to_string());
        self
    }
}

impl From<&str> for Message {
    fn from(template: &str) -> Self {
        Self::new(template)
    }
}

impl From<String> for Message {
    fn from(template: String) -> Self {
        Self::new(template)
    }
}

/// 字段被拒绝，或该规则无法完成检查。
#[derive(Debug)]
pub enum RuleError {
    Rejected(Message),
    Invalid(String),
    Failed(Box<dyn Error + Send + Sync>),
}

impl RuleError {
    /// 使用原样显示的字段错误，保留文案中的冒号和占位符文字。
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::Invalid(message.into())
    }

    /// 传播应用服务或 I/O 的原始失败。
    pub fn failed(source: impl Into<Box<dyn Error + Send + Sync>>) -> Self {
        Self::Failed(source.into())
    }
}

impl From<HttpError> for RuleError {
    fn from(error: HttpError) -> Self {
        Self::failed(error)
    }
}

impl From<DatabaseError> for RuleError {
    fn from(error: DatabaseError) -> Self {
        Self::failed(error)
    }
}

impl From<ValidationError> for RuleError {
    fn from(error: ValidationError) -> Self {
        Self::failed(error)
    }
}

impl From<std::io::Error> for RuleError {
    fn from(error: std::io::Error) -> Self {
        Self::failed(error)
    }
}

impl From<Box<dyn Error + Send + Sync>> for RuleError {
    fn from(error: Box<dyn Error + Send + Sync>) -> Self {
        Self::Failed(error)
    }
}

/// 可在输入声明或程序化规则集中执行的异步规则。
pub trait ValidationRule: Send + Sync {
    fn validate(&self, field: &Field<'_>) -> impl Future<Output = Result<(), RuleError>> + Send;

    fn implicit(&self) -> bool {
        false
    }
}

#[doc(hidden)]
pub trait IntoCustomRule<Mode> {
    fn into_custom_rule(self) -> Rule;
}

#[doc(hidden)]
pub struct ContextRuleMode;

impl<T: ContextRule + 'static> IntoCustomRule<ContextRuleMode> for T {
    fn into_custom_rule(self) -> Rule {
        Rule::new(Kind::Custom(CustomRule::Context(Arc::new(self))))
    }
}

#[doc(hidden)]
pub struct FieldRuleMode;

impl<T: ValidationRule + 'static> IntoCustomRule<FieldRuleMode> for T {
    fn into_custom_rule(self) -> Rule {
        Rule::new(Kind::Custom(CustomRule::Field(Arc::new(FieldRule(self)))))
    }
}

struct FieldRule<T>(T);

pub(super) enum CustomFailures {
    Templates(Vec<RuleFailure>),
    Literal(String),
}

#[derive(Clone)]
pub(super) enum CustomRule {
    Context(Arc<dyn ContextRule>),
    Field(Arc<dyn ErasedFieldRule>),
}

impl CustomRule {
    pub(super) fn is_implicit(&self) -> bool {
        match self {
            Self::Context(rule) => rule.is_implicit(),
            Self::Field(rule) => rule.is_implicit(),
        }
    }

    pub(super) async fn evaluate(
        &self,
        context: &RuleContext<'_>,
        attribute: &str,
        value: Option<&Value>,
        labels: &(dyn Fn(&str) -> String + Sync),
    ) -> ValidationResult<CustomFailures> {
        match self {
            Self::Context(rule) => rule
                .validate(context, attribute, value)
                .await
                .map(CustomFailures::Templates),
            Self::Field(rule) => rule.evaluate(context, attribute, value, labels).await,
        }
    }
}

pub(super) trait ErasedFieldRule: Send + Sync {
    fn is_implicit(&self) -> bool;

    fn evaluate<'a>(
        &'a self,
        context: &'a RuleContext<'_>,
        attribute: &'a str,
        value: Option<&'a Value>,
        labels: &'a (dyn Fn(&str) -> String + Sync),
    ) -> ValidationFuture<'a, ValidationResult<CustomFailures>>;
}

impl<T: ValidationRule> ErasedFieldRule for FieldRule<T> {
    fn is_implicit(&self) -> bool {
        self.0.implicit()
    }

    fn evaluate<'a>(
        &'a self,
        context: &'a RuleContext<'_>,
        attribute: &'a str,
        value: Option<&'a Value>,
        labels: &'a (dyn Fn(&str) -> String + Sync),
    ) -> ValidationFuture<'a, ValidationResult<CustomFailures>> {
        Box::pin(async move {
            let input = RuleInput {
                data: context.data,
                submitted: false,
            };
            let field = Field {
                name: attribute,
                canonical: context.attribute,
                input,
                request: context.request,
                value: context
                    .file()
                    .map(InputValue::File)
                    .or_else(|| input.value_at(context.attribute, value)),
                labels,
            };
            match self.0.validate(&field).await {
                Ok(()) => Ok(CustomFailures::Templates(Vec::new())),
                Err(RuleError::Rejected(message)) => {
                    Ok(CustomFailures::Templates(vec![RuleFailure {
                        message: message.template,
                        replacements: message.replacements,
                        translated: false,
                    }]))
                }
                Err(RuleError::Invalid(message)) => Ok(CustomFailures::Literal(message)),
                Err(RuleError::Failed(source)) => match source.downcast::<HttpError>() {
                    Ok(error) => Err(ValidationError::Execution {
                        source: Box::new(RequestRuleError(*error)),
                    }),
                    Err(source) => match source.downcast::<ValidationError>() {
                        Ok(error) => Err(*error),
                        Err(source) => Err(ValidationError::Execution { source }),
                    },
                },
            }
        })
    }
}
