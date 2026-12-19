use openrust::{
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};

openrust::db::migrations!(fn migrations = "database/migrations", prefix = "modules/blog");

struct BlogServiceProvider;

pub fn package_providers() -> Vec<Box<dyn ServiceProvider>> {
    vec![Box::new(BlogServiceProvider)]
}

impl ServiceProvider for BlogServiceProvider {
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        self.load_migrations_from(app, migrations())
    }
}
