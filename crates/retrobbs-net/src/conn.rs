//! One connection: frames in and out over any Tokio stream (normally TLS).

use retrobbs_proto::frame::{FrameError, Inbox, Outbox};
use retrobbs_proto::msg::MsgError;
use serde::Serialize;
use std::collections::VecDeque;
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

#[derive(Debug, Error)]
pub enum NetError {
    #[error("connection: {0}")]
    Io(#[from] std::io::Error),
    #[error("framing: {0}")]
    Frame(#[from] FrameError),
    #[error("message: {0}")]
    Msg(#[from] MsgError),
    #[error("TLS: {0}")]
    Tls(String),
    #[error("timed out")]
    Timeout,
}

#[derive(Debug)]
pub struct Connection<S> {
    stream: S,
    inbox: Inbox,
    outbox: Outbox,
    ready: VecDeque<(u32, Vec<u8>)>,
    buf: Vec<u8>,
}

impl<S: AsyncRead + AsyncWrite + Unpin> Connection<S> {
    pub fn new(stream: S) -> Connection<S> {
        Connection {
            stream,
            inbox: Inbox::new(),
            outbox: Outbox::new(),
            ready: VecDeque::new(),
            buf: vec![0; 16 * 1024],
        }
    }

    /// Sends a message on a channel. `compress` is ignored for channel 0
    /// and must be false for anything carrying a secret (protocol.md §3).
    pub async fn send<T: Serialize>(
        &mut self,
        channel: u32,
        msg: &T,
        compress: bool,
    ) -> Result<(), NetError> {
        let bytes = retrobbs_proto::encode(msg)?;
        self.outbox.push(channel, &bytes, compress && channel != 0)?;
        self.flush().await
    }

    async fn flush(&mut self) -> Result<(), NetError> {
        while let Some(f) = self.outbox.next_frame() {
            self.stream.write_all(&f).await?;
        }
        self.stream.flush().await?;
        Ok(())
    }

    /// The next whole message, or `None` when the peer closed the stream.
    ///
    /// Safe to use in `tokio::select!`: dropping it loses nothing, because
    /// the only await is the read, and bytes are taken in only once it is done.
    pub async fn recv(&mut self) -> Result<Option<(u32, Vec<u8>)>, NetError> {
        loop {
            if let Some(m) = self.ready.pop_front() {
                return Ok(Some(m));
            }
            let n = match self.stream.read(&mut self.buf).await {
                Ok(n) => n,
                // The line dropped without TLS's goodbye: closed all the same.
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => 0,
                Err(e) => return Err(e.into()),
            };
            if n == 0 {
                return Ok(None);
            }
            let got = self.inbox.feed(&self.buf[..n])?;
            self.ready.extend(got);
        }
    }

    /// Closes the stream politely (TLS close_notify, then FIN).
    pub async fn shutdown(&mut self) {
        let _ = self.stream.shutdown().await;
    }

    pub fn get_ref(&self) -> &S {
        &self.stream
    }
}
