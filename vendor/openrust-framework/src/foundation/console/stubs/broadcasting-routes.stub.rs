/*!
 * 应用广播频道的授权规则。
 */

use openrust::broadcast::Channels;

pub(crate) fn register(channels: &mut Channels) {
    // 示例私有频道仅供已认证用户订阅。
    channels.private("example-channel", || async { true });
}
