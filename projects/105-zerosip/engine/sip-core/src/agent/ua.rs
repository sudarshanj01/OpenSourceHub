// ---------------------------------------------------------------------------
// agent/ua.rs — User Agent implementation
// ---------------------------------------------------------------------------

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::sync::{mpsc, Mutex};

use crate::dialog::{Dialog, DialogId};
use crate::agent::auth;

use crate::error::ParseError;
use crate::parser;
use crate::rtp::session::RtpSession;
use crate::sdp::parser::parse_sdp;
use crate::transaction::manager::{TransactionManager, TransactionManagerEvent};
use crate::transaction::TransactionKey;
use crate::transport::UdpTransport;
use crate::types::*;

/// High-level events emitted by the UserAgent to applications/bindings.
#[derive(Debug)]
pub enum UserAgentEvent {
    IncomingCall {
        call_id: String,
        from: String,
        to: String,
        sdp: Option<Vec<u8>>,
    },
    CallRinging {
        call_id: String,
    },
    CallAnswered {
        call_id: String,
    },
    CallHungUp {
        call_id: String,
    },
    CallFailed {
        call_id: String,
        code: u16,
        reason: String,
    },
    /// Outgoing registration succeeded
    Registered {
        aor: String,
    },
    /// Outgoing registration failed
    RegistrationFailed {
        aor: String,
        code: u16,
        reason: String,
    },
    /// Incoming RTP audio frame for an active call
    AudioFrame {
        call_id: String,
        payload_type: u8,
        sequence_number: u16,
        timestamp: u32,
        payload: Vec<u8>,
    },
    /// Incoming SIP MESSAGE (RFC 3428 instant message / SMS)
    MessageReceived {
        from: String,
        to: String,
        body: String,
    },
}

/// Active RTP media state bound to a call.
#[derive(Clone)]
pub struct CallMedia {
    pub rtp_session: Arc<RtpSession>,
    pub remote_rtp_addr: Option<SocketAddr>,
    pub payload_type: u8,
}

#[derive(Debug, Clone)]
pub struct RegistrationContext {
    pub registrar: String,
    pub aor: String,
    pub username: String,
    pub password: String,
    pub expiry: u32,
    pub attempts: u32,
    pub last_request: SipRequest,
}

use crate::transport::dns::DnsResolver;

/// High-level User Agent engine for making and receiving SIP calls.
pub struct UserAgent {
    pub local_addr: SocketAddr,
    public_ip: Arc<Mutex<Option<std::net::IpAddr>>>,
    transaction_manager: Arc<TransactionManager>,
    dns_resolver: Arc<DnsResolver>,
    dialogs: Arc<Mutex<HashMap<DialogId, Dialog>>>,
    call_dialogs: Arc<Mutex<HashMap<String, DialogId>>>,
    media_sessions: Arc<Mutex<HashMap<String, CallMedia>>>,
    call_credentials: Arc<Mutex<HashMap<String, (String, String, u32)>>>,
    pending_invites: Arc<Mutex<HashMap<TransactionKey, (SipRequest, SocketAddr)>>>,
    incoming_invites: Arc<Mutex<HashMap<String, (TransactionKey, SipRequest)>>>,
    registrations: Arc<Mutex<HashMap<String, RegistrationContext>>>,
    ua_event_tx: mpsc::Sender<UserAgentEvent>,
}

impl UserAgent {
    /// Initialize a new UserAgent bound to the specified local network address.
    pub async fn new(bind_addr: &str) -> Result<(Arc<Self>, mpsc::Receiver<UserAgentEvent>), std::io::Error> {
        let (transport, mut udp_rx) = UdpTransport::bind(bind_addr).await?;
        let local_addr = transport.local_addr();
        let transport_arc = Arc::new(transport);

        let (unified_tx, unified_rx) = mpsc::channel(256);
        
        // Forward UDP messages to unified channel
        let udp_tx = unified_tx.clone();
        tokio::spawn(async move {
            while let Some(msg) = udp_rx.recv().await {
                let _ = udp_tx.send(msg).await;
            }
        });

        // Initialize TLS transport (if possible)
        let (tls_tx, mut tls_rx) = mpsc::channel(256);
        let tls_transport = match crate::transport::tls::TlsTransport::new(tls_tx) {
            Ok(tls) => {
                let tls_unified_tx = unified_tx.clone();
                tokio::spawn(async move {
                    while let Some(msg) = tls_rx.recv().await {
                        let _ = tls_unified_tx.send(msg).await;
                    }
                });
                Some(Arc::new(tls))
            }
            Err(e) => {
                eprintln!("Failed to initialize TLS transport: {}", e);
                None
            }
        };

        let (transaction_manager, mut tm_events) =
            TransactionManager::new(transport_arc, tls_transport, unified_rx).await;

        let dialogs = Arc::new(Mutex::new(HashMap::new()));
        let call_dialogs = Arc::new(Mutex::new(HashMap::new()));
        let media_sessions = Arc::new(Mutex::new(HashMap::new()));
        let call_credentials = Arc::new(Mutex::new(HashMap::new()));
        let pending_invites = Arc::new(Mutex::new(HashMap::new()));
        let incoming_invites = Arc::new(Mutex::new(HashMap::new()));
        let registrations = Arc::new(Mutex::new(HashMap::new()));

        let (ua_event_tx, ua_event_rx) = mpsc::channel(256);

        let dns_resolver = Arc::new(DnsResolver::new());

        let ua = Arc::new(UserAgent {
            local_addr,
            public_ip: Arc::new(Mutex::new(None)),
            transaction_manager,
            dns_resolver,
            dialogs: Arc::clone(&dialogs),
            call_dialogs: Arc::clone(&call_dialogs),
            media_sessions: Arc::clone(&media_sessions),
            call_credentials: Arc::clone(&call_credentials),
            pending_invites: Arc::clone(&pending_invites),
            incoming_invites: Arc::clone(&incoming_invites),
            registrations: Arc::clone(&registrations),
            ua_event_tx: ua_event_tx.clone(),
        });

        // Spawn background task processing transaction manager events
        let ua_clone = Arc::clone(&ua);
        tokio::spawn(async move {
            while let Some(event) = tm_events.recv().await {
                ua_clone.handle_tm_event(event, &ua_event_tx).await;
            }
        });

        Ok((ua, ua_event_rx))
    }

    /// Explicitly set the public IP address advertised in SDP, Via, and Contact headers (e.g. behind NAT).
    pub async fn set_public_ip(&self, ip: std::net::IpAddr) {
        *self.public_ip.lock().await = Some(ip);
    }

    /// Query a STUN server (e.g. "stun.l.google.com:19302" or "74.125.250.129:19302") and cache
    /// the discovered public IP so outgoing/answered calls advertise a routable address in SDP.
    pub async fn discover_public_ip(&self, stun_server: &str) -> Result<SocketAddr, ParseError> {
        let addr: SocketAddr = stun_server
            .parse()
            .map_err(|_| ParseError::MalformedMessage(format!("Invalid STUN server address: {}", stun_server)))?;
        let sock = tokio::net::UdpSocket::bind("0.0.0.0:0")
            .await
            .map_err(|e| ParseError::MalformedMessage(e.to_string()))?;
        let mapped = crate::transport::stun::discover_mapped_addr(&sock, addr, std::time::Duration::from_secs(3))
            .await
            .map_err(|e| ParseError::MalformedMessage(format!("STUN discovery failed: {}", e)))?;
        *self.public_ip.lock().await = Some(mapped.ip());
        Ok(mapped)
    }

    /// Resolve the IP address to advertise for a given remote peer (never returns `0.0.0.0`).
    async fn advertised_ip_for(&self, dest: SocketAddr) -> String {
        if let Some(ip) = *self.public_ip.lock().await {
            return ip.to_string();
        }
        let local_ip = self.local_addr.ip();
        if !local_ip.is_unspecified() {
            return local_ip.to_string();
        }
        // Zero-packet OS routing-table lookup to pick the real outbound interface IP
        if let Ok(sock) = std::net::UdpSocket::bind("0.0.0.0:0") {
            if sock.connect(dest).is_ok() {
                if let Ok(addr) = sock.local_addr() {
                    if !addr.ip().is_unspecified() {
                        return addr.ip().to_string();
                    }
                }
            }
        }
        "127.0.0.1".to_string()
    }

    /// Send a SIP MESSAGE (RFC 3428) instant message / SMS to a peer.
    pub async fn send_message(&self, target_uri_str: &str, text: &str) -> Result<TransactionKey, ParseError> {
        let target_uri = parser::uri::sip_uri(target_uri_str.as_bytes())
            .map_err(|_| ParseError::MalformedMessage("Invalid MESSAGE target SIP URI".into()))?
            .1;
        let dest_addrs = self
            .dns_resolver
            .resolve_sip_target(&target_uri.host, target_uri.port, target_uri.scheme.clone(), None)
            .await
            .map_err(ParseError::MalformedMessage)?;
        let dest_addr = dest_addrs
            .into_iter()
            .next()
            .ok_or_else(|| ParseError::MalformedMessage(format!("No resolved addresses for {}", target_uri.host)))?;

        let adv_ip = self.advertised_ip_for(dest_addr).await;
        let call_id = format!("msg-{}", rand_id());
        let local_tag = format!("tag-{}", rand_id());
        let branch_id = format!("z9hG4bK-{}", rand_id());
        let body = text.as_bytes().to_vec();

        let req = SipRequest {
            method: Method::Extension("MESSAGE".to_string()),
            uri: target_uri.clone(),
            version: SipVersion::two_dot_zero(),
            headers: vec![
                Header::Via(ViaHeader {
                    protocol: "SIP/2.0".to_string(),
                    transport: Transport::Udp,
                    host: adv_ip.clone(),
                    port: Some(self.local_addr.port()),
                    branch: Some(branch_id.clone()),
                    parameters: vec![("branch".to_string(), Some(branch_id)), ("rport".to_string(), None)],
                }),
                Header::From(NameAddr {
                    display_name: None,
                    uri: SipUri {
                        scheme: Scheme::Sip,
                        user: Some("agent".to_string()),
                        password: None,
                        host: adv_ip,
                        port: Some(self.local_addr.port()),
                        parameters: vec![],
                        headers: vec![],
                    },
                    tag: Some(local_tag.clone()),
                    parameters: vec![("tag".to_string(), Some(local_tag))],
                }),
                Header::To(NameAddr {
                    display_name: None,
                    uri: target_uri,
                    tag: None,
                    parameters: vec![],
                }),
                Header::CallId(call_id),
                Header::CSeq(CSeqHeader {
                    sequence: 1,
                    method: Method::Extension("MESSAGE".to_string()),
                }),
                Header::MaxForwards(70),
                Header::ContentType("text/plain".to_string()),
                Header::ContentLength(body.len() as u32),
            ],
            body,
        };

        self.transaction_manager
            .send_request(req, dest_addr)
            .await
            .map_err(|e| ParseError::MalformedMessage(e.to_string()))
    }

    /// Send a SIP OPTIONS ping/keepalive request to a peer or trunk.
    pub async fn send_options(&self, target_uri_str: &str) -> Result<TransactionKey, ParseError> {
        let target_uri = parser::uri::sip_uri(target_uri_str.as_bytes())
            .map_err(|_| ParseError::MalformedMessage("Invalid OPTIONS target SIP URI".into()))?
            .1;
        let dest_addrs = self
            .dns_resolver
            .resolve_sip_target(&target_uri.host, target_uri.port, target_uri.scheme.clone(), None)
            .await
            .map_err(ParseError::MalformedMessage)?;
        let dest_addr = dest_addrs
            .into_iter()
            .next()
            .ok_or_else(|| ParseError::MalformedMessage(format!("No resolved addresses for {}", target_uri.host)))?;

        let adv_ip = self.advertised_ip_for(dest_addr).await;
        let call_id = format!("opt-{}", rand_id());
        let local_tag = format!("tag-{}", rand_id());
        let branch_id = format!("z9hG4bK-{}", rand_id());

        let req = SipRequest {
            method: Method::Options,
            uri: target_uri.clone(),
            version: SipVersion::two_dot_zero(),
            headers: vec![
                Header::Via(ViaHeader {
                    protocol: "SIP/2.0".to_string(),
                    transport: Transport::Udp,
                    host: adv_ip.clone(),
                    port: Some(self.local_addr.port()),
                    branch: Some(branch_id.clone()),
                    parameters: vec![("branch".to_string(), Some(branch_id)), ("rport".to_string(), None)],
                }),
                Header::From(NameAddr {
                    display_name: None,
                    uri: SipUri {
                        scheme: Scheme::Sip,
                        user: Some("agent".to_string()),
                        password: None,
                        host: adv_ip,
                        port: Some(self.local_addr.port()),
                        parameters: vec![],
                        headers: vec![],
                    },
                    tag: Some(local_tag.clone()),
                    parameters: vec![("tag".to_string(), Some(local_tag))],
                }),
                Header::To(NameAddr {
                    display_name: None,
                    uri: target_uri,
                    tag: None,
                    parameters: vec![],
                }),
                Header::CallId(call_id),
                Header::CSeq(CSeqHeader {
                    sequence: 1,
                    method: Method::Options,
                }),
                Header::MaxForwards(70),
                Header::ContentLength(0),
            ],
            body: vec![],
        };

        self.transaction_manager
            .send_request(req, dest_addr)
            .await
            .map_err(|e| ParseError::MalformedMessage(e.to_string()))
    }

    /// Place an outgoing call with optional SIP Digest credentials (used on 401/407 challenges).
    pub async fn make_call_with_auth(
        &self,
        target_uri_str: &str,
        local_sdp: Option<Vec<u8>>,
        username: Option<&str>,
        password: Option<&str>,
    ) -> Result<TransactionKey, ParseError> {
        let key = self.make_call(target_uri_str, local_sdp).await?;
        if let (Some(u), Some(p)) = (username, password) {
            if let Some((req, _)) = self.pending_invites.lock().await.get(&key) {
                if let Some(cid) = req.call_id() {
                    self.call_credentials
                        .lock()
                        .await
                        .insert(cid.to_string(), (u.to_string(), p.to_string(), 0));
                }
            }
        }
        Ok(key)
    }

    /// Place an outgoing call to the specified target SIP URI.
    pub async fn make_call(
        &self,
        target_uri_str: &str,
        local_sdp: Option<Vec<u8>>,
    ) -> Result<TransactionKey, ParseError> {
        let target_uri = parser::uri::sip_uri(target_uri_str.as_bytes())
            .map_err(|_| ParseError::MalformedMessage("Invalid target SIP URI".into()))?
            .1;

        let host = target_uri.host.clone();
        
        let dest_addrs = self.dns_resolver.resolve_sip_target(
            &host,
            target_uri.port,
            target_uri.scheme.clone(),
            None,
        ).await.map_err(|e| ParseError::MalformedMessage(e))?;

        let dest_addr = dest_addrs.into_iter().next()
            .ok_or_else(|| ParseError::MalformedMessage(format!("No resolved addresses for {}", host)))?;

        let call_id = format!("call-{}", rand_id());
        let local_tag = format!("tag-{}", rand_id());
        let adv_ip = self.advertised_ip_for(dest_addr).await;

        // Bind an RTP session automatically when caller doesn't supply a custom SDP
        let body = match local_sdp {
            Some(sdp) if !sdp.is_empty() => sdp,
            _ => {
                let media = self.allocate_media_session(&call_id, None, 0).await?;
                build_sdp(&adv_ip, media.rtp_session.local_addr.port(), "sendrecv")
            }
        };

        let branch_id = format!("z9hG4bK-{}", rand_id());
        let mut headers = vec![
            Header::Via(ViaHeader {
                protocol: "SIP/2.0".to_string(),
                transport: Transport::Udp,
                host: adv_ip.clone(),
                port: Some(self.local_addr.port()),
                branch: Some(branch_id.clone()),
                parameters: vec![("branch".to_string(), Some(branch_id)), ("rport".to_string(), None)],
            }),
            Header::From(NameAddr {
                display_name: None,
                uri: SipUri {
                    scheme: Scheme::Sip,
                    user: Some("agent".to_string()),
                    password: None,
                    host: adv_ip.clone(),
                    port: Some(self.local_addr.port()),
                    parameters: vec![],
                    headers: vec![],
                },
                tag: Some(local_tag.clone()),
                parameters: vec![("tag".to_string(), Some(local_tag.clone()))],
            }),
            Header::To(NameAddr {
                display_name: None,
                uri: target_uri.clone(),
                tag: None,
                parameters: vec![],
            }),
            Header::CallId(call_id.clone()),
            Header::CSeq(CSeqHeader {
                sequence: 1,
                method: Method::Invite,
            }),
            Header::Contact(ContactValue::Addresses(vec![NameAddr {
                display_name: None,
                uri: SipUri {
                    scheme: Scheme::Sip,
                    user: Some("agent".to_string()),
                    password: None,
                    host: self.local_addr.ip().to_string(),
                    port: Some(self.local_addr.port()),
                    parameters: vec![],
                    headers: vec![],
                },
                tag: None,
                parameters: vec![],
            }])),
            Header::MaxForwards(70),
        ];

        if !body.is_empty() {
            headers.push(Header::ContentType("application/sdp".to_string()));
            headers.push(Header::ContentLength(body.len() as u32));
        }

        let request = SipRequest {
            method: Method::Invite,
            uri: target_uri,
            version: SipVersion::two_dot_zero(),
            headers,
            body,
        };

        let key = self
            .transaction_manager
            .send_request(request.clone(), dest_addr)
            .await
            .map_err(|e| ParseError::MalformedMessage(e.to_string()))?;

        self.pending_invites
            .lock()
            .await
            .insert(key.clone(), (request, dest_addr));

        Ok(key)
    }

    /// Hang up an active call by Call-ID.
    pub async fn hangup_by_call_id(&self, call_id: &str) -> Result<(), ParseError> {
        let dialog_id = self.call_dialogs.lock().await.get(call_id).cloned();
        if let Some(id) = dialog_id {
            self.hangup(&id).await?;
        }
        self.media_sessions.lock().await.remove(call_id);
        Ok(())
    }

    /// Abort an outgoing call that has not been answered yet by sending CANCEL (RFC 3261 §9).
    pub async fn cancel(&self, call_id: &str) -> Result<(), ParseError> {
        let found = {
            let pending = self.pending_invites.lock().await;
            pending
                .iter()
                .find(|(_, (req, _))| req.call_id() == Some(call_id))
                .map(|(k, (req, dest))| (k.clone(), req.clone(), *dest))
        };

        if let Some((_key, orig_req, dest_addr)) = found {
            let mut cancel_headers = Vec::new();
            for h in &orig_req.headers {
                match h {
                    Header::Via(_)
                    | Header::From(_)
                    | Header::To(_)
                    | Header::CallId(_)
                    | Header::MaxForwards(_) => cancel_headers.push(h.clone()),
                    Header::CSeq(c) => cancel_headers.push(Header::CSeq(CSeqHeader {
                        sequence: c.sequence,
                        method: Method::Cancel,
                    })),
                    _ => {}
                }
            }
            cancel_headers.push(Header::ContentLength(0));

            let cancel_req = SipRequest {
                method: Method::Cancel,
                uri: orig_req.uri.clone(),
                version: SipVersion::two_dot_zero(),
                headers: cancel_headers,
                body: vec![],
            };

            let _ = self.transaction_manager.send_request(cancel_req, dest_addr).await;
            self.media_sessions.lock().await.remove(call_id);
        }
        Ok(())
    }

    /// Hang up an active call by sending BYE.
    pub async fn hangup(&self, dialog_id: &DialogId) -> Result<(), ParseError> {
        let mut map = self.dialogs.lock().await;
        if let Some(dialog) = map.get_mut(dialog_id) {
            let bye_req = dialog.create_bye();
            let host = dialog.remote_target.host.clone();
            let dest_addrs = self
                .dns_resolver
                .resolve_sip_target(&host, dialog.remote_target.port, dialog.remote_target.scheme.clone(), None)
                .await
                .map_err(ParseError::MalformedMessage)?;

            let dest_addr = dest_addrs
                .into_iter()
                .next()
                .ok_or_else(|| ParseError::MalformedMessage(format!("No resolved addresses for {}", host)))?;

            self.transaction_manager
                .send_request(bye_req, dest_addr)
                .await
                .map_err(|e| ParseError::MalformedMessage(e.to_string()))?;
            dialog.state = crate::dialog::DialogState::Terminated;
        }
        self.media_sessions.lock().await.remove(&dialog_id.call_id);
        Ok(())
    }

    /// Send an encoded audio frame (e.g. PCMU/PCMA) to the remote peer for an active call.
    pub async fn send_audio_frame(
        &self,
        call_id: &str,
        payload: Vec<u8>,
        samples_count: u32,
    ) -> Result<(), ParseError> {
        let media = self
            .media_sessions
            .lock()
            .await
            .get(call_id)
            .cloned()
            .ok_or_else(|| ParseError::MalformedMessage(format!("No media session for call {}", call_id)))?;

        let dest = media
            .remote_rtp_addr
            .ok_or_else(|| ParseError::MalformedMessage(format!("Remote RTP address not negotiated yet for {}", call_id)))?;

        media.rtp_session.send_audio_frame(payload, samples_count, dest).await
    }

    /// Resample 16-bit signed PCM from `sample_rate` (e.g. 16000/24000 Hz) to 8000 Hz,
    /// encode using the call's negotiated codec (PCMU/PCMA), and transmit over RTP.
    pub async fn send_pcm_audio(
        &self,
        call_id: &str,
        pcm16: &[i16],
        sample_rate: u32,
    ) -> Result<(), ParseError> {
        let media = self
            .media_sessions
            .lock()
            .await
            .get(call_id)
            .cloned()
            .ok_or_else(|| ParseError::MalformedMessage(format!("No media session for call {}", call_id)))?;

        let dest = media
            .remote_rtp_addr
            .ok_or_else(|| ParseError::MalformedMessage(format!("Remote RTP address not negotiated yet for {}", call_id)))?;

        let pcm_8k = crate::rtp::codec::resample_pcm16(pcm16, sample_rate, 8000);
        let samples_count = pcm_8k.len() as u32;
        let payload = if media.payload_type == 8 {
            crate::rtp::codec::encode_pcma_buffer(&pcm_8k)
        } else {
            crate::rtp::codec::encode_pcmu_buffer(&pcm_8k)
        };

        media.rtp_session.send_audio_frame(payload, samples_count, dest).await
    }

    /// Send an RFC 4733 DTMF digit to the remote peer for an active call.
    pub async fn send_dtmf(
        &self,
        call_id: &str,
        digit: char,
        duration_ms: u32,
    ) -> Result<(), ParseError> {
        let media = self
            .media_sessions
            .lock()
            .await
            .get(call_id)
            .cloned()
            .ok_or_else(|| ParseError::MalformedMessage(format!("No media session for call {}", call_id)))?;

        let dest = media
            .remote_rtp_addr
            .ok_or_else(|| ParseError::MalformedMessage(format!("Remote RTP address not negotiated yet for {}", call_id)))?;

        media.rtp_session.send_dtmf(digit, duration_ms, dest).await
    }

    /// Return the local RTP socket address bound for a call, if any.
    pub async fn local_rtp_addr(&self, call_id: &str) -> Option<SocketAddr> {
        self.media_sessions.lock().await.get(call_id).map(|m| m.rtp_session.local_addr)
    }

    /// Return the negotiated remote RTP socket address for a call, if known.
    pub async fn remote_rtp_addr(&self, call_id: &str) -> Option<SocketAddr> {
        self.media_sessions.lock().await.get(call_id).and_then(|m| m.remote_rtp_addr)
    }

    /// Build an opt-in SDES SRTP (`RTP/SAVP`) SDP offer with a freshly generated `a=crypto:` line.
    /// Returns `(sdp_bytes, local_srtp_context)` so callers who want encrypted media opt in explicitly.
    pub async fn build_srtp_offer(
        &self,
        call_id: &str,
        dest: SocketAddr,
    ) -> Result<(Vec<u8>, crate::rtp::SrtpContext), ParseError> {
        let media = self.allocate_media_session(call_id, None, 0).await?;
        let adv_ip = self.advertised_ip_for(dest).await;
        let port = media.rtp_session.local_addr.port();
        let srtp_ctx = crate::rtp::SrtpContext::generate();
        let crypto_line = srtp_ctx.to_sdes_attribute(1);
        let sdp = format!(
            "v=0\r\n\
             o=- 12345 12346 IN IP4 {adv_ip}\r\n\
             s=-\r\n\
             c=IN IP4 {adv_ip}\r\n\
             t=0 0\r\n\
             m=audio {port} RTP/SAVP 0 8 101\r\n\
             a=crypto:{crypto_line}\r\n\
             a=rtpmap:0 PCMU/8000\r\n\
             a=rtpmap:8 PCMA/8000\r\n\
             a=rtpmap:101 telephone-event/8000\r\n\
             a=fmtp:101 0-16\r\n\
             a=sendrecv\r\n"
        );
        Ok((sdp.into_bytes(), srtp_ctx))
    }

    /// Bind an RTP session for `call_id` and forward incoming RTP packets as `UserAgentEvent::AudioFrame`.
    async fn allocate_media_session(
        &self,
        call_id: &str,
        remote_rtp_addr: Option<SocketAddr>,
        payload_type: u8,
    ) -> Result<CallMedia, ParseError> {
        let bind_ip = self.local_addr.ip().to_string();
        let (rtp_session, mut rtp_rx) = RtpSession::bind(&format!("{}:0", bind_ip), payload_type)
            .await
            .map_err(|e| ParseError::MalformedMessage(format!("Failed to bind RTP socket: {}", e)))?;

        let call_id_owned = call_id.to_string();
        let event_tx = self.ua_event_tx.clone();
        tokio::spawn(async move {
            while let Some(pkt) = rtp_rx.recv().await {
                let _ = event_tx
                    .send(UserAgentEvent::AudioFrame {
                        call_id: call_id_owned.clone(),
                        payload_type: pkt.payload_type,
                        sequence_number: pkt.sequence_number,
                        timestamp: pkt.timestamp,
                        payload: pkt.payload,
                    })
                    .await;
            }
        });

        let media = CallMedia {
            rtp_session,
            remote_rtp_addr,
            payload_type,
        };
        self.media_sessions.lock().await.insert(call_id.to_string(), media.clone());
        Ok(media)
    }

    /// Put an active call on hold by Call-ID.
    pub async fn hold_by_call_id(&self, call_id: &str) -> Result<(), ParseError> {
        let dialog_id = self.call_dialogs.lock().await.get(call_id).cloned();
        if let Some(id) = dialog_id {
            self.hold(&id).await?;
        }
        Ok(())
    }

    /// Resume a held call by Call-ID.
    pub async fn resume_by_call_id(&self, call_id: &str) -> Result<(), ParseError> {
        let dialog_id = self.call_dialogs.lock().await.get(call_id).cloned();
        if let Some(id) = dialog_id {
            self.resume(&id).await?;
        }
        Ok(())
    }

    /// Transfer an active call by Call-ID using REFER (RFC 3515).
    pub async fn transfer_by_call_id(&self, call_id: &str, target_uri: &str) -> Result<(), ParseError> {
        let dialog_id = self.call_dialogs.lock().await.get(call_id).cloned();
        if let Some(id) = dialog_id {
            self.transfer(&id, target_uri).await?;
        }
        Ok(())
    }

    /// Put an active call on hold by sending a re-INVITE with a=sendonly.
    pub async fn hold(&self, dialog_id: &DialogId) -> Result<(), ParseError> {
        self.reinvite(dialog_id, "a=sendonly").await
    }

    /// Resume a held call by sending a re-INVITE with a=sendrecv.
    pub async fn resume(&self, dialog_id: &DialogId) -> Result<(), ParseError> {
        self.reinvite(dialog_id, "a=sendrecv").await
    }

    /// Internal helper to send a re-INVITE in a dialog.
    async fn reinvite(&self, dialog_id: &DialogId, sdp_attribute: &str) -> Result<(), ParseError> {
        let rtp_port = self
            .media_sessions
            .lock()
            .await
            .get(&dialog_id.call_id)
            .map(|m| m.rtp_session.local_addr.port())
            .unwrap_or(8000);
        let direction = sdp_attribute.strip_prefix("a=").unwrap_or(sdp_attribute);
        let sdp = build_sdp(&self.local_addr.ip().to_string(), rtp_port, direction);

        let mut map = self.dialogs.lock().await;
        if let Some(dialog) = map.get_mut(dialog_id) {
            let reinvite_req = dialog.create_reinvite(Some(sdp));
            let host = dialog.remote_target.host.clone();
            
            // Re-resolve target for the re-INVITE
            let dest_addrs = self.dns_resolver.resolve_sip_target(
                &host,
                dialog.remote_target.port,
                dialog.remote_target.scheme.clone(),
                None,
            ).await.map_err(|e| ParseError::MalformedMessage(e))?;

            let dest_addr = dest_addrs.into_iter().next()
                .ok_or_else(|| ParseError::MalformedMessage(format!("No resolved addresses for {}", host)))?;

            let _ = self.transaction_manager.send_request(reinvite_req, dest_addr).await;
        }
        Ok(())
    }

    /// Transfer an active call to a new target using REFER (RFC 3515).
    pub async fn transfer(&self, dialog_id: &DialogId, target_uri: &str) -> Result<(), ParseError> {
        let mut map = self.dialogs.lock().await;
        if let Some(dialog) = map.get_mut(dialog_id) {
            let refer_req = dialog.create_refer(target_uri);
            let host = dialog.remote_target.host.clone();
            
            let dest_addrs = self.dns_resolver.resolve_sip_target(
                &host,
                dialog.remote_target.port,
                dialog.remote_target.scheme.clone(),
                None,
            ).await.map_err(|e| ParseError::MalformedMessage(e))?;

            let dest_addr = dest_addrs.into_iter().next()
                .ok_or_else(|| ParseError::MalformedMessage(format!("No resolved addresses for {}", host)))?;

            let _ = self.transaction_manager.send_request(refer_req, dest_addr).await;
        }
        Ok(())
    }

    /// Internal handler for TransactionManager events.
    pub async fn handle_tm_event(
        &self,
        event: TransactionManagerEvent,
        event_tx: &mpsc::Sender<UserAgentEvent>,
    ) {
        match event {
            TransactionManagerEvent::ClientResponse { key, response } => {
                let call_id_str = response.call_id().unwrap_or("").to_string();
                
                // Check if this response belongs to an active registration
                let mut regs = self.registrations.lock().await;
                if let Some(ctx) = regs.get_mut(&call_id_str) {
                    if response.status_code == 200 {
                        let aor = ctx.aor.clone();
                        let registrar = ctx.registrar.clone();
                        let username = ctx.username.clone();
                        let password = ctx.password.clone();
                        let expiry = ctx.expiry;
                        let _ = event_tx.send(UserAgentEvent::Registered { aor: aor.clone() }).await;
                        regs.remove(&call_id_str);
                        drop(regs);

                        // Auto-refresh registration at ~80% of expiry (minimum 30s) to keep trunks alive
                        if expiry >= 30 {
                            let refresh_secs = ((expiry as f64) * 0.8) as u64;
                            let tm_check = Arc::downgrade(&self.transaction_manager);
                            let dns_ref = Arc::clone(&self.dns_resolver);
                            let regs_ref = Arc::clone(&self.registrations);
                            let local_addr = self.local_addr;
                            tokio::spawn(async move {
                                tokio::time::sleep(std::time::Duration::from_secs(refresh_secs)).await;
                                if let Some(tm) = tm_check.upgrade() {
                                    let _ = refresh_registration(
                                        tm, dns_ref, regs_ref, local_addr, &registrar, &aor, &username, &password, expiry,
                                    )
                                    .await;
                                }
                            });
                        }
                    } else if response.status_code == 401 && ctx.attempts < 2 {
                        ctx.attempts += 1;
                        let ctx_clone = ctx.clone();
                        drop(regs);
                        self.handle_401_registration(&response, ctx_clone, call_id_str).await;
                    } else if response.status_code >= 400 {
                        let _ = event_tx.send(UserAgentEvent::RegistrationFailed {
                            aor: ctx.aor.clone(),
                            code: response.status_code,
                            reason: response.reason_phrase.clone(),
                        }).await;
                        regs.remove(&call_id_str);
                    }
                    return; // Handled as registration
                }
                drop(regs);

                // Existing pending invites handling...
                let mut pending = self.pending_invites.lock().await;
                if let Some((req, _dest)) = pending.get(&key) {
                    if response.is_success() {
                        if let Ok(dialog) = Dialog::from_client_response(req, &response) {
                            let dialog_id = dialog.id.clone();
                            let ack = dialog.create_ack();
                            let dest_host = dialog.remote_target.host.clone();
                            let dest_port = dialog.remote_target.port.unwrap_or(5060);

                            if let Ok(dest_addr) = format!("{}:{}", dest_host, dest_port).parse::<SocketAddr>() {
                                let _ = self.transaction_manager.send_request(ack, dest_addr).await;
                            }

                            if !response.body.is_empty() {
                                if let Some((remote_rtp_addr, pt)) = extract_remote_rtp_info(&response.body) {
                                    let mut media_map = self.media_sessions.lock().await;
                                    if let Some(media) = media_map.get_mut(&dialog_id.call_id) {
                                        media.remote_rtp_addr = Some(remote_rtp_addr);
                                        media.payload_type = pt;
                                    }
                                }
                            }

                            let call_id_str = req.call_id().unwrap_or("").to_string();
                            self.call_dialogs.lock().await.insert(call_id_str.clone(), dialog_id.clone());
                            self.dialogs.lock().await.insert(dialog_id.clone(), dialog);
                            let _ = event_tx
                                .send(UserAgentEvent::CallAnswered {
                                    call_id: call_id_str,
                                })
                                .await;
                        }
                        pending.remove(&key);
                    } else if response.is_provisional() && response.status_code == 180 {
                        if let Ok(_dialog) = Dialog::from_client_response(req, &response) {
                            let _ = event_tx
                                .send(UserAgentEvent::CallRinging {
                                    call_id: req.call_id().unwrap_or("").to_string(),
                                })
                                .await;
                        }
                    } else if response.status_code == 401 || response.status_code == 407 {
                        let call_id_str = req.call_id().unwrap_or("").to_string();
                        let creds = {
                            let mut cred_map = self.call_credentials.lock().await;
                            if let Some((u, p, attempts)) = cred_map.get_mut(&call_id_str) {
                                if *attempts < 2 {
                                    *attempts += 1;
                                    Some((u.clone(), p.clone()))
                                } else {
                                    None
                                }
                            } else {
                                None
                            }
                        };

                        if let Some((username, password)) = creds {
                            let req_clone = req.clone();
                            let dest_clone = *_dest;
                            pending.remove(&key);
                            drop(pending);
                            if self
                                .retry_invite_with_auth(&req_clone, &response, dest_clone, &username, &password)
                                .await
                                .is_ok()
                            {
                                return;
                            }
                        } else {
                            let _ = event_tx
                                .send(UserAgentEvent::CallFailed {
                                    call_id: call_id_str,
                                    code: response.status_code,
                                    reason: response.reason_phrase.clone(),
                                })
                                .await;
                            pending.remove(&key);
                        }
                    } else if response.is_failure() {
                        let _ = event_tx
                            .send(UserAgentEvent::CallFailed {
                                call_id: req.call_id().unwrap_or("").to_string(),
                                code: response.status_code,
                                reason: response.reason_phrase.clone(),
                            })
                            .await;
                        pending.remove(&key);
                    }
                }
            }
            TransactionManagerEvent::NewIncomingRequest { key, request, source } => {
                println!("handle_tm_event: NewIncomingRequest from {} method {:?}", source, request.method);
                if request.method == Method::Invite {
                    let call_id_str = request.call_id().unwrap_or("").to_string();

                    // Handle in-dialog re-INVITE (hold / resume / SDP update) without sending 180 Ringing
                    if self.call_dialogs.lock().await.contains_key(&call_id_str) {
                        let rtp_port = self
                            .media_sessions
                            .lock()
                            .await
                            .get(&call_id_str)
                            .map(|m| m.rtp_session.local_addr.port())
                            .unwrap_or(0);
                        let req_sdp_str = String::from_utf8_lossy(&request.body);
                        let resp_dir = if req_sdp_str.contains("a=sendonly") {
                            "recvonly"
                        } else if req_sdp_str.contains("a=inactive") {
                            "inactive"
                        } else {
                            "sendrecv"
                        };
                        let adv_ip = self.advertised_ip_for(source).await;
                        let body = if rtp_port > 0 {
                            build_sdp(&adv_ip, rtp_port, resp_dir)
                        } else {
                            vec![]
                        };
                        let mut headers: Vec<Header> = request
                            .headers
                            .iter()
                            .filter(|h| !matches!(h, Header::ContentType(_) | Header::ContentLength(_)))
                            .cloned()
                            .collect();
                        // RFC 4028 Session Timers: echo Session-Expires + Require: timer if requested
                        if request.headers.iter().any(|h| matches!(h, Header::Other { name, .. } if name.eq_ignore_ascii_case("Session-Expires"))) {
                            if !headers.iter().any(|h| matches!(h, Header::Other { name, .. } if name.eq_ignore_ascii_case("Require"))) {
                                headers.push(Header::Other {
                                    name: "Require".to_string(),
                                    value: "timer".to_string(),
                                });
                            }
                        }
                        if !body.is_empty() {
                            headers.push(Header::ContentType("application/sdp".to_string()));
                            headers.push(Header::ContentLength(body.len() as u32));
                        }
                        let ok_resp = SipResponse {
                            version: SipVersion::two_dot_zero(),
                            status_code: 200,
                            reason_phrase: "OK".to_string(),
                            headers,
                            body,
                        };
                        let _ = self.transaction_manager.send_response(&key, ok_resp).await;
                        return;
                    }

                    // Send 180 Ringing automatically for new incoming INVITEs
                    let ringing_resp = SipResponse {
                        version: SipVersion::two_dot_zero(),
                        status_code: 180,
                        reason_phrase: "Ringing".to_string(),
                        headers: request.headers.clone(),
                        body: vec![],
                    };
                    let _ = self.transaction_manager.send_response(&key, ringing_resp).await;
                    println!("Sent 180 ringing");

                    let sdp = if request.body.is_empty() { None } else { Some(request.body.clone()) };
                    let caller = request.headers.iter().find_map(|h| match h {
                        Header::From(f) => Some(f.uri.to_string()),
                        _ => None,
                    }).unwrap_or_else(|| source.to_string());
                    
                    let target = request.headers.iter().find_map(|h| match h {
                        Header::To(t) => Some(t.uri.to_string()),
                        _ => None,
                    }).unwrap_or_else(|| "".to_string());

                    self.incoming_invites.lock().await.insert(call_id_str.clone(), (key, request));

                    let _ = event_tx.send(UserAgentEvent::IncomingCall {
                        call_id: call_id_str,
                        from: caller,
                        to: target,
                        sdp,
                    }).await;
                } else if request.method == Method::Cancel {
                    let ok_resp = SipResponse {
                        version: SipVersion::two_dot_zero(),
                        status_code: 200,
                        reason_phrase: "OK".to_string(),
                        headers: request.headers.clone(),
                        body: vec![],
                    };
                    let _ = self.transaction_manager.send_response(&key, ok_resp).await;

                    let call_id = request.call_id().unwrap_or("").to_string();
                    if let Some((inv_key, inv_req)) = self.incoming_invites.lock().await.remove(&call_id) {
                        let term_resp = SipResponse {
                            version: SipVersion::two_dot_zero(),
                            status_code: 487,
                            reason_phrase: "Request Terminated".to_string(),
                            headers: inv_req.headers,
                            body: vec![],
                        };
                        let _ = self.transaction_manager.send_response(&inv_key, term_resp).await;
                    }
                    self.media_sessions.lock().await.remove(&call_id);
                    let _ = event_tx
                        .send(UserAgentEvent::CallFailed {
                            call_id,
                            code: 487,
                            reason: "Request Terminated".to_string(),
                        })
                        .await;
                } else if request.method == Method::Bye {
                    let ok_resp = SipResponse {
                        version: SipVersion::two_dot_zero(),
                        status_code: 200,
                        reason_phrase: "OK".to_string(),
                        headers: request.headers.clone(),
                        body: vec![],
                    };
                    let call_id = request.call_id().unwrap_or("").to_string();
                    self.media_sessions.lock().await.remove(&call_id);
                    self.call_dialogs.lock().await.remove(&call_id);
                    let _ = event_tx.send(UserAgentEvent::CallHungUp {
                        call_id,
                    }).await;
                    let _ = self.transaction_manager.send_response(&key, ok_resp).await;
                } else if request.method == Method::Options {
                    // RFC 3261 §11: respond 200 OK with supported methods so carriers keep trunks reachable
                    let mut headers: Vec<Header> = request
                        .headers
                        .iter()
                        .filter(|h| !matches!(h, Header::ContentType(_) | Header::ContentLength(_)))
                        .cloned()
                        .collect();
                    headers.push(Header::Other {
                        name: "Allow".to_string(),
                        value: "INVITE, ACK, BYE, CANCEL, OPTIONS, REGISTER, REFER, NOTIFY, UPDATE, PRACK".to_string(),
                    });
                    headers.push(Header::ContentLength(0));
                    let ok_resp = SipResponse {
                        version: SipVersion::two_dot_zero(),
                        status_code: 200,
                        reason_phrase: "OK".to_string(),
                        headers,
                        body: vec![],
                    };
                    let _ = self.transaction_manager.send_response(&key, ok_resp).await;
                } else if let Method::Extension(m) = &request.method {
                    if m == "MESSAGE" {
                        let from = request
                            .headers
                            .iter()
                            .find_map(|h| match h {
                                Header::From(f) => Some(f.uri.to_string()),
                                _ => None,
                            })
                            .unwrap_or_else(|| source.to_string());
                        let to = request
                            .headers
                            .iter()
                            .find_map(|h| match h {
                                Header::To(t) => Some(t.uri.to_string()),
                                _ => None,
                            })
                            .unwrap_or_default();
                        let body = String::from_utf8_lossy(&request.body).to_string();
                        let _ = event_tx
                            .send(UserAgentEvent::MessageReceived { from, to, body })
                            .await;
                        let ok_resp = SipResponse {
                            version: SipVersion::two_dot_zero(),
                            status_code: 200,
                            reason_phrase: "OK".to_string(),
                            headers: request.headers.clone(),
                            body: vec![],
                        };
                        let _ = self.transaction_manager.send_response(&key, ok_resp).await;
                    } else if m == "NOTIFY" || m == "UPDATE" || m == "PRACK" || m == "SUBSCRIBE" {
                        let ok_resp = SipResponse {
                            version: SipVersion::two_dot_zero(),
                            status_code: 200,
                            reason_phrase: "OK".to_string(),
                            headers: request.headers.clone(),
                            body: vec![],
                        };
                        let _ = self.transaction_manager.send_response(&key, ok_resp).await;
                    }
                }
            }
            _ => {}
        }
    }

    pub async fn answer(&self, call_id: &str, sdp: Option<Vec<u8>>) -> Result<(), ParseError> {
        let mut incoming = self.incoming_invites.lock().await;
        if let Some((key, req)) = incoming.remove(call_id) {
            let mut headers: Vec<Header> = req
                .headers
                .iter()
                .filter(|h| !matches!(h, Header::Contact(_) | Header::ContentType(_) | Header::ContentLength(_)))
                .cloned()
                .collect();
            
            // Add To tag if missing (from 180 it wasn't added properly, doing it here for 200 OK)
            let local_tag = format!("tag-{}", rand_id());
            for h in headers.iter_mut() {
                if let Header::To(t) = h {
                    if t.tag.is_none() {
                        t.tag = Some(local_tag.clone());
                        t.parameters.push(("tag".to_string(), Some(local_tag.clone())));
                    }
                }
            }

            headers.push(Header::Contact(ContactValue::Addresses(vec![NameAddr {
                display_name: None,
                uri: SipUri {
                    scheme: Scheme::Sip,
                    user: Some("agent".to_string()),
                    password: None,
                    host: self.local_addr.ip().to_string(),
                    port: Some(self.local_addr.port()),
                    parameters: vec![],
                    headers: vec![],
                },
                tag: None,
                parameters: vec![],
            }])));

            let remote_info = if req.body.is_empty() {
                None
            } else {
                extract_remote_rtp_info(&req.body)
            };

            let body = match sdp {
                Some(custom) if !custom.is_empty() => custom,
                _ => {
                    let (remote_addr, pt) = match remote_info {
                        Some((addr, pt)) => (Some(addr), pt),
                        None => (None, 0),
                    };
                    let media = self.allocate_media_session(call_id, remote_addr, pt).await?;
                    build_sdp(&self.local_addr.ip().to_string(), media.rtp_session.local_addr.port(), "sendrecv")
                }
            };
            // RFC 4028 Session Timers: echo Session-Expires + Require: timer if requested
            if let Some(se_val) = req.headers.iter().find_map(|h| match h {
                Header::Other { name, value } if name.eq_ignore_ascii_case("Session-Expires") => {
                    Some(value.clone())
                }
                _ => None,
            }) {
                if !headers.iter().any(|h| matches!(h, Header::Other { name, .. } if name.eq_ignore_ascii_case("Require"))) {
                    headers.push(Header::Other {
                        name: "Require".to_string(),
                        value: "timer".to_string(),
                    });
                }
                let _ = se_val; // preserved from cloned req.headers
            }

            if !body.is_empty() {
                headers.push(Header::ContentType("application/sdp".to_string()));
                headers.push(Header::ContentLength(body.len() as u32));
            }

            let ok_resp = SipResponse {
                version: SipVersion::two_dot_zero(),
                status_code: 200,
                reason_phrase: "OK".to_string(),
                headers,
                body,
            };

            // Track server-side dialog so the callee can also hangup/hold/resume/transfer
            if let Ok(dialog) = Dialog::from_server_request(&req, &local_tag) {
                let dialog_id = dialog.id.clone();
                self.call_dialogs
                    .lock()
                    .await
                    .insert(call_id.to_string(), dialog_id.clone());
                self.dialogs.lock().await.insert(dialog_id, dialog);
            }

            let _ = self.transaction_manager.send_response(&key, ok_resp).await;
        }
        Ok(())
    }

    pub async fn reject(&self, call_id: &str, status_code: u16) -> Result<(), ParseError> {
        let mut incoming = self.incoming_invites.lock().await;
        if let Some((key, req)) = incoming.remove(call_id) {
            let mut headers: Vec<Header> = req
                .headers
                .iter()
                .filter(|h| !matches!(h, Header::Contact(_) | Header::ContentType(_) | Header::ContentLength(_)))
                .cloned()
                .collect();
            
            let local_tag = format!("tag-{}", rand_id());
            for h in headers.iter_mut() {
                if let Header::To(t) = h {
                    if t.tag.is_none() {
                        t.tag = Some(local_tag.clone());
                        t.parameters.push(("tag".to_string(), Some(local_tag.clone())));
                    }
                }
            }

            let resp = SipResponse {
                version: SipVersion::two_dot_zero(),
                status_code,
                reason_phrase: "Rejected".to_string(),
                headers,
                body: vec![],
            };
            
            let _ = self.transaction_manager.send_response(&key, resp).await;
        }
        Ok(())
    }

    pub async fn register(
        &self,
        registrar: &str,
        aor: &str,
        username: &str,
        password: &str,
        expiry: u32,
    ) -> Result<(), ParseError> {
        let registrar_uri = parser::uri::sip_uri(registrar.as_bytes())
            .map_err(|_| ParseError::MalformedMessage("Invalid registrar URI".into()))?.1;
            
        let aor_uri = parser::uri::sip_uri(aor.as_bytes())
            .map_err(|_| ParseError::MalformedMessage("Invalid AoR URI".into()))?.1;

        let host = registrar_uri.host.clone();
        
        let dest_addrs = self.dns_resolver.resolve_sip_target(
            &host,
            registrar_uri.port,
            registrar_uri.scheme.clone(),
            None,
        ).await.map_err(|e| ParseError::MalformedMessage(e))?;

        let dest_addr = dest_addrs.into_iter().next()
            .ok_or_else(|| ParseError::MalformedMessage(format!("No resolved addresses for {}", host)))?;

        let call_id = format!("reg-{}", rand_id());
        let local_tag = format!("tag-{}", rand_id());
        let branch_id = format!("z9hG4bK-{}", rand_id());

        let headers = vec![
            Header::Via(ViaHeader {
                protocol: "SIP/2.0".to_string(),
                transport: Transport::Udp,
                host: self.local_addr.ip().to_string(),
                port: Some(self.local_addr.port()),
                branch: Some(branch_id.clone()),
                parameters: vec![("branch".to_string(), Some(branch_id)), ("rport".to_string(), None)],
            }),
            Header::From(NameAddr {
                display_name: None,
                uri: aor_uri.clone(),
                tag: Some(local_tag.clone()),
                parameters: vec![("tag".to_string(), Some(local_tag))],
            }),
            Header::To(NameAddr {
                display_name: None,
                uri: aor_uri.clone(),
                tag: None,
                parameters: vec![],
            }),
            Header::CallId(call_id.clone()),
            Header::CSeq(CSeqHeader {
                sequence: 1,
                method: Method::Register,
            }),
            Header::Contact(ContactValue::Addresses(vec![NameAddr {
                display_name: None,
                uri: SipUri {
                    scheme: Scheme::Sip,
                    user: Some(username.to_string()),
                    password: None,
                    host: self.local_addr.ip().to_string(),
                    port: Some(self.local_addr.port()),
                    parameters: vec![],
                    headers: vec![],
                },
                tag: None,
                parameters: vec![],
            }])),
            Header::MaxForwards(70),
            Header::Other { name: "Expires".to_string(), value: expiry.to_string() },
        ];

        let req = SipRequest {
            method: Method::Register,
            uri: registrar_uri,
            version: SipVersion::two_dot_zero(),
            headers,
            body: vec![],
        };

        let ctx = RegistrationContext {
            registrar: registrar.to_string(),
            aor: aor.to_string(),
            username: username.to_string(),
            password: password.to_string(),
            expiry,
            attempts: 1,
            last_request: req.clone(),
        };

        self.registrations.lock().await.insert(call_id.clone(), ctx);
        self.transaction_manager.send_request(req, dest_addr).await.map_err(|e| ParseError::MalformedMessage(e.to_string()))?;
        Ok(())
    }

    async fn handle_401_registration(&self, response: &SipResponse, ctx: RegistrationContext, call_id: String) {
        let auth_header = response.headers.iter().find_map(|h| match h {
            Header::WwwAuthenticate(val) => Some(val),
            _ => None,
        });

        if let Some(auth_str) = auth_header {
            let registrar_uri = match parser::uri::sip_uri(ctx.registrar.as_bytes()) {
                Ok((_, u)) => u,
                Err(_) => return,
            };
            let dest_addrs = match self
                .dns_resolver
                .resolve_sip_target(&registrar_uri.host, registrar_uri.port, registrar_uri.scheme.clone(), None)
                .await
            {
                Ok(addrs) if !addrs.is_empty() => addrs,
                _ => return,
            };
            let dest_addr = dest_addrs[0];

            let uri_str = ctx.registrar.clone();
            let cnonce = rand_id();
            let auth_hdr_str = auth::build_auth_response_from_challenge(
                auth_str,
                &ctx.username,
                &ctx.password,
                "REGISTER",
                &uri_str,
                &cnonce,
            );

            let mut new_req = ctx.last_request.clone();
            
            let branch_id = format!("z9hG4bK-{}", rand_id());
            for h in new_req.headers.iter_mut() {
                match h {
                    Header::Via(v) => {
                        v.branch = Some(branch_id.clone());
                        v.parameters.retain(|(k, _)| k != "branch");
                        v.parameters.push(("branch".to_string(), Some(branch_id.clone())));
                    }
                    Header::CSeq(c) => {
                        c.sequence += 1;
                    }
                    _ => {}
                }
            }
            new_req.headers.push(Header::Authorization(auth_hdr_str));

            let mut new_ctx = ctx.clone();
            new_ctx.last_request = new_req.clone();
            self.registrations.lock().await.insert(call_id, new_ctx);

            let _ = self.transaction_manager.send_request(new_req, dest_addr).await;
        }
    }

    async fn retry_invite_with_auth(
        &self,
        orig_req: &SipRequest,
        response: &SipResponse,
        dest_addr: SocketAddr,
        username: &str,
        password: &str,
    ) -> Result<(), ParseError> {
        let challenge_hdr = response.headers.iter().find_map(|h| match h {
            Header::WwwAuthenticate(value) => Some(("WWW-Authenticate".to_string(), value.clone())),
            Header::Other { name, value }
                if name.eq_ignore_ascii_case("Proxy-Authenticate")
                    || name.eq_ignore_ascii_case("WWW-Authenticate") =>
            {
                Some((name.clone(), value.clone()))
            }
            _ => None,
        });

        let (hdr_name, challenge_val) = challenge_hdr
            .ok_or_else(|| ParseError::MalformedMessage("Missing auth challenge header".into()))?;
        let uri_str = orig_req.uri.to_string();
        let cnonce = rand_id();
        let auth_hdr_str = auth::build_auth_response_from_challenge(
            &challenge_val,
            username,
            password,
            "INVITE",
            &uri_str,
            &cnonce,
        );

        let mut new_req = orig_req.clone();
        let new_branch = format!("z9hG4bK-{}", rand_id());
        for h in new_req.headers.iter_mut() {
            match h {
                Header::Via(v) => {
                    v.branch = Some(new_branch.clone());
                    for (k, val) in v.parameters.iter_mut() {
                        if k == "branch" {
                            *val = Some(new_branch.clone());
                        }
                    }
                }
                Header::CSeq(c) => {
                    c.sequence += 1;
                }
                _ => {}
            }
        }
        let resp_hdr_name = if hdr_name.eq_ignore_ascii_case("Proxy-Authenticate") {
            "Proxy-Authorization"
        } else {
            "Authorization"
        };
        new_req.headers.push(Header::Other {
            name: resp_hdr_name.to_string(),
            value: auth_hdr_str,
        });

        let new_key = self
            .transaction_manager
            .send_request(new_req.clone(), dest_addr)
            .await
            .map_err(|e| ParseError::MalformedMessage(e.to_string()))?;

        self.pending_invites
            .lock()
            .await
            .insert(new_key, (new_req, dest_addr));
        Ok(())
    }
}

fn build_sdp(ip: &str, port: u16, direction: &str) -> Vec<u8> {
    format!(
        "v=0\r\n\
         o=- 12345 12346 IN IP4 {ip}\r\n\
         s=-\r\n\
         c=IN IP4 {ip}\r\n\
         t=0 0\r\n\
         m=audio {port} RTP/AVP 0 8 101\r\n\
         a=rtpmap:0 PCMU/8000\r\n\
         a=rtpmap:8 PCMA/8000\r\n\
         a=rtpmap:101 telephone-event/8000\r\n\
         a=fmtp:101 0-16\r\n\
         a={direction}\r\n"
    )
    .into_bytes()
}

fn extract_remote_rtp_info(sdp_bytes: &[u8]) -> Option<(SocketAddr, u8)> {
    let sdp = parse_sdp(sdp_bytes).ok()?;
    let audio_media = sdp
        .media_descriptions
        .iter()
        .find(|m| m.media_type == "audio")?;

    let ip_str = audio_media
        .connection
        .as_ref()
        .or(sdp.connection.as_ref())?
        .address
        .as_str();

    let addr: SocketAddr = format!("{}:{}", ip_str, audio_media.port).parse().ok()?;
    let pt = audio_media
        .formats
        .iter()
        .copied()
        .find(|&f| f == 0 || f == 8)
        .or_else(|| audio_media.formats.first().copied())
        .unwrap_or(0) as u8;

    Some((addr, pt))
}

#[allow(clippy::too_many_arguments)]
async fn refresh_registration(
    transaction_manager: Arc<TransactionManager>,
    dns_resolver: Arc<DnsResolver>,
    registrations: Arc<Mutex<HashMap<String, RegistrationContext>>>,
    local_addr: SocketAddr,
    registrar: &str,
    aor: &str,
    username: &str,
    password: &str,
    expiry: u32,
) -> Result<(), ParseError> {
    let registrar_uri = parser::uri::sip_uri(registrar.as_bytes())
        .map_err(|_| ParseError::MalformedMessage("Invalid registrar URI".into()))?
        .1;
    let aor_uri = parser::uri::sip_uri(aor.as_bytes())
        .map_err(|_| ParseError::MalformedMessage("Invalid AoR URI".into()))?
        .1;
    let dest_addrs = dns_resolver
        .resolve_sip_target(&registrar_uri.host, registrar_uri.port, registrar_uri.scheme.clone(), None)
        .await
        .map_err(ParseError::MalformedMessage)?;
    let dest_addr = dest_addrs
        .into_iter()
        .next()
        .ok_or_else(|| ParseError::MalformedMessage("No resolved registrar address".into()))?;

    let call_id = format!("reg-{}", rand_id());
    let local_tag = format!("tag-{}", rand_id());
    let branch_id = format!("z9hG4bK-{}", rand_id());
    let req = SipRequest {
        method: Method::Register,
        uri: registrar_uri,
        version: SipVersion::two_dot_zero(),
        headers: vec![
            Header::Via(ViaHeader {
                protocol: "SIP/2.0".to_string(),
                transport: Transport::Udp,
                host: local_addr.ip().to_string(),
                port: Some(local_addr.port()),
                branch: Some(branch_id.clone()),
                parameters: vec![("branch".to_string(), Some(branch_id)), ("rport".to_string(), None)],
            }),
            Header::From(NameAddr {
                display_name: None,
                uri: aor_uri.clone(),
                tag: Some(local_tag.clone()),
                parameters: vec![("tag".to_string(), Some(local_tag))],
            }),
            Header::To(NameAddr {
                display_name: None,
                uri: aor_uri,
                tag: None,
                parameters: vec![],
            }),
            Header::CallId(call_id.clone()),
            Header::CSeq(CSeqHeader { sequence: 1, method: Method::Register }),
            Header::Contact(ContactValue::Addresses(vec![NameAddr {
                display_name: None,
                uri: SipUri {
                    scheme: Scheme::Sip,
                    user: Some(username.to_string()),
                    password: None,
                    host: local_addr.ip().to_string(),
                    port: Some(local_addr.port()),
                    parameters: vec![],
                    headers: vec![],
                },
                tag: None,
                parameters: vec![],
            }])),
            Header::MaxForwards(70),
            Header::Other { name: "Expires".to_string(), value: expiry.to_string() },
        ],
        body: vec![],
    };

    let ctx = RegistrationContext {
        registrar: registrar.to_string(),
        aor: aor.to_string(),
        username: username.to_string(),
        password: password.to_string(),
        expiry,
        attempts: 1,
        last_request: req.clone(),
    };
    registrations.lock().await.insert(call_id, ctx);
    transaction_manager
        .send_request(req, dest_addr)
        .await
        .map_err(|e| ParseError::MalformedMessage(e.to_string()))?;
    Ok(())
}

fn rand_id() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
    format!("{:016x}", hasher.finish())
}

#[allow(dead_code)]
fn extract_tag(headers: &[Header], is_from: bool) -> Option<String> {
    headers.iter().find_map(|h| match h {
        Header::From(f) if is_from => f.tag.clone(),
        Header::To(t) if !is_from => t.tag.clone(),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_user_agent_creation() {
        let (ua, _rx) = UserAgent::new("127.0.0.1:0").await.unwrap();
        assert!(ua.local_addr.port() > 0);
    }

    #[tokio::test]
    async fn test_user_agent_make_call() {
        let (server_tp, _server_rx) = UdpTransport::bind("127.0.0.1:0").await.unwrap();
        let server_addr = server_tp.local_addr();

        let (ua, _rx) = UserAgent::new("127.0.0.1:0").await.unwrap();
        let target_uri = format!("sip:bob@127.0.0.1:{}", server_addr.port());

        let result = ua.make_call(&target_uri, None).await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn test_user_agent_real_audio_call() {
        let (bob, mut bob_rx) = UserAgent::new("127.0.0.1:0").await.unwrap();
        let (alice, mut alice_rx) = UserAgent::new("127.0.0.1:0").await.unwrap();

        let target_uri = format!("sip:bob@127.0.0.1:{}", bob.local_addr.port());
        alice.make_call(&target_uri, None).await.unwrap();

        // Bob receives IncomingCall with Alice's SDP
        let incoming_call_id = loop {
            let ev = tokio::time::timeout(std::time::Duration::from_secs(2), bob_rx.recv())
                .await
                .unwrap()
                .unwrap();
            if let UserAgentEvent::IncomingCall { call_id, sdp, .. } = ev {
                assert!(sdp.is_some());
                break call_id;
            }
        };

        // Bob answers without custom SDP -> auto-binds RtpSession & negotiates Alice's RTP port
        bob.answer(&incoming_call_id, None).await.unwrap();

        // Alice receives CallAnswered and negotiates Bob's RTP port
        let alice_call_id = loop {
            let ev = tokio::time::timeout(std::time::Duration::from_secs(2), alice_rx.recv())
                .await
                .unwrap()
                .unwrap();
            if let UserAgentEvent::CallAnswered { call_id } = ev {
                break call_id;
            }
        };

        assert_eq!(alice_call_id, incoming_call_id);
        assert!(alice.remote_rtp_addr(&alice_call_id).await.is_some());
        assert!(bob.remote_rtp_addr(&incoming_call_id).await.is_some());

        // Alice sends an audio frame to Bob -> Bob receives UserAgentEvent::AudioFrame
        alice
            .send_audio_frame(&alice_call_id, vec![0x7F; 160], 160)
            .await
            .unwrap();

        let got_audio = loop {
            let ev = tokio::time::timeout(std::time::Duration::from_secs(2), bob_rx.recv())
                .await
                .unwrap()
                .unwrap();
            if let UserAgentEvent::AudioFrame { call_id, payload, .. } = ev {
                assert_eq!(call_id, incoming_call_id);
                assert_eq!(payload, vec![0x7F; 160]);
                break true;
            }
        };
        assert!(got_audio);

        // Alice sends DTMF '5' to Bob
        alice.send_dtmf(&alice_call_id, '5', 160).await.unwrap();
        let got_dtmf = loop {
            let ev = tokio::time::timeout(std::time::Duration::from_secs(2), bob_rx.recv())
                .await
                .unwrap()
                .unwrap();
            if let UserAgentEvent::AudioFrame { payload_type, .. } = ev {
                assert_eq!(payload_type, 101);
                break true;
            }
        };
        assert!(got_dtmf);

        // Alice hangs up -> Bob MUST receive CallHungUp (regression test for Via branch serialization)
        alice.hangup_by_call_id(&alice_call_id).await.unwrap();
        let got_bye = loop {
            let ev = tokio::time::timeout(std::time::Duration::from_secs(2), bob_rx.recv())
                .await
                .unwrap()
                .unwrap();
            if let UserAgentEvent::CallHungUp { call_id } = ev {
                assert_eq!(call_id, incoming_call_id);
                break true;
            }
        };
        assert!(got_bye);
    }

    #[tokio::test]
    async fn test_user_agent_cancel_outgoing_call() {
        let (bob, mut bob_rx) = UserAgent::new("127.0.0.1:0").await.unwrap();
        let (alice, _alice_rx) = UserAgent::new("127.0.0.1:0").await.unwrap();

        let target_uri = format!("sip:bob@127.0.0.1:{}", bob.local_addr.port());
        alice.make_call(&target_uri, None).await.unwrap();

        let incoming_call_id = loop {
            let ev = tokio::time::timeout(std::time::Duration::from_secs(2), bob_rx.recv())
                .await
                .unwrap()
                .unwrap();
            if let UserAgentEvent::IncomingCall { call_id, .. } = ev {
                break call_id;
            }
        };

        // Alice cancels before Bob answers
        alice.cancel(&incoming_call_id).await.unwrap();

        let got_cancel = loop {
            let ev = tokio::time::timeout(std::time::Duration::from_secs(2), bob_rx.recv())
                .await
                .unwrap()
                .unwrap();
            if let UserAgentEvent::CallFailed { call_id, code, .. } = ev {
                assert_eq!(call_id, incoming_call_id);
                assert_eq!(code, 487);
                break true;
            }
        };
        assert!(got_cancel);
    }

    #[tokio::test]
    async fn test_advertised_ip_never_unspecified() {
        let (ua, _rx) = UserAgent::new("0.0.0.0:0").await.unwrap();
        let dest: SocketAddr = "8.8.8.8:5060".parse().unwrap();
        let adv = ua.advertised_ip_for(dest).await;
        assert_ne!(adv, "0.0.0.0");

        ua.set_public_ip("203.0.113.42".parse().unwrap()).await;
        assert_eq!(ua.advertised_ip_for(dest).await, "203.0.113.42");
    }

    #[tokio::test]
    async fn test_reinvite_does_not_emit_incoming_call() {
        let (bob, mut bob_rx) = UserAgent::new("127.0.0.1:0").await.unwrap();
        let (alice, mut alice_rx) = UserAgent::new("127.0.0.1:0").await.unwrap();

        let target_uri = format!("sip:bob@127.0.0.1:{}", bob.local_addr.port());
        alice.make_call(&target_uri, None).await.unwrap();

        let cid = loop {
            let ev = tokio::time::timeout(std::time::Duration::from_secs(2), bob_rx.recv())
                .await
                .unwrap()
                .unwrap();
            if let UserAgentEvent::IncomingCall { call_id, .. } = ev {
                break call_id;
            }
        };
        bob.answer(&cid, None).await.unwrap();

        loop {
            let ev = tokio::time::timeout(std::time::Duration::from_secs(2), alice_rx.recv())
                .await
                .unwrap()
                .unwrap();
            if matches!(ev, UserAgentEvent::CallAnswered { .. }) {
                break;
            }
        }

        // Alice puts call on hold -> Bob must NOT emit another IncomingCall event
        alice.hold_by_call_id(&cid).await.unwrap();
        let got_dup_incoming = tokio::time::timeout(std::time::Duration::from_millis(200), async {
            while let Some(ev) = bob_rx.recv().await {
                if matches!(ev, UserAgentEvent::IncomingCall { .. }) {
                    return true;
                }
            }
            false
        })
        .await
        .unwrap_or(false);
        assert!(!got_dup_incoming, "re-INVITE must not emit IncomingCall");
    }

    #[tokio::test]
    async fn test_options_auto_replies_200_with_allow() {
        let (bob, _bob_rx) = UserAgent::new("127.0.0.1:0").await.unwrap();
        let probe = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let probe_addr = probe.local_addr().unwrap();

        let opts_raw = format!(
            "OPTIONS sip:bob@{} SIP/2.0\r\n\
             Via: SIP/2.0/UDP {};branch=z9hG4bK-opt-test\r\n\
             From: <sip:probe@{}>;tag=p1\r\n\
             To: <sip:bob@{}>\r\n\
             Call-ID: opt-ping-1\r\n\
             CSeq: 1 OPTIONS\r\n\
             Max-Forwards: 70\r\n\
             Content-Length: 0\r\n\r\n",
            bob.local_addr, probe_addr, probe_addr, bob.local_addr
        );
        probe.send_to(opts_raw.as_bytes(), bob.local_addr).await.unwrap();

        let mut buf = [0u8; 2048];
        let (n, _) = tokio::time::timeout(std::time::Duration::from_secs(2), probe.recv_from(&mut buf))
            .await
            .unwrap()
            .unwrap();
        let resp = parser::parse_response(&buf[..n]).unwrap();
        assert_eq!(resp.status_code, 200);
        let allow = resp.headers.iter().find_map(|h| match h {
            Header::Other { name, value } if name.eq_ignore_ascii_case("Allow") => Some(value.as_str()),
            _ => None,
        });
        assert!(allow.unwrap_or("").contains("UPDATE"));
        assert!(allow.unwrap_or("").contains("PRACK"));
    }

    #[tokio::test]
    async fn test_send_and_receive_sip_message() {
        let (bob, mut bob_rx) = UserAgent::new("127.0.0.1:0").await.unwrap();
        let (alice, _alice_rx) = UserAgent::new("127.0.0.1:0").await.unwrap();

        let target = format!("sip:bob@{}", bob.local_addr);
        alice.send_message(&target, "Hello from ZeroSIP!").await.unwrap();

        let ev = tokio::time::timeout(std::time::Duration::from_secs(2), bob_rx.recv())
            .await
            .unwrap()
            .unwrap();
        match ev {
            UserAgentEvent::MessageReceived { body, .. } => {
                assert_eq!(body, "Hello from ZeroSIP!");
            }
            other => panic!("expected MessageReceived, got {:?}", other),
        }
    }
}
