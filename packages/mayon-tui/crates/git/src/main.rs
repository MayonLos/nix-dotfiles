//! `mayon-git` command line entry point.

use std::io::{self, IsTerminal as _, Write as _};
use std::process::ExitCode;

use mayon_git::{Invocation, Options};

fn main() -> ExitCode {
    let invocation = match mayon_git::parse_args(std::env::args().skip(1)) {
        Ok(invocation) => invocation,
        Err(error) => {
            eprintln!("mayon-git: {error}\n");
            eprint!("{}", mayon_git::USAGE);
            return ExitCode::from(64);
        }
    };
    match invocation {
        Invocation::Help => {
            print!("{}", mayon_git::USAGE);
            ExitCode::SUCCESS
        }
        Invocation::Version => {
            println!("mayon-git {}", mayon_git::VERSION);
            ExitCode::SUCCESS
        }
        Invocation::Run(options) => run(&options),
    }
}

fn run(options: &Options) -> ExitCode {
    if let Err(error) = mayon_git::validate_roots(&options.roots) {
        eprintln!("mayon-git: {error}");
        return ExitCode::from(64);
    }
    let repos = mayon_git::discover(&options.roots, options.depth);
    let rows = mayon_git::collect(&repos);
    let output = if options.json {
        // JSON is for parsers: never colored, never clipped.
        format!("{}\n", mayon_git::render_json(&rows))
    } else {
        let color = options.color.enabled(io::stdout().is_terminal());
        mayon_git::render(&rows, mayon_git::now_epoch(), color)
    };
    let mut stdout = io::stdout().lock();
    match write!(stdout, "{output}").and_then(|()| stdout.flush()) {
        Ok(()) => {}
        // Downstream closed the pipe (`mayon-git | head`); that is not a failure.
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => return ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("mayon-git: cannot write report: {error}");
            return ExitCode::from(74);
        }
    }
    ExitCode::from(mayon_git::exit_code(&rows, options.fail_dirty))
}
