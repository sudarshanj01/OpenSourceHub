// ---------------------------------------------------------------------------
// sdp/parser.rs — SDP parser (RFC 4566)
// ---------------------------------------------------------------------------
//
// SDP is much simpler than SIP — it's strictly line-oriented:
//   <type>=<value>\r\n
// where <type> is a single lowercase letter.
//
// We use a hand-written parser here (not nom) because SDP's format is too
// simple to justify combinator overhead. Just split lines and match on the
// first character.

use crate::error::ParseError;
use super::types::*;

/// Parse an SDP body from raw bytes.
///
/// # Example
/// ```
/// use sip_core::sdp::parse_sdp;
///
/// let sdp = b"v=0\r\n\
///     o=alice 123 456 IN IP4 192.168.1.1\r\n\
///     s=-\r\n\
///     c=IN IP4 192.168.1.1\r\n\
///     t=0 0\r\n\
///     m=audio 49170 RTP/AVP 0 8\r\n\
///     a=rtpmap:0 PCMU/8000\r\n\
///     a=rtpmap:8 PCMA/8000\r\n";
///
/// let session = parse_sdp(sdp).unwrap();
/// assert_eq!(session.media_descriptions.len(), 1);
/// assert_eq!(session.media_descriptions[0].port, 49170);
/// ```
pub fn parse_sdp(input: &[u8]) -> Result<SessionDescription, ParseError> {
    let text = std::str::from_utf8(input)
        .map_err(|_| ParseError::MalformedMessage("SDP is not valid UTF-8".into()))?;

    let lines: Vec<&str> = text
        .lines()
        .map(|l| l.trim_end_matches('\r').trim())
        .filter(|l| !l.is_empty())
        .collect();

    let mut version = None;
    let mut origin = None;
    let mut session_name = None;
    let mut connection = None;
    let mut timing = None;
    let mut session_attrs: Vec<Attribute> = Vec::new();
    let mut media_descriptions: Vec<MediaDescription> = Vec::new();

    // Track whether we're in a media section
    let mut current_media: Option<MediaDescription> = None;

    for line in &lines {
        if line.len() < 2 || line.as_bytes()[1] != b'=' {
            continue; // skip malformed lines
        }
        let field_type = line.as_bytes()[0];
        let value = &line[2..];

        match field_type {
            b'v' => {
                version = Some(value.parse::<u32>().unwrap_or(0));
            }
            b'o' => {
                origin = Some(parse_origin(value)?);
            }
            b's' => {
                session_name = Some(value.to_string());
            }
            b'c' => {
                let conn = parse_connection(value)?;
                if let Some(ref mut media) = current_media {
                    media.connection = Some(conn);
                } else {
                    connection = Some(conn);
                }
            }
            b't' => {
                timing = Some(parse_timing(value)?);
            }
            b'm' => {
                // New media section — save the previous one
                if let Some(media) = current_media.take() {
                    media_descriptions.push(media);
                }
                current_media = Some(parse_media_line(value)?);
            }
            b'a' => {
                let attr = parse_attribute(value);
                if let Some(ref mut media) = current_media {
                    media.attributes.push(attr);
                } else {
                    session_attrs.push(attr);
                }
            }
            _ => {
                // Ignore unknown field types (b=, z=, k=, etc.)
            }
        }
    }

    // Don't forget the last media section
    if let Some(media) = current_media.take() {
        media_descriptions.push(media);
    }

    Ok(SessionDescription {
        version: version.unwrap_or(0),
        origin: origin.ok_or_else(|| {
            ParseError::MalformedMessage("SDP missing origin (o=) line".into())
        })?,
        session_name: session_name.unwrap_or_else(|| "-".to_string()),
        connection,
        timing: timing.ok_or_else(|| {
            ParseError::MalformedMessage("SDP missing timing (t=) line".into())
        })?,
        attributes: session_attrs,
        media_descriptions,
    })
}

/// Parse origin: `alice 123 456 IN IP4 192.168.1.1`
fn parse_origin(value: &str) -> Result<Origin, ParseError> {
    let parts: Vec<&str> = value.splitn(6, ' ').collect();
    if parts.len() < 6 {
        return Err(ParseError::MalformedMessage(format!(
            "SDP origin has {} fields, expected 6: '{}'", parts.len(), value
        )));
    }
    Ok(Origin {
        username: parts[0].to_string(),
        session_id: parts[1].to_string(),
        session_version: parts[2].to_string(),
        net_type: parts[3].to_string(),
        addr_type: parts[4].to_string(),
        address: parts[5].to_string(),
    })
}

/// Parse connection: `IN IP4 192.168.1.1`
fn parse_connection(value: &str) -> Result<ConnectionData, ParseError> {
    let parts: Vec<&str> = value.splitn(3, ' ').collect();
    if parts.len() < 3 {
        return Err(ParseError::MalformedMessage(format!(
            "SDP connection has {} fields, expected 3", parts.len()
        )));
    }
    Ok(ConnectionData {
        net_type: parts[0].to_string(),
        addr_type: parts[1].to_string(),
        address: parts[2].to_string(),
    })
}

/// Parse timing: `0 0`
fn parse_timing(value: &str) -> Result<Timing, ParseError> {
    let parts: Vec<&str> = value.split(' ').collect();
    if parts.len() < 2 {
        return Err(ParseError::MalformedMessage("SDP timing needs 2 values".into()));
    }
    Ok(Timing {
        start: parts[0].parse().unwrap_or(0),
        stop: parts[1].parse().unwrap_or(0),
    })
}

/// Parse media line: `audio 49170 RTP/AVP 0 8 101`
fn parse_media_line(value: &str) -> Result<MediaDescription, ParseError> {
    let parts: Vec<&str> = value.split_whitespace().collect();
    if parts.len() < 4 {
        return Err(ParseError::MalformedMessage(format!(
            "SDP media line needs at least 4 fields: '{}'", value
        )));
    }

    let media_type = parts[0].to_string();

    // Port can be "49170" or "49170/2" (port/num_ports)
    let (port, num_ports) = if let Some((p, n)) = parts[1].split_once('/') {
        (
            p.parse().unwrap_or(0),
            Some(n.parse().unwrap_or(1)),
        )
    } else {
        (parts[1].parse().unwrap_or(0), None)
    };

    let protocol = parts[2].to_string();
    let formats: Vec<u16> = parts[3..]
        .iter()
        .filter_map(|s| s.parse().ok())
        .collect();

    Ok(MediaDescription {
        media_type,
        port,
        num_ports,
        protocol,
        formats,
        connection: None,
        attributes: Vec::new(),
    })
}

/// Parse attribute: `rtpmap:0 PCMU/8000` → Value, `sendrecv` → Property
fn parse_attribute(value: &str) -> Attribute {
    if let Some((key, val)) = value.split_once(':') {
        Attribute::Value {
            key: key.to_string(),
            value: val.to_string(),
        }
    } else {
        Attribute::Property(value.to_string())
    }
}

// ===========================================================================
// Tests
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;

    const BASIC_SDP: &[u8] = b"v=0\r\n\
o=alice 2890844526 2890844526 IN IP4 192.168.1.100\r\n\
s=-\r\n\
c=IN IP4 192.168.1.100\r\n\
t=0 0\r\n\
m=audio 49170 RTP/AVP 0 8 101\r\n\
a=rtpmap:0 PCMU/8000\r\n\
a=rtpmap:8 PCMA/8000\r\n\
a=rtpmap:101 telephone-event/8000\r\n\
a=sendrecv\r\n";

    #[test]
    fn test_parse_basic_sdp() {
        let sdp = parse_sdp(BASIC_SDP).unwrap();
        assert_eq!(sdp.version, 0);
        assert_eq!(sdp.origin.username, "alice");
        assert_eq!(sdp.origin.address, "192.168.1.100");
        assert_eq!(sdp.session_name, "-");
        assert_eq!(sdp.connection.as_ref().unwrap().address, "192.168.1.100");
        assert_eq!(sdp.timing.start, 0);
        assert_eq!(sdp.timing.stop, 0);
        assert_eq!(sdp.media_descriptions.len(), 1);
    }

    #[test]
    fn test_parse_media_description() {
        let sdp = parse_sdp(BASIC_SDP).unwrap();
        let audio = &sdp.media_descriptions[0];
        assert_eq!(audio.media_type, "audio");
        assert_eq!(audio.port, 49170);
        assert_eq!(audio.protocol, "RTP/AVP");
        assert_eq!(audio.formats, vec![0, 8, 101]);
    }

    #[test]
    fn test_rtpmap_extraction() {
        let sdp = parse_sdp(BASIC_SDP).unwrap();
        let audio = &sdp.media_descriptions[0];
        let rtpmaps = audio.rtpmaps();
        assert_eq!(rtpmaps.len(), 3);
        assert_eq!(rtpmaps[0].encoding, "PCMU");
        assert_eq!(rtpmaps[0].clock_rate, 8000);
        assert_eq!(rtpmaps[0].payload_type, 0);
        assert_eq!(rtpmaps[1].encoding, "PCMA");
        assert_eq!(rtpmaps[2].encoding, "telephone-event");
    }

    #[test]
    fn test_media_direction() {
        let sdp = parse_sdp(BASIC_SDP).unwrap();
        assert_eq!(sdp.media_descriptions[0].direction(), MediaDirection::SendRecv);

        // Test sendonly
        let sendonly_sdp = b"v=0\r\n\
o=- 1 1 IN IP4 0.0.0.0\r\n\
s=-\r\n\
t=0 0\r\n\
m=audio 0 RTP/AVP 0\r\n\
a=sendonly\r\n";
        let sdp2 = parse_sdp(sendonly_sdp).unwrap();
        assert_eq!(sdp2.media_descriptions[0].direction(), MediaDirection::SendOnly);
    }

    #[test]
    fn test_effective_address() {
        let sdp = parse_sdp(BASIC_SDP).unwrap();
        let audio = &sdp.media_descriptions[0];
        // Should use session-level connection since media has none
        assert_eq!(audio.effective_address(&sdp), Some("192.168.1.100"));

        // Test with media-level override
        let override_sdp = b"v=0\r\n\
o=- 1 1 IN IP4 10.0.0.1\r\n\
s=-\r\n\
c=IN IP4 10.0.0.1\r\n\
t=0 0\r\n\
m=audio 8000 RTP/AVP 0\r\n\
c=IN IP4 192.168.1.50\r\n\
a=rtpmap:0 PCMU/8000\r\n";
        let sdp2 = parse_sdp(override_sdp).unwrap();
        assert_eq!(
            sdp2.media_descriptions[0].effective_address(&sdp2),
            Some("192.168.1.50")
        );
    }

    #[test]
    fn test_multiple_media_descriptions() {
        let sdp_bytes = b"v=0\r\n\
o=bob 123 456 IN IP4 192.168.1.200\r\n\
s=Call\r\n\
c=IN IP4 192.168.1.200\r\n\
t=0 0\r\n\
m=audio 30000 RTP/AVP 0\r\n\
a=rtpmap:0 PCMU/8000\r\n\
m=video 30002 RTP/AVP 96\r\n\
a=rtpmap:96 H264/90000\r\n";
        let sdp = parse_sdp(sdp_bytes).unwrap();
        assert_eq!(sdp.media_descriptions.len(), 2);
        assert_eq!(sdp.media_descriptions[0].media_type, "audio");
        assert_eq!(sdp.media_descriptions[1].media_type, "video");
        assert_eq!(sdp.media_descriptions[1].formats, vec![96]);
    }

    #[test]
    fn test_roundtrip_serialization() {
        let sdp = parse_sdp(BASIC_SDP).unwrap();
        let serialized = sdp.to_bytes();
        let reparsed = parse_sdp(&serialized).unwrap();
        assert_eq!(sdp.origin, reparsed.origin);
        assert_eq!(sdp.connection, reparsed.connection);
        assert_eq!(sdp.media_descriptions.len(), reparsed.media_descriptions.len());
        assert_eq!(
            sdp.media_descriptions[0].formats,
            reparsed.media_descriptions[0].formats,
        );
    }

    #[test]
    fn test_sdp_missing_origin_fails() {
        let bad = b"v=0\r\ns=-\r\nt=0 0\r\n";
        let result = parse_sdp(bad);
        assert!(result.is_err());
    }

    #[test]
    fn test_sdp_with_opus_codec() {
        let sdp_bytes = b"v=0\r\n\
o=- 1 1 IN IP4 0.0.0.0\r\n\
s=-\r\n\
c=IN IP4 10.0.0.5\r\n\
t=0 0\r\n\
m=audio 5004 RTP/AVP 96 0\r\n\
a=rtpmap:96 opus/48000/2\r\n\
a=rtpmap:0 PCMU/8000\r\n\
a=fmtp:96 minptime=10;useinbandfec=1\r\n\
a=sendrecv\r\n";
        let sdp = parse_sdp(sdp_bytes).unwrap();
        let audio = &sdp.media_descriptions[0];
        let rtpmaps = audio.rtpmaps();
        let opus = rtpmaps.iter().find(|r| r.encoding == "opus").unwrap();
        assert_eq!(opus.payload_type, 96);
        assert_eq!(opus.clock_rate, 48000);
        assert_eq!(opus.parameters, Some("2".to_string()));
    }

    #[test]
    fn test_session_level_attributes() {
        let sdp_bytes = b"v=0\r\n\
o=- 1 1 IN IP4 0.0.0.0\r\n\
s=-\r\n\
t=0 0\r\n\
a=ice-lite\r\n\
a=group:BUNDLE audio\r\n\
m=audio 9 RTP/AVP 0\r\n";
        let sdp = parse_sdp(sdp_bytes).unwrap();
        assert_eq!(sdp.attributes.len(), 2);
        assert_eq!(sdp.attributes[0], Attribute::Property("ice-lite".to_string()));
        assert!(matches!(&sdp.attributes[1], Attribute::Value { key, .. } if key == "group"));
    }

    #[test]
    fn test_port_zero_hold() {
        // Port 0 means "hold" / reject the stream
        let sdp_bytes = b"v=0\r\n\
o=- 1 1 IN IP4 0.0.0.0\r\n\
s=-\r\n\
t=0 0\r\n\
m=audio 0 RTP/AVP 0\r\n\
a=inactive\r\n";
        let sdp = parse_sdp(sdp_bytes).unwrap();
        assert_eq!(sdp.media_descriptions[0].port, 0);
        assert_eq!(sdp.media_descriptions[0].direction(), MediaDirection::Inactive);
    }
}
