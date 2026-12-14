//! Private mail (`e2e.md` §4, M4 step 4.8): a letter is signed with the
//! sender's signing key, then encrypted with age to every recipient and to
//! the sender. The server stores the envelope and cannot open it.
//!
//! Mail the board itself writes (`seal_system`) is encrypted the same way
//! but not signed: nobody's key vouches for it, and the terminal labels it
//! "from the system".

use crate::{E2eError, Identity, PublicKeys, Result};
use serde::{Deserialize, Serialize};
use std::io::Read;
use zeroize::Zeroizing;

/// What a letter says. Everything here is hidden from the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Letter {
    /// The sender's handle, as they wrote it.
    pub from: String,
    /// The recipients' handles.
    pub to: Vec<String>,
    pub subject: String,
    /// A rich-text document in its CBOR form (`content.md` §1).
    #[serde(with = "serde_bytes")]
    pub body: Vec<u8>,
    /// When it was written, seconds since 1970 (the server keeps its own).
    pub at: i64,
    /// Files sent with it (M5 step 5.7): each sealed with a key of its
    /// own, which is here and nowhere else.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<Attachment>,
}

/// A file sent with a letter: what the board stores is `hash`'s bytes,
/// sealed with `key` (`crate::attachment`).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attachment {
    /// The file's name, as the sender had it.
    pub name: String,
    /// Its size before sealing.
    pub size: u64,
    /// BLAKE3 of the sealed file, as the board keeps it.
    #[serde(with = "serde_bytes")]
    pub hash: Vec<u8>,
    /// The key that opens it (an age hybrid secret key).
    pub key: String,
}

impl std::fmt::Debug for Attachment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the key.
        f.debug_struct("Attachment")
            .field("name", &self.name)
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

/// Who vouches for an opened letter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Signer {
    /// Signed, and the signature checks out with this signing key. Whether
    /// the key is really the sender's is the terminal's to check against
    /// what it remembers ([`crate::Contacts`]).
    Key(Vec<u8>),
    /// Written by the board, unsigned.
    System,
}

/// An opened letter and who vouches for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    pub letter: Letter,
    pub signer: Signer,
}

/// What travels inside the encryption.
#[derive(Serialize, Deserialize)]
struct Inner {
    v: u8,
    #[serde(with = "serde_bytes")]
    letter: Vec<u8>,
    /// Empty for system mail.
    #[serde(with = "serde_bytes")]
    sign_key: Vec<u8>,
    #[serde(with = "serde_bytes")]
    sig: Vec<u8>,
}

/// Signatures cover this, then the letter, so a signature on a letter is
/// never mistaken for one on anything else.
const SIGNED: &[u8] = b"RetroBBS letter v1\0";

fn signed_bytes(letter: &[u8]) -> Vec<u8> {
    let mut m = SIGNED.to_vec();
    m.extend_from_slice(letter);
    m
}

fn cbor<T: Serialize>(t: &T) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    ciborium::into_writer(t, &mut out).map_err(|e| E2eError::Encrypt(e.to_string()))?;
    Ok(out)
}

fn encrypt(plain: &[u8], to: &[&PublicKeys]) -> Result<Vec<u8>> {
    let recipients: Vec<age::pq::Recipient> = to.iter().map(|k| k.recipient()).collect::<Result<_>>()?;
    let boxed: Vec<&dyn age::Recipient> = recipients.iter().map(|r| r as &dyn age::Recipient).collect();
    let enc =
        age::Encryptor::with_recipients(boxed.into_iter()).map_err(|e| E2eError::Encrypt(e.to_string()))?;
    let mut out = Vec::new();
    let mut w = enc
        .wrap_output(&mut out)
        .map_err(|e| E2eError::Encrypt(e.to_string()))?;
    std::io::Write::write_all(&mut w, plain).map_err(|e| E2eError::Encrypt(e.to_string()))?;
    w.finish().map_err(|e| E2eError::Encrypt(e.to_string()))?;
    Ok(out)
}

/// Seals a letter from `sender` to `to`; the sender can always open their
/// own copy, so it need not be in `to`.
pub fn seal(letter: &Letter, sender: &Identity, to: &[PublicKeys]) -> Result<Vec<u8>> {
    let bytes = cbor(letter)?;
    let inner = Inner {
        v: 1,
        sig: sender.sign(&signed_bytes(&bytes)).to_vec(),
        sign_key: sender.public().sign,
        letter: bytes,
    };
    let me = sender.public();
    let mut all: Vec<&PublicKeys> = vec![&me];
    all.extend(to.iter().filter(|k| **k != me));
    encrypt(&Zeroizing::new(cbor(&inner)?), &all)
}

/// Seals a letter the board writes, to one or more callers.
pub fn seal_system(letter: &Letter, to: &[PublicKeys]) -> Result<Vec<u8>> {
    let inner = Inner {
        v: 1,
        letter: cbor(letter)?,
        sign_key: Vec::new(),
        sig: Vec::new(),
    };
    encrypt(&cbor(&inner)?, &to.iter().collect::<Vec<_>>())
}

/// Opens a letter addressed to (or sent by) `me`. A signature that does
/// not check out is [`E2eError::BadSignature`]: the letter is not shown.
pub fn open(envelope: &[u8], me: &Identity) -> Result<Opened> {
    let d = age::Decryptor::new_buffered(envelope).map_err(|_| E2eError::Damaged)?;
    let mut r = d
        .decrypt(std::iter::once(me.age_identity() as &dyn age::Identity))
        .map_err(|_| E2eError::NotForYou)?;
    let mut plain = Zeroizing::new(Vec::new());
    r.read_to_end(&mut plain).map_err(|_| E2eError::Damaged)?;
    let inner: Inner = ciborium::from_reader(plain.as_slice()).map_err(|_| E2eError::Damaged)?;
    let letter: Letter = ciborium::from_reader(inner.letter.as_slice()).map_err(|_| E2eError::Damaged)?;
    if inner.sign_key.is_empty() && inner.sig.is_empty() {
        return Ok(Opened {
            letter,
            signer: Signer::System,
        });
    }
    let keys = PublicKeys {
        enc: String::new(),
        sign: inner.sign_key.clone(),
    };
    let sig: [u8; 64] = inner
        .sig
        .as_slice()
        .try_into()
        .map_err(|_| E2eError::BadSignature)?;
    if !crate::verify(&keys, &signed_bytes(&inner.letter), &sig) {
        return Err(E2eError::BadSignature);
    }
    Ok(Opened {
        letter,
        signer: Signer::Key(inner.sign_key),
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn letter(from: &str, to: &[&str]) -> Letter {
        Letter {
            from: from.into(),
            to: to.iter().map(|s| s.to_string()).collect(),
            subject: "Lunch".into(),
            body: b"rich text".to_vec(),
            at: 1_800_000_000,
            attachments: Vec::new(),
        }
    }

    #[test]
    fn a_letter_opens_for_its_recipients_and_its_sender_only() {
        let (sam, pat, ann, eve) = (
            Identity::generate().unwrap(),
            Identity::generate().unwrap(),
            Identity::generate().unwrap(),
            Identity::generate().unwrap(),
        );
        let l = letter("Sam", &["Pat", "Ann"]);
        let env = seal(&l, &sam, &[pat.public(), ann.public()]).unwrap();
        for who in [&sam, &pat, &ann] {
            let o = open(&env, who).unwrap();
            assert_eq!(o.letter, l);
            assert_eq!(o.signer, Signer::Key(sam.public().sign));
        }
        assert_eq!(open(&env, &eve).unwrap_err(), E2eError::NotForYou);
    }

    #[test]
    fn a_forged_signature_is_refused() {
        let (sam, pat, mallory) = (
            Identity::generate().unwrap(),
            Identity::generate().unwrap(),
            Identity::generate().unwrap(),
        );
        // Mallory signs with her key but claims Sam's.
        let bytes = cbor(&letter("Sam", &["Pat"])).unwrap();
        let inner = Inner {
            v: 1,
            sig: mallory.sign(&signed_bytes(&bytes)).to_vec(),
            sign_key: sam.public().sign,
            letter: bytes,
        };
        let env = encrypt(&cbor(&inner).unwrap(), &[&pat.public()]).unwrap();
        assert_eq!(open(&env, &pat).unwrap_err(), E2eError::BadSignature);
    }

    #[test]
    fn system_mail_is_unsigned() {
        let pat = Identity::generate().unwrap();
        let l = letter("Lantern BBS", &["Pat"]);
        let env = seal_system(&l, &[pat.public()]).unwrap();
        assert_eq!(
            open(&env, &pat).unwrap(),
            Opened {
                letter: l,
                signer: Signer::System
            }
        );
    }
}
