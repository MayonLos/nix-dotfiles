# mayon-ui

Shared One Dark design system for Mayon's small Rust TUIs (clash, docker, ports,
serial, keys, tools/voice, bilitui) and the terminal lifecycle they all use.

The visual contract is the TUI section of [docs/visual.md](../../../../docs/visual.md); palette values come from
`aspects/appearance/appearance/onedark.nix` compiled into `theme` tokens by
`build.rs`. No application may hardcode a color, and no second palette exists.

## Design language

The desktop reference is Mango + Noctalia: One Dark, low saturation, thin
outlines, rounded cards, short blue markers and understated navigation.

**Surfaces** (opaque only where content needs a surface; the canvas stays
translucent):

| Level | Token | Use |
|---|---|---|
| canvas | `Color::Reset` | whole screen; Kitty's `deep` at 0.96 opacity shows through |
| field | `DEEP` | input fields, inline filter text area |
| card | `BG` | content cards |
| overlay | `SURFACE` | modals on top of cards |
| fill | `SELECTION` | selected/hover row fill, separators, unfocused card border |

**Ink**: body and titles `BRIGHTFG`, secondary labels `FG`, hints/labels
`MUTED`, focus/navigation/markers `BLUE`. `BORDER` is kept for outlines that
need more contrast than `SELECTION`; it is never body text. Semantic colors
(`GREEN`, `YELLOW`, `ORANGE`, `RED`, `CYAN`, `PURPLE`) only tint text, icons or
short markers, always with a symbol so meaning does not rely on hue alone.

**Spacing**: one cell of horizontal padding inside cards, one blank row between
cards, two spaces between tabs and between hint pairs, single-line header and
footer separated from the body by thin rules. The body has no extra margin; the
shell header is the alignment reference.

**Navigation tabs**: active tab uses the desktop workspace style — blue number,
`BRIGHTFG` label underlined in `BLUE`; inactive tabs are `MUTED`. Below `100`
columns the numbers and the right-hand context are dropped so labels stay
readable. The `mayon-tools` launcher strip, which has no numbers (digits belong
to the page), uses the same blue underline as its active marker.

**Selection**: never a full-width blue fill. The selected row gets the
low-saturation `SELECTION` background plus a blue `▎` marker in the first column
— the same affordance as Thunar/Noctalia selection. Secondary text on the
selection fill is lifted from `MUTED` to `FG` because `docs/visual.md` requires
4.5:1 for secondary text and muted only reaches 3.38:1 there.

**Overlays**: centered, `Clear`ed, `SURFACE` rounded card with tone-colored
border and ` {symbol} {title} ` title, one cell of body padding, right-aligned
muted hint at the bottom, width capped at 72 cells.

**Notices**: bottom-right `{symbol} {text}` in tone color for five seconds; the
notice wins over the hint, which is fitted to the remaining space.

## Modules

```
crates/ui/src/
  lib.rs        re-exports, base()/muted()/blue(), terminal()/Refresh
  theme.rs      One Dark tokens + delay_color/bytes + theme::clip re-export
  text.rs       clip/clip_line/align/width/line_width (grapheme + cell safe)
  shell.rs      Shell/Tab/ShellLayout, shell(), header(), canvas(), too_small()
  widgets.rs    card, rule, tabs_line, table_header, row_marker,
                selected_row_style, hint_bar, key_chip, numeric, empty_state,
                scrollbar, filter_bar, DataTable (with TableGeometry)
  modal.rs      panel, dialog, help, confirm, error, scroll_dialog, input, field
  style.rs      Tone, Notice, ListState, message, list_state
  input.rs      TextInput (unchanged API/behavior)
  search.rs     Matcher/SearchText/SearchCache (unchanged API/behavior)
```

`terminal()` owns raw mode, alternate screen, paste/focus/mouse and panic
restore. `Refresh<T>` allows one background future at a time and returns
completions over a channel; never draw from workers.

## Typical usage

### Application frame

```rust
use mayon_ui::{self as ui, shell::{self, Shell, Tab}, theme::*, widgets::*};

const TABS: [Tab<'static>; 3] = [
    Tab::numbered(1, "概览"),
    Tab::numbered(2, "代理"),
    Tab::numbered(3, "订阅"),
];

pub fn draw_in(frame: &mut ratatui::Frame, viewport: ratatui::Rect, app: &App) {
    let chrome = Shell::new("Clash")
        .tabs(&TABS, app.page)
        .context(vec![
            Span::styled("● 运行", Style::default().fg(GREEN)),
            ui::muted(" · rule · 1.2 MiB/s"),
        ])
        .hint("j/k 移动  Enter 打开  / 过滤  ? 帮助  q 退出")
        .notice(app.notice.visible().map(|(text, tone)| (tone, text.to_owned())));
    let layout = shell::shell(frame, viewport, &chrome);
    if layout.too_small {
        return; // shell already drew the centered minimum-size hint
    }
    draw_body(frame, layout.body, app);
    if app.filtering {
        filter_bar(
            frame,
            layout.footer,
            "过滤",
            &app.filter,
            "输入后 Enter 保留 · Esc 取消",
        );
    }
    if app.help {
        ui::modal::help(frame, HELP);
    }
}
```

### Card and table

```rust
let headers = [("项目 / 容器", Alignment::Left), ("CPU", Alignment::Right)];
let widths = [Constraint::Percentage(60), Constraint::Percentage(20)];
let rows = self.filtered.iter().map(|c| vec![
    Line::raw(format!("{}/{}", c.project, c.name)),
    numeric(format!("{:.1}%", c.cpu)),
]).collect();

let geometry = DataTable::new("容器", &headers, &widths, rows)
    .count(Some(ui::muted(format!("{} 项", len))))
    .selected(Some(self.selected))
    .sort(Some((1, false)))
    .draw(frame, layout.body);
// geometry.body + geometry.row_at(x, y) drive mouse selection and wheel scroll.
```

For hand-built lists use the primitives:

```rust
let inner = card(frame, area, "分组速查 · 8 项", focused);
for (index, row) in visible.iter().enumerate() {
    let selected = index == app.selected;
    if selected {
        frame.buffer_mut().set_style(row_rect, selected_row_style());
    }
    frame.render_widget(Paragraph::new(Line::from(vec![
        row_marker(selected),
        Span::raw(chord),
        Span::styled(description, body_style()),
    ])), row_rect);
}
frame.render_widget(Paragraph::new("内容").style(body_style()), inner);
```

### Overlays

```rust
ui::modal::help(frame, HELP_PAGE);                       // tone Action, auto height
ui::modal::confirm(frame, "确认操作", "将停止容器 mayon/web。");
ui::modal::error(frame, "操作失败", &error);
let max_scroll = ui::modal::scroll_dialog(
    frame, "详情", &detail, ui::Tone::Action, app.scroll, "j/k 滚动  Esc 返回",
);
app.scroll = app.scroll.min(max_scroll);
ui::modal::input(frame, "导入订阅", "名称", &app.name, "Enter 确认  Esc 取消");

// Custom mixed-content dialog: centered frame + panel card + own content.
let rect = ui::modal::centered(frame.area(), 72, 13);
let inner = ui::modal::panel(frame, rect, "导入订阅", ui::Tone::Action);
ui::modal::field(frame, Rect::new(inner.x, inner.y + 1, inner.width, 1),
                 "URL", true, &app.url);
```

### Container that composes shells (`mayon-tools`)

```rust
shell::canvas(frame, frame.area());                    // translucent background once
let areas = shell::header(frame, strip, &tool_switch);  // "工具箱  Docker  Ports …"
screen.draw(frame, body_below_strip);                   // page draws its own shell
```

### Minimum size and responsive rules

```rust
if shell::too_small(frame, frame.area()) {
    return;
}
```

- Minimum usable size is **72 × 18** cells; below that `shell()` paints a
  centered hint and returns `ShellLayout { too_small: true, body: empty }`.
- `< 100` columns: no tab numbers and no context summary.
- Wide vs compact column sets are application decisions; measure with
  `text::width`, never with `str::len` or byte offsets.
- Every label that can overflow uses `text::clip`/`clip_line` (cell based,
  grapheme safe) — CJK and emoji are never torn.

## Desktop adaptation

- **Canvas is `Color::Reset`** so Kitty's `deep` background (#181b20 at 0.96
  opacity, synced with the desktop) shows through. Never paint the whole screen
  `BG`/black. Cards and overlays are the only opaque surfaces.
- **Underlined active tab** mirrors the Mango/Noctalia workspace indicator;
  numbers stay blue, labels bright.
- **Blue `▎` marker** is the same short selection affordance used by
  Thunar/Noctalia lists; the row fill stays `SELECTION`, never saturated blue.
- **1.5× scaling**: sizes are in terminal cells, so the layout scales with the
  font; keep padding/rule geometry in cells and let Kitty handle pixel density.
- **CJK/emoji**: all clipping and padding goes through `text`; use
  `text::width`, `text::clip`, `text::clip_line` and never `len()` for layout.

## Testing

From `packages/mayon-tui` (or with an explicit target dir to keep the repo
clean):

```sh
nix develop /home/mayon/nix-dotfiles -c env CARGO_TARGET_DIR=/tmp/rs-target-ui \
  cargo clippy -p mayon-ui --all-targets -- -D warnings
nix develop /home/mayon/nix-dotfiles -c env CARGO_TARGET_DIR=/tmp/rs-target-ui \
  cargo test -p mayon-ui
nix develop /home/mayon/nix-dotfiles -c env CARGO_TARGET_DIR=/tmp/rs-target-ui \
  cargo fmt -p mayon-ui -- --check
```

The tests cover shell row layout and `tab_areas`, the 72 × 18 boundary and
`too_small`, focused/unfocused card borders, selected row fill and marker,
`hint_bar` truncation and key colors, centered `empty_state`, modal width/height
clamping, the Reset canvas first cell, and CJK/emoji clipping without torn
glyphs. Snapshot-style checks run on Ratatui's `TestBackend`; inspect real Kitty
at wide and ~90-column sizes in a private headless Kitty session (see
[docs/operations.md](../../../../docs/operations.md#隔离视觉验证)).

## Migration map (removed helpers)

`input`, `search`, `style::{Tone, Notice, ListState}`, `theme::*`, `base`,
`muted`, `blue`, `terminal` and `Refresh` keep their names and semantics.
Structural helpers were replaced by the shell/widget/modal API:

| Removed | Replacement |
|---|---|
| `block(title, focused)` | `widgets::card(frame, area, title, focused)` (returns inner) |
| `marker(selected)` | `widgets::row_marker(selected)` (`▎`, blue) |
| `tabs_line(&[&str], page)` | `widgets::tabs_line(&[Tab], active)`; `shell()` draws its own |
| `chrome` / `chrome_in` | `shell::shell(frame, area, &Shell { .. })` |
| `footer(frame, area, hint, message)` | `Shell::hint` + `Shell::notice`; `shell()` renders both |
| `status(frame, area, text)` | shell title/context, or `Paragraph` with `body_style()` |
| `fit_hint` / `hint_line` | `widgets::hint_bar(hint, width)` |
| `table` / `table_highlighted` | `widgets::DataTable` + `search` highlighting in cell `Line`s |
| `numeric` | `widgets::numeric` (same right-aligned line) |
| `centered` | `modal::centered` |
| `modal(frame, title, w, h, tone)` | `modal::panel(frame, modal::centered(..), title, tone)` |
| `dialog` / `dialog_tone` | `modal::dialog` / `modal::confirm` / `modal::error` |
| `help(frame, body)` | `modal::help(frame, body)` |
| `input(frame, title, &TextInput)` | `modal::input(frame, title, label, &value, hint)` |
| `error_dialog` | `modal::error` |
| `list_state(frame, area, state, detail)` | unchanged name in `style`, now centered via `empty_state` |
| `style::message` | unchanged |
| private `clip_line` | `text::clip_line` |
| `theme::clip` | unchanged (re-export of `text::clip`) |

Use `body_style()` (foreground only) for content inside cards. `base()` now sets
`BRIGHTFG` on `Color::Reset` and is only for top-level rows outside a surface;
using it inside a card would reset the card background.
