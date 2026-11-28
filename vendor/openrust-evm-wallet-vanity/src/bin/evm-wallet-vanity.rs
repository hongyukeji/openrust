fn main() -> std::process::ExitCode {
    use std::io::{self, IsTerminal, Write as _};

    let desktop = cfg!(windows) && std::env::args_os().nth(1).is_none();
    let result = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(openrust_evm_wallet_vanity::Error::from)
        .and_then(|runtime| runtime.block_on(openrust_evm_wallet_vanity::standalone::run()));
    let exit = match result {
        Ok(code) => std::process::ExitCode::from(code as u8),
        Err(error) => {
            if desktop {
                eprintln!(
                    "\n{}\n  {error}",
                    openrust_evm_wallet_vanity::standalone::exit_message(true)
                );
            } else {
                eprintln!("{error}");
            }
            std::process::ExitCode::FAILURE
        }
    };
    if desktop && io::stdin().is_terminal() {
        let _ = writeln!(
            io::stdout(),
            "\n{}",
            openrust_evm_wallet_vanity::standalone::exit_message(false)
        );
        let _ = io::stdin().read_line(&mut String::new());
    }
    exit
}
