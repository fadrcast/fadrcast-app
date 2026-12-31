// SPDX-License-Identifier: AGPL-3.0-only
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    // It has neither the database nor the settings of the server.
    if std::env::args().nth(1).is_some_and(|command| command == "updater") {
        return fadrcast_updater::main(std::env::args().nth(2).is_some_and(|argument| argument == "refresh"));
    }
    // Without a command, or with `serve`, the program is the server: bring its database up to date first.
    if std::env::args().nth(1).is_none_or(|command| command == "serve") {
        let run = |arguments: &[&str]| {
            std::env::current_exe().and_then(|program| Command::new(program).args(arguments).status())
        };
        match run(&["migrate", "--force"]) {
            Ok(status) if status.success() => {}
            Ok(_) => return ExitCode::FAILURE,
            Err(error) => {
                eprintln!("cannot update the database: {error}");
                return ExitCode::FAILURE;
            }
        }
        // When it fails, it says why: the radio works all the same.
        let _ = run(&["media:move"]);
    }
    match app::build(|builder| builder) {
        Ok(application) => application.run(),
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
