//! The answer to wearing an outfit: one JSON [`Event`] per line, in chunks
//! that cut it anywhere.

use dfl_types::wear::Event;
use server_fns::FnError;

/// Puts chunks back into the lines they were cut from.
#[derive(Debug, Default)]
pub struct Lines {
    /// What came after the last complete line.
    buffer: Vec<u8>,
}

impl Lines {
    /// Takes the next chunk; gives the events of every line it completes.
    ///
    /// # Errors
    /// [`FnError::Cut`] for a line that is no event: the answer cannot be
    /// trusted from there on.
    pub fn feed(&mut self, chunk: &[u8]) -> Result<Vec<Event>, FnError> {
        self.buffer.extend_from_slice(chunk);
        let mut events = Vec::new();
        while let Some(end) = self.buffer.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = self.buffer.drain(..=end).collect();
            events.push(serde_json::from_slice(&line).map_err(|_| FnError::Cut)?);
        }
        Ok(events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dfl_types::wear::Status;

    fn answer() -> (Vec<u8>, Vec<Event>) {
        let events = vec![
            Event::Plan { slots: Vec::new() },
            Event::End {
                status: Status::Done,
            },
        ];
        let text = events
            .iter()
            .map(|event| serde_json::to_string(event).expect("event") + "\n")
            .collect::<String>();
        (text.into_bytes(), events)
    }

    #[test]
    fn chunks_cut_anywhere_give_the_same_events() {
        let (bytes, events) = answer();
        for cut in 0..=bytes.len() {
            let mut lines = Lines::default();
            let mut found = lines.feed(&bytes[..cut]).expect("first half");
            found.extend(lines.feed(&bytes[cut..]).expect("second half"));
            assert_eq!(found, events, "cut at {cut}");
        }
        let mut lines = Lines::default();
        let mut found = Vec::new();
        for byte in &bytes {
            found.extend(lines.feed(&[*byte]).expect("one byte"));
        }
        assert_eq!(found, events);
    }

    #[test]
    fn a_line_that_is_no_event_cuts_the_answer() {
        assert_eq!(Lines::default().feed(b"{\"event\":\n"), Err(FnError::Cut));
        assert_eq!(Lines::default().feed(b"not json\n"), Err(FnError::Cut));
    }

    #[test]
    fn half_a_line_waits_for_its_end() {
        let mut lines = Lines::default();
        assert_eq!(lines.feed(b"{\"event\":\"end\",").as_deref(), Ok(&[][..]));
    }
}
