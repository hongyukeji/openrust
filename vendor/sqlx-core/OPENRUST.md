# sqlx-core 0.9.0

Source is the crates.io package with SHA-256 `05b44e85bf579a8eeb4ceaa77a3a523baf2bf0e9bac7e40f405d537b5d2d5ccb` at SQLx commit `003b698e99e024f3621b8043a2426fde5b741171`. The crate contains the full license texts from that commit. [Published crate](https://crates.io/crates/sqlx-core/0.9.0) · [MIT license](https://raw.githubusercontent.com/launchbadge/sqlx/003b698e99e024f3621b8043a2426fde5b741171/LICENSE-MIT) · [Apache license](https://raw.githubusercontent.com/launchbadge/sqlx/003b698e99e024f3621b8043a2426fde5b741171/LICENSE-APACHE)

Pool connection age and idle time use the greater elapsed duration from the monotonic and system clocks. Checkout discards expired idle connections before connection tests. The maintenance sweep preserves the idle timestamp when it returns a healthy connection to the queue.

Pool capacity reservation uses the same compare-and-exchange loop as the standard library's atomic update. This keeps the crate buildable on Rust 1.94, before `try_update` became stable. A failed exchange rechecks closure and capacity with the observed size. The strict upper bound makes the increment safe even when the maximum is `u32::MAX`.
