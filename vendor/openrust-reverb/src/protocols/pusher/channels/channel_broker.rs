use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::Mutex,
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Member {
    pub user_id: String,
    #[serde(default)]
    pub user_info: Value,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Frame {
    pub event: String,
    #[serde(default, skip_serializing_if = "empty_data")]
    pub data: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
}

fn empty_data(data: &Value) -> bool {
    data.as_str() == Some("")
}

impl Frame {
    pub fn new(event: &str, data: String, channel: Option<&str>) -> Self {
        Self::from_value(event, Value::String(data), channel)
    }

    pub(crate) fn from_value(event: &str, data: Value, channel: Option<&str>) -> Self {
        Self {
            event: event.into(),
            data,
            channel: channel.map(str::to_owned),
            user_id: None,
        }
    }

    fn on_channel(event: &str, data: Value, channel: &str) -> Self {
        Self::new(event, data.to_string(), Some(channel))
    }
}

struct Connection {
    active_channels: usize,
    send: mpsc::Sender<Frame>,
    disconnect: CancellationToken,
    user_id: Option<String>,
}

struct Subscription {
    member: Option<Member>,
    ready: bool,
    distributed: bool,
    join_id: Option<String>,
}

type Subscribers = HashMap<String, Subscription>;

#[derive(Default)]
struct State {
    connections: HashMap<String, Connection>,
    channels: HashMap<String, Subscribers>,
    cached: HashMap<String, Frame>,
}

/// A snapshot of subscriptions in the current listener.
#[derive(Default, Deserialize, Serialize)]
pub(crate) struct Metrics {
    pub(crate) connections: usize,
    pub(crate) channels: BTreeMap<String, ChannelMetrics>,
}

#[derive(Default, Deserialize, Serialize)]
pub(crate) struct ChannelMetrics {
    pub(crate) subscriptions: usize,
    pub(crate) users: BTreeSet<String>,
    pub(crate) cache: Option<Frame>,
}

impl Metrics {
    #[cfg(feature = "redis")]
    pub(crate) fn merge(&mut self, other: Self) {
        self.connections += other.connections;
        for (name, snapshot) in other.channels {
            let current = self.channels.entry(name).or_default();
            current.subscriptions += snapshot.subscriptions;
            current.users.extend(snapshot.users);
            if snapshot.cache.is_some() {
                current.cache = snapshot.cache;
            }
        }
    }
}

/// Maintains one Reverb application's sockets and channel memberships.
#[derive(Default)]
pub struct ChannelBroker {
    state: Mutex<State>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubscriptionError {
    UnknownSocket,
    InvalidChannel,
    InvalidMember,
}

impl ChannelBroker {
    pub fn connect(
        &self,
        socket: String,
        send: mpsc::Sender<Frame>,
        disconnect: CancellationToken,
        limit: Option<usize>,
    ) -> bool {
        let mut state = self.state.lock().unwrap();
        if limit.is_some_and(|limit| state.connections.len() >= limit)
            || state.connections.contains_key(&socket)
        {
            return false;
        }
        state.connections.insert(
            socket,
            Connection {
                active_channels: 0,
                send,
                disconnect,
                user_id: None,
            },
        );
        true
    }

    pub(crate) fn sign_in(&self, socket: &str, user_id: String) -> bool {
        let mut state = self.state.lock().unwrap();
        let Some(connection) = state.connections.get_mut(socket) else {
            return false;
        };
        if let Some(current) = &connection.user_id {
            return current == &user_id;
        }
        connection.user_id = Some(user_id);
        true
    }

    pub fn subscribe(
        &self,
        socket: &str,
        channel: &str,
        member: Option<Member>,
    ) -> Result<(), SubscriptionError> {
        if !valid_delivery_channel(channel) {
            return Err(SubscriptionError::InvalidChannel);
        }
        let presence = channel.starts_with("presence-");
        if presence != member.is_some()
            || member
                .as_ref()
                .is_some_and(|member| member.user_id.is_empty())
        {
            return Err(SubscriptionError::InvalidMember);
        }

        let mut state = self.state.lock().unwrap();
        let connection = state
            .connections
            .get(socket)
            .ok_or(SubscriptionError::UnknownSocket)?;
        if let Some(user_id) = user_channel_id(channel)
            && connection.user_id.as_deref() != Some(user_id)
        {
            return Err(SubscriptionError::InvalidChannel);
        }

        let subscribers = state.channels.entry(channel.into()).or_default();
        let joined = member
            .as_ref()
            .filter(|new| !has_member(subscribers, &new.user_id))
            .cloned();
        let previous = subscribers.remove(socket);
        let new_subscription = previous.is_none();
        let departed = previous
            .and_then(|subscription| subscription.member)
            .filter(|old| {
                member.as_ref().is_none_or(|new| new.user_id != old.user_id)
                    && !has_member(subscribers, &old.user_id)
            });
        subscribers.insert(
            socket.into(),
            Subscription {
                member,
                ready: true,
                distributed: false,
                join_id: None,
            },
        );

        let data = if presence {
            let hash: BTreeMap<_, _> = subscribers
                .values()
                .filter_map(|subscription| subscription.member.as_ref())
                .map(|member| (&member.user_id, &member.user_info))
                .collect();
            let ids: Vec<_> = hash.keys().copied().collect();
            json!({"presence": {"count": ids.len(), "ids": ids, "hash": hash}})
        } else {
            json!({})
        };
        let subscribed = Frame::on_channel("pusher_internal:subscription_succeeded", data, channel);
        if new_subscription {
            state
                .connections
                .get_mut(socket)
                .expect("订阅连接存在")
                .active_channels += 1;
        }
        state.send(socket, &subscribed);
        state.replay_cache(socket, channel);
        if let Some(member) = departed {
            let removed = Frame::on_channel(
                "pusher_internal:member_removed",
                json!({"user_id": member.user_id}),
                channel,
            );
            state.publish(channel, &removed, Some(socket));
        }
        if let Some(member) = joined {
            let added = Frame::on_channel(
                "pusher_internal:member_added",
                json!({"user_id": member.user_id, "user_info": member.user_info}),
                channel,
            );
            state.publish(channel, &added, Some(socket));
        }
        Ok(())
    }

    pub fn unsubscribe(&self, socket: &str, channel: &str) {
        self.state.lock().unwrap().unsubscribe(socket, channel);
    }

    pub fn disconnect(&self, socket: &str) {
        self.remove_connection(socket);
    }

    pub(crate) fn remove_connection(&self, socket: &str) -> Vec<(String, String)> {
        let mut state = self.state.lock().unwrap();
        state.connections.remove(socket);
        let channels: Vec<_> = state
            .channels
            .iter()
            .filter(|(_, subscribers)| subscribers.contains_key(socket))
            .map(|(name, _)| name.clone())
            .collect();
        channels
            .into_iter()
            .filter_map(|channel| {
                state
                    .unsubscribe(socket, &channel)
                    .map(|join| (channel, join))
            })
            .collect()
    }

    pub(crate) fn remove_subscription(&self, socket: &str, channel: &str) -> Option<String> {
        self.state.lock().unwrap().unsubscribe(socket, channel)
    }

    #[cfg(feature = "redis")]
    pub(crate) fn begin_presence(
        &self,
        socket: &str,
        channel: &str,
        member: Member,
    ) -> Result<String, SubscriptionError> {
        if !valid_channel(channel) || !channel.starts_with("presence-") {
            return Err(SubscriptionError::InvalidChannel);
        }
        if member.user_id.is_empty() {
            return Err(SubscriptionError::InvalidMember);
        }
        let mut state = self.state.lock().unwrap();
        if !state.connections.contains_key(socket) {
            return Err(SubscriptionError::UnknownSocket);
        }
        let join = format!("{:032x}", fastrand::u128(..));
        let previous = state.channels.entry(channel.into()).or_default().insert(
            socket.into(),
            Subscription {
                member: Some(member),
                ready: false,
                distributed: true,
                join_id: Some(join.clone()),
            },
        );
        if previous.is_some_and(|subscription| subscription.ready) {
            state
                .connections
                .get_mut(socket)
                .expect("在线频道连接存在")
                .active_channels -= 1;
        }
        Ok(join)
    }

    #[cfg(feature = "redis")]
    pub(crate) fn presence_subscribed(
        &self,
        socket: &str,
        channel: &str,
        join: &str,
        frame: &Frame,
    ) {
        let mut state = self.state.lock().unwrap();
        if let Some(subscription) = state
            .channels
            .get_mut(channel)
            .and_then(|sockets| sockets.get_mut(socket))
            && subscription.distributed
            && !subscription.ready
            && subscription.join_id.as_deref() == Some(join)
        {
            subscription.ready = true;
            state
                .connections
                .get_mut(socket)
                .expect("在线频道连接存在")
                .active_channels += 1;
            state.send(socket, frame);
            state.replay_cache(socket, channel);
        }
    }

    #[cfg(feature = "redis")]
    pub(crate) fn presence_connections(&self) -> Vec<(String, HashMap<String, String>)> {
        self.state
            .lock()
            .unwrap()
            .channels
            .iter()
            .filter_map(|(channel, sockets)| {
                let sockets: HashMap<_, _> = sockets
                    .iter()
                    .filter(|(_, subscription)| subscription.distributed && subscription.ready)
                    .filter_map(|(socket, subscription)| {
                        Some((socket.clone(), subscription.join_id.clone()?))
                    })
                    .collect();
                (!sockets.is_empty()).then(|| (channel.clone(), sockets))
            })
            .collect()
    }

    pub(crate) fn terminate_user(&self, user: &str) {
        let state = self.state.lock().unwrap();
        for connection in state.connections.values() {
            if connection.user_id.as_deref() == Some(user) {
                connection.disconnect.cancel();
            }
        }
        for subscribers in state.channels.values() {
            for (socket, subscription) in subscribers {
                if subscription
                    .member
                    .as_ref()
                    .is_some_and(|member| member.user_id == user)
                    && let Some(connection) = state.connections.get(socket)
                {
                    connection.disconnect.cancel();
                }
            }
        }
    }

    #[cfg(feature = "redis")]
    pub(crate) fn close_presence(&self) {
        let state = self.state.lock().unwrap();
        for sockets in state.channels.values() {
            for (socket, subscription) in sockets {
                if subscription.distributed
                    && let Some(connection) = state.connections.get(socket)
                {
                    connection.disconnect.cancel();
                }
            }
        }
    }

    #[cfg(feature = "redis")]
    pub(crate) fn close_stale_presence(&self, channel: &str, socket: &str, join: &str) {
        let state = self.state.lock().unwrap();
        if state
            .channels
            .get(channel)
            .and_then(|sockets| sockets.get(socket))
            .is_some_and(|subscription| {
                subscription.ready && subscription.join_id.as_deref() == Some(join)
            })
            && let Some(connection) = state.connections.get(socket)
        {
            connection.disconnect.cancel();
        }
    }

    pub(crate) fn client_frame(
        &self,
        socket: &str,
        channel: &str,
        event: &str,
        data: Value,
        members_only: bool,
    ) -> Option<Frame> {
        if !valid_channel(channel) {
            return None;
        }
        let state = self.state.lock().unwrap();
        let subscriber = state
            .channels
            .get(channel)
            .and_then(|sockets| sockets.get(socket))
            .filter(|subscription| subscription.ready);
        if members_only && subscriber.is_none() {
            return None;
        }
        let mut frame = Frame::from_value(event, data, Some(channel));
        frame.user_id = subscriber
            .and_then(|subscription| subscription.member.as_ref())
            .map(|member| member.user_id.clone());
        Some(frame)
    }

    pub fn publish(&self, channel: &str, event: &str, data: String, excluded: Option<&str>) {
        self.broadcast_event(channel, &Frame::new(event, data, Some(channel)), excluded);
    }

    pub(crate) fn broadcast_event(&self, channel: &str, frame: &Frame, excluded: Option<&str>) {
        let mut state = self.state.lock().unwrap();
        if is_cache_channel(channel) && state.channels.contains_key(channel) {
            state.cached.insert(channel.into(), frame.clone());
        }
        state.publish(channel, frame, excluded);
    }

    pub(crate) fn metrics(&self, selected: &[String], prefix: Option<&str>) -> Metrics {
        let state = self.state.lock().unwrap();
        let channels = state
            .channels
            .iter()
            .filter(|(name, _)| user_channel_id(name).is_none())
            .filter(|(channel, _)| selected.is_empty() || selected.contains(channel))
            .filter(|(channel, _)| prefix.is_none_or(|prefix| channel.starts_with(prefix)))
            .filter_map(|(name, subscribers)| {
                let active: Vec<_> = subscribers.values().filter(|item| item.ready).collect();
                (!active.is_empty()).then(|| {
                    (
                        name.clone(),
                        ChannelMetrics {
                            subscriptions: active.len(),
                            users: active
                                .iter()
                                .filter_map(|item| item.member.as_ref())
                                .map(|member| member.user_id.clone())
                                .collect(),
                            cache: state.cached.get(name).cloned(),
                        },
                    )
                })
            })
            .collect();
        Metrics {
            connections: state
                .connections
                .values()
                .filter(|socket| socket.active_channels > 0)
                .count(),
            channels,
        }
    }

    #[cfg(feature = "redis")]
    pub(crate) fn broadcast(&self, channel: &str, frame: &Frame, excluded: Option<&str>) {
        self.state.lock().unwrap().publish(channel, frame, excluded);
    }
}

#[test]
#[cfg(feature = "redis")]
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

impl State {
    fn unsubscribe(&mut self, socket: &str, channel: &str) -> Option<String> {
        let subscribers = self.channels.get_mut(channel)?;
        let subscription = subscribers.remove(socket)?;
        if subscription.ready
            && let Some(connection) = self.connections.get_mut(socket)
        {
            connection.active_channels -= 1;
        }
        let member = subscription.member.filter(|_| !subscription.distributed);
        let departed = member.filter(|member| !has_member(subscribers, &member.user_id));
        if subscribers.is_empty() {
            self.channels.remove(channel);
            self.cached.remove(channel);
        }
        if let Some(member) = departed {
            let removed = Frame::on_channel(
                "pusher_internal:member_removed",
                json!({"user_id": member.user_id}),
                channel,
            );
            self.publish(channel, &removed, None);
        }
        subscription.join_id
    }

    fn replay_cache(&self, socket: &str, channel: &str) {
        if is_cache_channel(channel) {
            match self.cached.get(channel) {
                Some(frame) => self.send(socket, frame),
                None => self.send(
                    socket,
                    &Frame::new("pusher:cache_miss", String::new(), Some(channel)),
                ),
            }
        }
    }

    fn send(&self, socket: &str, frame: &Frame) {
        if let Some(connection) = self.connections.get(socket)
            && connection.send.try_send(frame.clone()).is_err()
        {
            connection.disconnect.cancel();
        }
    }

    fn publish(&self, channel: &str, frame: &Frame, excluded: Option<&str>) {
        if let Some(subscribers) = self.channels.get(channel) {
            for (socket, subscription) in subscribers {
                if subscription.ready && Some(socket.as_str()) != excluded {
                    self.send(socket, frame);
                }
            }
        }
    }
}

fn has_member(subscribers: &Subscribers, user_id: &str) -> bool {
    subscribers
        .values()
        .filter_map(|subscription| subscription.member.as_ref())
        .any(|member| member.user_id == user_id)
}

fn is_cache_channel(channel: &str) -> bool {
    ["cache", "private-cache-", "presence-cache-"]
        .iter()
        .any(|prefix| channel.starts_with(prefix))
}

pub(crate) fn valid_channel(channel: &str) -> bool {
    !channel.is_empty()
        && channel.len() <= 200
        && !channel.starts_with("private-encrypted-")
        && channel.bytes().all(|byte| {
            byte.is_ascii_alphanumeric()
                || matches!(byte, b'_' | b'-' | b'=' | b'@' | b',' | b'.' | b';')
        })
}

pub(crate) fn user_channel_id(channel: &str) -> Option<&str> {
    channel.strip_prefix("#server-to-user-")
}

pub(crate) fn valid_delivery_channel(channel: &str) -> bool {
    user_channel_id(channel).map_or_else(
        || valid_channel(channel),
        |id| !id.is_empty() && !id.chars().any(char::is_control),
    )
}
