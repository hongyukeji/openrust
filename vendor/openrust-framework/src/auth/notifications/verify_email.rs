use std::{
    fmt::Write as _,
    sync::Arc,
    time::{Duration, SystemTime},
};

use aws_lc_rs::digest;

use crate::{
    auth::{AuthError, AuthResult},
    contracts::{
        auth::MustVerifyEmail, config::Repository, container::Container as _,
        foundation::Application as _,
    },
    notifications::messages::{MailDelivery, MailMessage},
    routing::{RouteParameter, SignatureMode},
    support::facades::{Url, current_container},
};

use super::{LinkMail, MailCallbacks, route_id, send_mail};

/// Sends a temporary signed link to the user's current email address.
pub struct VerifyEmail;

impl VerifyEmail {
    /// 按所属应用与实际能力类型决定是否发送；回调错误直接失败，不影响其他类型。
    pub fn send_when<T: std::any::Any>(
        app: &crate::foundation::Application,
        callback: impl Fn(&dyn MustVerifyEmail) -> AuthResult<bool> + Send + Sync + 'static,
    ) -> AuthResult<()> {
        app.container()
            .make::<std::sync::RwLock<MailCallbacks>>()?
            .write()
            .expect("auth mail callbacks lock")
            .verify_conditions
            .insert(std::any::TypeId::of::<T>(), Arc::new(callback));
        Ok(())
    }

    /// 为所属应用的实际用户能力类型选择队列；None恢复同步，其他模型保持原行为。
    pub fn queue_for<T: std::any::Any>(
        app: &crate::foundation::Application,
        options: Option<super::AuthMailQueueOptions>,
    ) -> AuthResult<()> {
        super::queue_options::configure_for::<T>(app, "VerifyEmail", options)
    }

    /// Configure verification link creation for this application.
    pub fn create_url_using(
        callback: impl Fn(&dyn MustVerifyEmail) -> AuthResult<String> + Send + Sync + 'static,
    ) -> AuthResult<()> {
        MailCallbacks::get()?
            .write()
            .expect("auth mail callbacks lock")
            .verify_url = Some(Arc::new(callback));
        Ok(())
    }

    /// Replace the verification notification email, receiving the user and its link.
    pub fn to_mail_using(
        callback: impl Fn(&dyn MustVerifyEmail, &str) -> AuthResult<MailDelivery>
        + Send
        + Sync
        + 'static,
    ) -> AuthResult<()> {
        MailCallbacks::get()?
            .write()
            .expect("auth mail callbacks lock")
            .verify_mail = Some(Arc::new(callback));
        Ok(())
    }

    pub fn url(user: &dyn MustVerifyEmail) -> AuthResult<String> {
        let callback = MailCallbacks::get()?
            .read()
            .expect("auth mail callbacks lock")
            .verify_url
            .clone();
        match callback {
            Some(create_url) => create_url(user),
            None => Self::default_url(user),
        }
    }

    fn default_url(user: &dyn MustVerifyEmail) -> AuthResult<String> {
        let container = current_container().ok_or(AuthError::Configuration("application scope"))?;
        let config = container.get::<dyn Repository>("config")?;
        let minutes = config
            .get("auth.verification.expire")
            .and_then(|value| value.as_u64())
            .unwrap_or(60);
        verification_url(
            route_id(&user.get_email_verification_identifier()?),
            user.get_email_for_verification(),
            minutes,
            false,
        )
    }

    pub async fn send(user: &dyn MustVerifyEmail) -> AuthResult<()> {
        let condition = MailCallbacks::get()?
            .read()
            .expect("auth mail callbacks lock")
            .verify_conditions
            .get(&(user as &dyn std::any::Any).type_id())
            .cloned();
        if let Some(condition) = condition
            && !condition(user)?
        {
            return Ok(());
        }

        send_mail(
            "VerifyEmail",
            user.get_email_for_verification(),
            Some((user as &dyn std::any::Any).type_id()),
            || {
                let url = Self::url(user)?;
                let mail = MailCallbacks::get()?
                    .read()
                    .expect("auth mail callbacks lock")
                    .verify_mail
                    .clone();
                if let Some(mail) = mail {
                    return mail(user, &url);
                }
                Ok(MailDelivery::Message(Box::new(verification_message(&url)?)))
            },
        )
        .await
    }
}

pub(crate) fn verification_url(
    id: String,
    email: &str,
    minutes: u64,
    require_mark: bool,
) -> AuthResult<String> {
    use crate::auth::pages::{__PageKind, AuthPages};

    let container = current_container().ok_or(AuthError::Configuration("application scope"))?;
    let expiry = minutes
        .checked_mul(60)
        .and_then(|seconds| {
            SystemTime::from(crate::support::utc_now_for(Some(&container)))
                .checked_add(Duration::from_secs(seconds))
        })
        .ok_or(AuthError::Configuration("auth.verification.expire"))?;
    let hash = email_hash(email);
    if let Some(handler) = AuthPages::marked(__PageKind::VerifyEmail) {
        return crate::url::temporary_signed_route_to(
            handler,
            expiry,
            [("id", id), ("hash", hash)],
        )
        .map_err(AuthError::backend);
    }
    if require_mark {
        return Err(AuthError::Configuration(
            "邮箱验证需要标记 verify_email 的处理器",
        ));
    }
    Url::temporary_signed_route(
        "verification.verify",
        expiry,
        &[
            RouteParameter::named("id", id),
            RouteParameter::named("hash", hash),
        ],
        SignatureMode::Absolute,
    )
    .map_err(AuthError::backend)
}

pub(crate) fn verification_message(url: &str) -> AuthResult<MailMessage> {
    LinkMail {
        subject: "Verify your email address",
        introduction: "Please click the button below to verify your email address.",
        action: "Verify Email Address",
        closing: "If you did not create an account, no further action is required.",
        url,
        expires_minutes: None,
    }
    .message()
}

pub(crate) fn email_hash(email: &str) -> String {
    let digest = digest::digest(&digest::SHA1_FOR_LEGACY_USE_ONLY, email.as_bytes());
    let mut hash = String::with_capacity(40);
    for byte in digest.as_ref() {
        write!(hash, "{byte:02x}").expect("writing to a String");
    }
    hash
}
