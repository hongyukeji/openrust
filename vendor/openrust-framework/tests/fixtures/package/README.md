# Package acceptance fixture

The independent Cargo workspace has a package and a host. The host declares
the package as a renamed optional dependency. The default build excludes it.
The `package` feature discovers the provider and a Rust alias.
The HTTP and Artisan probe deploys the assets outside
both crates and runs the binaries with an empty `PATH`.
The host's `packages` module encapsulates the generated manifest and keeps the
compiled `package_aliases` export available, matching the application bootstrap.

From a clean checkout at the repository root (preserve any existing fixture
lockfile before seeding the independent workspace):

```sh
fixture=vendor/openrust-framework/tests/fixtures/package
guard() { python3 -B tests/tooling/build_guard.py --workflow package-acceptance -- "$@"; }
binaries=target/tmp/package-acceptance/cargo-target/debug
cp Cargo.lock "$fixture/Cargo.lock"
guard cargo +1.99.0 tree --offline --depth 0 --manifest-path "$fixture/app/Cargo.toml"
guard cargo +1.99.0 build --offline --locked --manifest-path "$fixture/app/Cargo.toml"
cp "$binaries/package-probe-app" "$binaries/without-package"
guard cargo +1.99.0 build --offline --locked --features package --manifest-path "$fixture/app/Cargo.toml"
guard cargo +1.99.0 test --offline --locked --workspace --features package-probe-app/package --manifest-path "$fixture/Cargo.toml"
guard python3 -B "$fixture/verify.py" "$binaries/package-probe-app" "$binaries/without-package"
```

The first binary exercises discovery, the package cache, Artisan commands, JSON
and namespaced translations, and typed and anonymous Blade components.
At least one additional binary passed to `verify.py` must exclude the package so the
script can check the absence of its route, command and manifest entry.

Set `PROBE_MYSQL_URL` to a dedicated empty MySQL test database to run the same
migration and rollback on MySQL. The probe creates the migration ledger there.
