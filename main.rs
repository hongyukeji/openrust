use std::process::ExitCode;

use openrust::foundation::run_application;

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    run_application(|| app::configure().try_create().map_err(Into::into)).await
}
