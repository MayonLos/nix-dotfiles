//! `mayon-notes` entry point: resolve config, own the terminal, run the event
//! loop and hand the terminal to `$EDITOR` for `o`.
//!
//! The TUI is the only mode; `--help` and `--version` exit before the terminal is
//! touched so they stay scriptable.

use crossterm::{
    event::{
        self, DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste,
        EnableFocusChange, EnableMouseCapture, Event, KeyEventKind,
    },
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use mayon_notes::{app::App, cli, config, ui};
use std::{
    env,
    error::Error,
    io,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};

fn main() -> ExitCode {
    let options = match cli::parse(env::args().skip(1)) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("mayon-notes: {error}\n\n{}", cli::USAGE);
            return ExitCode::from(2);
        }
    };
    if options.help {
        print!("{}", cli::USAGE);
        return ExitCode::SUCCESS;
    }
    if options.version {
        println!("mayon-notes {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    match run(options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("mayon-notes: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(options: cli::Options) -> Result<(), Box<dyn Error>> {
    let (config, warnings) = load_config(options.vault)?;
    let mut app = App::new(config, warnings);
    let (mut terminal, _guard) = ui::terminal()?;
    let mut dirty = true;
    loop {
        if dirty {
            terminal.draw(|frame| ui::draw(&mut app, frame))?;
            dirty = false;
        }
        if event::poll(app.poll_timeout())? {
            match event::read()? {
                Event::Key(key) if key.kind != KeyEventKind::Release => {
                    app.key(key);
                    dirty = true;
                }
                Event::Paste(text) => {
                    app.paste(&text);
                    dirty = true;
                }
                Event::Resize(_, _) => dirty = true,
                _ => {}
            }
        }
        if app.tick() {
            dirty = true;
        }
        if let Some(path) = app.take_editor_request() {
            match open_editor(&mut terminal, &path) {
                Ok(()) => app.after_editor(),
                Err(detail) => app.editor_failed(&detail),
            }
            dirty = true;
        }
        if app.should_quit() {
            break;
        }
    }
    Ok(())
}

/// Resolve defaults, the read-only config file and the `--vault` override.
fn load_config(vault: Option<PathBuf>) -> Result<(config::Config, Vec<String>), Box<dyn Error>> {
    let home = env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    if home.is_none() && vault.is_none() {
        return Err("HOME 未设置；请用 --vault PATH 指定 vault".into());
    }
    let home = home.unwrap_or_default();
    let xdg_config_home = env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    let loaded = match config::config_path(xdg_config_home.as_deref(), &home) {
        Some(path) => config::load(&path, &home),
        None => config::Loaded::defaults(&home),
    };
    Ok((loaded.config.with_vault(vault), loaded.warnings))
}

/// Suspend the TUI, run `$EDITOR` (or `$VISUAL`, else `vi`) on `path`, then
/// restore the alternate screen and force a full redraw.
fn open_editor(terminal: &mut ui::Terminal, path: &Path) -> Result<(), String> {
    suspend_terminal().map_err(|error| format!("挂起终端失败：{error}"))?;
    let editor = env::var("EDITOR")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            env::var("VISUAL")
                .ok()
                .filter(|value| !value.trim().is_empty())
        })
        .unwrap_or_else(|| "vi".to_owned());
    let mut parts = editor.split_whitespace();
    let program = parts.next().unwrap_or("vi").to_owned();
    let status = Command::new(&program).args(parts).arg(path).status();
    let resumed = resume_terminal(terminal);
    match (status, resumed) {
        (Ok(status), Ok(())) if status.success() => Ok(()),
        (Ok(status), Ok(())) => Err(format!("编辑器 {program} 退出状态：{status}")),
        (Err(error), _) => Err(format!("无法启动编辑器 {program}：{error}")),
        (_, Err(error)) => Err(format!("恢复终端失败：{error}")),
    }
}

fn suspend_terminal() -> io::Result<()> {
    disable_raw_mode()?;
    execute!(
        io::stdout(),
        DisableBracketedPaste,
        DisableFocusChange,
        DisableMouseCapture,
        LeaveAlternateScreen
    )
}

fn resume_terminal(terminal: &mut ui::Terminal) -> io::Result<()> {
    enable_raw_mode()?;
    execute!(
        io::stdout(),
        EnterAlternateScreen,
        EnableBracketedPaste,
        EnableFocusChange,
        EnableMouseCapture
    )?;
    terminal.clear()
}
