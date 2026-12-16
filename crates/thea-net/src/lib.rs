//! The protocol over TLS and Tokio, for the server and the terminal.
//!
//! - [`conn`]: whole messages in and out of a stream.
//! - [`tls`]: the server's certificate, and the terminal's key pinning.
//! - [`connect`]: dial a board.

pub mod conn;
pub mod tls;

pub use conn::{Connection, NetError};
pub use tls::Pin;

use std::time::Duration;
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;

/// The default port (D-09).
pub const PORT: u16 = 28800;

/// What a dial found out about the board's key.
#[derive(Debug)]
pub struct Dialed {
    pub connection: Connection<TlsStream<TcpStream>>,
    /// The key the board showed.
    pub pin: Pin,
    /// Its certificate checked out for the name dialed (D-08): trusted the
    /// usual way, not pinned.
    pub by_name: bool,
}

/// Dials `host:port` and makes a TLS connection, pinning `expected` or
/// learning the key when there is none yet.
///
/// When the key does not match, the error says [`tls::KEY_CHANGED`] and the
/// key the board showed is returned with it, so the terminal can show both.
pub async fn connect(
    host: &str,
    port: u16,
    expected: Option<Pin>,
) -> Result<Dialed, (NetError, Option<Pin>)> {
    let made = tls::client_config(expected).map_err(|e| (e, None))?;
    connect_with(host, port, made).await
}

/// [`connect`] with a client configuration from [`tls::client_config_with`].
pub async fn connect_with(
    host: &str,
    port: u16,
    (config, verifier): (
        std::sync::Arc<rustls::ClientConfig>,
        std::sync::Arc<tls::PinVerifier>,
    ),
) -> Result<Dialed, (NetError, Option<Pin>)> {
    let name = rustls::pki_types::ServerName::try_from(host.to_string())
        .map_err(|e| (NetError::Tls(format!("{host:?}: {e}")), None))?;
    let tcp = tokio::time::timeout(Duration::from_secs(15), dial_tcp(host, port))
        .await
        .map_err(|_| (NetError::Timeout, None))?
        .map_err(|e| (NetError::Io(e), None))?;
    let _ = tcp.set_nodelay(true);
    let tls = tokio::time::timeout(
        Duration::from_secs(15),
        TlsConnector::from(config).connect(name, tcp),
    )
    .await
    .map_err(|_| (NetError::Timeout, verifier.seen()))?
    .map_err(|e| (NetError::Tls(tls_reason(&e)), verifier.seen()))?;
    let pin = verifier
        .seen()
        .ok_or_else(|| (NetError::Tls("the board showed no certificate".into()), None))?;
    Ok(Dialed {
        connection: Connection::new(tls),
        pin,
        by_name: verifier.by_name(),
    })
}

/// Tries each address the name has, and on failure gives the error that
/// says most: "refused" (nobody answers: the board is not running) over
/// "cannot use that address" (an IPv6 address on a computer without IPv6,
/// say), whichever address came last (S8, T10).
async fn dial_tcp(host: &str, port: u16) -> std::io::Result<TcpStream> {
    let mut best: Option<std::io::Error> = None;
    for addr in tokio::net::lookup_host((host, port)).await? {
        match TcpStream::connect(addr).await {
            Ok(s) => return Ok(s),
            Err(e) => {
                if best.as_ref().is_none_or(|b| rank(&e) > rank(b)) {
                    best = Some(e);
                }
            }
        }
    }
    Err(best.unwrap_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "no such host name")))
}

/// How much a failed dial says about the board: higher says more.
fn rank(e: &std::io::Error) -> u8 {
    use std::io::ErrorKind::*;
    match e.kind() {
        ConnectionRefused => 4,
        TimedOut | HostUnreachable | NetworkUnreachable => 3,
        AddrNotAvailable | AddrInUse => 1,
        _ => 2,
    }
}

/// rustls wraps its errors in io::Error; dig out the words.
fn tls_reason(e: &std::io::Error) -> String {
    match e.get_ref() {
        Some(inner) => inner.to_string(),
        None => e.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refused_says_more_than_an_address_it_could_not_use() {
        let e = |k| std::io::Error::from(k);
        assert!(
            rank(&e(std::io::ErrorKind::ConnectionRefused)) > rank(&e(std::io::ErrorKind::AddrNotAvailable))
        );
    }

    #[tokio::test]
    async fn nobody_answering_is_refused() {
        // A port that was just free: nothing listens there now.
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .map(|a| a.port())
            .expect("a free port");
        let e = dial_tcp("localhost", port).await.expect_err("nothing listens");
        assert_eq!(e.kind(), std::io::ErrorKind::ConnectionRefused, "{e}");
    }
}
