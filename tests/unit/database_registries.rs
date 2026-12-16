use openrust::database::seeder::SeederEntry;

use crate::database;

mod bootstrap_consumer {
    use super::*;

    pub const SEEDERS: &[SeederEntry] = database::seeders::entries();
}

#[test]
fn seeder_registry_is_accessible_from_a_sibling_in_const_and_runtime_contexts() {
    let entries = bootstrap_consumer::SEEDERS;
    assert!(!entries.is_empty());
    assert_eq!(entries.len(), database::seeders::entries().len());
}
