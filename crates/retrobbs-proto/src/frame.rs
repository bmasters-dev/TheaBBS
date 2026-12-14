//! Frames inside the TLS stream (docs/protocol.md §3), without any I/O.
//!
//! ```text
//! frame = length:varint  body
//! body  = channel:varint  flags:u8  payload        (length counts all of body)
//! flags   bit 0 = the message is zstd-compressed (on every frame of it)
//!         bit 1 = last frame of the message
//! ```
//!
//! [`Outbox`] turns messages into frames, interactive channels first;
//! [`Inbox`] turns received bytes back into whole messages. Both enforce the
//! size caps, so a hostile peer cannot make either use much memory.

use std::collections::{BTreeMap, VecDeque};
use thiserror::Error;

/// Most payload bytes in one frame.
pub const MAX_PAYLOAD: usize = 64 * 1024;
/// Largest message, after decompression.
pub const MAX_MESSAGE: usize = 1024 * 1024;
/// Highest channel number accepted. Sessions have at most 64 slots.
pub const MAX_CHANNEL: u32 = 1023;
/// Messages longer than this may be compressed (never on channel 0).
pub const COMPRESS_OVER: usize = 512;

const FLAG_ZSTD: u8 = 1;
const FLAG_LAST: u8 = 2;
/// A varint of a `u32` takes at most 5 bytes.
const MAX_VARINT: usize = 5;
/// Largest body: channel varint + flags + payload.
const MAX_BODY: usize = MAX_VARINT + 1 + MAX_PAYLOAD;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum FrameError {
    #[error("malformed frame: {0}")]
    Malformed(&'static str),
    #[error("message too big")]
    TooBig,
    #[error("channel {0} out of range")]
    Channel(u32),
    #[error("compressed data is damaged")]
    Compression,
}

/// Appends `v` as a little-endian base-128 varint.
pub fn put_varint(out: &mut Vec<u8>, mut v: u32) {
    while v >= 0x80 {
        out.push((v as u8) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

/// Reads a varint from the start of `b`: the value and the bytes used, or
/// `Ok(None)` if `b` ends first.
pub fn get_varint(b: &[u8]) -> Result<Option<(u32, usize)>, FrameError> {
    let mut v: u64 = 0;
    for (i, &byte) in b.iter().enumerate() {
        if i >= MAX_VARINT {
            return Err(FrameError::Malformed("varint too long"));
        }
        v |= u64::from(byte & 0x7f) << (7 * i);
        if byte & 0x80 == 0 {
            if v > u64::from(u32::MAX) || (i > 0 && byte == 0) {
                return Err(FrameError::Malformed("varint out of range or not minimal"));
            }
            return Ok(Some((v as u32, i + 1)));
        }
    }
    if b.len() >= MAX_VARINT {
        return Err(FrameError::Malformed("varint too long"));
    }
    Ok(None)
}

fn check_channel(channel: u32) -> Result<(), FrameError> {
    if channel > MAX_CHANNEL {
        return Err(FrameError::Channel(channel));
    }
    Ok(())
}

/// Messages waiting to be sent, kept per channel.
///
/// Frames come out with channels 0 and 1 (session control and the screen)
/// first, then the other channels in turn, so a big transfer only gets the
/// bandwidth that is left over.
#[derive(Debug, Default)]
pub struct Outbox {
    queues: BTreeMap<u32, VecDeque<Vec<u8>>>,
    /// Where the round-robin over the other channels goes next.
    turn: u32,
}

impl Outbox {
    pub fn new() -> Outbox {
        Outbox::default()
    }

    /// Queues one encoded message. Messages over [`COMPRESS_OVER`] bytes on
    /// channels other than 0 are compressed when `compress` is set; callers
    /// leave it unset for messages that carry secrets.
    pub fn push(&mut self, channel: u32, message: &[u8], compress: bool) -> Result<(), FrameError> {
        check_channel(channel)?;
        if message.len() > MAX_MESSAGE {
            return Err(FrameError::TooBig);
        }
        let packed;
        let (body, flags) = if compress && channel != 0 && message.len() > COMPRESS_OVER {
            packed = zstd::bulk::compress(message, 3).map_err(|_| FrameError::Compression)?;
            if packed.len() < message.len() {
                (&packed[..], FLAG_ZSTD)
            } else {
                (message, 0)
            }
        } else {
            (message, 0)
        };
        let queue = self.queues.entry(channel).or_default();
        let mut chunks = body.chunks(MAX_PAYLOAD).peekable();
        if chunks.peek().is_none() {
            queue.push_back(frame(channel, flags | FLAG_LAST, &[]));
        }
        while let Some(chunk) = chunks.next() {
            let last = if chunks.peek().is_none() { FLAG_LAST } else { 0 };
            queue.push_back(frame(channel, flags | last, chunk));
        }
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.queues.values().all(VecDeque::is_empty)
    }

    /// The next frame to write, as bytes ready for the stream.
    pub fn next_frame(&mut self) -> Option<Vec<u8>> {
        for urgent in [0, 1] {
            if let Some(f) = self.queues.get_mut(&urgent).and_then(VecDeque::pop_front) {
                return Some(f);
            }
        }
        let busy: Vec<u32> = self
            .queues
            .iter()
            .filter(|(c, q)| **c > 1 && !q.is_empty())
            .map(|(c, _)| *c)
            .collect();
        let next = busy.iter().find(|c| **c >= self.turn).or(busy.first()).copied()?;
        self.turn = next + 1;
        self.queues.get_mut(&next).and_then(VecDeque::pop_front)
    }

    /// Drops everything queued for a channel, for a slot that was closed.
    pub fn forget(&mut self, channel: u32) {
        self.queues.remove(&channel);
    }
}

fn frame(channel: u32, flags: u8, payload: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(payload.len() + 6);
    put_varint(&mut body, channel);
    body.push(flags);
    body.extend_from_slice(payload);
    let mut out = Vec::with_capacity(body.len() + 3);
    put_varint(&mut out, body.len() as u32);
    out.extend_from_slice(&body);
    out
}

#[derive(Debug, Default)]
struct Partial {
    data: Vec<u8>,
    compressed: bool,
}

/// Received bytes on their way to becoming messages.
#[derive(Debug, Default)]
pub struct Inbox {
    buf: Vec<u8>,
    partial: BTreeMap<u32, Partial>,
}

impl Inbox {
    pub fn new() -> Inbox {
        Inbox::default()
    }

    /// Adds bytes from the stream and returns every message they complete,
    /// as `(channel, bytes)`. After an error the connection must be closed.
    pub fn feed(&mut self, bytes: &[u8]) -> Result<Vec<(u32, Vec<u8>)>, FrameError> {
        self.buf.extend_from_slice(bytes);
        let mut done = Vec::new();
        let mut at = 0;
        while let Some((len, n)) = get_varint(&self.buf[at..])? {
            let len = len as usize;
            if len > MAX_BODY {
                return Err(FrameError::TooBig);
            }
            if self.buf.len() < at + n + len {
                break;
            }
            let body = &self.buf[at + n..at + n + len];
            at += n + len;
            let Some((channel, cn)) = get_varint(body)? else {
                return Err(FrameError::Malformed("frame ends inside its channel"));
            };
            check_channel(channel)?;
            let Some(&flags) = body.get(cn) else {
                return Err(FrameError::Malformed("frame has no flags"));
            };
            if flags & !(FLAG_ZSTD | FLAG_LAST) != 0 {
                return Err(FrameError::Malformed("unknown flag bits"));
            }
            let payload = &body[cn + 1..];
            if payload.len() > MAX_PAYLOAD {
                return Err(FrameError::TooBig);
            }
            let compressed = flags & FLAG_ZSTD != 0;
            if compressed && channel == 0 {
                return Err(FrameError::Malformed("compression on channel 0"));
            }
            let part = self.partial.entry(channel).or_insert_with(|| Partial {
                data: Vec::new(),
                compressed,
            });
            if part.compressed != compressed {
                return Err(FrameError::Malformed("compression flag changed inside a message"));
            }
            if part.data.len() + payload.len() > MAX_MESSAGE {
                return Err(FrameError::TooBig);
            }
            part.data.extend_from_slice(payload);
            if flags & FLAG_LAST != 0 {
                let Some(part) = self.partial.remove(&channel) else {
                    continue;
                };
                let data = if part.compressed {
                    unpack(&part.data)?
                } else {
                    part.data
                };
                done.push((channel, data));
            }
        }
        self.buf.drain(..at);
        Ok(done)
    }
}

/// Decompresses, refusing anything that grows past [`MAX_MESSAGE`].
fn unpack(data: &[u8]) -> Result<Vec<u8>, FrameError> {
    use std::io::Read;
    let decoder = zstd::stream::read::Decoder::new(data).map_err(|_| FrameError::Compression)?;
    let mut out = Vec::new();
    decoder
        .take(MAX_MESSAGE as u64 + 1)
        .read_to_end(&mut out)
        .map_err(|_| FrameError::Compression)?;
    if out.len() > MAX_MESSAGE {
        return Err(FrameError::TooBig);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn drain(out: &mut Outbox) -> Vec<u8> {
        let mut bytes = Vec::new();
        while let Some(f) = out.next_frame() {
            bytes.extend(f);
        }
        bytes
    }

    #[test]
    fn varints() {
        for v in [0, 1, 127, 128, 300, 16_383, 16_384, u32::MAX] {
            let mut b = Vec::new();
            put_varint(&mut b, v);
            assert_eq!(get_varint(&b).unwrap(), Some((v, b.len())));
            assert_eq!(get_varint(&b[..b.len() - 1]).unwrap(), None, "{v} cut short");
        }
        assert!(get_varint(&[0x80, 0x00]).is_err(), "not minimal");
        assert!(get_varint(&[0xff; 6]).is_err(), "too long");
        assert!(get_varint(&[0xff, 0xff, 0xff, 0xff, 0x7f]).is_err(), "over u32");
    }

    #[test]
    fn small_and_empty_messages_round_trip() {
        let mut out = Outbox::new();
        out.push(0, b"hello", true).unwrap();
        out.push(3, b"", false).unwrap();
        let got = Inbox::new().feed(&drain(&mut out)).unwrap();
        assert_eq!(got, vec![(0, b"hello".to_vec()), (3, Vec::new())]);
    }

    #[test]
    fn big_messages_split_compress_and_join() {
        let text: Vec<u8> = (0..300_000u32)
            .map(|i| b"retro bbs "[(i % 10) as usize])
            .collect();
        let noise: Vec<u8> = (0..200_000u32)
            .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
            .collect();
        let mut out = Outbox::new();
        out.push(1, &text, true).unwrap();
        out.push(5, &noise, true).unwrap();
        let bytes = drain(&mut out);
        assert!(
            bytes.len() < text.len() / 10 + noise.len() + 1000,
            "text was compressed"
        );
        // Fed one byte at a time, as a slow connection might deliver it.
        let mut inbox = Inbox::new();
        let mut got = Vec::new();
        for b in &bytes {
            got.extend(inbox.feed(std::slice::from_ref(b)).unwrap());
        }
        assert_eq!(got, vec![(1, text), (5, noise)]);
    }

    #[test]
    fn interactive_channels_go_first_and_others_take_turns() {
        let mut out = Outbox::new();
        let big = vec![7u8; MAX_PAYLOAD * 3];
        out.push(7, &big, false).unwrap();
        out.push(9, &big, false).unwrap();
        out.push(1, b"screen", false).unwrap();
        let channel_of = |f: &[u8]| {
            let (_, n) = get_varint(f).unwrap().unwrap();
            get_varint(&f[n..]).unwrap().unwrap().0
        };
        assert_eq!(channel_of(&out.next_frame().unwrap()), 1);
        let order: Vec<u32> = std::iter::from_fn(|| out.next_frame())
            .map(|f| channel_of(&f))
            .collect();
        assert_eq!(order, [7, 9, 7, 9, 7, 9]);
    }

    #[test]
    fn caps_and_bad_frames_are_refused() {
        let mut out = Outbox::new();
        assert_eq!(
            out.push(1, &vec![0; MAX_MESSAGE + 1], false),
            Err(FrameError::TooBig)
        );
        assert_eq!(
            out.push(MAX_CHANNEL + 1, b"x", false),
            Err(FrameError::Channel(MAX_CHANNEL + 1))
        );

        // A frame that claims to be huge.
        let mut b = Vec::new();
        put_varint(&mut b, (MAX_BODY + 1) as u32);
        assert_eq!(Inbox::new().feed(&b), Err(FrameError::TooBig));

        // Unknown flags, compression on channel 0, damaged zstd.
        for (channel, flags, payload) in [(1, 0x80, &b"x"[..]), (0, 3, b"x"), (2, 3, b"not zstd")] {
            let f = frame(channel, flags, payload);
            assert!(Inbox::new().feed(&f).is_err(), "{channel} {flags}");
        }

        // A message that keeps growing without a last frame.
        let mut inbox = Inbox::new();
        let chunk = frame(4, 0, &vec![1; MAX_PAYLOAD]);
        let mut result = Ok(Vec::new());
        for _ in 0..=MAX_MESSAGE / MAX_PAYLOAD {
            result = inbox.feed(&chunk);
            if result.is_err() {
                break;
            }
        }
        assert_eq!(result, Err(FrameError::TooBig));
    }

    #[test]
    fn a_zip_bomb_is_refused() {
        let bomb = zstd::bulk::compress(&vec![0u8; MAX_MESSAGE * 4], 19).unwrap();
        assert!(bomb.len() < MAX_PAYLOAD);
        let f = frame(2, FLAG_ZSTD | FLAG_LAST, &bomb);
        assert_eq!(Inbox::new().feed(&f), Err(FrameError::TooBig));
    }

    #[test]
    fn random_bytes_never_panic() {
        // A small deterministic fuzz: random streams must give errors or
        // nothing, never a panic.
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        for _ in 0..2_000 {
            let len = (seed % 200) as usize;
            let bytes: Vec<u8> = (0..len)
                .map(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    seed as u8
                })
                .collect();
            let _ = Inbox::new().feed(&bytes);
        }
    }

    #[test]
    fn damaged_valid_streams_never_panic() {
        // Real frames (plain and compressed, split and whole) with a few
        // bytes changed, cut or doubled.
        let mut out = Outbox::new();
        let text: Vec<u8> = (0..150_000u32).map(|i| b"abcdefgh"[(i % 8) as usize]).collect();
        out.push(0, b"hello there", false).unwrap();
        out.push(1, &text, true).unwrap();
        out.push(6, &text[..70_000], false).unwrap();
        let wire = drain(&mut out);
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut rand = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for round in 0..3_000 {
            let mut w = wire.clone();
            for _ in 0..(1 + rand() % 4) {
                let at = (rand() as usize) % w.len();
                match round % 3 {
                    0 => w[at] = rand() as u8,
                    1 => w.truncate(at),
                    _ => {
                        let b = w[at];
                        w.insert(at, b);
                    }
                }
                if w.is_empty() {
                    break;
                }
            }
            let mut inbox = Inbox::new();
            for piece in w.chunks(1 + (rand() as usize) % 5000) {
                if inbox.feed(piece).is_err() {
                    break;
                }
            }
        }
    }
}
