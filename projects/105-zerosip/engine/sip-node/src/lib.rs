// ---------------------------------------------------------------------------
// sip-node: Node.js bindings for sip-core via napi-rs
// ---------------------------------------------------------------------------

use napi::bindgen_prelude::*;
use napi_derive::napi;
use std::sync::Arc;

use sip_core::agent::{UserAgent, UserAgentEvent};
use sip_core::sdp::SessionDescription;
use sip_core::types::{SipRequest, SipResponse};

/// Parsed SIP Request exposed to JavaScript.
#[napi]
pub struct JsSipRequest {
    inner: SipRequest,
}

#[napi]
impl JsSipRequest {
    #[napi(getter)]
    pub fn method(&self) -> String {
        self.inner.method.to_string()
    }

    #[napi(getter)]
    pub fn uri(&self) -> String {
        self.inner.uri.to_string()
    }

    #[napi(getter)]
    pub fn call_id(&self) -> Option<String> {
        self.inner.call_id().map(|s| s.to_string())
    }

    #[napi]
    pub fn to_bytes(&self) -> Buffer {
        self.inner.to_bytes().into()
    }
}

/// Parsed SIP Response exposed to JavaScript.
#[napi]
pub struct JsSipResponse {
    inner: SipResponse,
}

#[napi]
impl JsSipResponse {
    #[napi(getter)]
    pub fn status_code(&self) -> u32 {
        self.inner.status_code as u32
    }

    #[napi(getter)]
    pub fn reason_phrase(&self) -> String {
        self.inner.reason_phrase.clone()
    }

    #[napi(getter)]
    pub fn call_id(&self) -> Option<String> {
        self.inner.call_id().map(|s| s.to_string())
    }

    #[napi]
    pub fn is_success(&self) -> bool {
        self.inner.is_success()
    }

    #[napi]
    pub fn to_bytes(&self) -> Buffer {
        self.inner.to_bytes().into()
    }
}

/// Parsed SDP Session Description exposed to JavaScript.
#[napi]
pub struct JsSessionDescription {
    inner: SessionDescription,
}

#[napi]
impl JsSessionDescription {
    #[napi(getter)]
    pub fn codecs(&self) -> Vec<String> {
        self.inner
            .media_descriptions
            .iter()
            .flat_map(|m| m.rtpmaps())
            .map(|r| r.encoding)
            .collect()
    }

    #[napi(getter)]
    pub fn address(&self) -> Option<String> {
        self.inner
            .media_descriptions
            .first()
            .and_then(|m| m.effective_address(&self.inner))
            .map(|s| s.to_string())
    }

    #[napi]
    pub fn to_bytes(&self) -> Buffer {
        self.inner.to_bytes().into()
    }
}

/// UserAgent engine for Node.js.
#[napi]
pub struct NodeUserAgent {
    inner: Arc<UserAgent>,
    runtime: Arc<tokio::runtime::Runtime>,
    event_rx: Arc<tokio::sync::Mutex<tokio::sync::mpsc::Receiver<UserAgentEvent>>>,
}

#[napi]
impl NodeUserAgent {
    #[napi(constructor)]
    pub fn new(bind_addr: String) -> Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|e| Error::from_reason(e.to_string()))?;

        let (ua, rx) = runtime
            .block_on(UserAgent::new(&bind_addr))
            .map_err(|e| Error::from_reason(e.to_string()))?;

        Ok(NodeUserAgent {
            inner: ua,
            runtime: Arc::new(runtime),
            event_rx: Arc::new(tokio::sync::Mutex::new(rx)),
        })
    }

    #[napi(getter)]
    pub fn local_addr(&self) -> String {
        self.inner.local_addr.to_string()
    }

    #[napi]
    pub fn set_public_ip(&self, ip: String) -> Result<()> {
        let parsed: std::net::IpAddr = ip
            .parse()
            .map_err(|_| Error::from_reason(format!("Invalid IP address: {}", ip)))?;
        let ua = Arc::clone(&self.inner);
        self.runtime.block_on(async move { ua.set_public_ip(parsed).await });
        Ok(())
    }

    #[napi]
    pub fn discover_public_ip(&self, stun_server: String) -> Result<String> {
        let ua = Arc::clone(&self.inner);
        let mapped = self
            .runtime
            .block_on(async move { ua.discover_public_ip(&stun_server).await })
            .map_err(|e| Error::from_reason(e.to_string()))?;
        Ok(mapped.to_string())
    }

    #[napi]
    pub fn send_options(&self, target_uri: String) -> Result<String> {
        let ua = Arc::clone(&self.inner);
        let key = self
            .runtime
            .block_on(async move { ua.send_options(&target_uri).await })
            .map_err(|e| Error::from_reason(e.to_string()))?;
        Ok(format!("{:?}", key))
    }

    #[napi]
    pub fn send_message(&self, target_uri: String, text: String) -> Result<String> {
        let ua = Arc::clone(&self.inner);
        let key = self
            .runtime
            .block_on(async move { ua.send_message(&target_uri, &text).await })
            .map_err(|e| Error::from_reason(e.to_string()))?;
        Ok(format!("{:?}", key))
    }

    #[napi]
    pub fn make_call(&self, target_uri: String, sdp: Option<Buffer>) -> Result<String> {
        let ua = Arc::clone(&self.inner);
        let sdp_vec = sdp.map(|b| b.to_vec());

        let key = self
            .runtime
            .block_on(async move { ua.make_call(&target_uri, sdp_vec).await })
            .map_err(|e| Error::from_reason(e.to_string()))?;

        Ok(format!("{:?}", key))
    }

    #[napi]
    pub fn answer(&self, call_id: String, sdp: Option<Buffer>) -> Result<()> {
        let ua = Arc::clone(&self.inner);
        let sdp_vec = sdp.map(|b| b.to_vec());

        self.runtime
            .block_on(async move { ua.answer(&call_id, sdp_vec).await })
            .map_err(|e| Error::from_reason(e.to_string()))
    }

    #[napi]
    pub fn reject(&self, call_id: String, status_code: u32) -> Result<()> {
        let ua = Arc::clone(&self.inner);
        self.runtime
            .block_on(async move { ua.reject(&call_id, status_code as u16).await })
            .map_err(|e| Error::from_reason(e.to_string()))
    }

    #[napi]
    pub fn register(&self, registrar: String, aor: String, username: String, password: String, expiry: u32) -> Result<()> {
        let ua = Arc::clone(&self.inner);
        self.runtime
            .block_on(async move { ua.register(&registrar, &aor, &username, &password, expiry).await })
            .map_err(|e| Error::from_reason(e.to_string()))
    }

    #[napi]
    pub fn make_call_with_auth(
        &self,
        target_uri: String,
        sdp: Option<Buffer>,
        username: Option<String>,
        password: Option<String>,
    ) -> Result<String> {
        let ua = Arc::clone(&self.inner);
        let sdp_vec = sdp.map(|b| b.to_vec());
        let key = self
            .runtime
            .block_on(async move {
                ua.make_call_with_auth(&target_uri, sdp_vec, username.as_deref(), password.as_deref())
                    .await
            })
            .map_err(|e| Error::from_reason(e.to_string()))?;
        Ok(format!("{:?}", key))
    }

    #[napi]
    pub fn hangup(&self, call_id: String) -> Result<()> {
        let ua = Arc::clone(&self.inner);
        self.runtime
            .block_on(async move { ua.hangup_by_call_id(&call_id).await })
            .map_err(|e| Error::from_reason(e.to_string()))
    }

    #[napi]
    pub fn cancel(&self, call_id: String) -> Result<()> {
        let ua = Arc::clone(&self.inner);
        self.runtime
            .block_on(async move { ua.cancel(&call_id).await })
            .map_err(|e| Error::from_reason(e.to_string()))
    }

    #[napi]
    pub fn hold(&self, call_id: String) -> Result<()> {
        let ua = Arc::clone(&self.inner);
        self.runtime
            .block_on(async move { ua.hold_by_call_id(&call_id).await })
            .map_err(|e| Error::from_reason(e.to_string()))
    }

    #[napi]
    pub fn resume(&self, call_id: String) -> Result<()> {
        let ua = Arc::clone(&self.inner);
        self.runtime
            .block_on(async move { ua.resume_by_call_id(&call_id).await })
            .map_err(|e| Error::from_reason(e.to_string()))
    }

    #[napi]
    pub fn transfer(&self, call_id: String, target_uri: String) -> Result<()> {
        let ua = Arc::clone(&self.inner);
        self.runtime
            .block_on(async move { ua.transfer_by_call_id(&call_id, &target_uri).await })
            .map_err(|e| Error::from_reason(e.to_string()))
    }

    #[napi]
    pub fn send_audio_frame(&self, call_id: String, payload: Buffer, samples_count: u32) -> Result<()> {
        let ua = Arc::clone(&self.inner);
        let bytes = payload.to_vec();
        self.runtime
            .block_on(async move { ua.send_audio_frame(&call_id, bytes, samples_count).await })
            .map_err(|e| Error::from_reason(e.to_string()))
    }

    #[napi]
    pub fn send_pcm_audio(&self, call_id: String, pcm_samples: Vec<i32>, sample_rate: u32) -> Result<()> {
        let ua = Arc::clone(&self.inner);
        let pcm16: Vec<i16> = pcm_samples.into_iter().map(|s| s.clamp(i16::MIN as i32, i16::MAX as i32) as i16).collect();
        self.runtime
            .block_on(async move { ua.send_pcm_audio(&call_id, &pcm16, sample_rate).await })
            .map_err(|e| Error::from_reason(e.to_string()))
    }

    #[napi]
    pub fn send_dtmf(&self, call_id: String, digit: String, duration_ms: u32) -> Result<()> {
        let ch = digit
            .chars()
            .next()
            .ok_or_else(|| Error::from_reason("DTMF digit must not be empty"))?;
        let ua = Arc::clone(&self.inner);
        self.runtime
            .block_on(async move { ua.send_dtmf(&call_id, ch, duration_ms).await })
            .map_err(|e| Error::from_reason(e.to_string()))
    }

    #[napi]
    pub fn poll_event(&self, env: Env) -> Result<Option<napi::JsObject>> {
        let mut rx = self.runtime.block_on(self.event_rx.lock());
        if let Ok(event) = rx.try_recv() {
            let mut obj = env.create_object()?;
            match event {
                UserAgentEvent::IncomingCall { call_id, from, to, sdp } => {
                    obj.set_named_property("type", "IncomingCall")?;
                    obj.set_named_property("callId", call_id)?;
                    obj.set_named_property("from", from)?;
                    obj.set_named_property("to", to)?;
                    if let Some(s) = sdp {
                        let buf = env.create_buffer_with_data(s)?.into_raw();
                        obj.set_named_property("sdp", buf)?;
                    }
                }
                UserAgentEvent::CallRinging { call_id } => {
                    obj.set_named_property("type", "CallRinging")?;
                    obj.set_named_property("callId", call_id)?;
                }
                UserAgentEvent::CallAnswered { call_id } => {
                    obj.set_named_property("type", "CallAnswered")?;
                    obj.set_named_property("callId", call_id)?;
                }
                UserAgentEvent::CallHungUp { call_id } => {
                    obj.set_named_property("type", "CallHungUp")?;
                    obj.set_named_property("callId", call_id)?;
                }
                UserAgentEvent::CallFailed { call_id, code, reason } => {
                    obj.set_named_property("type", "CallFailed")?;
                    obj.set_named_property("callId", call_id)?;
                    obj.set_named_property("code", code)?;
                    obj.set_named_property("reason", reason)?;
                }
                UserAgentEvent::Registered { aor } => {
                    obj.set_named_property("type", "Registered")?;
                    obj.set_named_property("aor", aor)?;
                }
                UserAgentEvent::RegistrationFailed { aor, code, reason } => {
                    obj.set_named_property("type", "RegistrationFailed")?;
                    obj.set_named_property("aor", aor)?;
                    obj.set_named_property("code", code)?;
                    obj.set_named_property("reason", reason)?;
                }
                UserAgentEvent::AudioFrame { call_id, payload_type, sequence_number, timestamp, payload } => {
                    obj.set_named_property("type", "AudioFrame")?;
                    obj.set_named_property("callId", call_id)?;
                    obj.set_named_property("payloadType", payload_type as u32)?;
                    obj.set_named_property("sequenceNumber", sequence_number as u32)?;
                    obj.set_named_property("timestamp", timestamp)?;
                    let buf = env.create_buffer_with_data(payload)?.into_raw();
                    obj.set_named_property("payload", buf)?;
                }
                UserAgentEvent::MessageReceived { from, to, body } => {
                    obj.set_named_property("type", "MessageReceived")?;
                    obj.set_named_property("from", from)?;
                    obj.set_named_property("to", to)?;
                    obj.set_named_property("body", body)?;
                }
            }
            Ok(Some(obj))
        } else {
            Ok(None)
        }
    }
}

#[napi]
pub fn parse_request(data: Buffer) -> Result<JsSipRequest> {
    sip_core::parser::parse_request(data.as_ref())
        .map(|inner| JsSipRequest { inner })
        .map_err(|e| Error::from_reason(e.to_string()))
}

#[napi]
pub fn parse_response(data: Buffer) -> Result<JsSipResponse> {
    sip_core::parser::parse_response(data.as_ref())
        .map(|inner| JsSipResponse { inner })
        .map_err(|e| Error::from_reason(e.to_string()))
}

#[napi]
pub fn parse_sdp(data: Buffer) -> Result<JsSessionDescription> {
    sip_core::sdp::parse_sdp(data.as_ref())
        .map(|inner| JsSessionDescription { inner })
        .map_err(|e| Error::from_reason(e.to_string()))
}

/// Multi-IP SIP registrar & proxy router (Kamailio-style, zero global singletons).
#[napi]
pub struct NodeSipEngine {
    inner: Arc<sip_core::engine::SipEngine>,
    runtime: Arc<tokio::runtime::Runtime>,
}

#[napi]
impl NodeSipEngine {
    #[napi(constructor)]
    pub fn new() -> Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|e| Error::from_reason(e.to_string()))?;
        let (inner, _rx) = sip_core::engine::SipEngine::new();
        Ok(Self {
            inner,
            runtime: Arc::new(runtime),
        })
    }

    #[napi]
    pub fn add_udp_listener(&self, bind_addr: String) -> Result<String> {
        let eng = Arc::clone(&self.inner);
        let addr = self
            .runtime
            .block_on(async move { eng.add_udp_listener(&bind_addr).await })
            .map_err(|e| Error::from_reason(e.to_string()))?;
        Ok(addr.to_string())
    }

    #[napi]
    pub fn listener_addrs(&self) -> Vec<String> {
        let eng = Arc::clone(&self.inner);
        self.runtime
            .block_on(async move { eng.listener_addrs().await })
            .into_iter()
            .map(|a| a.to_string())
            .collect()
    }

    #[napi]
    pub fn register_location(&self, aor: String, contact_addr: String) -> Result<()> {
        let addr: std::net::SocketAddr = contact_addr
            .parse()
            .map_err(|_| Error::from_reason(format!("Invalid contact address: {}", contact_addr)))?;
        let eng = Arc::clone(&self.inner);
        self.runtime
            .block_on(async move { eng.register_location(&aor, addr).await });
        Ok(())
    }

    #[napi]
    pub fn lookup_location(&self, aor: String) -> Option<String> {
        let eng = Arc::clone(&self.inner);
        self.runtime
            .block_on(async move { eng.lookup_location(&aor).await })
            .map(|a| a.to_string())
    }
}

/// Bidirectional symmetric RTP relay with live audio tapping for Voice AI (RTPEngine-style).
#[napi]
pub struct NodeMediaRelay {
    inner: Arc<sip_core::engine::MediaRelaySession>,
    tap_rx: Arc<tokio::sync::Mutex<tokio::sync::mpsc::Receiver<sip_core::engine::RelayAudioTap>>>,
    runtime: Arc<tokio::runtime::Runtime>,
}

#[napi]
impl NodeMediaRelay {
    #[napi(constructor)]
    pub fn new(session_id: String, bind_ip: String) -> Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|e| Error::from_reason(e.to_string()))?;
        let (tap_tx, tap_rx) = tokio::sync::mpsc::channel(256);
        let inner = runtime
            .block_on(sip_core::engine::MediaRelaySession::start(
                session_id,
                &bind_ip,
                Some(tap_tx),
            ))
            .map_err(|e| Error::from_reason(e.to_string()))?;
        Ok(Self {
            inner,
            tap_rx: Arc::new(tokio::sync::Mutex::new(tap_rx)),
            runtime: Arc::new(runtime),
        })
    }

    #[napi(getter)]
    pub fn a_leg_addr(&self) -> String {
        self.inner.a_leg_addr.to_string()
    }

    #[napi(getter)]
    pub fn b_leg_addr(&self) -> String {
        self.inner.b_leg_addr.to_string()
    }

    #[napi]
    pub fn set_peers(&self, a_peer: Option<String>, b_peer: Option<String>) -> Result<()> {
        let a = match a_peer {
            Some(s) => Some(s.parse().map_err(|_| Error::from_reason(format!("Invalid a_peer: {}", s)))?),
            None => None,
        };
        let b = match b_peer {
            Some(s) => Some(s.parse().map_err(|_| Error::from_reason(format!("Invalid b_peer: {}", s)))?),
            None => None,
        };
        let relay = Arc::clone(&self.inner);
        self.runtime.block_on(async move { relay.set_peers(a, b).await });
        Ok(())
    }

    #[napi]
    pub fn poll_tap_event(&self, env: Env) -> Result<Option<napi::JsObject>> {
        let mut rx = self.runtime.block_on(self.tap_rx.lock());
        if let Ok(tap) = rx.try_recv() {
            let mut obj = env.create_object()?;
            obj.set_named_property("sessionId", tap.session_id)?;
            obj.set_named_property(
                "leg",
                match tap.leg {
                    sip_core::engine::RelayLeg::ALeg => "a",
                    sip_core::engine::RelayLeg::BLeg => "b",
                },
            )?;
            obj.set_named_property("payloadType", tap.packet.payload_type as u32)?;
            obj.set_named_property("sequenceNumber", tap.packet.sequence_number as u32)?;
            let buf = env.create_buffer_with_data(tap.packet.payload)?.into_raw();
            obj.set_named_property("payload", buf)?;
            Ok(Some(obj))
        } else {
            Ok(None)
        }
    }
}
