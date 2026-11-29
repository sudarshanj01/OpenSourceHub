#!/usr/bin/env python3
# pyrefly: ignore [missing-import]
import sip_python

def test_sip_parser():
    print("--- Testing SIP Request Parser in Python ---")
    invite_raw = (
        b"INVITE sip:bob@biloxi.com SIP/2.0\r\n"
        b"Via: SIP/2.0/UDP pc33.atlanta.com;branch=z9hG4bK776\r\n"
        b"From: Alice <sip:alice@atlanta.com>;tag=1928301774\r\n"
        b"To: Bob <sip:bob@biloxi.com>\r\n"
        b"Call-ID: a84b4c76e66710@pc33.atlanta.com\r\n"
        b"CSeq: 314159 INVITE\r\n"
        b"Contact: <sip:alice@pc33.atlanta.com>\r\n"
        b"Content-Length: 0\r\n\r\n"
    )

    req = sip_python.parse_request(invite_raw)
    print("Parsed Request:", req)
    print("Method:", req.method)
    print("URI:", req.uri)
    print("Call-ID:", req.call_id)
    assert req.method == "INVITE"
    assert req.call_id == "a84b4c76e66710@pc33.atlanta.com"

    print("\n--- Testing SIP Response Parser in Python ---")
    ok_raw = (
        b"SIP/2.0 200 OK\r\n"
        b"Via: SIP/2.0/UDP pc33.atlanta.com;branch=z9hG4bK776\r\n"
        b"From: Alice <sip:alice@atlanta.com>;tag=1928301774\r\n"
        b"To: Bob <sip:bob@biloxi.com>;tag=a6c85cf\r\n"
        b"Call-ID: a84b4c76e66710@pc33.atlanta.com\r\n"
        b"CSeq: 314159 INVITE\r\n"
        b"Content-Length: 0\r\n\r\n"
    )

    resp = sip_python.parse_response(ok_raw)
    print("Parsed Response:", resp)
    print("Status Code:", resp.status_code)
    print("Reason:", resp.reason_phrase)
    assert resp.status_code == 200
    assert resp.is_success()

    print("\n--- Testing SDP Parser in Python ---")
    sdp_raw = (
        b"v=0\r\n"
        b"o=alice 2890844526 2890844526 IN IP4 192.0.2.1\r\n"
        b"s=AI Voice Call\r\n"
        b"c=IN IP4 192.0.2.1\r\n"
        b"t=0 0\r\n"
        b"m=audio 49170 RTP/AVP 0 111\r\n"
        b"a=rtpmap:0 PCMU/8000\r\n"
        b"a=rtpmap:111 opus/48000/2\r\n"
    )

    sdp = sip_python.parse_sdp(sdp_raw)
    print("Parsed SDP:", sdp)
    print("Codecs:", sdp.codecs)
    print("Media IP Address:", sdp.address)
    print("Direction:", sdp.direction)
    assert "PCMU" in sdp.codecs

    print("\n--- Testing UserAgent Engine in Python ---")
    ua = sip_python.UserAgent("127.0.0.1:0")
    print("UserAgent local address:", ua.local_addr)
    call_key = ua.make_call("sip:bob@127.0.0.1:5060", sdp_raw)
    print("Placed Call Transaction Key:", call_key)
    print("\n✅ All Python integration tests PASSED!")

if __name__ == "__main__":
    test_sip_parser()
