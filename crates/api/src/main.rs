// SPDX-License-Identifier: AGPL-3.0-only
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    // Without a command, or with `serve`, the program is the server: bring its database up to date first.
    if std::env::args().nth(1).is_none_or(|command| command == "serve") {
        let migrated =
            std::env::current_exe().and_then(|program| Command::new(program).args(["migrate", "--force"]).status());
        match migrated {
            Ok(status) if status.success() => {}
            Ok(_) => return ExitCode::FAILURE,
            Err(error) => {
                eprintln!("cannot update the database: {error}");
                return ExitCode::FAILURE;
            }
        }
    }
    app::configure().run()
}
