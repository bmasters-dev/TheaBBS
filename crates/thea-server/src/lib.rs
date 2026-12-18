//! The TheaBBS server (docs/architecture.md, docs/protocol.md).
//!
//! M2 (plan-m2.md §2.3): TLS listener and greeter, sign-ins, the screen
//! engine, keepalive and resume. Everything else on a screen answers
//! "not on this board yet".

pub mod access;
pub mod activity;
pub mod addon_project;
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

/// The board makes its own certificate and key when both are missing. With
/// one of the two gone it can't tell whether the other is its own or one
/// from an authority, so it says which file is missing and what to do
/// (the security test's S7).
fn certificate_pair(cert: &std::path::Path, key: &std::path::Path) -> Result<(), String> {
    match (cert.exists(), key.exists()) {
        (true, false) => Err(format!(
            "the certificate's key {} is missing (the certificate {} is there). If the board made its own certificate, delete {} as well and start the board again: it makes a new pair, and members see the \"key has changed\" warning once. If the certificate is from an authority, put its key back.",
            key.display(),
            cert.display(),
            cert.display()
        )),
        (false, true) => Err(format!(
            "the certificate {} is missing (its key {} is there). If the board made its own, delete {} as well and start the board again: it makes a new pair, and members see the \"key has changed\" warning once. If it is from an authority, put the certificate back.",
            cert.display(),
            key.display(),
            key.display()
        )),
        _ => Ok(()),
    }
}

/// Opens the database (making it if needed), loads or makes the certificate,
/// and starts listening on every configured address. `listen` overrides the
/// file's addresses (tests use port 0).
pub async fn start(config: Config, listen: Option<Vec<SocketAddr>>) -> Result<Running, String> {
    let database = config.path(&config.paths.database);
    if !database.exists() {
        // A typo in [paths] database would otherwise start an empty board
        // without a word (the guide test's A21).
        tracing::warn!(
            "there was no database at {}: starting a new, empty board there. If this board had members, stop it and check [paths] database in thea-server.toml.",
            database.display()
        );
    }
    let store = thea_store::Store::open(&database)
        .await
        .map_err(|e| format!("database: {e}"))?;
    let (cert, key) = (
        config.path(&config.paths.certificate),
        config.path(&config.paths.key),
    );
    certificate_pair(&cert, &key)?;
    let tls = thea_net::tls::load_or_make(&cert, &key, &config.server.names)
        .map_err(|e| format!("certificate ({} and {}): {e}", cert.display(), key.display()))?;
    for p in screen_check::setup_problems(&config) {
        tracing::warn!("{p}");
    }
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

#[cfg(test)]
mod tests {
    #[test]
    fn half_a_certificate_pair_names_the_missing_file() {
        let d = tempfile::tempdir().expect("dir");
        let (cert, key) = (d.path().join("cert.pem"), d.path().join("key.pem"));
        assert_eq!(
            super::certificate_pair(&cert, &key),
            Ok(()),
            "both missing: made anew"
        );
        std::fs::write(&cert, "x").expect("cert");
        let e = super::certificate_pair(&cert, &key).expect_err("key missing");
        assert!(e.contains("key.pem is missing"), "{e}");
        std::fs::write(&key, "x").expect("key");
        assert_eq!(super::certificate_pair(&cert, &key), Ok(()));
        std::fs::remove_file(&cert).expect("rm");
        let e = super::certificate_pair(&cert, &key).expect_err("cert missing");
        assert!(e.contains("cert.pem is missing"), "{e}");
    }
}
