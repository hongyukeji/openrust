use openrust::console::{Console, command};
use openrust::container::Inject;
use openrust::foundation::Inspiring;

/// Display an inspiring quote
#[command("inspire")]
async fn inspire(console: &mut Console, inspiring: Inject<Inspiring>) -> openrust::Result<()> {
    let quote = inspiring.quote();
    if let Some((text, author)) = quote.rsplit_once(" - ") {
        console.comment(&format!(
            "\n  <options=bold>“ {text} ”</>\n  <fg=gray>— {author}</>\n"
        ))?;
    } else {
        console.line(quote);
    }
    Ok(())
}
