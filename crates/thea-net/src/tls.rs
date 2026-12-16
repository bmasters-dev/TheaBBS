//! Certificates and TLS settings (protocol.md §2, D-08).
//!
//! The server makes a self-signed certificate at first start. The terminal
//! pins the certificate's public key the first time it sees it, as SSH does,
//! and refuses (loudly) if it ever changes.
//!
//! A board with a real certificate for its name (Let's Encrypt and the
//! like) is checked the usual way, against the authorities the computer
//! trusts, and not pinned, since such certificates are renewed with new
//! keys (D-08, #20). Only boards without one are pinned.

use crate::conn::NetError;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, WebPkiSupportedAlgorithms, aws_lc_rs};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, ServerConfig, SignatureScheme};
use std::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// A server's public key fingerprint: BLAKE3 of its SubjectPublicKeyInfo.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Pin(pub [u8; 32]);

impl fmt::Debug for Pin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Pin({self})")
    }
}

impl fmt::Display for Pin {
    /// Hex in groups of four, the way people read fingerprints out loud.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, pair) in self.0.chunks(2).enumerate() {
            if i > 0 {
                f.write_str(":")?;
            }
            write!(f, "{:02x}{:02x}", pair[0], pair.get(1).copied().unwrap_or(0))?;
        }
        Ok(())
    }
}

impl Pin {
    pub fn of(cert: &CertificateDer<'_>) -> Result<Pin, NetError> {
        let ee = webpki::EndEntityCert::try_from(cert)
            .map_err(|e| NetError::Tls(format!("bad certificate: {e}")))?;
        Ok(Pin(
            *blake3::hash(ee.subject_public_key_info().as_ref()).as_bytes()
        ))
    }

    pub fn parse(s: &str) -> Option<Pin> {
        let hex: String = s.chars().filter(|c| c.is_ascii_hexdigit()).collect();
        if hex.len() != 64 {
            return None;
        }
        let mut out = [0u8; 32];
        for (i, b) in out.iter_mut().enumerate() {
            *b = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
        }
        Some(Pin(out))
    }
}

fn provider() -> Arc<CryptoProvider> {
    Arc::new(aws_lc_rs::default_provider())
}

/// Makes a self-signed certificate for these names; returns PEM certificate
/// and PEM private key.
pub fn self_signed(names: &[String]) -> Result<(String, String), NetError> {
    let ck = rcgen::generate_simple_self_signed(names.to_vec()).map_err(|e| NetError::Tls(e.to_string()))?;
    Ok((ck.cert.pem(), ck.signing_key.serialize_pem()))
}

/// Reads the certificate and key, making them first if neither exists.
/// The key file is written readable by its owner only.
pub fn load_or_make(cert: &Path, key: &Path, names: &[String]) -> Result<Arc<ServerConfig>, NetError> {
    if !cert.exists() && !key.exists() {
        let (c, k) = self_signed(names)?;
        for p in [cert, key] {
            if let Some(dir) = p.parent() {
                std::fs::create_dir_all(dir)?;
            }
        }
        std::fs::write(cert, c)?;
        write_private(key, k.as_bytes())?;
    }
    server_config(&std::fs::read(cert)?, &std::fs::read(key)?)
}

/// The key's mode: its owner's alone, or its group's too in a shared board
/// folder (set-group-ID, D-86), as `thea_store::private_mode` decides.
#[cfg(unix)]
fn private_mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    let shared = path
        .parent()
        .and_then(|d| std::fs::metadata(d).ok())
        .is_some_and(|m| m.permissions().mode() & 0o2000 != 0);
    if shared { 0o660 } else { 0o600 }
}

#[cfg(unix)]
fn write_private(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(private_mode(path))
        .open(path)?;
    f.write_all(data)
}

#[cfg(not(unix))]
fn write_private(path: &Path, data: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, data)
}

/// TLS 1.3 only, from PEM certificate chain and key.
pub fn server_config(cert_pem: &[u8], key_pem: &[u8]) -> Result<Arc<ServerConfig>, NetError> {
    use rustls::pki_types::pem::PemObject;
    let certs = CertificateDer::pem_slice_iter(cert_pem)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| NetError::Tls(format!("certificate: {e}")))?;
    let key = PrivateKeyDer::from_pem_slice(key_pem).map_err(|e| NetError::Tls(format!("key: {e}")))?;
    let config = ServerConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| NetError::Tls(e.to_string()))?
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|e| NetError::Tls(e.to_string()))?;
    Ok(Arc::new(config))
}

/// The pin of the certificate in a PEM file, for showing to the admin.
pub fn pin_of_pem(cert_pem: &[u8]) -> Result<Pin, NetError> {
    use rustls::pki_types::pem::PemObject;
    let cert =
        CertificateDer::from_pem_slice(cert_pem).map_err(|e| NetError::Tls(format!("certificate: {e}")))?;
    Pin::of(&cert)
}

/// When the first certificate in a PEM file runs out, in seconds since
/// 1970 (UTC); `None` if it can't be read. Read straight from the DER, so
/// the board can warn of a certificate that ran out or soon will (S12).
pub fn not_after_of_pem(cert_pem: &[u8]) -> Option<i64> {
    use rustls::pki_types::pem::PemObject;
    let cert = CertificateDer::from_pem_slice(cert_pem).ok()?;
    not_after(&cert)
}

/// A DER element: its tag, its contents, and what follows it.
fn der(b: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&tag, rest) = b.split_first()?;
    let (&first, rest) = rest.split_first()?;
    let (len, rest) = if first < 0x80 {
        (first as usize, rest)
    } else {
        let n = (first & 0x7f) as usize;
        if n == 0 || n > 4 || rest.len() < n {
            return None;
        }
        let len = rest[..n].iter().fold(0usize, |a, &d| (a << 8) | d as usize);
        (len, &rest[n..])
    };
    (rest.len() >= len).then(|| (tag, &rest[..len], &rest[len..]))
}

fn not_after(cert: &[u8]) -> Option<i64> {
    let (_, certificate, _) = der(cert)?;
    let (_, tbs, _) = der(certificate)?;
    let mut rest = tbs;
    // [0] version, if there; then serial, signature algorithm, issuer.
    let (tag, _, after) = der(rest)?;
    if tag == 0xa0 {
        rest = after;
    }
    for _ in 0..3 {
        rest = der(rest)?.2;
    }
    let (_, validity, _) = der(rest)?;
    // notBefore, then notAfter.
    let (_, _, after) = der(validity)?;
    let (tag, time, _) = der(after)?;
    let text = std::str::from_utf8(time).ok()?;
    let digits = |s: &str| s.parse::<i64>().ok();
    let (year, rest) = match tag {
        0x17 => {
            let y = digits(text.get(0..2)?)?;
            (if y < 50 { 2000 + y } else { 1900 + y }, text.get(2..)?)
        }
        0x18 => (digits(text.get(0..4)?)?, text.get(4..)?),
        _ => return None,
    };
    let field = |i: usize| rest.get(i..i + 2).and_then(digits);
    let (month, day, hour, minute, second) = (field(0)?, field(2)?, field(4)?, field(6)?, field(8)?);
    // Days since 1970 from a civil date (Howard Hinnant's algorithm).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hour * 3600 + minute * 60 + second)
}

/// Checks a server's certificate by name first; failing that, against a
/// pinned key, or learns the key if none is pinned.
pub struct PinVerifier {
    expected: Option<Pin>,
    /// The key the server showed, whether or not it was accepted.
    seen: Mutex<Option<Pin>>,
    /// Checks a certificate for the dialed name against trusted authorities.
    named: Option<Arc<dyn ServerCertVerifier>>,
    /// The certificate passed that check: nothing to pin.
    by_name: AtomicBool,
    algorithms: WebPkiSupportedAlgorithms,
}

impl fmt::Debug for PinVerifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PinVerifier")
            .field("expected", &self.expected)
            .field("seen", &self.seen)
            .field("by_name", &self.by_name)
            .finish_non_exhaustive()
    }
}

impl PinVerifier {
    pub fn seen(&self) -> Option<Pin> {
        *self.seen.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Whether the board's certificate checked out for its name, so it is
    /// trusted the usual way and is not to be pinned.
    pub fn by_name(&self) -> bool {
        self.by_name.load(Ordering::Relaxed)
    }
}

impl ServerCertVerifier for PinVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let pin = Pin::of(end_entity).map_err(|e| rustls::Error::General(e.to_string()))?;
        *self.seen.lock().unwrap_or_else(|e| e.into_inner()) = Some(pin);
        // A remembered key that doesn't match is always the red warning,
        // even when the new certificate is valid for the name: a lapsed or
        // taken-over name gets a valid certificate easily, and the member
        // would hand over their sign-in without a word (the end-of-M11
        // test's S1, #126). Trusting the new key moves the board to being
        // checked by name, with the member's say-so.
        if let Some(p) = self.expected
            && p != pin
        {
            return Err(rustls::Error::General(KEY_CHANGED.into()));
        }
        // A certificate valid for the name it was dialed by: trusted the
        // usual way, whatever key a renewal gives it later.
        if let Some(v) = &self.named
            && v.verify_server_cert(end_entity, intermediates, server_name, ocsp, now)
                .is_ok()
        {
            self.by_name.store(true, Ordering::Relaxed);
            return Ok(ServerCertVerified::assertion());
        }
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        // Only TLS 1.3 is offered.
        Err(rustls::Error::PeerIncompatible(
            rustls::PeerIncompatible::Tls12NotOffered,
        ))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

/// The error text when a pinned key does not match.
pub const KEY_CHANGED: &str = "the board's key has changed";

/// A client configuration that checks a certificate by name against the
/// authorities this computer trusts, and otherwise pins `expected`, or
/// learns the key when it is `None`. Read the key that was shown, and
/// whether it was checked by name, from the verifier afterwards.
pub fn client_config(expected: Option<Pin>) -> Result<(Arc<ClientConfig>, Arc<PinVerifier>), NetError> {
    // Without the computer's list of authorities, every board is pinned,
    // as before: safe, only noisier when a named board renews.
    let named = rustls_platform_verifier::Verifier::new(provider())
        .ok()
        .map(|v| Arc::new(v) as Arc<dyn ServerCertVerifier>);
    client_config_with(expected, named)
}

/// [`client_config`] with the name check given (tests use their own
/// authority).
pub fn client_config_with(
    expected: Option<Pin>,
    named: Option<Arc<dyn ServerCertVerifier>>,
) -> Result<(Arc<ClientConfig>, Arc<PinVerifier>), NetError> {
    let provider = provider();
    let verifier = Arc::new(PinVerifier {
        expected,
        seen: Mutex::new(None),
        named,
        by_name: AtomicBool::new(false),
        algorithms: provider.signature_verification_algorithms,
    });
    let config = ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| NetError::Tls(e.to_string()))?
        .dangerous()
        .with_custom_certificate_verifier(verifier.clone())
        .with_no_client_auth();
    Ok((Arc::new(config), verifier))
}

#[cfg(test)]
mod expiry {
    use super::*;

    #[test]
    fn reads_when_a_certificate_runs_out() {
        let mut params = rcgen::CertificateParams::new(vec!["board.example".to_string()]).expect("params");
        params.not_after = rcgen::date_time_ymd(2027, 3, 1);
        let key = rcgen::KeyPair::generate().expect("key");
        let cert = params.self_signed(&key).expect("cert");
        // 2027-03-01 00:00:00 UTC.
        assert_eq!(not_after_of_pem(cert.pem().as_bytes()), Some(1_803_859_200));
        params.not_after = rcgen::date_time_ymd(2051, 7, 15);
        let cert = params.self_signed(&key).expect("cert");
        assert_eq!(not_after_of_pem(cert.pem().as_bytes()), Some(2_572_992_000));
        assert_eq!(not_after_of_pem(b"not a certificate"), None);
    }
}
