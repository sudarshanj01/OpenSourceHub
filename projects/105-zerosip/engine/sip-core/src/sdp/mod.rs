// ---------------------------------------------------------------------------
// sdp/ — Session Description Protocol (RFC 4566)
// ---------------------------------------------------------------------------
//
// SDP is the format used inside SIP message bodies to describe media sessions.
// When you see `Content-Type: application/sdp` in a SIP message, the body is SDP.
//
// An SDP document describes:
//   - WHO is offering/answering (origin line)
//   - WHAT media streams are proposed (audio, video, etc.)
//   - WHERE to send media (IP address + port)
//   - HOW to encode media (codec list: PCMU, Opus, etc.)
//
// SDP is line-oriented text with single-character field types:
//   v=0                          (version, always 0)
//   o=alice 123 456 IN IP4 x.x   (origin)
//   s=-                          (session name)
//   c=IN IP4 192.168.1.1         (connection address)
//   t=0 0                        (timing)
//   m=audio 49170 RTP/AVP 0 8    (media line: type, port, proto, payload types)
//   a=rtpmap:0 PCMU/8000         (attribute: maps payload type 0 → PCMU codec)

pub mod types;
pub mod parser;

pub use types::*;
pub use parser::parse_sdp;
