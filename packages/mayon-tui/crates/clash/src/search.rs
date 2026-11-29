pub fn redact_log(text: &str) -> String {
    text.split_whitespace()
        .map(|word| {
            if needs_redaction(word) {
                "[链接/凭据已隐藏]"
            } else {
                word
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}
/// Rewrite `text` in place only when the result differs from `redact_log(text)`.
/// Log ingestion is a high-rate path and most payloads are already clean and
/// whitespace-normalized, so this avoids allocating a replacement string per record.
pub fn redact_log_in_place(text: &mut String) {
    if is_whitespace_normalized(text) && !text.split_whitespace().any(needs_redaction) {
        return;
    }
    *text = redact_log(text);
}
fn needs_redaction(word: &str) -> bool {
    word.contains("://")
        || contains_ignore_ascii_case(word, b"token=")
        || contains_ignore_ascii_case(word, b"secret=")
}
fn contains_ignore_ascii_case(haystack: &str, needle: &[u8]) -> bool {
    haystack
        .as_bytes()
        .windows(needle.len())
        .any(|window| window.eq_ignore_ascii_case(needle))
}
// `split_whitespace().join(" ")` is the identity only for single-space-separated
// text without edge or non-space whitespace.
fn is_whitespace_normalized(text: &str) -> bool {
    let mut previous_space = true;
    for ch in text.chars() {
        if ch == ' ' {
            if previous_space {
                return false;
            }
            previous_space = true;
        } else if ch.is_whitespace() {
            return false;
        } else {
            previous_space = false;
        }
    }
    !previous_space
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn logs_redact_credentials() {
        assert_eq!(
            redact_log("load https://example.invalid/?token=x failed"),
            "load [链接/凭据已隐藏] failed"
        );
    }
    #[test]
    fn in_place_redaction_matches_redaction_for_every_shape() {
        for text in [
            "",
            "plain log line",
            "  leading and trailing  ",
            "double  space",
            "tab\tseparated",
            "line\nbreak",
            "load https://example.invalid/?token=x failed",
            "TOKEN=abc ok",
            "keep sEcReT=1",
            "no scheme example.invalid/token=x",
        ] {
            let mut in_place = text.to_string();
            redact_log_in_place(&mut in_place);
            assert_eq!(in_place, redact_log(text), "mismatch for {text:?}");
        }
    }
}
