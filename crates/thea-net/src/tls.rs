//! Certificates and TLS settings (protocol.md §2, D-08).
//!
//! The server makes a self-signed certificate at first start. The terminal
//! pins the certificate's public key the first time it sees it, as SSH does,
//! and refuses (loudly) if it ever changes.
//!
//! Boards with a real certificate for their domain are not checked by name
//! yet: for now every board is pinned (`ISSUES.md` #20).

use crate::conn::NetError;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, WebPkiSupportedAlgorithms, aws_lc_rs};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, ServerConfig, SignatureScheme};
use std::fmt;
use std::path::Path;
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

/// Checks a server against a pinned key, or learns the key if none is pinned.
#[derive(Debug)]
pub struct PinVerifier {
    expected: Option<Pin>,
    /// The key the server showed, whether or not it was accepted.
    seen: Mutex<Option<Pin>>,
    algorithms: WebPkiSupportedAlgorithms,
}

impl PinVerifier {
    pub fn seen(&self) -> Option<Pin> {
        *self.seen.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl ServerCertVerifier for PinVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let pin = Pin::of(end_entity).map_err(|e| rustls::Error::General(e.to_string()))?;
        *self.seen.lock().unwrap_or_else(|e| e.into_inner()) = Some(pin);
        match self.expected {
            Some(p) if p != pin => Err(rustls::Error::General(KEY_CHANGED.into())),
            _ => Ok(ServerCertVerified::assertion()),
        }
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

/// A client configuration that pins `expected`, or learns the key when it
/// is `None`. Read the key that was shown from the verifier afterwards.
pub fn client_config(expected: Option<Pin>) -> Result<(Arc<ClientConfig>, Arc<PinVerifier>), NetError> {
    let provider = provider();
    let verifier = Arc::new(PinVerifier {
        expected,
        seen: Mutex::new(None),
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
