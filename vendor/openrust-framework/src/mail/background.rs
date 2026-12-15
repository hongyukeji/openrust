use std::sync::Arc;

use super::{DeliveredMessage, Email, Mailable, Mailer, RecordedMail, pending_mail::Recipients};
use crate::{
    Result,
    contracts::container::Container as _,
    database::{DatabaseError, Db},
    foundation::background::BackgroundTasks,
    support::facades::{Facade, Lang},
    task::CapturedScope,
};

pub(super) fn send<M: Mailable + 'static>(
    mailer: Arc<Mailer>,
    mailable: M,
    recipients: Recipients,
) -> Result<()> {
    let locale = recipients
        .locale
        .as_deref()
        .or_else(|| mailable.locale())
        .map(crate::localization::canonical_locale)
        .transpose()?;
    let render = || -> Result<_> {
        let draft = mailer.render_draft(&mailable, &recipients)?;
        draft.envelope.validate_delivery()?;
        draft.remaining_bytes()?;
        Ok(draft)
    };
    let draft = match locale.as_deref() {
        Some(locale) => Lang::get_facade_root()?.with_locale_sync(locale, render)??,
        None => render()?,
    };
    let kind = mailable.kind().to_owned();
    let locale = locale.or_else(|| Lang::get_locale().ok());
    let owner = mailer
        .owner
        .upgrade()
        .ok_or_else(|| crate::fail("邮件应用已释放"))?;
    let tasks = owner.make::<BackgroundTasks>()?;
    let scope = CapturedScope::capture()
        .expect("后台邮件需要活动的应用作用域")
        .without_transactions();
    let span = tracing::Span::current();
    let committed = Db::has_active_transaction()?;
    let recording = mailer.typed_fakes.active().map(|fake| (fake, mailable));
    let launch = move || -> Result<()> {
        let runtime = tokio::runtime::Handle::try_current()
            .map_err(|_| crate::fail("后台邮件需要 Tokio 运行时"))?;
        let work = tasks
            .admit(committed)
            .ok_or_else(|| crate::abort_with(503, "应用正在关闭，无法发送后台邮件"))?;
        if let Some((fake, mailable)) = recording {
            return fake.sent(mailable, mailer.name.clone(), draft);
        }
        let fake = mailer.fake.read().expect("邮件替身锁已损坏").clone();
        if let Some(fake) = fake {
            let envelope = draft.envelope.clone();
            let message = if draft.attachment_sources.is_empty() {
                Some(DeliveredMessage::new(
                    Email::compose(draft)?,
                    Default::default(),
                ))
            } else {
                None
            };
            fake.record(RecordedMail {
                kind,
                mailer: mailer.name.clone(),
                envelope,
                locale,
                message,
                queue: None,
            });
            return Ok(());
        }
        crate::task::run_background(scope, runtime, tasks, work, span, async move {
            mailer
                .transmit(Email::prepare(draft).await?, &kind, false)
                .await?;
            Ok(())
        });
        Ok(())
    };
    if !committed {
        return launch();
    }
    let callback =
        move || -> crate::database::DatabaseFuture<'static, crate::database::DatabaseResult<()>> {
            Box::pin(async move {
                launch().map_err(|error| DatabaseError::AfterCommit {
                    source: error.into(),
                })
            })
        };
    if Db::defer_after_commit(callback)?.is_some() {
        return Err(crate::fail("后台邮件注册前事务已关闭"));
    }
    Ok(())
}
