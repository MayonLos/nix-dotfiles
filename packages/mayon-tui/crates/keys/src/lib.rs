mod model;

use anyhow::{bail, Context, Result};
use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind};
use mayon_ui::{
    self as ui,
    input::TextInput,
    search::{Matcher, SearchText},
    theme::*,
};
use model::{entries, Entry, Export, GROUPS};
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
    Frame,
};
use std::{fs, path::PathBuf};

/// Footer hint: complete key/action pairs; the shell fits it and keeps the
/// `? 帮助` action last.
const HINT: &str = "/ 搜索  0–7 分组  j/k 移动  Enter 原文  ? 帮助  q 退出";

/// Height of the selected-binding section under the list: a 1-cell inset, the
/// title and rule, two content rows and the bottom inset.
const DETAIL_HEIGHT: u16 = 6;

/// Longest chord column in the group list; the description starts after it.
const CHORD_COLUMN: usize = 20;

fn config_path() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("KEYS_MAYON_DATA") {
        return Ok(path.into());
    }
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .context("缺少 XDG_CONFIG_HOME / HOME，请用 --data 指定生成的 JSON")?;
    Ok(base.join("keys-mayon/bindings.json"))
}

pub fn command(args: Vec<String>) -> Result<bool> {
    let mut path = None;
    let mut list = false;
    let mut json = false;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--data" => path = Some(PathBuf::from(args.next().context("--data 需要路径")?)),
            "list" if !list => list = true,
            "--json" => json = true,
            "--help" | "-h" => {
                println!("mayon-tools keys [--data PATH] [list [--json]]\n\nMango 快捷键速查（生成数据，只读）\n默认读取 $XDG_CONFIG_HOME/keys-mayon/bindings.json\n可用 KEYS_MAYON_DATA 或 --data 覆盖。\n\n/ 模糊搜索 · 0 全部 / 1–7 分组 · j/k 移动 · 鼠标滚动\nEnter 原始动作 · ? 帮助 · q / Esc 关闭");
                return Ok(true);
            }
            "--version" | "-V" => {
                println!("keys-mayon {}", env!("CARGO_PKG_VERSION"));
                return Ok(true);
            }
            _ => bail!("未知参数 {arg}，请运行 mayon-tools keys --help"),
        }
    }
    if json && !list {
        bail!("--json 需要 list 子命令");
    }
    if !list {
        return Ok(false);
    }
    let path = path.map_or_else(config_path, Ok)?;
    let export: Export = serde_json::from_slice(&fs::read(&path).with_context(|| {
        format!(
            "无法读取 {}；请先构建并安装 Mango 导出的 JSON，或指定 --data",
            path.display()
        )
    })?)
    .context("快捷键 JSON 格式无效")?;
    let items = entries(export)?;
    if list {
        if json {
            println!("{}", serde_json::to_string_pretty(&items.iter().map(|e| serde_json::json!({
                "mode": e.binding.mode, "kind": e.binding.kind, "raw": e.binding.raw,
                "chord": e.chord, "group": GROUPS[e.group], "description": e.description,
                "conflict": e.conflict
            })).collect::<Vec<_>>())?);
        } else {
            for (group, title) in GROUPS.iter().enumerate() {
                println!("\n{title}");
                for e in items.iter().filter(|e| e.group == group) {
                    println!(
                        "{}{} [{} · {}] {}\n  {}",
                        if e.conflict { "冲突 " } else { "" },
                        e.chord,
                        e.binding.mode,
                        e.binding.kind,
                        e.description,
                        e.binding.raw
                    );
                }
            }
        }
        return Ok(true);
    }
    Ok(false)
}

#[derive(Default)]
struct App {
    group: Option<usize>,
    search: Vec<SearchText>,
    query: TextInput,
    previous_query: TextInput,
    editing: bool,
    selected: usize,
    scroll: usize,
    help: bool,
    details: bool,
    detail_scroll: u16,
    hits: Vec<(Rect, usize)>,
    tabs: Vec<(Rect, Option<usize>)>,
    viewport: usize,
    total_rows: usize,
}

impl App {
    fn new(items: &[Entry]) -> Self {
        Self {
            search: items
                .iter()
                .map(|e| {
                    SearchText::new(&format!(
                        "{} {} {} {} {}",
                        e.chord, e.description, e.binding.mode, e.binding.kind, e.binding.raw
                    ))
                })
                .collect(),
            ..Default::default()
        }
    }
    fn visible(&self, items: &[Entry]) -> Vec<usize> {
        let matcher = Matcher::new(&self.query);
        let scored = items
            .iter()
            .enumerate()
            .filter(|(_, e)| self.group.is_none_or(|g| e.group == g))
            .filter_map(|(i, _)| {
                let found = matcher.find_in(self.search.get(i)?)?;
                Some((i, found.score))
            })
            .collect::<Vec<_>>();
        // Raw Mango actions are long; fall back to subsequences only without a real hit.
        let strong = scored
            .iter()
            .any(|(_, score)| *score >= matcher.strong_score());
        let mut out = scored
            .into_iter()
            .filter(|(_, score)| !strong || *score >= matcher.strong_score())
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        out.sort_by_key(|i| items[*i].group);
        out
    }
    fn keep_selected(&mut self, items: &[Entry], selected: Option<usize>) {
        self.selected = selected
            .and_then(|id| self.visible(items).iter().position(|i| *i == id))
            .unwrap_or(0);
    }
    fn reset(&mut self) {
        self.selected = 0;
        self.scroll = 0;
    }
    fn move_selection(&mut self, delta: isize, count: usize) {
        self.selected = self
            .selected
            .saturating_add_signed(delta)
            .min(count.saturating_sub(1));
    }
}

type Position = (usize, usize, usize, Option<usize>);

// Groups occupy columns; a single filtered group flows across all columns.
// At 90 cells each shortcut gets two full lines;
// long commands remain available in the detail pane and machine-readable list.
fn positions(items: &[Entry], visible: &[usize], columns: usize) -> (Vec<Position>, usize) {
    if let Some(first) = visible.first() {
        let group = items[*first].group;
        if visible.iter().all(|i| items[*i].group == group) {
            let per_column = visible.len().div_ceil(columns);
            let mut out = Vec::new();
            for (col, chunk) in visible.chunks(per_column).enumerate() {
                out.push((col, 0, group, None));
                for (row, _) in chunk.iter().enumerate() {
                    out.push((col, 1 + row, group, Some(col * per_column + row)));
                }
            }
            return (out, 1 + per_column);
        }
    }
    let mut heights = vec![0usize; columns];
    let mut out = Vec::new();
    for group in 0..GROUPS.len() {
        let rows = visible
            .iter()
            .enumerate()
            .filter(|(_, i)| items[**i].group == group)
            .collect::<Vec<_>>();
        if rows.is_empty() {
            continue;
        }
        let col = heights
            .iter()
            .enumerate()
            .min_by_key(|(_, h)| **h)
            .unwrap()
            .0;
        out.push((col, heights[col], group, None));
        heights[col] += 1;
        for (selection, _) in rows {
            out.push((col, heights[col], group, Some(selection)));
            heights[col] += 1;
        }
        heights[col] += 1;
    }
    (out, heights.into_iter().max().unwrap_or(0))
}

fn help_text(path: &std::path::Path) -> String {
    format!(
        "0 全部 · 1–7 分组：窗口 / 工作区 / 应用 / TUI 工具 / 截图 / 媒体 / 系统\n\
         / 按键名或中文说明模糊搜索，跨分组保留过滤\n\
         Enter 结束输入；列表内 Enter 查看原始动作\n\
         j/k 或 ↑/↓ 选择 · PgUp/PgDn 翻页 · Home/End 首尾\n\
         鼠标滚轮滚动 · 点击条目选择 · 点击顶部页签切页\n\
         红色 ! = 同设备、重叠模式的相同组合\n\
         common 在所有模式生效；resize 需先按 SUPER+R\n\
         搜索输入时 ↑/↓ 选择；Esc 恢复编辑前过滤，列表 Esc 先清过滤再退出\n\
         \n数据文件：{}",
        path.display()
    )
}

#[cfg(test)]
fn draw(f: &mut Frame, app: &mut App, items: &[Entry], path: &std::path::Path, follow: bool) {
    let area = f.area();
    draw_in(f, app, items, path, follow, area);
}

fn draw_in(
    f: &mut Frame,
    app: &mut App,
    items: &[Entry],
    path: &std::path::Path,
    follow: bool,
    area: Rect,
) {
    let visible = app.visible(items);
    app.selected = app.selected.min(visible.len().saturating_sub(1));
    let conflicts = items.iter().filter(|entry| entry.conflict).count();
    let tabs = [
        ui::Tab::numbered(0, "全部"),
        ui::Tab::numbered(1, GROUPS[0]),
        ui::Tab::numbered(2, GROUPS[1]),
        ui::Tab::numbered(3, GROUPS[2]),
        ui::Tab::numbered(4, GROUPS[3]),
        ui::Tab::numbered(5, GROUPS[4]),
        ui::Tab::numbered(6, GROUPS[5]),
        ui::Tab::numbered(7, GROUPS[6]),
    ];
    let context = if !app.query.is_empty() {
        vec![
            ui::muted("Mango"),
            Span::styled(" · 过滤中", Style::default().fg(dim(BLUE))),
        ]
    } else if conflicts > 0 {
        // The conflict count is a status word: dim red `!` plus neutral ink.
        vec![
            ui::muted("Mango"),
            Span::styled(" · !", Style::default().fg(dim(RED))),
            ui::muted(format!(" {conflicts} 冲突")),
        ]
    } else {
        vec![ui::muted("Mango · 无冲突")]
    };
    let chrome = ui::Shell::new("快捷键")
        .tabs(&tabs, app.group.map_or(0, |group| group + 1))
        .context(context)
        .hint(HINT);
    let layout = ui::shell::shell(f, area, &chrome);
    // Tab 0 is "全部", tabs 1..=7 map to group 0..=6. Record the clickable
    // rectangles before the early return so mouse hit tests stay in sync.
    app.tabs.clear();
    app.tabs.extend(
        layout
            .tab_areas
            .iter()
            .enumerate()
            .map(|(index, rect)| (*rect, index.checked_sub(1))),
    );
    if layout.too_small {
        return;
    }

    let chunks = Layout::vertical([
        Constraint::Min(6),
        Constraint::Length(1),
        Constraint::Length(DETAIL_HEIGHT),
    ])
    .split(layout.body);
    let list_area = chunks[0];
    let detail_area = chunks[2];
    // The section body is `area - 4` cells wide (one inset cell plus one cell of
    // padding per side); measuring before drawing keeps the column decision, the
    // row positions and the title-row count in one pass.
    let inner_width = list_area.width.saturating_sub(4);
    let max_columns = if inner_width >= 134 {
        3
    } else if inner_width >= 84 {
        2
    } else {
        1
    };
    // Groups are a small fixed set, so a bitmask counts distinct groups
    // without allocating a per-frame HashSet.
    let group_bits = visible
        .iter()
        .fold(0u32, |bits, i| bits | 1 << items[*i].group);
    let group_count = group_bits.count_ones() as usize;
    let columns = max_columns.min(group_count.max(1));
    let (positions, total) = positions(items, &visible, columns);
    app.total_rows = total;
    // Section chrome eats four rows (inset, title, rule, bottom inset).
    app.viewport = list_area.height.saturating_sub(4) as usize;
    if follow {
        if let Some((_, y, _, _)) = positions
            .iter()
            .find(|(_, _, _, selection)| *selection == Some(app.selected))
        {
            if *y < app.scroll {
                app.scroll = *y;
            }
            if y + 1 > app.scroll + app.viewport {
                app.scroll = (y + 1).saturating_sub(app.viewport);
            }
        }
    }
    app.scroll = app.scroll.min(total.saturating_sub(app.viewport));
    // Preserve the old footer's scroll position / filter counts in the card's
    // bottom-right label instead of a separate status line.
    let count = if total > app.viewport {
        let start = app.scroll.saturating_add(1).min(total);
        let end = (app.scroll + app.viewport).min(total);
        format!("行 {start}–{end}/{total}")
    } else if visible.len() != items.len() {
        format!("{}/{} 项", visible.len(), items.len())
    } else {
        format!("{} 项", visible.len())
    };
    let count = Span::styled(count, Style::default().fg(MUTED));
    // The page has one list panel (editing only swaps the footer for the
    // filter), so it owns the keyboard ink but never draws a focus frame.
    let inner = ui::card_titled_flat(f, list_area, "分组速查", !app.editing, Some(count));
    let cols = Layout::horizontal(vec![Constraint::Ratio(1, columns as u32); columns])
        .spacing(1)
        .split(inner);
    app.hits.clear();
    // Parse the query once per frame instead of once per rendered row.
    let matcher = Matcher::new(&app.query);
    let padding = " ".repeat(CHORD_COLUMN);
    for (index, col) in cols.iter().enumerate() {
        for (_, y, group, selection) in positions
            .iter()
            .filter(|(column, _, _, _)| *column == index)
        {
            if *y < app.scroll || *y >= app.scroll + app.viewport {
                continue;
            }
            let Some(offset) = y.checked_sub(app.scroll) else {
                continue;
            };
            let ry = inner.y + u16::try_from(offset).unwrap_or(u16::MAX);
            if let Some(selection) = selection {
                let entry = &items[visible[*selection]];
                let selected = app.selected == *selection;
                let row = Rect::new(col.x, ry, col.width, 1);
                let focused = !app.editing;
                if selected && focused {
                    f.buffer_mut().set_style(row, ui::selected_row_style(true));
                }
                let mode = if entry.binding.mode == "default" {
                    String::new()
                } else {
                    format!(" · {}", entry.binding.mode)
                };
                let chord_width = Line::from(entry.chord.as_str()).width();
                let conflict_width = if entry.conflict { 2 } else { 0 };
                let pad = CHORD_COLUMN
                    .saturating_sub(chord_width + conflict_width)
                    .max(1);
                let text = format!("{}{}{mode}", &padding[..pad], entry.description);
                // The conflict symbol owns the only hue on the row; the chord
                // and description stay foreground ink.
                let marker_width = 2 + if entry.conflict { 2 } else { 0 };
                let mut line = matcher.highlight(&clip(
                    &text,
                    col.width.saturating_sub(marker_width) as usize,
                ));
                line.spans.insert(0, Span::raw(" "));
                if entry.conflict {
                    line.spans
                        .insert(1, Span::styled("! ", Style::default().fg(dim(RED))));
                }
                line.spans.insert(0, ui::row_marker(selected, focused));
                f.render_widget(
                    Paragraph::new(line).style(ui::widgets::body_style_for(focused)),
                    row,
                );
                app.hits.push((row, *selection));
            } else {
                f.render_widget(
                    Paragraph::new(Line::from(vec![
                        Span::raw(" "),
                        Span::styled(
                            GROUPS[*group],
                            Style::default().fg(MUTED).add_modifier(Modifier::BOLD),
                        ),
                    ])),
                    Rect::new(col.x, ry, col.width, 1),
                );
            }
        }
    }
    if visible.is_empty() {
        ui::empty_state(
            f,
            inner,
            "·",
            "没有匹配",
            "Esc 清除过滤 · / 修改搜索 · 0 查看全部",
            ui::Tone::Info,
        );
    }
    match visible.get(app.selected).map(|index| &items[*index]) {
        Some(entry) => {
            let inner = ui::card_titled(
                f,
                detail_area,
                "当前绑定",
                false,
                Some(Span::styled("Enter 原文", Style::default().fg(MUTED))),
            );
            if inner.height > 0 {
                let head = Line::from(vec![
                    Span::styled(
                        entry.chord.clone(),
                        Style::default().fg(FG).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        format!(
                            "  ·  {} · {} · {}",
                            GROUPS[entry.group], entry.binding.mode, entry.binding.kind
                        ),
                        Style::default().fg(FG),
                    ),
                ]);
                let raw = Line::from(vec![
                    Span::styled("动作  ", Style::default().fg(MUTED)),
                    Span::styled(entry.binding.raw.clone(), Style::default().fg(FG)),
                ]);
                let lines = vec![
                    ui::text::clip_line(head, inner.width as usize),
                    ui::text::clip_line(raw, inner.width as usize),
                ];
                let height = inner.height.min(2);
                f.render_widget(
                    Paragraph::new(lines.into_iter().take(height as usize).collect::<Vec<_>>()),
                    Rect::new(inner.x, inner.y, inner.width, height),
                );
            }
        }
        None => {
            let inner = ui::card(f, detail_area, "当前绑定", false);
            f.render_widget(
                Paragraph::new(Span::styled("没有选中项", Style::default().fg(MUTED))),
                Rect::new(inner.x, inner.y, inner.width, inner.height.min(1)),
            );
        }
    }
    if app.editing {
        ui::widgets::filter_bar(
            f,
            layout.footer,
            "过滤",
            &app.query,
            "按键名或中文说明 · Enter 保留 · Esc 取消",
        );
    }
    if app.help {
        ui::modal::help(f, &help_text(path));
    } else if app.details {
        if let Some(entry) = visible.get(app.selected).map(|index| &items[*index]) {
            let body = format!(
                "{}\n{} · {} · {}\n\n{}\n\n原始 Mango 动作\n{}",
                entry.chord,
                GROUPS[entry.group],
                entry.binding.mode,
                entry.binding.kind,
                entry.description,
                entry.binding.raw
            );
            let title = format!("原始动作 · {}", entry.chord);
            let max_scroll = ui::modal::scroll_dialog(
                f,
                &title,
                &body,
                ui::Tone::Action,
                app.detail_scroll,
                "↑/↓ 滚动  Enter/Esc 返回",
            );
            app.detail_scroll = app.detail_scroll.min(max_scroll);
        }
    }
}

pub struct Screen {
    app: App,
    items: Vec<Entry>,
    path: PathBuf,
    follow: bool,
}
impl Screen {
    pub fn new(args: &[String]) -> Result<Self> {
        let path = args
            .windows(2)
            .find(|v| v[0] == "--data")
            .map(|v| PathBuf::from(&v[1]))
            .map_or_else(config_path, Ok)?;
        let export: Export =
            serde_json::from_slice(&fs::read(&path).with_context(|| {
                format!("无法读取 {}；请先安装 Mango 快捷键数据", path.display())
            })?)?;
        let items = entries(export)?;
        Ok(Self {
            app: App::new(&items),
            items,
            path,
            follow: true,
        })
    }
    pub fn draw(&mut self, f: &mut Frame, area: Rect) {
        draw_in(f, &mut self.app, &self.items, &self.path, self.follow, area);
        self.follow = false;
    }
    /// Short summary for the launcher strip in `mayon-tools`; the page shell
    /// already owns the detailed context line.
    pub fn summary(&self) -> Option<Span<'static>> {
        Some(ui::muted(format!("{} 条", self.items.len())))
    }
    pub fn editing(&self) -> bool {
        self.app.editing
    }
    pub fn event(&mut self, event: Event) -> bool {
        let app = &mut self.app;
        let items = &self.items;
        let follow = &mut self.follow;
        let count = app.visible(items).len();
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
                    return true;
                }
                if app.help {
                    match key.code {
                        KeyCode::Esc | KeyCode::Char('?') => app.help = false,
                        KeyCode::Char('q') => return true,
                        _ => {}
                    }
                } else if app.details {
                    match key.code {
                        KeyCode::Esc | KeyCode::Enter => app.details = false,
                        KeyCode::Char('q') => return true,
                        KeyCode::Up => app.detail_scroll = app.detail_scroll.saturating_sub(1),
                        KeyCode::Down => app.detail_scroll = app.detail_scroll.saturating_add(1),
                        _ => {}
                    }
                } else if app.editing {
                    let selected = app.visible(items).get(app.selected).copied();
                    match key.code {
                        KeyCode::Esc => {
                            app.query = app.previous_query.clone();
                            app.editing = false;
                            app.keep_selected(items, selected);
                        }
                        KeyCode::Enter => app.editing = false,
                        KeyCode::Down => app.move_selection(1, count),
                        KeyCode::Up => app.move_selection(-1, count),
                        _ => {
                            if app.query.handle_key(key) {
                                app.keep_selected(items, selected);
                            }
                        }
                    }
                    *follow = true;
                } else if key.code == KeyCode::Esc {
                    if app.query.is_empty() {
                        return true;
                    }
                    let selected = app.visible(items).get(app.selected).copied();
                    app.query.clear();
                    app.keep_selected(items, selected);
                    *follow = true;
                } else {
                    if key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
                    {
                        return false;
                    }
                    match key.code {
                        KeyCode::Char('q') => return true,
                        KeyCode::Char('/') => {
                            app.previous_query = app.query.clone();
                            app.editing = true;
                        }
                        KeyCode::Char('?') => app.help = true,
                        KeyCode::Enter => {
                            app.details = true;
                            app.detail_scroll = 0;
                        }
                        KeyCode::Char('0'..='7') => {
                            if let KeyCode::Char(c) = key.code {
                                app.group = c
                                    .to_digit(10)
                                    .and_then(|n| n.checked_sub(1))
                                    .map(|n| n as usize);
                                app.reset();
                                *follow = true;
                            }
                        }
                        KeyCode::Char('j') | KeyCode::Down => {
                            app.move_selection(1, count);
                            *follow = true;
                        }
                        KeyCode::Char('k') | KeyCode::Up => {
                            app.move_selection(-1, count);
                            *follow = true;
                        }
                        KeyCode::PageDown => {
                            app.scroll = app.scroll.saturating_add(app.viewport.saturating_sub(2))
                        }
                        KeyCode::PageUp => {
                            app.scroll = app.scroll.saturating_sub(app.viewport.saturating_sub(2))
                        }
                        KeyCode::Home | KeyCode::Char('g') => {
                            app.selected = 0;
                            *follow = true;
                        }
                        KeyCode::End | KeyCode::Char('G') => {
                            app.selected = count.saturating_sub(1);
                            *follow = true;
                        }
                        _ => {}
                    }
                }
            }
            Event::Mouse(mouse) if !app.help => {
                if app.details {
                    match mouse.kind {
                        MouseEventKind::ScrollDown => {
                            app.detail_scroll = app.detail_scroll.saturating_add(2)
                        }
                        MouseEventKind::ScrollUp => {
                            app.detail_scroll = app.detail_scroll.saturating_sub(2)
                        }
                        _ => {}
                    }
                } else {
                    match mouse.kind {
                        MouseEventKind::ScrollDown => app.scroll = app.scroll.saturating_add(3),
                        MouseEventKind::ScrollUp => app.scroll = app.scroll.saturating_sub(3),
                        MouseEventKind::Down(MouseButton::Left) => {
                            let pos = (mouse.column, mouse.row).into();
                            if let Some((_, group)) = app.tabs.iter().find(|(r, _)| r.contains(pos))
                            {
                                app.group = *group;
                                app.reset();
                                *follow = true;
                            } else if let Some((_, selection)) =
                                app.hits.iter().find(|(r, _)| r.contains(pos))
                            {
                                app.selected = *selection;
                            }
                        }
                        _ => {}
                    }
                }
            }
            Event::Paste(text) if app.editing && !app.help && !app.details => {
                let selected = app.visible(items).get(app.selected).copied();
                if app.query.paste(&text) {
                    app.keep_selected(items, selected);
                }
                *follow = true;
            }
            Event::Resize(_, _) => *follow = true,
            _ => {}
        }

        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{backend::TestBackend, Terminal};

    fn sample() -> Vec<Entry> {
        entries(
            serde_json::from_value(serde_json::json!({"version":1,"bindings":[
                {"mode":"default","kind":"bind","raw":"SUPER+SHIFT,K,focusdir,up"},
                {"mode":"default","kind":"bind","raw":"SHIFT+SUPER,k,spawn,未知动作中文测试"},
                {"mode":"resize","kind":"bind","raw":"NONE,Escape,setkeymode,default"}
            ]}))
            .unwrap(),
        )
        .unwrap()
    }
    #[test]
    fn a_single_filtered_group_uses_one_full_width_panel() {
        let items = sample();
        let mut app = App::new(&items);
        app.query.set("未知动作中文测试");
        let mut terminal = Terminal::new(TestBackend::new(160, 24)).unwrap();
        terminal
            .draw(|f| {
                draw(
                    f,
                    &mut app,
                    &items,
                    std::path::Path::new("fixture.json"),
                    true,
                )
            })
            .unwrap();
        assert_eq!(app.visible(&items).len(), 1);
        // A single-panel page draws no focus outline at all: the list section
        // owns the keyboard ink, while the detail section below stays frameless.
        assert_eq!(
            terminal
                .backend()
                .buffer()
                .content
                .iter()
                .filter(|cell| matches!(cell.symbol(), "╭" | "╮" | "╰" | "╯"))
                .count(),
            0
        );
    }
    #[test]
    fn all_sizes_search_and_raw_detail_render() {
        let items = sample();
        // The shared shell requires 72 columns; narrower terminals render the
        // centered minimum-size hint instead of a clipped layout.
        for width in [72, 90, 140] {
            let mut terminal = Terminal::new(TestBackend::new(width, 30)).unwrap();
            let mut app = App::new(&items);
            terminal
                .draw(|f| {
                    draw(
                        f,
                        &mut app,
                        &items,
                        std::path::Path::new("/generated/bindings.json"),
                        true,
                    )
                })
                .unwrap();
            let text = terminal
                .backend()
                .buffer()
                .content
                .iter()
                .map(|c| c.symbol())
                .collect::<String>();
            assert_eq!(terminal.backend().buffer()[(1, 0)].symbol(), "快");
            assert!(terminal
                .backend()
                .buffer()
                .content
                .iter()
                .any(|c| c.fg == dim(RED)));
            assert!(text.contains("Super"));
            app.details = true;
            terminal
                .draw(|f| {
                    draw(
                        f,
                        &mut app,
                        &items,
                        std::path::Path::new("/generated/bindings.json"),
                        true,
                    )
                })
                .unwrap();
            app.details = false;
            app.query = "没有任何匹配".into();
            terminal
                .draw(|f| {
                    draw(
                        f,
                        &mut app,
                        &items,
                        std::path::Path::new("/generated/bindings.json"),
                        true,
                    )
                })
                .unwrap();
            assert!(app.visible(&items).is_empty());
        }
    }
    #[test]
    fn filter_keeps_identity_and_reports_empty() {
        let items = sample();
        let mut app = App::new(&items);
        app.selected = 1;
        let keep = app.visible(&items).get(app.selected).copied();
        app.query = "zhongwen".into();
        app.keep_selected(&items, keep);
        assert_eq!(app.visible(&items).len(), 1);
        assert_eq!(app.visible(&items).get(app.selected).copied(), Some(1));
        app.query = "zzzzzzzzzz".into();
        app.keep_selected(&items, Some(1));
        assert_eq!(app.selected, 0);
        let mut terminal = Terminal::new(TestBackend::new(90, 30)).unwrap();
        terminal
            .draw(|f| draw(f, &mut app, &items, std::path::Path::new("fixture"), true))
            .unwrap();
        let text = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect::<String>();
        assert!(text.replace(' ', "").contains("没有匹配"));
        assert!(text.contains("Esc"));
    }
    #[test]
    fn tiny_windows_render_without_panicking() {
        let items = sample();
        for width in [1, 2, 8, 20] {
            for height in [1, 2, 5] {
                let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
                let mut app = App::new(&items);
                app.editing = true;
                terminal
                    .draw(|f| draw(f, &mut app, &items, std::path::Path::new("fixture"), true))
                    .unwrap();
            }
        }
    }
    #[test]
    fn group_layout_covers_every_binding_once() {
        let items = sample();
        let visible = App::new(&items).visible(&items);
        for columns in 1..=3 {
            let (pos, _) = positions(&items, &visible, columns);
            let mut indices = pos
                .into_iter()
                .filter_map(|(_, _, _, s)| s)
                .collect::<Vec<_>>();
            indices.sort();
            assert_eq!(indices, (0..items.len()).collect::<Vec<_>>());
        }
    }
}
