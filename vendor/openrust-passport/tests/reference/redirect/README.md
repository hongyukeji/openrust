# Fixed redirect oracle

Start in the project root with a clean snapshot under `target/tmp/passport/src`. The Rust fixture tool uses curl over HTTPS to fetch the pinned League OAuth2 sources and three URI packages. It checks the package references and SHA-256 digests before extraction and keeps the original license files. Use a new or empty output directory.

```sh
out="$PWD/target/tmp/passport/redirect"
./scripts/check --workflow passport --source target/tmp/passport/src -- cargo +1.99.0 run --locked --manifest-path tests/acceptance/Cargo.toml --features delivery --bin passport-redirect -- "$out"
./scripts/check --workflow passport --source target/tmp/passport/src -- docker run --rm --network none --mount "type=bind,source=$out,target=/work,readonly" -w /work php@sha256:50956f094e90a716d43bea28087d447555ad80510e386ab8c9c10d8c70d781a9 php oracle.php > "$out.json"
cmp "$out.json" vendor/openrust-passport/tests/fixtures/redirect_oracle.json
./scripts/check --workflow passport --source target/tmp/passport/src -- cargo +1.99.0 test --locked -p openrust-passport --test redirect_uri
```

The tool copies `oracle.php.stub` to `oracle.php`. PHP 8.5.12 invokes the real League validator and URI classes on 1,369 cases, including 46 exceptions. Editing a checked League source must fail before any rows are produced. This fixture uses a fixed protocol reference independent of the current Composer dependency resolution.
