//! 原生短信发送入口。

mod fake;
pub(crate) use fake::Fakes;
pub use fake::{QueuedSms, SmsFake, fake};

use std::{fmt, future::IntoFuture, panic::Location};

use futures_util::future::BoxFuture;

use crate::{
    Result, fail,
    openrust::queue::DispatchOptions,
    openrust::support::facades::Facade,
    openrust::time::Moment,
    transport::{Sms as SmsFacade, SmsMessage},
};

/// 字符串形式的电话号码，发送时校验并规范化为 E.164。
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct PhoneNumber(String);

impl PhoneNumber {
    pub fn new(number: impl Into<String>) -> Self {
        Self(number.into())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn normalized(&self) -> Result<Self> {
        let number: String = self
            .0
            .chars()
            .filter(|character| !matches!(character, ' ' | '-' | '.' | '(' | ')'))
            .collect();
        let digits = number.strip_prefix('+').unwrap_or_default();
        if !(7..=15).contains(&digits.len())
            || digits.starts_with('0')
            || !digits.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err(fail("短信号码必须为带国家代码的 E.164 格式"));
        }
        Ok(Self(number))
    }
}

impl fmt::Display for PhoneNumber {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl From<String> for PhoneNumber {
    fn from(number: String) -> Self {
        Self::new(number)
    }
}

impl From<&str> for PhoneNumber {
    fn from(number: &str) -> Self {
        Self::new(number)
    }
}

impl From<&String> for PhoneNumber {
    fn from(number: &String) -> Self {
        Self::new(number)
    }
}

impl From<&Self> for PhoneNumber {
    fn from(number: &Self) -> Self {
        number.clone()
    }
}

impl PartialEq<str> for PhoneNumber {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}

impl PartialEq<&str> for PhoneNumber {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

/// 发送前的短信正文及可选发送方。
#[derive(Debug, Clone)]
#[must_use]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Message {
    text: String,
    from: Option<String>,
}

impl Message {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            from: None,
        }
    }

    pub fn from(mut self, from: impl Into<String>) -> Self {
        self.from = Some(from.into());
        self
    }

    fn render(self, to: &PhoneNumber, default_from: Option<String>) -> Result<Sms> {
        let to = to.normalized()?;
        let message = Sms {
            id: openrust::str::uuid7().to_string(),
            to,
            text: self.text,
            from: self.from.or(default_from),
        };
        message.transport()?;
        Ok(message)
    }
}

/// 通过号码及正文校验的短信。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sms {
    id: String,
    to: PhoneNumber,
    text: String,
    from: Option<String>,
}

impl Sms {
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn to(&self) -> &PhoneNumber {
        &self.to
    }
    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn from(&self) -> Option<&str> {
        self.from.as_deref()
    }

    pub(crate) fn transport(&self) -> Result<SmsMessage> {
        Ok(SmsMessage::new(self.to.as_str(), &self.text)?
            .with_id(self.id.clone())
            .with_from(self.from.clone())?)
    }
}

impl From<&str> for Message {
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}

impl From<String> for Message {
    fn from(text: String) -> Self {
        Self::new(text)
    }
}

/// 指定短信收件人。
pub fn to(number: impl Into<PhoneNumber>) -> PendingSms {
    PendingSms {
        to: number.into(),
        sender: None,
    }
}

#[derive(Debug)]
#[must_use]
pub struct PendingSms {
    to: PhoneNumber,
    sender: Option<String>,
}

impl PendingSms {
    pub(crate) fn prepare(self, message: Message) -> Result<PreparedSms> {
        let manager = SmsFacade::get_facade_root()?;
        let sender = manager.select_profile(self.sender.as_deref())?;
        let default_from = if message.from.is_none() {
            manager.native_from(&sender)?
        } else {
            None
        };
        let message = message.render(&self.to, default_from)?;
        Ok(PreparedSms { sender, message })
    }

    pub fn sender(mut self, sender: impl Into<String>) -> Self {
        self.sender = Some(sender.into());
        self
    }

    #[track_caller]
    pub fn send(self, message: impl Into<Message>) -> PendingSend {
        PendingSend {
            sms: self,
            message: message.into(),
            caller: Location::caller(),
        }
    }

    #[track_caller]
    pub fn queue(self, message: impl Into<Message>) -> PendingQueue {
        PendingQueue {
            sms: self,
            message: message.into(),
            options: openrust::queue::Placement::default(),
            caller: Location::caller(),
        }
    }
}

pub(crate) struct PreparedSms {
    sender: String,
    pub(crate) message: Sms,
}

impl PreparedSms {
    pub(crate) async fn queue(
        self,
        options: DispatchOptions,
        display_name: Option<&'static str>,
    ) -> Result<()> {
        crate::transport::queue_native(Some(self.sender), self.message, options, display_name).await
    }

    pub(crate) async fn send(self) -> Result<SentSms> {
        let manager = SmsFacade::get_facade_root()?;
        if let Some(recording) = manager.native_fakes.active() {
            recording.sent(self.message);
            return Ok(SentSms::default());
        }
        let submission = manager
            .driver(&self.sender)?
            .submit(self.message.transport()?)
            .await?;
        Ok(SentSms {
            id: submission.message_ids.into_iter().next(),
        })
    }
}

/// 等待派发的短信，可指定队列、连接和延迟。
#[must_use]
pub struct PendingQueue {
    sms: PendingSms,
    message: Message,
    options: openrust::queue::Placement,
    caller: &'static Location<'static>,
}

impl PendingQueue {
    pub fn on_connection(mut self, connection: impl Into<String>) -> Self {
        self.options.connection = Some(connection.into());
        self
    }

    pub fn on_queue(mut self, queue: impl Into<String>) -> Self {
        self.options.queue = Some(queue.into());
        self
    }

    pub fn delay(mut self, delay: impl Into<Moment>) -> Self {
        self.options.delay = Some(delay.into());
        self
    }
}

impl IntoFuture for PendingQueue {
    type Output = Result<()>;
    type IntoFuture = BoxFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            require_context(self.caller);
            self.sms
                .prepare(self.message)?
                .queue(self.options.into_options(), None)
                .await
        })
    }
}

#[derive(Debug)]
#[must_use]
pub struct PendingSend {
    sms: PendingSms,
    message: Message,
    caller: &'static Location<'static>,
}

impl IntoFuture for PendingSend {
    type Output = Result<SentSms>;
    type IntoFuture = BoxFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            require_context(self.caller);
            self.sms.prepare(self.message)?.send().await
        })
    }
}

fn require_context(caller: &'static Location<'static>) {
    assert!(
        SmsFacade::get_facade_root().is_ok(),
        "短信发送需要应用上下文（调用位置 {caller}）"
    );
}

/// 供应商确认受理时返回的消息标识。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SentSms {
    id: Option<String>,
}

impl SentSms {
    #[must_use]
    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }
}
