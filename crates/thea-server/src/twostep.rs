//! Two-step sign-in (accounts.md §2, D-18, D-34): six-digit codes from an
//! authenticator app (TOTP, RFC 6238), the secret sealed with the board's
//! key before it is stored, and the QR code the set-up screen shows.

use chacha20poly1305::XChaCha20Poly1305;
use chacha20poly1305::aead::{Aead, Key, KeyInit, Payload};
use hmac::{Hmac, Mac};
use sha1::Sha1;
use std::fmt;
use std::path::Path;
use thea_store::{Store, StoreError, User};

/// Board setting: who must use two-step sign-in (a JSON string).
pub const REQUIRE_TWO_STEP: &str = "board.require_two_step";
/// Bytes in a secret: 160 bits, as RFC 4226 recommends.
pub const SECRET_LEN: usize = 20;
/// Seconds per code.
pub const STEP: i64 = 30;
const DIGITS: u32 = 6;
/// Sealed secrets start with this byte, so the format can change later.
const SEALED_V1: u8 = 1;
const NONCE_LEN: usize = 24;
const KEY_LEN: usize = 32;

/// Who must use two-step sign-in (`require_two_step`, D-18).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Required {
    None,
    Admins,
    Everyone,
}

impl Required {
    pub const DEFAULT: Required = Required::None;

    pub fn word(self) -> &'static str {
        match self {
            Required::None => "none",
            Required::Admins => "admins",
            Required::Everyone => "everyone",
        }
    }

    pub fn parse(s: &str) -> Option<Required> {
        match s.trim().to_ascii_lowercase().as_str() {
            "none" | "off" => Some(Required::None),
            // `admins` is the word before D-83.
            "admins" | "sysops" => Some(Required::Admins),
            "everyone" | "all" => Some(Required::Everyone),
            _ => None,
        }
    }

    pub fn explain(self) -> &'static str {
        match self {
            Required::None => "two-step sign-in is up to each member",
            Required::Admins => "admins must use two-step sign-in",
            Required::Everyone => "every member must use two-step sign-in",
        }
    }

    /// Whether this user must have it.
    pub fn applies(self, user: &User) -> bool {
        match self {
            Required::None => false,
            Required::Admins => user.flags.iter().any(|f| f == thea_store::templates::ADMIN_FLAG),
            Required::Everyone => true,
        }
    }
}

impl fmt::Display for Required {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.word())
    }
}

pub async fn required(store: &Store) -> Required {
    let v = store.setting(REQUIRE_TWO_STEP).await.ok().flatten();
    crate::facts::json_string(v.as_deref())
        .and_then(|s| Required::parse(&s))
        .unwrap_or(Required::DEFAULT)
}

pub async fn set_required(store: &Store, r: Required) -> Result<(), StoreError> {
    store
        .set_setting(REQUIRE_TWO_STEP, &format!("{:?}", r.word()))
        .await
}

// ----- codes --------------------------------------------------------------

pub fn new_secret() -> Result<[u8; SECRET_LEN], String> {
    let mut s = [0u8; SECRET_LEN];
    getrandom::fill(&mut s).map_err(|e| format!("no random numbers: {e}"))?;
    Ok(s)
}

/// HOTP (RFC 4226) with `digits` digits.
fn hotp(secret: &[u8], counter: u64, digits: u32) -> u32 {
    #[allow(clippy::expect_used)]
    let mut mac = <Hmac<Sha1> as KeyInit>::new_from_slice(secret).expect("HMAC takes a key of any length");
    mac.update(&counter.to_be_bytes());
    let h = mac.finalize().into_bytes();
    let offset = usize::from(h[h.len() - 1] & 0x0f);
    let bin = u32::from_be_bytes([h[offset] & 0x7f, h[offset + 1], h[offset + 2], h[offset + 3]]);
    bin % 10u32.pow(digits)
}

/// The time step a moment falls in.
pub fn step_at(unix: i64) -> i64 {
    unix.div_euclid(STEP)
}

/// The six-digit code for a step, as the app shows it.
pub fn code(secret: &[u8], step: i64) -> String {
    format!("{:06}", hotp(secret, step.max(0) as u64, DIGITS))
}

/// The step a typed code belongs to: now, or one step either side, to
/// allow for a phone's clock and the time taken to type it.
pub fn matching_step(secret: &[u8], typed: &str, now: i64) -> Option<i64> {
    let typed: String = typed.chars().filter(|c| !c.is_whitespace()).collect();
    if typed.len() != DIGITS as usize || !typed.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let now = step_at(now);
    [now, now - 1, now + 1].into_iter().find(|&s| {
        // Compare every digit, so the time taken says nothing about the code.
        let want = code(secret, s);
        want.bytes()
            .zip(typed.bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
    })
}

/// RFC 4648 base32 without padding: what an authenticator app takes.
pub fn base32(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut out = String::new();
    let (mut buffer, mut bits) = (0u32, 0u32);
    for &b in bytes {
        buffer = (buffer << 8) | u32::from(b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(char::from(ALPHABET[((buffer >> bits) & 31) as usize]));
        }
    }
    if bits > 0 {
        out.push(char::from(ALPHABET[((buffer << (5 - bits)) & 31) as usize]));
    }
    out
}

/// The secret for typing in: base32 in groups of four.
pub fn for_typing(secret: &[u8]) -> String {
    let b = base32(secret);
    b.as_bytes()
        .chunks(4)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The `otpauth://` link the QR code holds (the Key Uri Format the apps use).
pub fn otpauth_uri(issuer: &str, account: &str, secret: &[u8]) -> String {
    let issuer = percent(issuer);
    format!(
        "otpauth://totp/{issuer}:{}?secret={}&issuer={issuer}&algorithm=SHA1&digits={DIGITS}&period={STEP}",
        percent(account),
        base32(secret)
    )
}

fn percent(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// A QR code as a PNG: black on white, eight pixels a module, with the
/// four-module quiet border the standard asks for.
pub fn qr_png(text: &str) -> Result<Vec<u8>, String> {
    use qrcodegen::{QrCode, QrCodeEcc};
    const SCALE: i32 = 8;
    const BORDER: i32 = 4;
    let qr = QrCode::encode_text(text, QrCodeEcc::Medium).map_err(|e| format!("QR code: {e:?}"))?;
    let side = (qr.size() + 2 * BORDER) * SCALE;
    let mut pixels = Vec::with_capacity((side * side) as usize);
    for y in 0..side {
        for x in 0..side {
            let dark = qr.get_module(x / SCALE - BORDER, y / SCALE - BORDER);
            pixels.push(if dark { 0u8 } else { 255 });
        }
    }
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, side as u32, side as u32);
        e.set_color(png::ColorType::Grayscale);
        e.set_depth(png::BitDepth::Eight);
        let mut w = e.write_header().map_err(|e| format!("QR image: {e}"))?;
        w.write_image_data(&pixels)
            .map_err(|e| format!("QR image: {e}"))?;
    }
    Ok(out)
}

// ----- the board's key ----------------------------------------------------

/// The key two-step secrets are sealed with, so a copy of the database
/// alone does not give them away (data-model.md §3.2).
pub struct SecretKey(Key<XChaCha20Poly1305>);

impl fmt::Debug for SecretKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretKey(..)")
    }
}

impl SecretKey {
    /// Reads the key file, or makes one (owner-only) if there is none.
    pub fn load_or_create(path: &Path) -> Result<SecretKey, String> {
        let shown = path.display();
        match std::fs::read_to_string(path) {
            Ok(text) => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let mode = std::fs::metadata(path)
                        .map_err(|e| format!("{shown}: {e}"))?
                        .permissions()
                        .mode();
                    // Its owner's alone, or a shared board's group's too
                    // (D-86): never anyone else's.
                    let allowed = thea_store::private_mode(path);
                    if mode & 0o777 & !allowed != 0 {
                        return Err(format!(
                            "{shown} can be read by other people on this computer; run: chmod {allowed:o} {shown}"
                        ));
                    }
                }
                let bytes =
                    unhex(text.trim()).ok_or_else(|| format!("{shown} is not a key this board made"))?;
                let key: [u8; KEY_LEN] = bytes
                    .try_into()
                    .map_err(|_| format!("{shown} is not a key this board made"))?;
                Ok(SecretKey(key.into()))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let mut key = [0u8; KEY_LEN];
                getrandom::fill(&mut key).map_err(|e| format!("no random numbers: {e}"))?;
                if let Some(dir) = path.parent() {
                    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                }
                let mut o = std::fs::OpenOptions::new();
                o.write(true).create_new(true);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::OpenOptionsExt;
                    o.mode(thea_store::private_mode(path));
                }
                let mut f = o.open(path).map_err(|e| format!("{shown}: {e}"))?;
                let text: String = key.iter().map(|b| format!("{b:02x}")).collect();
                std::io::Write::write_all(&mut f, format!("{text}\n").as_bytes())
                    .map_err(|e| format!("{shown}: {e}"))?;
                tracing::info!(file = %shown, "made the key for two-step secrets");
                Ok(SecretKey(key.into()))
            }
            Err(e) => Err(format!("{shown}: {e}")),
        }
    }

    /// Seals a secret for one account: it will not open for another.
    pub fn seal(&self, user_id: i64, secret: &[u8]) -> Result<Vec<u8>, String> {
        let mut nonce = [0u8; NONCE_LEN];
        getrandom::fill(&mut nonce).map_err(|e| format!("no random numbers: {e}"))?;
        let sealed = XChaCha20Poly1305::new(&self.0)
            .encrypt(
                &nonce.into(),
                Payload {
                    msg: secret,
                    aad: &user_id.to_be_bytes(),
                },
            )
            .map_err(|_| "the secret could not be sealed".to_string())?;
        let mut out = vec![SEALED_V1];
        out.extend_from_slice(&nonce);
        out.extend(sealed);
        Ok(out)
    }

    pub fn open(&self, user_id: i64, sealed: &[u8]) -> Result<Vec<u8>, String> {
        let wrong = || "the two-step secret does not open with this board's key".to_string();
        let (&version, rest) = sealed.split_first().ok_or_else(wrong)?;
        if version != SEALED_V1 || rest.len() < NONCE_LEN {
            return Err(wrong());
        }
        let (nonce, body) = rest.split_at(NONCE_LEN);
        let nonce: [u8; NONCE_LEN] = nonce.try_into().map_err(|_| wrong())?;
        XChaCha20Poly1305::new(&self.0)
            .decrypt(
                &nonce.into(),
                Payload {
                    msg: body,
                    aad: &user_id.to_be_bytes(),
                },
            )
            .map_err(|_| wrong())
    }
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    const RFC_SECRET: &[u8] = b"12345678901234567890";

    #[test]
    fn rfc_6238_sha1_vectors() {
        // RFC 6238 appendix B, SHA-1 column (eight digits).
        for (t, want) in [
            (59, 94287082),
            (1111111109, 7081804),
            (1111111111, 14050471),
            (1234567890, 89005924),
            (2000000000, 69279037),
            (20000000000, 65353130),
        ] {
            assert_eq!(hotp(RFC_SECRET, (t / STEP) as u64, 8), want, "t = {t}");
        }
        // Six digits are the last six.
        assert_eq!(code(RFC_SECRET, step_at(59)), "287082");
        assert_eq!(code(RFC_SECRET, step_at(1111111109)), "081804");
    }

    #[test]
    fn rfc_4226_hotp_vectors() {
        let want = [
            755224, 287082, 359152, 969429, 338314, 254676, 287922, 162583, 399871, 520489,
        ];
        for (i, w) in want.into_iter().enumerate() {
            assert_eq!(hotp(RFC_SECRET, i as u64, 6), w);
        }
    }

    #[test]
    fn one_step_either_side() {
        let now = 1_000_000_000;
        let s = step_at(now);
        for d in [-1, 0, 1] {
            assert_eq!(
                matching_step(RFC_SECRET, &code(RFC_SECRET, s + d), now),
                Some(s + d)
            );
        }
        for d in [-2, 2] {
            let c = code(RFC_SECRET, s + d);
            if (-1..=1).all(|e| code(RFC_SECRET, s + e) != c) {
                assert_eq!(matching_step(RFC_SECRET, &c, now), None);
            }
        }
        let c = code(RFC_SECRET, s);
        assert_eq!(
            matching_step(RFC_SECRET, &format!("{} {}", &c[..3], &c[3..]), now),
            Some(s)
        );
        assert_eq!(matching_step(RFC_SECRET, "12345", now), None);
        assert_eq!(matching_step(RFC_SECRET, "abcdef", now), None);
    }

    #[test]
    fn base32_matches_rfc_4648() {
        assert_eq!(base32(b""), "");
        assert_eq!(base32(b"f"), "MY");
        assert_eq!(base32(b"fo"), "MZXQ");
        assert_eq!(base32(b"foo"), "MZXW6");
        assert_eq!(base32(b"foob"), "MZXW6YQ");
        assert_eq!(base32(b"fooba"), "MZXW6YTB");
        assert_eq!(base32(b"foobar"), "MZXW6YTBOI");
        assert_eq!(base32(RFC_SECRET), "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
        assert_eq!(for_typing(b"fooba"), "MZXW 6YTB");
    }

    #[test]
    fn uri_and_qr() {
        let u = otpauth_uri("Castle BBS", "Ann & Co", RFC_SECRET);
        assert!(u.starts_with("otpauth://totp/Castle%20BBS:Ann%20%26%20Co?secret=GEZD"));
        assert!(u.contains("&issuer=Castle%20BBS&"));
        let png = qr_png(&u).unwrap();
        assert_eq!(&png[1..4], b"PNG");
        // Read it back the way a phone's camera would.
        let mut reader = png::Decoder::new(std::io::Cursor::new(&png)).read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut pixels).unwrap();
        let (w, h) = (info.width as usize, info.height as usize);
        let mut img = rqrr::PreparedImage::prepare_from_greyscale(w, h, |x, y| pixels[y * w + x]);
        let grids = img.detect_grids();
        assert_eq!(grids.len(), 1);
        assert_eq!(grids[0].decode().unwrap().1, u);
    }

    #[test]
    fn sealed_secrets_open_only_for_their_account() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keys/secret.key");
        let key = SecretKey::load_or_create(&path).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let sealed = key.seal(7, RFC_SECRET).unwrap();
        assert!(!sealed.windows(RFC_SECRET.len()).any(|w| w == RFC_SECRET));
        let again = SecretKey::load_or_create(&path).unwrap();
        assert_eq!(again.open(7, &sealed).unwrap(), RFC_SECRET);
        assert!(again.open(8, &sealed).is_err());
        let mut bent = sealed.clone();
        let last = bent.len() - 1;
        bent[last] ^= 1;
        assert!(again.open(7, &bent).is_err());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
            assert!(
                SecretKey::load_or_create(&path)
                    .unwrap_err()
                    .contains("chmod 600")
            );
        }
    }

    /// In a shared board folder (D-86) the board's group reads the key
    /// too; anyone else still may not.
    #[cfg(unix)]
    #[test]
    fn a_shared_boards_key_is_its_groups() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let keys = dir.path().join("keys");
        std::fs::create_dir(&keys).unwrap();
        std::fs::set_permissions(&keys, std::fs::Permissions::from_mode(0o2770)).unwrap();
        let path = keys.join("secret.key");
        SecretKey::load_or_create(&path).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o660);
        assert!(SecretKey::load_or_create(&path).is_ok());
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o664)).unwrap();
        assert!(
            SecretKey::load_or_create(&path)
                .unwrap_err()
                .contains("chmod 660")
        );
    }
}
