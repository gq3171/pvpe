use serde::Serialize;
use serde::de::DeserializeOwned;
use std::io::{ErrorKind, Read, Write};

const MAX_MESSAGE_SIZE: usize = 1_000_000;

/// Result of polling a framed stream without assuming that one socket read
/// contains a complete frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadStatus<T> {
    Message(T),
    Pending,
    Closed,
}

/// Incremental decoder for `u32 LE length + UTF-8 JSON` frames.
///
/// TCP is a byte stream: a timeout may happen after only part of a header or
/// body has arrived. Keeping the partial bytes here prevents the next poll from
/// treating the remainder as a new frame.
#[derive(Debug, Default)]
pub struct FrameReader {
    buffer: Vec<u8>,
}

impl FrameReader {
    pub fn poll<T: DeserializeOwned, R: Read>(
        &mut self,
        reader: &mut R,
    ) -> std::io::Result<ReadStatus<T>> {
        loop {
            if self.buffer.len() >= 4 {
                let len =
                    u32::from_le_bytes(self.buffer[..4].try_into().expect("four bytes")) as usize;
                if len > MAX_MESSAGE_SIZE {
                    self.buffer.clear();
                    return Err(std::io::Error::new(
                        ErrorKind::InvalidData,
                        "message too large",
                    ));
                }
                let frame_len = 4 + len;
                if self.buffer.len() >= frame_len {
                    let payload = self.buffer[4..frame_len].to_vec();
                    self.buffer.drain(..frame_len);
                    let msg = serde_json::from_slice(&payload)
                        .map_err(|e| std::io::Error::new(ErrorKind::InvalidData, e))?;
                    return Ok(ReadStatus::Message(msg));
                }
            }

            let mut chunk = [0_u8; 8192];
            match reader.read(&mut chunk) {
                Ok(0) if self.buffer.is_empty() => return Ok(ReadStatus::Closed),
                Ok(0) => {
                    self.buffer.clear();
                    return Err(std::io::Error::new(
                        ErrorKind::UnexpectedEof,
                        "connection closed in the middle of a frame",
                    ));
                }
                Ok(n) => self.buffer.extend_from_slice(&chunk[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    return Ok(ReadStatus::Pending);
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }
    }
}

/// Write one length-prefixed JSON message (u32 LE length + UTF-8 JSON).
pub fn write_msg<T: Serialize, W: Write>(writer: &mut W, msg: &T) -> std::io::Result<()> {
    let bytes =
        serde_json::to_vec(msg).map_err(|e| std::io::Error::new(ErrorKind::InvalidData, e))?;
    if bytes.len() > MAX_MESSAGE_SIZE {
        return Err(std::io::Error::new(
            ErrorKind::InvalidInput,
            "message too large",
        ));
    }
    let len = bytes.len() as u32;
    writer.write_all(&len.to_le_bytes())?;
    writer.write_all(&bytes)?;
    writer.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    struct FragmentedReader {
        bytes: VecDeque<u8>,
        reads: usize,
    }

    impl Read for FragmentedReader {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.reads += 1;
            if self.reads.is_multiple_of(2) {
                return Err(std::io::Error::new(
                    ErrorKind::TimedOut,
                    "simulated timeout",
                ));
            }
            let n = buf.len().min(2).min(self.bytes.len());
            for slot in &mut buf[..n] {
                *slot = self.bytes.pop_front().expect("available byte");
            }
            Ok(n)
        }
    }

    #[test]
    fn preserves_partial_frames_across_timeouts() {
        let mut wire = Vec::new();
        write_msg(&mut wire, &"first".to_string()).unwrap();
        write_msg(&mut wire, &"second".to_string()).unwrap();
        let mut input = FragmentedReader {
            bytes: wire.into(),
            reads: 0,
        };
        let mut decoder = FrameReader::default();

        let mut messages = Vec::new();
        while messages.len() < 2 {
            match decoder.poll::<String, _>(&mut input).unwrap() {
                ReadStatus::Message(msg) => messages.push(msg),
                ReadStatus::Pending => {}
                ReadStatus::Closed => panic!("closed before both messages were decoded"),
            }
        }
        assert_eq!(messages, ["first", "second"]);
    }
}
