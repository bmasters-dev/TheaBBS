//! Listening, the plain-text greeter, the handshake, and each connection's
//! loop (protocol.md §2, §5, §10).

use crate::activity;
use crate::board::Board;
use crate::session::{Session, Visitor};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use thea_net::Connection;
use thea_proto::msg::{self, CONTROL, PROTOCOL, ToServer, ToTerminal};
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{Instant, sleep_until, timeout};
use tokio_rustls::TlsAcceptor;
use tracing::{debug, info, warn};

/// A TLS handshake starts with this byte (a handshake record).
const TLS_HANDSHAKE: u8 = 0x16;
/// Silence before the greeter speaks to a member.
const GREETER_WAIT: Duration = Duration::from_secs(3);
const HANDSHAKE_WAIT: Duration = Duration::from_secs(10);
/// Either side pings after this much silence (§10)...
const PING_AFTER: Duration = Duration::from_secs(30);
/// ...and drops the line after this much.
const DROP_AFTER: Duration = Duration::from_secs(120);

/// The most connections from one address that may wait at the door (not
/// yet said Hello) at once; past that, more are dropped (S26).
const AT_THE_DOOR: u32 = 32;

/// Connections at the door, by address.
type Door = Arc<std::sync::Mutex<std::collections::HashMap<std::net::IpAddr, u32>>>;

/// Counts a connection at the door until it is dropped.
struct AtTheDoor {
    door: Door,
    ip: std::net::IpAddr,
}

impl AtTheDoor {
    /// `None` when that address has too many waiting already.
    fn enter(door: &Door, ip: std::net::IpAddr) -> Option<AtTheDoor> {
        let mut d = door.lock().unwrap_or_else(|e| e.into_inner());
        let n = d.entry(ip).or_default();
        if *n >= AT_THE_DOOR {
            return None;
        }
        *n += 1;
        Some(AtTheDoor {
            door: door.clone(),
            ip,
        })
    }
}

impl Drop for AtTheDoor {
    fn drop(&mut self) {
        let mut d = self.door.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(n) = d.get_mut(&self.ip) {
            *n -= 1;
            if *n == 0 {
                d.remove(&self.ip);
            }
        }
    }
}

/// Accepts members until the listener fails.
pub async fn serve(board: Arc<Board>, listener: TcpListener) {
    let door: Door = Arc::default();
    loop {
        match listener.accept().await {
            Ok((tcp, peer)) => {
                let Some(waiting) = AtTheDoor::enter(&door, peer.ip()) else {
                    info!(%peer, "refused: {AT_THE_DOOR} connections from that address are waiting already");
                    continue;
                };
                let board = board.clone();
                tokio::spawn(async move { connection(board, tcp, peer, waiting).await });
            }
            Err(e) => {
                warn!("accept: {e}");
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    }
}

async fn connection(board: Arc<Board>, mut tcp: TcpStream, peer: SocketAddr, waiting: AtTheDoor) {
    if !crate::access::admits(board.local_only(), peer.ip()) {
        // Dropped without a word, so the board does not announce itself.
        info!(%peer, "refused: the board takes local connections only");
        return;
    }
    let _ = tcp.set_nodelay(true);
    let mut first = [0u8; 1];
    let tls =
        matches!(timeout(GREETER_WAIT, tcp.peek(&mut first)).await, Ok(Ok(1)) if first[0] == TLS_HANDSHAKE);
    if !tls {
        debug!(%peer, "not the terminal: greeting");
        let text = format!("{}\r\n", board.config.server.greeting);
        let _ = timeout(GREETER_WAIT, tcp.write_all(text.as_bytes())).await;
        let _ = tcp.shutdown().await;
        return;
    }
    let stream = match timeout(HANDSHAKE_WAIT, TlsAcceptor::from(board.tls.clone()).accept(tcp)).await {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => return debug!(%peer, "TLS handshake failed: {e}"),
        Err(_) => return debug!(%peer, "TLS handshake timed out"),
    };
    let mut conn = Connection::new(stream);

    let hello = match timeout(HANDSHAKE_WAIT, conn.recv()).await {
        Ok(Ok(Some((CONTROL, bytes)))) => msg::decode::<ToServer>(&bytes).ok(),
        _ => None,
    };
    let Some(ToServer::Hello {
        protocol,
        terminal,
        os,
        window,
        token,
        resume,
        ..
    }) = hello
    else {
        debug!(%peer, "no Hello");
        return bye(&mut conn, "Expected Hello.").await;
    };
    // Past the door: no longer counted against its address.
    drop(waiting);
    if !msg::compatible(protocol) {
        info!(%peer, ?protocol, "incompatible terminal");
        let why = format!(
            "This board speaks protocol {}.x and your terminal speaks {}.x. Please update your terminal.",
            PROTOCOL.0, protocol.0
        );
        return bye(&mut conn, &why).await;
    }
    let welcome = ToTerminal::Welcome {
        protocol: PROTOCOL,
        board: board.config.board.name.clone(),
        min_terminal: board.config.server.min_terminal.clone(),
        update_hint: None,
    };
    if conn.send(CONTROL, &welcome, false).await.is_err() {
        return;
    }
    let visitor = Visitor {
        address: peer.ip().to_string(),
        terminal: terminal.chars().take(80).collect(),
        os: os.chars().take(40).collect(),
        window: (window.0.min(16_384), window.1.min(16_384)),
        local: peer.ip().is_loopback(),
        minor: msg::agreed_minor(protocol),
    };
    info!(%peer, terminal = %visitor.terminal, "call");

    let mut session = None;
    if let Some(r) = resume {
        if let Some(mut s) = board.unpark(&r) {
            if s.resumed(visitor.clone()).await {
                session = Some(s);
            }
        } else {
            debug!(%peer, "resume token not known (or too late)");
        }
    }
    let session = match session {
        Some(s) => s,
        None => {
            let mut s = Session::new(board.clone(), visitor);
            s.start(token).await;
            s
        }
    };
    run(board, conn, session).await;
}

async fn bye<S>(conn: &mut Connection<S>, reason: &str)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let _ = conn
        .send(
            CONTROL,
            &ToTerminal::Bye {
                reason: reason.into(),
            },
            false,
        )
        .await;
    conn.shutdown().await;
}

/// The session's loop: input, timers, keepalive and live reload.
async fn run<S>(board: Arc<Board>, mut conn: Connection<S>, mut session: Session)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let mut reload = board.reload.subscribe();
    let mut accounts = board.accounts.subscribe();
    let mut who = board.who_changed();
    let mut activity = board.activity.subscribe();
    let mut heard = Instant::now();
    let mut said = Instant::now();
    loop {
        for (channel, m) in std::mem::take(&mut session.out) {
            let compress = channel != CONTROL && !m.secret();
            if let Err(e) = conn.send(channel, &m, compress).await {
                debug!(address = %session.visitor.address, "send: {e}");
                return lost(&board, session);
            }
            said = Instant::now();
        }
        if session.ended {
            if let Some(e) = session.activity(activity::Kind::SignOut, "signed out") {
                activity::log(&board.store, e).await;
            }
            info!(
                address = %session.visitor.address,
                user = session.user().map_or("-", |u| u.username.as_str()),
                "session ended"
            );
            conn.shutdown().await;
            return;
        }
        let timer = session
            .next_timer()
            .unwrap_or_else(|| Instant::now() + Duration::from_secs(3600));
        let mailbox = session.mailbox();
        let bell = async {
            match &mailbox {
                Some(m) => m.bell.notified().await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            got = conn.recv() => match got {
                Ok(Some((channel, bytes))) => {
                    heard = Instant::now();
                    session.input(channel, &bytes).await;
                    session.check_moving();
                }
                Ok(None) => return lost(&board, session),
                Err(e) => {
                    info!(address = %session.visitor.address, "connection: {e}");
                    return lost(&board, session);
                }
            },
            _ = sleep_until(timer) => session.fire_timers().await,
            _ = sleep_until(said + PING_AFTER) => session.out.push((CONTROL, ToTerminal::Ping)),
            _ = sleep_until(heard + DROP_AFTER) => {
                info!(address = %session.visitor.address, "silent for two minutes");
                return lost(&board, session);
            }
            Ok(()) = reload.changed() => session.reshow().await,
            Ok(()) = accounts.changed() => session.refresh().await,
            Ok(()) = who.changed() => session.who_changed(),
            Ok(()) = activity.changed() => session.activity_grew().await,
            () = bell => {
                session.deliver();
                session.after_deliver().await;
            }
        }
    }
}

/// The line dropped without a goodbye: keep the session for a minute if
/// someone was signed in.
fn lost(board: &Board, session: Session) {
    if session.can_resume() {
        board.park(session);
    } else {
        debug!(address = %session.visitor.address, "connection closed");
    }
}

#[cfg(test)]
mod door {
    use super::*;

    #[test]
    fn one_address_waits_only_so_many_at_a_time() {
        let door: Door = Arc::default();
        let ip: std::net::IpAddr = [203, 0, 113, 9].into();
        let mut held: Vec<AtTheDoor> = (0..AT_THE_DOOR)
            .map(|_| AtTheDoor::enter(&door, ip).expect("room"))
            .collect();
        assert!(AtTheDoor::enter(&door, ip).is_none(), "full");
        assert!(
            AtTheDoor::enter(&door, [10, 0, 0, 1].into()).is_some(),
            "others still get in"
        );
        held.pop();
        assert!(AtTheDoor::enter(&door, ip).is_some(), "room again");
        drop(held);
        assert!(door.lock().expect("lock").is_empty());
    }
}
