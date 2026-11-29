use criterion::{black_box, criterion_group, criterion_main, Criterion};
use sip_core::parser::{parse_request, parse_response};
use sip_core::sdp::parse_sdp;


const INVITE_REQ: &[u8] = b"INVITE sip:bob@biloxi.com SIP/2.0\r\n\
Via: SIP/2.0/UDP pc33.atlanta.com;branch=z9hG4bK776asdh9\r\n\
From: Alice <sip:alice@atlanta.com>;tag=1928301774\r\n\
To: Bob <sip:bob@biloxi.com>\r\n\
Call-ID: a84b4c76e66710@pc33.atlanta.com\r\n\
CSeq: 314159 INVITE\r\n\
Contact: <sip:alice@pc33.atlanta.com>\r\n\
Content-Type: application/sdp\r\n\
Content-Length: 142\r\n\r\n";

const RESPONSE_200: &[u8] = b"SIP/2.0 200 OK\r\n\
Via: SIP/2.0/UDP pc33.atlanta.com;branch=z9hG4bK776asdh9;received=192.0.2.1\r\n\
From: Alice <sip:alice@atlanta.com>;tag=1928301774\r\n\
To: Bob <sip:bob@biloxi.com>;tag=a6c85cf\r\n\
Call-ID: a84b4c76e66710@pc33.atlanta.com\r\n\
CSeq: 314159 INVITE\r\n\
Contact: <sip:bob@192.0.2.2:5060>\r\n\
Content-Length: 0\r\n\r\n";

const SDP_BODY: &[u8] = b"v=0\r\n\
o=alice 2890844526 2890844526 IN IP4 192.0.2.1\r\n\
s=Talk\r\n\
c=IN IP4 192.0.2.1\r\n\
t=0 0\r\n\
m=audio 49170 RTP/AVP 0 111\r\n\
a=rtpmap:0 PCMU/8000\r\n\
a=rtpmap:111 opus/48000/2\r\n";

fn bench_sip_request_parser(c: &mut Criterion) {
    c.bench_function("parse_invite_request", |b| {
        b.iter(|| parse_request(black_box(INVITE_REQ)).unwrap())
    });
}

fn bench_sip_response_parser(c: &mut Criterion) {
    c.bench_function("parse_200_ok_response", |b| {
        b.iter(|| parse_response(black_box(RESPONSE_200)).unwrap())
    });
}

fn bench_sdp_parser(c: &mut Criterion) {
    c.bench_function("parse_sdp_body", |b| {
        b.iter(|| parse_sdp(black_box(SDP_BODY)).unwrap())
    });
}

criterion_group!(
    benches,
    bench_sip_request_parser,
    bench_sip_response_parser,
    bench_sdp_parser
);
criterion_main!(benches);
