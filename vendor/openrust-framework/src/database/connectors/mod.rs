//! Driver-specific connection creation.

mod connection_factory;

pub use connection_factory::ConnectionFactory;
pub(super) use connection_factory::mysql_test_url_options;
pub(crate) use connection_factory::{TestDatabaseConfiguration, test_database_configuration};
