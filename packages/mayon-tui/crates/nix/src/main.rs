//! `mayon-nix` entry point: JSON report for scripts, TUI for interactive use.

use std::{
    io::{self, IsTerminal as _, Write as _},
    process::ExitCode,
};

use mayon_nix::{Invocation, Options};

#[tokio::main]
async fn main() -> ExitCode {
    let invocation = match mayon_nix::parse_args(std::env::args().skip(1)) {
        Ok(invocation) => invocation,
        Err(error) => {
            eprintln!("mayon-nix: {error}\n");
            eprint!("{}", mayon_nix::USAGE);
            return ExitCode::from(64);
        }
    };
    match invocation {
        Invocation::Help => {
            print!("{}", mayon_nix::USAGE);
            ExitCode::SUCCESS
        }
        Invocation::Version => {
            println!("mayon-nix {}", mayon_nix::VERSION);
            ExitCode::SUCCESS
        }
        Invocation::Run(options) => run(options).await,
    }
}

async fn run(options: Options) -> ExitCode {
    if options.json {
        return write_json(&options);
    }
    if !io::stdout().is_terminal() {
        eprintln!("mayon-nix: the TUI needs an interactive terminal; use --json for scripts");
        return ExitCode::from(64);
    }
    match mayon_nix::app::run(options).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("mayon-nix: terminal error: {error}");
            ExitCode::from(74)
        }
    }
}

fn write_json(options: &Options) -> ExitCode {
    let report = mayon_nix::build_report(options);
    let document = match serde_json::to_string(&report) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("mayon-nix: cannot encode JSON report: {error}");
            return ExitCode::from(74);
        }
    };
    let mut stdout = io::stdout().lock();
    match writeln!(stdout, "{document}").and_then(|()| stdout.flush()) {
        Ok(()) => ExitCode::SUCCESS,
        // A closed pipe (`mayon-nix --json | head`) is not an error.
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("mayon-nix: cannot write report: {error}");
            ExitCode::from(74)
        }
    }
}
