// ---------------------------------------------------------------------------
// sdp/types.rs — SDP data structures (RFC 4566)
// ---------------------------------------------------------------------------

/// A complete parsed SDP session description.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionDescription {
    /// Protocol version (always 0).
    pub version: u32,
    /// Origin: who created this session.
    pub origin: Origin,
    /// Session name (often "-" for anonymous).
    pub session_name: String,
    /// Session-level connection data (IP address for media).
    /// Can be overridden at the media level.
    pub connection: Option<ConnectionData>,
    /// Timing (start/stop). Usually "0 0" for permanent sessions.
    pub timing: Timing,
    /// Session-level attributes.
    pub attributes: Vec<Attribute>,
    /// Media descriptions (one per "m=" line).
    pub media_descriptions: Vec<MediaDescription>,
}

/// Origin line: `o=<username> <sess-id> <sess-version> <nettype> <addrtype> <addr>`
#[derive(Debug, Clone, PartialEq)]
pub struct Origin {
    pub username: String,
    pub session_id: String,
    pub session_version: String,
    pub net_type: String,
    pub addr_type: String,
    pub address: String,
}

/// Connection data: `c=<nettype> <addrtype> <address>`
#[derive(Debug, Clone, PartialEq)]
pub struct ConnectionData {
    pub net_type: String,
    pub addr_type: String,
    pub address: String,
}

/// Timing: `t=<start-time> <stop-time>`
#[derive(Debug, Clone, PartialEq)]
pub struct Timing {
    pub start: u64,
    pub stop: u64,
}

/// A single media description block (starts with "m=" line).
#[derive(Debug, Clone, PartialEq)]
pub struct MediaDescription {
    /// Media type: "audio", "video", "application", etc.
    pub media_type: String,
    /// Port number for receiving media.
    pub port: u16,
    /// Number of ports (optional, default 1).
    pub num_ports: Option<u16>,
    /// Transport protocol: "RTP/AVP", "RTP/SAVP", "UDP", etc.
    pub protocol: String,
    /// Payload type numbers (reference codecs via rtpmap attributes).
    pub formats: Vec<u16>,
    /// Media-level connection data (overrides session-level).
    pub connection: Option<ConnectionData>,
    /// Media-level attributes.
    pub attributes: Vec<Attribute>,
}

/// An SDP attribute (`a=` line).
///
/// Two forms:
///   - Property: `a=sendrecv` (flag, no value)
///   - Value: `a=rtpmap:0 PCMU/8000` (key:value)
#[derive(Debug, Clone, PartialEq)]
pub enum Attribute {
    /// A property attribute (flag). Example: `a=sendrecv`
    Property(String),
    /// A key-value attribute. Example: `a=rtpmap:0 PCMU/8000`
    Value { key: String, value: String },
}

/// A parsed rtpmap entry: payload_type → codec info.
///
/// Example: `a=rtpmap:0 PCMU/8000` → RtpMap { payload_type: 0, encoding: "PCMU", clock_rate: 8000 }
#[derive(Debug, Clone, PartialEq)]
pub struct RtpMap {
    pub payload_type: u16,
    pub encoding: String,
    pub clock_rate: u32,
    pub parameters: Option<String>,
}

impl MediaDescription {
    /// Extract all rtpmap attributes from this media description.
    pub fn rtpmaps(&self) -> Vec<RtpMap> {
        self.attributes
            .iter()
            .filter_map(|a| match a {
                Attribute::Value { key, value } if key == "rtpmap" => {
                    parse_rtpmap_value(value)
                }
                _ => None,
            })
            .collect()
    }

    /// Check if this media description has a specific direction attribute.
    pub fn direction(&self) -> MediaDirection {
        for attr in &self.attributes {
            match attr {
                Attribute::Property(p) => match p.as_str() {
                    "sendrecv" => return MediaDirection::SendRecv,
                    "sendonly" => return MediaDirection::SendOnly,
                    "recvonly" => return MediaDirection::RecvOnly,
                    "inactive" => return MediaDirection::Inactive,
                    _ => {}
                },
                _ => {}
            }
        }
        MediaDirection::SendRecv // default per RFC 3264
    }

    /// Get the effective connection address (media-level overrides session-level).
    pub fn effective_address<'a>(&'a self, session: &'a SessionDescription) -> Option<&'a str> {
        self.connection
            .as_ref()
            .or(session.connection.as_ref())
            .map(|c| c.address.as_str())
    }
}

/// Media direction (RFC 3264).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaDirection {
    SendRecv,
    SendOnly,
    RecvOnly,
    Inactive,
}

/// Parse an rtpmap value string like "0 PCMU/8000" or "96 opus/48000/2".
fn parse_rtpmap_value(value: &str) -> Option<RtpMap> {
    let (pt_str, rest) = value.split_once(' ')?;
    let payload_type: u16 = pt_str.trim().parse().ok()?;

    let parts: Vec<&str> = rest.split('/').collect();
    if parts.is_empty() {
        return None;
    }

    let encoding = parts[0].to_string();
    let clock_rate: u32 = parts.get(1)?.parse().ok()?;
    let parameters = parts.get(2).map(|s| s.to_string());

    Some(RtpMap {
        payload_type,
        encoding,
        clock_rate,
        parameters,
    })
}

impl SessionDescription {
    /// Serialize this SDP back to the wire format.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut s = String::new();

        // v= (version)
        s.push_str(&format!("v={}\r\n", self.version));

        // o= (origin)
        s.push_str(&format!(
            "o={} {} {} {} {} {}\r\n",
            self.origin.username,
            self.origin.session_id,
            self.origin.session_version,
            self.origin.net_type,
            self.origin.addr_type,
            self.origin.address,
        ));

        // s= (session name)
        s.push_str(&format!("s={}\r\n", self.session_name));

        // c= (connection, session-level)
        if let Some(ref c) = self.connection {
            s.push_str(&format!("c={} {} {}\r\n", c.net_type, c.addr_type, c.address));
        }

        // t= (timing)
        s.push_str(&format!("t={} {}\r\n", self.timing.start, self.timing.stop));

        // Session-level attributes
        for attr in &self.attributes {
            match attr {
                Attribute::Property(p) => s.push_str(&format!("a={}\r\n", p)),
                Attribute::Value { key, value } => {
                    s.push_str(&format!("a={}:{}\r\n", key, value))
                }
            }
        }

        // Media descriptions
        for md in &self.media_descriptions {
            let formats: Vec<String> = md.formats.iter().map(|f| f.to_string()).collect();
            s.push_str(&format!(
                "m={} {} {} {}\r\n",
                md.media_type,
                md.port,
                md.protocol,
                formats.join(" "),
            ));

            if let Some(ref c) = md.connection {
                s.push_str(&format!("c={} {} {}\r\n", c.net_type, c.addr_type, c.address));
            }

            for attr in &md.attributes {
                match attr {
                    Attribute::Property(p) => s.push_str(&format!("a={}\r\n", p)),
                    Attribute::Value { key, value } => {
                        s.push_str(&format!("a={}:{}\r\n", key, value))
                    }
                }
            }
        }

        s.into_bytes()
    }
}
