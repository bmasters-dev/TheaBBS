//! Keys for private messages (M4 step 4.7, e2e.md §7): the server keeps
//! each member's public keys and their locked backup, and hands out
//! others' public keys. It never sees a private key.

use super::Session;
use thea_proto::keys::{MyKeys, PublicKeys};
use thea_proto::msg::{CONTROL, ToTerminal};
use tracing::{info, warn};

/// At most this many handles in one `GetKeys`.
const MAX_USERNAMES: usize = 50;
/// The longest encryption key accepted, as text.
const MAX_KEY_TEXT: usize = 4096;

impl Session {
    /// The member behind this call; `None` for guests and before sign-in.
    pub(super) fn member(&self) -> Option<(i64, String)> {
        let u = self.user()?;
        (!self.guest).then(|| (u.id, u.username.clone()))
    }

    /// A member the admin has not approved yet (join mode `approval`).
    /// Screens only show Mail and Chat as closed; this keeps them closed.
    /// Read from the store: the admin may approve while the member is on.
    pub(super) async fn waiting_for_approval(&self) -> bool {
        let Some(u) = self.user() else { return false };
        if self.guest {
            return false;
        }
        match self.board.store.user(u.id).await {
            Ok(Some(now)) => !now.approved,
            _ => !u.approved,
        }
    }

    fn refuse_keys(&mut self, why: &str) {
        self.out.push((CONTROL, ToTerminal::KeysRefused(why.into())));
    }

    /// Sends the member their own keys and backup as the board has them.
    pub(super) async fn send_my_keys(&mut self) {
        let Some((id, _)) = self.member() else {
            return self.out.push((
                CONTROL,
                ToTerminal::MyKeys(MyKeys {
                    allowed: false,
                    keys: None,
                    backup: None,
                }),
            ));
        };
        let store = &self.board.store;
        let keys = store
            .current_keys(id)
            .await
            .ok()
            .flatten()
            .map(|(enc, sign)| PublicKeys { enc, sign });
        let backup = store.key_backup(id).await.ok().flatten();
        self.out.push((
            CONTROL,
            ToTerminal::MyKeys(MyKeys {
                allowed: true,
                keys,
                backup,
            }),
        ));
    }

    pub(super) async fn put_keys(&mut self, keys: PublicKeys) {
        let Some((id, username)) = self.member() else {
            return self.refuse_keys("Only members have keys.");
        };
        let check = thea_e2e::PublicKeys {
            enc: keys.enc.clone(),
            sign: keys.sign.clone(),
        };
        if keys.enc.len() > MAX_KEY_TEXT || check.check().is_err() {
            return self.refuse_keys("Those are not valid public keys.");
        }
        match self.board.store.put_keys(id, &keys.enc, &keys.sign).await {
            Ok(true) => {
                info!(user = %username, "new public keys");
                crate::mail::deliver_waiting(&self.board, id, &username).await;
            }
            Ok(false) => {}
            Err(e) => {
                warn!("storing keys: {e}");
                return self.refuse_keys("Your keys could not be kept just now.");
            }
        }
        self.send_my_keys().await;
    }

    pub(super) async fn put_key_backup(&mut self, blob: Vec<u8>) {
        let Some((id, username)) = self.member() else {
            return self.refuse_keys("Only members have keys.");
        };
        if blob.is_empty() {
            return self.refuse_keys("That key backup is empty.");
        }
        if let Err(e) = self.board.store.put_key_backup(id, &blob).await {
            warn!("storing a key backup: {e}");
            return self.refuse_keys("Your key backup could not be kept just now.");
        }
        info!(user = %username, "key backup stored");
        self.send_my_keys().await;
    }

    pub(super) async fn get_keys(&mut self, usernames: Vec<String>) {
        if self.member().is_none() {
            return self.refuse_keys("Only members have keys.");
        }
        if usernames.len() > MAX_USERNAMES {
            return self.hostile("too many usernames in GetKeys");
        }
        let store = &self.board.store;
        let mut keys = Vec::new();
        for h in usernames {
            match store.user_by_username(&h).await {
                Ok(Some(u)) => {
                    let k = store
                        .current_keys(u.id)
                        .await
                        .ok()
                        .flatten()
                        .map(|(enc, sign)| PublicKeys { enc, sign });
                    keys.push((u.username, k));
                }
                _ => keys.push((h, None)),
            }
        }
        self.out.push((CONTROL, ToTerminal::Keys { keys }));
    }
}
