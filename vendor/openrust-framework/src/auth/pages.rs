use crate::{
    container::Container,
    contracts::container::Container as _,
    foundation::BootstrapError,
    http::{HttpError, Method, Request, Response},
    routing::{HandlerId, Redirector, RouteTable, RoutingError, UrlGenerator},
    support::facades::current_container,
};

#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub enum __PageKind {
    Login,
    Home,
    ResetPassword,
    VerificationNotice,
    VerifyEmail,
}

#[doc(hidden)]
pub struct __Page {
    pub crate_name: &'static str,
    pub kind: __PageKind,
    pub handler: fn() -> HandlerId,
    pub location: &'static str,
}

inventory::collect!(__Page);

#[derive(Default)]
pub(crate) struct AuthPages {
    login: Option<HandlerId>,
    home: Option<HandlerId>,
    reset_password: Option<HandlerId>,
    verification_notice: Option<HandlerId>,
    verify_email: Option<HandlerId>,
}

impl AuthPages {
    pub(crate) fn discover(
        routes: &RouteTable,
        service_crates: &[&str],
        auth_crates: &super::configuration::AuthPageCrates,
    ) -> Result<Self, RoutingError> {
        let mut pages = Self::default();
        let mut marks: Vec<_> = inventory::iter::<__Page>.into_iter().collect();
        marks.sort_unstable_by_key(|mark| (mark.crate_name, mark.location));
        for mark in marks {
            let handler = (mark.handler)();
            let mut routes = routes.for_handler(handler);
            let active = routes.next();
            if active.is_none()
                && !service_crates.contains(&mark.crate_name)
                && !auth_crates.contains(mark.crate_name)
            {
                continue;
            }
            let mut get = active
                .into_iter()
                .chain(routes)
                .filter(|route| {
                    route
                        .methods
                        .iter()
                        .any(|method| matches!(method.as_str(), "GET" | "ANY"))
                })
                .peekable();
            if get.peek().is_none() {
                return Err(page_error(format!(
                    "{:?} 认证页面 {} 需要登记 GET 路由",
                    mark.kind, mark.location
                )));
            }
            let required: &[&str] = match mark.kind {
                __PageKind::ResetPassword => &["token"],
                __PageKind::VerifyEmail => &["id", "hash"],
                _ => &[],
            };
            for route in get {
                if let Some(parameter) = required
                    .iter()
                    .find(|name| !route.uri.contains(&format!("{{{name}}}")))
                {
                    return Err(page_error(format!(
                        "{:?} 认证页面 {} 的路由 {} 缺少参数 {{{parameter}}}",
                        mark.kind, mark.location, route.uri
                    )));
                }
            }
            let slot = match mark.kind {
                __PageKind::Login => &mut pages.login,
                __PageKind::Home => &mut pages.home,
                __PageKind::ResetPassword => &mut pages.reset_password,
                __PageKind::VerificationNotice => &mut pages.verification_notice,
                __PageKind::VerifyEmail => &mut pages.verify_email,
            };
            if let Some(existing) = slot.replace(handler)
                && existing != handler
            {
                return Err(page_error(format!(
                    "{:?} 认证页面重复登记：{}",
                    mark.kind, mark.location
                )));
            }
        }
        Ok(pages)
    }

    pub(crate) fn check_verification(&self, container: &Container) -> Result<(), BootstrapError> {
        use super::configuration::SessionConfigured;

        if !container.bound::<SessionConfigured>() {
            // 兼容应用自行配置的守卫和旧版邮箱验证路由。
            return Ok(());
        }
        let session = container.make::<SessionConfigured>()?;
        let mut problems = Vec::new();
        if session.verifies_email {
            if self.verify_email.is_none() {
                problems.push(format!(
                    "会话用户 `{}` 派生了 MustVerifyEmail，请为含 {{id}} 和 {{hash}} 的 GET 路由标记 #[auth::page(verify_email)]",
                    session.user,
                ));
            }
        } else if !session.legacy_pages {
            for (kind, page) in [
                ("verification_notice", self.verification_notice),
                ("verify_email", self.verify_email),
            ] {
                if page.is_some() {
                    problems.push(format!(
                        "已声明 #[auth::page({kind})]，请为会话用户 `{}` 派生 MustVerifyEmail",
                        session.user,
                    ));
                }
            }
        }
        if problems.is_empty() {
            Ok(())
        } else {
            Err(BootstrapError::AuthenticationFailed { problems })
        }
    }

    pub(super) fn marked(kind: __PageKind) -> Option<HandlerId> {
        let pages = current_container()?.make::<Self>().ok()?;
        match kind {
            __PageKind::Login => pages.login,
            __PageKind::Home => pages.home,
            __PageKind::ResetPassword => pages.reset_password,
            __PageKind::VerificationNotice => pages.verification_notice,
            __PageKind::VerifyEmail => pages.verify_email,
        }
    }

    pub(crate) fn redirect_guest(
        &self,
        owner: &Container,
        request: &mut Request,
    ) -> Result<Option<Response>, HttpError> {
        let Some(handler) = self.login else {
            return Ok(None);
        };
        let urls = owner.make::<UrlGenerator>()?.for_request(request);
        remember_and_redirect(urls, handler, request).map(Some)
    }

    pub(crate) fn redirect_home(
        &self,
        owner: &Container,
        request: &Request,
    ) -> Result<Option<Response>, HttpError> {
        let Some(handler) = self.home else {
            return Ok(None);
        };
        let urls = owner.make::<UrlGenerator>()?.for_request(request);
        let target = urls.route_handler(handler, &[])?;
        Ok(Some(
            Redirector::new(urls)
                .to(&target, Default::default())?
                .into(),
        ))
    }
}

pub(super) fn remember_and_redirect(
    urls: UrlGenerator,
    handler: HandlerId,
    request: &mut Request,
) -> Result<Response, HttpError> {
    let target = urls.route_handler(handler, &[])?;
    let redirect = Redirector::new(urls);
    let response = redirect.to(&target, Default::default())?;
    if request.method() == Method::GET && request.has_session() {
        let intended = request.normalized_full_url()?;
        redirect.set_intended_url(request, &intended)?;
    }
    Ok(response.into())
}

fn page_error(message: String) -> RoutingError {
    RoutingError::ExtensionRegistration {
        source: std::io::Error::other(message).into(),
    }
}
