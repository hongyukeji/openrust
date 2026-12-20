use std::{panic::Location, sync::Arc};

use crate::{
    auth::{Auth, AuthError, AuthFuture, AuthResult},
    container::ServiceKey,
    contracts::auth::Authenticatable,
    http::Request,
    support::facades::Facade,
};

use super::{
    Argument, AuthorizationError, Gate as ScopedGate, GateRegistry, Policy, PolicyHandle, Response,
};

/// Registers authorization rules and resolves the current request's Gate.
pub struct Gate;

#[cfg(feature = "sanctum")]
#[derive(Clone)]
struct TokenLimit(Arc<crate::sanctum::PersonalAccessToken>);

impl Facade for Gate {
    type Service = GateRegistry;

    fn get_facade_accessor() -> ServiceKey {
        "gate".into()
    }
}

impl Gate {
    pub fn registry() -> AuthResult<Arc<GateRegistry>> {
        Self::get_facade_root().map_err(AuthError::backend)
    }

    pub fn define(
        ability: impl Into<String>,
        callback: impl for<'a> Fn(
            &'a dyn Authenticatable,
            &'a [&'a Argument],
        ) -> AuthFuture<'a, AuthResult<Response>>
        + Send
        + Sync
        + 'static,
    ) -> AuthResult<()> {
        Self::registry()?.define(ability, callback);
        Ok(())
    }

    pub fn define_guest(
        ability: impl Into<String>,
        callback: impl for<'a> Fn(
            Option<&'a dyn Authenticatable>,
            &'a [&'a Argument],
        ) -> AuthFuture<'a, AuthResult<Response>>
        + Send
        + Sync
        + 'static,
    ) -> AuthResult<()> {
        Self::registry()?.define_guest(ability, callback);
        Ok(())
    }

    pub fn policy<T: Send + Sync + 'static>(policy: impl Policy<T> + 'static) -> AuthResult<()> {
        Self::registry()?.policy(policy);
        Ok(())
    }

    /// 登记可按约定名称发现的已编译策略，构造仍由应用容器负责。
    pub fn discover_policy<T, P>() -> AuthResult<()>
    where
        T: Send + Sync + 'static,
        P: Policy<T> + 'static,
    {
        Self::registry()?.discover_policy::<T, P>();
        Ok(())
    }

    pub fn get_policy_for(target: &Argument) -> AuthResult<Option<PolicyHandle>> {
        Self::registry()?.get_policy_for(target)
    }

    pub fn resolve_policy<P: Send + Sync + 'static>() -> AuthResult<Arc<P>> {
        Self::registry()?.resolve_policy::<P>()
    }

    pub fn guess_policy_names_using(
        callback: impl Fn(&str) -> Vec<String> + Send + Sync + 'static,
    ) -> AuthResult<()> {
        Self::registry()?.guess_policy_names_using(callback);
        Ok(())
    }

    pub fn policies() -> AuthResult<std::collections::HashMap<std::any::TypeId, &'static str>> {
        Ok(Self::registry()?.policies())
    }

    pub fn for_user(user: Option<Arc<dyn Authenticatable>>) -> AuthResult<ScopedGate> {
        Ok(Self::registry()?.for_user(user))
    }

    /// 仅在显式调用的请求内，将此后请求 Gate 的授权限制在当前个人令牌的能力内。
    #[cfg(feature = "sanctum")]
    pub fn restrict_to_personal_token(request: &mut Request) -> Result<(), crate::http::HttpError> {
        use crate::sanctum::AccessToken;
        let Some(AccessToken::Personal(token)) = AccessToken::current_access_token(request) else {
            return Err(crate::http::HttpError::Unauthenticated);
        };
        let limit = TokenLimit(token.clone());
        request.parts_mut().extensions.insert(limit);
        Ok(())
    }

    pub async fn for_request(request: &mut Request) -> AuthResult<ScopedGate> {
        let gate = Self::for_user(Auth::user(request).await?)?;
        #[cfg(feature = "sanctum")]
        if let Some(limit) = request.parts().extensions.get::<TokenLimit>() {
            let mut gate = gate;
            gate.token = Some(limit.0.clone());
            return Ok(gate);
        }
        Ok(gate)
    }

    #[track_caller]
    pub fn inspect(
        request: &mut Request,
        ability: &str,
        arguments: &[&Argument],
    ) -> impl Future<Output = AuthResult<Response>> + Send {
        let caller = Location::caller();
        async move {
            Self::for_request(request)
                .await?
                .inspect_at(ability, arguments, caller)
                .await
        }
    }

    #[track_caller]
    pub fn allows(
        request: &mut Request,
        ability: &str,
        arguments: &[&Argument],
    ) -> impl Future<Output = AuthResult<bool>> + Send {
        let evaluation = Self::inspect(request, ability, arguments);
        async move { evaluation.await.map(|response| response.allowed()) }
    }

    #[track_caller]
    pub fn denies(
        request: &mut Request,
        ability: &str,
        arguments: &[&Argument],
    ) -> impl Future<Output = AuthResult<bool>> + Send {
        let evaluation = Self::inspect(request, ability, arguments);
        async move { evaluation.await.map(|response| response.denied()) }
    }

    #[track_caller]
    pub fn authorize(
        request: &mut Request,
        ability: &str,
        arguments: &[&Argument],
    ) -> impl Future<Output = Result<Response, AuthorizationError>> + Send {
        let caller = Location::caller();
        async move {
            Self::for_request(request)
                .await
                .map_err(AuthorizationError::Evaluation)?
                .authorize_at(ability, arguments, caller)
                .await
        }
    }
}
