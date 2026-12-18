#![allow(clippy::unwrap_used)]
//! Every message survives the trip through CBOR and frames, and the
//! evolution rules of protocol.md §4 hold.

use serde::{Deserialize, Serialize};
use thea_proto::msg::*;
use thea_proto::{Inbox, Outbox};
use thea_screen::Rgba;
use thea_screen::resolve::{AssetHash, RBackground, RItem, ResolvedScreen};
use thea_screen::types::{Cache, Transition};

fn screen() -> ResolvedScreen {
    ResolvedScreen {
        title: "Main".into(),
        canvas: (1920, 1080),
        background: RBackground::Solid(Rgba(0, 0, 0x40, 255)),
        margin: None,
        cache: Cache::default(),
        transition: Transition::Fade,
        transition_ms: Some(400),
        menus: Vec::new(),
        items: vec![RItem::Dots {
            points: vec![(1, 2), (3, 4)],
            color: Rgba(255, 255, 255, 255),
        }],
    }
}

fn h(b: u8) -> AssetHash {
    AssetHash([b; 32])
}

fn trip<T: Serialize + for<'de> Deserialize<'de> + PartialEq + std::fmt::Debug>(m: &T, channel: u32) {
    let bytes = encode(m).unwrap();
    let mut out = Outbox::new();
    out.push(channel, &bytes, true).unwrap();
    let mut wire = Vec::new();
    while let Some(f) = out.next_frame() {
        wire.extend(f);
    }
    let got = Inbox::new().feed(&wire).unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].0, channel);
    let back: T = decode(&got[0].1).unwrap();
    assert_eq!(&back, m);
}

#[test]
fn every_message_round_trips() {
    let to_server = [
        ToServer::Hello {
            protocol: PROTOCOL,
            terminal: "thea-term 0.1.0".into(),
            os: "linux".into(),
            languages: vec!["en".into()],
            window: (1280, 800),
            scale: 1.25,
            token: Some("t".into()),
            resume: None,
        },
        ToServer::Ping,
        ToServer::Pong,
        ToServer::Bye { reason: "bye".into() },
        ToServer::Pressed {
            hash: h(1),
            control: 3,
        },
        ToServer::Key {
            hash: h(1),
            key: "F2".into(),
        },
        ToServer::Menu {
            hash: h(1),
            control: 9,
        },
        ToServer::Submit {
            hash: h(1),
            control: 2,
            fields: vec![(0, FieldValue::Text("Ann".into())), (1, FieldValue::On(true))],
        },
        ToServer::Navigate(Nav::Jump("games".into())),
        ToServer::Resize {
            width: 1920,
            height: 1080,
            scale: 2.0,
        },
        ToServer::GetAsset { hash: h(7) },
        ToServer::Answer { dialog: 4, yes: true },
        ToServer::CloseSlot { channel: 5 },
        ToServer::PopOut { channel: 5 },
    ];
    for m in &to_server {
        trip(
            m,
            if matches!(m, ToServer::Hello { .. }) {
                CONTROL
            } else {
                SCREEN
            },
        );
    }
    let to_terminal = [
        ToTerminal::Welcome {
            protocol: PROTOCOL,
            board: "Castle BBS".into(),
            min_terminal: "0.1.0".into(),
            update_hint: None,
        },
        ToTerminal::SignedIn {
            user: "Ann".into(),
            token: Some("x".into()),
            resume: "r".into(),
        },
        ToTerminal::Resumed { resume: "r2".into() },
        ToTerminal::Ping,
        ToTerminal::Pong,
        ToTerminal::Bye {
            reason: "later".into(),
        },
        ToTerminal::OpenSlot {
            channel: 1,
            kind: SlotKind::Screen,
            title: "Castle BBS".into(),
            place: None,
        },
        ToTerminal::OpenSlot {
            channel: 5,
            kind: SlotKind::AddOn,
            title: "Trivia".into(),
            place: Some("trivia".into()),
        },
        ToTerminal::PlaceSlot {
            channel: 5,
            place: None,
        },
        ToTerminal::CloseSlot { channel: 4 },
        ToTerminal::ShowScreen {
            hash: screen_hash(&screen()).unwrap(),
            screen: Box::new(screen()),
        },
        ToTerminal::ShowCached { hash: h(2) },
        ToTerminal::PatchScreen {
            hash: h(2),
            patches: vec![
                Patch::Select { control: 1, on: true },
                Patch::SetText {
                    item: 0,
                    text: "Bye".into(),
                },
                Patch::Repaint,
            ],
        },
        ToTerminal::Asset {
            hash: h(3),
            offset: 0,
            total: 3,
            data: vec![1, 2, 3],
        },
        ToTerminal::AssetMissing { hash: h(3) },
        ToTerminal::Dialog {
            id: 1,
            kind: DialogKind::Confirm("Sign out?".into()),
        },
    ];
    for m in &to_terminal {
        trip(m, SCREEN);
    }
}

#[test]
fn hashes_are_byte_strings_and_screens_hash_stably() {
    // 32 bytes as one CBOR byte string: a 2-byte head plus the bytes.
    assert_eq!(encode(&h(9)).unwrap().len(), 34);
    assert_eq!(screen_hash(&screen()).unwrap(), screen_hash(&screen()).unwrap());
    let mut other = screen();
    other.title = "Other".into();
    assert_ne!(screen_hash(&screen()).unwrap(), screen_hash(&other).unwrap());
}

/// A future version of Hello, with a field this build does not know.
#[derive(Serialize)]
enum FutureToServer {
    Hello {
        protocol: (u16, u16),
        terminal: String,
        window: (u32, u32),
        color_depth: u32,
    },
    Teleport {
        to: String,
    },
}

#[test]
fn evolution_rules_hold() {
    // New fields are ignored and missing ones take their defaults.
    let newer = FutureToServer::Hello {
        protocol: (1, 5),
        terminal: "thea-term 9".into(),
        window: (800, 600),
        color_depth: 24,
    };
    match decode::<ToServer>(&encode(&newer).unwrap()).unwrap() {
        ToServer::Hello {
            protocol,
            scale,
            token,
            languages,
            ..
        } => {
            assert_eq!(protocol, (1, 5));
            assert_eq!(scale, 1.0);
            assert!(token.is_none() && languages.is_empty());
            assert!(compatible(protocol));
            assert_eq!(agreed_minor(protocol), PROTOCOL.1);
        }
        other => panic!("{other:?}"),
    }
    // An unknown kind is an error, which the receiver treats as "unknown".
    let unknown = FutureToServer::Teleport { to: "moon".into() };
    assert!(decode::<ToServer>(&encode(&unknown).unwrap()).is_err());
    assert!(!compatible((2, 0)));
}

#[test]
fn secrets_are_marked() {
    assert!(
        ToServer::Submit {
            hash: h(0),
            control: 0,
            fields: vec![]
        }
        .secret()
    );
    assert!(!ToServer::Ping.secret());
    assert!(
        ToTerminal::SignedIn {
            user: "a".into(),
            token: None,
            resume: "r".into()
        }
        .secret()
    );
}
