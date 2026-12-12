// ---------------------------------------------------------------------------
// transport/tcp.rs — async TCP transport with Content-Length framing
// ---------------------------------------------------------------------------

use std::net::SocketAddr;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

use crate::error::ParseError;
use crate::parser::parse_message;
use crate::transport::udp::IncomingMessage;
use crate::types::SipMessage;

/// Async TCP Transport manager for SIP messages over TCP (RFC 3261 §18.1.1).
pub struct TcpTransport {
    pub local_addr: SocketAddr,
    #[allow(dead_code)]
    listener: Arc<TcpListener>,
}

impl TcpTransport {
    /// Bind a TCP listener to `bind_addr` and return a `TcpTransport` and a Receiver
    /// channel for incoming SIP messages.
    pub async fn bind(
        bind_addr: &str,
    ) -> Result<(Self, mpsc::Receiver<IncomingMessage>), ParseError> {
        let listener = TcpListener::bind(bind_addr)
            .await
            .map_err(|e| ParseError::MalformedMessage(e.to_string()))?;
        let local_addr = listener
            .local_addr()
            .map_err(|e| ParseError::MalformedMessage(e.to_string()))?;

        let listener = Arc::new(listener);
        let (tx, rx) = mpsc::channel(100);

        // Spawn background listener task
        let listener_clone = Arc::clone(&listener);
        tokio::spawn(async move {
            loop {
                match listener_clone.accept().await {
                    Ok((socket, peer_addr)) => {
                        let tx_clone = tx.clone();
                        tokio::spawn(async move {
                            if let Err(e) = Self::handle_connection(socket, peer_addr, tx_clone).await {
                                eprintln!("TCP connection error from {}: {}", peer_addr, e);
                            }
                        });
                    }
                    Err(_) => break,
                }
            }
        });

        Ok((Self { local_addr, listener }, rx))
    }

    /// Read incoming bytes from a TCP stream and frame them using Content-Length.
    async fn handle_connection(
        mut socket: TcpStream,
        peer_addr: SocketAddr,
        tx: mpsc::Sender<IncomingMessage>,
    ) -> Result<(), ParseError> {
        let mut buf = Vec::with_capacity(4096);
        let mut read_buf = [0u8; 2048];

        loop {
            let n = match socket.read(&mut read_buf).await {
                Ok(0) => break, // EOF
                Ok(n) => n,
                Err(e) => return Err(ParseError::MalformedMessage(e.to_string())),
            };
            buf.extend_from_slice(&read_buf[..n]);

            // Attempt to frame complete SIP messages from buffer
            while let Some((msg_bytes, consumed)) = Self::extract_framed_message(&buf)? {
                if let Ok(message) = parse_message(&msg_bytes) {
                    let _ = tx.send(IncomingMessage {
                        message,
                        source: peer_addr,
                    }).await;
                }
                buf.drain(..consumed);
            }
        }
        Ok(())
    }

    /// Helper to find Content-Length and split a single framed SIP message from buffer.
    fn extract_framed_message(buf: &[u8]) -> Result<Option<(Vec<u8>, usize)>, ParseError> {
        // Look for end of headers \r\n\r\n
        let header_end = match buf.windows(4).position(|w| w == b"\r\n\r\n") {
            Some(pos) => pos,
            None => return Ok(None), // Incomplete headers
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
            return Ok(None); // Body incomplete
        }

        let message_bytes = buf[..total_size].to_vec();
        Ok(Some((message_bytes, total_size)))
    }

    /// Send a SIP message over a new TCP stream to `target`.
    pub async fn send_to(&self, message: &SipMessage, target: SocketAddr) -> Result<(), ParseError> {
        let bytes = match message {
            SipMessage::Request(r) => r.to_bytes(),
            SipMessage::Response(r) => r.to_bytes(),
        };
        let mut stream = TcpStream::connect(target)
            .await
            .map_err(|e| ParseError::MalformedMessage(e.to_string()))?;
        stream
            .write_all(&bytes)
            .await
            .map_err(|e| ParseError::MalformedMessage(e.to_string()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_tcp_transport_send_receive() {
        let (transport, mut rx) = TcpTransport::bind("127.0.0.1:0").await.unwrap();
        let server_addr = transport.local_addr;

        let raw_req = b"INVITE sip:bob@127.0.0.1:5060 SIP/2.0\r\n\
Via: SIP/2.0/TCP 127.0.0.1:5060;branch=z9hG4bK-tcp-test\r\n\
From: Alice <sip:alice@127.0.0.1:5060>;tag=111\r\n\
To: Bob <sip:bob@127.0.0.1:5060>\r\n\
Call-ID: tcp-call-id-123\r\n\
CSeq: 1 INVITE\r\n\
Content-Length: 5\r\n\r\nhello";

        let mut stream = TcpStream::connect(server_addr).await.unwrap();
        stream.write_all(raw_req).await.unwrap();

        let incoming = rx.recv().await.unwrap();
        let call_id = match incoming.message {
            SipMessage::Request(r) => r.call_id().unwrap().to_string(),
            SipMessage::Response(r) => r.call_id().unwrap().to_string(),
        };
        assert_eq!(call_id, "tcp-call-id-123");
    }
}
