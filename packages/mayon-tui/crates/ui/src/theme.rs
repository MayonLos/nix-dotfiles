//! One Dark palette tokens and byte/latency formatting.
//!
//! `build.rs` reads the palette from Nix (`MAYON_TUI_PALETTE`) or from the
//! repository's `aspects/appearance/appearance/onedark.nix` for plain Cargo
//! builds, then writes the `Color::Rgb` constants into Cargo's OUT_DIR. There is
//! no second embedded scheme and no runtime configuration.
//!
//! Application code must use these tokens instead of literal colors. The
//! hierarchy is `DEEP` (card surface, input fields), `BG` (raised surface kept
//! for contrast tests and dialogs that need a stronger step) and `SURFACE`
//! (overlays above cards); `SELECTION` is the low-saturation fill and `BLUE` is
//! reserved for focus, short markers and navigation.
//!
//! Saturation helpers: [`dim`] quietens semantic tones for text while keeping
//! WCAG contrast, [`mix`] blends arbitrary tokens and [`selection_fill`] is the
//! focused-row fill. A tone that is painted as a large block must go through
//! [`mix`] toward `DEEP`; text must go through [`dim`] so it never drops below
//! 4.5:1 on the surfaces it can land on.

use ratatui::style::Color;
include!(concat!(env!("OUT_DIR"), "/palette.rs"));

pub use crate::text::clip;

/// Latency threshold color: green under 250 ms, blue under 400 ms, yellow under
/// 10 s and red for timeouts or errors.
///
/// This is the raw threshold token. Applications that paint latency values as
/// text should pass the result through [`dim`] and reserve the strong token for
/// a small symbol, otherwise a list of timeouts turns into a red text wall.
pub fn delay_color(delay: Option<u64>) -> Color {
    match delay {
        Some(1..=249) => GREEN,
        Some(250..=399) => BLUE,
        Some(400..=9999) => YELLOW,
        _ => RED,
    }
}

/// Linear blend of two RGB tokens; `ratio` is the weight of `b`
/// (0.0 returns `a`, 1.0 returns `b`).
///
/// Non-RGB colors (`Reset`, indexed ANSI colors) cannot be blended, so the
/// nearer endpoint is returned unchanged. Blending happens in sRGB space, which
/// is good enough for quieting a token; do not use this for perceptual color
/// work.
pub fn mix(a: Color, b: Color, ratio: f32) -> Color {
    let (Color::Rgb(ar, ag, ab), Color::Rgb(br, bg, bb)) = (a, b) else {
        return if ratio < 0.5 { a } else { b };
    };
    let ratio = ratio.clamp(0.0, 1.0);
    let channel = |a: u8, b: u8| -> u8 {
        (f32::from(a) * (1.0 - ratio) + f32::from(b) * ratio).round() as u8
    };
    Color::Rgb(channel(ar, br), channel(ag, bg), channel(ab, bb))
}

/// Text-safe desaturation of a semantic tone: the tone mixed toward `FG`.
///
/// This is the only supported way to quiet a *text* color. Mixing a tone
/// toward the background instead drops red to ~2.5:1 and turns status text
/// unreadable; [`dim`] keeps at least 4.5:1 on `DEEP`, `BG`, `SURFACE` and the
/// focused [`selection_fill`] (the test module asserts this). Use the strong
/// token for 1-cell symbols and the dimmed token for the word or number next to
/// it, so color stays a hint instead of a wall of saturated text.
pub fn dim(color: Color) -> Color {
    mix(color, FG, 0.6)
}

/// Surface of a content card. One small step above `DEEP` so the card stays an
/// opaque surface (text never sits on the translucent canvas) while remaining
/// close enough to the canvas that the panel does not read as a grey board.
/// `DEEP` itself equals Kitty's default background, so painting it would make
/// the card interior indistinguishable *and* keep the cell translucent.
pub fn card_surface() -> Color {
    mix(BG, DEEP, 0.4)
}

/// Inset surface of a text input or inline filter field. Slightly darker than
/// `DEEP`, so it reads as a well inside a `SURFACE` overlay and stays opaque:
/// `DEEP` itself equals Kitty's default background and would become a
/// translucent hole in the overlay when the terminal composites it.
pub fn field_surface() -> Color {
    mix(DEEP, BLACK, 0.35)
}

/// Fill of a selected row in the focused panel: `SELECTION` mixed one step
/// toward `DEEP` so the row reads as a quiet band rather than a raised block.
/// Unfocused panels get no fill at all; their `▎` marker alone shows the
/// selection so two side-by-side panels never compete for attention.
pub fn selection_fill() -> Color {
    mix(SELECTION, card_surface(), 0.3)
}

/// Human readable binary byte count with one decimal place.
pub fn bytes(value: u64) -> String {
    let mut size = value as f64;
    let mut unit = "B";
    for next in ["KiB", "MiB", "GiB", "TiB"] {
        if size < 1024.0 {
            break;
        }
        size /= 1024.0;
        unit = next;
    }
    format!("{size:.1} {unit}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latency_boundaries() {
        assert_eq!(delay_color(Some(249)), GREEN);
        assert_eq!(delay_color(Some(250)), BLUE);
        assert_eq!(delay_color(Some(399)), BLUE);
        assert_eq!(delay_color(Some(400)), YELLOW);
        assert_eq!(delay_color(Some(9999)), YELLOW);
        assert_eq!(delay_color(Some(10000)), RED);
        assert_eq!(delay_color(None), RED);
        assert_eq!(delay_color(Some(0)), RED);
    }

    #[test]
    fn bytes_round_to_binary_units() {
        assert_eq!(bytes(512), "512.0 B");
        assert_eq!(bytes(1536), "1.5 KiB");
        assert_eq!(bytes(5 * 1024 * 1024), "5.0 MiB");
    }

    #[test]
    fn palette_keeps_surface_hierarchy_distinct() {
        // The overlay/card/canvas hierarchy only works if the three surfaces are
        // different colors; a palette edit that collapses them would silently
        // flatten every panel.
        assert_ne!(DEEP, BG);
        assert_ne!(BG, SURFACE);
        assert_ne!(SURFACE, SELECTION);
        assert_ne!(BLUE, SELECTION);
    }

    #[test]
    fn mix_blends_endpoints_and_midpoint() {
        assert_eq!(mix(DEEP, FG, 0.0), DEEP);
        assert_eq!(mix(DEEP, FG, 1.0), FG);
        assert_eq!(mix(BLACK, BLACK, 0.5), BLACK);
        // Non-RGB endpoints fall back to the nearer token instead of panicking.
        assert_eq!(mix(Color::Reset, DEEP, 0.2), Color::Reset);
        assert_eq!(mix(DEEP, Color::Reset, 0.9), Color::Reset);
    }

    fn luminance(color: Color) -> f32 {
        let Color::Rgb(r, g, b) = color else {
            panic!("expected an RGB token, got {color:?}");
        };
        let channel = |value: u8| {
            let value = f32::from(value) / 255.0;
            if value <= 0.039_28 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
    }

    fn contrast(a: Color, b: Color) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn dimmed_tones_stay_readable_on_every_surface() {
        // Semantic words and numbers are allowed to be quiet, never illegible:
        // `docs/visual.md` requires 4.5:1 for secondary text and the focused
        // selection fill is the darkest surface a dimmed tone can sit on.
        let surfaces = [DEEP, card_surface(), BG, SURFACE, selection_fill()];
        for tone in [GREEN, BLUE, YELLOW, RED, CYAN, PURPLE, ORANGE] {
            let quiet = dim(tone);
            assert_ne!(quiet, tone, "dim must actually quiet the tone");
            for surface in surfaces {
                let ratio = contrast(quiet, surface);
                assert!(
                    ratio >= 4.5,
                    "dim({tone:?}) on {surface:?} is only {ratio:.2}:1"
                );
            }
        }
    }

    #[test]
    fn card_surface_is_an_opaque_near_canvas_step() {
        // The card keeps a visible (and opaque) surface, but only one small step
        // above the canvas; the old `BG` card was 1.09:1 and read as a board.
        let step = contrast(card_surface(), Color::Rgb(0x17, 0x1a, 0x1f));
        assert!((1.02..1.07).contains(&step), "card step is {step:.2}:1");
        assert_ne!(card_surface(), DEEP);
    }

    #[test]
    fn selection_fill_is_a_quiet_step_above_the_card_surface() {
        // Focused rows stay visible as a band, but must not become the bright
        // `SELECTION` block that made cards look like raised panels.
        assert_ne!(selection_fill(), DEEP);
        assert_ne!(selection_fill(), SELECTION);
        let step = contrast(selection_fill(), card_surface());
        assert!(
            (1.15..1.45).contains(&step),
            "selection step is {step:.2}:1"
        );
    }
}
