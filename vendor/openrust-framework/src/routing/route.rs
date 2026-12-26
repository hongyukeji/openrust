use std::{
    cmp::Ordering,
    collections::HashMap,
    panic::Location,
    sync::{Arc, OnceLock},
};

use crate::{
    contracts::routing::{Handler, UrlRoutable},
    http::middleware::{BodyLimits, Timeout},
};

use super::{
    IntoMiddleware, MiddlewareEntry, RoutingError,
    binding::{self, Binding, BindingPlan, Resolver},
    middleware::MiddlewareStack,
    params::MatchedParameters,
    request_path::RequestPath,
    route_pattern::{
        PatternCaptures, RoutePattern, constraint, expand_trailing_optional_paths,
        unnamed_path_shape,
    },
};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum SegmentSpecificity {
    Wildcard,
    Parameter { prefix_len: usize, required: bool },
    Literal,
}

impl From<&str> for SegmentSpecificity {
    fn from(segment: &str) -> Self {
        match super::route_pattern::split_parameter(segment) {
            Some((_, placeholder)) if placeholder.starts_with('*') => Self::Wildcard,
            Some((prefix, placeholder)) => Self::Parameter {
                prefix_len: super::route_pattern::literal_text(prefix).len(),
                required: !placeholder.ends_with("?}"),
            },
            None => Self::Literal,
        }
    }
}

fn path_specificity(uri: &str) -> Box<[SegmentSpecificity]> {
    if super::route_pattern::split_parameter(uri).is_some() {
        uri.trim_matches('/')
            .split('/')
            .map(SegmentSpecificity::from)
            .collect()
    } else {
        Box::default()
    }
}

fn segment_count(path: &str) -> usize {
    let path = path.strip_prefix('/').unwrap_or(path);
    if path.is_empty() {
        0
    } else {
        path.split('/').count()
    }
}

struct ExpandedPath {
    uri: String,
    segments: usize,
    specificity: Box<[SegmentSpecificity]>,
}

pub(super) struct RouteCaptures {
    pub(super) bindings: Vec<(String, String)>,
    // 同名时兼容路由绑定使用路径值，原生参数提取使用完整的顺序。
    pub(super) ordered: Option<MatchedParameters>,
    pub(super) path: Option<Arc<[(String, String)]>>,
    pub(super) raw_path: Option<Arc<[(String, String)]>>,
}

#[derive(Clone, Copy)]
pub(super) struct RouteShape<'a> {
    pub(super) uri: &'a str,
    specificity: &'a [SegmentSpecificity],
}

impl RouteShape<'_> {
    pub(super) fn is_more_specific_than(self, other: Self) -> bool {
        if self.specificity.is_empty() || other.specificity.is_empty() {
            return self.specificity.is_empty() && !other.specificity.is_empty();
        }
        match self
            .specificity
            .iter()
            .zip(other.specificity)
            .map(|(left, right)| left.cmp(right))
            .find(|&ordering| ordering != Ordering::Equal)
        {
            Some(ordering) => ordering == Ordering::Greater,
            None => self.specificity.len() < other.specificity.len(),
        }
    }
}

/// Immutable metadata for the route selected by the router.
#[derive(Clone, Debug)]
pub struct RouteMetadata {
    pub methods: Vec<String>,
    pub uri: String,
    pub domain: Option<String>,
    pub action: String,
    pub middleware: Vec<String>,
}

/// A registered route and its metadata.
pub struct Route {
    /// 普通匹配优先；同组同路径的覆盖仍使用原有注册规则。
    pub is_fallback: bool,
    pub(super) methods: Vec<String>,
    pub(super) implicit_head: bool,
    pub(super) uri: String,
    pub(super) name: String,
    pub(super) domain: Option<String>,
    pub(super) file_group: Option<super::Group>,
    pub(super) public_files_first: bool,
    pub(super) storage_upload: bool,
    pub(super) storage_mount: bool,
    pub(super) streaming_body_limit: Option<usize>,
    pub(super) action: std::borrow::Cow<'static, str>,
    pub(super) handler_id: Option<super::HandlerId>,
    pub(super) current_identity: OnceLock<Arc<super::current_route::RouteIdentity>>,
    pub(super) target_description: Option<String>,
    pub(super) controller_action: Option<String>,
    pub(super) definition: &'static Location<'static>,
    host_pattern: Option<RoutePattern>,
    pub(super) handler: Arc<dyn Handler>,
    pub(super) middleware: Vec<MiddlewareEntry>,
    pub(super) excluded_middleware: Vec<String>,
    pub(super) excluded_middleware_types: Vec<std::any::TypeId>,
    pub(super) resolved_middleware: Option<MiddlewareStack>,
    pub(super) resolved_timeout: Option<Timeout>,
    pub(super) resolved_body_limits: BodyLimits,
    constraints: HashMap<String, String>,
    defaults: HashMap<String, String>,
    pattern: RoutePattern,
    specificity: Box<[SegmentSpecificity]>,
    expanded_paths: Box<[ExpandedPath]>,
    models: HashMap<String, Resolver>,
    scope_bindings: Option<bool>,
    with_trashed_bindings: bool,
    missing: Option<Arc<dyn Handler>>,
    pub(super) session_block: Option<crate::session::RouteBlock>,
    pub(super) head: Option<Arc<crate::head::Head>>,
}

impl Route {
    #[track_caller]
    pub(super) fn new(
        uri: String,
        domain: Option<String>,
        handler: Arc<dyn Handler>,
        middleware: Vec<MiddlewareEntry>,
        constraints: HashMap<String, String>,
    ) -> Result<Self, RoutingError> {
        let pattern = RoutePattern::compile(&uri, &constraints)?;
        let specificity = path_specificity(&uri);
        let expanded_paths =
            expand_trailing_optional_paths(pattern.uri_without_binding_fields().unwrap_or(&uri))
                .into_iter()
                .map(|uri| ExpandedPath {
                    segments: segment_count(&uri),
                    specificity: path_specificity(&uri),
                    uri,
                })
                .collect();
        let host_pattern = domain
            .as_deref()
            .map(|host| RoutePattern::compile_host(host, &constraints))
            .transpose()?;
        Ok(Self {
            is_fallback: false,
            methods: Vec::new(),
            implicit_head: false,
            uri,
            name: String::new(),
            domain,
            file_group: None,
            public_files_first: false,
            storage_upload: false,
            storage_mount: false,
            streaming_body_limit: None,
            action: "Closure".into(),
            handler_id: None,
            current_identity: OnceLock::new(),
            target_description: None,
            controller_action: handler.controller_action().map(str::to_owned),
            definition: Location::caller(),
            host_pattern,
            excluded_middleware: handler.controller_middleware_exclusions().to_vec(),
            excluded_middleware_types: Vec::new(),
            handler,
            middleware,
            resolved_middleware: None,
            resolved_timeout: None,
            resolved_body_limits: BodyLimits::default(),
            constraints,
            defaults: HashMap::new(),
            pattern,
            specificity,
            expanded_paths,
            models: HashMap::new(),
            scope_bindings: None,
            with_trashed_bindings: false,
            missing: None,
            session_block: None,
            head: None,
        })
    }

    pub(super) fn is_literal(&self) -> bool {
        self.specificity.is_empty()
    }

    pub(super) fn is_more_specific_than(&self, other: &Self) -> bool {
        self.shape().is_more_specific_than(other.shape())
    }

    fn expanded_paths(&self) -> &[ExpandedPath] {
        // 自定义 PCRE 可以跨越路径段，保留按原模板排序的规则。
        if self.pattern.has_custom_constraints() {
            &[]
        } else {
            &self.expanded_paths
        }
    }

    pub(super) fn registration_paths(&self) -> impl Iterator<Item = &str> {
        self.expanded_paths()
            .iter()
            .map(|path| path.uri.as_str())
            .chain(std::iter::once(self.registration_uri()))
    }

    pub(super) fn registration_shape(&self, uri: &str) -> Option<String> {
        // 同形的显式约束可以限定不同参数值，继续由原匹配器处理。
        if self.pattern.has_custom_constraints() {
            None
        } else {
            unnamed_path_shape(uri)
        }
    }

    pub(super) fn shape_at(
        &self,
        path: &RequestPath<'_>,
        segments: &mut Option<usize>,
    ) -> RouteShape<'_> {
        let expanded = self.expanded_paths();
        if expanded.is_empty() {
            return self.shape();
        }
        let count = *segments.get_or_insert_with(|| segment_count(path.matching()));
        expanded
            .iter()
            .find(|path| path.segments == count)
            .map_or_else(
                || self.shape(),
                |path| RouteShape {
                    uri: &path.uri,
                    specificity: &path.specificity,
                },
            )
    }

    fn shape(&self) -> RouteShape<'_> {
        RouteShape {
            uri: self.registration_uri(),
            specificity: &self.specificity,
        }
    }

    pub(super) fn registration_uri(&self) -> &str {
        self.pattern
            .uri_without_binding_fields()
            .unwrap_or(&self.uri)
    }

    /// 为直接消费字节流的路由设置正文上限。框架不会预先解析该正文。
    pub fn streaming_body(&mut self, max_bytes: usize) -> &mut Self {
        self.streaming_body_limit = Some(max_bytes);
        self
    }

    pub(super) fn url_pattern(&self) -> super::RouteUrlGenerator {
        super::RouteUrlGenerator::new(self.uri.clone(), self.domain.clone(), self.defaults.clone())
    }

    /// Associates a stable controller action identifier with the registered handler.
    pub fn set_action(&mut self, action: &str) -> Result<&mut Self, RoutingError> {
        let action = action.trim_matches('\\');
        if action.is_empty()
            || action
                .chars()
                .any(|character| character.is_control() || character.is_whitespace())
        {
            return Err(RoutingError::InvalidAction);
        }
        self.controller_action = Some(action.to_owned());
        self.current_identity.take();
        Ok(self)
    }

    pub fn with_head(&mut self, head: crate::head::Head) -> &mut Self {
        self.head = Some(Arc::new(
            self.head
                .take()
                .map_or_else(crate::head::Head::new, Arc::unwrap_or_clone)
                .overlay(head),
        ));
        self
    }

    pub fn name(&mut self, name: &str) -> &mut Self {
        self.name.push_str(name);
        self
    }

    /// 标记为最后尝试的后备路由。
    pub fn fallback(&mut self) -> &mut Self {
        self.set_fallback(true)
    }

    pub fn set_fallback(&mut self, is_fallback: bool) -> &mut Self {
        self.is_fallback = is_fallback;
        self
    }

    /// Acquires a session lock before the session is read and holds it through saving.
    pub fn block(&mut self, lock_seconds: u64, wait_seconds: u64) -> &mut Self {
        self.session_block = Some(crate::session::RouteBlock {
            lock_seconds,
            wait_seconds,
        });
        self
    }

    /// Clears the route-specific session blocking settings.
    pub fn without_blocking(&mut self) -> &mut Self {
        self.session_block = None;
        self
    }

    pub fn get_name(&self) -> Option<&str> {
        (!self.name.is_empty()).then_some(&self.name)
    }

    pub(super) fn is_api(&self) -> bool {
        self.middleware
            .iter()
            .any(|entry| matches!(entry, MiddlewareEntry::Named(name) if name == "api"))
    }

    pub(super) fn middleware_entries(&self) -> impl Iterator<Item = &MiddlewareEntry> {
        self.middleware
            .iter()
            .chain(self.handler.controller_middleware())
    }

    pub(super) fn handler_description(&self) -> &str {
        self.target_description
            .as_deref()
            .or_else(|| self.handler_id.map(|handler| handler.name))
            .or(self.controller_action.as_deref())
            .unwrap_or(&self.action)
    }

    pub fn middleware(&mut self, middleware: impl IntoMiddleware) -> &mut Self {
        self.middleware
            .extend(middleware.into_group().into_route_entries());
        self.resolved_middleware = None;
        self
    }

    /// Applies the named authorization ability after resolving its route arguments.
    pub fn can(&mut self, ability: &str, parameters: &[&str]) -> &mut Self {
        let mut alias = format!("can:{ability}");
        for parameter in parameters {
            alias.push(',');
            alias.push_str(parameter);
        }
        self.middleware_name(alias)
    }

    pub fn middleware_name(&mut self, name: impl Into<String>) -> &mut Self {
        self.middleware.push(MiddlewareEntry::named(name));
        self.resolved_middleware = None;
        self
    }

    pub fn without_middleware(&mut self, name: impl Into<String>) -> &mut Self {
        self.excluded_middleware.push(name.into());
        self.resolved_middleware = None;
        self
    }

    /// 按具体类型排除路由中间件，保留按名称排除的现有入口。
    pub fn without_middleware_type<M: 'static>(&mut self) -> &mut Self {
        self.excluded_middleware_types
            .push(std::any::TypeId::of::<M>());
        self.resolved_middleware = None;
        self
    }

    pub fn model<T: UrlRoutable>(&mut self, name: &str) -> Result<&mut Self, RoutingError> {
        if !self
            .pattern
            .binding_fields()
            .iter()
            .any(|(parameter, _)| parameter == name)
        {
            return Err(RoutingError::UnknownRouteParameter {
                name: name.to_owned(),
                uri: self.uri.clone(),
            });
        }
        self.models.insert(name.to_owned(), binding::model::<T>());
        Ok(self)
    }

    pub fn scope_bindings(&mut self) -> &mut Self {
        self.scope_bindings = Some(true);
        self
    }

    pub fn without_scoped_bindings(&mut self) -> &mut Self {
        self.scope_bindings = Some(false);
        self
    }

    pub fn with_trashed(&mut self) -> &mut Self {
        self.with_trashed_bindings = true;
        self
    }

    pub fn missing(&mut self, handler: impl Handler + 'static) -> &mut Self {
        self.set_missing_handler(Arc::new(handler));
        self
    }

    pub(super) fn set_missing_handler(&mut self, handler: Arc<dyn Handler>) {
        self.missing = Some(handler);
    }

    pub(super) fn model_lookup(
        &self,
        parameters: crate::routing::params::MatchedParameters,
    ) -> super::bound::RouteModelLookup {
        super::bound::RouteModelLookup::new(
            parameters,
            self.pattern.shared_binding_fields(),
            self.scope_bindings,
        )
    }

    pub(super) fn binding_plan(
        &self,
        explicit: &HashMap<String, Resolver>,
        parameters: &[(String, String)],
    ) -> BindingPlan {
        let fields = self.pattern.binding_fields();
        let mut bindings = Vec::new();
        for (name, _) in parameters {
            if let Some(resolver) = explicit.get(name) {
                let field = fields
                    .iter()
                    .find(|(parameter, _)| parameter == name)
                    .and_then(|(_, field)| field.clone());
                bindings.push(Binding {
                    name: name.clone(),
                    field,
                    parent: None,
                    with_trashed: self.with_trashed_bindings,
                    resolver: resolver.clone(),
                });
            }
        }
        for (index, (name, field)) in fields.iter().enumerate() {
            if let Some(resolver) = self.models.get(name) {
                let scoped = self.scope_bindings.unwrap_or(field.is_some());
                let parent = index
                    .checked_sub(1)
                    .filter(|_| scoped)
                    .map(|parent| fields[parent].0.clone());
                bindings.push(Binding {
                    name: name.clone(),
                    field: field.clone(),
                    parent,
                    with_trashed: self.with_trashed_bindings,
                    resolver: resolver.clone(),
                });
            }
        }
        BindingPlan {
            bindings,
            missing: self.missing.clone(),
        }
    }

    pub fn defaults(&mut self, name: impl Into<String>, value: impl Into<String>) -> &mut Self {
        self.defaults.insert(name.into(), value.into());
        self
    }

    pub fn r#where(&mut self, name: &str, expression: &str) -> Result<&mut Self, RoutingError> {
        let mut constraints = self.constraints.clone();
        constraints.insert(name.to_owned(), constraint(name, expression)?);
        let pattern = RoutePattern::compile(&self.uri, &constraints)?;
        let host_pattern = self
            .domain
            .as_deref()
            .map(|host| RoutePattern::compile_host(host, &constraints))
            .transpose()?;
        self.pattern = pattern;
        self.host_pattern = host_pattern;
        self.constraints = constraints;
        Ok(self)
    }

    pub fn where_alpha(&mut self, name: &str) -> Result<&mut Self, RoutingError> {
        self.r#where(name, "[a-zA-Z]+")
    }

    pub fn where_alpha_numeric(&mut self, name: &str) -> Result<&mut Self, RoutingError> {
        self.r#where(name, "[a-zA-Z0-9]+")
    }

    pub fn where_number(&mut self, name: &str) -> Result<&mut Self, RoutingError> {
        self.r#where(name, "[0-9]+")
    }

    pub fn where_uuid(&mut self, name: &str) -> Result<&mut Self, RoutingError> {
        self.r#where(
            name,
            "[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}",
        )
    }

    pub fn where_ulid(&mut self, name: &str) -> Result<&mut Self, RoutingError> {
        self.r#where(name, "[0-7][0-9a-hjkmnp-tv-zA-HJKMNP-TV-Z]{25}")
    }

    pub fn where_in(&mut self, name: &str, values: &[&str]) -> Result<&mut Self, RoutingError> {
        self.r#where(name, &values.join("|"))
    }

    pub(super) fn matches(&self, host: &str, path: &RequestPath<'_>) -> bool {
        if let Some(pattern) = &self.host_pattern {
            // 自定义正则只能收窄单个标签，不能让参数跨越点号。
            let domain = self.domain.as_deref().expect("域名模式必须有对应的模板");
            let mut labels = host.split('.');
            for _ in domain.split('.') {
                if !labels
                    .next()
                    .is_some_and(super::route_pattern::is_host_label)
                {
                    return false;
                }
            }
            if labels.next().is_some() || !pattern.matches(host) {
                return false;
            }
        }
        self.pattern.matches_path(path)
    }

    pub(super) fn has_path_constraints(&self) -> bool {
        self.pattern.has_custom_constraints()
    }

    pub(super) fn parameters(&self, host: &str, path: &RequestPath<'_>) -> RouteCaptures {
        let Some(pattern) = &self.host_pattern else {
            let PatternCaptures {
                values: bindings,
                declared,
                raw,
            } = self.pattern.path_parameters(path, &self.defaults);
            return RouteCaptures {
                path: (declared != bindings.len()).then(|| bindings[..declared].to_vec().into()),
                bindings,
                ordered: None,
                raw_path: raw,
            };
        };
        let mut parameters = pattern.parameters(host, &HashMap::new()).values;
        for (_, value) in &mut parameters {
            value.make_ascii_lowercase();
        }
        let defaults = self
            .defaults
            .iter()
            .filter(|(key, _)| !parameters.iter().any(|(name, _)| name == *key))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        let PatternCaptures {
            values: path_parameters,
            declared,
            raw,
        } = self.pattern.path_parameters(path, &defaults);
        let ordered = path_parameters
            .iter()
            .any(|(key, _)| parameters.iter().any(|(name, _)| name == key))
            .then(|| {
                MatchedParameters(parameters.iter().chain(&path_parameters).cloned().collect())
            });
        let path = path_parameters[..declared].to_vec().into();
        for (key, value) in path_parameters {
            if let Some((_, previous)) = parameters.iter_mut().find(|(name, _)| *name == key) {
                *previous = value;
            } else {
                parameters.push((key, value));
            }
        }
        RouteCaptures {
            bindings: parameters,
            ordered,
            path: Some(path),
            raw_path: raw,
        }
    }
}
