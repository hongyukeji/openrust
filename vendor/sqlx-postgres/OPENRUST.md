# sqlx-postgres 0.9.0

Source is the crates.io package with SHA-256 `87a2bdd6e83f6b3ea525ca9fee568030508b58355a43d0b2c1674d5f79dcd65e` at SQLx commit `003b698e99e024f3621b8043a2426fde5b741171`. The crate manifest, source, and both original licenses are included. [Published crate](https://crates.io/crates/sqlx-postgres/0.9.0)

`PgArgumentBuffer::write_text_argument` lets the framework send top-level contextual strings in PostgreSQL text format. The Bind message uses separate parameter and result format counts, so the statement can mix text and binary parameters while decoding all results in binary.

The driver backports the SQLx 0.9.1 retry for PostgreSQL's stale result shape error (`0A000` from `RevalidateCachedQuery`) and a deallocated statement (`26000` from `FetchPreparedStatement`). On an idle connection it replaces the affected cached statement, reads the new column metadata, and retries once. [SQLx 0.9.1 source](https://docs.rs/crate/sqlx-postgres/0.9.1/source/src/connection/executor.rs)

The path-specific whitespace attributes preserve trailing spaces from the published examples and source.

The JSON codec shares the parent module's `Json` and `Type` imports with the driver. Offline query descriptions still use the same `Json` type. Each numeric helper is compiled with its only consumer, `PgNumeric::ZERO` with `rust_decimal` and `PgNumeric::size_hint` with `bigdecimal`. Both conversions are unchanged.

The statement identifier and Parse encoding tests now use the same test module boundary as Describe and Execute. Their fixtures remain test-only. Expected wire bytes and assertions are unchanged.
