//! Private chat (`e2e.md` §5, M4 step 4.9): one Olm session (a double
//! ratchet, `vodozemac`) between two callers who are both online, made
//! fresh for each chat and dropped when it ends.
//!
//! The handshake goes through the board's relay in two messages, each
//! signed with the caller's long-term signing key (4.7), so the board can
//! neither read the talk nor stand in the middle unnoticed:
//!
//! 1. The answerer makes Olm keys and sends an [`Offer`]: its identity key
//!    and one one-time key, signed.
//! 2. The caller who paged checks the signature, opens an outbound session
//!    and sends an [`Open`]: its identity key, signed together with the
//!    answerer's one-time key (so an old `Open` can't be replayed), and the
//!    session's first message.
//!
//! After that both sides hold a [`Talk`] and exchange [`Sealed`] lines.
//! Everything travels as one CBOR [`Wire`] value the board relays as bytes.

use crate::{E2eError, Identity, PublicKeys, Result};
use serde::{Deserialize, Serialize};
use vodozemac::Curve25519PublicKey;
use vodozemac::olm::{Account, OlmMessage, Session, SessionConfig};

/// Signatures cover this first.
const SIGNED: &[u8] = b"RetroBBS private chat v1\0";
/// What the first Olm message says.
const HELLO: &[u8] = b"hello";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    #[serde(with = "serde_bytes")]
    pub identity: [u8; 32],
    #[serde(with = "serde_bytes")]
    pub one_time: [u8; 32],
    #[serde(with = "serde_bytes")]
    pub sig: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Open {
    #[serde(with = "serde_bytes")]
    pub identity: [u8; 32],
    #[serde(with = "serde_bytes")]
    pub sig: Vec<u8>,
    pub first: Sealed,
}

/// One Olm message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sealed {
    pub kind: u8,
    #[serde(with = "serde_bytes")]
    pub body: Vec<u8>,
}

/// Everything one terminal relays to the other.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Wire {
    Offer(Offer),
    Open(Open),
    Line(Sealed),
    /// This side gave up on the handshake, so the other stops waiting.
    /// Not signed: anyone in the middle could send it, but could as well
    /// just drop the messages, so it gives nothing away.
    GaveUp,
}

impl Wire {
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        ciborium::into_writer(self, &mut out).map_err(|e| E2eError::Encrypt(e.to_string()))?;
        Ok(out)
    }

    pub fn from_bytes(b: &[u8]) -> Result<Wire> {
        ciborium::from_reader(b).map_err(|_| E2eError::Damaged)
    }
}

fn signed(what: &[u8], identity: &[u8; 32], one_time: &[u8; 32]) -> Vec<u8> {
    let mut m = SIGNED.to_vec();
    m.extend_from_slice(what);
    m.extend_from_slice(identity);
    m.extend_from_slice(one_time);
    m
}

fn check(peer: &PublicKeys, message: &[u8], sig: &[u8]) -> Result<()> {
    let sig: [u8; 64] = sig.try_into().map_err(|_| E2eError::BadSignature)?;
    if crate::verify(peer, message, &sig) {
        Ok(())
    } else {
        Err(E2eError::BadSignature)
    }
}

fn seal_with(session: &mut Session, plain: &[u8]) -> Result<Sealed> {
    let (kind, body) = session
        .encrypt(plain)
        .map_err(|e| E2eError::Encrypt(e.to_string()))?
        .to_parts();
    Ok(Sealed {
        kind: u8::try_from(kind).map_err(|_| E2eError::Damaged)?,
        body,
    })
}

/// The answerer's side until the [`Open`] comes.
pub struct Answerer {
    account: Account,
    one_time: [u8; 32],
}

impl std::fmt::Debug for Answerer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Answerer")
    }
}

impl Answerer {
    /// Fresh Olm keys and the signed offer to send.
    pub fn new(me: &Identity) -> (Answerer, Offer) {
        let mut account = Account::new();
        account.generate_one_time_keys(1);
        let one_time = account
            .one_time_keys()
            .into_values()
            .next()
            .map(|k| k.to_bytes())
            .unwrap_or([0; 32]);
        account.mark_keys_as_published();
        let identity = account.curve25519_key().to_bytes();
        let sig = me.sign(&signed(b"offer", &identity, &one_time)).to_vec();
        (
            Answerer { account, one_time },
            Offer {
                identity,
                one_time,
                sig,
            },
        )
    }

    /// Checks the caller's `Open` against their signing key (`peer`).
    pub fn accept(mut self, open: &Open, peer: &PublicKeys) -> Result<Talk> {
        check(peer, &signed(b"open", &open.identity, &self.one_time), &open.sig)?;
        let OlmMessage::PreKey(first) =
            OlmMessage::from_parts(usize::from(open.first.kind), &open.first.body)
                .map_err(|_| E2eError::Damaged)?
        else {
            return Err(E2eError::Damaged);
        };
        let theirs = Curve25519PublicKey::from_bytes(open.identity);
        let made = self
            .account
            .create_inbound_session(SessionConfig::version_1(), theirs, &first)
            .map_err(|_| E2eError::NotForYou)?;
        if made.plaintext != HELLO {
            return Err(E2eError::Damaged);
        }
        Ok(Talk {
            session: made.session,
        })
    }
}

/// The paging caller's side: checks the answerer's offer, opens the
/// session, and returns what to send back.
pub fn start(me: &Identity, offer: &Offer, peer: &PublicKeys) -> Result<(Talk, Open)> {
    check(
        peer,
        &signed(b"offer", &offer.identity, &offer.one_time),
        &offer.sig,
    )?;
    let account = Account::new();
    let mut session = account
        .create_outbound_session(
            SessionConfig::version_1(),
            Curve25519PublicKey::from_bytes(offer.identity),
            Curve25519PublicKey::from_bytes(offer.one_time),
        )
        .map_err(|_| E2eError::BadPublicKeys)?;
    let identity = account.curve25519_key().to_bytes();
    let sig = me.sign(&signed(b"open", &identity, &offer.one_time)).to_vec();
    let first = seal_with(&mut session, HELLO)?;
    Ok((Talk { session }, Open { identity, sig, first }))
}

/// An open private chat.
pub struct Talk {
    session: Session,
}

impl std::fmt::Debug for Talk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Talk")
    }
}

impl Talk {
    pub fn seal(&mut self, plain: &[u8]) -> Result<Sealed> {
        seal_with(&mut self.session, plain)
    }

    pub fn open(&mut self, s: &Sealed) -> Result<Vec<u8>> {
        let m = OlmMessage::from_parts(usize::from(s.kind), &s.body).map_err(|_| E2eError::Damaged)?;
        self.session.decrypt(&m).map_err(|_| E2eError::NotForYou)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn two_callers_talk_both_ways() {
        let (ann, bob) = (Identity::generate().unwrap(), Identity::generate().unwrap());
        // Bob was paged and answers with an offer; Ann opens.
        let (answer, offer) = Answerer::new(&bob);
        let (mut a, open) = start(&ann, &offer, &bob.public()).unwrap();
        let mut b = answer.accept(&open, &ann.public()).unwrap();
        for i in 0..5 {
            let s = a.seal(format!("ann {i}").as_bytes()).unwrap();
            assert_eq!(b.open(&s).unwrap(), format!("ann {i}").as_bytes());
            let s = b.seal(format!("bob {i}").as_bytes()).unwrap();
            assert_eq!(a.open(&s).unwrap(), format!("bob {i}").as_bytes());
        }
        // A line can't be opened twice (the ratchet has moved on).
        let s = a.seal(b"once").unwrap();
        assert!(b.open(&s).is_ok());
        assert!(b.open(&s).is_err());
    }

    #[test]
    fn someone_in_the_middle_is_caught() {
        let (ann, bob, mallory) = (
            Identity::generate().unwrap(),
            Identity::generate().unwrap(),
            Identity::generate().unwrap(),
        );
        // Mallory answers in Bob's place with her own keys.
        let (_, offer) = Answerer::new(&mallory);
        assert!(matches!(
            start(&ann, &offer, &bob.public()),
            Err(E2eError::BadSignature)
        ));
        // Or opens in Ann's place.
        let (answer, offer) = Answerer::new(&bob);
        let (_, open) = start(&mallory, &offer, &bob.public()).unwrap();
        assert!(matches!(
            answer.accept(&open, &ann.public()),
            Err(E2eError::BadSignature)
        ));
    }

    #[test]
    fn an_old_open_cant_be_replayed_to_a_new_offer() {
        let (ann, bob) = (Identity::generate().unwrap(), Identity::generate().unwrap());
        let (_, offer) = Answerer::new(&bob);
        let (_, old) = start(&ann, &offer, &bob.public()).unwrap();
        let (fresh, _) = Answerer::new(&bob);
        assert!(fresh.accept(&old, &ann.public()).is_err());
    }

    #[test]
    fn wire_round_trips() {
        let w = Wire::Line(Sealed {
            kind: 1,
            body: vec![1, 2, 3],
        });
        assert_eq!(Wire::from_bytes(&w.to_bytes().unwrap()).unwrap(), w);
    }
}
