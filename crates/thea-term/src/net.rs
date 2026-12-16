//! The connection, on its own thread with its own Tokio runtime, so the
//! window never waits for the network (plan-m2.md §2.4).

use std::sync::mpsc;
use std::time::Duration;
use thea_net::tls::KEY_CHANGED;
use thea_net::{Pin, connect};
use thea_proto::msg::{CONTROL, ToServer, ToTerminal};
use tokio::sync::mpsc as tmpsc;
use tokio::time::{Instant, sleep_until, timeout};

/// From the window to the connection.
#[derive(Debug)]
pub enum ToNet {
    Send(u32, ToServer),
    Close,
}

/// From the connection to the window.
#[derive(Debug)]
pub enum FromNet {
    /// Connected; the board showed this key, and whether its certificate
    /// checked out for its name (then it is not pinned, D-08).
    Dialed(Pin, bool),
    /// The board's key is not the one pinned. Nothing was sent.
    KeyChanged {
        pinned: Pin,
        shown: Pin,
    },
    Message(u32, ToTerminal),
    /// The line is gone: the reason in words, and whether the board said goodbye.
    Closed {
        reason: String,
        bye: bool,
    },
}

#[derive(Debug)]
pub struct Link {
    tx: tmpsc::UnboundedSender<ToNet>,
    pub rx: mpsc::Receiver<FromNet>,
}

impl Link {
    pub fn send(&self, channel: u32, m: ToServer) {
        let _ = self.tx.send(ToNet::Send(channel, m));
    }

    pub fn close(&self) {
        let _ = self.tx.send(ToNet::Close);
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        let _ = self.tx.send(ToNet::Close);
    }
}

const PING_AFTER: Duration = Duration::from_secs(30);
const DROP_AFTER: Duration = Duration::from_secs(120);

/// Wakes the window when something came from the network.
pub type Wake = std::sync::Arc<dyn Fn() + Send + Sync>;

/// Dials a board and sends `hello` once connected. `named`: the board was
/// trusted by its certificate's name last time, so it must be again (#20):
/// a board that suddenly can't show one is refused, not learned afresh.
pub fn dial(host: String, port: u16, pin: Option<Pin>, named: bool, hello: ToServer, wake: Wake) -> Link {
    let (tx, mut net_rx) = tmpsc::unbounded_channel();
    let (ui_tx, rx) = mpsc::channel();
    let tell = move |m: FromNet| {
        let _ = ui_tx.send(m);
        wake();
    };
    std::thread::Builder::new()
        .name("thea-term-net".into())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Ok(rt) => rt,
                Err(e) => {
                    return tell(FromNet::Closed {
                        reason: format!("could not start the network: {e}"),
                        bye: false,
                    });
                }
            };
            rt.block_on(async move {
                let mut d = match connect(&host, port, pin).await {
                    Ok(d) => d,
                    Err((e, shown)) => {
                        let text = e.to_string();
                        return match (pin, shown) {
                            (Some(pinned), Some(shown)) if text.contains(KEY_CHANGED) => {
                                tell(FromNet::KeyChanged { pinned, shown })
                            }
                            _ => tell(FromNet::Closed {
                                reason: format!("Could not connect to {host}:{port}: {}", plain(&text)),
                                bye: false,
                            }),
                        };
                    }
                };
                if named && !d.by_name {
                    return tell(FromNet::Closed {
                        reason: format!(
                            "{host}'s certificate is no longer valid for its name. It may have run out, or someone may be pretending to be the board, so nothing was sent. Ask the admin; if they say it is safe, remove the board from your list and add it again."
                        ),
                        bye: false,
                    });
                }
                tell(FromNet::Dialed(d.pin, d.by_name));
                let conn = &mut d.connection;
                if let Err(e) = conn.send(CONTROL, &hello, false).await {
                    return tell(FromNet::Closed {
                        reason: format!("The line dropped: {}", plain(&e.to_string())),
                        bye: false,
                    });
                }
                let mut heard = Instant::now();
                let mut said = Instant::now();
                loop {
                    tokio::select! {
                        got = conn.recv() => match got {
                            Ok(Some((channel, bytes))) => {
                                heard = Instant::now();
                                match thea_proto::decode::<ToTerminal>(&bytes) {
                                    Ok(ToTerminal::Ping) => {
                                        if conn.send(CONTROL, &ToServer::Pong, false).await.is_err() {
                                            break tell(FromNet::Closed { reason: "The line dropped.".into(), bye: false });
                                        }
                                        said = Instant::now();
                                    }
                                    Ok(ToTerminal::Bye { reason }) => {
                                        conn.shutdown().await;
                                        break tell(FromNet::Closed { reason, bye: true });
                                    }
                                    Ok(m) => tell(FromNet::Message(channel, m)),
                                    Err(e) if channel == CONTROL => {
                                        break tell(FromNet::Closed {
                                            reason: format!("The board sent something this terminal does not know ({e}). It may need updating."),
                                            bye: false,
                                        });
                                    }
                                    Err(_) => {} // unknown on another channel: ignored (§4)
                                }
                            }
                            Ok(None) => break tell(FromNet::Closed { reason: "The board closed the line.".into(), bye: false }),
                            Err(e) => break tell(FromNet::Closed { reason: format!("The line dropped: {}", plain(&e.to_string())), bye: false }),
                        },
                        cmd = net_rx.recv() => match cmd {
                            Some(ToNet::Send(channel, m)) => {
                                let compress = channel != CONTROL && !m.secret();
                                if let Err(e) = conn.send(channel, &m, compress).await {
                                    break tell(FromNet::Closed { reason: format!("The line dropped: {}", plain(&e.to_string())), bye: false });
                                }
                                said = Instant::now();
                            }
                            Some(ToNet::Close) | None => {
                                let bye = ToServer::Bye { reason: "closed".into() };
                                let _ = timeout(Duration::from_secs(2), conn.send(CONTROL, &bye, false)).await;
                                conn.shutdown().await;
                                break tell(FromNet::Closed { reason: "Disconnected.".into(), bye: true });
                            }
                        },
                        _ = sleep_until(said + PING_AFTER) => {
                            if conn.send(CONTROL, &ToServer::Ping, false).await.is_err() {
                                break tell(FromNet::Closed { reason: "The line dropped.".into(), bye: false });
                            }
                            said = Instant::now();
                        }
                        _ = sleep_until(heard + DROP_AFTER) => {
                            break tell(FromNet::Closed { reason: "The board stopped answering.".into(), bye: false });
                        }
                    }
                }
            });
        })
        .map(drop)
        .unwrap_or_else(|e| eprintln!("thea-term: could not start the network thread: {e}"));
    Link { tx, rx }
}

/// A network library's error in words a member can use: no library
/// jargon, no links to its manual (#47).
fn plain(text: &str) -> String {
    let t = text.to_lowercase();
    let said = if t.contains("close_notify") || t.contains("unexpected eof") || t.contains("peer closed") {
        "the board closed the connection without saying goodbye."
    } else if t.contains("connection reset") || t.contains("broken pipe") {
        "the connection was cut."
    } else if t.contains("refused") {
        "nothing answered there. The board may not be running just now; if it should be, check the address and port."
    } else if t.contains("handshake eof") || t.contains("handshakeeof") {
        "the board hung up before it would talk. It may take calls only from its own network just now, or be too busy; ask the admin if it goes on."
    } else if t.contains("os error 99") || t.contains("cannot assign requested address") {
        "this computer could not use that address. If it is localhost, try 127.0.0.1."
    } else if t.contains("timed out") {
        "the board did not answer in time."
    } else if t.contains("failed to lookup")
        || t.contains("name or service not known")
        || t.contains("no such host")
    {
        "there is no such host name."
    } else {
        // Unknown: keep the text, without any web link in it.
        return text
            .split_whitespace()
            .filter(|w| !w.starts_with("http://") && !w.starts_with("https://"))
            .collect::<Vec<_>>()
            .join(" ")
            .trim_end_matches(':')
            .to_string();
    };
    said.to_string()
}

#[cfg(test)]
mod plain_words {
    use super::plain;

    #[test]
    fn library_errors_become_plain_words() {
        let tls = "connection: peer closed connection without sending TLS close_notify: https://docs.rs/rustls/latest/rustls/manual/_03_howto/index.html#unexpected-eof";
        assert_eq!(
            plain(tls),
            "the board closed the connection without saying goodbye."
        );
        assert!(plain("Cannot assign requested address (os error 99)").contains("127.0.0.1"));
        assert_eq!(plain("odd thing: https://example.org/x"), "odd thing");
        assert!(plain("TLS: tls handshake eof").contains("its own network"));
        assert!(plain("connection: Connection refused (os error 111)").contains("may not be running"));
    }
}
