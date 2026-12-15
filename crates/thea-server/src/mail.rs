//! Mail the board writes (e2e.md §1, M4 step 4.8): sealed to the
//! recipient, unsigned, labeled "from the system". Someone with no keys
//! yet gets it when they make them.

use crate::board::{Board, Live};
use thea_e2e::PublicKeys;
use thea_e2e::letter::{Letter, seal_system};
use thea_rtext::{Block, Doc, Run};
use tracing::{info, warn};

/// A plain-text body as a rich-text document: one paragraph per line.
pub fn body(text: &str) -> Vec<u8> {
    Doc::new(
        text.lines()
            .map(|l| Block::Para {
                align: Default::default(),
                runs: vec![Run::plain(l)],
            })
            .collect(),
    )
    .to_cbor()
}

/// Seals and delivers board-written mail to a member now, or keeps it
/// until they have keys.
pub async fn system_mail(board: &Board, user: i64, username: &str, subject: &str, body: &[u8]) {
    let store = &board.store;
    match store.current_keys(user).await {
        Ok(Some((enc, sign))) => {
            let from = board.config.board.name.clone();
            let letter = Letter {
                from: from.clone(),
                to: vec![username.to_string()],
                subject: subject.to_string(),
                body: body.to_vec(),
                at: thea_store::now(),
                attachments: Vec::new(),
            };
            let sealed = match seal_system(&letter, &[PublicKeys { enc, sign }]) {
                Ok(s) => s,
                Err(e) => return warn!(to = %username, "sealing system mail: {e}"),
            };
            match store
                .send_mail(None, &from, &[(user, username.to_string())], &sealed)
                .await
            {
                Ok(_) => {
                    info!(to = %username, "system mail sent");
                    board.post_user(Some(user), &Live::Mail { from });
                }
                Err(e) => warn!(to = %username, "storing system mail: {e}"),
            }
        }
        Ok(None) => {
            if let Err(e) = store.wait_mail(user, subject, body).await {
                warn!(to = %username, "keeping system mail: {e}");
            }
        }
        Err(e) => warn!(to = %username, "keys for system mail: {e}"),
    }
}

/// Delivers what waited for a member's keys.
pub async fn deliver_waiting(board: &Board, user: i64, username: &str) {
    let Ok(waiting) = board.store.waiting_mail(user).await else {
        return;
    };
    for w in waiting {
        system_mail(board, user, username, &w.subject, &w.body).await;
        // Sent or waiting again (with fresh keys gone): either way this
        // copy is done.
        let _ = board.store.drop_waiting_mail(w.id).await;
    }
}
