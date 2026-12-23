use std::process::ExitCode;

fn main() -> ExitCode {
    fadrcast_api::configure().run()
}
