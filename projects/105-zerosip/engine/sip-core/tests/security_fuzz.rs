// Fuzz-style malformed-input regression tests: untrusted network bytes must never panic.

use sip_core::parser::{parse_request, parse_response};
use sip_core::rtp::packet::RtpPacket;
use sip_core::rtp::srtp::SrtpContext;
use sip_core::sdp::parse_sdp;
use sip_core::transport::ice::IceCandidate;
use sip_core::transport::stun::parse_binding_response;
use sip_core::transport::turn::parse_allocate_response;

fn hostile_inputs() -> Vec<Vec<u8>> {
    vec![
        vec![],
        vec![0x00; 1],
        vec![0x00; 256],
        vec![0xFF; 512],
        b"\r\n\r\n\r\n".to_vec(),
        b"INVITE sip:a@b SIP/2.0\r\nContent-Length: 999999999\r\n\r\n".to_vec(),
        b"INVITE sip:a@b SIP/2.0\r\nVia: SIP/2.0/UDP 1.2.3.4\r\n\r\n".to_vec(),
        b"SIP/2.0 999 \xFF\xFE\r\nContent-Length: -5\r\n\r\n".to_vec(),
        b"INVITE sip:\x00evil@host SIP/2.0\r\nFrom: \"\r\n\r\n".to_vec(),
        b"v=0\r\no=- 1 1 IN IP4\r\nm=audio abc RTP/AVP 0 99999\r\na=crypto:bad".to_vec(),
        b"a=candidate:1 2".to_vec(),
    ]
}

#[test]
fn test_parsers_never_panic_on_hostile_bytes() {
    let tx_id = [1u8; 12];
    let mut srtp = SrtpContext::generate();

    for input in hostile_inputs() {
        let _ = parse_request(&input);
        let _ = parse_response(&input);
        let _ = parse_sdp(&input);
        let _ = RtpPacket::parse(&input);
        let _ = srtp.unprotect_rtp(&input);
        let _ = parse_binding_response(&input, &tx_id);
        let _ = parse_allocate_response(&input, &tx_id);
        if let Ok(s) = std::str::from_utf8(&input) {
            let _ = IceCandidate::from_sdp_value(s);
            let _ = SrtpContext::from_sdes_attribute(s);
        }
    }
}
