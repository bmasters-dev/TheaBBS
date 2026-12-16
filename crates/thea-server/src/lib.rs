//! The TheaBBS server (docs/architecture.md, docs/protocol.md).
//!
//! M2 (plan-m2.md §2.3): TLS listener and greeter, sign-ins, the screen
//! engine, keepalive and resume. Everything else on a screen answers
//! "not on this board yet".

pub mod access;
pub mod activity;
pub mod addons;
pub mod amounts;
pub mod backup;
pub mod board;
pub mod config;
pub mod documents;
pub mod expiry;
pub mod facts;
pub mod files;
pub mod form;
pub mod forums;
pub mod join;
pub mod listing;
pub mod live;
pub mod lock;
pub mod mail;
pub mod media;
pub mod publish;
pub mod removal;
pub mod remove_areas;
pub mod scheduler;
pub mod screen_check;
pub mod server;
pub mod session;
pub mod shared_files;
pub mod starter;
pub mod stats;
pub mod twostep;
pub mod update;
pub mod words;

use board::Board;
use config::Config;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;

/// A server that is listening.
#[derive(Debug)]
pub struct Running {
    pub board: Arc<Board>,
    pub addresses: Vec<SocketAddr>,
}

/// Opens the database (making it if needed), loads or makes the certificate,
/// and starts listening on every configured address. `listen` overrides the
/// file's addresses (tests use port 0).
pub async fn start(config: Config, listen: Option<Vec<SocketAddr>>) -> Result<Running, String> {
    let store = thea_store::Store::open(&config.path(&config.paths.database))
        .await
        .map_err(|e| format!("database: {e}"))?;
    let tls = thea_net::tls::load_or_make(
        &config.path(&config.paths.certificate),
        &config.path(&config.paths.key),
        &config.server.names,
    )
    .map_err(|e| format!("certificate: {e}"))?;
    let secret_key = twostep::SecretKey::load_or_create(&config.path(&config.paths.secret_key))
        .map_err(|e| format!("two-step key: {e}"))?;
    let addresses = listen.unwrap_or_else(|| config.server.listen.clone());
    let board = Arc::new(Board::new(config, store, tls, secret_key));
    // Before the first member, so a local-only board never lets one through.
    board.refresh_access().await;
    if !board.local_only() {
        tracing::info!("{}", board::access_words(false));
    }
    let mut bound = Vec::new();
    for a in addresses {
        let l = TcpListener::bind(a)
            .await
            .map_err(|e| format!("listening on {a}: {e}"))?;
        bound.push(l.local_addr().map_err(|e| e.to_string())?);
        tokio::spawn(server::serve(board.clone(), l));
    }
    tokio::spawn(board.clone().watch_screens());
    tokio::spawn(scheduler::run(Arc::downgrade(&board)));
    tokio::spawn(addons::run(Arc::downgrade(&board)));
    Ok(Running {
        board,
        addresses: bound,
    })
}
