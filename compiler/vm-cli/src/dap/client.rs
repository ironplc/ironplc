//! The connection to the debugger's client: the requests it sends, and the
//! responses and events it gets.

use std::io::{self, BufRead, Write};

use serde::Serialize;
use serde_json::Value;

use super::framing;
use super::types::{Event, Request, Response};

/// The DAP `message` returned for any request that is illegal in the current
/// phase or not supported by this server slice.
pub(super) const REQUEST_NOT_APPLICABLE: &str = "requestNotApplicable";

/// Reads requests from the client and writes numbered messages to it.
pub struct Client<R, W> {
    reader: R,
    writer: W,
    /// The sequence number of the next message to the client.
    next_seq: i64,
}

impl<R: BufRead, W: Write> Client<R, W> {
    pub fn new(reader: R, writer: W) -> Self {
        Client {
            reader,
            writer,
            next_seq: 1,
        }
    }

    /// The next request, or `None` when the stream ended between two messages
    /// because the client went away.
    ///
    /// A frame that does not parse as a request carries no seq to answer, so
    /// it is skipped rather than crash the session.
    pub fn next_request(&mut self) -> io::Result<Option<Request>> {
        while let Some(body) = framing::read_message(&mut self.reader)? {
            if let Ok(request) = serde_json::from_slice(&body) {
                return Ok(Some(request));
            }
        }
        Ok(None)
    }

    /// Answers `request`, with a `body` for one that returns data.
    pub fn success(&mut self, request: &Request, body: Option<Value>) -> io::Result<()> {
        let response = Response::success(self.take_seq(), request, body);
        self.send(&response)
    }

    /// Answers that `request` failed, with a short `message` to say why.
    pub fn error(&mut self, request: &Request, message: impl Into<String>) -> io::Result<()> {
        let response = Response::error(self.take_seq(), request, message);
        self.send(&response)
    }

    /// Answers that `request` is illegal in the current phase, or one the
    /// server does not know or implement.
    pub fn not_applicable(&mut self, request: &Request) -> io::Result<()> {
        self.error(request, REQUEST_NOT_APPLICABLE)
    }

    /// Sends the event named `event`.
    pub fn event(&mut self, event: &'static str, body: Option<Value>) -> io::Result<()> {
        let event = Event::new(self.take_seq(), event, body);
        self.send(&event)
    }

    /// Returns the current outgoing sequence number and advances the counter.
    fn take_seq(&mut self) -> i64 {
        let current = self.next_seq;
        self.next_seq += 1;
        current
    }

    /// Serializes a DAP message and writes it with Content-Length framing.
    fn send<T: Serialize>(&mut self, message: &T) -> io::Result<()> {
        let body = serde_json::to_vec(message)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        framing::write_message(&mut self.writer, &body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_request_when_frame_is_not_a_request_then_skips_it() {
        let mut input = Vec::new();
        for body in ["not json", "{}", r#"{"seq": 7, "command": "threads"}"#] {
            framing::write_message(&mut input, body.as_bytes()).unwrap();
        }
        let mut client = Client::new(input.as_slice(), Vec::new());

        assert_eq!(client.next_request().unwrap().unwrap().seq, 7);
        assert!(client.next_request().unwrap().is_none());
    }

    #[test]
    fn client_when_messages_sent_then_numbers_them_from_one() {
        let request = Request {
            seq: 7,
            command: "threads".to_string(),
            arguments: None,
        };
        let mut output = Vec::new();
        let mut client = Client::new(io::empty(), &mut output);
        client.success(&request, None).unwrap();
        client.event("stopped", None).unwrap();
        client.not_applicable(&request).unwrap();

        let mut messages = output.as_slice();
        for seq in 1..=3 {
            let body = framing::read_message(&mut messages).unwrap().unwrap();
            let message: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(message["seq"], seq);
        }
    }
}
