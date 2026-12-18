mod articles;
#[path = "../database/migrations/2026_12_18_010000_create_blog_articles.rs"]
mod migration;

use openrust::{
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};

struct BlogProvider;

pub fn package_providers() -> Vec<Box<dyn ServiceProvider>> {
    vec![Box::new(BlogProvider)]
}

impl ServiceProvider for BlogProvider {
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        self.load_migrations_from(app, migration::ENTRIES)
    }
}

openrust_admin::register_resource!(articles::Articles);
