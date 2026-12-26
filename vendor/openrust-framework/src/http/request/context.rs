use std::{
    collections::HashMap,
    future::Future,
    sync::{Arc, Mutex, OnceLock, Weak},
};

use crate::{
    container::{Container, ParameterValue},
    routing::binding::RouteModels,
    support::facades::{WeakContextSnapshot, context_snapshot, current_container},
};

use super::Request;

/// Exact, server-set request attributes. Clones share the same attribute bag.
#[derive(Clone, Default)]
pub struct RequestAttributes(Arc<Mutex<HashMap<String, ParameterValue>>>);

pub(crate) struct RequestIdentity(Weak<()>);

impl RequestIdentity {
    pub(crate) fn same_scope(&self, other: &Self) -> bool {
        self.0.ptr_eq(&other.0)
    }
    pub(crate) fn matches(&self, request: &Request) -> bool {
        with_context(|context| {
            Arc::ptr_eq(
                &context
                    .metadata
                    .lock()
                    .expect("请求元数据锁已损坏")
                    .attributes
                    .0,
                &request.attributes().0,
            ) && context
                .identity
                .get()
                .is_some_and(|identity| self.0.as_ptr() == Arc::as_ptr(identity))
        })
        .unwrap_or(false)
    }
}

impl RequestAttributes {
    pub(super) fn fork(&self) -> Self {
        Self(Arc::new(Mutex::new(self.snapshot())))
    }

    pub(super) fn accept_fork(&self, fork: &Self) {
        let attributes = fork.snapshot();
        *self.0.lock().expect("request attributes lock poisoned") = attributes;
    }

    pub(crate) fn snapshot(&self) -> HashMap<String, ParameterValue> {
        self.0
            .lock()
            .expect("request attributes lock poisoned")
            .clone()
    }

    pub fn get(&self, name: &str) -> Option<ParameterValue> {
        self.0
            .lock()
            .expect("request attributes lock poisoned")
            .get(name)
            .cloned()
    }

    pub fn insert(&self, name: impl Into<String>, value: ParameterValue) -> Option<ParameterValue> {
        let name = name.into();
        self.0
            .lock()
            .expect("request attributes lock poisoned")
            .insert(name, value)
    }

    pub fn remove(&self, name: &str) -> Option<ParameterValue> {
        self.0
            .lock()
            .expect("request attributes lock poisoned")
            .remove(name)
    }
}

pub(crate) type RouteParameters = Arc<[(String, String)]>;

#[derive(Default)]
struct RouteValues {
    parameters: RouteParameters,
    models: RouteModels,
}

pub(crate) struct Metadata {
    auth_cache: Option<crate::auth::AuthCache>,
    page_form: Option<String>,
    uri: crate::http::Uri,
    host: Option<::http::HeaderValue>,
    broadcast_socket: Option<::http::HeaderValue>,
    base_url: String,
    client_ips: Vec<std::net::IpAddr>,
    attributes: RequestAttributes,
}

impl Metadata {
    pub(crate) fn capture(request: &Request) -> Self {
        Self {
            auth_cache: request
                .extensions()
                .get::<crate::auth::AuthCache>()
                .cloned(),
            page_form: request.cached_page_form().map(str::to_owned),
            uri: request.effective_uri().clone(),
            host: request.headers().get(http::header::HOST).cloned(),
            broadcast_socket: request.headers().get("x-socket-id").cloned(),
            base_url: request.get_base_url().to_owned(),
            client_ips: request.ips().to_vec(),
            attributes: request.attributes().clone(),
        }
    }
}

struct RequestContext {
    auth_cache: Option<crate::auth::AuthCache>,
    auth_provider: OnceLock<Arc<dyn std::any::Any + Send + Sync>>,
    container: Arc<Container>,
    application: WeakContextSnapshot,
    metadata: Mutex<Metadata>,
    identity: OnceLock<Arc<()>>,
    session_state: Mutex<Option<crate::session::SessionState>>,
    route: Mutex<RouteValues>,
    page_head: OnceLock<Mutex<crate::head::RequestHead>>,
}

tokio::task_local! {
    static CURRENT: Option<Arc<RequestContext>>;
    pub(crate) static SERVER_SHUTDOWN: tokio_util::sync::CancellationToken;
    static RESOLVING_REQUEST: Option<Arc<tokio::sync::Mutex<Request>>>;
    static SESSION_WINDOW: Option<SessionWindow>;
}

/// 仅同步借用当前请求的会话，不能把请求本身带入子任务。
#[derive(Clone)]
pub(crate) struct SessionWindow {
    owner: Weak<RequestContext>,
    source: Arc<Mutex<Weak<tokio::sync::Mutex<Request>>>>,
}

impl SessionWindow {
    pub(crate) fn current() -> Option<Self> {
        let window = SESSION_WINDOW.try_with(Clone::clone).ok()??;
        with_context(|context| std::ptr::eq(window.owner.as_ptr(), context))?.then_some(window)
    }

    pub(crate) fn with<T>(
        &self,
        operation: impl FnOnce(&mut crate::session::Store) -> T,
    ) -> Option<T> {
        if !Arc::ptr_eq(&Self::current()?.source, &self.source) {
            return None;
        }
        let window = self
            .source
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let source = window.upgrade()?;
        let mut request = source.try_lock().ok()?;
        Some(operation(request.session_mut().ok()?))
    }
}

/// Keeps the request available to asynchronous dependency resolution and restores
/// the original slot even if the resolution future is cancelled.
pub(super) async fn resolving<T>(request: &mut Request, future: impl Future<Output = T>) -> T {
    struct Restore<'a> {
        window: Option<SessionWindow>,
        destination: &'a mut Request,
        source: Arc<tokio::sync::Mutex<Request>>,
    }

    impl Drop for Restore<'_> {
        fn drop(&mut self) {
            if let Some(window) = self.window.take() {
                *window
                    .source
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Weak::new();
            }
            let mut request = self
                .source
                .try_lock()
                .expect("request lease escaped resolution");
            let _ = request.session.reclaim();
            refresh_metadata(&request);
            std::mem::swap(self.destination, &mut request);
        }
    }

    let original = std::mem::replace(
        request,
        Request::from_parts(
            ::http::Request::new(()).into_parts().0,
            crate::http::Body::empty(),
        ),
    );
    let owner = CURRENT
        .try_with(|current| {
            let active = current.as_ref()?;
            let metadata = active.metadata.lock().expect("请求元数据锁已损坏");
            (original.has_session()
                && Arc::ptr_eq(&metadata.attributes.0, &original.attributes().0))
            .then(|| Arc::downgrade(active))
        })
        .ok()
        .flatten();
    let slot = Arc::new(tokio::sync::Mutex::new(original));
    let window = owner.map(|owner| SessionWindow {
        owner,
        source: Arc::new(Mutex::new(Arc::downgrade(&slot))),
    });
    let restore = Restore {
        window: window.clone(),
        destination: request,
        source: slot.clone(),
    };
    let value = SESSION_WINDOW
        .scope(window, RESOLVING_REQUEST.scope(Some(slot), future))
        .await;
    drop(restore);
    value
}

// 请求借用只在所属任务和应用中有效；不把活动请求存入全局容器。
pub(crate) fn current_request() -> Option<Arc<tokio::sync::Mutex<Request>>> {
    with_context(|_| RESOLVING_REQUEST.try_with(Clone::clone).ok().flatten()).flatten()
}

pub(crate) fn borrow_for_resolution(
    container: &Container,
) -> Option<tokio::sync::OwnedMutexGuard<Request>> {
    read_context(container, |context| {
        let lease = RESOLVING_REQUEST
            .try_with(Clone::clone)
            .ok()??
            .try_lock_owned()
            .ok()?;
        Arc::ptr_eq(
            &context
                .metadata
                .lock()
                .expect("请求元数据锁已损坏")
                .attributes
                .0,
            &lease.attributes().0,
        )
        .then_some(lease)
    })
}

pub(crate) fn identity(container: &Container) -> Option<RequestIdentity> {
    read_context(container, |context| {
        Some(RequestIdentity(Arc::downgrade(
            context.identity.get_or_init(|| Arc::new(())),
        )))
    })
}

pub(crate) async fn scope<F: Future>(
    container: Arc<Container>,
    metadata: Metadata,
    future: F,
) -> F::Output {
    CURRENT
        .scope(
            Some(Arc::new(RequestContext {
                auth_cache: metadata.auth_cache.clone(),
                auth_provider: OnceLock::new(),
                container,
                application: context_snapshot().downgrade(),
                metadata: Mutex::new(metadata),
                identity: OnceLock::new(),
                session_state: Mutex::default(),
                route: Mutex::default(),
                page_head: OnceLock::new(),
            })),
            future,
        )
        .await
}

pub(crate) fn with_client_ips<T>(get: impl FnOnce(&[std::net::IpAddr]) -> T) -> Option<T> {
    with_metadata(|metadata| get(&metadata.client_ips))
}

pub(crate) fn with_page_head<T>(
    update: impl FnOnce(&mut crate::head::RequestHead) -> T,
) -> Option<T> {
    with_context(|context| {
        update(
            &mut context
                .page_head
                .get_or_init(Mutex::default)
                .lock()
                .expect("请求 Head 锁中毒"),
        )
    })
}

pub(in crate::http) fn active_page_head() -> Option<crate::head::RequestHead> {
    with_context(|context| {
        context
            .page_head
            .get()
            .map(|head| head.lock().expect("请求 Head 锁中毒").clone())
    })
    .flatten()
}

pub(crate) fn page_head() -> Option<crate::head::RequestHead> {
    active_page_head()
        .or_else(|| ViewRenderSnapshot::current(|snapshot| snapshot.head.clone()).flatten())
}

pub(crate) fn set_route_head(head: Option<Arc<crate::head::Head>>) {
    with_context(|context| {
        let state = if head.is_some() {
            Some(context.page_head.get_or_init(Mutex::default))
        } else {
            context.page_head.get()
        };
        if let Some(state) = state {
            state.lock().expect("请求 Head 锁中毒").route = head;
        }
    });
}

pub(crate) struct StreamRequestScope(Option<Arc<RequestContext>>, Option<SessionWindow>);

impl StreamRequestScope {
    pub(crate) fn is_current_request(&self) -> bool {
        self.1.as_ref().is_some_and(|expected| {
            SessionWindow::current()
                .is_some_and(|active| Arc::ptr_eq(&active.source, &expected.source))
        })
    }

    pub(crate) fn is_request(&self) -> bool {
        self.0.is_some()
    }

    pub(crate) fn capture() -> Self {
        Self(
            CURRENT
                .try_with(|current| {
                    current
                        .as_ref()
                        .filter(|context| context.application.is_current())
                        .cloned()
                })
                .ok()
                .flatten(),
            SessionWindow::current(),
        )
    }

    pub(crate) fn run<R>(&self, operation: impl FnOnce() -> R) -> R {
        SESSION_WINDOW.sync_scope(self.1.clone(), || {
            RESOLVING_REQUEST.sync_scope(None, || CURRENT.sync_scope(self.0.clone(), operation))
        })
    }
}

pub(crate) fn with_uri<T>(get: impl FnOnce(&crate::http::Uri) -> T) -> Option<T> {
    if let Some(request) = current_request().and_then(|request| request.try_lock_owned().ok()) {
        return Some(get(request.effective_uri()));
    }
    with_metadata(|metadata| get(&metadata.uri))
}

pub(crate) fn with_attributes<T>(get: impl FnOnce(&RequestAttributes) -> T) -> Option<T> {
    if let Some(request) = current_request().and_then(|request| request.try_lock_owned().ok()) {
        return Some(get(request.attributes()));
    }
    with_metadata(|metadata| get(&metadata.attributes))
}

// 同步模板线程接收只读请求信息的快照，不持有可变请求。
#[derive(Clone)]
pub(crate) struct ViewRenderSnapshot {
    owner: Weak<Container>,
    uri: crate::http::Uri,
    base_url: String,
    head: Option<crate::head::RequestHead>,
}
tokio::task_local! {
    static VIEW_RENDER: ViewRenderSnapshot;
}
impl ViewRenderSnapshot {
    pub(crate) fn capture(request: &Request) -> Option<Self> {
        Some(Self {
            owner: Arc::downgrade(&current_container()?),
            uri: crate::routing::url_uri(
                request.effective_uri(),
                request.headers().get(http::header::HOST),
            ),
            base_url: request.get_base_url().to_owned(),
            head: active_page_head(),
        })
    }
    pub(crate) fn run<T>(snapshot: Option<Self>, render: impl FnOnce() -> T) -> T {
        match snapshot {
            Some(snapshot) => VIEW_RENDER.sync_scope(snapshot, render),
            None => render(),
        }
    }
    fn current<T>(read: impl FnOnce(&Self) -> T) -> Option<T> {
        VIEW_RENDER
            .try_with(|snapshot| {
                let owner = snapshot.owner.upgrade()?;
                current_container().filter(|active| Arc::ptr_eq(active, &owner))?;
                Some(read(snapshot))
            })
            .ok()
            .flatten()
    }
}

pub(crate) fn with_url_uri() -> Option<crate::http::Uri> {
    if let Some(request) = current_request().and_then(|request| request.try_lock_owned().ok()) {
        return Some(crate::routing::url_uri(
            request.effective_uri(),
            request.headers().get(http::header::HOST),
        ));
    }
    with_metadata(|metadata| crate::routing::url_uri(&metadata.uri, metadata.host.as_ref()))
        .or_else(|| ViewRenderSnapshot::current(|snapshot| snapshot.uri.clone()))
}

pub(crate) fn base_url() -> Option<String> {
    if let Some(request) = current_request().and_then(|request| request.try_lock_owned().ok()) {
        return Some(request.get_base_url().to_owned());
    }
    with_metadata(|metadata| metadata.base_url.clone())
        .or_else(|| ViewRenderSnapshot::current(|snapshot| snapshot.base_url.clone()))
}

pub(crate) fn owns_auth_cache(cache: &crate::auth::AuthCache) -> bool {
    with_context(|context| {
        context
            .auth_cache
            .as_ref()
            .is_some_and(|active| active.same_request(cache))
    })
    .unwrap_or(false)
}

fn with_metadata<T>(get: impl FnOnce(&Metadata) -> T) -> Option<T> {
    with_context(|context| get(&context.metadata.lock().expect("请求元数据锁已损坏")))
}

pub(crate) fn page_form() -> Option<String> {
    with_metadata(|metadata| metadata.page_form.clone()).flatten()
}

pub(crate) fn refresh_page_form(request: &Request) {
    with_context(|context| {
        let mut metadata = context.metadata.lock().expect("请求元数据锁已损坏");
        if Arc::ptr_eq(&metadata.attributes.0, &request.attributes().0) {
            metadata.page_form = request.cached_page_form().map(str::to_owned);
        }
    });
}

pub(crate) fn broadcast_socket() -> Option<::http::HeaderValue> {
    if let Some(request) = current_request().and_then(|request| request.try_lock_owned().ok()) {
        return request.headers().get("x-socket-id").cloned();
    }
    with_metadata(|metadata| metadata.broadcast_socket.clone()).flatten()
}

/// 请求替换及一次独占借用结束后，同步现有消费者使用的快照。
pub(crate) fn refresh_metadata(request: &Request) {
    let retired = with_context(|context| {
        let previous = std::mem::replace(
            &mut *context.metadata.lock().expect("请求元数据锁已损坏"),
            Metadata::capture(request),
        );
        let values = if let Some(route) = request.custom_resolved_route() {
            RouteValues {
                parameters: route
                    .parameters
                    .iter()
                    .map(|(name, value)| (name.clone(), value.clone()))
                    .collect::<Vec<_>>()
                    .into(),
                models: route
                    .models
                    .iter()
                    .map(|(name, value)| (name.clone(), value.clone()))
                    .collect(),
            }
        } else {
            RouteValues {
                parameters: request.route_parameters.clone(),
                models: request.route_models.clone(),
            }
        };
        let route = std::mem::replace(
            &mut *context.route.lock().expect("request route lock poisoned"),
            values,
        );
        *context
            .session_state
            .lock()
            .expect("request session cache poisoned") = request
            .session()
            .ok()
            .map(|session| session.request_state());
        (previous, route)
    });
    drop(retired);
}

fn with_context<T>(get: impl FnOnce(&RequestContext) -> T) -> Option<T> {
    CURRENT
        .try_with(|current| {
            let context = current.as_ref()?;
            current_container()
                .filter(|active| {
                    context.application.is_current() && Arc::ptr_eq(active, &context.container)
                })
                .map(|_| get(context))
        })
        .ok()
        .flatten()
}

fn read_context<T>(
    container: &Container,
    get: impl FnOnce(&RequestContext) -> Option<T>,
) -> Option<T> {
    CURRENT
        .try_with(|current| {
            let context = current.as_ref()?;
            if std::ptr::eq(container, context.container.as_ref())
                && context.application.is_current()
                && current_container()
                    .is_some_and(|active| Arc::ptr_eq(&active, &context.container))
            {
                get(context)
            } else {
                None
            }
        })
        .ok()
        .flatten()
}

pub(crate) fn attribute(container: &Container, name: &str) -> Option<ParameterValue> {
    read_context(container, |context| {
        context
            .metadata
            .lock()
            .expect("请求元数据锁已损坏")
            .attributes
            .get(name)
    })
}

pub(crate) fn set_session_state(request: &Request, state: Option<crate::session::SessionState>) {
    with_context(|context| {
        if Arc::ptr_eq(
            &context
                .metadata
                .lock()
                .expect("请求元数据锁已损坏")
                .attributes
                .0,
            &request.attributes().0,
        ) {
            *context.session_state.lock().expect("请求会话状态锁已损坏") = state;
        }
    });
}

// 每个应用只允许声明一个类型化会话提供器。解析期间不持锁，竞争时复用先发布的实例。
pub(crate) fn auth_provider<P: Send + Sync + 'static>(
    container: &Container,
    resolved: Option<Arc<P>>,
) -> Option<Arc<P>> {
    read_context(container, |context| {
        let provider = match resolved {
            Some(provider) => context.auth_provider.get_or_init(|| provider),
            None => context.auth_provider.get()?,
        };
        provider.clone().downcast::<P>().ok()
    })
}

fn session_state(container: &Container) -> Option<crate::session::SessionState> {
    read_context(container, |context| {
        context
            .session_state
            .lock()
            .expect("请求会话状态锁已损坏")
            .clone()
    })
}

pub(crate) fn session_cache(container: &Container) -> Option<crate::session::CacheAttributes> {
    Some(session_state(container)?.cache)
}

pub(crate) fn csrf_token(container: &Container) -> Option<String> {
    let state = session_state(container)?;
    Some(state.token.lock().expect("会话令牌锁已损坏").clone())
}

pub(crate) fn route_parameter(container: &Container, name: &str) -> Option<ParameterValue> {
    if let Some(request) = borrow_for_resolution(container)
        && let Some(route) = request.custom_resolved_route()
    {
        return route.models.get(name).cloned().or_else(|| {
            route
                .parameters
                .get(name)
                .map(|value| ParameterValue::new(value.clone()))
        });
    }
    read_context(container, |context| {
        let route = context.route.lock().expect("request route lock poisoned");
        route.models.get(name).cloned().or_else(|| {
            route
                .parameters
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| ParameterValue::new(value.clone()))
        })
    })
}

fn update(attributes: &RequestAttributes, set: impl FnOnce(&mut RouteValues)) {
    let _ = with_context(|context| {
        if Arc::ptr_eq(
            &context
                .metadata
                .lock()
                .expect("请求元数据锁已损坏")
                .attributes
                .0,
            &attributes.0,
        ) {
            set(&mut context.route.lock().expect("request route lock poisoned"));
        }
    });
}

pub(crate) fn set_parameters(attributes: &RequestAttributes, parameters: &RouteParameters) {
    let mut retired = None;
    update(attributes, |route| {
        retired = Some(std::mem::replace(
            route,
            RouteValues {
                parameters: parameters.clone(),
                models: RouteModels::new(),
            },
        ));
    });
}

pub(crate) fn set_model(attributes: &RequestAttributes, name: &str, model: &ParameterValue) {
    let mut retired = None;
    update(attributes, |route| {
        retired = route.models.insert(name.to_owned(), model.clone());
    });
}
