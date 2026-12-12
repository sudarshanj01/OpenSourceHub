/* sip_ffi.h — C ABI Header for ZeroSIP pure-Rust engine */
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

/* Hang up an active call by Call-ID. Returns 0 on success. */
int sip_ua_hangup(SipUserAgent* ua, const char* call_id);

/* Cancel an outgoing ringing call by Call-ID. Returns 0 on success. */
int sip_ua_cancel(SipUserAgent* ua, const char* call_id);

/* Put an active call on hold (re-INVITE sendonly). Returns 0 on success. */
int sip_ua_hold(SipUserAgent* ua, const char* call_id);

/* Resume a held call (re-INVITE sendrecv). Returns 0 on success. */
int sip_ua_resume(SipUserAgent* ua, const char* call_id);

/* Transfer an active call via REFER (RFC 3515). Returns 0 on success. */
int sip_ua_transfer(SipUserAgent* ua, const char* call_id, const char* target_uri);

/* Register with a SIP registrar. Returns 0 on success. */
int sip_ua_register(SipUserAgent* ua, const char* registrar, const char* aor, const char* username, const char* password, uint32_t expiry);

/* Send an encoded RTP audio frame (e.g. PCMU/PCMA). Returns 0 on success. */
int sip_ua_send_audio_frame(SipUserAgent* ua, const char* call_id, const uint8_t* payload, size_t payload_len, uint32_t samples_count);

/* Resample 16-bit PCM audio from sample_rate to 8kHz, encode, and send over RTP. Returns 0 on success. */
int sip_ua_send_pcm_audio(SipUserAgent* ua, const char* call_id, const int16_t* pcm_samples, size_t samples_len, uint32_t sample_rate);

/* Send an RFC 4733 DTMF digit. Returns 0 on success. */
int sip_ua_send_dtmf(SipUserAgent* ua, const char* call_id, char digit, uint32_t duration_ms);

/* Send a SIP OPTIONS keepalive/ping request. Returns 0 on success. */
int sip_ua_send_options(SipUserAgent* ua, const char* target_uri);

/* Explicitly set the public IP advertised in SDP/Via/Contact headers. Returns 0 on success. */
int sip_ua_set_public_ip(SipUserAgent* ua, const char* ip);

/* Poll for an event. Returns a heap-allocated escaped JSON string or NULL.
   Caller MUST free the returned string with sip_string_free. */
char* sip_ua_poll_event(SipUserAgent* ua);

/* Free heap string returned by sip_ffi functions. */
void sip_string_free(char* s);

/* --- Multi-IP SipEngine (Kamailio-style registrar & proxy router) --- */
typedef struct SipEngineHandle SipEngineHandle;

SipEngineHandle* sip_engine_new(void);
void sip_engine_free(SipEngineHandle* engine);
char* sip_engine_add_udp_listener(SipEngineHandle* engine, const char* bind_addr);
int sip_engine_register_location(SipEngineHandle* engine, const char* aor, const char* contact_addr);
char* sip_engine_lookup_location(SipEngineHandle* engine, const char* aor);

#ifdef __cplusplus
}
#endif

#endif /* SIP_FFI_H */
