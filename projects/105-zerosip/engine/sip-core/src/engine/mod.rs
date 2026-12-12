// ---------------------------------------------------------------------------
// engine/mod.rs — Scalable Multi-IP SipEngine, Registrar & RTP MediaRelay
// ---------------------------------------------------------------------------
//
// Eliminates PJSIP's single-Endpoint singleton constraint and the separate
// Kamailio + RTPEngine split by providing multi-listener SIP routing,
// location/registrar tracking, and bidirectional RTP relaying + audio forking
// inside a single async Tokio runtime.

pub mod dispatcher;
pub mod store;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, RwLock};

use crate::parser;
use crate::rtp::packet::RtpPacket;
use crate::types::{Header, Method, SipRequest, SipResponse, SipVersion, Transport, ViaHeader};

/// An incoming SIP packet received on one of `SipEngine`'s listeners.
#[derive(Debug, Clone)]
pub struct EngineSipEvent {
    pub listener_addr: SocketAddr,
    pub source: SocketAddr,
    pub request: SipRequest,
}

/// A forked RTP audio packet tapped from a `MediaRelay` session (for recording or Voice AI).
#[derive(Debug, Clone)]
pub struct RelayAudioTap {
    pub session_id: String,
    pub leg: RelayLeg,
    pub packet: RtpPacket,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelayLeg {
    ALeg,
    BLeg,
}

/// Multi-instance, multi-IP SIP Engine (Kamailio-style registrar & proxy router).
/// Unlike PJSIP's global `pj::Endpoint`, any number of `SipEngine` instances
/// can coexist in one process.
pub struct SipEngine {
    listeners: RwLock<Vec<Arc<UdpSocket>>>,
    registrar: RwLock<HashMap<String, SocketAddr>>,
    event_tx: mpsc::Sender<EngineSipEvent>,
}

impl SipEngine {
    /// Create a new isolated `SipEngine` instance.
    pub fn new() -> (Arc<Self>, mpsc::Receiver<EngineSipEvent>) {
        let (event_tx, event_rx) = mpsc::channel(1024);
        let engine = Arc::new(SipEngine {
            listeners: RwLock::new(Vec::new()),
            registrar: RwLock::new(HashMap::new()),
            event_tx,
        });
        (engine, event_rx)
    }

    /// Bind an additional UDP SIP listener on `bind_addr` (multi-IP / multi-port).
    pub async fn add_udp_listener(self: &Arc<Self>, bind_addr: &str) -> Result<SocketAddr, std::io::Error> {
        let socket = Arc::new(UdpSocket::bind(bind_addr).await?);
        let local_addr = socket.local_addr()?;
        self.listeners.write().await.push(Arc::clone(&socket));

        let engine_ref = Arc::clone(self);
        tokio::spawn(async move {
            let mut buf = vec![0u8; 65535];
            loop {
                match socket.recv_from(&mut buf).await {
                    Ok((n, source)) => {
                        if let Ok(req) = parser::parse_request(&buf[..n]) {
                            // Auto-register REGISTER requests in location table
                            if req.method == Method::Register {
                                if let Some(aor) = req.headers.iter().find_map(|h| match h {
                                    Header::To(t) => Some(t.uri.to_string()),
                                    _ => None,
                                }) {
                                    engine_ref.registrar.write().await.insert(aor, source);
                                }
                                let ok = SipResponse {
                                    version: SipVersion::two_dot_zero(),
                                    status_code: 200,
                                    reason_phrase: "OK".to_string(),
                                    headers: req.headers.clone(),
                                    body: vec![],
                                };
                                let _ = socket.send_to(&ok.to_bytes(), source).await;
                            }
                            let _ = engine_ref
                                .event_tx
                                .send(EngineSipEvent {
                                    listener_addr: local_addr,
                                    source,
                                    request: req,
                                })
                                .await;
                        }
                    }
                    Err(_) => break,
                }
            }
        });

        Ok(local_addr)
    }

    /// Return all bound SIP listener addresses on this engine.
    pub async fn listener_addrs(&self) -> Vec<SocketAddr> {
        let guard = self.listeners.read().await;
        guard.iter().filter_map(|s| s.local_addr().ok()).collect()
    }

    /// Manually register an AoR -> contact `SocketAddr` in the location table.
    pub async fn register_location(&self, aor: &str, contact: SocketAddr) {
        self.registrar.write().await.insert(aor.to_string(), contact);
    }

    /// Look up a registered AoR's `SocketAddr` in the location table.
    pub async fn lookup_location(&self, aor: &str) -> Option<SocketAddr> {
        self.registrar.read().await.get(aor).copied()
    }

    /// Proxy-forward a SIP request out of a chosen listener index, prepending a proxy `Via`.
    pub async fn forward_request(
        &self,
        listener_idx: usize,
        mut req: SipRequest,
        target: SocketAddr,
        branch: &str,
    ) -> Result<(), std::io::Error> {
        let listeners = self.listeners.read().await;
        let sock = listeners
            .get(listener_idx)
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "Invalid listener index"))?;
        let local_addr = sock.local_addr()?;

        let via = Header::Via(ViaHeader {
            protocol: "SIP/2.0".to_string(),
            transport: Transport::Udp,
            host: local_addr.ip().to_string(),
            port: Some(local_addr.port()),
            branch: Some(branch.to_string()),
            parameters: vec![("branch".to_string(), Some(branch.to_string()))],
        });
        req.headers.insert(0, via);

        sock.send_to(&req.to_bytes(), target).await?;
        Ok(())
    }
}

/// RTPEngine-style bidirectional RTP relay pair with optional live audio tap for Voice AI.
pub struct MediaRelaySession {
    pub session_id: String,
    pub a_leg_addr: SocketAddr,
    pub b_leg_addr: SocketAddr,
    a_peer: Arc<RwLock<Option<SocketAddr>>>,
    b_peer: Arc<RwLock<Option<SocketAddr>>>,
}

impl MediaRelaySession {
    /// Bind an A-leg and B-leg UDP socket pair on `bind_ip` and start bidirectional RTP relaying
    /// (symmetric RTP auto-learns peer addresses on first packet, plus optional tap channel).
    pub async fn start(
        session_id: impl Into<String>,
        bind_ip: &str,
        tap_tx: Option<mpsc::Sender<RelayAudioTap>>,
    ) -> Result<Arc<Self>, std::io::Error> {
        let session_id = session_id.into();
        let sock_a = Arc::new(UdpSocket::bind(format!("{}:0", bind_ip)).await?);
        let sock_b = Arc::new(UdpSocket::bind(format!("{}:0", bind_ip)).await?);
        let a_leg_addr = sock_a.local_addr()?;
        let b_leg_addr = sock_b.local_addr()?;

        let a_peer = Arc::new(RwLock::new(None));
        let b_peer = Arc::new(RwLock::new(None));

        let session = Arc::new(MediaRelaySession {
            session_id: session_id.clone(),
            a_leg_addr,
            b_leg_addr,
            a_peer: Arc::clone(&a_peer),
            b_peer: Arc::clone(&b_peer),
        });

        spawn_relay_leg(
            session_id.clone(),
            RelayLeg::ALeg,
            Arc::clone(&sock_a),
            Arc::clone(&sock_b),
            Arc::clone(&a_peer),
            Arc::clone(&b_peer),
            tap_tx.clone(),
        );
        spawn_relay_leg(
            session_id,
            RelayLeg::BLeg,
            sock_b,
            sock_a,
            b_peer,
            a_peer,
            tap_tx,
        );

        Ok(session)
    }

    /// Pre-configure known peer addresses (or let symmetric RTP learn them automatically).
    pub async fn set_peers(&self, a_peer: Option<SocketAddr>, b_peer: Option<SocketAddr>) {
        *self.a_peer.write().await = a_peer;
        *self.b_peer.write().await = b_peer;
    }
}

fn spawn_relay_leg(
    session_id: String,
    leg: RelayLeg,
    recv_sock: Arc<UdpSocket>,
    send_sock: Arc<UdpSocket>,
    own_peer: Arc<RwLock<Option<SocketAddr>>>,
    other_peer: Arc<RwLock<Option<SocketAddr>>>,
    tap_tx: Option<mpsc::Sender<RelayAudioTap>>,
) {
    tokio::spawn(async move {
        let mut buf = vec![0u8; 2048];
        loop {
            match recv_sock.recv_from(&mut buf).await {
                Ok((n, src)) => {
                    // Symmetric RTP: learn/update this leg's source address
                    {
                        let mut guard = own_peer.write().await;
                        if *guard != Some(src) {
                            *guard = Some(src);
                        }
                    }
                    // Forward to opposite leg if known
                    if let Some(dest) = *other_peer.read().await {
                        let _ = send_sock.send_to(&buf[..n], dest).await;
                    }
                    // Optional zero-copy tap for Voice AI / recording
                    if let Some(ref tx) = tap_tx {
                        if let Ok(packet) = RtpPacket::parse(&buf[..n]) {
                            let _ = tx
                                .send(RelayAudioTap {
                                    session_id: session_id.clone(),
                                    leg,
                                    packet,
                                })
                                .await;
                        }
                    }
                }
                Err(_) => break,
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn test_multi_ip_sip_engine_and_registrar() {
        let (engine1, _rx1) = SipEngine::new();
        let (engine2, _rx2) = SipEngine::new();

        let l1 = engine1.add_udp_listener("127.0.0.1:0").await.unwrap();
        let l2 = engine1.add_udp_listener("127.0.0.1:0").await.unwrap();
        let l3 = engine2.add_udp_listener("127.0.0.1:0").await.unwrap();

        assert_ne!(l1, l2);
        assert_eq!(engine1.listener_addrs().await.len(), 2);
        assert_eq!(engine2.listener_addrs().await.len(), 1);
        assert_ne!(l3.port(), 0);

        let peer_addr: SocketAddr = "127.0.0.1:5099".parse().unwrap();
        engine1.register_location("sip:alice@zerosip.local", peer_addr).await;
        assert_eq!(
            engine1.lookup_location("sip:alice@zerosip.local").await,
            Some(peer_addr)
        );
        // Isolated per-engine state (no global singleton)
        assert_eq!(engine2.lookup_location("sip:alice@zerosip.local").await, None);
    }

    #[tokio::test]
    async fn test_media_relay_bidirectional_and_ai_tap() {
        let (tap_tx, mut tap_rx) = mpsc::channel(32);
        let relay = MediaRelaySession::start("call-relay-1", "127.0.0.1", Some(tap_tx))
            .await
            .unwrap();

        let peer_a = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let peer_b = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        relay
            .set_peers(Some(peer_a.local_addr().unwrap()), Some(peer_b.local_addr().unwrap()))
            .await;

        let pkt = RtpPacket {
            version: 2,
            padding: false,
            extension: false,
            csrc_count: 0,
            marker: false,
            payload_type: 0,
            sequence_number: 42,
            timestamp: 160,
            ssrc: 0xAABBCCDD,
            csrc_list: vec![],
            payload: vec![0x11, 0x22, 0x33, 0x44],
        };

        // A sends to relay A-leg -> B receives from relay B-leg + tap receives copy
        peer_a.send_to(&pkt.to_bytes(), relay.a_leg_addr).await.unwrap();

        let mut buf = [0u8; 512];
        let (n, _) = tokio::time::timeout(Duration::from_secs(1), peer_b.recv_from(&mut buf))
            .await
            .unwrap()
            .unwrap();
        let relayed = RtpPacket::parse(&buf[..n]).unwrap();
        assert_eq!(relayed.payload, vec![0x11, 0x22, 0x33, 0x44]);

        let tapped = tokio::time::timeout(Duration::from_secs(1), tap_rx.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(tapped.session_id, "call-relay-1");
        assert_eq!(tapped.leg, RelayLeg::ALeg);
        assert_eq!(tapped.packet.sequence_number, 42);
    }

    #[tokio::test]
    async fn test_sip_engine_1000_concurrent_registrations() {
        let (engine, _rx) = SipEngine::new();
        let mut handles = Vec::with_capacity(1000);
        for i in 0..1000u16 {
            let eng = Arc::clone(&engine);
            handles.push(tokio::spawn(async move {
                let aor = format!("sip:user{}@zerosip.local", i);
                let addr: SocketAddr = format!("10.0.0.{}:{}", (i % 250) + 1, 5000 + i)
                    .parse()
                    .unwrap();
                eng.register_location(&aor, addr).await;
                assert_eq!(eng.lookup_location(&aor).await, Some(addr));
            }));
        }
        for h in handles {
            h.await.unwrap();
        }
    }
}
