use std::{
    any::{Any, TypeId},
    collections::HashMap,
    panic::Location,
    sync::{Arc, RwLock, Weak},
};

use crate::{
    auth::{AuthError, AuthFuture, AuthResult},
    container::Container,
    contracts::{
        auth::{Authenticatable, access::Gate as GateContract},
        container::Container as _,
        events::Dispatcher as _,
    },
    events::{Dispatcher, EventContext},
};

use super::{Argument, AuthorizationError, Policy, PolicyTarget, Response, events::GateEvaluated};

mod policies;

pub use policies::PolicyHandle;

tokio::task_local! {
    static GATE_CALLERS: GateCallers;
}

struct GateCallers {
    registry: Arc<GateRegistry>,
    locations: Arc<[&'static Location<'static>]>,
}

type Decision = Option<Response>;
type Ability = dyn for<'a> Fn(
        Option<&'a dyn Authenticatable>,
        &'a [&'a Argument],
    ) -> AuthFuture<'a, AuthResult<Decision>>
    + Send
    + Sync;
type Before = dyn for<'a> Fn(
        Option<&'a dyn Authenticatable>,
        &'a str,
        &'a [&'a Argument],
    ) -> AuthFuture<'a, AuthResult<Decision>>
    + Send
    + Sync;
type After = dyn for<'a> Fn(
        Option<&'a dyn Authenticatable>,
        &'a str,
        Option<&'a Response>,
        &'a [&'a Argument],
    ) -> AuthFuture<'a, AuthResult<Decision>>
    + Send
    + Sync;

trait RegisteredPolicy: Send + Sync {
    fn has_ability(&self, ability: &str) -> bool;
    fn instance(&self) -> Arc<dyn Any + Send + Sync>;
    fn name(&self) -> &'static str;
    fn evaluate<'a>(
        &'a self,
        user: Option<&'a dyn Authenticatable>,
        ability: &'a str,
        args: &'a [&'a Argument],
    ) -> AuthFuture<'a, AuthResult<Decision>>;
}

struct TypedPolicy<T, P>(Arc<P>, std::marker::PhantomData<fn() -> T>);

impl<T: Send + Sync + 'static, P: Policy<T> + 'static> RegisteredPolicy for TypedPolicy<T, P> {
    fn instance(&self) -> Arc<dyn Any + Send + Sync> {
        self.0.clone()
    }
    fn name(&self) -> &'static str {
        std::any::type_name::<P>()
    }
    fn has_ability(&self, ability: &str) -> bool {
        self.0.has_ability(ability)
    }

    fn evaluate<'a>(
        &'a self,
        user: Option<&'a dyn Authenticatable>,
        ability: &'a str,
        args: &'a [&'a Argument],
    ) -> AuthFuture<'a, AuthResult<Decision>> {
        Box::pin(async move {
            if user.is_none() && !self.0.allows_guests(ability) {
                return Ok(None);
            }
            if let Some(result) = self.0.before(user, ability, args).await? {
                return Ok(Some(result));
            }
            let (resource, rest) = args.split_first().expect("typed policy has a target");
            self.0
                .evaluate(ability, user, resource.downcast_ref::<T>(), rest)
                .await
        })
    }
}

#[derive(Default)]
struct Definitions {
    abilities: HashMap<String, Arc<Ability>>,
    policies: HashMap<TypeId, Arc<dyn RegisteredPolicy>>,
    before: Vec<Arc<Before>>,
    after: Vec<Arc<After>>,
    default_denial: Option<Response>,
    policy_types: HashMap<(String, TypeId), Arc<policies::PolicyFactory>>,
    model_names: HashMap<TypeId, &'static str>,
    guess_policy_names: Option<Arc<policies::GuessPolicyNames>>,
}

/// Application-owned ability, policy, and interception registrations.
#[derive(Default)]
pub struct GateRegistry {
    definitions: RwLock<Definitions>,
    owner: Weak<Container>,
}

impl GateRegistry {
    pub(crate) fn for_application(owner: Weak<Container>) -> Self {
        Self {
            owner,
            ..Self::default()
        }
    }
    pub fn define(
        &self,
        ability: impl Into<String>,
        callback: impl for<'a> Fn(
            &'a dyn Authenticatable,
            &'a [&'a Argument],
        ) -> AuthFuture<'a, AuthResult<Response>>
        + Send
        + Sync
        + 'static,
    ) {
        let callback = Arc::new(callback);
        self.register(
            ability,
            Arc::new(move |user, args| {
                let callback = callback.clone();
                Box::pin(async move {
                    match user {
                        Some(user) => callback(user, args).await.map(Some),
                        None => Ok(None),
                    }
                })
            }),
        );
    }

    pub fn define_guest(
        &self,
        ability: impl Into<String>,
        callback: impl for<'a> Fn(
            Option<&'a dyn Authenticatable>,
            &'a [&'a Argument],
        ) -> AuthFuture<'a, AuthResult<Response>>
        + Send
        + Sync
        + 'static,
    ) {
        let callback = Arc::new(callback);
        self.register(
            ability,
            Arc::new(move |user, args| {
                let callback = callback.clone();
                Box::pin(async move { callback(user, args).await.map(Some) })
            }),
        );
    }

    fn register(&self, ability: impl Into<String>, callback: Arc<Ability>) {
        self.definitions
            .write()
            .expect("gate registry lock")
            .abilities
            .insert(ability.into(), callback);
    }

    pub fn policy<T: Send + Sync + 'static>(&self, policy: impl Policy<T> + 'static) {
        self.definitions
            .write()
            .expect("gate registry lock")
            .policies
            .insert(
                TypeId::of::<T>(),
                Arc::new(TypedPolicy(
                    Arc::new(policy),
                    std::marker::PhantomData::<fn() -> T>,
                )),
            );
    }

    pub fn before(
        &self,
        callback: impl for<'a> Fn(
            Option<&'a dyn Authenticatable>,
            &'a str,
            &'a [&'a Argument],
        ) -> AuthFuture<'a, AuthResult<Decision>>
        + Send
        + Sync
        + 'static,
    ) {
        self.definitions
            .write()
            .expect("gate registry lock")
            .before
            .push(Arc::new(callback));
    }

    pub fn after(
        &self,
        callback: impl for<'a> Fn(
            Option<&'a dyn Authenticatable>,
            &'a str,
            Option<&'a Response>,
            &'a [&'a Argument],
        ) -> AuthFuture<'a, AuthResult<Decision>>
        + Send
        + Sync
        + 'static,
    ) {
        self.definitions
            .write()
            .expect("gate registry lock")
            .after
            .push(Arc::new(callback));
    }

    pub fn default_denial_response(&self, response: Response) {
        let mut definitions = self.definitions.write().expect("gate registry lock");
        definitions.default_denial = response.denied().then_some(response);
    }

    pub fn for_user(self: &Arc<Self>, user: Option<Arc<dyn Authenticatable>>) -> Gate {
        Gate {
            registry: self.clone(),
            user,
            #[cfg(feature = "sanctum")]
            token: None,
        }
    }
}

/// Evaluates abilities for one resolved identity.
pub struct Gate {
    #[cfg(feature = "sanctum")]
    pub(super) token: Option<Arc<crate::sanctum::PersonalAccessToken>>,
    registry: Arc<GateRegistry>,
    user: Option<Arc<dyn Authenticatable>>,
}

impl Gate {
    pub fn has(&self, ability: &str) -> bool {
        self.registry
            .definitions
            .read()
            .expect("gate registry lock")
            .abilities
            .contains_key(ability)
    }

    pub fn policies(&self) -> HashMap<TypeId, &'static str> {
        self.registry.policies()
    }

    pub fn resolve_policy<P: Send + Sync + 'static>(&self) -> AuthResult<Arc<P>> {
        self.registry.resolve_policy::<P>()
    }

    pub fn guess_policy_names_using(
        &self,
        callback: impl Fn(&str) -> Vec<String> + Send + Sync + 'static,
    ) -> &Self {
        self.registry.guess_policy_names_using(callback);
        self
    }

    pub fn get_policy_for(&self, target: &Argument) -> AuthResult<Option<PolicyHandle>> {
        self.registry.get_policy_for(target)
    }

    #[track_caller]
    pub fn inspect(
        &self,
        ability: &str,
        args: &[&Argument],
    ) -> impl Future<Output = AuthResult<Response>> + Send {
        self.inspect_at(ability, args, Location::caller())
    }

    pub(super) async fn inspect_at(
        &self,
        ability: &str,
        args: &[&Argument],
        caller: &'static Location<'static>,
    ) -> AuthResult<Response> {
        self.with_caller_at(caller, self.evaluate(ability, args, caller))
            .await
    }

    /// 将当前调用位置作为此 Future 内同一应用授权的备选来源。
    #[track_caller]
    pub fn with_caller<F: Future>(&self, future: F) -> impl Future<Output = F::Output> {
        self.with_caller_at(Location::caller(), future)
    }

    async fn with_caller_at<F: Future>(
        &self,
        caller: &'static Location<'static>,
        future: F,
    ) -> F::Output {
        // 授权回调可能继续授权。作用域只在当前 Future 的轮询期间有效。
        let outer = GATE_CALLERS
            .try_with(|outer| {
                Arc::ptr_eq(&outer.registry, &self.registry).then(|| Arc::clone(&outer.locations))
            })
            .ok()
            .flatten();
        let locations = outer.as_deref().unwrap_or_default();
        let callers = GateCallers {
            registry: Arc::clone(&self.registry),
            locations: locations.iter().copied().chain([caller]).collect(),
        };
        GATE_CALLERS.scope(callers, future).await
    }

    async fn evaluate(
        &self,
        ability: &str,
        args: &[&Argument],
        caller: &'static Location<'static>,
    ) -> AuthResult<Response> {
        // 令牌只限制请求 Gate。能力不足时宿主的全局授权钩子也不能放宽限制。
        #[cfg(feature = "sanctum")]
        if let Some(token) = &self.token
            && token.cant(ability)
        {
            let denied = Response::from(false);
            self.dispatch_evaluated(ability, args, Some(&denied), caller)
                .await?;
            return Ok(denied);
        }
        let (before, after, defined, default_denial) = {
            let definitions = self
                .registry
                .definitions
                .read()
                .expect("gate registry lock");
            (
                definitions.before.clone(),
                definitions.after.clone(),
                definitions.abilities.get(ability).cloned(),
                definitions.default_denial.clone(),
            )
        };
        let user = self.user.as_deref();
        let mut result = None;
        for callback in before {
            result = callback(user, ability, args).await?;
            if result.is_some() {
                break;
            }
        }
        if result.is_none() {
            let policy = args
                .first()
                .map(|value| self.get_policy_for(*value))
                .transpose()?
                .flatten();
            if let Some(policy) = policy.filter(|policy| policy.0.has_ability(ability)) {
                result = policy.0.evaluate(user, ability, args).await?;
            } else if let Some(defined) = defined {
                result = defined(user, args).await?;
            }
        }
        for callback in after {
            let evaluated = callback(user, ability, result.as_ref(), args).await?;
            if result.is_none() {
                result = evaluated;
            }
        }
        self.dispatch_evaluated(ability, args, result.as_ref(), caller)
            .await?;
        Ok(result
            .or(default_denial)
            .unwrap_or_else(|| Response::from(false)))
    }

    async fn dispatch_evaluated(
        &self,
        ability: &str,
        args: &[&Argument],
        result: Option<&Response>,
        caller: &'static Location<'static>,
    ) -> AuthResult<()> {
        let Some(owner) = self
            .registry
            .owner
            .upgrade()
            .filter(|owner| owner.has("events"))
        else {
            return Ok(());
        };
        let dispatcher = owner.get::<Dispatcher>("events")?;
        let event = Arc::new(GateEvaluated {
            user: self.user.clone(),
            ability: ability.to_owned(),
            result: result.cloned(),
            argument_types: args.iter().map(|argument| (*argument).type_id()).collect(),
            caller: Some(caller),
        });
        let callers = GATE_CALLERS.with(|scope| Arc::clone(&scope.locations));
        let mut context = EventContext::with_arguments_and_callers(event.as_ref(), args, &callers);
        dispatcher.dispatch(event.clone(), &mut context).await?;
        Ok(())
    }

    #[track_caller]
    pub fn allows(
        &self,
        ability: &str,
        args: &[&Argument],
    ) -> impl Future<Output = AuthResult<bool>> + Send {
        let evaluation = self.inspect(ability, args);
        async move { evaluation.await.map(|response| response.allowed()) }
    }

    #[track_caller]
    pub fn denies(
        &self,
        ability: &str,
        args: &[&Argument],
    ) -> impl Future<Output = AuthResult<bool>> + Send {
        let evaluation = self.inspect(ability, args);
        async move { evaluation.await.map(|response| response.denied()) }
    }

    #[track_caller]
    pub fn check(
        &self,
        abilities: &[&str],
        args: &[&Argument],
    ) -> impl Future<Output = AuthResult<bool>> + Send {
        let caller = Location::caller();
        async move {
            for ability in abilities {
                if self.inspect_at(ability, args, caller).await?.denied() {
                    return Ok(false);
                }
            }
            Ok(true)
        }
    }

    #[track_caller]
    pub fn any(
        &self,
        abilities: &[&str],
        args: &[&Argument],
    ) -> impl Future<Output = AuthResult<bool>> + Send {
        let caller = Location::caller();
        async move {
            for ability in abilities {
                if self.inspect_at(ability, args, caller).await?.allowed() {
                    return Ok(true);
                }
            }
            Ok(false)
        }
    }

    #[track_caller]
    pub fn none(
        &self,
        abilities: &[&str],
        args: &[&Argument],
    ) -> impl Future<Output = AuthResult<bool>> + Send {
        let evaluation = self.any(abilities, args);
        async move { Ok(!evaluation.await?) }
    }

    #[track_caller]
    pub fn authorize(
        &self,
        ability: &str,
        args: &[&Argument],
    ) -> impl Future<Output = Result<Response, AuthorizationError>> + Send {
        let caller = Location::caller();
        self.authorize_at(ability, args, caller)
    }

    pub(super) async fn authorize_at(
        &self,
        ability: &str,
        args: &[&Argument],
        caller: &'static Location<'static>,
    ) -> Result<Response, AuthorizationError> {
        decision(
            self.inspect_at(ability, args, caller)
                .await
                .map_err(AuthorizationError::Evaluation)?,
        )
    }

    pub fn allow_if(
        &self,
        condition: impl FnOnce(&dyn Authenticatable) -> bool,
    ) -> Result<Response, AuthorizationError> {
        decision(self.user.as_deref().is_some_and(condition).into())
    }

    pub fn deny_if(
        &self,
        condition: impl FnOnce(&dyn Authenticatable) -> bool,
    ) -> Result<Response, AuthorizationError> {
        self.allow_if(|user| !condition(user))
    }
}

fn decision(response: Response) -> Result<Response, AuthorizationError> {
    if response.allowed() {
        Ok(response)
    } else {
        Err(AuthorizationError::Denied(response))
    }
}

impl GateContract for Gate {
    fn get_policy_for(&self, target: &Argument) -> AuthResult<Option<PolicyHandle>> {
        Gate::get_policy_for(self, target)
    }
    fn has(&self, ability: &str) -> bool {
        Gate::has(self, ability)
    }
    fn inspect<'a>(
        &'a self,
        ability: &'a str,
        arguments: &'a [&'a Argument],
    ) -> AuthFuture<'a, AuthResult<Response>> {
        Box::pin(Gate::inspect(self, ability, arguments))
    }
    fn allows<'a>(
        &'a self,
        ability: &'a str,
        arguments: &'a [&'a Argument],
    ) -> AuthFuture<'a, AuthResult<bool>> {
        Box::pin(Gate::allows(self, ability, arguments))
    }
    fn authorize<'a>(
        &'a self,
        ability: &'a str,
        arguments: &'a [&'a Argument],
    ) -> AuthFuture<'a, Result<Response, AuthorizationError>> {
        Box::pin(Gate::authorize(self, ability, arguments))
    }
}
