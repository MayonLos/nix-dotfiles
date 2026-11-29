//! One Dark palette tokens and byte/latency formatting.
//!
//! `build.rs` reads the palette from Nix (`MAYON_TUI_PALETTE`) or from the
//! repository's `aspects/appearance/appearance/onedark.nix` for plain Cargo
//! builds, then writes the `Color::Rgb` constants into Cargo's OUT_DIR. There is
//! no second embedded scheme and no runtime configuration.
//!
//! Application code must use these tokens instead of literal colors. The
//! hierarchy is `DEEP` (terminal surface, overlay fields), `BG` (cards), then
//! `SURFACE` (overlays above cards); `SELECTION` is the low-saturation fill and
//! `BLUE` is reserved for focus, short markers and navigation.

use ratatui::style::Color;
include!(concat!(env!("OUT_DIR"), "/palette.rs"));

pub use crate::text::clip;

/// Latency threshold color: green under 250 ms, blue under 400 ms, yellow under
/// 10 s and red for timeouts or errors.
pub fn delay_color(delay: Option<u64>) -> Color {
    match delay {
        Some(1..=249) => GREEN,
        Some(250..=399) => BLUE,
        Some(400..=9999) => YELLOW,
        _ => RED,
    }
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
}
