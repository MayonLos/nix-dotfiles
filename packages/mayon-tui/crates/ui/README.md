# mayon-ui

Shared One Dark design system for Mayon's small Rust TUIs (clash, docker, ports,
serial, keys, tools/voice, bilitui) and the terminal lifecycle they all use.

The visual contract is the TUI section of [docs/visual.md](../../../../docs/visual.md); palette values come from
`aspects/appearance/appearance/onedark.nix` compiled into `theme` tokens by
`build.rs`. No application may hardcode a color, and no second palette exists.

## Design language

The desktop reference is Umbriel + Noctalia: One Dark, low saturation, thin
outlines, whitespace and short blue focus/selection markers. The TUI is
**frameless**: content is laid out as desktop-like sections, not as bordered
boxes with a filled card surface.

### No filled surfaces

Every cell stays on the translucent canvas (`Color::Reset`), so Kitty's `deep`
background at 0.96 opacity shows through the whole window. No widget paints a
background: not the canvas chrome, not a section body, not an overlay, not a
selected row, not an input field. The only colored elements are:

| Use | Token | Shape |
|---|---|---|
| focus outline | `BLUE` | 1px rounded border around the keyboard-focused section, only on pages that switch focus between panels |
| section header rule, shell rules | `SELECTION` | one-cell-thick `─` line |
| selection / focus marker | `BLUE` (focused), `MUTED` (unfocused) | 1-cell `▎` or `▏` |
| text ink | `BRIGHTFG`, `FG`, `MUTED` | glyphs only |
| status semantics | `GREEN`, `YELLOW`, `ORANGE`, `RED`, `CYAN`, `PURPLE` | 1-cell symbol (never a text wall or a fill) |
| navigation | `BLUE` | tab number, tab underline, active key hints |

`DEEP`, `BG` and `SURFACE` remain in the palette as background references for
contrast math and desktop assets; the TUI itself does not paint them. The
surface helpers (`card_surface()`, `field_surface()`, `selection_fill()`) are
gone; there is no "raised surface" step any more.

**Ink**: the keyboard-focused section is the only bright one: `BRIGHTFG`
body/title, with the focused section title additionally bold. Unfocused sections step down to `FG` body/title and `MUTED`
secondary text. `MUTED` is only 4.03:1 on `SURFACE`; because the TUI never
paints `SURFACE`, `MUTED` lands on the `DEEP`-like canvas and stays above the
4.5:1 secondary-text bar. Overlay hints and labels use `FG` regardless.

**Status colors**: strong tokens paint only 1-cell symbols or the current row.
Status words, latency numbers, timeout/error text and traffic figures use
`theme::dim(tone)` = `mix(tone, FG, 0.6)`, which keeps at least 4.5:1 on `DEEP`,
`BG` and `SURFACE` (asserted by a unit test). A timeout reads as a dim red `×`
plus a `MUTED` word, never a red column. Large graphics (charts, usage bars) use
dimmed tones too.

**Spacing**: every section reserves one cell of inset on all four sides, plus
one cell of horizontal padding around its title and body, a title row, a rule
row, and one blank row between sections. The inset is reserved even when the
section is unfocused, so gaining/losing focus never moves content. The shell
header and footer are separated from the body by the same thin rules. Minimum
usable size is 72 × 18; below that `shell()` paints a centered hint.

**Navigation tabs**: active tab uses the desktop workspace style — blue number,
`BRIGHTFG` label underlined in `BLUE`; inactive tabs are `MUTED`. Below `100`
columns the numbers and the right-hand context are dropped so labels stay
readable. The `mayon-tools` launcher strip, which has no numbers (digits belong
to the page), uses the same blue underline as its active marker.

**Selection**: never a full-width fill. In the focused section the selected row
gets the blue `▎` marker in the first column and `BRIGHTFG` + `BOLD` ink
(`selected_row_style(true)`); in an unfocused section it keeps the `MUTED ▎`
marker and normal `FG` body ink. Nothing is painted behind the row, so two
side-by-side lists can never show two filled bands.

**Single-panel pages have no frame.** The blue outline exists to show which of
two panels owns the keyboard, so pages where the whole body is one panel keep
the focused ink (bright title/body, blue `▎` selection marker) but draw no
rectangle at all: use `card_flat` / `card_titled_flat`, or
`DataTable::outline(false)`. Only Clash proxies switches focus between its group
and node lists and therefore uses `card_titled` with its 1px outline.

**Scrollbars**: a one-column glyph strip on the right edge. Only the glyph
foreground is colored: the track is `SELECTION`, the thumb is `BLUE` in the
focused section and `mix(BLUE, SELECTION, 0.55)` in an unfocused one. No track
background is painted.

**Overlays**: `Clear`ed floating rect, no fill, a single 1px rounded outline in
the tone color, the title inline on the top border (`{symbol} {title}`), one cell
of horizontal body padding, and a right-aligned `FG` hint on the last content
row. Dialog height is tight: wrapped body lines + hint + the two border rows;
detail dialogs follow the same rule and only clamp at 22 rows when the body
needs scrolling.
Width is capped at 72 cells. Input fields inside overlays signal focus with a
blue `▏` marker, blue-underlined value ink and the real terminal cursor — never
a filled field.

**Notices**: bottom-right `{symbol} {text}` in tone color for five seconds; the
notice wins over the hint, which is fitted to the remaining space.

## Modules

```
crates/ui/src/
  lib.rs        re-exports, base()/muted()/blue(), terminal()/Refresh
  theme.rs      One Dark tokens + delay_color/bytes/mix/dim
                + theme::clip re-export (no surface helpers)
  text.rs       clip/clip_line/align/width/line_width (grapheme + cell safe)
  shell.rs      Shell/Tab/ShellLayout, shell(), header(), canvas(), too_small()
  widgets.rs    body_style_for, card, card_flat, card_titled, card_titled_flat,
                rule, tabs_line, table_header, row_marker, selected_row_style,
                hint_bar, key_chip, numeric, empty_state, scrollbar, filter_bar,
                DataTable (with TableGeometry and outline(false))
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

### Section and table

The section draws a title row, a full-width rule and a 1px blue outline when
focused; it returns the body rect below the rule. The body stays on the canvas.

```rust
let headers = [("项目 / 容器", Alignment::Left), ("CPU", Alignment::Right)];
let widths = [Constraint::Percentage(60), Constraint::Percentage(20)];
let rows = self.filtered.iter().map(|c| vec![
    Line::raw(format!("{}/{}", c.project, c.name)),
    numeric(format!("{:.1}%", c.cpu)),
]).collect();

let geometry = DataTable::new("容器", &headers, &widths, rows)
    .count(Some(ui::muted(format!("{} 项", len)))) // right end of the title row
    .selected(Some(self.selected))
    .sort(Some((1, false)))
    .focused(true)
    .draw(frame, layout.body);
// geometry.body + geometry.row_at(x, y) drive mouse selection and wheel scroll.
```

For hand-built lists use the primitives; selection is ink plus a marker, never a
row fill:

```rust
let inner = card(frame, area, "分组速查 · 8 项", focused);
for (index, row) in visible.iter().enumerate() {
    let selected = index == app.selected;
    let style = if selected {
        body_style_for(focused).patch(selected_row_style(focused))
    } else {
        body_style_for(focused)
    };
    frame.render_widget(Paragraph::new(Line::from(vec![
        row_marker(selected, focused), // blue ▎ when focused, muted ▎ otherwise
        Span::raw(chord),
        Span::styled(description, style),
    ])), row_rect);
}
frame.render_widget(Paragraph::new("内容").style(body_style_for(focused)), inner);
```

### Overlays

```rust
ui::modal::help(frame, HELP_PAGE);                       // tone Action, tight height
ui::modal::confirm(frame, "确认操作", "将停止容器 mayon/web。");
ui::modal::error(frame, "操作失败", &error);
let max_scroll = ui::modal::scroll_dialog(
    frame, "详情", &detail, ui::Tone::Action, app.scroll, "j/k 滚动  Esc 返回",
);
app.scroll = app.scroll.min(max_scroll);
ui::modal::input(frame, "导入订阅", "名称", &app.name, "Enter 确认  Esc 取消");

// Custom mixed-content dialog: centered floating rect + outline + own content.
let rect = ui::modal::centered(frame.area(), 72, 13);
let inner = ui::modal::panel(frame, rect, "导入订阅", ui::Tone::Action);
ui::modal::field(frame, Rect::new(inner.x, inner.y + 1, inner.width, 1),
                 "URL", true, &app.url);
```

### Container that composes shells (`mayon-tools`)

```rust
shell::canvas(frame, frame.area());                    // translucent canvas once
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
  `BG`/black. Nothing paints any background at all.
- **Underlined active tab** mirrors the Umbriel/Noctalia workspace indicator;
  numbers stay blue, labels bright.
- **Blue `▎` marker** is the same short selection affordance used by
  Thunar/Noctalia lists; a selected row is never filled.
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
`too_small`, focused/unfocused section geometry and the blue outline vs. no
outline, the title row + rule + muted right-aligned count, "no cell paints a
background" for sections, tables and overlays, marker + bold selection without a
fill, dimmed-tone contrast on the palette background references, `mix` endpoint
behavior, `hint_bar` truncation and key colors, centered `empty_state`, tight
dialog height (`body + hint + 2`), modal width/height clamping, underline/marker
input focus, the Reset canvas first cell, and CJK/emoji clipping without torn
glyphs. Snapshot-style checks run on Ratatui's `TestBackend`; inspect real Kitty
at wide and ~90-column sizes in a private headless Kitty session (see
[docs/operations.md](../../../../docs/operations.md#隔离视觉验证)).

## Migration map (removed helpers)

`input`, `search`, `style::{Tone, Notice, ListState}`, `theme::*`, `base`,
`muted`, `blue`, `terminal` and `Refresh` keep their names and semantics.
Structural helpers were replaced by the shell/widget/modal API:

| Removed | Replacement |
|---|---|
| `block(title, focused)` | `widgets::card(frame, area, title, focused)` (returns the body rect below the title/rule) |
| `marker(selected)` | `widgets::row_marker(selected, focused)` (`▎`, blue when focused, muted otherwise) |
| `tabs_line(&[&str], page)` | `widgets::tabs_line(&[Tab], active)`; `shell()` draws its own |
| `chrome` / `chrome_in` | `shell::shell(frame, area, &Shell { .. })` |
| `footer(frame, area, hint, message)` | `Shell::hint` + `Shell::notice`; `shell()` renders both |
| `status(frame, area, text)` | shell title/context, or `Paragraph` with `body_style_for(focused)` |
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
| `theme::card_surface()` / `field_surface()` / `selection_fill()` | deleted; sections, fields, overlays and rows are unfilled canvas |

Use `body_style_for(focused)` (foreground only) for content inside sections:
`BRIGHTFG` in the focused section, `FG` elsewhere. `body_style()` stays
`BRIGHTFG` for overlay content and isolated top-level rows. `base()` sets
`BRIGHTFG` on `Color::Reset` and is only for rows outside a section. Apply
`selected_row_style(focused)` with `Style::patch` (or buffer `set_style`) to the
selected row so its ink is bright bold; it intentionally has no background.
