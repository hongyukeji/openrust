use std::{borrow::Cow, fmt::Write as _, fs::File, io::Read as _, path::Path};

use serde_json::{Value, json};

use crate::{
    Error,
    contracts::debug::Exception,
    database::DatabaseError,
    errors::Panic,
    http::{HttpError, Request, StatusCode, middleware::ProtectSensitiveData},
    support::{
        escape_html,
        facades::{App, Vite},
        source_path::display_source_path,
    },
    view::{TemplateError, ViewException},
};

pub(super) struct Diagnostics<'a> {
    error: Option<&'a Error>,
    kind: Option<&'static str>,
    location: Option<(&'a str, u32)>,
    causes: Vec<String>,
    template: Option<&'a ViewException>,
    template_error: Option<&'a TemplateError>,
}

impl<'a> Diagnostics<'a> {
    pub(super) fn new(exception: &'a Exception<'a>) -> Self {
        let error = match exception.downcast_ref::<HttpError>() {
            Some(HttpError::Application(error)) => Some(error),
            _ => None,
        };
        let location = error
            .and_then(location)
            .or_else(|| {
                let origin = exception
                    .downcast_ref::<DatabaseError>()?
                    .query_location()?;
                Some((origin.file(), origin.line()))
            })
            .or_else(|| {
                let origin = exception.shared()?.origin()?;
                Some((origin.file(), origin.line()))
            });
        let causes = match error {
            Some(error) => error.chain().skip(1).take(16).map(message).collect(),
            None => {
                let root = exception.root_error();
                std::iter::successors(root.source(), |cause| cause.source())
                    .take(16)
                    .map(message)
                    .collect()
            }
        };

        let template = ViewException::from_exception(exception);
        let template_error = template.and_then(|exception| {
            let previous: &(dyn std::error::Error + 'static) = exception.previous();
            std::iter::successors(Some(previous), |error| error.source())
                .take(16)
                .find_map(|error| error.downcast_ref::<TemplateError>())
        });
        Self {
            error,
            kind: error
                .map(Error::type_name)
                .or_else(|| exception.type_name()),
            location,
            causes,
            template,
            template_error,
        }
    }

    pub(super) fn fields(&self) -> impl Iterator<Item = (&'static str, Value)> {
        [("causes", json!(self.causes))]
            .into_iter()
            .chain(self.kind.into_iter().map(|kind| ("error", json!(kind))))
            .chain(self.location.into_iter().flat_map(|(file, line)| {
                [
                    ("file", json!(display_source_path(file))),
                    ("line", json!(line)),
                ]
            }))
    }

    pub(super) fn page(&self, request: &Request, status: StatusCode, message: &str) -> String {
        let mut page = format!(
            "<!doctype html><html lang=\"zh-Hans\"><head><meta charset=\"utf-8\">\
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
             <title>{status}</title><style"
        );
        if let Ok(Some(nonce)) = Vite::csp_nonce() {
            page.push_str(" nonce=\"");
            escape_html(&mut page, &nonce);
            page.push('"');
        }
        write!(
            page,
            ">body{{margin:0;padding:1.25rem;font-family:system-ui,sans-serif}}\
             main{{max-width:72rem;margin:auto;overflow-wrap:anywhere}}pre{{overflow:auto;padding:1rem;\
             background:rgba(127,127,127,.12)}}pre span[aria-current]{{background:rgba(255,160,0,.30)}}\
             .line-number{{display:inline-block;min-width:3em;opacity:.7}}dt{{font-weight:bold}}\
             dd{{margin:0 0 .5rem;color:inherit}}</style></head><body><main><h1>{status}</h1><p>"
        )
        .expect("writing to String");
        escape_html(&mut page, message);
        page.push_str("</p>");
        if let Some(kind) = self.kind {
            page.push_str("<dl>");
            entry(&mut page, "异常类型", kind);
            page.push_str("</dl>");
        }

        let base = App::base_path("")
            .ok()
            .and_then(|path| path.canonicalize().ok());
        if let Some((file, line)) = self.location {
            let label = if self.error.is_some_and(Error::is::<Panic>) {
                "Panic 位置"
            } else {
                "调用位置"
            };
            source_panel(
                &mut page,
                label,
                base.as_deref(),
                Path::new(file),
                Some(line as usize),
                None,
            );
        }
        if let Some(error) = self.template_error {
            source_panel(
                &mut page,
                "视图模板",
                base.as_deref(),
                error.path(),
                error.line_number(),
                error.file_contents(),
            );
        } else if let Some(template) = self.template {
            source_panel(
                &mut page,
                "视图模板",
                base.as_deref(),
                template.path(),
                None,
                None,
            );
        }
        if !self.causes.is_empty() {
            page.push_str("<h2>异常来源</h2><ol>");
            for cause in &self.causes {
                page.push_str("<li>");
                escape_html(&mut page, cause);
                page.push_str("</li>");
            }
            page.push_str("</ol>");
        }
        if let Some(trace) = self.error.and_then(Error::backtrace) {
            page.push_str("<details><summary>调用栈</summary><pre>");
            escape_html(&mut page, &limit(&trace.to_string(), 16_384));
            page.push_str("</pre></details>");
        }
        append_request(&mut page, request);
        page.push_str("</main></body></html>");
        page
    }
}

fn message(error: &(dyn std::error::Error + 'static)) -> String {
    limit(&error.to_string(), 2048)
}

fn limit(value: &str, bytes: usize) -> String {
    value[..value.floor_char_boundary(bytes)].to_owned()
}

fn location(error: &Error) -> Option<(&str, u32)> {
    if let Some(location) = error.location() {
        return Some((location.file(), location.line()));
    }

    let location = error.downcast_ref::<Panic>()?.location()?;
    Some((&location.file, location.line))
}

fn append_request(page: &mut String, request: &Request) {
    page.push_str("<h2>请求</h2><dl>");
    entry(page, "方法", request.method().as_str());
    let protected = ProtectSensitiveData::path(request.attributes());
    let path = protected
        .as_deref()
        .unwrap_or_else(|| request.effective_uri().path());
    entry(page, "路径", &limit(path, 2048));
    page.push_str("</dl>");

    page.push_str("<h2>请求头</h2><dl>");
    for (name, value) in request
        .headers()
        .iter()
        .filter(|(name, value)| {
            !value.is_sensitive()
                && (protected.is_none() || name.as_str() != "referer")
                && !matches!(
                    name.as_str(),
                    "authorization"
                        | "cookie"
                        | "proxy-authorization"
                        | "x-api-key"
                        | "x-csrf-token"
                        | "x-xsrf-token"
                )
        })
        .take(64)
    {
        entry(
            page,
            name.as_str(),
            &limit(&String::from_utf8_lossy(value.as_bytes()), 1024),
        );
    }
    page.push_str("</dl>");

    if let Some(route) = request.current_route() {
        page.push_str("<h2>路由</h2><dl>");
        entry(page, "处理器", route.handler());
        entry(page, "模板", route.uri());
        if protected.is_none() {
            for (name, value) in route.params() {
                entry(page, name, &limit(value, 1024));
            }
        }
        page.push_str("</dl>");
    }
}

fn entry(page: &mut String, key: &str, value: &str) {
    page.push_str("<dt>");
    escape_html(page, key);
    page.push_str("</dt><dd>");
    escape_html(page, value);
    page.push_str("</dd>");
}

fn source_panel(
    page: &mut String,
    label: &str,
    base: Option<&Path>,
    file: &Path,
    line: Option<usize>,
    contents: Option<&str>,
) {
    let shown = base
        .and_then(|base| file.strip_prefix(base).ok())
        .unwrap_or(file);
    write!(page, "<h2>{label}</h2><p><code>").expect("写入字符串");
    escape_html(page, display_source_path(&shown.to_string_lossy()));
    if let Some(line) = line {
        write!(page, ":{line}").expect("写入字符串");
    }
    page.push_str("</code></p>");

    let contents = contents.map(Cow::Borrowed).or_else(|| {
        base.and_then(|base| read_source(base, file))
            .map(Cow::Owned)
    });
    let Some(contents) = contents else {
        page.push_str("<p>源码不可用。</p>");
        return;
    };
    page.push_str("<pre><code>");
    let first = line.unwrap_or(1).saturating_sub(5).max(1);
    for (index, text) in contents.lines().enumerate().skip(first - 1).take(17) {
        let number = index + 1;
        let current = if line == Some(number) {
            " aria-current=\"true\""
        } else {
            ""
        };
        write!(
            page,
            "<span{current}><span class=\"line-number\">{number}</span> "
        )
        .expect("写入字符串");
        escape_html(page, &limit(text, 2048));
        page.push_str("</span>\n");
    }
    page.push_str("</code></pre>");
}

fn read_source(base: &Path, file: &Path) -> Option<String> {
    let resolved = base.join(file).canonicalize().ok()?;
    if !resolved.starts_with(base)
        || !matches!(
            resolved.extension()?.to_str()?,
            "rs" | "html" | "php" | "jinja" | "j2"
        )
        || !resolved.metadata().ok()?.is_file()
    {
        return None;
    }
    let mut source = String::new();
    File::open(resolved)
        .ok()?
        .take(256 * 1024)
        .read_to_string(&mut source)
        .ok()?;
    Some(source)
}
