---
name: upgrading-openrust
description: Upgrade an OpenRust source application to a selected source revision, apply its migration guidance, and verify the application. Use when asked to upgrade the OpenRust application skeleton or its bundled framework.
---

# Upgrade OpenRust

1. From the application root, record the current source revision, target revision, `Cargo.lock`, and application features. Check the worktree for application changes that need to carry forward. The root app uses the local `vendor/openrust-framework` crate, so use the selected source revision to identify the framework when the workspace version is shared across checkouts.
2. Prepare the selected revision in a separate source checkout. From its application root run `node .agents/skills/upgrading-openrust/scripts/docs-path.mjs`. Read `en/prologue/upgrade.md` under the returned directory, or its `zh-Hans` or `zh-Hant` counterpart, together with the target checkout's `CHANGELOG.md`. Compare the changes from the starting revision through the target revision.
3. Apply the relevant changes to application routes, providers, environment configuration, migrations, tests, and extensions. Keep customized features and use the lockfile for the resulting source. Verify migrations and state changes on a copy of the application's database and persistent storage.
4. Check Rust formatting, Clippy, and application tests with the intended features. Run `./artisan route:list` (`artisan.bat route:list` on Windows) and exercise the HTTP routes and background workers affected by the upgrade. For a standalone deployment, also check `./main artisan route:list` from the staged deployment.
5. Report the starting and target revisions, applied changes, verification results, and any work required in the deployment environment.
