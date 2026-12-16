#![cfg(feature = "inertia")]

use std::time::Duration;

use openrust::{
    broadcasting::{BroadcastChannel, PresenceChannel, PrivateChannel},
    contracts::{broadcasting::ShouldBroadcast, events::Event},
    foundation::configuration::Routing,
    http::HttpError,
    inertia::{self, BroadcastName, Page, props},
    routing::Router,
    testing::{MakesHttpRequests, TestApp},
};
use serde_json::json;

struct OrderUpdated(bool);

impl Event for OrderUpdated {
    fn name(&self) -> &str {
        Self::NAME
    }
}

impl ShouldBroadcast for OrderUpdated {
    fn broadcast_on(&self) -> Vec<BroadcastChannel> {
        if !self.0 {
            return Vec::new();
        }
        vec![
            "orders".into(),
            PrivateChannel {
                name: "orders.1".into(),
            }
            .into(),
            PresenceChannel {
                name: "warehouse".into(),
            }
            .into(),
        ]
    }

    fn broadcast_as(&self) -> Option<&str> {
        Some("order.updated")
    }
}

impl BroadcastName for OrderUpdated {
    const NAME: &'static str = "OrderUpdated";
}

struct Pages;
impl inertia::Middleware for Pages {}

async fn dashboard() -> Result<Page, HttpError> {
    Ok(inertia::render(
        "Orders/Show",
        props! {
            order => inertia::live(42, inertia::on(&OrderUpdated(true))?)
                .throttle(Duration::from_millis(250)),
            list => inertia::lazy(|| async { 3 }).live(inertia::on_channel::<OrderUpdated>("list")),
        },
    ))
}

#[tokio::test]
async fn partial_reload_uses_the_declared_channels_and_names() {
    let fixture = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"locale":"en","key":"a".repeat(32)})),
                    ("session".into(), json!({"driver":"array"})),
                ]
                .into())
            })
            .with_route_files(Routing::default().web(|router: &mut Router| {
                router
                    .get("/orders", dashboard)
                    .middleware(inertia::middleware(Pages));
                router.get("/invalid", || async {
                    inertia::on(&OrderUpdated(false)).map(|_| "invalid")
                });
                Ok(())
            }))
    })
    .unwrap();
    let app = fixture.app();
    let page = MakesHttpRequests::get(app, "/orders")
        .header("x-inertia", "true")
        .header("x-inertia-partial-component", "Orders/Show")
        .header("x-inertia-partial-data", "order,list")
        .await;
    page.assert_ok();
    let data = page.decode_response_json().unwrap();
    assert_eq!(data["props"]["order"], 42);
    assert_eq!(
        data["liveProps"]["order"],
        json!({
            "listeners": [
                {"channel":{"type":"public","name":"orders"},"events":["order.updated"]},
                {"channel":{"type":"private","name":"orders.1"},"events":["order.updated"]},
                {"channel":{"type":"presence","name":"warehouse"},"events":["order.updated"]}
            ],
            "throttle": 250
        })
    );
    assert_eq!(
        data["liveProps"]["list"]["listeners"],
        json!([
            {"channel":{"type":"public","name":"list"},"events":["OrderUpdated"]}
        ])
    );
    assert!(inertia::on(&OrderUpdated(false)).is_err());
    MakesHttpRequests::get(app, "/invalid")
        .await
        .assert_status(500);
}
