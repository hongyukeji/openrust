# Contribution Guide

## Report a problem

Include the source revision, operating system, Rust version, and the smallest reproducible example. For HTTP or Artisan behavior, include the request or command, the observed result, and the expected result. Include the selected database or driver when relevant.

## Make a change

Keep application integration in the root application and framework code in `vendor/openrust-framework/`. Follow the fixed framework baseline and the project's Rust conventions. Update the English, Simplified Chinese, and Traditional Chinese guides together when public behavior changes.

Git checks out text with LF line endings by default and uses CRLF for `.bat` and `.cmd` scripts. The repository ignores local environment files, editor settings, and file-backed sessions. Put shared environment defaults in `.env.example`.

Run the repository checks from the root:

```sh
cargo +1.95.0 fmt --all --check
cargo +1.95.0 test --workspace --locked
cargo +1.95.0 clippy --workspace --all-targets --locked -- -D warnings
```

Use actual HTTP, Artisan or backend requests for behavior specific to those entry points. State the environment and result in the contribution. For documentation changes, see the [documentation workspace](https://github.com/hongyukeji/openrust/tree/master/docs).

## API reference {#api-reference}

See the [API reference](../reference/api.md) to generate Rustdoc from a source snapshot and include it in the documentation site.
