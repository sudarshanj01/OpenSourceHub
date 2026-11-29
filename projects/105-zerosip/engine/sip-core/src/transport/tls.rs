// ---------------------------------------------------------------------------
// transport/tls.rs — async TLS transport for SIP (SIPS)
// ---------------------------------------------------------------------------

use std::net::SocketAddr;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc;

use rustls::ClientConfig;
use rustls::pki_types::ServerName;
use tokio_rustls::TlsConnector;

use crate::error::ParseError;
use crate::parser::parse_message;
use crate::transport::udp::IncomingMessage;
use crate::types::SipMessage;

/// Async TLS Transport manager for SIPS messages.
/// Currently focused on outbound connections to SIP trunks.
pub struct TlsTransport {
    pub local_addr: SocketAddr,
    connector: TlsConnector,
    tx: mpsc::Sender<IncomingMessage>,
}

impl TlsTransport {
    /// Create a TLS transport. Does not bind a local listener by default 
    /// since clients usually connect out to a carrier.
    pub fn new(tx: mpsc::Sender<IncomingMessage>) -> Result<Self, ParseError> {
        let mut root_store = rustls::RootCertStore::empty();
        
        let cert_result = rustls_native_certs::load_native_certs();
        for cert in cert_result.certs {
            let _ = root_store.add(cert);
        }

        let config = ClientConfig::builder()
            .with_root_certificates(root_store)
            .with_no_client_auth();

        let connector = TlsConnector::from(Arc::new(config));

        // Use an unspecified local addr since we don't bind a listener for TLS currently
        let local_addr: SocketAddr = "0.0.0.0:0".parse().unwrap();

        Ok(Self { local_addr, connector, tx })
    }

    /// Send a SIP message over a new TLS stream to `target`.
    /// Note: In a production engine, connections should be pooled.
    pub async fn send_to(&self, message: &SipMessage, target: SocketAddr, domain: &str) -> Result<(), ParseError> {
        let bytes = match message {
            SipMessage::Request(r) => r.to_bytes(),
            SipMessage::Response(r) => r.to_bytes(),
        };

        let stream = TcpStream::connect(target)
            .await
            .map_err(|e| ParseError::MalformedMessage(e.to_string()))?;

        let server_name = ServerName::try_from(domain)
            .map_err(|e| ParseError::MalformedMessage(e.to_string()))?
            .to_owned();

        let mut tls_stream = self.connector.connect(server_name, stream)
            .await
            .map_err(|e| ParseError::MalformedMessage(format!("TLS handshake failed: {}", e)))?;

        tls_stream.write_all(&bytes)
            .await
            .map_err(|e| ParseError::MalformedMessage(e.to_string()))?;

        // Spawn a task to read responses on this established TLS stream
        let tx_clone = self.tx.clone();
        tokio::spawn(async move {
            let mut buf = Vec::with_capacity(4096);
            let mut read_buf = [0u8; 2048];

            loop {
                match tls_stream.read(&mut read_buf).await {
                    Ok(0) => break, // EOF
                    Ok(n) => {
                        buf.extend_from_slice(&read_buf[..n]);
                        while let Ok(Some((msg_bytes, consumed))) = Self::extract_framed_message(&buf) {
                            if let Ok(message) = parse_message(&msg_bytes) {
                                let _ = tx_clone.send(IncomingMessage {
                                    message,
                                    source: target,
                                }).await;
                            }
                            buf.drain(..consumed);
                        }
                    }
                    Err(_) => break,
                }
            }
        });

        Ok(())
    }

    /// Helper to find Content-Length and split a single framed SIP message from buffer.
    fn extract_framed_message(buf: &[u8]) -> Result<Option<(Vec<u8>, usize)>, ParseError> {
        let header_end = match buf.windows(4).position(|w| w == b"\r\n\r\n") {
            Some(pos) => pos,
            None => return Ok(None),
        };

        let headers_str = String::from_utf8_lossy(&buf[..header_end]);
        let mut content_length = 0;

        for line in headers_str.lines() {
            if line.to_lowercase().starts_with("content-length:") || line.to_lowercase().starts_with("l:") {
                if let Some(val) = line.split(':').nth(1) {
                    content_length = val.trim().parse::<usize>().unwrap_or(0);
                }
            }
        }

        let total_size = header_end + 4 + content_length;
        if buf.len() < total_size {
            return Ok(None);
        }

        let message_bytes = buf[..total_size].to_vec();
        Ok(Some((message_bytes, total_size)))
    }
}
