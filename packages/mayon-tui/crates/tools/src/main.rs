mod voice;

use crossterm::event::{
    Event, EventStream, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use futures_util::StreamExt;
use mayon_ui::{self as ui, theme::*};
use ratatui::{
    layout::{Constraint, Layout, Rect, Size},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};
use std::{
    error::Error,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const NAMES: [&str; 5] = ["docker", "ports", "serial", "keys", "voice"];
const LABELS: [&str; 5] = ["Docker", "Ports", "Serial", "Keys", "Voice"];
const FRAME_TIME: Duration = Duration::from_millis(70);
/// The launcher strip is the only row this container owns; each page below it
/// draws a complete `mayon-ui` shell of its own.
const STRIP_HEIGHT: u16 = 1;

enum Screen {
    Docker(Box<dockertui_mayon::app::App>),
    Ports(Box<portstui_mayon::Screen>),
    Serial(Box<serial_mayon::app::App>),
    Keys(Box<keys_mayon::Screen>),
    Voice(Box<voice::Screen>),
    Error(String),
}
impl Screen {
    fn new(page: usize, args: &[String]) -> Self {
        let result: Result<Self> = (|| {
            Ok(match page {
                0 => Self::Docker(Box::new(
                    dockertui_mayon::app::App::new(dockertui_mayon::host(args)?)
                        .map_err(std::io::Error::other)?,
                )),
                1 => Self::Ports(Box::new(portstui_mayon::Screen::new(args))),
                2 => Self::Serial(Box::new(serial_mayon::open(args)?)),
                3 => Self::Keys(Box::new(keys_mayon::Screen::new(args)?)),
                _ => Self::Voice(Box::new(
                    voice::Screen::new().map_err(|e| std::io::Error::other(e.to_string()))?,
                )),
            })
        })();
        result.unwrap_or_else(|error| Self::Error(error.to_string()))
    }
    fn tick(&mut self) -> bool {
        match self {
            Self::Docker(app) => app.tick(),
            Self::Ports(app) => app.tick(),
            Self::Serial(app) => app.tick_changed(),
            Self::Voice(app) => {
                app.tick();
                false
            }
            _ => false,
        }
    }
    fn deadline(&self) -> Instant {
        match self {
            Self::Docker(app) => app.deadline(),
            Self::Ports(app) => app.deadline(),
            Self::Serial(app) => app.deadline(),
            Self::Voice(app) => app.deadline(),
            _ => Instant::now() + Duration::from_secs(3600),
        }
    }
    async fn changed(&mut self) -> bool {
        match self {
            Self::Docker(app) => {
                app.changed().await;
                true
            }
            Self::Ports(app) => {
                app.changed().await;
                true
            }
            Self::Serial(app) => {
                app.worker.notify.notified().await;
                true
            }
            Self::Voice(app) => app.changed().await,
            _ => std::future::pending().await,
        }
    }
    fn suspend(&mut self) {
        match self {
            Self::Docker(app) => app.suspend(),
            Self::Ports(app) => app.suspend(),
            Self::Serial(app) => app.suspend(),
            Self::Voice(app) => app.suspend(),
            _ => {}
        }
    }
    fn resume(&mut self) {
        match self {
            Self::Docker(app) => app.resume(),
            Self::Ports(app) => app.resume(),
            Self::Serial(app) => app.resume(),
            Self::Voice(app) => app.resume(),
            _ => {}
        }
    }
    fn editing(&self) -> bool {
        match self {
            Self::Docker(app) => app.editing(),
            Self::Ports(app) => app.editing(),
            Self::Serial(app) => app.input.is_some(),
            Self::Keys(app) => app.editing(),
            Self::Voice(app) => app.editing(),
            Self::Error(_) => false,
        }
    }
    /// One-line page summary for the launcher strip; the pages that own a full
    /// shell show their detailed context there, so this stays short. Returning a
    /// span keeps the page's tone (for example a red voice error) in the strip.
    fn summary(&self) -> Option<Span<'static>> {
        match self {
            Self::Keys(app) => app.summary(),
            Self::Voice(app) => app.summary(),
            _ => None,
        }
    }
    fn draw(&mut self, f: &mut Frame, area: Rect) {
        match self {
            Self::Docker(app) => app.draw_in(f, area),
            Self::Ports(app) => app.draw(f, area),
            Self::Serial(app) => serial_mayon::tui::draw_in(f, app, area),
            Self::Keys(app) => app.draw(f, area),
            Self::Voice(app) => app.draw(f, area),
            Self::Error(error) => draw_error(f, area, error),
        }
    }
    fn event(&mut self, event: Event, size: Size) -> bool {
        match self {
            Self::Docker(app) => {
                match local_event(event) {
                    Event::Key(key) if key.kind != KeyEventKind::Release => app.key(key),
                    Event::Paste(text) => app.paste(&text),
                    Event::Mouse(mouse) => app.mouse(mouse, local_size(size)),
                    _ => {}
                };
                app.quit
            }
            Self::Ports(app) => app.event(event, size),
            Self::Serial(app) => {
                serial_mayon::tui::event(app, local_event(event), local_size(size))
            }
            Self::Keys(app) => app.event(event),
            Self::Voice(app) => app.event(local_event(event)),
            Self::Error(_) => {
                matches!(event,Event::Key(key)if key.code==KeyCode::Char('q')||key.code==KeyCode::Esc)
            }
        }
    }
}
fn open_screen(screens: &mut [Option<Screen>], page: usize, args: &[String]) {
    if let Some(screen) = screens[page].as_mut() {
        screen.resume();
    } else {
        screens[page] = Some(Screen::new(page, args));
    }
}
fn local_size(size: Size) -> Size {
    Size::new(size.width, size.height.saturating_sub(STRIP_HEIGHT))
}
fn local_event(event: Event) -> Event {
    match event {
        Event::Mouse(mut mouse) => {
            mouse.row = mouse.row.saturating_sub(STRIP_HEIGHT);
            Event::Mouse(mouse)
        }
        other => other,
    }
}

/// Right-hand side of the launcher strip: the active page summary plus the
/// container-level switch hint, or the red error marker when a tool failed to
/// start. Detailed context stays in each page's own shell header.
fn strip_context(screen: &Screen) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    if let Screen::Error(_) = screen {
        spans.push(Span::styled("×", Style::default().fg(RED)));
        spans.push(Span::styled(" 工具启动失败", Style::default().fg(dim(RED))));
    } else if let Some(summary) = screen.summary() {
        spans.push(summary);
    }
    spans.push(Span::styled(
        if spans.is_empty() {
            "[ / ] 切换".to_owned()
        } else {
            "  ·  [ / ] 切换".to_owned()
        },
        Style::default().fg(MUTED),
    ));
    spans
}

/// Redraw gate: cap passive/animated redraws to one per [`FRAME_TIME`], but let
/// the first two frames through. The shell paints before a page's background
/// first scan lands, and that first data frame must not wait out an animation
/// throttle that exists for streaming pages.
fn draw_due(dirty: bool, frames_drawn: u32, since_last: Duration) -> bool {
    dirty && (frames_drawn < 2 || since_last >= FRAME_TIME)
}

/// The container header: bold `工具箱` title, the five tool tabs in the same
/// underlined-navigation language as page shells, and a muted right summary.
///
/// The tool tabs deliberately carry no numbers: digits stay reserved for the
/// active page. `ui::shell::header` always prints `Tab::number` (falling back to
/// the 1-based index), so this strip renders the same tokens and metrics itself
/// and returns the click rectangles.
fn tool_strip(f: &mut Frame, area: Rect, page: usize, context: &[Span<'static>]) -> Vec<Rect> {
    let row = Rect::new(area.x, area.y, area.width, 1);
    if row.height == 0 {
        return Vec::new();
    }
    let mut spans = vec![Span::raw(" ")];
    let mut x = row.x + 1;
    const TITLE: &str = "工具箱";
    spans.push(Span::styled(
        TITLE,
        Style::default().fg(BRIGHTFG).add_modifier(Modifier::BOLD),
    ));
    x = x.saturating_add(u16::try_from(ui::text::width(TITLE)).unwrap_or(u16::MAX));
    spans.push(Span::raw("  "));
    x = x.saturating_add(2);
    let mut areas = Vec::with_capacity(LABELS.len());
    for (index, label) in LABELS.iter().enumerate() {
        let active = index == page;
        if index > 0 {
            spans.push(Span::raw("  "));
            x = x.saturating_add(2);
        }
        // No digit prefix: those keys belong to the active page. The active
        // tool mirrors the label half of a page tab, bright and underlined.
        let cells = u16::try_from(ui::text::width(label)).unwrap_or(u16::MAX);
        if x.saturating_add(cells) > row.right() {
            // Tabs are atomic targets; never draw half a label.
            break;
        }
        spans.push(Span::styled(
            *label,
            if active {
                Style::default()
                    .fg(BRIGHTFG)
                    .underline_color(BLUE)
                    .add_modifier(Modifier::UNDERLINED)
            } else {
                Style::default().fg(MUTED)
            },
        ));
        areas.push(Rect::new(x, row.y, cells, 1));
        x = x.saturating_add(cells);
    }
    f.render_widget(
        Paragraph::new(ui::text::clip_line(Line::from(spans), row.width as usize)),
        row,
    );
    if row.width >= ui::shell::COMPACT_WIDTH && !context.is_empty() {
        let line = Line::from(context.to_vec());
        let cells = u16::try_from(ui::text::line_width(&line)).unwrap_or(u16::MAX);
        // The summary is dropped as a whole rather than truncated mid-sentence.
        let start = row.right().saturating_sub(cells.saturating_add(1));
        if start > x.saturating_add(2) {
            f.render_widget(Paragraph::new(line), Rect::new(start, row.y, cells, 1));
        }
    }
    areas
}

fn tab_at(tabs: &[Rect], x: u16) -> Option<usize> {
    tabs.iter()
        .position(|area| area.contains((x, area.y).into()))
}

fn top_switch(event: &Event, current: usize, editing: bool, tabs: &[Rect]) -> Option<usize> {
    match event {
        Event::Key(key)
            if key.kind != KeyEventKind::Release
                && !editing
                && !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
        {
            match key.code {
                KeyCode::Char('[') => Some((current + 4) % 5),
                KeyCode::Char(']') => Some((current + 1) % 5),
                _ => None,
            }
        }
        Event::Mouse(mouse)
            if mouse.row == 0 && matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left)) =>
        {
            tab_at(tabs, mouse.column)
        }
        _ => None,
    }
}

/// Centered error state plus a wrapped detail card; used when a tool fails to
/// start so the container still renders a complete shell.
fn draw_error(f: &mut Frame, area: Rect, error: &str) {
    let chrome = ui::Shell::new("启动失败").hint("R 重试  [ / ] 切换工具  q 退出");
    let layout = ui::shell::shell(f, area, &chrome);
    if layout.too_small {
        return;
    }
    let chunks = Layout::vertical([Constraint::Length(5), Constraint::Min(0)]).split(layout.body);
    ui::empty_state(
        f,
        chunks[0],
        "×",
        "工具启动失败",
        "按 R 重试，或切换其它工具",
        ui::Tone::Error,
    );
    let inner = ui::card_titled(f, chunks[1], "错误详情", false, None);
    if inner.height > 0 && inner.width > 0 {
        f.render_widget(
            Paragraph::new(error.to_owned())
                .style(ui::widgets::body_style_for(false))
                .wrap(Wrap { trim: false }),
            inner,
        );
    }
}

async fn command(page: usize, args: &[String]) -> Result<bool> {
    Ok(match page {
        0 => dockertui_mayon::command(args.to_vec()).await?,
        1 => portstui_mayon::command(args),
        2 => serial_mayon::command(args)?,
        3 => keys_mayon::command(args.to_vec())?,
        _ => {
            if !args.is_empty() {
                return Err(
                    "mayon-tools voice 没有非交互子命令；录音命令仍由 mayon-voice 提供".into(),
                );
            }
            false
        }
    })
}
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|s| s == "--help" || s == "-h") {
        println!("mayon-tools [docker|ports|serial|keys|voice] [参数]\n\n默认打开 Ports；[ / ] 切换工具，内部数字键保留。\nmayon-tools docker df|clean ...\nmayon-tools ports --help\nmayon-tools serial list|<端口> [-b 波特率]\nmayon-tools keys list [--json]");
        return Ok(());
    }
    if args.first().is_some_and(|s| s == "--version") {
        println!("mayon-tools {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let mut page = 1;
    if !args.is_empty() {
        page = NAMES
            .iter()
            .position(|name| *name == args[0])
            .ok_or("未知工具；请运行 mayon-tools --help")?;
        args.remove(0);
    }
    if command(page, &args).await? {
        return Ok(());
    }
    let mut page_args: Vec<Vec<String>> = (0..5).map(|_| Vec::new()).collect();
    page_args[page] = args;
    let mut screens: Vec<Option<Screen>> = (0..5).map(|_| None).collect();
    open_screen(&mut screens, page, &page_args[page]);
    let (mut terminal, _guard) = ui::terminal()?;
    let mut events = EventStream::new();
    let mut focused = true;
    let mut dirty = true;
    let mut frames_drawn = 0u32;
    let mut last_draw = Instant::now() - FRAME_TIME;
    let mut strip_tabs: Vec<Rect> = Vec::new();
    loop {
        let screen = screens[page].as_mut().unwrap();
        if focused {
            dirty |= screen.tick();
        }
        if focused && draw_due(dirty, frames_drawn, last_draw.elapsed()) {
            let context = strip_context(&*screen);
            let tool_tabs = &mut strip_tabs;
            terminal.draw(|f| {
                let all = f.area();
                // One translucent canvas; page shells paint their own cards.
                ui::shell::canvas(f, all);
                if all.height == 0 {
                    return;
                }
                // The page shell needs MIN_HEIGHT rows. On a 72x18 terminal the
                // launcher strip would leave one row too few and turn every page
                // into the "window too small" hint, so the strip yields its row
                // and the page keeps the documented minimum size.
                let strip_height = if all.height <= ui::shell::MIN_HEIGHT {
                    0
                } else {
                    STRIP_HEIGHT.min(all.height)
                };
                if strip_height == 0 {
                    tool_tabs.clear();
                } else {
                    let strip = Rect::new(all.x, all.y, all.width, strip_height);
                    *tool_tabs = tool_strip(f, strip, page, &context);
                }
                let body = Rect::new(
                    all.x,
                    all.y.saturating_add(strip_height),
                    all.width,
                    all.height.saturating_sub(strip_height),
                );
                screen.draw(f, body);
            })?;
            dirty = false;
            frames_drawn = frames_drawn.saturating_add(1);
            last_draw = Instant::now();
        }
        let deadline = if dirty {
            screen.deadline().min(last_draw + FRAME_TIME)
        } else {
            screen.deadline()
        };
        enum Wake {
            Event(Event),
            Data(bool),
            Timer,
        }
        let wake = tokio::select! {
            event=events.next()=>match event{Some(Ok(event))=>Wake::Event(event),Some(Err(error))=>return Err(error.into()),None=>break},
            changed=screen.changed(),if focused=>Wake::Data(changed),
            _=tokio::time::sleep_until(deadline.into()),if focused=>Wake::Timer,
        };
        match wake {
            Wake::Data(changed) => {
                dirty |= changed;
            }
            Wake::Timer => {}
            Wake::Event(event) => {
                if matches!(event,Event::Key(key)if key.kind==KeyEventKind::Release)
                    || matches!(event,Event::Mouse(mouse)if matches!(mouse.kind,MouseEventKind::Moved))
                {
                    continue;
                }
                if matches!(event, Event::FocusLost) {
                    if focused {
                        screen.suspend();
                        focused = false;
                    }
                    continue;
                }
                if matches!(event, Event::FocusGained) {
                    if !focused {
                        focused = true;
                        screen.resume();
                        dirty = true;
                    }
                    continue;
                }
                if let Some(next) = top_switch(&event, page, screen.editing(), &strip_tabs) {
                    if next != page {
                        screen.suspend();
                        page = next;
                        open_screen(&mut screens, page, &page_args[page]);
                        dirty = true;
                    }
                    continue;
                }
                if matches!(event,Event::Key(key)if key.kind!=KeyEventKind::Release&&key.code==KeyCode::Char('R'))
                    && matches!(screen, Screen::Error(_))
                {
                    screens[page] = None;
                    open_screen(&mut screens, page, &page_args[page]);
                    dirty = true;
                    continue;
                }
                if matches!(event,Event::Key(key)if key.code==KeyCode::Char('c')&&key.modifiers.contains(KeyModifiers::CONTROL))
                {
                    break;
                }
                if screen.event(event, terminal.size()?) {
                    break;
                }
                dirty = true;
            }
        }
    }
    for screen in screens.iter_mut().flatten() {
        screen.suspend();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn opening_ports_leaves_unvisited_tools_uninitialized() {
        let mut screens: Vec<Option<Screen>> = (0..5).map(|_| None).collect();
        open_screen(&mut screens, 1, &[]);
        assert!(matches!(screens[1], Some(Screen::Ports(_))));
        for page in [0, 2, 3, 4] {
            assert!(screens[page].is_none());
        }
        screens[1].as_mut().unwrap().suspend();
        if let Some(Screen::Ports(screen)) = &mut screens[1] {
            assert!(!screen.editing());
        }
    }
    #[test]
    fn first_data_frame_is_not_held_back_by_the_animation_throttle() {
        let zero = Duration::ZERO;
        assert!(draw_due(true, 0, zero));
        assert!(draw_due(true, 1, Duration::from_millis(1)));
        assert!(!draw_due(true, 2, Duration::from_millis(1)));
        assert!(draw_due(true, 2, FRAME_TIME));
        assert!(!draw_due(false, 0, FRAME_TIME));
    }

    #[test]
    fn top_tabs_preserve_page_numbers_and_editor_brackets() {
        let key = |c| {
            Event::Key(crossterm::event::KeyEvent::new(
                KeyCode::Char(c),
                KeyModifiers::NONE,
            ))
        };
        assert_eq!(top_switch(&key(']'), 1, false, &[]), Some(2));
        assert_eq!(top_switch(&key('['), 0, false, &[]), Some(4));
        assert_eq!(top_switch(&key('1'), 1, false, &[]), None);
        assert_eq!(top_switch(&key(']'), 1, true, &[]), None);
    }
    #[test]
    fn launcher_strip_marks_the_active_tool_and_returns_click_areas() {
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 3)).unwrap();
        let context = [Span::styled("[ / ] 切换", Style::default().fg(MUTED))];
        let mut tabs = Vec::new();
        terminal
            .draw(|f| {
                let strip = Rect::new(0, 0, 120, 1);
                tabs = tool_strip(f, strip, 3, &context);
            })
            .unwrap();
        assert_eq!(tabs.len(), 5);
        assert_eq!(tabs[0].y, 0);
        let buffer = terminal.backend().buffer();
        // Active "Keys" is bright and underlined with the blue short marker;
        // inactive tabs stay muted.
        let keys = (tabs[3].x..tabs[3].right())
            .find(|x| buffer[(*x, 0)].symbol() == "K")
            .unwrap();
        assert_eq!(buffer[(keys, 0)].fg, BRIGHTFG);
        assert!(buffer[(keys, 0)].modifier.contains(Modifier::UNDERLINED));
        assert_eq!(buffer[(keys, 0)].underline_color, BLUE);
        let docker = (tabs[0].x..tabs[0].right())
            .find(|x| buffer[(*x, 0)].symbol() == "D")
            .unwrap();
        assert_eq!(buffer[(docker, 0)].fg, MUTED);
        // Title glyphs are 2 cells wide; check their cells directly instead of
        // concatenating symbols (wide glyphs leave a continuation cell).
        assert_eq!(buffer[(1, 0)].symbol(), "工");
        assert_eq!(buffer[(3, 0)].symbol(), "具");
        assert_eq!(buffer[(5, 0)].symbol(), "箱");
        // The strip has no numeric shortcuts; digits stay reserved for pages.
        assert!((0..120).all(|x| !buffer[(x, 0)]
            .symbol()
            .contains(|c: char| c.is_ascii_digit())));
    }
    #[test]
    fn strip_context_hides_on_narrow_terminals() {
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(90, 3)).unwrap();
        let context = [Span::styled("142 条", Style::default().fg(MUTED))];
        terminal
            .draw(|f| {
                tool_strip(f, Rect::new(0, 0, 90, 1), 1, &context);
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        assert!((0..90).any(|x| buffer[(x, 0)].symbol() == "P"));
        assert!((0..90).all(|x| !buffer[(x, 0)]
            .symbol()
            .contains(|c: char| c.is_ascii_digit())));
    }
}
