# sqlx-postgres 0.9.0

Source is the crates.io package with SHA-256 `87a2bdd6e83f6b3ea525ca9fee568030508b58355a43d0b2c1674d5f79dcd65e` at SQLx commit `003b698e99e024f3621b8043a2426fde5b741171`. The crate manifest, source, and both original licenses are included. [Published crate](https://crates.io/crates/sqlx-postgres/0.9.0)

`PgArgumentBuffer::write_text_argument` lets the framework send top-level contextual strings in PostgreSQL text format. The Bind message uses separate parameter and result format counts, so the statement can mix text and binary parameters while decoding all results in binary.

The path-specific whitespace attributes preserve trailing spaces from the published examples and source.
