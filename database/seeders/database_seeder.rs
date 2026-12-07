use openrust::database::{
    DatabaseFuture, DatabaseResult,
    seeder::{Seeder, SeederContext, SeederEntry},
};

pub(super) const ENTRY: SeederEntry =
    SeederEntry::new("DatabaseSeeder", &DatabaseSeeder).without_model_events();

pub struct DatabaseSeeder;

impl Seeder for DatabaseSeeder {
    fn run<'a>(&'a self, _: &'a mut SeederContext<'_>) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(super::database())
    }
}
