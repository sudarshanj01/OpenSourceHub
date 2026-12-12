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
