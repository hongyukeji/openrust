//! SQL compilation by database dialect.

mod grammar;
pub use grammar::Grammar;
pub(super) use grammar::{DatePart, IndexHintKind, TemporalValue, TextPattern};
