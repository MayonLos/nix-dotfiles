//! Incremental Server-Sent-Events parser.
//!
//! `llama-server` streams `data: {json}\n\n` frames, but the network layer only
//! promises arbitrary byte chunks: a chunk may end mid-line, mid-UTF-8 or in the
//! middle of a multi-line event. This parser buffers bytes, decodes only complete
//! lines, and emits one payload string per blank-line-terminated event. Comment
//! lines and non-`data` fields are ignored; multi-line `data:` fields are joined
//! with `\n` as the SSE specification requires.

use std::fmt;

/// A malformed SSE stream (invalid UTF-8 in a complete line).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SseError {
    pub detail: String,
}

impl fmt::Display for SseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "SSE 流解析失败：{}", self.detail)
    }
}

impl std::error::Error for SseError {}

impl SseError {
    fn invalid_utf8(error: std::str::Utf8Error) -> Self {
        Self {
            detail: format!("响应行不是合法 UTF-8：{error}"),
        }
    }
}

/// Streaming SSE decoder. Feed chunks with [`SseParser::push`]; complete event
/// payloads are appended to the caller's vector so the hot path allocates only
/// for complete frames.
#[derive(Debug, Default)]
pub struct SseParser {
    buffer: Vec<u8>,
    data: String,
}

impl SseParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed one network chunk. Returns `Ok(())` when the bytes were buffered or
    /// parsed; `Err` only when a complete line is not valid UTF-8.
    pub fn push(&mut self, bytes: &[u8], events: &mut Vec<String>) -> Result<(), SseError> {
        self.buffer.extend_from_slice(bytes);
        while let Some(index) = self.buffer.iter().position(|byte| *byte == b'\n') {
            let mut line = self.buffer.split_off(index + 1);
            std::mem::swap(&mut line, &mut self.buffer);
            // `line` now holds the consumed bytes including '\n'; the remainder
            // stayed in `self.buffer`.
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            let text = std::str::from_utf8(&line).map_err(SseError::invalid_utf8)?;
            self.line(text, events);
        }
        Ok(())
    }

    /// Flush a trailing event that arrived without the terminating blank line
    /// (some servers close the response right after the last `data:` row).
    pub fn finish(&mut self, events: &mut Vec<String>) -> Result<(), SseError> {
        if !self.buffer.is_empty() {
            let line = std::mem::take(&mut self.buffer);
            let text = std::str::from_utf8(&line).map_err(SseError::invalid_utf8)?;
            self.line(text.trim_end_matches('\r'), events);
        }
        self.dispatch(events);
        Ok(())
    }

    fn line(&mut self, line: &str, events: &mut Vec<String>) {
        if line.is_empty() {
            self.dispatch(events);
            return;
        }
        if line.starts_with(':') {
            return;
        }
        let (field, value) = match line.split_once(':') {
            Some((field, value)) => (field, value.strip_prefix(' ').unwrap_or(value)),
            None => (line, ""),
        };
        if field != "data" {
            return;
        }
        if !self.data.is_empty() {
            self.data.push('\n');
        }
        self.data.push_str(value);
    }

    fn dispatch(&mut self, events: &mut Vec<String>) {
        if self.data.is_empty() {
            return;
        }
        events.push(std::mem::take(&mut self.data));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_chunks(chunks: &[&[u8]]) -> Vec<String> {
        let mut parser = SseParser::new();
        let mut events = Vec::new();
        for chunk in chunks {
            parser.push(chunk, &mut events).expect("valid utf-8");
        }
        parser.finish(&mut events).expect("valid utf-8");
        events
    }

    #[test]
    fn parses_one_event_per_blank_line() {
        let events = parse_chunks(&[b"data: {\"a\":1}\n\ndata: {\"b\":2}\n\n"]);
        assert_eq!(events, ["{\"a\":1}", "{\"b\":2}"]);
    }

    #[test]
    fn chunk_boundaries_inside_lines_and_utf8_are_safe() {
        let payload = "data: 你好\n\n".as_bytes();
        for split in 0..payload.len() {
            let (first, second) = payload.split_at(split);
            let events = parse_chunks(&[first, second]);
            assert_eq!(events, ["你好"], "split at byte {split}");
        }
    }

    #[test]
    fn crlf_lines_ignore_comments_and_other_fields() {
        let events = parse_chunks(&[
            b": keep-alive\r\n",
            b"id: 7\r\n",
            b"event: message\r\n",
            b"data: first\r\n",
            b"data: second\r\n",
            b"\r\n",
        ]);
        assert_eq!(events, ["first\nsecond"]);
    }

    #[test]
    fn data_without_space_and_empty_values_are_preserved() {
        let events = parse_chunks(&[b"data:{\"x\":1}\n\ndata:\n\n"]);
        assert_eq!(events, ["{\"x\":1}"]);
    }

    #[test]
    fn finish_flushes_a_trailing_event_without_blank_line() {
        let mut parser = SseParser::new();
        let mut events = Vec::new();
        parser
            .push(b"data: {\"last\":true}\n", &mut events)
            .unwrap();
        parser.finish(&mut events).unwrap();
        assert_eq!(events, ["{\"last\":true}"]);
    }

    #[test]
    fn done_marker_is_passed_through_verbatim() {
        let events = parse_chunks(&[b"data: [DONE]\n\n"]);
        assert_eq!(events, ["[DONE]"]);
    }

    #[test]
    fn invalid_utf8_in_a_complete_line_is_an_error() {
        let mut parser = SseParser::new();
        let mut events = Vec::new();
        let error = parser.push(b"data: \xff\n\n", &mut events).unwrap_err();
        assert!(error.to_string().contains("UTF-8"));
        assert!(events.is_empty());
    }

    #[test]
    fn multiple_events_inside_a_single_chunk_are_split() {
        let events = parse_chunks(&[b"data: a\n\ndata: b\n\ndata: c\n\n"]);
        assert_eq!(events, ["a", "b", "c"]);
    }
}
