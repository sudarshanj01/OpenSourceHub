// ---------------------------------------------------------------------------
// sip-python: Python bindings for sip-core via PyO3
// ---------------------------------------------------------------------------
//
// Exposes the pure-Rust SIP protocol engine (sip-core) as a native Python
// extension module. Python developers can install this as a pre-built wheel
// (`pip install sip-python`) and write clean, async Python code without
// C/C++ compilation, SWIG overhead, or GIL blocking.

use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::PyBytes;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

use sip_core::agent::{UserAgent, UserAgentEvent};
use sip_core::sdp::SessionDescription;
use sip_core::types::{SipRequest, SipResponse};

/// A parsed SIP Request message exposed to Python.
#[pyclass(name = "SipRequest")]
pub struct PySipRequest {
    inner: SipRequest,
}

#[pymethods]
impl PySipRequest {
    /// Get the SIP method name (e.g. "INVITE", "BYE").
    #[getter]
    fn method(&self) -> String {
        self.inner.method.to_string()
    }

    /// Get the Request-URI string.
    #[getter]
    fn uri(&self) -> String {
        self.inner.uri.to_string()
    }

    /// Get the Call-ID header value, if present.
    #[getter]
    fn call_id(&self) -> Option<String> {
        self.inner.call_id().map(|s| s.to_string())
    }

    /// Get raw body bytes.
    #[getter]
    fn body<'py>(&self, py: Python<'py>) -> Bound<'py, PyBytes> {
        PyBytes::new_bound(py, &self.inner.body)
    }

    /// Serialize this request to wire format bytes.
    fn to_bytes<'py>(&self, py: Python<'py>) -> Bound<'py, PyBytes> {
        PyBytes::new_bound(py, &self.inner.to_bytes())
    }

    fn __repr__(&self) -> String {
        format!("<SipRequest {} {}>", self.method(), self.uri())
    }
}

/// A parsed SIP Response message exposed to Python.
#[pyclass(name = "SipResponse")]
pub struct PySipResponse {
    inner: SipResponse,
}

#[pymethods]
impl PySipResponse {
    /// 3-digit status code (e.g. 200, 180, 404).
    #[getter]
    fn status_code(&self) -> u16 {
        self.inner.status_code
    }

    /// Reason phrase (e.g. "OK", "Ringing").
    #[getter]
    fn reason_phrase(&self) -> String {
        self.inner.reason_phrase.clone()
    }

    /// Get the Call-ID header value, if present.
    #[getter]
    fn call_id(&self) -> Option<String> {
        self.inner.call_id().map(|s| s.to_string())
    }

    /// True if 1xx response.
    fn is_provisional(&self) -> bool {
        self.inner.is_provisional()
    }

    /// True if 2xx response.
    fn is_success(&self) -> bool {
        self.inner.is_success()
    }

    /// True if 3xx-6xx response.
    fn is_failure(&self) -> bool {
        self.inner.is_failure()
    }

    /// Get raw body bytes.
    #[getter]
    fn body<'py>(&self, py: Python<'py>) -> Bound<'py, PyBytes> {
        PyBytes::new_bound(py, &self.inner.body)
    }

    /// Serialize this response to wire format bytes.
    fn to_bytes<'py>(&self, py: Python<'py>) -> Bound<'py, PyBytes> {
        PyBytes::new_bound(py, &self.inner.to_bytes())
    }

    fn __repr__(&self) -> String {
        format!("<SipResponse {} {}>", self.status_code(), self.reason_phrase())
    }
}

/// A parsed SDP Session Description exposed to Python.
#[pyclass(name = "SessionDescription")]
pub struct PySessionDescription {
    inner: SessionDescription,
}

#[pymethods]
impl PySessionDescription {
    /// List of codec names parsed from rtpmap attributes (e.g. ["PCMU", "Opus"]).
    #[getter]
    fn codecs(&self) -> Vec<String> {
        self.inner
            .media_descriptions
            .iter()
            .flat_map(|m| m.rtpmaps())
            .map(|r| r.encoding)
            .collect()
    }

    /// Effective media IP address.
    #[getter]
    fn address(&self) -> Option<String> {
        self.inner
            .media_descriptions
            .first()
            .and_then(|m| m.effective_address(&self.inner))
            .map(|s| s.to_string())
    }

    /// Media direction string ("sendrecv", "sendonly", "recvonly", "inactive").
    #[getter]
    fn direction(&self) -> String {
        self.inner
            .media_descriptions
            .first()
            .map(|m| format!("{:?}", m.direction()).to_lowercase())
            .unwrap_or_else(|| "sendrecv".to_string())
    }

    /// Serialize SDP to bytes.
    fn to_bytes<'py>(&self, py: Python<'py>) -> Bound<'py, PyBytes> {
        PyBytes::new_bound(py, &self.inner.to_bytes())
    }

    fn __repr__(&self) -> String {
        format!("<SessionDescription codecs={:?} dir={}>", self.codecs(), self.direction())
    }
}

/// Asynchronous Python UserAgent for placing and answering calls.
#[pyclass(name = "UserAgent")]
pub struct PyUserAgent {
    inner: Arc<UserAgent>,
    rx: Arc<tokio::sync::Mutex<mpsc::Receiver<UserAgentEvent>>>,
    runtime: Arc<tokio::runtime::Runtime>,
}

#[pymethods]
impl PyUserAgent {
    /// Bind a new UserAgent instance on the specified network address (e.g. "0.0.0.0:5060").
    #[new]
    fn new(bind_addr: &str) -> PyResult<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;

        let (ua, rx) = runtime
            .block_on(UserAgent::new(bind_addr))
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;

        Ok(PyUserAgent {
            inner: ua,
            rx: Arc::new(tokio::sync::Mutex::new(rx)),
            runtime: Arc::new(runtime),
        })
    }

    /// Local network address bound by this UserAgent.
    #[getter]
    fn local_addr(&self) -> String {
        self.inner.local_addr.to_string()
    }

    /// Place an outgoing SIP call.
    fn make_call(&self, target_uri: &str, sdp: Option<Vec<u8>>) -> PyResult<String> {
        let ua = Arc::clone(&self.inner);
        let uri = target_uri.to_string();

        let key = self
            .runtime
            .block_on(async move { ua.make_call(&uri, sdp).await })
            .map_err(|e| PyValueError::new_err(e.to_string()))?;

        Ok(format!("{:?}", key))
    }

    fn answer(&self, call_id: &str, sdp: Option<Vec<u8>>) -> PyResult<()> {
        let ua = Arc::clone(&self.inner);
        let call_id = call_id.to_string();
        self.runtime
            .block_on(async move { ua.answer(&call_id, sdp).await })
            .map_err(|e| PyValueError::new_err(e.to_string()))
    }

    fn reject(&self, call_id: &str, status_code: u16) -> PyResult<()> {
        let ua = Arc::clone(&self.inner);
        let call_id = call_id.to_string();
        self.runtime
            .block_on(async move { ua.reject(&call_id, status_code).await })
            .map_err(|e| PyValueError::new_err(e.to_string()))
    }

    fn register(
        &self,
        registrar: &str,
        aor: &str,
        username: &str,
        password: &str,
        expiry: u32,
    ) -> PyResult<()> {
        let ua = Arc::clone(&self.inner);
        let registrar = registrar.to_string();
        let aor = aor.to_string();
        let username = username.to_string();
        let password = password.to_string();
        self.runtime
            .block_on(async move { ua.register(&registrar, &aor, &username, &password, expiry).await })
            .map_err(|e| PyValueError::new_err(e.to_string()))
    }

    #[pyo3(signature = (target_uri, sdp=None, username=None, password=None))]
    fn make_call_with_auth(
        &self,
        target_uri: &str,
        sdp: Option<Vec<u8>>,
        username: Option<&str>,
        password: Option<&str>,
    ) -> PyResult<String> {
        let ua = Arc::clone(&self.inner);
        let uri = target_uri.to_string();
        let u = username.map(|s| s.to_string());
        let p = password.map(|s| s.to_string());
        let key = self
            .runtime
            .block_on(async move {
                ua.make_call_with_auth(&uri, sdp, u.as_deref(), p.as_deref()).await
            })
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        Ok(format!("{:?}", key))
    }

    fn hangup(&self, call_id: &str) -> PyResult<()> {
        let ua = Arc::clone(&self.inner);
        let call_id = call_id.to_string();
        self.runtime
            .block_on(async move { ua.hangup_by_call_id(&call_id).await })
            .map_err(|e| PyValueError::new_err(e.to_string()))
    }

    fn cancel(&self, call_id: &str) -> PyResult<()> {
        let ua = Arc::clone(&self.inner);
        let call_id = call_id.to_string();
        self.runtime
            .block_on(async move { ua.cancel(&call_id).await })
            .map_err(|e| PyValueError::new_err(e.to_string()))
    }

    fn hold(&self, call_id: &str) -> PyResult<()> {
        let ua = Arc::clone(&self.inner);
        let call_id = call_id.to_string();
        self.runtime
            .block_on(async move { ua.hold_by_call_id(&call_id).await })
            .map_err(|e| PyValueError::new_err(e.to_string()))
    }

    fn resume(&self, call_id: &str) -> PyResult<()> {
        let ua = Arc::clone(&self.inner);
        let call_id = call_id.to_string();
        self.runtime
            .block_on(async move { ua.resume_by_call_id(&call_id).await })
            .map_err(|e| PyValueError::new_err(e.to_string()))
    }

    fn transfer(&self, call_id: &str, target_uri: &str) -> PyResult<()> {
        let ua = Arc::clone(&self.inner);
        let call_id = call_id.to_string();
        let target_uri = target_uri.to_string();
        self.runtime
            .block_on(async move { ua.transfer_by_call_id(&call_id, &target_uri).await })
            .map_err(|e| PyValueError::new_err(e.to_string()))
    }

    fn send_audio_frame(&self, call_id: &str, payload: Vec<u8>, samples_count: u32) -> PyResult<()> {
        let ua = Arc::clone(&self.inner);
        let call_id = call_id.to_string();
        self.runtime
            .block_on(async move { ua.send_audio_frame(&call_id, payload, samples_count).await })
            .map_err(|e| PyValueError::new_err(e.to_string()))
    }

    fn send_pcm_audio(&self, call_id: &str, pcm_samples: Vec<i16>, sample_rate: u32) -> PyResult<()> {
        let ua = Arc::clone(&self.inner);
        let call_id = call_id.to_string();
        self.runtime
            .block_on(async move { ua.send_pcm_audio(&call_id, &pcm_samples, sample_rate).await })
            .map_err(|e| PyValueError::new_err(e.to_string()))
    }

    fn send_dtmf(&self, call_id: &str, digit: &str, duration_ms: u32) -> PyResult<()> {
        let ch = digit
            .chars()
            .next()
            .ok_or_else(|| PyValueError::new_err("DTMF digit must not be empty"))?;
        let ua = Arc::clone(&self.inner);
        let call_id = call_id.to_string();
        self.runtime
            .block_on(async move { ua.send_dtmf(&call_id, ch, duration_ms).await })
            .map_err(|e| PyValueError::new_err(e.to_string()))
    }

    /// Poll for the next incoming event (or return None if timeout expires).
    fn poll_event<'py>(&self, py: Python<'py>, timeout_ms: u64) -> PyResult<Option<pyo3::Py<pyo3::types::PyDict>>> {
        let rx_mutex = Arc::clone(&self.rx);
        let event = self.runtime.block_on(async move {
            let mut rx = rx_mutex.lock().await;
            tokio::time::timeout(Duration::from_millis(timeout_ms), rx.recv())
                .await
                .ok()
                .flatten()
        });

        if let Some(e) = event {
            let dict = pyo3::types::PyDict::new_bound(py);
            match e {
                UserAgentEvent::IncomingCall { call_id, from, to, sdp } => {
                    dict.set_item("type", "IncomingCall")?;
                    dict.set_item("call_id", call_id)?;
                    dict.set_item("from", from)?;
                    dict.set_item("to", to)?;
                    if let Some(s) = sdp {
                        dict.set_item("sdp", PyBytes::new_bound(py, &s))?;
                    }
                }
                UserAgentEvent::CallRinging { call_id } => {
                    dict.set_item("type", "CallRinging")?;
                    dict.set_item("call_id", call_id)?;
                }
                UserAgentEvent::CallAnswered { call_id } => {
                    dict.set_item("type", "CallAnswered")?;
                    dict.set_item("call_id", call_id)?;
                }
                UserAgentEvent::CallHungUp { call_id } => {
                    dict.set_item("type", "CallHungUp")?;
                    dict.set_item("call_id", call_id)?;
                }
                UserAgentEvent::CallFailed { call_id, code, reason } => {
                    dict.set_item("type", "CallFailed")?;
                    dict.set_item("call_id", call_id)?;
                    dict.set_item("code", code)?;
                    dict.set_item("reason", reason)?;
                }
                UserAgentEvent::Registered { aor } => {
                    dict.set_item("type", "Registered")?;
                    dict.set_item("aor", aor)?;
                }
                UserAgentEvent::RegistrationFailed { aor, code, reason } => {
                    dict.set_item("type", "RegistrationFailed")?;
                    dict.set_item("aor", aor)?;
                    dict.set_item("code", code)?;
                    dict.set_item("reason", reason)?;
                }
                UserAgentEvent::AudioFrame { call_id, payload_type, sequence_number, timestamp, payload } => {
                    dict.set_item("type", "AudioFrame")?;
                    dict.set_item("call_id", call_id)?;
                    dict.set_item("payload_type", payload_type)?;
                    dict.set_item("sequence_number", sequence_number)?;
                    dict.set_item("timestamp", timestamp)?;
                    dict.set_item("payload", PyBytes::new_bound(py, &payload))?;
                }
            }
            Ok(Some(dict.unbind()))
        } else {
            Ok(None)
        }
    }
}

/// Parse raw bytes into a `SipRequest`.
#[pyfunction]
fn parse_request(data: &[u8]) -> PyResult<PySipRequest> {
    sip_core::parser::parse_request(data)
        .map(|inner| PySipRequest { inner })
        .map_err(|e| PyValueError::new_err(e.to_string()))
}

/// Parse raw bytes into a `SipResponse`.
#[pyfunction]
fn parse_response(data: &[u8]) -> PyResult<PySipResponse> {
    sip_core::parser::parse_response(data)
        .map(|inner| PySipResponse { inner })
        .map_err(|e| PyValueError::new_err(e.to_string()))
}

/// Parse raw bytes into a `SessionDescription`.
#[pyfunction]
fn parse_sdp(data: &[u8]) -> PyResult<PySessionDescription> {
    sip_core::sdp::parse_sdp(data)
        .map(|inner| PySessionDescription { inner })
        .map_err(|e| PyValueError::new_err(e.to_string()))
}

/// The Python module declaration (`import sip_python`).
#[pymodule]
fn sip_python(_py: Python, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PySipRequest>()?;
    m.add_class::<PySipResponse>()?;
    m.add_class::<PySessionDescription>()?;
    m.add_class::<PyUserAgent>()?;
    m.add_function(wrap_pyfunction!(parse_request, m)?)?;
    m.add_function(wrap_pyfunction!(parse_response, m)?)?;
    m.add_function(wrap_pyfunction!(parse_sdp, m)?)?;
    Ok(())
}
