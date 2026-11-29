// ---------------------------------------------------------------------------
// transport/udp.rs — async UDP transport for SIP messages
// ---------------------------------------------------------------------------
//
// UDP is the default transport for SIP (RFC 3261 §18.1). Each UDP datagram
// contains exactly one complete SIP message — no framing needed (unlike TCP).
//
// This module provides `UdpTransport`, which:
//   - Binds to a local UDP socket
//   - Sends SIP requests/responses as raw bytes to a destination
//   - Receives datagrams and parses them into SipMessage
//   - Runs a background receive loop that delivers messages via a channel
//
// RUST CONCEPT — channels (tokio::sync::mpsc):
//   Channels are the primary way to communicate between async tasks in Rust.
//   `mpsc` = "multi-producer, single-consumer" — multiple tasks can send
//   messages into the channel, and one task reads from it. This is similar
//   to Go channels or Python asyncio.Queue.

use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::UdpSocket;
use tokio::sync::mpsc;

use crate::parser;
use crate::types::{SipMessage, SipRequest, SipResponse};

/// A received SIP message paired with the address it came from.
///
/// The transport layer tags every incoming message with its source address
/// so the application knows where to send replies.
#[derive(Debug)]
pub struct IncomingMessage {
    /// The parsed SIP message (request or response).
    pub message: SipMessage,
    /// The remote address (IP:port) the message was received from.
    pub source: SocketAddr,
}

/// Async UDP transport for SIP.
///
/// # Usage
///
/// ```no_run
/// use sip_core::transport::UdpTransport;
///
/// #[tokio::main]
/// async fn main() {
///     let (transport, mut rx) = UdpTransport::bind("0.0.0.0:5060").await.unwrap();
///
///     // Spawn a task to handle incoming messages
///     tokio::spawn(async move {
///         while let Some(incoming) = rx.recv().await {
///             println!("Received from {}: {:?}", incoming.source, incoming.message);
///         }
///     });
///
///     // Send a request
///     // transport.send_request(&request, "192.168.1.100:5060").await.unwrap();
/// }
/// ```
pub struct UdpTransport {
    /// The underlying tokio UDP socket, wrapped in Arc for sharing between
    /// the send path (application calls send_*) and the receive loop (background task).
    ///
    /// RUST CONCEPT — Arc (Atomically Reference Counted):
    ///   Arc is a thread-safe reference-counting smart pointer. It lets multiple
    ///   tasks share ownership of the same socket. When the last Arc is dropped,
    ///   the socket is closed. This is Rust's alternative to garbage collection
    ///   for shared ownership — deterministic, zero-overhead.
    socket: Arc<UdpSocket>,

    /// The local address we're bound to.
    local_addr: SocketAddr,
}

impl UdpTransport {
    /// Bind to a local address and start the receive loop.
    ///
    /// Returns the transport (for sending) and a channel receiver (for incoming messages).
    /// The receive loop runs as a background tokio task.
    ///
    /// # Arguments
    /// * `addr` - Local address to bind to, e.g., "0.0.0.0:5060" or "127.0.0.1:0"
    ///   (port 0 = let the OS pick an available port — useful for testing)
    pub async fn bind(addr: &str) -> Result<(Self, mpsc::Receiver<IncomingMessage>), std::io::Error> {
        let socket = UdpSocket::bind(addr).await?;
        let local_addr = socket.local_addr()?;
        let socket = Arc::new(socket);

        // Create a channel for delivering received messages to the application.
        // Buffer size of 256 is generous for most scenarios; if the application
        // can't keep up, messages will be dropped (which is acceptable for UDP —
        // the sender will retransmit per RFC 3261 transaction layer).
        let (tx, rx) = mpsc::channel::<IncomingMessage>(256);

        // Clone the Arc to move into the background receive task
        let recv_socket = Arc::clone(&socket);

        // Spawn the background receive loop
        //
        // RUST CONCEPT — tokio::spawn:
        //   This starts a new async task on the tokio runtime. It runs
        //   concurrently with everything else. The task ends when the
        //   closure returns (which happens when the channel sender is
        //   dropped, meaning nobody is listening anymore).
        tokio::spawn(async move {
            // SIP over UDP: max message size is typically limited by MTU.
            // RFC 3261 §18.1.1 recommends staying under the path MTU
            // (typically ~1500 bytes) but messages CAN be larger.
            // We use a generous 65535-byte buffer (max UDP payload).
            let mut buf = vec![0u8; 65535];

            loop {
                match recv_socket.recv_from(&mut buf).await {
                    Ok((len, source)) => {
                        let data = &buf[..len];

                        // Try to parse the received bytes as a SIP message
                        match parser::parse_message(data) {
                            Ok(message) => {
                                let incoming = IncomingMessage { message, source };
                                // Send to the application via the channel.
                                // If the receiver has been dropped, stop the loop.
                                if tx.send(incoming).await.is_err() {
                                    break;
                                }
                            }
                            Err(e) => {
                                // Malformed message — log and skip.
                                // In production, you'd want structured logging here.
                                eprintln!(
                                    "sip-core: failed to parse UDP message from {}: {}",
                                    source, e
                                );
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!("sip-core: UDP recv error: {}", e);
                        // Transient errors are common (ICMP unreachable, etc.)
                        // Don't break the loop — keep receiving.
                    }
                }
            }
        });

        Ok((
            UdpTransport {
                socket,
                local_addr,
            },
            rx,
        ))
    }

    /// Get the local address this transport is bound to.
    /// Useful when binding to port 0 (OS-assigned).
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Send a SIP request to a remote address.
    ///
    /// The request is serialized to bytes and sent as a single UDP datagram.
    pub async fn send_request(
        &self,
        request: &SipRequest,
        dest: SocketAddr,
    ) -> Result<(), std::io::Error> {
        let bytes = request.to_bytes();
        self.socket.send_to(&bytes, dest).await?;
        Ok(())
    }

    /// Send a SIP response to a remote address.
    pub async fn send_response(
        &self,
        response: &SipResponse,
        dest: SocketAddr,
    ) -> Result<(), std::io::Error> {
        let bytes = response.to_bytes();
        self.socket.send_to(&bytes, dest).await?;
        Ok(())
    }

    /// Send raw bytes to a remote address (for testing or forwarding).
    pub async fn send_raw(
        &self,
        data: &[u8],
        dest: SocketAddr,
    ) -> Result<(), std::io::Error> {
        self.socket.send_to(data, dest).await?;
        Ok(())
    }
}

// ===========================================================================
// Tests
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::*;

    /// Test: bind to a port, send a SIP request to ourselves, receive and parse it.
    ///
    /// This is the core Phase 2 end-to-end test: parser + serializer + transport
    /// working together.
    #[tokio::test]
    async fn test_udp_send_receive_request() {
        // Bind two transports: one "client" and one "server"
        let (server, mut server_rx) = UdpTransport::bind("127.0.0.1:0")
            .await
            .expect("server bind");
        let (client, _client_rx) = UdpTransport::bind("127.0.0.1:0")
            .await
            .expect("client bind");

        let server_addr = server.local_addr();

        // Build a simple INVITE request
        let request = SipRequest {
            method: Method::Invite,
            uri: SipUri {
                scheme: Scheme::Sip,
                user: Some("bob".to_string()),
                password: None,
                host: "biloxi.com".to_string(),
                port: None,
                parameters: vec![],
                headers: vec![],
            },
            version: SipVersion::two_dot_zero(),
            headers: vec![
                Header::Via(ViaHeader {
                    protocol: "SIP/2.0".to_string(),
                    transport: Transport::Udp,
                    host: "127.0.0.1".to_string(),
                    port: Some(client.local_addr().port()),
                    branch: Some("z9hG4bK-test-branch-001".to_string()),
                    parameters: vec![
                        ("branch".to_string(), Some("z9hG4bK-test-branch-001".to_string())),
                    ],
                }),
                Header::From(NameAddr {
                    display_name: Some("Alice".to_string()),
                    uri: SipUri {
                        scheme: Scheme::Sip,
                        user: Some("alice".to_string()),
                        password: None,
                        host: "atlanta.com".to_string(),
                        port: None,
                        parameters: vec![],
                        headers: vec![],
                    },
                    tag: Some("testTag1".to_string()),
                    parameters: vec![("tag".to_string(), Some("testTag1".to_string()))],
                }),
                Header::To(NameAddr {
                    display_name: None,
                    uri: SipUri {
                        scheme: Scheme::Sip,
                        user: Some("bob".to_string()),
                        password: None,
                        host: "biloxi.com".to_string(),
                        port: None,
                        parameters: vec![],
                        headers: vec![],
                    },
                    tag: None,
                    parameters: vec![],
                }),
                Header::CallId("test-call-id-001@localhost".to_string()),
                Header::CSeq(CSeqHeader {
                    sequence: 1,
                    method: Method::Invite,
                }),
                Header::MaxForwards(70),
            ],
            body: vec![],
        };

        // Send the request from client to server
        client
            .send_request(&request, server_addr)
            .await
            .expect("send");

        // Receive it on the server side
        let incoming = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            server_rx.recv(),
        )
        .await
        .expect("timeout waiting for message")
        .expect("channel closed");

        // Verify the received message matches what we sent
        match incoming.message {
            SipMessage::Request(received) => {
                assert_eq!(received.method, Method::Invite);
                assert_eq!(received.uri.host, "biloxi.com");
                assert_eq!(received.call_id(), Some("test-call-id-001@localhost"));
                assert_eq!(
                    received.cseq().map(|c| c.sequence),
                    Some(1)
                );
            }
            SipMessage::Response(_) => panic!("Expected request, got response"),
        }

        // Verify the source address is the client's address
        assert_eq!(incoming.source.ip(), client.local_addr().ip());
        assert_eq!(incoming.source.port(), client.local_addr().port());
    }

    /// Test: send a response and receive it.
    #[tokio::test]
    async fn test_udp_send_receive_response() {
        let (a, mut a_rx) = UdpTransport::bind("127.0.0.1:0").await.unwrap();
        let (b, _b_rx) = UdpTransport::bind("127.0.0.1:0").await.unwrap();

        let response = SipResponse {
            version: SipVersion::two_dot_zero(),
            status_code: 200,
            reason_phrase: "OK".to_string(),
            headers: vec![
                Header::Via(ViaHeader {
                    protocol: "SIP/2.0".to_string(),
                    transport: Transport::Udp,
                    host: "127.0.0.1".to_string(),
                    port: Some(5060),
                    branch: Some("z9hG4bK-resp-001".to_string()),
                    parameters: vec![
                        ("branch".to_string(), Some("z9hG4bK-resp-001".to_string())),
                    ],
                }),
                Header::CallId("resp-test@localhost".to_string()),
                Header::CSeq(CSeqHeader {
                    sequence: 1,
                    method: Method::Invite,
                }),
                Header::From(NameAddr {
                    display_name: None,
                    uri: SipUri {
                        scheme: Scheme::Sip,
                        user: Some("alice".to_string()),
                        password: None,
                        host: "atlanta.com".to_string(),
                        port: None,
                        parameters: vec![],
                        headers: vec![],
                    },
                    tag: Some("tag1".to_string()),
                    parameters: vec![("tag".to_string(), Some("tag1".to_string()))],
                }),
                Header::To(NameAddr {
                    display_name: None,
                    uri: SipUri {
                        scheme: Scheme::Sip,
                        user: Some("bob".to_string()),
                        password: None,
                        host: "biloxi.com".to_string(),
                        port: None,
                        parameters: vec![],
                        headers: vec![],
                    },
                    tag: Some("tag2".to_string()),
                    parameters: vec![("tag".to_string(), Some("tag2".to_string()))],
                }),
            ],
            body: vec![],
        };

        b.send_response(&response, a.local_addr()).await.unwrap();

        let incoming = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            a_rx.recv(),
        )
        .await
        .expect("timeout")
        .expect("channel closed");

        match incoming.message {
            SipMessage::Response(r) => {
                assert_eq!(r.status_code, 200);
                assert_eq!(r.reason_phrase, "OK");
                assert_eq!(r.call_id(), Some("resp-test@localhost"));
            }
            _ => panic!("Expected response"),
        }
    }

    /// Test: malformed data is gracefully ignored (no panic, no crash).
    #[tokio::test]
    async fn test_udp_malformed_data_ignored() {
        let (server, mut server_rx) = UdpTransport::bind("127.0.0.1:0").await.unwrap();
        let (client, _) = UdpTransport::bind("127.0.0.1:0").await.unwrap();

        // Send garbage data
        client.send_raw(b"this is not SIP at all", server.local_addr()).await.unwrap();

        // Then send a valid message
        let valid = b"OPTIONS sip:test@test SIP/2.0\r\n\
Call-ID: valid@test\r\n\
CSeq: 1 OPTIONS\r\n\
Via: SIP/2.0/UDP 127.0.0.1;branch=z9hG4bKtest\r\n\
From: <sip:a@b>;tag=1\r\n\
To: <sip:c@d>\r\n\
Content-Length: 0\r\n\
\r\n";
        client.send_raw(valid, server.local_addr()).await.unwrap();

        // Should receive only the valid message (garbage was silently dropped)
        let incoming = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            server_rx.recv(),
        )
        .await
        .expect("timeout")
        .expect("channel closed");

        match incoming.message {
            SipMessage::Request(req) => {
                assert_eq!(req.method, Method::Options);
            }
            _ => panic!("Expected request"),
        }
    }
}
