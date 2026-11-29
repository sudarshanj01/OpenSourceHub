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
            let key_str = format!("{:?}", key);
            CString::new(key_str).unwrap().into_raw()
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
        // Return a JSON string representation
        let json_str = match e {
            UserAgentEvent::IncomingCall { call_id, from, to, sdp } => {
                format!(r#"{{"type":"IncomingCall","call_id":"{}","from":"{}","to":"{}","sdp":{}}}"#, 
                    call_id, from, to, 
                    if sdp.is_some() { "true" } else { "false" })
            }
            UserAgentEvent::CallRinging { call_id } => {
                format!(r#"{{"type":"CallRinging","call_id":"{}"}}"#, call_id)
            }
            UserAgentEvent::CallAnswered { call_id } => {
                format!(r#"{{"type":"CallAnswered","call_id":"{}"}}"#, call_id)
            }
            UserAgentEvent::CallHungUp { call_id } => {
                format!(r#"{{"type":"CallHungUp","call_id":"{}"}}"#, call_id)
            }
            UserAgentEvent::CallFailed { call_id, code, reason } => {
                format!(r#"{{"type":"CallFailed","call_id":"{}","code":{},"reason":"{}"}}"#, call_id, code, reason)
            }
            UserAgentEvent::Registered { aor } => {
                format!(r#"{{"type":"Registered","aor":"{}"}}"#, aor)
            }
            UserAgentEvent::RegistrationFailed { aor, code, reason } => {
                format!(r#"{{"type":"RegistrationFailed","aor":"{}","code":{},"reason":"{}"}}"#, aor, code, reason)
            }
            UserAgentEvent::AudioFrame { call_id, payload_type, sequence_number, timestamp, payload } => {
                format!(r#"{{"type":"AudioFrame","call_id":"{}","payload_type":{},"sequence_number":{},"timestamp":{},"bytes":{}}}"#,
                    call_id, payload_type, sequence_number, timestamp, payload.len())
            }
        };
        CString::new(json_str).unwrap().into_raw()
    } else {
        std::ptr::null_mut()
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
}
