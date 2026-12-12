use mayon_doctor::{collect, Report, VERSION};
use std::{
    io::{self, Write as _},
    process::ExitCode,
    thread,
    time::Duration,
};

const USAGE: &str = "\
mayon-doctor - read-only health check for this NixOS/Umbriel host

Usage: mayon-doctor [OPTIONS]

Options:
  --json     machine-readable report (one JSON object)
  --watch    refresh every 2 s (not combinable with --json)
  -h, --help
  -V, --version

Exit status: 0 all ok, 1 at least one warning, 2 at least one failure.
";

fn main() -> ExitCode {
    let mut json = false;
    let mut watch = false;
    for argument in std::env::args().skip(1) {
        match argument.as_str() {
            "--json" => json = true,
            "--watch" => watch = true,
            "-h" | "--help" => {
                print!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" => {
                println!("mayon-doctor {VERSION}");
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("unknown argument: {other}\n\n{USAGE}");
                return ExitCode::from(64);
            }
        }
    }
    if json && watch {
        eprintln!("--json and --watch cannot be combined");
        return ExitCode::from(64);
    }
    if watch {
        loop {
            let report = collect();
            let mut stdout = io::stdout().lock();
            // ANSI clear + home; --watch is meant for an interactive terminal.
            let _ = write!(stdout, "\x1b[2J\x1b[H{}", report.render());
            let _ = stdout.flush();
            thread::sleep(Duration::from_secs(2));
        }
    }
    let report: Report = collect();
    if json {
        println!("{}", report.render_json());
    } else {
        print!("{}", report.render());
    }
    ExitCode::from(report.exit_code() as u8)
}
