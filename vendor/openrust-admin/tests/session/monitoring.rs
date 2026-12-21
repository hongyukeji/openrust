use super::*;
use openrust::{
    auth::access::GateRegistry,
    foundation::Application,
    http::{HttpError, HttpFuture, Request},
    support::{ProviderResult, ServiceProvider},
};

struct Host;
fn allowed(request: &mut Request) -> HttpFuture<'_, Result<bool, HttpError>> {
    Box::pin(async move {
        Ok(openrust::support::facades::Gate::allows(request, "viewPulse", &[]).await?)
    })
}
impl ServiceProvider for Host {
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            openrust_horizon::Horizon::auth(allowed)?;
            app.make::<openrust_telescope::Telescope>()
                .await?
                .auth(allowed);
            Ok(())
        })
    }
}

async fn monitors() -> TestApp {
    let mut extra = openrust_horizon::package_providers();
    extra.extend(openrust_pulse::package_providers());
    extra.extend(openrust_telescope::package_providers());
    extra.push(Box::new(Host));
    host_with_providers(false, false, extra).await
}

#[tokio::test]
async fn monitoring_links_follow_extension_authorization() {
    let mut app = monitors().await;
    let admin = Client::login(&mut app, "admin@example.test").await;
    let dashboard = || admin.request("GET", "dashboard", json!({}));
    let gates = app.app().make::<GateRegistry>().await.unwrap();
    for enabled in [false, true, false] {
        gates.define("viewPulse", move |_, _| {
            Box::pin(async move { Ok(enabled.into()) })
        });
        let response = app.call(dashboard()).await.unwrap();
        response.assert_ok();
        let data = response.json();
        let links = data["data"]["links"].as_array().unwrap();
        let report = app
            .call(admin.request("GET", "dashboard/system", json!({})))
            .await
            .unwrap();
        report.assert_ok();
        assert_eq!(report.json()["data"]["links"], data["data"]["links"]);
        if enabled {
            assert_eq!(
                links
                    .iter()
                    .map(|l| l["name"].as_str().unwrap())
                    .collect::<Vec<_>>(),
                ["Horizon", "Pulse", "Telescope"]
            );
            for link in links {
                app.call(
                    http::Request::get(link["url"].as_str().unwrap())
                        .header("cookie", &admin.cookie)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap()
                .assert_ok();
            }
        } else {
            assert!(links.is_empty());
        }
    }
}
