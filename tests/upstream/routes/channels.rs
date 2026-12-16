use openrust::broadcast::Channels;

pub fn routes(channel: &mut Channels) {
    channel.private("example-channel", async || true);
}
