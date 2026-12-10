//! Helper for the System Menu Noctalia plugin.
//!
//! `system-menu-helper collect` prints the About panel's system profile as JSON.
//! `system-menu-helper desktop-launch <id>.desktop` opens a desktop entry.

mod collect;
mod launch;
mod process;

use std::io::Write;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.split_first() {
        Some((command, [])) if command == "collect" => {
            let profile = collect::build(&collect::gather(), &collect::read);
            let json = serde_json::to_string(&profile).expect("the profile serializes");
            let mut stdout = std::io::stdout().lock();
            if writeln!(stdout, "{json}").and_then(|()| stdout.flush()).is_err() {
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        Some((command, rest)) if command == "desktop-launch" => {
            ExitCode::from(u8::try_from(launch::main(rest)).unwrap_or(1))
        }
        _ => {
            eprintln!("usage: system-menu-helper collect | desktop-launch <id>.desktop");
            ExitCode::from(2)
        }
    }
}
