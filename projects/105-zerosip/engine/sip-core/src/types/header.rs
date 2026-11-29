// ---------------------------------------------------------------------------
// SIP Header types (RFC 3261 §20)
// ---------------------------------------------------------------------------
//
// SIP headers carry metadata about the message — who sent it, where to route it,
// the transaction ID, etc. Some headers have complex internal structure (Via,
// From, To) while others are simple values (Call-ID, Content-Length).
//
// We model each well-known header as a dedicated struct with proper typed fields,
// and provide a catch-all `Other` variant for headers we don't specifically parse.
//
// RUST CONCEPT — Enum with data:
//   `Header` is an enum where each variant wraps a different struct. This is
//   similar to a "sealed class hierarchy" in Kotlin or a "union type" in
//   TypeScript, but the compiler guarantees exhaustive matching.

use super::uri::SipUri;
use super::method::Method;

/// Transport protocol used in the Via header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Transport {
    Udp,
    Tcp,
    Tls,
    Sctp,
    /// For transports not in the core spec (e.g., WebSocket "WS", "WSS").
    Other(String),
}

impl Transport {
    pub fn from_str(s: &str) -> Self {
        match s.to_uppercase().as_str() {
            "UDP" => Transport::Udp,
            "TCP" => Transport::Tcp,
            "TLS" => Transport::Tls,
            "SCTP" => Transport::Sctp,
            _ => Transport::Other(s.to_string()),
        }
    }
}

impl std::fmt::Display for Transport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Transport::Udp => write!(f, "UDP"),
            Transport::Tcp => write!(f, "TCP"),
            Transport::Tls => write!(f, "TLS"),
            Transport::Sctp => write!(f, "SCTP"),
            Transport::Other(s) => write!(f, "{}", s),
        }
    }
}

/// Via header (RFC 3261 §20.42) — records the route a request has taken.
///
/// Example: `Via: SIP/2.0/UDP 10.0.0.1:5060;branch=z9hG4bK776asdhds`
///
/// Each proxy that forwards a request adds its own Via header. The response
/// follows the Via headers back in reverse order — this is how SIP routes
/// responses without needing a separate routing table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViaHeader {
    /// The protocol version (always "SIP/2.0" in practice).
    pub protocol: String,
    /// Transport: UDP, TCP, TLS, etc.
    pub transport: Transport,
    /// The host (IP or hostname) of the sending entity.
    pub host: String,
    /// The port of the sending entity.
    pub port: Option<u16>,
    /// The branch parameter — a unique transaction identifier.
    /// RFC 3261 mandates that it starts with "z9hG4bK" (a magic cookie).
    pub branch: Option<String>,
    /// Other Via parameters (rport, received, maddr, ttl, etc.).
    pub parameters: Vec<(String, Option<String>)>,
}

/// Represents a name-addr: a display name + SIP URI + parameters.
/// Used by From, To, and Contact headers.
///
/// Example: `"Alice" <sip:alice@atlanta.com>;tag=1928301774`
///           ^^^^^^^ ^^^^^^^^^^^^^^^^^^^^^^^^ ^^^^^^^^^^^^^^^
///           display   URI                     header params (tag)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameAddr {
    /// Optional display name (e.g., "Alice"). Can be a quoted string or bare tokens.
    pub display_name: Option<String>,
    /// The SIP URI.
    pub uri: SipUri,
    /// The tag parameter — identifies a specific dialog participant.
    /// Present in From (always for requests) and To (added by the responder).
    pub tag: Option<String>,
    /// Other header-level parameters (not URI parameters).
    pub parameters: Vec<(String, Option<String>)>,
}

/// CSeq header (RFC 3261 §20.16) — Command Sequence.
///
/// Example: `CSeq: 314159 INVITE`
///
/// Pairs a sequence number with a method. The sequence number is incremented
/// for each new request within a dialog (except ACK/CANCEL which reuse the
/// INVITE's CSeq number).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CSeqHeader {
    /// Monotonically increasing sequence number.
    pub sequence: u32,
    /// The method this sequence number applies to.
    pub method: Method,
}

/// Contact header value — either a wildcard `*` or one or more addresses.
///
/// `Contact: *` is used in REGISTER to de-register all bindings.
/// Otherwise it's one or more name-addr values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContactValue {
    /// Wildcard contact (`Contact: *`) — used to de-register all bindings.
    Star,
    /// One or more contact addresses.
    Addresses(Vec<NameAddr>),
}

/// A single parsed SIP header.
///
/// We enumerate the headers we specifically parse (Phase 1 scope), and provide
/// an `Other` variant as a catch-all for everything else. This means the parser
/// never fails on an unknown header — it just stores it generically.
///
/// RUST CONCEPT — Exhaustive matching:
///   When you `match` on this enum, the compiler will warn if you don't handle
///   every variant. This prevents the classic bug of "I added a new header type
///   but forgot to update the serializer."
#[derive(Debug, Clone, PartialEq)]
pub enum Header {
    /// Via: records the request's route through proxies (§20.42)
    Via(ViaHeader),
    /// From: identifies the logical sender of the request (§20.20)
    From(NameAddr),
    /// To: identifies the logical recipient of the request (§20.39)
    To(NameAddr),
    /// Call-ID: globally unique identifier for this call/dialog (§20.8)
    CallId(String),
    /// CSeq: command sequence number + method (§20.16)
    CSeq(CSeqHeader),
    /// Contact: where to send future requests within this dialog (§20.10)
    Contact(ContactValue),
    /// Content-Length: byte count of the message body (§20.14)
    ContentLength(u32),
    /// Content-Type: media type of the message body, e.g., "application/sdp" (§20.15)
    ContentType(String),
    /// Max-Forwards: hop count limit, decremented by each proxy (§20.22)
    MaxForwards(u32),
    /// WWW-Authenticate: authentication challenge (§20.44)
    WwwAuthenticate(String),
    /// Authorization: credentials for authentication (§20.7)
    Authorization(String),
    /// Any header we don't specifically parse. Stored as raw name + value strings.
    Other {
        name: String,
        value: String,
    },
}
