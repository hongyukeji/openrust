use openrust::{
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};

openrust::db::migrations!(fn migrations = "database/migrations", prefix = "modules/forum");

struct ForumServiceProvider;

pub fn package_providers() -> Vec<Box<dyn ServiceProvider>> {
    vec![Box::new(ForumServiceProvider)]
}

impl ServiceProvider for ForumServiceProvider {
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        self.load_migrations_from(app, migrations())
    }
}
