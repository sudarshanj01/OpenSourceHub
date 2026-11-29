/* sip_ffi.h — C ABI Header for sip-core engine */
#ifndef SIP_FFI_H
#define SIP_FFI_H

#ifdef __cplusplus
extern "C" {
#endif

#include <stdint.h>
#include <stddef.h>

/* Opaque pointer handle to UserAgent */
typedef struct SipUserAgent SipUserAgent;

/* Create a new SipUserAgent bound to bind_addr (e.g., "0.0.0.0:5060").
   Returns NULL on failure. Caller must free with sip_ua_free. */
SipUserAgent* sip_ua_new(const char* bind_addr);

/* Free a SipUserAgent handle. */
void sip_ua_free(SipUserAgent* ua);

/* Place an outgoing SIP call. Returns heap-allocated string key.
   Caller MUST free the returned string with sip_string_free. */
char* sip_ua_make_call(SipUserAgent* ua, const char* target_uri, const char* sdp_payload);

/* Answer an incoming call. Returns 0 on success. */
int sip_ua_answer(SipUserAgent* ua, const char* call_id, const char* sdp_payload);

/* Reject an incoming call. Returns 0 on success. */
int sip_ua_reject(SipUserAgent* ua, const char* call_id, uint16_t status_code);

/* Register with a SIP registrar. Returns 0 on success. */
int sip_ua_register(SipUserAgent* ua, const char* registrar, const char* aor, const char* username, const char* password, uint32_t expiry);

/* Poll for an event. Returns a heap-allocated JSON string or NULL. */
char* sip_ua_poll_event(SipUserAgent* ua);

/* Free heap string returned by sip_ffi functions. */
void sip_string_free(char* s);

#ifdef __cplusplus
}
#endif

#endif /* SIP_FFI_H */
