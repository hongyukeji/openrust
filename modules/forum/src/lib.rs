#[path = "../database/migrations/2026_12_18_020000_create_forum_topics.rs"]
mod migration;
mod topics;

use openrust::{
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};

struct ForumProvider;

pub fn package_providers() -> Vec<Box<dyn ServiceProvider>> {
    vec![Box::new(ForumProvider)]
}

impl ServiceProvider for ForumProvider {
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        self.load_migrations_from(app, migration::ENTRIES)
    }
}

openrust_admin::register_resource!(topics::Topics);
