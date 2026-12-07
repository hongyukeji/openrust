//! 页面头部元数据及 HTML 响应断言。

mod config;
mod element;
mod pagination;
mod render;
mod resolve;
pub mod schema;
mod testing;

use indexmap::IndexMap;

pub use self::config::HeadConfig;
use self::element::{Element, Key};
pub use self::element::{
    Feed, Icon, ImagePreview, ImageType, Link, Media, Meta, OgAudio, OgImage, OgType, OgVideo,
    Preload, Robots, TwitterCard, TwitterImage,
};
pub use self::pagination::Paginated;
use self::render::{Page, Urls};
pub(crate) use self::resolve::RequestHead;
use self::schema::{Schema, SchemaEntry};
pub use self::testing::AssertableHead;
use crate::{
    contracts::{container::Container as _, routing::UrlGenerator as _},
    http::{HttpError, request_context},
    support::{
        HtmlString,
        facades::{Config, Url, current_container},
    },
};

/// Metadata for a page's `<head>`, for any layer: the defaults, a route group, a route, a
/// handler, or an error page.
///
/// Every method takes the head by value and returns it. A head is plain data, so two heads never
/// share state:
///
/// ```
/// use openrust::head::{Head, Robots};
///
/// let head = Head::new()
///     .title("About")
///     .description("Who we are.")
///     .canonical()
///     .robots([Robots::Index, Robots::Follow]);
/// ```
///
/// Each tag has one entry. [`description`](Self::description) and `meta("description", ..)` write
/// the same entry, so the later call wins and only one tag renders.
#[derive(Debug, Clone, Default)]
#[must_use]
pub struct Head {
    title: Option<Title>,
    title_template: Option<TitleTemplate>,
    elements: IndexMap<Key, Element>,
}

#[derive(Debug, Clone)]
enum Title {
    /// Rendered through the title template, unless it's in the defaults.
    Page(String),
    /// Rendered as written.
    Exact(String),
}

/// A title template, split at its one `%s`.
#[derive(Debug, Clone)]
struct TitleTemplate {
    before: String,
    after: String,
}

impl TitleTemplate {
    fn render(&self, title: &str) -> String {
        format!("{}{title}{}", self.before, self.after)
    }
}

impl Head {
    /// An empty head.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the `<title>`. Unless the title is in the defaults, it renders through the
    /// [title template](Self::title_template), such as `About · Example`.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(Title::Page(title.into()));
        self
    }

    /// Sets the `<title>` exactly as written, without the title template.
    pub fn exact_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(Title::Exact(title.into()));
        self
    }

    /// Sets the template that titles render through. The defaults' own title and exact titles
    /// skip the template. `%s` stands for the page's title, and the highest layer's template
    /// wins. Without a template, a title renders as `%s · {app name}`, such as `About · Example`.
    /// A template of `%s` renders titles as written:
    ///
    /// ```
    /// use openrust::head::Head;
    ///
    /// let defaults = Head::new().title_template("%s | Example News");
    /// ```
    ///
    /// # Panics
    ///
    /// Panics when the template doesn't contain `%s` exactly once.
    #[track_caller]
    pub fn title_template(mut self, template: impl Into<String>) -> Self {
        let template = template.into();
        let mut parts = template.split("%s");
        let (Some(before), Some(after), None) = (parts.next(), parts.next(), parts.next()) else {
            panic!("the title template `{template}` must contain `%s` exactly once");
        };

        self.title_template = Some(TitleTemplate {
            before: before.to_owned(),
            after: after.to_owned(),
        });
        self
    }

    /// Sets `<meta name="description">`. Open Graph and Twitter descriptions fall back to it.
    pub fn description(self, description: impl Into<String>) -> Self {
        self.meta("description", description)
    }

    /// Adds a canonical link to the current page's URL, without its query string. The URL starts
    /// with the request's origin, as [`url::to`](crate::support::facades::Url::to) URLs do. Outside a request, no
    /// link renders.
    ///
    /// Error pages leave out the canonical link unless the error metadata from
    /// [`HeadConfig::errors`] or [`HeadConfig::error`] sets one.
    pub fn canonical(self) -> Self {
        self.link(Link::current_page("canonical", Vec::new()))
    }

    /// Adds a canonical link to the current page's URL that keeps only the listed query
    /// parameters, in the order listed. Listed parameters that the request doesn't have are left
    /// out, and when none remain, the URL has no `?`. Otherwise, it works like
    /// [`canonical`](Self::canonical).
    ///
    /// On `/blog?utm_source=news&page=2`, this links to `https://example.com/blog?page=2`:
    ///
    /// ```
    /// use openrust::head::Head;
    ///
    /// let head = Head::new().canonical_with_query(["page"]);
    /// ```
    pub fn canonical_with_query(self, kept: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        let kept = kept
            .into_iter()
            .map(|name| name.as_ref().to_owned())
            .collect();

        self.link(Link::current_page("canonical", kept))
    }

    /// Adds a canonical link to `url`. A path, such as `/about`, resolves against the request's
    /// origin, as [`url::to`](crate::support::facades::Url::to) does. Error pages leave this link out, as they do
    /// for [`canonical`](Self::canonical).
    pub fn canonical_url(self, url: impl Into<String>) -> Self {
        self.link(Link::new("canonical", url))
    }

    /// Sets `<meta name="robots">` from one directive or several, such as `robots(Robots::None)`
    /// or `robots([Robots::NoIndex, Robots::Follow])`.
    pub fn robots(self, robots: impl IntoIterator<Item = Robots>) -> Self {
        let directives: Vec<String> = robots.into_iter().map(Robots::directive).collect();
        self.meta("robots", directives.join(", "))
    }

    /// Asks search engines not to index the page or follow its links, with `noindex, nofollow`.
    pub fn hidden_from_robots(self) -> Self {
        self.robots([Robots::NoIndex, Robots::NoFollow])
    }

    /// Sets `og:type`.
    pub fn og_type(self, kind: OgType) -> Self {
        self.meta("og:type", kind.into_content())
    }

    /// Sets `og:title`. Without it, Open Graph uses the page's title.
    pub fn og_title(self, title: impl Into<String>) -> Self {
        self.meta("og:title", title)
    }

    /// Sets `og:description`. Without it, Open Graph uses the page's description.
    pub fn og_description(self, description: impl Into<String>) -> Self {
        self.meta("og:description", description)
    }

    /// Sets `og:site_name`.
    pub fn og_site_name(self, name: impl Into<String>) -> Self {
        self.meta("og:site_name", name)
    }

    /// Sets `og:locale`, such as `en_US`.
    pub fn og_locale(self, locale: impl Into<String>) -> Self {
        self.meta("og:locale", locale)
    }

    /// Adds an Open Graph image, keyed by its URL as written. A page's images replace the
    /// defaults' images.
    ///
    /// Crawlers need absolute URLs, so a path, such as `/hero.jpg`, resolves against the request's
    /// origin when the head renders, as [`url::to`](crate::support::facades::Url::to) does. Outside a request, the
    /// path resolves against `app.url`. The image's secure URL, videos, audio files, and
    /// [`twitter_image`](Self::twitter_image) resolve the same way.
    pub fn og_image(self, image: impl Into<OgImage>) -> Self {
        self.put(Element::OgMedia(image.into().0))
    }

    /// Adds an Open Graph video, keyed by its URL as written. A page's videos replace the
    /// defaults' videos. A path resolves against the request's origin, as it does for
    /// [`og_image`](Self::og_image).
    pub fn og_video(self, video: impl Into<OgVideo>) -> Self {
        self.put(Element::OgMedia(video.into().0))
    }

    /// Adds an Open Graph audio file, keyed by its URL as written. A page's audio files replace
    /// the defaults' audio files. A path resolves against the request's origin, as it does for
    /// [`og_image`](Self::og_image).
    pub fn og_audio(self, audio: impl Into<OgAudio>) -> Self {
        self.put(Element::OgMedia(audio.into().0))
    }

    /// Sets `twitter:card`. Once a head has any Twitter tag, such as this one, missing Twitter
    /// tags fall back to the Open Graph and document tags.
    pub fn twitter_card(self, card: TwitterCard) -> Self {
        self.meta("twitter:card", card.as_str())
    }

    /// Sets `twitter:site` to the site's handle, such as `@example`.
    pub fn twitter_site(self, handle: impl Into<String>) -> Self {
        self.meta("twitter:site", handle)
    }

    /// Sets `twitter:creator` to the author's handle.
    pub fn twitter_creator(self, handle: impl Into<String>) -> Self {
        self.meta("twitter:creator", handle)
    }

    /// Sets `twitter:title`. Without it, Twitter uses `og:title`, and then the page's title.
    pub fn twitter_title(self, title: impl Into<String>) -> Self {
        self.meta("twitter:title", title)
    }

    /// Sets `twitter:description`. Without it, Twitter uses `og:description`, and then the page's
    /// description.
    pub fn twitter_description(self, description: impl Into<String>) -> Self {
        self.meta("twitter:description", description)
    }

    /// Sets `twitter:image`. Without it, Twitter uses the first Open Graph image and its alt text.
    /// A path resolves against the request's origin, as it does for [`og_image`](Self::og_image).
    pub fn twitter_image(self, image: impl Into<TwitterImage>) -> Self {
        self.put(Element::TwitterImage(image.into()))
    }

    /// Sets `<meta name="theme-color">`.
    pub fn theme_color(self, color: impl Into<String>) -> Self {
        self.meta("theme-color", color)
    }

    /// Sets `<meta name="theme-color">` for a media query, such as [`Media::Dark`].
    pub fn theme_color_for(self, media: impl Into<Media>, color: impl Into<String>) -> Self {
        self.meta_tag(Meta::name("theme-color", color).media(media))
    }

    /// Sets `<meta name="application-name">`.
    pub fn application_name(self, name: impl Into<String>) -> Self {
        self.meta("application-name", name)
    }

    /// Sets `<meta name="color-scheme">`, such as `light dark`.
    pub fn color_scheme(self, scheme: impl Into<String>) -> Self {
        self.meta("color-scheme", scheme)
    }

    /// Adds `<meta name="mobile-web-app-capable" content="yes">`, so that a page saved to the home
    /// screen opens without the browser's interface.
    pub fn web_app_capable(self) -> Self {
        self.meta("mobile-web-app-capable", "yes")
    }

    /// Adds an icon, keyed by its URL.
    pub fn icon(self, icon: impl Into<Icon>) -> Self {
        self.link(icon.into().link("icon"))
    }

    /// Adds an Apple touch icon, keyed by its URL.
    pub fn apple_touch_icon(self, icon: impl Into<Icon>) -> Self {
        self.link(icon.into().link("apple-touch-icon"))
    }

    /// Sets the URL of the web app manifest.
    pub fn manifest(self, href: impl Into<String>) -> Self {
        self.link(Link::new("manifest", href))
    }

    /// Preloads a resource that the page needs soon. A font preload also gets `crossorigin`.
    pub fn preload(self, href: impl Into<String>, destination: Preload) -> Self {
        self.link(destination.link(href.into()))
    }

    /// Prefetches a resource that a later page may need.
    pub fn prefetch(self, href: impl Into<String>) -> Self {
        self.link(Link::new("prefetch", href))
    }

    /// Connects to an origin early, such as a font host.
    pub fn preconnect(self, href: impl Into<String>) -> Self {
        self.link(Link::new("preconnect", href))
    }

    /// Resolves an origin's DNS early.
    pub fn dns_prefetch(self, href: impl Into<String>) -> Self {
        self.link(Link::new("dns-prefetch", href))
    }

    /// Links to the previous page of a paginated series. Pair it with
    /// [`canonical_with_query`](Self::canonical_with_query) so that each page has its own
    /// canonical URL.
    pub fn prev_page(self, href: impl Into<String>) -> Self {
        self.link(Link::new("prev", href))
    }

    /// Links to the next page of a paginated series.
    pub fn next_page(self, href: impl Into<String>) -> Self {
        self.link(Link::new("next", href))
    }

    /// Sets pagination metadata from a paginator: a canonical URL preserving the paginator's query
    /// parameter (such as `page` or `cursor`) along with `<link rel="prev">` and
    /// `<link rel="next">` links when present.
    /// Cursor links that exceed the encoding limit are omitted individually.
    ///
    /// ```no_run
    /// use openrust::head::{self, Head};
    /// use openrust::pagination::SimplePaginator;
    ///
    /// fn attach(products: &SimplePaginator<String>) {
    ///     head::merge(Head::new().paginated(products));
    /// }
    /// ```
    pub fn paginated(self, paginator: &impl Paginated) -> Self {
        let mut head = self.canonical_with_query([paginator.page_param()]);
        if let Some(prev) = paginator.previous_page_url() {
            head = head.prev_page(prev);
        }
        if let Some(next) = paginator.next_page_url() {
            head = head.next_page(next);
        }
        head
    }

    /// Links to the page in another language, keyed by its locale, such as
    /// `alternate("fr", "https://example.com/fr")`.
    pub fn alternate(self, locale: impl Into<String>, href: impl Into<String>) -> Self {
        self.link(Link::new("alternate", href).attr("hreflang", locale))
    }

    /// Adds an RSS or Atom feed, keyed by its URL.
    pub fn feed(self, feed: Feed) -> Self {
        self.link(feed.link())
    }

    /// Adds a `<meta>` tag, keyed by its name. Open Graph names, such as `og:locale:alternate` and
    /// `article:author`, render with `property`, and other names render with `name`. A name that
    /// has its own method writes the same entry as that method, so `meta("og:image", url)` is
    /// the same as `og_image(url)`.
    ///
    /// ```
    /// use openrust::head::Head;
    ///
    /// let head = Head::new().meta("format-detection", "telephone=no");
    /// ```
    pub fn meta(self, name: impl Into<String>, content: impl Into<String>) -> Self {
        self.meta_tag(Meta::auto(name, content))
    }

    /// Adds a `<meta>` tag with an attribute or media query of your choosing.
    ///
    /// ```
    /// use openrust::head::{Head, Media, Meta};
    ///
    /// let head = Head::new().meta_tag(Meta::name("theme-color", "#111827").media(Media::Dark));
    /// ```
    pub fn meta_tag(self, meta: Meta) -> Self {
        self.put(Element::from_meta(meta))
    }

    /// Adds a `<link>` tag. A link shares its key with the method that writes the same link, so a
    /// `canonical` link replaces the one from [`canonical`](Self::canonical).
    pub fn link(self, link: Link) -> Self {
        self.put(Element::Link(link))
    }

    /// Adds JSON-LD structured data, keyed by its content. The schema serializes when you add it,
    /// and any problem with it is reported when the head renders. The
    /// [`head::schema`](crate::head::schema) module describes the built-in types.
    pub fn schema(self, schema: impl Schema) -> Self {
        self.put(Element::Schema(SchemaEntry::new(&schema)))
    }

    fn put(mut self, element: Element) -> Self {
        self.elements.insert(element.key(), element);
        self
    }

    /// Lays a higher layer over this one. The higher layer's values win for each single value and
    /// each key, and each key keeps the position where it first appeared.
    pub(crate) fn overlay(mut self, higher: Self) -> Self {
        self.title = higher.title.or(self.title);
        self.title_template = higher.title_template.or(self.title_template);
        self.elements.extend(higher.elements);
        self
    }
}

/// 合并当前请求的页面元数据。后写入的同名项覆盖先前值。
///
/// # Panics
///
/// 在应用未处理 HTTP 请求时调用会触发错误。
#[track_caller]
pub fn merge(head: impl Into<Head>) {
    let head = head.into();
    assert!(
        request_context::with_page_head(|request| {
            request.runtime = std::mem::take(&mut request.runtime).overlay(head);
        })
        .is_some(),
        "head::merge 需要活动的 HTTP 请求"
    );
}

/// 渲染当前页面的安全 HTML 标签。应用作用域中的非 HTTP 调用只渲染默认值。
pub fn render() -> Result<HtmlString, HttpError> {
    Ok(HtmlString::new(document()?.html()))
}

#[cfg(feature = "inertia")]
pub(crate) fn keyed() -> Result<Vec<String>, HttpError> {
    Ok(document()?.keyed())
}

#[cfg(feature = "inertia")]
pub(crate) fn inertia_prop_name() -> Result<String, HttpError> {
    let config = head_config()?;
    Ok(config
        .as_deref()
        .map_or("head", HeadConfig::inertia_prop_name)
        .to_owned())
}

fn head_config() -> Result<Option<std::sync::Arc<HeadConfig>>, HttpError> {
    let container = current_container().ok_or_else(|| HttpError::Internal {
        source: std::io::Error::other("Head 渲染需要当前应用").into(),
    })?;
    Ok(container
        .bound::<HeadConfig>()
        .then(|| container.make::<HeadConfig>())
        .transpose()?)
}

fn document() -> Result<render::Document, HttpError> {
    let config = head_config()?;
    let app_name = Config::string_with_default("app.name", "Application")?;
    let head = request_context::page_head().unwrap_or_default();
    let fallback = HeadConfig::default();
    let resolved = resolve::resolve(config.as_deref().unwrap_or(&fallback), &app_name, head);
    let urls = Url::generator()?;
    let page = request_context::with_url_uri();
    let current = page.as_ref().map(|_| urls.current()).transpose()?;
    let urls = Urls {
        root: &urls,
        page: current
            .as_deref()
            .zip(page.as_ref())
            .map(|(url, raw)| Page {
                url,
                query: raw.query().unwrap_or_default(),
            }),
    };
    let (document, problems) = render::render(&resolved, &urls);
    if !problems.is_empty() {
        let debug = Config::boolean_with_default("app.debug", false)?;
        for problem in problems {
            if debug {
                return Err(HttpError::Internal {
                    source: Box::new(problem),
                });
            }
            let _ = crate::log::Log::warning(
                "页面头部已忽略无效的 JSON-LD",
                &[("problem".to_owned(), problem.to_string().into())]
                    .into_iter()
                    .collect(),
            );
        }
    }
    Ok(document)
}

fn is_attribute_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().all(|character| {
            let code = character as u32;
            !character.is_control()
                && !matches!(character, ' ' | '"' | '\'' | '<' | '>' | '/' | '=')
                && !(0xFDD0..=0xFDEF).contains(&code)
                && code & 0xFFFE != 0xFFFE
        })
}
