#![recursion_limit = "256"]

mod app;
mod bootstrap;
mod config;
mod database;
mod routes;

pub use bootstrap::create_application;
pub mod testing;

#[cfg(test)]
#[path = "tests/unit/mod.rs"]
mod unit;
