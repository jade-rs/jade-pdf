//! 証明書を設定した場合の、通信の暗号化。
use axum::serve::Listener;
use std::{error::Error, io, net::SocketAddr, path::Path, sync::Arc, time::Duration};
use tokio::{
    net::{TcpListener, TcpStream},
    task::JoinSet,
    time::timeout,
};
use tokio_rustls::{
    TlsAcceptor,
    rustls::{
        ServerConfig,
        pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
    },
    server::TlsStream,
};

/// 暗号化の開始を待つ時間。
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
/// 同時に進める、暗号化の開始の上限。
const MAX_HANDSHAKES: usize = 256;

/// TLSの接続だけを受け付ける待ち受け口。
pub struct TlsListener {
    /// 暗号化前の待ち受け口。
    tcp: TcpListener,
    /// 証明書と秘密鍵を持つ設定。
    acceptor: TlsAcceptor,
    /// 応答の遅い相手が他の接続を止めないよう、並行して進める暗号化の開始。
    handshakes: JoinSet<Option<(TlsStream<TcpStream>, SocketAddr)>>,
}

impl TlsListener {
    /// PEM形式の証明書（中間証明書を含められる）と秘密鍵を読み、待ち受け口を作る。
    pub fn new(
        tcp: TcpListener,
        certificate: &Path,
        key: &Path,
    ) -> Result<Self, Box<dyn Error + Send + Sync>> {
        let certificates = CertificateDer::pem_file_iter(certificate)
            .and_then(Iterator::collect::<Result<Vec<_>, _>>)
            .map_err(|error| format!("{}: {error}", certificate.display()))?;
        let key_data = PrivateKeyDer::from_pem_file(key)
            .map_err(|error| format!("{}: {error}", key.display()))?;
        let mut config = ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(certificates, key_data)
            .map_err(|error| format!("{}: {error}", certificate.display()))?;
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        Ok(Self {
            tcp,
            acceptor: TlsAcceptor::from(Arc::new(config)),
            handshakes: JoinSet::new(),
        })
    }
}

impl Listener for TlsListener {
    type Io = TlsStream<TcpStream>;
    type Addr = SocketAddr;

    /// 暗号化を始められた接続を返す。失敗した接続は閉じて、次を待つ。
    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        loop {
            tokio::select! {
                (stream, address) = Listener::accept(&mut self.tcp),
                    if self.handshakes.len() < MAX_HANDSHAKES =>
                {
                    let handshake = self.acceptor.accept(stream);
                    self.handshakes.spawn(async move {
                        let stream = timeout(HANDSHAKE_TIMEOUT, handshake).await.ok()?.ok()?;
                        Some((stream, address))
                    });
                }
                Some(finished) = self.handshakes.join_next() => {
                    if let Ok(Some(connection)) = finished {
                        return connection;
                    }
                }
            }
        }
    }

    /// 待ち受けているアドレスを返す。
    fn local_addr(&self) -> io::Result<Self::Addr> {
        self.tcp.local_addr()
    }
}
