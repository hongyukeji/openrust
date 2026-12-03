use std::{collections::HashMap, sync::Arc};

use http::StatusCode;

use super::Head;
use crate::{
    container::Container,
    contracts::container::{BindingResolutionError, Container as _},
    http::IntoStatusCode,
};

/// The application's head layers, configured with
/// [`ApplicationBuilder::with_head`](crate::foundation::configuration::ApplicationBuilder::with_head).
///
/// Each call merges into what earlier calls set, so packages set defaults first and the
/// application's settings win.
#[derive(Clone, Debug, Default)]
pub struct HeadConfig {
    pub(super) defaults: Head,
    errors: Head,
    statuses: HashMap<StatusCode, Head>,
    inertia_prop: Option<String>,
}

impl HeadConfig {
    pub(crate) fn install(self, container: &Container) -> Result<(), BindingResolutionError> {
        let mut current = if container.bound::<Self>() {
            (*container.make::<Self>()?).clone()
        } else {
            Self::default()
        };
        current.defaults(self.defaults).errors(self.errors);
        if let Some(name) = self.inertia_prop {
            current.inertia_prop(name);
        }
        for (status, head) in self.statuses {
            current.error(status, head);
        }
        container.instance(Arc::new(current)).map(|_| ())
    }

    /// Merges `head` into the defaults, the lowest layer, which applies to every route and page.
    ///
    /// The defaults' title renders as written. A title from any other layer renders through the
    /// [title template](Head::title_template). The defaults' Open Graph images, videos, and audio
    /// files show only on pages with none of that kind of their own.
    pub fn defaults(&mut self, head: Head) -> &mut Self {
        self.defaults = std::mem::take(&mut self.defaults).overlay(head);
        self
    }

    /// Merges `head` into the metadata of every error page. Error metadata takes precedence over
    /// route and page metadata.
    pub fn errors(&mut self, head: Head) -> &mut Self {
        self.errors = std::mem::take(&mut self.errors).overlay(head);
        self
    }

    /// Merges `head` into the metadata of one error status, given as a number or a
    /// [`StatusCode`]. This metadata takes precedence over [`errors`](Self::errors).
    ///
    /// # Panics
    ///
    /// Panics when the number isn't a status code.
    #[track_caller]
    pub fn error(&mut self, status: impl IntoStatusCode, head: Head) -> &mut Self {
        let status = status.into_status_code();
        let layer = self
            .statuses
            .remove(&status)
            .unwrap_or_default()
            .overlay(head);
        self.statuses.insert(status, layer);
        self
    }

    /// 设置 Inertia 页面收到的头部属性。默认名称为 `head`。
    pub fn inertia_prop(&mut self, name: impl Into<String>) -> &mut Self {
        self.inertia_prop = Some(name.into());
        self
    }

    #[cfg(feature = "inertia")]
    pub(crate) fn inertia_prop_name(&self) -> &str {
        self.inertia_prop.as_deref().unwrap_or("head")
    }

    /// An error page's layer. It starts with the status reason as the title, then merges the
    /// metadata for every error, then the metadata for this status.
    pub(crate) fn error_layer(&self, status: StatusCode) -> Head {
        let layer = Head::new()
            .title(status.canonical_reason().unwrap_or("HTTP 错误"))
            .overlay(self.errors.clone());

        match self.statuses.get(&status) {
            Some(head) => layer.overlay(head.clone()),
            None => layer,
        }
    }
}
