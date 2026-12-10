# tokio-postgres 0.7.18

Source is the crates.io package with SHA-256 `a528f7d280f6d5b9cd149635c8705b0dd049754bc67d81d31fa25169a93809d3` and upstream commit `f1cb6ec0d5766b136cbd68f3010d64142a5daa66`. The runtime source, README, and original MIT and Apache-2.0 licenses are included. [Published crate](https://crates.io/crates/tokio-postgres/0.7.18)

PostgreSQL type catalog lookups use the unnamed extended protocol. The client still caches resolved OIDs. `Client::describe_unnamed` retrieves query metadata without executing the statement. These changes support PgBouncer transaction pools with named statement tracking disabled.

`LICENSE-MIT` and `src/error/sqlstate.rs` retain the original whitespace and match the published archive byte for byte.
