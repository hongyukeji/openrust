use super::{Delay, DispatchOptions, Payload};

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct ChainRoute {
    pub(super) connection: Option<String>,
    pub(super) queue: Option<String>,
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct JobDispatch {
    connection: Option<String>,
    queue: Option<String>,
    pub(super) delay: Option<Delay>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    after_commit: Option<bool>,
}

impl Payload {
    pub fn on_connection(mut self, name: impl Into<String>) -> Self {
        self.dispatch_options.get_or_insert_default().connection = Some(name.into());
        self
    }

    pub fn on_queue(mut self, name: impl Into<String>) -> Self {
        self.dispatch_options.get_or_insert_default().queue = Some(name.into());
        self
    }

    pub fn delay(mut self, delay: impl Into<Delay>) -> Self {
        self.dispatch_options.get_or_insert_default().delay = Some(delay.into());
        self
    }

    /// 将该任务的延迟显式设为零，覆盖链构建器为首任务指定的延迟。
    pub fn without_delay(self) -> Self {
        self.delay(std::time::Duration::ZERO)
    }

    pub fn after_commit(mut self) -> Self {
        self.dispatch_options.get_or_insert_default().after_commit = Some(true);
        self
    }

    pub fn before_commit(mut self) -> Self {
        self.dispatch_options.get_or_insert_default().after_commit = Some(false);
        self
    }

    pub(super) fn dispatch_after_commit(&self) -> Option<bool> {
        self.dispatch_options
            .as_deref()
            .and_then(|job| job.after_commit)
    }

    pub(crate) fn with_chain_route(mut self, defaults: &DispatchOptions) -> Self {
        self.chain_route = Some(Box::new(ChainRoute {
            connection: defaults.connection.clone(),
            queue: defaults.queue.clone(),
        }));
        self
    }

    pub(crate) fn first_chain_options(&self, defaults: DispatchOptions) -> DispatchOptions {
        let job = self.dispatch_options.as_deref();
        DispatchOptions {
            connection: job
                .and_then(|job| job.connection.clone())
                .or(defaults.connection),
            queue: job
                .and_then(|job| job.queue.clone())
                .or(defaults.queue)
                .or_else(|| self.options().queue.clone()),
            delay: job.and_then(|job| job.delay).or(defaults.delay),
            after_commit: self.dispatch_after_commit().or(defaults.after_commit),
        }
    }

    pub(super) fn chain_options(&self, source: &str, queue: &str) -> DispatchOptions {
        let inherited = self.chain_route.as_deref().map_or_else(
            || ChainRoute {
                connection: Some(source.to_owned()),
                queue: Some(queue.to_owned()),
            },
            Clone::clone,
        );
        self.first_chain_options(DispatchOptions {
            connection: inherited.connection,
            queue: inherited.queue,
            ..Default::default()
        })
    }
}
