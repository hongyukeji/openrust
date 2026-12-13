use super::controller::Controller;
use openrust::{
    http::{HeaderMap, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{RedirectOptions, UrlError},
    support::facades::{App, Config, Redirect},
    view::view,
};

pub(crate) struct HomeController;

impl Controller for HomeController {}

impl HomeController {
    pub(crate) fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async move {
            let mut target = Config::string_or("app.home_url", "");
            let path = target.split(['?', '#']).next().unwrap_or_default().trim();
            if path.is_empty() || path == "/" {
                return Self::welcome(request).await;
            }
            if let Some(query) = request.uri().query().filter(|query| !query.is_empty()) {
                let end = target.find('#').unwrap_or(target.len());
                let separator = match target[..end].split_once('?') {
                    None => "?",
                    Some((_, existing)) if existing.is_empty() || existing.ends_with('&') => "",
                    Some(_) => "&",
                };
                target.insert_str(end, &format!("{separator}{query}"));
            }
            match Redirect::to(&target, RedirectOptions::default()) {
                Ok(redirect) => {
                    let response: Response = redirect.into();
                    let current_url = request.normalized_url()?;
                    let same_page = response.headers()["location"]
                        .to_str()
                        .ok()
                        .and_then(|location| location.split(['?', '#']).next())
                        .is_some_and(|location| location.trim_end_matches('/') == current_url);
                    if same_page {
                        return Self::welcome(request).await;
                    }
                    Ok(response)
                }
                Err(
                    UrlError::InvalidParameter
                    | UrlError::InvalidOrigin
                    | UrlError::InvalidRedirect,
                ) => Self::welcome(request).await,
                Err(error) => Err(error.into()),
            }
        })
    }

    async fn welcome(request: &mut Request) -> Result<Response, HttpError> {
        let locale = App::current_locale()?;
        let mut headers = HeaderMap::new();
        headers.insert("content-language", locale.parse()?);
        #[cfg(feature = "inertia")]
        if Config::get("inertia.home")?.and_then(|value| value.as_bool()) == Some(true) {
            use openrust::{
                Application, contracts::support::Responsable, inertia, support::facades::Lang,
            };
            let name = Config::string_or("app.name", "OpenRust");
            let heading = Lang::get("welcome.heading", &Default::default(), None)?;
            let description = Lang::get(
                "welcome.description",
                &[("name".to_owned(), name)].into(),
                None,
            )?;
            let translate = |key| Lang::get(key, &Default::default(), None);
            let docs_locale =
                if Lang::has_for_locale("welcome.documentation_locale", Some(&locale))? {
                    translate("welcome.documentation_locale")?
                } else {
                    "en".to_owned()
                };
            let direction = if Lang::has_for_locale("languages.direction", Some(&locale))?
                && translate("languages.direction")? == "rtl"
            {
                "rtl"
            } else {
                "ltr"
            };
            let repository = Application::REPOSITORY;
            let docs_root = format!("{repository}/blob/master/docs/{docs_locale}");
            let page = inertia::render(
                "Welcome",
                inertia::props! {
                    locale => locale.clone(), direction, heading, description,
                    read => translate("welcome.read")?,
                    documentation => translate("welcome.documentation")?,
                    documentationUrl => format!("{docs_root}/README.md"),
                    explore => translate("welcome.explore")?,
                    source => translate("welcome.source")?,
                    sourceUrl => repository,
                    deployment => translate("welcome.deployment")?,
                    deploymentUrl => format!("{docs_root}/getting-started/deployment.md"),
                    frameworkVersion => Application::VERSION,
                },
            )
            .with_view_data("locale", &locale);
            return Ok(page.to_response(request).await?.with_headers(headers));
        }
        let page = view("welcome", ());
        Response::view(StatusCode::OK, page, headers, request).await
    }
}
