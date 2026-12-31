//! Media-buffer upload driver (ARCH §10.5): the FTCD→FTFD+chunks→FTDC
//! handshake from upstream `DataTransferUploadBuffer`, minus the
//! lock/queue layer (session-level slice) and RLE *encoding* (callers
//! pass already-encoded data, as upstream's `UploadBufferInfo` allows).
//! Chunk shortening avoids splitting an RLE block header
//! (`0xFEFEFEFEFEFEFEFE`) across chunk boundaries, per upstream rules.

use protokit::{Error, Result};

use crate::commands::{
    deserialize_data_transfer_upload_continue, serialize_data_transfer_data, serialize_data_transfer_file_description,
    serialize_data_transfer_upload_request,
};

/// FTSD init for uploading a still (upstream still-upload parameters:
/// store 0 = stills pool, mode 1).
pub fn still_upload_init(transfer_id: u16, still_index: u16, raw_len: u32) -> RawCommand {
    serialize_data_transfer_upload_request(transfer_id, 0, still_index, raw_len, 1)
}
use crate::frame::RawCommand;
use crate::session::DatagramTransport;

const MIN_CHUNK_SIZE: u16 = 24;
const RLE_HEADER: u64 = 0xFEFE_FEFE_FEFE_FEFE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UploadState {
    Ready,
    Transferring,
    Finished,
}

pub struct UploadDriver {
    data: Vec<u8>,
    name: String,
    description: String,
    hash: [u8; 16],
    bytes_sent: usize,
    state: UploadState,
}

impl UploadDriver {
    /// `hash` is the 16-byte file digest (upstream: MD5 of encoded data).
    pub fn new(data: Vec<u8>, name: &str, description: &str, hash: [u8; 16]) -> Self {
        Self { data, name: name.to_string(), description: description.to_string(), hash, bytes_sent: 0, state: UploadState::Ready }
    }

    pub fn state(&self) -> UploadState {
        self.state
    }
    pub fn bytes_sent(&self) -> usize {
        self.bytes_sent
    }
    pub fn is_finished(&self) -> bool {
        self.state == UploadState::Finished
    }

    fn next_chunks(&mut self, transfer_id: u16, chunk_size: u16, chunk_count: u16) -> Vec<RawCommand> {
        let chunk_size = (chunk_size / 8 * 8) as usize;
        let mut out = Vec::new();
        for _ in 0..chunk_count {
            if self.bytes_sent >= self.data.len() {
                break;
            }
            let mut shorten_by = 0usize;
            if self.bytes_sent + chunk_size > self.data.len() {
                shorten_by = self.bytes_sent + chunk_size - self.data.len();
            } else if chunk_size >= 8
                && read_u64be(&self.data, self.bytes_sent + chunk_size - 8) == Some(RLE_HEADER)
            {
                shorten_by = 8;
            } else if chunk_size >= 16
                && read_u64be(&self.data, self.bytes_sent + chunk_size - 16) == Some(RLE_HEADER)
            {
                shorten_by = 16;
            }
            let take = chunk_size.saturating_sub(shorten_by);
            let body = self.data[self.bytes_sent..self.bytes_sent + take].to_vec();
            out.push(serialize_data_transfer_data(transfer_id, &body));
            self.bytes_sent += take;
            if take == 0 {
                break;
            }
        }
        out
    }

    /// Feed one inbound command; returns commands to send next.
    /// `restart_init` rebuilds the FTSD init command on FTDE-Retry.
    pub fn handle_command(
        &mut self,
        raw: &RawCommand,
        restart_init: &dyn Fn() -> RawCommand,
    ) -> Result<Vec<RawCommand>> {
        match raw.name_str().as_str() {
            "FTCD" => {
                let (transfer_id, chunk_size, chunk_count) =
                    deserialize_data_transfer_upload_continue(&raw.payload)?;
                if chunk_size < MIN_CHUNK_SIZE {
                    return Err(Error::Protocol(format!("invalid FTCD chunk size {chunk_size}")));
                }
                let mut out = Vec::new();
                if self.state == UploadState::Ready {
                    out.push(serialize_data_transfer_file_description(
                        transfer_id,
                        &self.name,
                        &self.description,
                        &self.hash,
                    ));
                    self.state = UploadState::Transferring;
                }
                out.extend(self.next_chunks(transfer_id, chunk_size, chunk_count));
                Ok(out)
            }
            "FTDC" => {
                if self.state == UploadState::Transferring {
                    self.state = UploadState::Finished;
                }
                Ok(Vec::new())
            }
            "FTDE" => {
                let code = raw.payload.get(2).copied().unwrap_or(0);
                match code {
                    1 => {
                        // Retry: restart from the beginning.
                        self.bytes_sent = 0;
                        self.state = UploadState::Ready;
                        Ok(vec![restart_init()])
                    }
                    2 => Err(Error::Protocol("data transfer aborted: not found (FTDE=2)".into())),
                    other => Err(Error::Protocol(format!("data transfer aborted: FTDE code {other}"))),
                }
            }
            _ => Ok(Vec::new()),
        }
    }
}

fn read_u64be(data: &[u8], at: usize) -> Option<u64> {
    data.get(at..at + 8).map(|s| u64::from_be_bytes(s.try_into().unwrap()))
}

/// Drive an upload to completion over a session: send `init` (FTSD),
/// then poll/feed/respond until FTDC finishes the driver or the poll
/// budget runs out.
pub fn run_upload<T: DatagramTransport>(
    session: &mut crate::session::Session<T>,
    driver: &mut UploadDriver,
    init: RawCommand,
    make_init: &dyn Fn() -> RawCommand,
) -> Result<()> {
    session.send_commands(&[init], 1400)?;
    let mut empty_polls = 0usize;
    while !driver.is_finished() {
        let events = session.poll()?;
        let mut progressed = false;
        for event in &events {
            if let crate::session::Event::Commands(raws) = event {
                for raw in raws {
                    let out = driver.handle_command(raw, make_init)?;
                    if !out.is_empty() {
                        session.send_commands(&out, 1400)?;
                    }
                    progressed = true;
                }
            }
        }
        if progressed {
            empty_polls = 0;
        } else {
            empty_polls += 1;
            if empty_polls > 10_000 {
                return Err(Error::Protocol("upload timed out waiting for FTCD/FTDC".into()));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{deserialize_data_transfer_data, serialize_data_transfer_upload_request};

    fn ftcd(id: u16, chunk_size: u16, chunk_count: u16) -> RawCommand {
        let mut payload = vec![0u8; 10];
        payload[0..2].copy_from_slice(&id.to_be_bytes());
        payload[6..8].copy_from_slice(&chunk_size.to_be_bytes());
        payload[8..10].copy_from_slice(&chunk_count.to_be_bytes());
        RawCommand { name: *b"FTCD", payload }
    }
    fn no_init() -> RawCommand {
        serialize_data_transfer_upload_request(0, 0, 0, 0, 0)
    }

    #[test]
    fn first_ftcd_sends_description_then_chunks() {
        let mut d = UploadDriver::new(vec![0x11; 100], "still", "desc", [7u8; 16]);
        let out = d.handle_command(&ftcd(3, 32, 2), &no_init).unwrap();
        assert_eq!(out.len(), 3);
        assert_eq!(out[0].name, *b"FTFD");
        assert_eq!(&out[0].payload[2..7], b"still");
        assert_eq!(out[1].name, *b"FTDa");
        let (_, body) = deserialize_data_transfer_data(&out[1].payload).unwrap();
        assert_eq!(body.len(), 32);
        assert_eq!(d.state(), UploadState::Transferring);
        assert_eq!(d.bytes_sent(), 64);
    }

    #[test]
    fn chunk_size_floored_to_multiple_of_8_and_tail_shortened() {
        let mut d = UploadDriver::new(vec![0x22; 50], "n", "d", [0u8; 16]);
        // chunkSize 30 -> 24 used; count 3 but only 50 bytes: 24 + 24 + 2.
        let out = d.handle_command(&ftcd(1, 30, 3), &no_init).unwrap();
        let sizes: Vec<usize> = out[1..]
            .iter()
            .map(|c| deserialize_data_transfer_data(&c.payload).unwrap().1.len())
            .collect();
        assert_eq!(sizes, vec![24, 24, 2]);
        assert_eq!(d.bytes_sent(), 50);
    }

    #[test]
    fn rle_header_not_split_across_chunks() {
        // 64 bytes; place RLE_HEADER ending exactly at first 32-byte chunk end (offset 24..32).
        let mut data = vec![0u8; 64];
        data[24..32].copy_from_slice(&RLE_HEADER.to_be_bytes());
        let mut d = UploadDriver::new(data, "n", "d", [0u8; 16]);
        let out = d.handle_command(&ftcd(1, 32, 1), &no_init).unwrap();
        let (_, body) = deserialize_data_transfer_data(&out[1].payload).unwrap();
        assert_eq!(body.len(), 24, "chunk must stop before the RLE header at 24");
    }

    #[test]
    fn complete_and_error_paths() {
        let mut d = UploadDriver::new(vec![0x33; 10], "n", "d", [0u8; 16]);
        d.handle_command(&ftcd(1, 24, 1), &no_init).unwrap();
        // FTDE Retry (code 1) restarts with the init command.
        let err = RawCommand { name: *b"FTDE", payload: vec![0, 1, 1, 0] };
        let out = d.handle_command(&err, &no_init).unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].name, *b"FTSD");
        assert_eq!(d.state(), UploadState::Ready);
        assert_eq!(d.bytes_sent(), 0);
        // Back to transferring, then FTDC completes.
        d.handle_command(&ftcd(1, 24, 1), &no_init).unwrap();
        let done = RawCommand { name: *b"FTDC", payload: vec![0, 1] };
        assert!(d.handle_command(&done, &no_init).unwrap().is_empty());
        assert!(d.is_finished());
        // FTDE NotFound errors.
        let mut d2 = UploadDriver::new(vec![1], "n", "d", [0u8; 16]);
        let err2 = RawCommand { name: *b"FTDE", payload: vec![0, 1, 2, 0] };
        assert!(d2.handle_command(&err2, &no_init).is_err());
        // Tiny chunk size rejected.
        let mut d3 = UploadDriver::new(vec![1; 100], "n", "d", [0u8; 16]);
        assert!(d3.handle_command(&ftcd(1, 8, 1), &no_init).is_err());
    }
}
