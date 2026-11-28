fn main() -> std::process::ExitCode {
    let result = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| -> Box<dyn std::error::Error + Send + Sync> { Box::new(error) })
        .and_then(|runtime| {
            runtime.block_on(openrust_evm_wallet_vanity::standalone::run(
                std::env::args_os().skip(1).collect(),
            ))
        });
    match result {
        Ok(code) => std::process::ExitCode::from(code as u8),
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}
