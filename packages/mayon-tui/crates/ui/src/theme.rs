//! One Dark palette tokens and byte/latency formatting.
//!
//! `build.rs` reads the palette from Nix (`MAYON_TUI_PALETTE`) or from the
//! repository's `aspects/appearance/appearance/onedark.nix` for plain Cargo
//! builds, then writes the `Color::Rgb` constants into Cargo's OUT_DIR. There is
//! no second embedded scheme and no runtime configuration.
//!
//! Application code must use these tokens instead of literal colors. The canvas
//! is always `Color::Reset`, so no token is used as a filled surface: `DEEP`,
//! `BG` and `SURFACE` stay in the palette as background references for contrast
//! math and for desktop assets, while the TUI paints only text ink, thin
//! outlines (`BLUE`), separators (`SELECTION`) and 1-cell symbols.
//!
//! Saturation helpers: [`dim`] quietens semantic tones for text while keeping
//! WCAG contrast, [`mix`] blends arbitrary tokens and is used for quiet glyph
//! colors (scrollbar thumb). Text must go through [`dim`] so it never drops
//! below 4.5:1 on the backgrounds it can land on.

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
/// unreadable; [`dim`] keeps at least 4.5:1 on `DEEP`, `BG` and `SURFACE` (the
/// test module asserts this). Use the strong token for 1-cell symbols and the
/// dimmed token for the word or number next to it, so color stays a hint
/// instead of a wall of saturated text.
pub fn dim(color: Color) -> Color {
    mix(color, FG, 0.6)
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
    fn palette_keeps_background_and_accent_tokens_distinct() {
        // The palette roles stay distinguishable even though the TUI does not
        // paint filled surfaces: desktop assets and contrast math rely on the
        // hierarchy, so a palette edit that collapses roles should fail here.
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
    fn dimmed_tones_stay_readable_on_background_references() {
        // Semantic words and numbers are allowed to be quiet, never illegible:
        // `docs/visual.md` requires 4.5:1 for secondary text. Although the TUI
        // no longer paints these as surfaces, they remain the palette's
        // background references and the guarantee must hold on each of them.
        let surfaces = [DEEP, BG, SURFACE];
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
}
