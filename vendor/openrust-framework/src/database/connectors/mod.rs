//! Driver-specific connection creation.

mod connection_factory;

pub use connection_factory::ConnectionFactory;
pub(crate) use connection_factory::mysql_test_configuration;
