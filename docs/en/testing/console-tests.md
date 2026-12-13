# Console Tests

## Running commands

Run an Artisan command with `TestApp::artisan`, passing arguments after the `artisan` program name. It runs the normal console kernel and returns its exit code, stdout, and stderr.

```rust
use openrust::testing::TestApp;

#[tokio::test]
async fn reports_command_success_and_failure() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut test = TestApp::create(|builder| builder)?;
    let help = test.artisan(["help", "env"]).await;
    help.assert_successful();
    assert!(help.stdout.contains("env"));
    assert!(help.stderr.is_empty());

    let missing = test.artisan(["example:missing"]).await;
    missing.assert_exit_code(1);
    assert!(missing.stdout.is_empty());
    assert!(missing.stderr.contains("example:missing"));
    Ok(())
}
```

## Scripting an interactive command

Import `MakesConsoleRequests` from `openrust::testing::prelude`. Call `command` or `command_args` on the application and declare its expected prompts before awaiting the command.

```rust,ignore
app.command("make:member")
    .expects_question("Name?", "Taylor")
    .expects_confirmation("Continue?", true)
    .await
    .assert_successful()
    .assert_asked("Name?");
```

Use `expects_choice` and `expects_multiselect` with the values provided by the menu, or `expects_password` for hidden input. The test requires scripted prompts in order. Without a prompt script, the command uses available defaults and fails when a required answer is missing. Use `sends_signal(Signal::Interrupt)` to deliver a test signal after the command registers its handler and yields. Signals are scoped to the command invocation.

## Inspecting command output

Use `assert_successful` for exit code zero, `assert_exit_code` for a specific code, and `expects_output` for an exact stdout line. Use a subprocess to inspect output written directly to the process streams by a command.
