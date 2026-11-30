//! `mayon-backup` entry point: read-only restic overview TUI plus `--json`.
//!
//! `--json` runs the same one-shot report as the TUI without touching the
//! terminal, so it can be used from scripts or timers. Both modes share
//! [`mayon_backup::report::collect`]; the TUI version runs it in a background
//! blocking task and pauses on focus loss.

use std::{
    env,
    io::{self, IsTerminal as _, Write as _},
    process::ExitCode,
};

use mayon_backup::{app, cli, config, report, restic::DEFAULT_RESTIC_PROGRAM};

#[tokio::main]
async fn main() -> ExitCode {
    let invocation = match cli::parse_args(env::args().skip(1)) {
        Ok(invocation) => invocation,
        Err(error) => {
            eprintln!("mayon-backup: {error}\n");
            eprint!("{}", cli::USAGE);
            return ExitCode::from(64);
        }
    };
    match invocation {
        cli::Invocation::Help => {
            print!("{}", cli::USAGE);
            ExitCode::SUCCESS
        }
        cli::Invocation::Version => {
            println!("mayon-backup {}", cli::VERSION);
            ExitCode::SUCCESS
        }
        cli::Invocation::Run(options) => run(options).await,
    }
}

async fn run(options: cli::Options) -> ExitCode {
    let path = options.config.clone().or_else(config::default_path);
    let loaded = config::LoadedConfig::load_from(path);
    let program = options.restic.as_ref().map_or_else(
        || DEFAULT_RESTIC_PROGRAM.to_owned(),
        |path| path.display().to_string(),
    );
    if options.json {
        return write_json(&loaded, &program);
    }
    if !io::stdout().is_terminal() {
        eprintln!(
            "mayon-backup: TUI 需要交互式终端；脚本请使用 --json（错误仍会以非零退出码返回）"
        );
        return ExitCode::from(64);
    }
    match app::run(loaded, program).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("mayon-backup: 终端错误：{error}");
            ExitCode::from(74)
        }
    }
}

fn write_json(loaded: &config::LoadedConfig, program: &str) -> ExitCode {
    let overview = report::collect(
        loaded,
        program,
        &mayon_backup::runner::SystemRunner,
        report::now_epoch(),
    );
    let document = match serde_json::to_string(&overview) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("mayon-backup: 无法编码 JSON：{error}");
            return ExitCode::from(74);
        }
    };
    let mut stdout = io::stdout().lock();
    match writeln!(stdout, "{document}").and_then(|()| stdout.flush()) {
        Ok(()) => ExitCode::from(report::exit_code(&overview)),
        // A closed pipe (`mayon-backup --json | head`) is not an error.
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => {
            ExitCode::from(report::exit_code(&overview))
        }
        Err(error) => {
            eprintln!("mayon-backup: 无法写出报告：{error}");
            ExitCode::from(74)
        }
    }
}
