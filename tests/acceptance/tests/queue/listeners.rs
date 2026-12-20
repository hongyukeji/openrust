mod app {
    pub mod events {
        pub mod order_placed;
    }
    pub mod listeners {
        pub mod notify_order;
        pub mod queue_order;
    }
}
fn main() {
    use app::{
        events::order_placed::OrderPlaced,
        listeners::{notify_order, queue_order},
    };
    let mut registry = openrust::events::ListenerRegistry::default();
    queue_order::register::<OrderPlaced>(&mut registry, OrderPlaced::NAME).unwrap();
    notify_order::register(&mut registry, OrderPlaced::NAME).unwrap();
}
