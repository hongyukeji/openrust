use super::*;

#[test]
fn only_latest_presence_join_can_acknowledge_once() {
    let broker = ChannelBroker::default();
    let (send, mut receive) = tokio::sync::mpsc::channel(4);
    let socket = "1.1";
    let channel = "presence-test";
    let disconnected = tokio_util::sync::CancellationToken::new();
    assert!(broker.connect(socket.into(), send, disconnected.clone(), None));
    let join = |user: &str| {
        broker
            .begin_presence(
                socket,
                channel,
                Member {
                    user_id: user.into(),
                    user_info: json!({}),
                },
            )
            .unwrap()
    };
    let old = join("old");
    let current = join("current");
    let frame = Frame::on_channel("pusher_internal:subscription_succeeded", json!({}), channel);
    let message = || broker.client_frame(socket, channel, "client-test", Value::Null, true);
    broker.presence_subscribed(socket, channel, &old, &frame);
    assert!(message().is_none());
    assert!(receive.try_recv().is_err());
    broker.presence_subscribed(socket, channel, &current, &frame);
    assert_eq!(message().unwrap().user_id.as_deref(), Some("current"));
    receive.try_recv().unwrap();
    broker.presence_subscribed(socket, channel, &current, &frame);
    assert!(receive.try_recv().is_err());
    let leases = broker.presence_connections();
    assert_eq!(leases[0].1.get(socket), Some(&current));
    broker.close_stale_presence(channel, socket, &old);
    assert!(!disconnected.is_cancelled());
    broker.close_stale_presence(channel, socket, &current);
    assert!(disconnected.is_cancelled());
    assert_eq!(broker.remove_subscription(socket, channel), Some(current));
    assert_eq!(broker.remove_subscription(socket, channel), None);
    let pending = join("pending");
    assert_eq!(
        broker.remove_connection(socket),
        vec![(channel.to_owned(), pending)]
    );
    assert!(broker.remove_connection(socket).is_empty());
}
