// ---------------------------------------------------------------------------
// transaction/manager.rs — Transaction Layer Manager (RFC 3261 §17)
// ---------------------------------------------------------------------------
//
// The TransactionManager bridges transport and higher layers (Dialog/UserAgent).
// It owns a table of active client & server transactions, routes incoming net
// messages to their matching transaction, drives retransmission timers, and
// emits high-level transaction events to the caller.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::sync::{mpsc, Mutex};
use tokio::time::{interval, Duration};

use crate::transport::{IncomingMessage, UdpTransport, TlsTransport};
use crate::types::{SipMessage, SipRequest, SipResponse, Scheme, Transport};
use super::client::{ClientTransaction, ClientTransactionEvent};
use super::key::TransactionKey;
use super::server::{ServerTransaction, ServerTransactionEvent};

/// Higher-level events delivered by TransactionManager to the Dialog / UA layer.
#[derive(Debug)]
pub enum TransactionManagerEvent {
    /// A new incoming request received from a remote endpoint.
    NewIncomingRequest {
        key: TransactionKey,
        request: SipRequest,
        source: SocketAddr,
    },
    /// A response received for an active client transaction.
    ClientResponse {
        key: TransactionKey,
        response: SipResponse,
    },
    /// A client or server transaction timed out.
    Timeout {
        key: TransactionKey,
    },
    /// ACK received for an error response in a server transaction.
    AckReceived {
        key: TransactionKey,
    },
}

enum ActiveTransaction {
    Client {
        txn: ClientTransaction,
        dest: SocketAddr,
    },
    Server {
        txn: ServerTransaction,
        client_addr: SocketAddr,
    },
}

/// Thread-safe transaction manager coordinating active SIP transactions.
pub struct TransactionManager {
    udp_transport: Arc<UdpTransport>,
    tls_transport: Option<Arc<TlsTransport>>,
    transactions: Arc<Mutex<HashMap<TransactionKey, ActiveTransaction>>>,
}

impl TransactionManager {
    /// Create a new transaction manager using the provided UdpTransport and message receiver.
    ///
    /// Returns the manager and a channel receiver delivering `TransactionManagerEvent`s.
    pub async fn new(
        udp_transport: Arc<UdpTransport>,
        tls_transport: Option<Arc<TlsTransport>>,
        mut transport_rx: mpsc::Receiver<IncomingMessage>,
    ) -> (Arc<Self>, mpsc::Receiver<TransactionManagerEvent>) {
        let transactions = Arc::new(Mutex::new(HashMap::new()));
        let (event_tx, event_rx) = mpsc::channel(256);

        let manager = Arc::new(TransactionManager {
            udp_transport,
            tls_transport,
            transactions: Arc::clone(&transactions),
        });

        // Spawn background task for processing incoming packets and timer ticks
        let manager_clone = Arc::clone(&manager);
        tokio::spawn(async move {
            let mut timer_interval = interval(Duration::from_millis(50));

            loop {
                tokio::select! {
                    // Handle incoming message from transports
                    Some(incoming) = transport_rx.recv() => {
                        manager_clone.handle_incoming(incoming, &event_tx).await;
                    }
                    // Handle timer ticks for retransmissions and timeouts
                    _ = timer_interval.tick() => {
                        manager_clone.handle_timer_tick(&event_tx).await;
                    }
                    else => break,
                }
            }
        });

        (manager, event_rx)
    }

    async fn send_network_request(&self, req: &SipRequest, dest: SocketAddr) -> Result<(), std::io::Error> {
        let is_sips = req.uri.scheme == Scheme::Sips;
        let is_tls = is_sips || req.headers.iter().any(|h| {
            if let crate::types::Header::Via(v) = h {
                v.transport == Transport::Tls
            } else {
                false
            }
        });

        if is_tls {
            if let Some(tls) = &self.tls_transport {
                let domain = req.uri.host.clone();
                tls.send_to(&SipMessage::Request(req.clone()), dest, &domain).await
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
                return Ok(());
            }
        }
        
        self.udp_transport.send_request(req, dest).await
    }

    async fn send_network_response(&self, resp: &SipResponse, dest: SocketAddr) -> Result<(), std::io::Error> {
        self.udp_transport.send_response(resp, dest).await
    }

    /// Initiate an outgoing client transaction by sending a request.
    pub async fn send_request(
        &self,
        request: SipRequest,
        dest: SocketAddr,
    ) -> Result<TransactionKey, std::io::Error> {
        if TransactionKey::from_request(&request).is_none() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "Request missing Via branch for transaction",
            ));
        }
        let (txn, initial_event) = ClientTransaction::new(request.clone());
        let key = txn.key.clone();

        // Perform initial network send
        if let ClientTransactionEvent::SendRequest(ref req) = initial_event {
            self.send_network_request(req, dest).await?;
        }

        let mut map = self.transactions.lock().await;
        map.insert(key.clone(), ActiveTransaction::Client { txn, dest });

        Ok(key)
    }

    /// Send a response for an active server transaction.
    pub async fn send_response(
        &self,
        key: &TransactionKey,
        response: SipResponse,
    ) -> Result<(), std::io::Error> {
        let mut map = self.transactions.lock().await;
        if let Some(ActiveTransaction::Server { txn, client_addr }) = map.get_mut(key) {
            let dest = *client_addr;
            let events = txn.send_response(response);
            for event in events {
                if let ServerTransactionEvent::SendResponse(resp) = event {
                    self.send_network_response(&resp, dest).await?;
                }
            }
        }
        Ok(())
    }

    /// Process an incoming message (Request or Response) from transport.
    async fn handle_incoming(
        &self,
        incoming: IncomingMessage,
        event_tx: &mpsc::Sender<TransactionManagerEvent>,
    ) {
        let source = incoming.source;
        match incoming.message {
            SipMessage::Request(req) => {
                let key = match TransactionKey::from_request(&req) {
                    Some(k) => k,
                    None => return, // Ignore malformed request lacking Via branch
                };

                let mut map = self.transactions.lock().await;

                if let Some(active) = map.get_mut(&key) {
                    // Retransmitted request for an existing server transaction
                    if let ActiveTransaction::Server { txn, client_addr } = active {
                        let dest = *client_addr;
                        let events = if req.method == crate::types::Method::Ack {
                            txn.on_ack()
                        } else {
                            txn.on_request_retransmit()
                        };

                        for event in events {
                            match event {
                                ServerTransactionEvent::SendResponse(resp) => {
                                    let _ = self.send_network_response(&resp, dest).await;
                                }
                                ServerTransactionEvent::AckReceived => {
                                    let _ = event_tx
                                        .send(TransactionManagerEvent::AckReceived { key: key.clone() })
                                        .await;
                                }
                                _ => {}
                            }
                        }
                    }
                } else {
                    // New incoming request — ignore bare ACKs for non-existent server transactions
                    if req.method == crate::types::Method::Ack {
                        return;
                    }

                    let (server_txn, _initial_event) = ServerTransaction::new(req.clone());
                    map.insert(
                        key.clone(),
                        ActiveTransaction::Server {
                            txn: server_txn,
                            client_addr: source,
                        },
                    );

                    let _ = event_tx
                        .send(TransactionManagerEvent::NewIncomingRequest {
                            key,
                            request: req,
                            source,
                        })
                        .await;
                }
            }
            SipMessage::Response(resp) => {
                let key = match TransactionKey::from_response(&resp) {
                    Some(k) => k,
                    None => return,
                };

                let mut map = self.transactions.lock().await;

                if let Some(ActiveTransaction::Client { txn, .. }) = map.get_mut(&key) {
                    let events = txn.on_response(resp.clone());
                    for event in events {
                        match event {
                            ClientTransactionEvent::ProvisionalResponse(r)
                            | ClientTransactionEvent::SuccessResponse(r)
                            | ClientTransactionEvent::ErrorResponse(r) => {
                                let _ = event_tx
                                    .send(TransactionManagerEvent::ClientResponse {
                                        key: key.clone(),
                                        response: r,
                                    })
                                    .await;
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
    }

    /// Process timer ticks across all active transactions.
    async fn handle_timer_tick(&self, event_tx: &mpsc::Sender<TransactionManagerEvent>) {
        let mut map = self.transactions.lock().await;
        let mut terminated_keys = Vec::new();

        for (key, active) in map.iter_mut() {
            match active {
                ActiveTransaction::Client { txn, dest } => {
                    let dest_addr = *dest;
                    let events = txn.on_timer_tick();
                    for event in events {
                        match event {
                            ClientTransactionEvent::SendRequest(req) => {
                                let _ = self.send_network_request(&req, dest_addr).await;
                            }
                            ClientTransactionEvent::Timeout => {
                                let _ = event_tx
                                    .send(TransactionManagerEvent::Timeout { key: key.clone() })
                                    .await;
                            }
                            _ => {}
                        }
                    }
                    if txn.is_terminated() {
                        terminated_keys.push(key.clone());
                    }
                }
                ActiveTransaction::Server { txn, client_addr } => {
                    let dest_addr = *client_addr;
                    let events = txn.on_timer_tick();
                    for event in events {
                        match event {
                            ServerTransactionEvent::SendResponse(resp) => {
                                let _ = self.send_network_response(&resp, dest_addr).await;
                            }
                            ServerTransactionEvent::Timeout => {
                                let _ = event_tx
                                    .send(TransactionManagerEvent::Timeout { key: key.clone() })
                                    .await;
                            }
                            _ => {}
                        }
                    }
                    if txn.is_terminated() {
                        terminated_keys.push(key.clone());
                    }
                }
            }
        }

        // Clean up terminated transactions
        for k in terminated_keys {
            map.remove(&k);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::*;

    #[tokio::test]
    async fn test_transaction_manager_client_request_flow() {
        let (server_tp, server_rx) = UdpTransport::bind("127.0.0.1:0").await.unwrap();
        let (client_tp, client_rx) = UdpTransport::bind("127.0.0.1:0").await.unwrap();

        let server_addr = server_tp.local_addr();

        let (server_tm, mut server_events) = TransactionManager::new(Arc::new(server_tp), None, server_rx).await;
        let (client_tm, mut client_events) = TransactionManager::new(Arc::new(client_tp), None, client_rx).await;

        // Build OPTIONS request
        let req = SipRequest {
            method: Method::Options,
            uri: SipUri {
                scheme: Scheme::Sip,
                user: Some("server".to_string()),
                password: None,
                host: "127.0.0.1".to_string(),
                port: Some(server_addr.port()),
                parameters: vec![],
                headers: vec![],
            },
            version: SipVersion::two_dot_zero(),
            headers: vec![
                Header::Via(ViaHeader {
                    protocol: "SIP/2.0".to_string(),
                    transport: Transport::Udp,
                    host: "127.0.0.1".to_string(),
                    port: None,
                    branch: Some("z9hG4bK-tm-test-1".to_string()),
                    parameters: vec![("branch".to_string(), Some("z9hG4bK-tm-test-1".to_string()))],
                }),
                Header::From(NameAddr {
                    display_name: None,
                    uri: SipUri {
                        scheme: Scheme::Sip,
                        user: Some("client".to_string()),
                        password: None,
                        host: "127.0.0.1".to_string(),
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
                        user: Some("server".to_string()),
                        password: None,
                        host: "127.0.0.1".to_string(),
                        port: None,
                        parameters: vec![],
                        headers: vec![],
                    },
                    tag: None,
                    parameters: vec![],
                }),
                Header::CallId("tm-callid-1@localhost".to_string()),
                Header::CSeq(CSeqHeader {
                    sequence: 1,
                    method: Method::Options,
                }),
            ],
            body: vec![],
        };

        // Client sends OPTIONS
        let key = client_tm.send_request(req, server_addr).await.unwrap();

        // Server manager receives NewIncomingRequest
        let incoming_event = tokio::time::timeout(Duration::from_secs(2), server_events.recv())
            .await
            .expect("timeout waiting for server event")
            .unwrap();

        if let TransactionManagerEvent::NewIncomingRequest { key: srv_key, request, source: _ } = incoming_event {
            assert_eq!(srv_key, key);
            assert_eq!(request.method, Method::Options);

            // Server responds 200 OK
            let resp = SipResponse {
                version: SipVersion::two_dot_zero(),
                status_code: 200,
                reason_phrase: "OK".to_string(),
                headers: request.headers.clone(),
                body: vec![],
            };
            server_tm.send_response(&srv_key, resp).await.unwrap();
        } else {
            panic!("Expected NewIncomingRequest event");
        }

        // Client manager receives ClientResponse
        let client_event = tokio::time::timeout(Duration::from_secs(2), client_events.recv())
            .await
            .expect("timeout waiting for client response event")
            .unwrap();

        if let TransactionManagerEvent::ClientResponse { key: cli_key, response } = client_event {
            assert_eq!(cli_key, key);
            assert_eq!(response.status_code, 200);
        } else {
            panic!("Expected ClientResponse event");
        }
    }
}
