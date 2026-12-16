//! Trust on first use, over a real loopback socket.

use std::sync::Arc;
use thea_net::tls::{self, KEY_CHANGED, Pin};
use thea_net::{Connection, connect};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

/// A one-connection echo server: answers each message with the same bytes.
async fn echo_server(config: Arc<rustls::ServerConfig>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let port = listener.local_addr().expect("addr").port();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let acceptor = TlsAcceptor::from(config.clone());
            tokio::spawn(async move {
                let Ok(tls) = acceptor.accept(tcp).await else {
                    return;
                };
                let mut c = Connection::new(tls);
                while let Ok(Some((ch, bytes))) = c.recv().await {
                    let text: String = thea_proto::decode(&bytes).expect("decode");
                    if c.send(ch, &text, true).await.is_err() {
                        break;
                    }
                }
            });
        }
    });
    port
}

#[tokio::test]
async fn learn_pin_then_refuse_a_new_key() {
    let dir = tempfile::tempdir().expect("dir");
    let (cert, key) = (dir.path().join("tls/cert.pem"), dir.path().join("tls/key.pem"));
    let names = vec!["localhost".to_string()];
    let config = tls::load_or_make(&cert, &key, &names).expect("make");
    let pin = tls::pin_of_pem(&std::fs::read(&cert).expect("read")).expect("pin");
    // Made once: loading again gives the same key.
    tls::load_or_make(&cert, &key, &names).expect("load");
    assert_eq!(
        tls::pin_of_pem(&std::fs::read(&cert).expect("read")).expect("pin"),
        pin
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&key).expect("meta").permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    let port = echo_server(config).await;
    // First call: nothing pinned, the key is learned.
    let mut d = connect("localhost", port, None)
        .await
        .map_err(|e| e.0)
        .expect("connect");
    assert_eq!(d.pin, pin);
    let long = "x".repeat(5000);
    d.connection.send(3, &long, true).await.expect("send");
    let (ch, back) = d.connection.recv().await.expect("recv").expect("message");
    assert_eq!(ch, 3);
    assert_eq!(thea_proto::decode::<String>(&back).expect("decode"), long);

    // Pinned and matching.
    connect("localhost", port, Some(pin))
        .await
        .map_err(|e| e.0)
        .expect("pinned");

    // A different board on the same port number: refused, with the key it showed.
    let other = Pin([7; 32]);
    let (err, shown) = connect("localhost", port, Some(other))
        .await
        .expect_err("must refuse");
    assert!(err.to_string().contains(KEY_CHANGED), "{err}");
    assert_eq!(shown, Some(pin));
}

#[test]
fn pins_print_and_parse() {
    let p = Pin([0xab; 32]);
    let s = p.to_string();
    assert!(s.starts_with("abab:abab:"), "{s}");
    assert_eq!(Pin::parse(&s), Some(p));
    assert_eq!(Pin::parse("abc"), None);
}

/// Terminal and board agree on the hybrid post-quantum key exchange
/// (X25519 with ML-KEM-768), so a recording of today's traffic can't be
/// read later by a quantum computer.
#[tokio::test]
async fn the_key_exchange_is_post_quantum() {
    let dir = tempfile::tempdir().expect("dir");
    let (cert, key) = (dir.path().join("cert.pem"), dir.path().join("key.pem"));
    let server = tls::load_or_make(&cert, &key, &["localhost".to_string()]).expect("make");
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let accepted = tokio::spawn(async move {
        let (tcp, _) = listener.accept().await.expect("accept");
        let tls = TlsAcceptor::from(server).accept(tcp).await.expect("handshake");
        tls.get_ref().1.negotiated_key_exchange_group().map(|g| g.name())
    });
    let (client, _) = tls::client_config(None).expect("client");
    let tcp = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("tcp");
    let name = rustls::pki_types::ServerName::try_from("localhost").expect("name");
    let tls = tokio_rustls::TlsConnector::from(client)
        .connect(name, tcp)
        .await
        .expect("handshake");
    let group = tls.get_ref().1.negotiated_key_exchange_group().map(|g| g.name());
    assert_eq!(group, Some(rustls::NamedGroup::X25519MLKEM768));
    assert_eq!(accepted.await.expect("server"), group);
}

/// A certificate authority of the test's own, and a server certificate for
/// "localhost" it signed: (authority's certificate, server config).
fn named_board() -> (
    rustls::pki_types::CertificateDer<'static>,
    Arc<rustls::ServerConfig>,
) {
    let mut ca = rcgen::CertificateParams::new(Vec::<String>::new()).expect("ca params");
    ca.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    ca.key_usages = vec![
        rcgen::KeyUsagePurpose::KeyCertSign,
        rcgen::KeyUsagePurpose::DigitalSignature,
    ];
    let ca =
        rcgen::CertifiedIssuer::self_signed(ca, rcgen::KeyPair::generate().expect("ca key")).expect("ca");
    let key = rcgen::KeyPair::generate().expect("key");
    let leaf = rcgen::CertificateParams::new(vec!["localhost".to_string()])
        .expect("params")
        .signed_by(&key, &ca)
        .expect("leaf");
    let chain = format!("{}{}", leaf.pem(), ca.pem());
    let config = tls::server_config(chain.as_bytes(), key.serialize_pem().as_bytes()).expect("server");
    (ca.der().clone(), config)
}

/// A name check that trusts only `root`.
fn trusting(
    root: rustls::pki_types::CertificateDer<'static>,
) -> Arc<dyn rustls::client::danger::ServerCertVerifier> {
    let mut roots = rustls::RootCertStore::empty();
    roots.add(root).expect("root");
    rustls::client::WebPkiServerVerifier::builder_with_provider(
        Arc::new(roots),
        Arc::new(rustls::crypto::aws_lc_rs::default_provider()),
    )
    .build()
    .expect("verifier")
}

/// #20: a board whose certificate is valid for its name is trusted the
/// usual way, so a renewal with a new key never warns, and nothing is
/// pinned; a board without one is still pinned. #126: but a key already
/// remembered is never replaced by a valid certificate without the red
/// warning; once the member trusts the new key, the board is checked by
/// name.
#[tokio::test]
async fn a_certificate_valid_for_the_name_is_not_pinned() {
    let (root, config) = named_board();
    let port = echo_server(config).await;
    let made = tls::client_config_with(Some(Pin([7; 32])), Some(trusting(root.clone()))).expect("client");
    let (err, shown) = thea_net::connect_with("localhost", port, made)
        .await
        .expect_err("a remembered key that differs is the warning, valid name or not");
    assert!(err.to_string().contains(KEY_CHANGED), "{err}");
    let shown = shown.expect("the key it showed");

    // The member trusts the new key: it matches, and is checked by name.
    let made = tls::client_config_with(Some(shown), Some(trusting(root.clone()))).expect("client");
    let d = thea_net::connect_with("localhost", port, made)
        .await
        .map_err(|e| e.0)
        .expect("the trusted key");
    assert!(d.by_name);

    // Checked by name from then on: nothing pinned, a renewal never warns.
    let made = tls::client_config_with(None, Some(trusting(root.clone()))).expect("client");
    let d = thea_net::connect_with("localhost", port, made)
        .await
        .map_err(|e| e.0)
        .expect("trusted by name");
    assert!(d.by_name);

    // Dialed by another name than the certificate's: pinned as before.
    let made = tls::client_config_with(Some(Pin([7; 32])), Some(trusting(root.clone()))).expect("client");
    let (err, _) = thea_net::connect_with("127.0.0.1", port, made)
        .await
        .expect_err("not valid for that name");
    assert!(err.to_string().contains(KEY_CHANGED), "{err}");

    // A self-signed board: learned and pinned, not trusted by name.
    let dir = tempfile::tempdir().expect("dir");
    let own = tls::load_or_make(
        &dir.path().join("c.pem"),
        &dir.path().join("k.pem"),
        &["localhost".to_string()],
    )
    .expect("make");
    let port = echo_server(own).await;
    let made = tls::client_config_with(None, Some(trusting(root))).expect("client");
    let d = thea_net::connect_with("localhost", port, made)
        .await
        .map_err(|e| e.0)
        .expect("learned");
    assert!(!d.by_name);
}
