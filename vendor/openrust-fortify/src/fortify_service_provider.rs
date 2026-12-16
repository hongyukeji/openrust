use crate::{
    Features, Fortify, LoginRateLimiter, TwoFactorAuthenticationProvider, configuration, contracts,
    http::{controllers::*, responses},
};
use openrust::{
    config::Environment,
    contracts::{
        container::{BindingResolutionError, Container as _},
        foundation::Application as _,
    },
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};
use std::sync::Arc;

pub struct FortifyServiceProvider;
fn binding(error: impl std::error::Error + Send + Sync + 'static) -> BindingResolutionError {
    BindingResolutionError::FactoryFailed {
        service: "Fortify",
        source: Box::new(error),
    }
}
impl ServiceProvider for FortifyServiceProvider {
    fn config(
        &self,
        config: &dyn openrust::contracts::config::Repository,
        env: &Environment,
    ) -> ProviderResult {
        self.merge_startup_config(config, configuration::load(config, env)?, "fortify")?;

        openrust_passkeys::PasskeysServiceProvider.config(config, env)?;
        Ok(())
    }
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            let config = app
                .container()
                .get::<dyn openrust::contracts::config::Repository>("config")?;
            openrust_passkeys::PasskeysServiceProvider
                .register(app)
                .await?;
            let fallback_url = config.get("app.url").unwrap_or(serde_json::Value::Null);
            let host = config
                .get("passkeys.relying_party_id")
                .unwrap_or(serde_json::Value::Null);
            for (key, value) in [
                (
                    "relying_party_id",
                    config
                        .get("fortify.passkeys.relying_party_id")
                        .unwrap_or(host),
                ),
                (
                    "allowed_origins",
                    config
                        .get("fortify.passkeys.allowed_origins")
                        .or_else(|| config.get("passkeys.allowed_origins"))
                        .unwrap_or_else(|| serde_json::json!([fallback_url])),
                ),
                (
                    "user_handle_secret",
                    config
                        .get("fortify.passkeys.user_handle_secret")
                        .or_else(|| config.get("passkeys.user_handle_secret"))
                        .or_else(|| config.get("app.key"))
                        .unwrap_or(serde_json::Value::Null),
                ),
                (
                    "timeout",
                    config
                        .get("fortify.passkeys.timeout")
                        .or_else(|| config.get("passkeys.timeout"))
                        .unwrap_or(60000.into()),
                ),
                ("guard", config.get("fortify.guard").unwrap_or("web".into())),
            ] {
                config.set(&format!("passkeys.{key}"), value)?;
            }
            config.set(
                "passkeys.redirect",
                config
                    .get("fortify.redirects.login")
                    .filter(|v| !v.is_null())
                    .or_else(|| config.get("fortify.home"))
                    .unwrap_or("/home".into()),
            )?;
            app.make::<openrust_passkeys::Passkeys>()
                .await?
                .ignore_routes();
            let container = app.container();
            container.singleton::<Fortify, _>(|container| {
                Ok(Arc::new(Fortify::new(container.get("config")?)))
            })?;
            container.singleton::<LoginRateLimiter, _>(|container| {
                Ok(Arc::new(LoginRateLimiter::new(
                    container.make::<openrust::cache::RateLimiter>()?,
                    container.make::<Fortify>()?,
                )))
            })?;
            container.singleton::<dyn contracts::TwoFactorAuthenticationProvider, _>(
                |container| {
                    let cache = container
                        .make::<openrust::cache::CacheManager>()?
                        .store(None)
                        .map_err(binding)?;
                    Ok(Arc::new(
                        TwoFactorAuthenticationProvider::new(Some(cache))
                            .with_config(container.get("config")?),
                    ))
                },
            )?;
            container.bind::<dyn contracts::RedirectsIfTwoFactorAuthenticatable, _>(
                |container| {
                    Ok(Arc::new(
                        crate::actions::RedirectIfTwoFactorAuthenticatable::new(
                            container.make::<Fortify>()?,
                            container.make::<LoginRateLimiter>()?,
                        ),
                    ))
                },
            )?;
            container.bind::<crate::actions::EnableTwoFactorAuthentication, _>(|container| {
                Ok(Arc::new(
                    crate::actions::EnableTwoFactorAuthentication::new(
                        container.make::<dyn contracts::TwoFactorAuthenticationProvider>()?,
                        container.make::<Fortify>()?,
                    ),
                ))
            })?;
            container.bind::<crate::actions::ConfirmTwoFactorAuthentication, _>(|container| {
                Ok(Arc::new(
                    crate::actions::ConfirmTwoFactorAuthentication::new(
                        container.make::<dyn contracts::TwoFactorAuthenticationProvider>()?,
                        container.make::<Fortify>()?,
                    ),
                ))
            })?;
            container.bind::<crate::actions::DisableTwoFactorAuthentication, _>(|container| {
                Ok(Arc::new(
                    crate::actions::DisableTwoFactorAuthentication::new(
                        container.make::<Fortify>()?,
                    ),
                ))
            })?;
            container.bind::<crate::actions::GenerateNewRecoveryCodes, _>(|container| {
                Ok(Arc::new(crate::actions::GenerateNewRecoveryCodes::new(
                    container.make::<Fortify>()?,
                )))
            })?;
            container.singleton::<AuthenticatedSessionController, _>(|_| {
                Ok(Arc::new(AuthenticatedSessionController))
            })?;
            container.singleton::<ConfirmablePasswordController, _>(|_| {
                Ok(Arc::new(ConfirmablePasswordController))
            })?;
            container.singleton::<ConfirmedPasswordStatusController, _>(|_| {
                Ok(Arc::new(ConfirmedPasswordStatusController))
            })?;
            macro_rules! response {
                ($name:ident) => {
                    container
                        .singleton::<dyn contracts::$name, _>(|_| Ok(Arc::new(responses::$name)))?;
                };
            }
            container.singleton::<TwoFactorAuthenticatedSessionController, _>(|_| {
                Ok(Arc::new(TwoFactorAuthenticatedSessionController))
            })?;
            container.singleton::<TwoFactorAuthenticationController, _>(|_| {
                Ok(Arc::new(TwoFactorAuthenticationController))
            })?;
            container.singleton::<ConfirmedTwoFactorAuthenticationController, _>(|_| {
                Ok(Arc::new(ConfirmedTwoFactorAuthenticationController))
            })?;
            container.singleton::<TwoFactorQrCodeController, _>(|_| {
                Ok(Arc::new(TwoFactorQrCodeController))
            })?;
            container.singleton::<TwoFactorSecretKeyController, _>(|_| {
                Ok(Arc::new(TwoFactorSecretKeyController))
            })?;
            container
                .singleton::<RecoveryCodeController, _>(|_| Ok(Arc::new(RecoveryCodeController)))?;
            container.singleton::<RegisteredUserController, _>(|_| {
                Ok(Arc::new(RegisteredUserController))
            })?;
            container.singleton::<ProfileInformationController, _>(|_| {
                Ok(Arc::new(ProfileInformationController))
            })?;
            container.singleton::<PasswordController, _>(|_| Ok(Arc::new(PasswordController)))?;
            container.singleton::<EmailVerificationPromptController, _>(|_| {
                Ok(Arc::new(EmailVerificationPromptController))
            })?;
            container.singleton::<EmailVerificationNotificationController, _>(|_| {
                Ok(Arc::new(EmailVerificationNotificationController))
            })?;
            container
                .singleton::<VerifyEmailController, _>(|_| Ok(Arc::new(VerifyEmailController)))?;
            container.singleton::<PasswordResetLinkController, _>(|_| {
                Ok(Arc::new(PasswordResetLinkController))
            })?;
            container
                .singleton::<NewPasswordController, _>(|_| Ok(Arc::new(NewPasswordController)))?;
            container.bind::<crate::actions::CompletePasswordReset, _>(|container| {
                Ok(Arc::new(crate::actions::CompletePasswordReset::new(
                    container.make::<Fortify>()?,
                )))
            })?;
            response!(RequestPasswordResetLinkViewResponse);
            response!(ResetPasswordViewResponse);
            response!(PasswordResetResponse);
            response!(FailedPasswordResetResponse);
            response!(SuccessfulPasswordResetLinkRequestResponse);
            response!(FailedPasswordResetLinkRequestResponse);
            response!(VerifyEmailViewResponse);
            response!(VerifyEmailResponse);
            response!(EmailVerificationNotificationSentResponse);
            response!(RegisterResponse);
            response!(RegisterViewResponse);
            response!(ProfileInformationUpdatedResponse);
            response!(PasswordUpdateResponse);
            response!(TwoFactorLoginResponse);
            response!(FailedTwoFactorLoginResponse);
            response!(TwoFactorEnabledResponse);
            response!(TwoFactorConfirmedResponse);
            response!(TwoFactorDisabledResponse);
            response!(RecoveryCodesGeneratedResponse);
            response!(TwoFactorChallengeViewResponse);
            response!(LoginResponse);
            response!(LogoutResponse);
            response!(PasswordConfirmedResponse);
            response!(FailedPasswordConfirmationResponse);
            response!(LockoutResponse);
            response!(LoginViewResponse);
            response!(ConfirmPasswordViewResponse);
            Ok(())
        })
    }
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            if !app
                .provider_is_loaded(std::any::type_name::<crate::FortifyResourcesServiceProvider>())
            {
                crate::resources::register(app)?;
            }
            let fortify = app.make::<Fortify>().await?;
            if !fortify.registers_routes() {
                return Ok(());
            }
            let features = Features::new(fortify.config.clone());
            if features.enabled(Features::passkeys())? {
                app.make::<openrust_passkeys::Passkeys>()
                    .await?
                    .webauthn()?;
            }
            self.load_routes_from(app, crate::http::routes::register)?;
            Ok(())
        })
    }
}
