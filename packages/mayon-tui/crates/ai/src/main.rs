//! `mayon-ai` entry point: interactive TUI plus `--check` / `--ask` diagnostics.
//!
//! The TUI owns raw mode and forwards terminal events into [`mayon_ai::app`];
//! background network and clipboard jobs report over one channel so drawing never
//! happens off the UI task. `--check` validates the local server and lists its
//! models; `--ask` runs one streamed completion non-interactively, which is also
//! how the smoke test in the crate README is recorded.

use crossterm::event::EventStream;
use futures_util::StreamExt;
use mayon_ai::{
    api::{ApiMessage, Client},
    app::{format_elapsed, model_matches, App, AppEvent},
    config::{self, LoadedConfig},
    tui, USAGE,
};
use std::{
    env,
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
    time::Instant,
};
use tokio::sync::mpsc::unbounded_channel;

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Tui {
        config: Option<PathBuf>,
    },
    Check {
        config: Option<PathBuf>,
    },
    Ask {
        config: Option<PathBuf>,
        prompt: String,
    },
    Help,
    Version,
}

fn parse_cli(args: &[String]) -> Result<Command, String> {
    let mut config = None;
    let mut check = false;
    let mut prompt = None;
    let mut iterator = args.iter();
    while let Some(argument) = iterator.next() {
        match argument.as_str() {
            "--help" | "-h" => return Ok(Command::Help),
            "--version" | "-V" => return Ok(Command::Version),
            "--config" => {
                let Some(path) = iterator.next() else {
                    return Err("--config 需要一个路径".to_owned());
                };
                config = Some(PathBuf::from(path));
            }
            "--check" => check = true,
            "--ask" => {
                let Some(value) = iterator.next() else {
                    return Err("--ask 需要一个提示词".to_owned());
                };
                prompt = Some(value.clone());
            }
            other if other.starts_with('-') => {
                return Err(format!("未知参数 {other}；运行 mayon-ai --help 查看用法"));
            }
            other => {
                return Err(format!("多余参数 {other}；非交互提问请用 --ask <提示词>"));
            }
        }
    }
    match prompt {
        Some(prompt) => Ok(Command::Ask { config, prompt }),
        None if check => Ok(Command::Check { config }),
        None => Ok(Command::Tui { config }),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let command = match parse_cli(&args) {
        Ok(command) => command,
        Err(message) => {
            eprintln!("mayon-ai: {message}");
            return ExitCode::from(2);
        }
    };
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("mayon-ai: 无法启动异步运行时：{error}");
            return ExitCode::FAILURE;
        }
    };
    match runtime.block_on(run(command)) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("mayon-ai: {message}");
            ExitCode::FAILURE
        }
    }
}

async fn run(command: Command) -> Result<ExitCode, String> {
    match command {
        Command::Help => {
            println!("{USAGE}");
            Ok(ExitCode::SUCCESS)
        }
        Command::Version => {
            println!("mayon-ai {}", env!("CARGO_PKG_VERSION"));
            Ok(ExitCode::SUCCESS)
        }
        Command::Check { config } => check(config).await,
        Command::Ask { config, prompt } => ask(config, &prompt).await,
        Command::Tui { config } => tui(config).await,
    }
}

fn load_config(config: Option<PathBuf>) -> LoadedConfig {
    config::load_from(config.or_else(config::config_path))
}

fn load_app(config: Option<PathBuf>) -> App {
    let loaded = load_config(config);
    let base_dir = loaded.base_dir().map(PathBuf::from);
    let (files, warnings) = config::load_context_files(&loaded.config, base_dir.as_deref());
    App::new(loaded, files, warnings)
}

fn print_config_notes(loaded: &LoadedConfig) {
    if let Some(notice) = loaded.notice() {
        eprintln!("提示：{notice}");
    }
    if let Some(path) = loaded.path() {
        eprintln!("配置文件：{}（只读）", path.display());
    }
}

async fn check(config: Option<PathBuf>) -> Result<ExitCode, String> {
    let loaded = load_config(config);
    print_config_notes(&loaded);
    println!("endpoint：{}", loaded.config.endpoint());
    let client = Client::new(loaded.config.endpoint()).map_err(|error| error.to_string())?;
    match client.models().await {
        Ok(models) => {
            println!("连接成功：GET {}/v1/models", loaded.config.endpoint());
            for model in models {
                println!("模型：{model}");
            }
            Ok(ExitCode::SUCCESS)
        }
        Err(error) => {
            eprintln!("{error}");
            Ok(ExitCode::FAILURE)
        }
    }
}

async fn ask(config: Option<PathBuf>, prompt: &str) -> Result<ExitCode, String> {
    let loaded = load_config(config);
    print_config_notes(&loaded);
    let base_dir = loaded.base_dir().map(PathBuf::from);
    let (files, warnings) = config::load_context_files(&loaded.config, base_dir.as_deref());
    for warning in warnings {
        eprintln!("提示：{warning}");
    }
    let client = Client::new(loaded.config.endpoint()).map_err(|error| error.to_string())?;
    let models = match client.models().await {
        Ok(models) => models,
        Err(error) => {
            eprintln!("{error}");
            return Ok(ExitCode::FAILURE);
        }
    };
    let model = loaded
        .config
        .model()
        .map(str::to_owned)
        .or_else(|| models.first().cloned())
        .ok_or_else(|| "llama-server 没有返回模型".to_owned())?;
    eprintln!("endpoint：{} · 模型：{model}", loaded.config.endpoint());
    if let Some(configured) = loaded.config.model() {
        if !models
            .iter()
            .any(|server_model| model_matches(server_model, configured))
        {
            eprintln!("提示：配置的模型 {configured} 不在服务列表中，仍将尝试请求");
        }
    }
    let mut messages = Vec::new();
    let system = config::system_message(&loaded.config, &files);
    if !system.trim().is_empty() {
        messages.push(ApiMessage::system(system));
    }
    messages.push(ApiMessage::user(prompt.to_owned()));

    let started = Instant::now();
    let result = client
        .stream_chat(&messages, &model, |delta| {
            print!("{delta}");
            let _ = io::stdout().flush();
        })
        .await;
    let elapsed = started.elapsed();
    println!();
    match result {
        Ok(outcome) => {
            match outcome.usage.and_then(|usage| usage.summary()) {
                Some(usage) => println!("[{usage} · {}]", format_elapsed(elapsed)),
                None => println!("[{}]", format_elapsed(elapsed)),
            }
            Ok(ExitCode::SUCCESS)
        }
        Err(error) => {
            eprintln!("{error}");
            Ok(ExitCode::FAILURE)
        }
    }
}

enum Wake {
    Event(crossterm::event::Event),
    App(AppEvent),
    Tick,
}

async fn tui(config: Option<PathBuf>) -> Result<ExitCode, String> {
    let mut app = load_app(config);
    let (tx, mut rx) = unbounded_channel();
    app.connect(&tx);
    let (mut terminal, _guard) =
        mayon_ui::terminal().map_err(|error| format!("无法初始化终端：{error}"))?;
    let mut events = EventStream::new();
    let mut dirty = true;
    loop {
        if app.quit() {
            break;
        }
        if dirty {
            terminal
                .draw(|frame| tui::draw(frame, &mut app))
                .map_err(|error| format!("绘制终端失败：{error}"))?;
            dirty = false;
        }
        let deadline = app.deadline();
        let wake = tokio::select! {
            event = events.next() => match event {
                Some(Ok(event)) => Wake::Event(event),
                Some(Err(error)) => return Err(format!("读取终端事件失败：{error}")),
                None => break,
            },
            event = rx.recv() => match event {
                Some(event) => Wake::App(event),
                None => break,
            },
            _ = tokio::time::sleep_until(deadline.into()) => Wake::Tick,
        };
        match wake {
            Wake::Event(event) => dirty |= app.handle_event(event, &tx),
            Wake::App(event) => dirty |= app.on_app_event(event),
            Wake::Tick => dirty |= app.on_tick(),
        }
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn cli_modes_are_dispatched() {
        assert_eq!(
            parse_cli(&args(&[])).unwrap(),
            Command::Tui { config: None }
        );
        assert_eq!(parse_cli(&args(&["--help"])).unwrap(), Command::Help);
        assert_eq!(parse_cli(&args(&["-V"])).unwrap(), Command::Version);
        assert_eq!(
            parse_cli(&args(&["--check", "--config", "/tmp/config.toml"])).unwrap(),
            Command::Check {
                config: Some(PathBuf::from("/tmp/config.toml"))
            }
        );
        assert_eq!(
            parse_cli(&args(&["--ask", "你好", "--config", "c.toml"])).unwrap(),
            Command::Ask {
                config: Some(PathBuf::from("c.toml")),
                prompt: "你好".to_owned()
            }
        );
    }

    #[test]
    fn cli_rejects_unknown_flags_and_missing_values() {
        for values in [
            vec!["--bogus"],
            vec!["--config"],
            vec!["--ask"],
            vec!["hello"],
        ] {
            assert!(parse_cli(&args(&values)).is_err(), "{values:?}");
        }
    }

    #[test]
    fn usage_and_diagnostics_mention_read_only_configuration() {
        assert!(USAGE.contains("~/.config/mayon-ai/config.toml"));
        assert!(USAGE.contains("--check"));
        assert!(USAGE.contains("--ask"));
        assert!(USAGE.contains("只读"));
    }
}
