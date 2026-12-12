package sip

/*
#cgo CFLAGS: -I${SRCDIR}
#cgo linux LDFLAGS: -lsip_ffi -lpthread -ldl -lm
#cgo darwin LDFLAGS: -lsip_ffi -lpthread -ldl -lm
#cgo windows LDFLAGS: -lsip_ffi
#include "sip_ffi.h"
#include <stdlib.h>
*/
import "C"
import (
	"errors"
	"unsafe"
)

var (
	ErrFailedToBind = errors.New("failed to bind UserAgent UDP socket")
	ErrCallFailed   = errors.New("SIP call operation failed")
)

// UserAgent represents an active SIP call agent backed by ZeroSIP's pure-Rust core.
type UserAgent struct {
	ptr *C.SipUserAgent
}

// NewUserAgent creates and binds a new SIP UserAgent on the given address (e.g. "127.0.0.1:0").
func NewUserAgent(bindAddr string) (*UserAgent, error) {
	cAddr := C.CString(bindAddr)
	defer C.free(unsafe.Pointer(cAddr))

	ptr := C.sip_ua_new(cAddr)
	if ptr == nil {
		return nil, ErrFailedToBind
	}

	return &UserAgent{ptr: ptr}, nil
}

// Close frees the internal C handle resources.
func (ua *UserAgent) Close() {
	if ua.ptr != nil {
		C.sip_ua_free(ua.ptr)
		ua.ptr = nil
	}
}

// MakeCall places an outgoing call to the target SIP URI with optional SDP payload.
func (ua *UserAgent) MakeCall(targetUri string, sdp string) (string, error) {
	cUri := C.CString(targetUri)
	defer C.free(unsafe.Pointer(cUri))

	var cSdp *C.char
	if sdp != "" {
		cSdp = C.CString(sdp)
		defer C.free(unsafe.Pointer(cSdp))
	}

	cKey := C.sip_ua_make_call(ua.ptr, cUri, cSdp)
	if cKey == nil {
		return "", ErrCallFailed
	}
	defer C.sip_string_free(cKey)

	return C.GoString(cKey), nil
}

// Answer accepts an incoming call with an optional custom SDP answer.
func (ua *UserAgent) Answer(callID string, sdp string) error {
	cCallID := C.CString(callID)
	defer C.free(unsafe.Pointer(cCallID))

	var cSdp *C.char
	if sdp != "" {
		cSdp = C.CString(sdp)
		defer C.free(unsafe.Pointer(cSdp))
	}
	if C.sip_ua_answer(ua.ptr, cCallID, cSdp) != 0 {
		return ErrCallFailed
	}
	return nil
}

// Reject declines an incoming call with a SIP status code (e.g. 486 Busy Here).
func (ua *UserAgent) Reject(callID string, statusCode uint16) error {
	cCallID := C.CString(callID)
	defer C.free(unsafe.Pointer(cCallID))

	if C.sip_ua_reject(ua.ptr, cCallID, C.uint16_t(statusCode)) != 0 {
		return ErrCallFailed
	}
	return nil
}

// Hangup terminates an active call by Call-ID.
func (ua *UserAgent) Hangup(callID string) error {
	cCallID := C.CString(callID)
	defer C.free(unsafe.Pointer(cCallID))

	if C.sip_ua_hangup(ua.ptr, cCallID) != 0 {
		return ErrCallFailed
	}
	return nil
}

// Cancel aborts an outgoing ringing call by Call-ID.
func (ua *UserAgent) Cancel(callID string) error {
	cCallID := C.CString(callID)
	defer C.free(unsafe.Pointer(cCallID))

	if C.sip_ua_cancel(ua.ptr, cCallID) != 0 {
		return ErrCallFailed
	}
	return nil
}

// Hold places an active call on hold via re-INVITE.
func (ua *UserAgent) Hold(callID string) error {
	cCallID := C.CString(callID)
	defer C.free(unsafe.Pointer(cCallID))

	if C.sip_ua_hold(ua.ptr, cCallID) != 0 {
		return ErrCallFailed
	}
	return nil
}

// Resume resumes a held call via re-INVITE.
func (ua *UserAgent) Resume(callID string) error {
	cCallID := C.CString(callID)
	defer C.free(unsafe.Pointer(cCallID))

	if C.sip_ua_resume(ua.ptr, cCallID) != 0 {
		return ErrCallFailed
	}
	return nil
}

// Transfer transfers an active call via REFER (RFC 3515).
func (ua *UserAgent) Transfer(callID string, targetUri string) error {
	cCallID := C.CString(callID)
	defer C.free(unsafe.Pointer(cCallID))
	cUri := C.CString(targetUri)
	defer C.free(unsafe.Pointer(cUri))

	if C.sip_ua_transfer(ua.ptr, cCallID, cUri) != 0 {
		return ErrCallFailed
	}
	return nil
}

// Register sends a SIP REGISTER request to the specified registrar.
func (ua *UserAgent) Register(registrar, aor, username, password string, expiry uint32) error {
	cReg := C.CString(registrar)
	defer C.free(unsafe.Pointer(cReg))
	cAor := C.CString(aor)
	defer C.free(unsafe.Pointer(cAor))
	cUser := C.CString(username)
	defer C.free(unsafe.Pointer(cUser))
	cPass := C.CString(password)
	defer C.free(unsafe.Pointer(cPass))

	if C.sip_ua_register(ua.ptr, cReg, cAor, cUser, cPass, C.uint32_t(expiry)) != 0 {
		return ErrCallFailed
	}
	return nil
}

// SendAudioFrame transmits an encoded RTP audio frame (PCMU/PCMA).
func (ua *UserAgent) SendAudioFrame(callID string, payload []byte, samplesCount uint32) error {
	cCallID := C.CString(callID)
	defer C.free(unsafe.Pointer(cCallID))

	var ptr *C.uint8_t
	if len(payload) > 0 {
		ptr = (*C.uint8_t)(unsafe.Pointer(&payload[0]))
	}
	if C.sip_ua_send_audio_frame(ua.ptr, cCallID, ptr, C.size_t(len(payload)), C.uint32_t(samplesCount)) != 0 {
		return ErrCallFailed
	}
	return nil
}

// SendPcmAudio resamples 16-bit PCM audio from sampleRate to 8kHz, encodes, and sends over RTP.
func (ua *UserAgent) SendPcmAudio(callID string, pcmSamples []int16, sampleRate uint32) error {
	cCallID := C.CString(callID)
	defer C.free(unsafe.Pointer(cCallID))

	var ptr *C.int16_t
	if len(pcmSamples) > 0 {
		ptr = (*C.int16_t)(unsafe.Pointer(&pcmSamples[0]))
	}
	if C.sip_ua_send_pcm_audio(ua.ptr, cCallID, ptr, C.size_t(len(pcmSamples)), C.uint32_t(sampleRate)) != 0 {
		return ErrCallFailed
	}
	return nil
}

// SendDTMF sends an RFC 4733 DTMF digit.
func (ua *UserAgent) SendDTMF(callID string, digit byte, durationMs uint32) error {
	cCallID := C.CString(callID)
	defer C.free(unsafe.Pointer(cCallID))

	if C.sip_ua_send_dtmf(ua.ptr, cCallID, C.char(digit), C.uint32_t(durationMs)) != 0 {
		return ErrCallFailed
	}
	return nil
}

// SendOptions sends a SIP OPTIONS keepalive/ping request.
func (ua *UserAgent) SendOptions(targetUri string) error {
	cUri := C.CString(targetUri)
	defer C.free(unsafe.Pointer(cUri))

	if C.sip_ua_send_options(ua.ptr, cUri) != 0 {
		return ErrCallFailed
	}
	return nil
}

// SetPublicIP explicitly sets the public IP advertised in SDP, Via, and Contact headers.
func (ua *UserAgent) SetPublicIP(ip string) error {
	cIP := C.CString(ip)
	defer C.free(unsafe.Pointer(cIP))

	if C.sip_ua_set_public_ip(ua.ptr, cIP) != 0 {
		return ErrCallFailed
	}
	return nil
}

// PollEvent returns the next event as a JSON string, or empty string if none is ready.
func (ua *UserAgent) PollEvent() string {
	cJSON := C.sip_ua_poll_event(ua.ptr)
	if cJSON == nil {
		return ""
	}
	defer C.sip_string_free(cJSON)
	return C.GoString(cJSON)
}

// Engine represents a multi-IP SIP registrar & proxy router (zero global singletons).
type Engine struct {
	ptr *C.SipEngineHandle
}

// NewEngine creates a new isolated SipEngine instance.
func NewEngine() (*Engine, error) {
	ptr := C.sip_engine_new()
	if ptr == nil {
		return nil, ErrFailedToBind
	}
	return &Engine{ptr: ptr}, nil
}

// Close frees the internal engine handle resources.
func (e *Engine) Close() {
	if e.ptr != nil {
		C.sip_engine_free(e.ptr)
		e.ptr = nil
	}
}

// AddUdpListener binds an additional UDP SIP listener and returns its bound address.
func (e *Engine) AddUdpListener(bindAddr string) (string, error) {
	cAddr := C.CString(bindAddr)
	defer C.free(unsafe.Pointer(cAddr))

	cBound := C.sip_engine_add_udp_listener(e.ptr, cAddr)
	if cBound == nil {
		return "", ErrFailedToBind
	}
	defer C.sip_string_free(cBound)
	return C.GoString(cBound), nil
}

// RegisterLocation registers an AoR -> contact address mapping.
func (e *Engine) RegisterLocation(aor, contactAddr string) error {
	cAor := C.CString(aor)
	defer C.free(unsafe.Pointer(cAor))
	cContact := C.CString(contactAddr)
	defer C.free(unsafe.Pointer(cContact))

	if C.sip_engine_register_location(e.ptr, cAor, cContact) != 0 {
		return ErrCallFailed
	}
	return nil
}

// LookupLocation returns the registered contact address for an AoR, or "" if not found.
func (e *Engine) LookupLocation(aor string) string {
	cAor := C.CString(aor)
	defer C.free(unsafe.Pointer(cAor))

	cFound := C.sip_engine_lookup_location(e.ptr, cAor)
	if cFound == nil {
		return ""
	}
	defer C.sip_string_free(cFound)
	return C.GoString(cFound)
}
