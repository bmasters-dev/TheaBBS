//! Keys for private messages on the wire (e2e.md §7, M4 step 4.7). The
//! server stores public keys and a locked backup it cannot open; all of
//! it travels on channel 0.

use serde::{Deserialize, Serialize};

/// A member's public keys.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicKeys {
    /// The age recipient, `age1pq…`.
    pub enc: String,
    /// The Ed25519 verifying key, 32 bytes.
    #[serde(with = "serde_bytes")]
    pub sign: Vec<u8>,
}

/// The caller's own keys as the board has them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MyKeys {
    /// Guests and callers not logged in have no keys.
    pub allowed: bool,
    pub keys: Option<PublicKeys>,
    /// The locked backup, when there is one.
    #[serde(default, with = "serde_bytes")]
    pub backup: Option<Vec<u8>>,
}
