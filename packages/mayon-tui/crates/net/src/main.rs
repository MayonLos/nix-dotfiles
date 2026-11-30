//! `mayon-net` entry point: JSON report for scripts, TUI for interactive use.

use std::{
    io::{self, IsTerminal as _, Write as _},
    process::ExitCode,
};

use mayon_net::{probe, report, runner::SystemRunner, Invocation, Options};

#[tokio::main]
async fn main() -> ExitCode {
    let invocation = match mayon_net::parse_args(std::env::args().skip(1)) {
        Ok(invocation) => invocation,
        Err(error) => {
            eprintln!("mayon-net：{error}\n");
            eprint!("{}", mayon_net::USAGE);
            return ExitCode::from(64);
        }
    };
    match invocation {
        Invocation::Help => {
            print!("{}", mayon_net::USAGE);
            ExitCode::SUCCESS
        }
        Invocation::Version => {
            println!("mayon-net {}", mayon_net::VERSION);
            ExitCode::SUCCESS
        }
        Invocation::Run(options) => run(options).await,
    }
}

async fn run(options: Options) -> ExitCode {
    if options.json {
        return write_json(&options);
    }
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        eprintln!("mayon-net：TUI 需要交互终端；脚本请使用 --json");
        return ExitCode::from(64);
    }
    match mayon_net::app::run(options).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("mayon-net：终端错误：{error}");
            ExitCode::from(74)
        }
    }
}

fn write_json(options: &Options) -> ExitCode {
    // `--json` never pings: it is the script face and must stay offline.
    let snapshot = probe::collect(&options.paths, &SystemRunner);
    let ports = probe::read_ports(options.ports_json.as_deref(), &SystemRunner);
    let document = match report::render_json(&snapshot, ports) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("mayon-net：{error}");
            return ExitCode::from(74);
        }
    };
    let mut stdout = io::stdout().lock();
    match writeln!(stdout, "{document}").and_then(|()| stdout.flush()) {
        Ok(()) => ExitCode::SUCCESS,
        // A closed pipe (`mayon-net --json | head`) is not an error.
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("mayon-net：无法写出报告：{error}");
            ExitCode::from(74)
        }
    }
}
