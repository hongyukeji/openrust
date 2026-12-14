use std::sync::LazyLock;

use crate::http::{
    HttpError, Response, ResponseOutput,
    sse::{Event, EventStream},
};
use futures_util::{StreamExt, stream};

pub(crate) const PATH: &str = "/_dev/reload";

// 同一进程内的所有页面共用标识，网络重连本身不应触发刷新。
static BOOT: LazyLock<String> = LazyLock::new(|| uuid::Uuid::now_v7().simple().to_string());

pub(crate) fn response() -> Result<Response, HttpError> {
    let boot = Event::new("boot", BOOT.as_str());
    EventStream::new(stream::iter([boot]).chain(stream::pending()))
        .without_end_event()
        .into_response()
}

pub(super) fn append_script(html: &mut String, nonce: Option<&str>) {
    html.push_str(r#"<script type="module""#);
    if let Some(nonce) = nonce.filter(|value| !value.is_empty()) {
        html.push_str(" nonce=\"");
        crate::support::escape_html(html, nonce);
        html.push('"');
    }
    html.push_str(&format!(
        r#">
if (!window.__devReloadSource) {{
    let boot = "{boot}";
    const connect = () => {{
        const source = new EventSource("{PATH}");
        window.__devReloadSource = source;
        source.addEventListener("boot", event => {{
            if (boot === event.data) return;
            boot = event.data;
            const restart = new Event("app:restarted", {{ cancelable: true }});
            if (document.dispatchEvent(restart)) location.reload();
        }});
        source.onerror = () => {{
            source.close();
            setTimeout(connect, 500);
        }};
    }};
    connect();
}}
</script>"#,
        boot = BOOT.as_str()
    ));
}
