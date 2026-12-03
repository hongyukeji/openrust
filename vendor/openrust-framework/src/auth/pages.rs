use crate::{
    container::Container,
    contracts::container::Container as _,
    http::{HttpError, Method, Request, Response},
    routing::{HandlerId, Redirector, RouteTable, RoutingError, UrlGenerator},
};

#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub enum __PageKind {
    Login,
    Home,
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
}

impl AuthPages {
    pub(crate) fn discover(routes: &RouteTable, crates: &[&str]) -> Result<Self, RoutingError> {
        let mut pages = Self::default();
        let mut marks: Vec<_> = inventory::iter::<__Page>.into_iter().collect();
        marks.sort_unstable_by_key(|mark| (mark.crate_name, mark.location));
        for mark in marks {
            let handler = (mark.handler)();
            let mut routes = routes.for_handler(handler);
            let active = routes.next();
            if active.is_none() && !crates.contains(&mark.crate_name) {
                continue;
            }
            let get = active
                .into_iter()
                .chain(routes)
                .any(|route| route.method.split('|').any(|method| method == "GET"));
            if !get {
                return Err(page_error(format!(
                    "{:?} 认证页面 {} 需要登记 GET 路由",
                    mark.kind, mark.location
                )));
            }
            let slot = match mark.kind {
                __PageKind::Login => &mut pages.login,
                __PageKind::Home => &mut pages.home,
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

    pub(crate) fn redirect_guest(
        &self,
        owner: &Container,
        request: &mut Request,
    ) -> Result<Option<Response>, HttpError> {
        let Some(handler) = self.login else {
            return Ok(None);
        };
        let urls = owner.make::<UrlGenerator>()?.for_request(request);
        let target = urls.route_handler(handler, &[])?;
        let redirect = Redirector::new(urls);
        let response = redirect.to(&target, Default::default())?;
        if request.method() == Method::GET && request.has_session() {
            let intended = request.full_url()?;
            redirect.set_intended_url(request, &intended)?;
        }
        Ok(Some(response.into()))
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

fn page_error(message: String) -> RoutingError {
    RoutingError::ExtensionRegistration {
        source: std::io::Error::other(message).into(),
    }
}
