//! Keys for end-to-end encrypted private messages (`e2e.md` §3, M4 step
//! 4.7). No I/O and no user interface: the terminal stores and asks.
//!
//! - [`Identity`]: a member's private keys for one board, an **age**
//!   hybrid post-quantum key (ML-KEM-768 with X25519, D-49) for
//!   encryption and an Ed25519 key for signing.
//! - [`make_backup`] / [`open_backup`]: the backup kept on the server,
//!   locked with the key passphrase (and, if asked, a recovery code), which
//!   the server never sees (D-37).
//! - [`lock_local`] / [`unlock_local`]: the copy kept on the member's
//!   computer, locked with the terminal's master key from the system
//!   keyring, or else with the key passphrase (D-48).
//! - [`Contacts`]: other members' public keys, remembered the first time
//!   and checked every time after.
//! - [`safety_number`]: the number two members compare by voice.
//! - [`letter`]: private mail, signed and sealed (M4 step 4.8).
//! - [`private`]: private chat, one Olm session per chat (M4 step 4.9).

pub mod attachment;
pub mod letter;
pub mod private;

use age::secrecy::{ExposeSecret, SecretString};
use ed25519_dalek::{Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use thiserror::Error;
use zeroize::Zeroizing;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum E2eError {
    #[error("no random numbers from the system")]
    Random,
    #[error("that passphrase or recovery code does not open these keys")]
    WrongSecret,
    #[error("these keys are locked with a passphrase")]
    NeedPassphrase,
    #[error("the keys are damaged or not TheaBBS keys")]
    Damaged,
    #[error("those are not valid public keys")]
    BadPublicKeys,
    #[error("could not encrypt: {0}")]
    Encrypt(String),
    #[error("this was not sealed for these keys")]
    NotForYou,
    #[error("the signature does not match the letter")]
    BadSignature,
    #[error("{0}")]
    File(String),
}

type Result<T> = std::result::Result<T, E2eError>;

/// How hard the passphrase lock works (scrypt's log₂ N). The standard is
/// age's own choice for a passphrase; tests use a light one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Work(pub u8);

impl Work {
    /// About a second on an ordinary computer.
    pub const STANDARD: Work = Work(18);
    /// For tests only.
    pub const LIGHT: Work = Work(10);
}

fn random<const N: usize>() -> Result<Zeroizing<[u8; N]>> {
    let mut b = Zeroizing::new([0u8; N]);
    getrandom::fill(b.as_mut()).map_err(|_| E2eError::Random)?;
    Ok(b)
}

// ----- keys ----------------------------------------------------------------

/// A member's public keys, as the server stores and hands them out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicKeys {
    /// The age recipient, `age1pq…` (hybrid ML-KEM-768 and X25519).
    pub enc: String,
    /// The Ed25519 verifying key.
    #[serde(with = "serde_bytes")]
    pub sign: Vec<u8>,
}

impl PublicKeys {
    fn recipient(&self) -> Result<age::pq::Recipient> {
        self.enc.parse().map_err(|_| E2eError::BadPublicKeys)
    }

    fn verifying(&self) -> Result<VerifyingKey> {
        let b: [u8; 32] = self
            .sign
            .as_slice()
            .try_into()
            .map_err(|_| E2eError::BadPublicKeys)?;
        VerifyingKey::from_bytes(&b).map_err(|_| E2eError::BadPublicKeys)
    }

    /// Whether both keys are well formed.
    pub fn check(&self) -> Result<()> {
        self.recipient()?;
        self.verifying()?;
        Ok(())
    }

    /// The bytes both keys are known by.
    fn bytes(&self) -> Vec<u8> {
        let mut b = self.enc.as_bytes().to_vec();
        b.push(0);
        b.extend_from_slice(&self.sign);
        b
    }
}

/// A member's private keys for one board.
pub struct Identity {
    enc: age::pq::Identity,
    sign: SigningKey,
}

impl fmt::Debug for Identity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Identity({})", self.public().enc)
    }
}

/// What a locked copy holds.
#[derive(Serialize, Deserialize)]
struct Secret {
    v: u8,
    enc: String,
    #[serde(with = "serde_bytes")]
    sign: Vec<u8>,
}

impl Identity {
    pub fn generate() -> Result<Identity> {
        let seed = random::<32>()?;
        Ok(Identity {
            enc: age::pq::Identity::generate(),
            sign: SigningKey::from_bytes(&seed),
        })
    }

    pub fn public(&self) -> PublicKeys {
        PublicKeys {
            enc: self.enc.to_public().to_string(),
            sign: self.sign.verifying_key().to_bytes().to_vec(),
        }
    }

    /// The age identity, for opening messages addressed to this member.
    pub fn age_identity(&self) -> &age::pq::Identity {
        &self.enc
    }

    pub fn sign(&self, message: &[u8]) -> [u8; 64] {
        self.sign.sign(message).to_bytes()
    }

    /// A second copy of the same keys, for slow work (locking with a
    /// passphrase) on another thread while this one stays in use.
    pub fn duplicate(&self) -> Result<Identity> {
        Identity::from_secret(&self.to_secret()?)
    }

    fn to_secret(&self) -> Result<Zeroizing<Vec<u8>>> {
        let s = Secret {
            v: 1,
            enc: self.enc.to_string().expose_secret().to_string(),
            sign: self.sign.to_bytes().to_vec(),
        };
        let mut out = Zeroizing::new(Vec::new());
        ciborium::into_writer(&s, &mut *out).map_err(|e| E2eError::Encrypt(e.to_string()))?;
        Ok(out)
    }

    fn from_secret(bytes: &[u8]) -> Result<Identity> {
        let s: Secret = ciborium::from_reader(bytes).map_err(|_| E2eError::Damaged)?;
        let enc = Zeroizing::new(s.enc);
        let sign = Zeroizing::new(s.sign);
        let seed: [u8; 32] = sign.as_slice().try_into().map_err(|_| E2eError::Damaged)?;
        Ok(Identity {
            enc: enc.parse().map_err(|_| E2eError::Damaged)?,
            sign: SigningKey::from_bytes(&seed),
        })
    }
}

/// Seals something only `me` can open again (a private chat's history,
/// kept on the member's computer, D-38).
pub fn seal_to_self(plain: &[u8], me: &Identity) -> Result<Vec<u8>> {
    age::encrypt(&me.enc.to_public(), plain).map_err(|e| E2eError::Encrypt(e.to_string()))
}

/// Opens what [`seal_to_self`] sealed.
pub fn open_own(sealed: &[u8], me: &Identity) -> Result<Zeroizing<Vec<u8>>> {
    age::decrypt(&me.enc, sealed)
        .map(Zeroizing::new)
        .map_err(|_| E2eError::NotForYou)
}

/// Whether `signature` is `keys`' signature of `message`.
pub fn verify(keys: &PublicKeys, message: &[u8], signature: &[u8; 64]) -> bool {
    keys.verifying().is_ok_and(|v| {
        v.verify_strict(message, &ed25519_dalek::Signature::from_bytes(signature))
            .is_ok()
    })
}

// ----- passphrase locks ------------------------------------------------------

fn lock_with(secret: &str, plain: &[u8], work: Work) -> Result<Vec<u8>> {
    let mut r = age::scrypt::Recipient::new(SecretString::from(secret.to_string()));
    r.set_work_factor(work.0);
    age::encrypt(&r, plain).map_err(|e| E2eError::Encrypt(e.to_string()))
}

fn open_with(secret: &str, locked: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    open_within(secret, locked, Work::STANDARD)
}

fn open_within(secret: &str, locked: &[u8], most: Work) -> Result<Zeroizing<Vec<u8>>> {
    let mut i = age::scrypt::Identity::new(SecretString::from(secret.to_string()));
    // A fixed limit: age's own guesses from how fast this computer is right
    // now, and a busy or slow computer would refuse our own files. Nothing we
    // write needs more; more could be a hostile file asking for gigabytes.
    i.set_max_work_factor(most.0);
    age::decrypt(&i, locked).map(Zeroizing::new).map_err(|e| match e {
        age::DecryptError::ExcessiveWork { .. } => E2eError::Damaged,
        _ => E2eError::WrongSecret,
    })
}

/// Why a key passphrase is too weak, or `None`. Long and varied enough to
/// stand an offline guessing attack on the server's copy.
pub fn passphrase_problem(p: &str) -> Option<&'static str> {
    let n = p.chars().count();
    let distinct = {
        let mut c: Vec<char> = p.to_lowercase().chars().collect();
        c.sort_unstable();
        c.dedup();
        c.len()
    };
    if n < 12 {
        Some("A key passphrase needs at least 12 characters; a few words make a good one.")
    } else if distinct < 6 {
        Some("That passphrase repeats itself too much.")
    } else if p.chars().all(|c| c.is_ascii_digit()) {
        Some("A key passphrase of digits only is too easy to guess.")
    } else {
        None
    }
}

/// Letters and digits that can't be mistaken for each other.
const CODE_ALPHABET: &[u8; 32] = b"ABCDEFGHJKMNPQRSTVWXYZ0123456789";

/// A new recovery code: 24 characters in groups of four (120 bits).
pub fn recovery_code() -> Result<String> {
    let bytes = random::<24>()?;
    let chars: Vec<char> = bytes
        .iter()
        .map(|b| char::from(CODE_ALPHABET[usize::from(b % 31)]))
        .collect();
    Ok(chars
        .chunks(4)
        .map(|c| c.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("-"))
}

/// A recovery code as typed: any case, dashes and spaces ignored, and
/// the letters people confuse read as the digits.
fn normal_code(s: &str) -> Option<String> {
    let c: String = s
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            'U' => 'V',
            c => c,
        })
        .collect();
    (c.len() == 24 && c.bytes().all(|b| CODE_ALPHABET.contains(&b))).then_some(c)
}

// ----- the server's backup ---------------------------------------------------

#[derive(Serialize, Deserialize)]
struct Backup {
    v: u8,
    #[serde(with = "serde_bytes")]
    by_passphrase: Vec<u8>,
    #[serde(default, with = "serde_bytes")]
    by_code: Option<Vec<u8>>,
}

/// The backup for the server: the keys locked with the key passphrase,
/// and with the recovery code too when there is one.
pub fn make_backup(id: &Identity, passphrase: &str, code: Option<&str>, work: Work) -> Result<Vec<u8>> {
    let secret = id.to_secret()?;
    let by_code = match code {
        Some(c) => Some(lock_with(
            &normal_code(c).ok_or(E2eError::WrongSecret)?,
            &secret,
            work,
        )?),
        None => None,
    };
    let b = Backup {
        v: 1,
        by_passphrase: lock_with(passphrase, &secret, work)?,
        by_code,
    };
    let mut out = Vec::new();
    ciborium::into_writer(&b, &mut out).map_err(|e| E2eError::Encrypt(e.to_string()))?;
    Ok(out)
}

/// Which secret opened a backup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opened {
    Passphrase,
    /// The recovery code: the member has likely forgotten the passphrase.
    Code,
}

/// Opens a backup with the key passphrase or the recovery code.
pub fn open_backup(blob: &[u8], secret: &str) -> Result<(Identity, Opened)> {
    let b: Backup = ciborium::from_reader(blob).map_err(|_| E2eError::Damaged)?;
    if let Ok(plain) = open_with(secret, &b.by_passphrase) {
        return Ok((Identity::from_secret(&plain)?, Opened::Passphrase));
    }
    if let (Some(locked), Some(code)) = (&b.by_code, normal_code(secret)) {
        return Ok((Identity::from_secret(&open_with(&code, locked)?)?, Opened::Code));
    }
    Err(E2eError::WrongSecret)
}

// ----- the copy on the member's computer -------------------------------------

/// What locks the copy on the member's computer.
#[derive(Debug, Clone, Copy)]
pub enum Lock<'a> {
    /// The terminal's master key, from the system keyring (`AGE-SECRET-KEY-PQ-1…`).
    Master(&'a str),
    /// The key passphrase, where there is no keyring.
    Passphrase(&'a str),
}

#[derive(Serialize, Deserialize)]
struct KeyFile {
    v: u8,
    /// Locked with the master key (else with the passphrase).
    master: bool,
    #[serde(with = "serde_bytes")]
    data: Vec<u8>,
}

/// A new master key for the system keyring (`AGE-SECRET-KEY-PQ-1…`).
pub fn master_key() -> Zeroizing<String> {
    Zeroizing::new(
        age::pq::Identity::generate()
            .to_string()
            .expose_secret()
            .to_string(),
    )
}

/// The keys locked for the member's computer.
pub fn lock_local(id: &Identity, lock: Lock<'_>, work: Work) -> Result<Vec<u8>> {
    let secret = id.to_secret()?;
    let (master, data) = match lock {
        Lock::Master(m) => {
            let i: age::pq::Identity = m.parse().map_err(|_| E2eError::Damaged)?;
            let data = age::encrypt(&i.to_public(), &secret).map_err(|e| E2eError::Encrypt(e.to_string()))?;
            (true, data)
        }
        Lock::Passphrase(p) => (false, lock_with(p, &secret, work)?),
    };
    let mut out = Vec::new();
    ciborium::into_writer(&KeyFile { v: 1, master, data }, &mut out)
        .map_err(|e| E2eError::Encrypt(e.to_string()))?;
    Ok(out)
}

/// Whether a computer's copy is locked with the master key.
pub fn locked_with_master(file: &[u8]) -> Result<bool> {
    let f: KeyFile = ciborium::from_reader(file).map_err(|_| E2eError::Damaged)?;
    Ok(f.master)
}

/// Opens the copy on the member's computer.
pub fn unlock_local(file: &[u8], lock: Lock<'_>) -> Result<Identity> {
    let f: KeyFile = ciborium::from_reader(file).map_err(|_| E2eError::Damaged)?;
    let plain = match (f.master, lock) {
        (true, Lock::Master(m)) => {
            let i: age::pq::Identity = m.parse().map_err(|_| E2eError::Damaged)?;
            Zeroizing::new(age::decrypt(&i, &f.data).map_err(|_| E2eError::WrongSecret)?)
        }
        (false, Lock::Passphrase(p)) => open_with(p, &f.data)?,
        (false, Lock::Master(_)) => return Err(E2eError::NeedPassphrase),
        (true, Lock::Passphrase(_)) => return Err(E2eError::WrongSecret),
    };
    Identity::from_secret(&plain)
}

// ----- contacts and safety numbers -------------------------------------------

/// What checking a contact's keys found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    /// The first time: remembered now.
    New,
    Same,
    /// Not what was remembered. Nothing changes until [`Contacts::accept`].
    Changed {
        was: PublicKeys,
    },
}

/// Other members' public keys on one board, by handle (any case).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contacts {
    keys: BTreeMap<String, PublicKeys>,
    /// Keys each contact had before, once accepted: letters they signed
    /// then are still theirs (older files have none).
    #[serde(default)]
    earlier: BTreeMap<String, Vec<PublicKeys>>,
}

impl Contacts {
    pub fn see(&mut self, username: &str, keys: &PublicKeys) -> Seen {
        match self.keys.get(&username.to_lowercase()) {
            None => {
                self.accept(username, keys);
                Seen::New
            }
            Some(k) if k == keys => Seen::Same,
            Some(k) => Seen::Changed { was: k.clone() },
        }
    }

    /// Takes a contact's new keys (after the member has been warned).
    pub fn accept(&mut self, username: &str, keys: &PublicKeys) {
        let h = username.to_lowercase();
        if let Some(old) = self.keys.insert(h.clone(), keys.clone())
            && old != *keys
        {
            let list = self.earlier.entry(h).or_default();
            if !list.contains(&old) {
                list.push(old);
            }
        }
    }

    /// Whether these keys were ever accepted for the contact: now, or
    /// before they changed.
    pub fn ever(&self, username: &str, keys: impl Fn(&PublicKeys) -> bool) -> bool {
        let h = username.to_lowercase();
        self.keys.get(&h).is_some_and(&keys) || self.earlier.get(&h).is_some_and(|l| l.iter().any(&keys))
    }

    pub fn get(&self, username: &str) -> Option<&PublicKeys> {
        self.keys.get(&username.to_lowercase())
    }
}

/// The safety number of two members: 60 digits in twelve groups of five,
/// the same whichever of the two asks.
pub fn safety_number(a: &PublicKeys, b: &PublicKeys) -> String {
    let (x, y) = if a.bytes() <= b.bytes() { (a, b) } else { (b, a) };
    let mut h = blake3::Hasher::new_derive_key("TheaBBS safety number v1");
    for k in [x, y] {
        let b = k.bytes();
        h.update(&(b.len() as u64).to_le_bytes());
        h.update(&b);
    }
    let mut out = [0u8; 60];
    h.finalize_xof().fill(&mut out);
    out.chunks(5)
        .map(|c| {
            let n = c.iter().fold(0u64, |n, b| (n << 8) | u64::from(*b));
            format!("{:05}", n % 100_000)
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn keys_are_made_and_sign() {
        let id = Identity::generate().unwrap();
        let p = id.public();
        assert!(p.enc.starts_with("age1pq"));
        p.check().unwrap();
        let sig = id.sign(b"hello");
        assert!(verify(&p, b"hello", &sig));
        assert!(!verify(&p, b"hullo", &sig));
        let other = Identity::generate().unwrap().public();
        assert!(!verify(&other, b"hello", &sig));
        assert_ne!(p, other);
        let bad = PublicKeys {
            enc: "age1nope".into(),
            sign: vec![0; 3],
        };
        assert_eq!(bad.check(), Err(E2eError::BadPublicKeys));
        // A duplicate is the same keys.
        let twin = id.duplicate().unwrap();
        assert_eq!(twin.public(), p);
        assert!(verify(&p, b"hello", &twin.sign(b"hello")));
    }

    #[test]
    fn a_backup_opens_with_the_passphrase_or_the_code_only() {
        let id = Identity::generate().unwrap();
        let code = recovery_code().unwrap();
        assert_eq!(code.len(), 29);
        let blob = make_backup(&id, "correct horse battery", Some(&code), Work::LIGHT).unwrap();
        assert_eq!(
            open_backup(&blob, "correct horse battery").unwrap().0.public(),
            id.public()
        );
        // The code as someone might type it.
        let typed = code.to_lowercase().replace('-', " ").replace('0', "o");
        let (back, how) = open_backup(&blob, &typed).unwrap();
        assert_eq!((back.public(), how), (id.public(), Opened::Code));
        assert_eq!(
            open_backup(&blob, "wrong horse battery").unwrap_err(),
            E2eError::WrongSecret
        );
        assert_eq!(open_backup(b"junk", "x").unwrap_err(), E2eError::Damaged);
        // Without a code, only the passphrase opens it.
        let blob = make_backup(&id, "correct horse battery", None, Work::LIGHT).unwrap();
        assert_eq!(open_backup(&blob, &code).unwrap_err(), E2eError::WrongSecret);
    }

    #[test]
    fn the_computers_copy_opens_with_its_lock() {
        let id = Identity::generate().unwrap();
        let m = master_key();
        let file = lock_local(&id, Lock::Master(&m), Work::LIGHT).unwrap();
        assert!(locked_with_master(&file).unwrap());
        assert_eq!(
            unlock_local(&file, Lock::Master(&m)).unwrap().public(),
            id.public()
        );
        let other = master_key();
        assert_eq!(
            unlock_local(&file, Lock::Master(&other)).unwrap_err(),
            E2eError::WrongSecret
        );
        let file = lock_local(&id, Lock::Passphrase("a long key passphrase"), Work::LIGHT).unwrap();
        // More work than anything we write is refused as damaged, however
        // fast the computer is.
        let heavy = lock_with("a long key passphrase", b"x", Work(Work::LIGHT.0 + 1)).unwrap();
        assert!(matches!(
            open_within("a long key passphrase", &heavy, Work::LIGHT),
            Err(E2eError::Damaged)
        ));
        assert!(open_within("a long key passphrase", &heavy, Work(Work::LIGHT.0 + 1)).is_ok());
        assert!(!locked_with_master(&file).unwrap());
        assert_eq!(
            unlock_local(&file, Lock::Master(&m)).unwrap_err(),
            E2eError::NeedPassphrase
        );
        assert_eq!(
            unlock_local(&file, Lock::Passphrase("a long key passphrase"))
                .unwrap()
                .public(),
            id.public()
        );
        assert_eq!(
            unlock_local(&file, Lock::Passphrase("not it at all")).unwrap_err(),
            E2eError::WrongSecret
        );
    }

    #[test]
    fn weak_passphrases_are_refused() {
        assert!(passphrase_problem("short").is_some());
        assert!(passphrase_problem("aaaaaaaaaaaaaaaa").is_some());
        assert!(passphrase_problem("123456789012345").is_some());
        assert_eq!(passphrase_problem("lantern by the harbor"), None);
    }

    #[test]
    fn a_changed_key_is_noticed() {
        let mut c = Contacts::default();
        let a = Identity::generate().unwrap().public();
        let b = Identity::generate().unwrap().public();
        assert_eq!(c.see("Pat", &a), Seen::New);
        assert_eq!(c.see("pat", &a), Seen::Same);
        assert_eq!(c.see("PAT", &b), Seen::Changed { was: a.clone() });
        assert_eq!(c.get("Pat"), Some(&a), "nothing changes until accepted");
        c.accept("Pat", &b);
        assert_eq!(c.see("Pat", &b), Seen::Same);
        // Letters signed with the keys Pat had before are still Pat's.
        assert!(c.ever("pat", |k| *k == a), "accepted before the change");
        assert!(c.ever("Pat", |k| *k == b));
        let x = Identity::generate().unwrap().public();
        assert!(!c.ever("Pat", |k| *k == x), "never accepted");
    }

    #[test]
    fn safety_numbers_match_on_both_sides() {
        let a = Identity::generate().unwrap().public();
        let b = Identity::generate().unwrap().public();
        let n = safety_number(&a, &b);
        assert_eq!(n, safety_number(&b, &a));
        assert_eq!(n.split(' ').count(), 12);
        assert!(
            n.split(' ')
                .all(|g| g.len() == 5 && g.bytes().all(|d| d.is_ascii_digit()))
        );
        let c = Identity::generate().unwrap().public();
        assert_ne!(n, safety_number(&a, &c));
    }
}
