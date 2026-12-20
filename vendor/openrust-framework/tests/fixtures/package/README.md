# Package acceptance fixture

The independent Cargo workspace has a package and a host. The host declares
the package as a renamed optional dependency. The default build excludes it.
The `package` feature discovers the provider and a Rust alias.
The HTTP and Artisan probe deploys the assets outside
both crates and runs the binaries with an empty `PATH`.
The host's `packages` module encapsulates the generated manifest and keeps the
compiled `package_aliases` export available, matching the application bootstrap.

Run the [package acceptance test](../../../../../tests/README.md#独立包宿主) with
a clean snapshot and the isolated MySQL fixture. The Rust runner builds both
hosts, exercises HTTP and Artisan without Cargo on the host PATH, and verifies
configuration caching, resource publishing, package discovery, translations,
Blade components, SQLite and MySQL. Set `PACKAGE_PROBE_EXCLUDED` to a list of
additional disabled host binaries separated by the platform PATH separator.
