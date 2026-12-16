//! `thea-server [path/to/thea-server.toml]`: runs a board until Ctrl+C or SIGTERM.

use std::path::PathBuf;
use tracing::{error, info, warn};

const SYSTEM_CONFIG: &str = "/etc/theabbs/thea-server.toml";

#[tokio::main]
async fn main() -> std::process::ExitCode {
    thea_server::shared_files::share_with_group();
    // `debug` is for the board's own steps: the database library's every
    // query would drown them, unless asked for by name (THEABBS_LOG=debug,sqlx=debug).
    let wanted = std::env::var("THEABBS_LOG").unwrap_or_else(|_| "info".into());
    let wanted = if wanted.contains("sqlx") {
        wanted
    } else {
        format!("{wanted},sqlx=warn")
    };
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_new(&wanted)
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info,sqlx=warn")),
        )
        // Colors only on a terminal, not in a log file (#54).
        .with_ansi(std::io::IsTerminal::is_terminal(&std::io::stdout()))
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--version" || a == "-V") {
        println!("thea-server {}", env!("CARGO_PKG_VERSION"));
        return std::process::ExitCode::SUCCESS;
    }
    let path = match args.as_slice() {
        [] => PathBuf::from(SYSTEM_CONFIG),
        // The board folder works too, as with thea-admin and thea-conf.
        [p] if std::path::Path::new(p).is_dir() => PathBuf::from(p).join("thea-server.toml"),
        [p] if !p.starts_with('-') => PathBuf::from(p),
        _ => {
            eprintln!(
                "usage: thea-server [board folder or path/to/thea-server.toml]   (default {SYSTEM_CONFIG})"
            );
            return std::process::ExitCode::from(2);
        }
    };
    let config = match thea_server::config::Config::load(&path) {
        Ok(c) => c,
        Err(e) => {
            error!("{e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    // One server per board, and none while a restore replaces its files.
    let _lock = match thea_server::lock::hold(&config.dir) {
        Ok(l) => l,
        Err(e) => {
            error!("{e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let name = config.board.name.clone();
    let cert = config.path(&config.paths.certificate);
    let running = match thea_server::start(config, None).await {
        Ok(r) => r,
        Err(e) => {
            error!("{e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    if let Ok(pem) = std::fs::read(&cert)
        && let Ok(pin) = thea_net::tls::pin_of_pem(&pem)
    {
        info!("board key: {pin}");
        // A certificate that ran out, or soon will (S12): members whose
        // terminals check it by name are then refused.
        if let Some(end) = thea_net::tls::not_after_of_pem(&pem) {
            let left = end - thea_store::now();
            let days = left.div_euclid(86_400);
            if left <= 0 {
                warn!(
                    "the board's certificate ({}) ran out {} day(s) ago: terminals that check it by name refuse the board. Renew it, then start the board again.",
                    cert.display(),
                    -left / 86_400
                );
            } else if days < 14 {
                warn!(
                    "the board's certificate ({}) runs out in {days} day(s). Renew it, then start the board again.",
                    cert.display()
                );
            }
        }
    }
    info!(board = %name, addresses = ?running.addresses, "listening");
    // Asked now: a terminal that has hung up no longer says it is one.
    let window = {
        use std::io::IsTerminal;
        (std::io::stdout().is_terminal(), std::io::stderr().is_terminal())
    };
    if wait_for_stop().await {
        // Its window closed: what would go to it now has nowhere to go, and
        // a failed write must not stop the board from closing cleanly.
        quiet_a_closed_window(window);
    }
    info!("stopping");
    // Bytes on their way are confirmed, and charged, before the database
    // closes: nothing more is sent, and a moment is given for the answers.
    running.board.stop_sending();
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    // Add-ons save what they keep in their shutdown, before it closes.
    running.board.addons.stop_all().await;
    running.board.store.close().await;
    std::process::ExitCode::SUCCESS
}

/// Points standard output and error at `/dev/null` where they were the
/// window that has just closed. A log file is left as it is.
fn quiet_a_closed_window((stdout, stderr): (bool, bool)) {
    let Ok(null) = std::fs::OpenOptions::new().write(true).open("/dev/null") else {
        return;
    };
    if stdout {
        let _ = rustix::stdio::dup2_stdout(&null);
    }
    if stderr {
        let _ = rustix::stdio::dup2_stderr(&null);
    }
}

/// Waits for Ctrl+C, SIGTERM or a hang-up; true for a hang-up.
async fn wait_for_stop() -> bool {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        // A hang-up is the window the board runs in closing: closing it is
        // the admin's clear way to stop the board, so it stops cleanly.
        if let (Ok(mut term), Ok(mut hangup)) =
            (signal(SignalKind::terminate()), signal(SignalKind::hangup()))
        {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = term.recv() => {}
                _ = hangup.recv() => return true,
            }
            return false;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
    false
}
