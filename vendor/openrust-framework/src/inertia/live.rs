use crate::{
    broadcasting::BroadcastChannel, contracts::broadcasting::ShouldBroadcast, http::HttpError,
};

use super::{LiveChannel, LiveListener};

/// 无需构造事件即可订阅时使用的固定广播名。
pub trait BroadcastName: ShouldBroadcast {
    const NAME: &'static str;
}

/// 订阅事件声明的全部频道。事件别名与实际广播一致。
pub fn on<E: ShouldBroadcast>(event: &E) -> Result<Vec<LiveListener>, HttpError> {
    let channels = event.broadcast_on();
    if channels.is_empty() {
        return Err(HttpError::Internal {
            source: std::io::Error::other(format!(
                "事件 {} 未配置实时属性的广播频道",
                std::any::type_name::<E>()
            ))
            .into(),
        });
    }
    let name = event.broadcast_as().unwrap_or_else(|| event.name());
    Ok(channels
        .into_iter()
        .map(|channel| LiveListener::new(channel.into(), [name]))
        .collect())
}

/// 在指定频道订阅固定名称。运行时别名使用 `on`。
pub fn on_channel<E: BroadcastName>(channel: impl Into<BroadcastChannel>) -> Vec<LiveListener> {
    vec![LiveListener::new(channel.into().into(), [E::NAME])]
}

impl From<BroadcastChannel> for LiveChannel {
    fn from(channel: BroadcastChannel) -> Self {
        match channel {
            BroadcastChannel::Public(channel) => Self::public(channel.name),
            BroadcastChannel::Private(channel) => Self::private(channel.name),
            BroadcastChannel::Presence(channel) => Self::presence(channel.name),
        }
    }
}
