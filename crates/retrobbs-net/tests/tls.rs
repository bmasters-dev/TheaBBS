//! Trust on first use, over a real loopback socket.

use retrobbs_net::tls::{self, KEY_CHANGED, Pin};
use retrobbs_net::{Connection, connect};
use std::sync::Arc;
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
                    let text: String = retrobbs_proto::decode(&bytes).expect("decode");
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
    assert_eq!(retrobbs_proto::decode::<String>(&back).expect("decode"), long);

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
