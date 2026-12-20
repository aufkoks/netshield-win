use std::process::ExitCode;

use netshield_native_host::{resolve_pipe_name, run_bridge};

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let pipe_name = resolve_pipe_name();
    let stdin = tokio::io::stdin();
    let stdout = tokio::io::stdout();

    match run_bridge(stdin, stdout, pipe_name).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            // Niemals auf stdout loggen — stdout ist exklusiv für 4-Byte-LE-Frames reserviert.
            eprintln!("netshield-native-host: {err}");
            ExitCode::FAILURE
        }
    }
}
