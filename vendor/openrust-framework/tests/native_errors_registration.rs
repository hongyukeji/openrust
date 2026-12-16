use std::{
    fmt,
    sync::{Arc, Mutex},
};

use openrust::{
    Error,
    foundation::{Application, configuration::Routing},
    http::{HttpError, Request, Response, StatusCode},
    support::{
        ProviderResult, ServiceProvider,
        facades::{Redirect, Route},
    },
    testing::{MakesHttpRequests, TestApp},
};
use serde_json::json;

#[derive(Debug)]
struct PaymentFailed;

impl fmt::Display for PaymentFailed {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("payment failed")
    }
}

impl std::error::Error for PaymentFailed {}

#[derive(Debug)]
struct ProviderUnavailable;

impl fmt::Display for ProviderUnavailable {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("provider unavailable")
    }
}

impl std::error::Error for ProviderUnavailable {}

struct Billing;

impl ServiceProvider for Billing {
    fn register<'a>(
        &'a mut self,
        app: &'a Application,
    ) -> openrust::http::HttpFuture<'a, ProviderResult> {
        Box::pin(async {
            app.register_services(|services| {
                services
                    .errors()
                    .status::<PaymentFailed>(409)
                    .render(|_: &PaymentFailed, _: &Request, status| {
                        Some((status, "package renderer"))
                    })
                    .respond(|response: Response, _, _| {
                        response.with_header("x-error-pipeline", "package")
                    });
            })
            .await
        })
    }
}

#[tokio::test]
async fn application_errors_see_final_configuration_and_follow_package_registration() {
    let app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"env":"testing","locale":"en"})),
                    ("billing".into(), json!({"label":"configured renderer"})),
                ]
                .into())
            })
            .with_providers(vec![Box::new(Billing)])
            .with_errors(|errors, config| {
                let label = config
                    .get("billing.label")
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_owned();
                errors
                    .status::<PaymentFailed>(402)
                    .render(move |_: &PaymentFailed, request, status| {
                        (request.trimmed_path() == "checkout").then(|| (status, label.clone()))
                    })
                    .respond(|response, error, _| {
                        assert_eq!(error.status(), StatusCode::PAYMENT_REQUIRED);
                        assert_eq!(response.headers()["x-error-pipeline"], "package");
                        response.with_header("x-error-pipeline", "package,application")
                    });
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/checkout", || Error::from(PaymentFailed))?;
                Route::get("/fallback", || Error::from(PaymentFailed))?;
                Ok(())
            }))
    })
    .unwrap();

    MakesHttpRequests::get(app.app(), "/checkout")
        .await
        .assert_status(402)
        .assert_content("configured renderer")
        .assert_header("x-error-pipeline", "package,application")
        .assert_error::<PaymentFailed>()
        .assert_not_reported::<PaymentFailed>();
    MakesHttpRequests::get(app.app(), "/fallback")
        .await
        .assert_status(402)
        .assert_content("package renderer")
        .assert_header("x-error-pipeline", "package,application");
}

#[tokio::test]
async fn native_reporters_receive_the_owned_error_and_skip_client_errors() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let app = TestApp::create(|builder| {
        builder
            .with_errors({
                let calls = calls.clone();
                move |errors, _| {
                    let typed = calls.clone();
                    errors
                        .dont_report::<std::io::Error>()
                        .report::<ProviderUnavailable>(move |_| typed.lock().unwrap().push("typed"))
                        .report_all(move |error: &Error| {
                            assert!(error.is::<ProviderUnavailable>());
                            assert_eq!(error.status(), StatusCode::SERVICE_UNAVAILABLE);
                            calls.lock().unwrap().push("all");
                        });
                }
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/provider", || Error::new(503, ProviderUnavailable))?;
                Route::get("/declined", || Error::new(402, PaymentFailed))?;
                Route::get("/ignored", || Error::from(std::io::Error::other("quiet")))?;
                Ok(())
            }))
    })
    .unwrap();

    MakesHttpRequests::get(app.app(), "/provider")
        .await
        .assert_status(503)
        .assert_reported::<ProviderUnavailable>();
    MakesHttpRequests::get(app.app(), "/declined")
        .await
        .assert_status(402)
        .assert_nothing_reported();
    MakesHttpRequests::get(app.app(), "/ignored")
        .await
        .assert_status(500)
        .assert_error::<std::io::Error>()
        .assert_nothing_reported();
    assert_eq!(*calls.lock().unwrap(), ["typed", "all"]);
}

fn flash_sensitive_form(
    request: &mut Request,
) -> openrust::http::HttpFuture<'_, Result<openrust::http::RedirectResponse, HttpError>> {
    Box::pin(async move {
        let mode = request.route("mode").unwrap_or_default().to_owned();
        match mode.as_str() {
            "only" => request.flash_only(&["profile", "password", "note"]).await?,
            "except" => request.flash_except(&["unused"]).await?,
            _ => request.flash().await?,
        }
        Ok(Redirect::to("/previous", Default::default())?)
    })
}

fn submit_sensitive_form(
    request: &mut Request,
) -> openrust::http::HttpFuture<'_, Result<openrust::http::RedirectResponse, HttpError>> {
    Box::pin(async move {
        let redirect = Redirect::to("/previous", Default::default())?;
        redirect
            .with_input(
                request,
                Some(json!({
                    "password": "hidden",
                    "profile": { "account": "hidden", "name": "visible" },
                    "note": "visible"
                })),
            )
            .await
    })
}

#[tokio::test]
async fn native_flash_exclusions_apply_to_an_explicit_redirect() {
    let app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| Ok([
                ("app".into(), json!({"env":"testing", "locale":"en", "key":"12345678901234567890123456789012"})),
                ("session".into(), json!({"driver":"array"})),
            ].into()))
            .with_errors(|errors, _| {
                errors.dont_flash(["profile.account"]);
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/submit", submit_sensitive_form)?;
                Route::get("/flash/{mode}", flash_sensitive_form)?;
                Ok(())
            }))
    })
    .unwrap();

    for mode in ["all", "only", "except"] {
        let url = format!(
            "/flash/{mode}?profile%5Baccount%5D=hidden&profile%5Bname%5D=visible&password=hidden&note=visible"
        );
        MakesHttpRequests::get(app.app(), &url)
            .await
            .assert_redirect_to("/previous")
            .assert_session_has(
                "_old_input",
                json!({"profile":{"name":"visible"}, "note":"visible"}),
            );
    }
    MakesHttpRequests::get(app.app(), "/submit")
        .await
        .assert_redirect_to("/previous")
        .assert_session_has(
            "_old_input",
            json!({
                "profile":{"name":"visible"}, "note":"visible"
            }),
        );
}

struct LazyBillingService;
struct LazyBilling;

impl ServiceProvider for LazyBilling {
    fn is_deferred(&self) -> bool {
        true
    }

    fn provides(&self) -> Vec<openrust::container::ServiceKey> {
        vec![openrust::container::ServiceKey::typed::<LazyBillingService>()]
    }

    fn deferred_factory(&self) -> Option<Arc<openrust::support::ProviderFactory>> {
        Some(Arc::new(|| Box::new(Self)))
    }

    fn register<'a>(
        &'a mut self,
        app: &'a Application,
    ) -> openrust::http::HttpFuture<'a, ProviderResult> {
        Box::pin(async {
            app.register_services(|services| {
                services.instance(LazyBillingService);
                services
                    .errors()
                    .status::<PaymentFailed>(409)
                    .render(|_: &PaymentFailed, _, status| Some((status, "lazy renderer")))
                    .respond(|response, _, _| response.with_header("x-error-order", "package"));
            })
            .await
        })
    }
}

#[tokio::test]
async fn deferred_provider_cannot_override_the_application_error_rules() {
    let app = TestApp::create(|builder| {
        builder
            .with_providers(vec![Box::new(LazyBilling)])
            .with_errors(|errors, _| {
                errors
                    .status::<PaymentFailed>(402)
                    .render(|_: &PaymentFailed, request, status| {
                        (request.trimmed_path() != "error-after-fallback")
                            .then_some((status, "application renderer"))
                    })
                    .respond(|response, _, _| {
                        let order = match response.headers().get("x-error-order") {
                            Some(value) if value == "package" => "package,application",
                            _ => "application",
                        };
                        response.with_header("x-error-order", order)
                    });
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/error-before-load", || Error::from(PaymentFailed))?;
                Route::get(
                    "/load-package",
                    |_: openrust::container::Inject<LazyBillingService>| async { "loaded" },
                )?;
                Route::get("/error-after-load", || Error::from(PaymentFailed))?;
                Route::get("/error-after-fallback", || Error::from(PaymentFailed))?;
                Ok(())
            }))
    })
    .unwrap();

    MakesHttpRequests::get(app.app(), "/error-before-load")
        .await
        .assert_status(402)
        .assert_content("application renderer");
    MakesHttpRequests::get(app.app(), "/load-package")
        .await
        .assert_ok()
        .assert_content("loaded");
    MakesHttpRequests::get(app.app(), "/error-after-load")
        .await
        .assert_status(402)
        .assert_content("application renderer")
        .assert_header("x-error-order", "package,application");
    MakesHttpRequests::get(app.app(), "/error-after-fallback")
        .await
        .assert_status(402)
        .assert_content("lazy renderer")
        .assert_header("x-error-order", "package,application");
}
