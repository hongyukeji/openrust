use openrust::console::{Console, command};
use openrust::container::Inject;
use openrust::foundation::Inspiring;

/// Display an inspiring quote...
#[command("inspire")]
async fn inspire(console: &mut Console, inspiring: Inject<Inspiring>) {
    console.line(inspiring.quote());
}
