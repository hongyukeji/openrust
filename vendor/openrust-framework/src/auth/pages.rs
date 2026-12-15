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

/// 认证页面的处理器和标记位置。
#[derive(Clone, Copy, Debug)]
pub struct Page {
    pub handler: HandlerId,
    location: &'static str,
}

/// 当前应用发现的认证页面。
#[derive(Clone, Copy, Debug, Default)]
pub struct Pages {
    login: Option<Page>,
    home: Option<Page>,
    pub reset_password: Option<Page>,
    verification_notice: Option<Page>,
    pub verify_email: Option<Page>,
}

pub(crate) type AuthPages = Pages;

impl Pages {
    pub(super) fn mark(
        &mut self,
        kind: __PageKind,
        handler: HandlerId,
        location: &'static str,
        problems: &mut Vec<String>,
    ) {
        let slot = match kind {
            __PageKind::Login => &mut self.login,
            __PageKind::Home => &mut self.home,
            __PageKind::ResetPassword => &mut self.reset_password,
            __PageKind::VerificationNotice => &mut self.verification_notice,
            __PageKind::VerifyEmail => &mut self.verify_email,
        };
        let existing = slot.get_or_insert(Page { handler, location });
        if existing.handler != handler {
            problems.push(format!(
                "{kind:?} 认证页面重复登记：{} ({}) 和 {} ({})",
                existing.handler.name, existing.location, handler.name, location
            ));
        }
    }

    pub(crate) fn discover(
        routes: &RouteTable,
        service_crates: &[&str],
        auth_crates: &super::configuration::AuthPageCrates,
    ) -> Result<Self, RoutingError> {
        let mut pages = Self::default();
        let mut problems = Vec::new();
        for &(kind, handler, location) in &auth_crates.explicit {
            pages.mark(kind, handler, location, &mut problems);
        }
        let mut marks: Vec<_> = inventory::iter::<__Page>.into_iter().collect();
        marks.sort_unstable_by_key(|mark| (mark.crate_name, mark.location));
        for mark in marks {
            let handler = (mark.handler)();
            if !service_crates.contains(&mark.crate_name)
                && !auth_crates.contains(mark.crate_name)
                && routes.for_handler(handler).next().is_none()
            {
                continue;
            }
            pages.mark(mark.kind, handler, mark.location, &mut problems);
        }
        problems.extend(pages.check_routes(routes));
        if problems.is_empty() {
            Ok(pages)
        } else {
            Err(page_error(problems.join("\n")))
        }
    }

    /// 检查已标记页面的 GET 路由及生成链接所需的路径参数。
    pub fn check_routes(&self, routes: &RouteTable) -> Vec<String> {
        let mut problems = Vec::new();
        for (kind, page) in [
            (__PageKind::Login, self.login),
            (__PageKind::Home, self.home),
            (__PageKind::ResetPassword, self.reset_password),
            (__PageKind::VerificationNotice, self.verification_notice),
            (__PageKind::VerifyEmail, self.verify_email),
        ] {
            let Some(page) = page else { continue };
            let required: &[&str] = match kind {
                __PageKind::ResetPassword => &["token"],
                __PageKind::VerifyEmail => &["id", "hash"],
                _ => &[],
            };
            let mut found = false;
            for route in routes.for_handler(page.handler) {
                if !route
                    .methods
                    .iter()
                    .any(|method| matches!(method.as_str(), "GET" | "ANY"))
                {
                    continue;
                }
                found = true;
                for parameter in required {
                    if !route.uri.contains(&format!("{{{parameter}}}")) {
                        problems.push(format!(
                            "{kind:?} 认证页面 {} ({}) 的路由 {} 缺少参数 {{{parameter}}}",
                            page.handler.name, page.location, route.uri
                        ));
                    }
                }
            }
            if !found {
                problems.push(format!(
                    "{kind:?} 认证页面 {} ({}) 需要登记 GET 路由",
                    page.handler.name, page.location
                ));
            }
        }
        problems
    }

    pub(crate) fn check_verification(&self, container: &Container) -> Result<(), BootstrapError> {
        use super::configuration::SessionConfigured;

        if !container.bound::<SessionConfigured>() {
            // 兼容应用自行配置的守卫和旧版邮箱验证路由。
            return Ok(());
        }
        let session = container.make::<SessionConfigured>()?;
        let problems = self.verification_problems(Some(&session));
        if problems.is_empty() {
            Ok(())
        } else {
            Err(BootstrapError::AuthenticationFailed { problems })
        }
    }

    pub(super) fn verification_problems(
        &self,
        session: Option<&super::configuration::SessionConfigured>,
    ) -> Vec<String> {
        let mut problems = Vec::new();
        let user = session.map_or("未配置", |session| session.user);
        if session.is_some_and(|session| session.verifies_email) {
            if self.verify_email.is_none() {
                problems.push(format!(
                    "会话用户 `{}` 派生了 MustVerifyEmail，请为含 {{id}} 和 {{hash}} 的 GET 路由标记 #[auth::page(verify_email)]",
                    user,
                ));
            }
        } else if !session.is_some_and(|session| session.legacy_pages) {
            for (kind, page) in [
                ("verification_notice", self.verification_notice),
                ("verify_email", self.verify_email),
            ] {
                if page.is_some() {
                    problems.push(format!(
                        "已声明 #[auth::page({kind})]，请为会话用户 `{}` 派生 MustVerifyEmail",
                        user,
                    ));
                }
            }
        }
        problems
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
        .map(|page| page.handler)
    }

    pub(crate) fn redirect_guest(
        &self,
        owner: &Container,
        request: &mut Request,
    ) -> Result<Option<Response>, HttpError> {
        let Some(Page { handler, .. }) = self.login else {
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
        let Some(Page { handler, .. }) = self.home else {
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
