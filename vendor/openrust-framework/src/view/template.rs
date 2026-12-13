use std::{
    borrow::Cow,
    collections::BTreeMap,
    error::Error,
    fmt,
    path::{Path, PathBuf},
    sync::Arc,
};

use serde_json::{Map, Value};

use crate::contracts::config::Repository;

use super::{FileViewFinder, Html, ViewFile};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    #[default]
    Html,
    PlainText,
    TextVersion,
}

/// 模板的绑定层，排序与合并优先级一致。
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct DataLayers<'a> {
    pub shared: &'a Map<String, Value>,
    pub request: &'a Map<String, Value>,
    pub view: &'a Map<String, Value>,
    pub markup: &'a [(String, Html)],
}

/// 请求进入渲染时捕获的只读会话。
#[derive(Clone)]
pub struct TemplateSession {
    pub(super) attributes: BTreeMap<String, Value>,
    pub(super) token: Option<Arc<str>>,
}

impl TemplateSession {
    pub const fn all(&self) -> &BTreeMap<String, Value> {
        &self.attributes
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        crate::session::get_attribute(&self.attributes, key)
    }

    pub fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }
}

/// 渲染指定扩展名的模板。通过 `ViewConfig::engine` 注册。
pub trait Engine: Send + Sync + 'static {
    fn render(&self, template: &Template<'_>) -> crate::Result<Html>;
}

impl<E: Engine + ?Sized> Engine for Arc<E> {
    fn render(&self, template: &Template<'_>) -> crate::Result<Html> {
        (**self).render(template)
    }
}

/// 向渲染引擎提供模板内容、绑定数据及同一应用的查找器。
pub struct Template<'a> {
    pub(super) name: &'a str,
    pub(super) file: &'a ViewFile,
    pub(super) layers: DataLayers<'a>,
    pub(super) block: Option<&'a str>,
    pub(super) finder: &'a Arc<FileViewFinder>,
    pub(super) debug: bool,
    pub(super) format: Format,
    pub(super) session: Option<&'a TemplateSession>,
    pub(super) old_input: Option<&'a Map<String, Value>>,
    pub(super) config: &'a dyn Repository,
    #[cfg(feature = "minijinja")]
    pub(super) minijinja: &'a [super::jinja::Configure],
    #[cfg(feature = "minijinja")]
    pub(super) finder_revision: u64,
    #[cfg(feature = "minijinja")]
    pub(super) direct_file: bool,
}

impl Template<'_> {
    pub const fn name(&self) -> &str {
        self.name
    }

    pub fn path(&self) -> &Path {
        &self.file.path
    }

    pub fn extension(&self) -> &str {
        &self.file.extension
    }

    pub fn source(&self) -> crate::Result<Cow<'static, str>> {
        Ok(self.file.contents()?)
    }

    pub fn data(&self) -> Map<String, Value> {
        let mut data = self.layers.shared.clone();
        for layer in [self.layers.request, self.layers.view] {
            data.extend(
                layer
                    .iter()
                    .map(|(key, value)| (key.clone(), value.clone())),
            );
        }
        data.extend(
            self.layers
                .markup
                .iter()
                .map(|(key, html)| (key.clone(), Value::String(html.as_str().to_owned()))),
        );
        data
    }

    pub const fn data_layers(&self) -> DataLayers<'_> {
        self.layers
    }

    pub const fn block(&self) -> Option<&str> {
        self.block
    }

    pub const fn finder(&self) -> &Arc<FileViewFinder> {
        self.finder
    }

    pub const fn debug(&self) -> bool {
        self.debug
    }

    pub const fn format(&self) -> Format {
        self.format
    }

    pub const fn is_plain_text(&self) -> bool {
        matches!(self.format, Format::PlainText)
    }

    pub const fn session(&self) -> Option<&TemplateSession> {
        self.session
    }

    pub const fn old_input(&self) -> Option<&Map<String, Value>> {
        self.old_input
    }

    pub const fn config(&self) -> &dyn Repository {
        self.config
    }
}

impl fmt::Debug for Template<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Template")
            .field("name", &self.name)
            .field("path", &self.path())
            .field("block", &self.block)
            .finish_non_exhaustive()
    }
}

/// 引擎可附加模板文件、行号和源码供调试页显示。
pub struct TemplateError {
    message: String,
    path: PathBuf,
    line: Option<usize>,
    contents: Option<Cow<'static, str>>,
    source: Option<Box<dyn Error + Send + Sync>>,
}

impl TemplateError {
    pub fn new(message: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        Self {
            message: message.into(),
            path: path.into(),
            line: None,
            contents: None,
            source: None,
        }
    }

    pub const fn line(mut self, line: usize) -> Self {
        self.line = Some(line);
        self
    }

    pub fn contents(mut self, contents: impl Into<Cow<'static, str>>) -> Self {
        self.contents = Some(contents.into());
        self
    }

    pub fn caused_by(mut self, source: impl Into<Box<dyn Error + Send + Sync>>) -> Self {
        self.source = Some(source.into());
        self
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub const fn line_number(&self) -> Option<usize> {
        self.line
    }

    pub(crate) fn file_contents(&self) -> Option<&str> {
        self.contents.as_deref()
    }
}

impl fmt::Debug for TemplateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TemplateError")
            .field("message", &self.message)
            .field("path", &self.path)
            .field("line", &self.line)
            .finish_non_exhaustive()
    }
}

impl fmt::Display for TemplateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} ({}", self.message, self.path.display())?;
        if let Some(line) = self.line {
            write!(formatter, ":{line}")?;
        }
        formatter.write_str(")")
    }
}

impl Error for TemplateError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        self.source.as_deref().map(|error| error as &dyn Error)
    }
}
