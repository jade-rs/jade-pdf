//! 証明書を設定したサーバーが、暗号化した接続だけに応答することを確認する。
#![cfg(unix)]
use axum::{Router, routing::get};
use jade_pdf2docx_server::tls::TlsListener;
use std::{path::Path, process::Command, sync::Arc};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
use tokio_rustls::{
    TlsConnector,
    rustls::{
        ClientConfig, RootCertStore,
        pki_types::{CertificateDer, ServerName, pem::PemObject},
    },
};

/// localhost用の自己署名証明書と秘密鍵を作る。
fn create_certificate(folder: &Path) {
    let config = folder.join("openssl.cnf");
    std::fs::write(
        &config,
        "[req]\ndistinguished_name=name\nx509_extensions=extensions\nprompt=no\n\
         [name]\nCN=localhost\n[extensions]\nsubjectAltName=DNS:localhost\n",
    )
    .unwrap();
    let output = Command::new("openssl")
        .args([
            "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2",
        ])
        .arg("-config")
        .arg(&config)
        .arg("-keyout")
        .arg(folder.join("key.pem"))
        .arg("-out")
        .arg(folder.join("cert.pem"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}

/// 黙ったままの接続や平文の接続があっても、暗号化した接続に応答する。
#[tokio::test]
async fn answers_encrypted_connections_only() {
    let folder = tempfile::tempdir().unwrap();
    create_certificate(folder.path());
    let certificate = folder.path().join("cert.pem");
    let tcp = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = tcp.local_addr().unwrap();
    let listener = TlsListener::new(tcp, &certificate, &folder.path().join("key.pem")).unwrap();
    let router = Router::new().route("/", get(|| async { "encrypted" }));
    let server = tokio::spawn(async move { axum::serve(listener, router).await });
    let request = b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";

    let _silent = TcpStream::connect(address).await.unwrap();
    let mut plain = TcpStream::connect(address).await.unwrap();
    plain.write_all(request).await.unwrap();
    let mut answer = Vec::new();
    let _ = plain.read_to_end(&mut answer).await;
    assert!(!String::from_utf8_lossy(&answer).contains("HTTP/1.1"));

    let mut roots = RootCertStore::empty();
    roots
        .add(CertificateDer::from_pem_file(&certificate).unwrap())
        .unwrap();
    let config = ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let stream = TcpStream::connect(address).await.unwrap();
    let mut stream = TlsConnector::from(Arc::new(config))
        .connect(ServerName::try_from("localhost").unwrap(), stream)
        .await
        .unwrap();
    stream.write_all(request).await.unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(answer.ends_with("encrypted"), "{answer}");
    server.abort();
}

/// 証明書として読めないファイルでは、待ち受けを始めない。
#[tokio::test]
async fn rejects_files_without_a_certificate() {
    let folder = tempfile::tempdir().unwrap();
    let empty = folder.path().join("empty.pem");
    std::fs::write(&empty, "").unwrap();
    let tcp = TcpListener::bind("127.0.0.1:0").await.unwrap();
    assert!(TlsListener::new(tcp, &empty, &empty).is_err());
}
