/*!
 * 应用广播频道的授权规则。
 */

use openrust::broadcast::Channels;

pub fn routes(channels: &mut Channels) {
    // 默认私有频道仅供已认证用户订阅。
    channels.private("default-channel", async || true);
}
