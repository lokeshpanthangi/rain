//! A small Server-Sent Events parser, shared by both wire formats.
//!
//! Feed it bytes as they arrive with [`SseParser::push`]; it returns every
//! event completed so far. Handles `\n`, `\r\n` and `\r` line ends, split
//! UTF-8, multi-line `data:` and `:` comments, per the WHATWG spec.

use crate::error::LlmError;
use crate::types::Delta;

/// Turns each SSE event of one wire format into reply pieces. Returning
/// [`Delta::Finished`] means the reply is complete.
pub trait EventDecoder: Send {
    fn decode(&mut self, event: SseEvent) -> Result<Vec<Delta>, LlmError>;
}

/// One event from the stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SseEvent {
    /// The `event:` field, if the server sent one.
    pub event: Option<String>,
    /// The `data:` lines, joined with `\n`.
    pub data: String,
}

/// Turns a byte stream into [`SseEvent`]s.
#[derive(Debug, Default)]
pub struct SseParser {
    buf: Vec<u8>,
    event: Option<String>,
    data: Option<String>,
    /// The last byte seen was `\r`, so a following `\n` is part of that line end.
    after_cr: bool,
}

impl SseParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add bytes and return the events they completed.
    pub fn push(&mut self, chunk: &[u8]) -> Vec<SseEvent> {
        let mut out = Vec::new();
        for &byte in chunk {
            if self.after_cr {
                self.after_cr = false;
                if byte == b'\n' {
                    continue;
                }
            }
            match byte {
                b'\n' => self.end_line(&mut out),
                b'\r' => {
                    self.after_cr = true;
                    self.end_line(&mut out);
                }
                _ => self.buf.push(byte),
            }
        }
        out
    }

    /// Whether a half-received event is waiting for its blank line. Used to
    /// tell a stream that was cut off from one that ended cleanly.
    pub fn has_partial(&self) -> bool {
        !self.buf.is_empty() || self.data.is_some()
    }

    fn end_line(&mut self, out: &mut Vec<SseEvent>) {
        let line = String::from_utf8_lossy(&self.buf).into_owned();
        self.buf.clear();
        if line.is_empty() {
            // Blank line: dispatch. An event with no data is dropped.
            let event = self.event.take();
            if let Some(data) = self.data.take() {
                out.push(SseEvent { event, data });
            }
            return;
        }
        if line.starts_with(':') {
            return;
        }
        let (field, value) = match line.split_once(':') {
            Some((field, value)) => (field, value.strip_prefix(' ').unwrap_or(value)),
            None => (line.as_str(), ""),
        };
        match field {
            "event" => self.event = Some(value.to_owned()),
            "data" => match &mut self.data {
                Some(data) => {
                    data.push('\n');
                    data.push_str(value);
                }
                None => self.data = Some(value.to_owned()),
            },
            // `id` and `retry` matter only for reconnecting, which we don't do.
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(input: &[&[u8]]) -> Vec<SseEvent> {
        let mut parser = SseParser::new();
        input.iter().flat_map(|chunk| parser.push(chunk)).collect()
    }

    #[test]
    fn parses_named_events() {
        let events = all(&[b"event: ping\ndata: {}\n\nevent: x\ndata: 1\n\n"]);
        assert_eq!(
            events,
            vec![
                SseEvent {
                    event: Some("ping".into()),
                    data: "{}".into()
                },
                SseEvent {
                    event: Some("x".into()),
                    data: "1".into()
                },
            ]
        );
    }

    #[test]
    fn handles_chunks_split_anywhere_and_crlf() {
        let text = "data: h\u{e9}llo\r\ndata: two\r\n\r\n: comment\r\ndata:[DONE]\r\n\r\n";
        let bytes = text.as_bytes();
        for split in 1..bytes.len() {
            let events = all(&[&bytes[..split], &bytes[split..]]);
            assert_eq!(events.len(), 2, "split at {split}");
            assert_eq!(events[0].data, "h\u{e9}llo\ntwo");
            assert_eq!(events[0].event, None);
            assert_eq!(events[1].data, "[DONE]");
        }
    }

    #[test]
    fn notices_a_half_received_event() {
        let mut parser = SseParser::new();
        assert!(parser.push(b"data: {\"a\"").is_empty());
        assert!(parser.has_partial());
        assert_eq!(parser.push(b":1}\n\n").len(), 1);
        assert!(!parser.has_partial());
    }
}
