// ---------------------------------------------------------------------------
// sip-ffi: C-ABI bindings for sip-core
// ---------------------------------------------------------------------------
//
// Exposes `extern "C"` functions for consuming `sip-core` from Go (cgo), C, C++,
// Zig, Swift, and legacy platforms.

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::sync::Arc;
use tokio::sync::mpsc;

use sip_core::agent::{UserAgent, UserAgentEvent};

/// Opaque wrapper handle around `UserAgent`.
pub struct SipUserAgent {
    inner: Arc<UserAgent>,
    #[allow(dead_code)]
    rx: Arc<tokio::sync::Mutex<mpsc::Receiver<UserAgentEvent>>>,
    runtime: Arc<tokio::runtime::Runtime>,
}

/// Create a new `SipUserAgent` bound to `bind_addr` (e.g. "0.0.0.0:5060").
/// Returns NULL on error. The caller must eventually free it with `sip_ua_free`.
#[no_mangle]
pub unsafe extern "C" fn sip_ua_new(bind_addr: *const c_char) -> *mut SipUserAgent {
    if bind_addr.is_null() {
        return std::ptr::null_mut();
    }

    let c_str = CStr::from_ptr(bind_addr);
    let addr_str = match c_str.to_str() {
        Ok(s) => s,
        Err(_) => return std::ptr::null_mut(),
    };

    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(_) => return std::ptr::null_mut(),
    };

    let (ua, rx) = match runtime.block_on(UserAgent::new(addr_str)) {
        Ok(res) => res,
        Err(_) => return std::ptr::null_mut(),
    };

    let handle = SipUserAgent {
        inner: ua,
        rx: Arc::new(tokio::sync::Mutex::new(rx)),
        runtime: Arc::new(runtime),
    };

    Box::into_raw(Box::new(handle))
}

/// Free a `SipUserAgent` handle created with `sip_ua_new`.
#[no_mangle]
pub unsafe extern "C" fn sip_ua_free(ua: *mut SipUserAgent) {
    if !ua.is_null() {
        drop(Box::from_raw(ua));
    }
}

/// Place an outgoing call to `target_uri`. Returns a heap-allocated C string
/// representing the transaction key/Call-ID. The caller MUST free the returned string
/// with `sip_string_free`.
#[no_mangle]
pub unsafe extern "C" fn sip_ua_make_call(
    ua: *mut SipUserAgent,
    target_uri: *const c_char,
    sdp_payload: *const c_char,
) -> *mut c_char {
    if ua.is_null() || target_uri.is_null() {
        return std::ptr::null_mut();
    }

    let handle = &*ua;
    let target = match CStr::from_ptr(target_uri).to_str() {
        Ok(s) => s,
        Err(_) => return std::ptr::null_mut(),
    };

    let sdp_vec = if !sdp_payload.is_null() {
        CStr::from_ptr(sdp_payload).to_bytes().to_vec()
    } else {
        vec![]
    };

    let sdp_opt = if sdp_vec.is_empty() { None } else { Some(sdp_vec) };

    let inner = Arc::clone(&handle.inner);
    let target_string = target.to_string();

    let result = handle
        .runtime
        .block_on(async move { inner.make_call(&target_string, sdp_opt).await });

    match result {
        Ok(key) => {
            let key_str = format!("{:?}", key).replace('\0', "");
            match CString::new(key_str) {
                Ok(cs) => cs.into_raw(),
                Err(_) => std::ptr::null_mut(),
            }
        }
        Err(_) => std::ptr::null_mut(),
    }
}

/// Free a string returned by any `sip_ffi` function.
#[no_mangle]
pub unsafe extern "C" fn sip_string_free(s: *mut c_char) {
    if !s.is_null() {
        drop(CString::from_raw(s));
    }
}

#[no_mangle]
pub unsafe extern "C" fn sip_ua_answer(
    ua: *mut SipUserAgent,
    call_id: *const c_char,
    sdp_payload: *const c_char,
) -> i32 {
    if ua.is_null() || call_id.is_null() {
        return -1;
    }
    let handle = &*ua;
    let call_id_str = match CStr::from_ptr(call_id).to_str() {
        Ok(s) => s.to_string(),
        Err(_) => return -1,
    };
    let sdp_opt = if !sdp_payload.is_null() {
        Some(CStr::from_ptr(sdp_payload).to_bytes().to_vec())
    } else {
        None
    };

    let inner = Arc::clone(&handle.inner);
    let res = handle.runtime.block_on(async move {
        inner.answer(&call_id_str, sdp_opt).await
    });
    if res.is_ok() { 0 } else { -1 }
}

#[no_mangle]
pub unsafe extern "C" fn sip_ua_reject(
    ua: *mut SipUserAgent,
    call_id: *const c_char,
    status_code: u16,
) -> i32 {
    if ua.is_null() || call_id.is_null() {
        return -1;
    }
    let handle = &*ua;
    let call_id_str = match CStr::from_ptr(call_id).to_str() {
        Ok(s) => s.to_string(),
        Err(_) => return -1,
    };

    let inner = Arc::clone(&handle.inner);
    let res = handle.runtime.block_on(async move {
        inner.reject(&call_id_str, status_code).await
    });
    if res.is_ok() { 0 } else { -1 }
}

#[no_mangle]
pub unsafe extern "C" fn sip_ua_register(
    ua: *mut SipUserAgent,
    registrar: *const c_char,
    aor: *const c_char,
    username: *const c_char,
    password: *const c_char,
    expiry: u32,
) -> i32 {
    if ua.is_null() || registrar.is_null() || aor.is_null() || username.is_null() || password.is_null() {
        return -1;
    }
    let handle = &*ua;
    
    let registrar_str = match CStr::from_ptr(registrar).to_str() { Ok(s) => s.to_string(), Err(_) => return -1 };
    let aor_str = match CStr::from_ptr(aor).to_str() { Ok(s) => s.to_string(), Err(_) => return -1 };
    let username_str = match CStr::from_ptr(username).to_str() { Ok(s) => s.to_string(), Err(_) => return -1 };
    let password_str = match CStr::from_ptr(password).to_str() { Ok(s) => s.to_string(), Err(_) => return -1 };

    let inner = Arc::clone(&handle.inner);
    let res = handle.runtime.block_on(async move {
        inner.register(&registrar_str, &aor_str, &username_str, &password_str, expiry).await
    });
    if res.is_ok() { 0 } else { -1 }
}

#[no_mangle]
pub unsafe extern "C" fn sip_ua_poll_event(ua: *mut SipUserAgent) -> *mut c_char {
    if ua.is_null() {
        return std::ptr::null_mut();
    }
    let handle = &*ua;
    
    let rx_mutex = Arc::clone(&handle.rx);
    let event = handle.runtime.block_on(async move {
        let mut rx = rx_mutex.lock().await;
        rx.try_recv().ok()
    });

    if let Some(e) = event {
        // Return a properly escaped JSON string representation (prevents JSON injection from untrusted SIP headers)
        let json_str = match e {
            UserAgentEvent::IncomingCall { call_id, from, to, sdp } => {
                format!(
                    r#"{{"type":"IncomingCall","call_id":"{}","from":"{}","to":"{}","sdp":{}}}"#,
                    escape_json(&call_id),
                    escape_json(&from),
                    escape_json(&to),
                    if sdp.is_some() { "true" } else { "false" }
                )
            }
            UserAgentEvent::CallRinging { call_id } => {
                format!(r#"{{"type":"CallRinging","call_id":"{}"}}"#, escape_json(&call_id))
            }
            UserAgentEvent::CallAnswered { call_id } => {
                format!(r#"{{"type":"CallAnswered","call_id":"{}"}}"#, escape_json(&call_id))
            }
            UserAgentEvent::CallHungUp { call_id } => {
                format!(r#"{{"type":"CallHungUp","call_id":"{}"}}"#, escape_json(&call_id))
            }
            UserAgentEvent::CallFailed { call_id, code, reason } => {
                format!(
                    r#"{{"type":"CallFailed","call_id":"{}","code":{},"reason":"{}"}}"#,
                    escape_json(&call_id),
                    code,
                    escape_json(&reason)
                )
            }
            UserAgentEvent::Registered { aor } => {
                format!(r#"{{"type":"Registered","aor":"{}"}}"#, escape_json(&aor))
            }
            UserAgentEvent::RegistrationFailed { aor, code, reason } => {
                format!(
                    r#"{{"type":"RegistrationFailed","aor":"{}","code":{},"reason":"{}"}}"#,
                    escape_json(&aor),
                    code,
                    escape_json(&reason)
                )
            }
            UserAgentEvent::AudioFrame { call_id, payload_type, sequence_number, timestamp, payload } => {
                format!(
                    r#"{{"type":"AudioFrame","call_id":"{}","payload_type":{},"sequence_number":{},"timestamp":{},"bytes":{}}}"#,
                    escape_json(&call_id),
                    payload_type,
                    sequence_number,
                    timestamp,
                    payload.len()
                )
            }
            UserAgentEvent::MessageReceived { from, to, body } => {
                format!(
                    r#"{{"type":"MessageReceived","from":"{}","to":"{}","body":"{}"}}"#,
                    escape_json(&from),
                    escape_json(&to),
                    escape_json(&body)
                )
            }
        };
        let sanitized = json_str.replace('\0', "");
        match CString::new(sanitized) {
            Ok(cs) => cs.into_raw(),
            Err(_) => std::ptr::null_mut(),
        }
    } else {
        std::ptr::null_mut()
    }
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

#[no_mangle]
pub unsafe extern "C" fn sip_ua_hangup(ua: *mut SipUserAgent, call_id: *const c_char) -> i32 {
    if ua.is_null() || call_id.is_null() {
        return -1;
    }
    let handle = &*ua;
    let call_id_str = match CStr::from_ptr(call_id).to_str() {
        Ok(s) => s.to_string(),
        Err(_) => return -1,
    };
    let inner = Arc::clone(&handle.inner);
    let res = handle.runtime.block_on(async move { inner.hangup_by_call_id(&call_id_str).await });
    if res.is_ok() { 0 } else { -1 }
}

#[no_mangle]
pub unsafe extern "C" fn sip_ua_cancel(ua: *mut SipUserAgent, call_id: *const c_char) -> i32 {
    if ua.is_null() || call_id.is_null() {
        return -1;
    }
    let handle = &*ua;
    let call_id_str = match CStr::from_ptr(call_id).to_str() {
        Ok(s) => s.to_string(),
        Err(_) => return -1,
    };
    let inner = Arc::clone(&handle.inner);
    let res = handle.runtime.block_on(async move { inner.cancel(&call_id_str).await });
    if res.is_ok() { 0 } else { -1 }
}

#[no_mangle]
pub unsafe extern "C" fn sip_ua_hold(ua: *mut SipUserAgent, call_id: *const c_char) -> i32 {
    if ua.is_null() || call_id.is_null() {
        return -1;
    }
    let handle = &*ua;
    let call_id_str = match CStr::from_ptr(call_id).to_str() {
        Ok(s) => s.to_string(),
        Err(_) => return -1,
    };
    let inner = Arc::clone(&handle.inner);
    let res = handle.runtime.block_on(async move { inner.hold_by_call_id(&call_id_str).await });
    if res.is_ok() { 0 } else { -1 }
}

#[no_mangle]
pub unsafe extern "C" fn sip_ua_resume(ua: *mut SipUserAgent, call_id: *const c_char) -> i32 {
    if ua.is_null() || call_id.is_null() {
        return -1;
    }
    let handle = &*ua;
    let call_id_str = match CStr::from_ptr(call_id).to_str() {
        Ok(s) => s.to_string(),
        Err(_) => return -1,
    };
    let inner = Arc::clone(&handle.inner);
    let res = handle.runtime.block_on(async move { inner.resume_by_call_id(&call_id_str).await });
    if res.is_ok() { 0 } else { -1 }
}

#[no_mangle]
pub unsafe extern "C" fn sip_ua_transfer(
    ua: *mut SipUserAgent,
    call_id: *const c_char,
    target_uri: *const c_char,
) -> i32 {
    if ua.is_null() || call_id.is_null() || target_uri.is_null() {
        return -1;
    }
    let handle = &*ua;
    let call_id_str = match CStr::from_ptr(call_id).to_str() {
        Ok(s) => s.to_string(),
        Err(_) => return -1,
    };
    let target_str = match CStr::from_ptr(target_uri).to_str() {
        Ok(s) => s.to_string(),
        Err(_) => return -1,
    };
    let inner = Arc::clone(&handle.inner);
    let res = handle.runtime.block_on(async move { inner.transfer_by_call_id(&call_id_str, &target_str).await });
    if res.is_ok() { 0 } else { -1 }
}

#[no_mangle]
pub unsafe extern "C" fn sip_ua_send_audio_frame(
    ua: *mut SipUserAgent,
    call_id: *const c_char,
    payload: *const u8,
    payload_len: usize,
    samples_count: u32,
) -> i32 {
    if ua.is_null() || call_id.is_null() || (payload.is_null() && payload_len > 0) {
        return -1;
    }
    let handle = &*ua;
    let call_id_str = match CStr::from_ptr(call_id).to_str() {
        Ok(s) => s.to_string(),
        Err(_) => return -1,
    };
    let bytes = if payload_len > 0 {
        std::slice::from_raw_parts(payload, payload_len).to_vec()
    } else {
        Vec::new()
    };
    let inner = Arc::clone(&handle.inner);
    let res = handle.runtime.block_on(async move {
        inner.send_audio_frame(&call_id_str, bytes, samples_count).await
    });
    if res.is_ok() { 0 } else { -1 }
}

#[no_mangle]
pub unsafe extern "C" fn sip_ua_send_pcm_audio(
    ua: *mut SipUserAgent,
    call_id: *const c_char,
    pcm_samples: *const i16,
    samples_len: usize,
    sample_rate: u32,
) -> i32 {
    if ua.is_null() || call_id.is_null() || (pcm_samples.is_null() && samples_len > 0) {
        return -1;
    }
    let handle = &*ua;
    let call_id_str = match CStr::from_ptr(call_id).to_str() {
        Ok(s) => s.to_string(),
        Err(_) => return -1,
    };
    let samples = if samples_len > 0 {
        std::slice::from_raw_parts(pcm_samples, samples_len).to_vec()
    } else {
        Vec::new()
    };
    let inner = Arc::clone(&handle.inner);
    let res = handle.runtime.block_on(async move {
        inner.send_pcm_audio(&call_id_str, &samples, sample_rate).await
    });
    if res.is_ok() { 0 } else { -1 }
}

#[no_mangle]
pub unsafe extern "C" fn sip_ua_send_dtmf(
    ua: *mut SipUserAgent,
    call_id: *const c_char,
    digit: c_char,
    duration_ms: u32,
) -> i32 {
    if ua.is_null() || call_id.is_null() {
        return -1;
    }
    let handle = &*ua;
    let call_id_str = match CStr::from_ptr(call_id).to_str() {
        Ok(s) => s.to_string(),
        Err(_) => return -1,
    };
    let ch = (digit as u8) as char;
    let inner = Arc::clone(&handle.inner);
    let res = handle.runtime.block_on(async move {
        inner.send_dtmf(&call_id_str, ch, duration_ms).await
    });
    if res.is_ok() { 0 } else { -1 }
}

#[no_mangle]
pub unsafe extern "C" fn sip_ua_send_options(
    ua: *mut SipUserAgent,
    target_uri: *const c_char,
) -> i32 {
    if ua.is_null() || target_uri.is_null() {
        return -1;
    }
    let handle = &*ua;
    let target_str = match CStr::from_ptr(target_uri).to_str() {
        Ok(s) => s.to_string(),
        Err(_) => return -1,
    };
    let inner = Arc::clone(&handle.inner);
    let res = handle.runtime.block_on(async move { inner.send_options(&target_str).await });
    if res.is_ok() { 0 } else { -1 }
}

#[no_mangle]
pub unsafe extern "C" fn sip_ua_set_public_ip(
    ua: *mut SipUserAgent,
    ip: *const c_char,
) -> i32 {
    if ua.is_null() || ip.is_null() {
        return -1;
    }
    let handle = &*ua;
    let ip_str = match CStr::from_ptr(ip).to_str() {
        Ok(s) => s,
        Err(_) => return -1,
    };
    let parsed: std::net::IpAddr = match ip_str.parse() {
        Ok(addr) => addr,
        Err(_) => return -1,
    };
    let inner = Arc::clone(&handle.inner);
    handle.runtime.block_on(async move { inner.set_public_ip(parsed).await });
    0
}

/// Opaque handle to a multi-IP `SipEngine` (Kamailio-style registrar & proxy router).
pub struct SipEngineHandle {
    inner: Arc<sip_core::engine::SipEngine>,
    runtime: Arc<tokio::runtime::Runtime>,
}

#[no_mangle]
pub extern "C" fn sip_engine_new() -> *mut SipEngineHandle {
    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(_) => return std::ptr::null_mut(),
    };
    let (inner, _rx) = sip_core::engine::SipEngine::new();
    Box::into_raw(Box::new(SipEngineHandle {
        inner,
        runtime: Arc::new(runtime),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn sip_engine_free(engine: *mut SipEngineHandle) {
    if !engine.is_null() {
        drop(Box::from_raw(engine));
    }
}

#[no_mangle]
pub unsafe extern "C" fn sip_engine_add_udp_listener(
    engine: *mut SipEngineHandle,
    bind_addr: *const c_char,
) -> *mut c_char {
    if engine.is_null() || bind_addr.is_null() {
        return std::ptr::null_mut();
    }
    let handle = &*engine;
    let addr_str = match CStr::from_ptr(bind_addr).to_str() {
        Ok(s) => s.to_string(),
        Err(_) => return std::ptr::null_mut(),
    };
    let inner = Arc::clone(&handle.inner);
    match handle.runtime.block_on(async move { inner.add_udp_listener(&addr_str).await }) {
        Ok(addr) => match CString::new(addr.to_string()) {
            Ok(cs) => cs.into_raw(),
            Err(_) => std::ptr::null_mut(),
        },
        Err(_) => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn sip_engine_register_location(
    engine: *mut SipEngineHandle,
    aor: *const c_char,
    contact_addr: *const c_char,
) -> i32 {
    if engine.is_null() || aor.is_null() || contact_addr.is_null() {
        return -1;
    }
    let handle = &*engine;
    let aor_str = match CStr::from_ptr(aor).to_str() {
        Ok(s) => s.to_string(),
        Err(_) => return -1,
    };
    let contact_str = match CStr::from_ptr(contact_addr).to_str() {
        Ok(s) => s,
        Err(_) => return -1,
    };
    let parsed: std::net::SocketAddr = match contact_str.parse() {
        Ok(a) => a,
        Err(_) => return -1,
    };
    let inner = Arc::clone(&handle.inner);
    handle.runtime.block_on(async move { inner.register_location(&aor_str, parsed).await });
    0
}

#[no_mangle]
pub unsafe extern "C" fn sip_engine_lookup_location(
    engine: *mut SipEngineHandle,
    aor: *const c_char,
) -> *mut c_char {
    if engine.is_null() || aor.is_null() {
        return std::ptr::null_mut();
    }
    let handle = &*engine;
    let aor_str = match CStr::from_ptr(aor).to_str() {
        Ok(s) => s.to_string(),
        Err(_) => return std::ptr::null_mut(),
    };
    let inner = Arc::clone(&handle.inner);
    match handle.runtime.block_on(async move { inner.lookup_location(&aor_str).await }) {
        Some(addr) => match CString::new(addr.to_string()) {
            Ok(cs) => cs.into_raw(),
            Err(_) => std::ptr::null_mut(),
        },
        None => std::ptr::null_mut(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

    #[test]
    fn test_c_abi_user_agent_lifecycle() {
        let addr = CString::new("127.0.0.1:0").unwrap();
        unsafe {
            let ua = sip_ua_new(addr.as_ptr());
            assert!(!ua.is_null());

            let target = CString::new("sip:bob@127.0.0.1:5060").unwrap();
            let key = sip_ua_make_call(ua, target.as_ptr(), std::ptr::null());
            assert!(!key.is_null());

            sip_string_free(key);
            sip_ua_free(ua);
        }
    }

    #[test]
    fn test_json_escape_prevents_injection() {
        let hostile = "sip:a\"b\\c\n\r\t\x01@evil.com";
        let escaped = escape_json(hostile);
        assert_eq!(escaped, "sip:a\\\"b\\\\c\\n\\r\\t\\u0001@evil.com");
    }

    #[test]
    fn test_c_abi_null_safety_and_controls() {
        let addr = CString::new("127.0.0.1:0").unwrap();
        let cid = CString::new("nonexistent-call").unwrap();
        let target = CString::new("sip:carol@127.0.0.1:5060").unwrap();
        unsafe {
            assert_eq!(sip_ua_hangup(std::ptr::null_mut(), cid.as_ptr()), -1);
            assert_eq!(sip_ua_cancel(std::ptr::null_mut(), cid.as_ptr()), -1);
            assert_eq!(sip_ua_send_audio_frame(std::ptr::null_mut(), cid.as_ptr(), std::ptr::null(), 10, 160), -1);

            let ua = sip_ua_new(addr.as_ptr());
            assert!(!ua.is_null());
            assert_eq!(sip_ua_hangup(ua, cid.as_ptr()), 0);
            assert_eq!(sip_ua_cancel(ua, cid.as_ptr()), 0);
            assert_eq!(sip_ua_hold(ua, cid.as_ptr()), 0);
            assert_eq!(sip_ua_resume(ua, cid.as_ptr()), 0);
            assert_eq!(sip_ua_transfer(ua, cid.as_ptr(), target.as_ptr()), 0);
            assert_eq!(sip_ua_send_dtmf(ua, cid.as_ptr(), b'5' as c_char, 160), -1); // no media session yet
            sip_ua_free(ua);
        }
    }

    #[test]
    fn test_c_abi_sip_engine_lifecycle() {
        let bind = CString::new("127.0.0.1:0").unwrap();
        let aor = CString::new("sip:alice@zerosip.local").unwrap();
        let contact = CString::new("127.0.0.1:5099").unwrap();
        unsafe {
            let eng = sip_engine_new();
            assert!(!eng.is_null());

            let bound = sip_engine_add_udp_listener(eng, bind.as_ptr());
            assert!(!bound.is_null());
            sip_string_free(bound);

            assert_eq!(sip_engine_register_location(eng, aor.as_ptr(), contact.as_ptr()), 0);
            let found = sip_engine_lookup_location(eng, aor.as_ptr());
            assert!(!found.is_null());
            assert_eq!(CStr::from_ptr(found).to_str().unwrap(), "127.0.0.1:5099");
            sip_string_free(found);

            sip_engine_free(eng);
        }
    }
}
