package sip

/*
#cgo CFLAGS: -I${SRCDIR}/../sip-ffi
#cgo LDFLAGS: -L${SRCDIR}/../target/debug -lsip_ffi -lpthread -ldl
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
	ErrCallFailed   = errors.New("failed to initiate outgoing call")
)

// UserAgent represents an active SIP call agent.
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
