// ---------------------------------------------------------------------------
// rtp/packet.rs — RFC 3550 RTP Packet structure & parsing
// ---------------------------------------------------------------------------

use crate::error::ParseError;

/// An RTP Packet (RFC 3550 §5.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RtpPacket {
    pub version: u8,
    pub padding: bool,
    pub extension: bool,
    pub csrc_count: u8,
    pub marker: bool,
    pub payload_type: u8,
    pub sequence_number: u16,
    pub timestamp: u32,
    pub ssrc: u32,
    pub csrc_list: Vec<u32>,
    pub payload: Vec<u8>,
}

impl RtpPacket {
    /// Parse raw UDP bytes into an `RtpPacket`.
    pub fn parse(bytes: &[u8]) -> Result<Self, ParseError> {
        if bytes.len() < 12 {
            return Err(ParseError::MalformedMessage("RTP packet too short (< 12 bytes)".into()));
        }

        let b0 = bytes[0];
        let version = (b0 >> 6) & 0x03;
        if version != 2 {
            return Err(ParseError::MalformedMessage(format!("Invalid RTP version {}", version)));
        }

        let padding = (b0 & 0x20) != 0;
        let extension = (b0 & 0x10) != 0;
        let csrc_count = b0 & 0x0F;

        let b1 = bytes[1];
        let marker = (b1 & 0x80) != 0;
        let payload_type = b1 & 0x7F;

        let sequence_number = u16::from_be_bytes([bytes[2], bytes[3]]);
        let timestamp = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        let ssrc = u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);

        let mut offset = 12;
        let mut csrc_list = Vec::with_capacity(csrc_count as usize);

        for _ in 0..csrc_count {
            if offset + 4 > bytes.len() {
                return Err(ParseError::MalformedMessage("Truncated CSRC list".into()));
            }
            let csrc = u32::from_be_bytes([bytes[offset], bytes[offset + 1], bytes[offset + 2], bytes[offset + 3]]);
            csrc_list.push(csrc);
            offset += 4;
        }

        if extension {
            if offset + 4 > bytes.len() {
                return Err(ParseError::MalformedMessage("Truncated RTP extension header".into()));
            }
            let ext_len = u16::from_be_bytes([bytes[offset + 2], bytes[offset + 3]]) as usize;
            offset += 4 + (ext_len * 4);
        }

        if offset > bytes.len() {
            return Err(ParseError::MalformedMessage("Truncated RTP payload".into()));
        }

        let payload_end = if padding && !bytes.is_empty() {
            let pad_len = bytes[bytes.len() - 1] as usize;
            if bytes.len() >= offset + pad_len {
                bytes.len() - pad_len
            } else {
                bytes.len()
            }
        } else {
            bytes.len()
        };

        let payload = bytes[offset..payload_end].to_vec();

        Ok(RtpPacket {
            version,
            padding,
            extension,
            csrc_count,
            marker,
            payload_type,
            sequence_number,
            timestamp,
            ssrc,
            csrc_list,
            payload,
        })
    }

    /// Serialize an `RtpPacket` into raw network wire bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(12 + self.csrc_list.len() * 4 + self.payload.len());

        let b0 = ((self.version & 0x03) << 6)
            | (if self.padding { 0x20 } else { 0 })
            | (if self.extension { 0x10 } else { 0 })
            | (self.csrc_count & 0x0F);

        let b1 = (if self.marker { 0x80 } else { 0 }) | (self.payload_type & 0x7F);

        bytes.push(b0);
        bytes.push(b1);
        bytes.extend_from_slice(&self.sequence_number.to_be_bytes());
        bytes.extend_from_slice(&self.timestamp.to_be_bytes());
        bytes.extend_from_slice(&self.ssrc.to_be_bytes());

        for csrc in &self.csrc_list {
            bytes.extend_from_slice(&csrc.to_be_bytes());
        }

        bytes.extend_from_slice(&self.payload);
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rtp_packet_roundtrip() {
        let packet = RtpPacket {
            version: 2,
            padding: false,
            extension: false,
            csrc_count: 0,
            marker: true,
            payload_type: 0, // PCMU
            sequence_number: 1001,
            timestamp: 16000,
            ssrc: 0x12345678,
            csrc_list: vec![],
            payload: vec![0x80, 0x81, 0x82, 0x83],
        };

        let raw = packet.to_bytes();
        let parsed = RtpPacket::parse(&raw).unwrap();

        assert_eq!(parsed.version, 2);
        assert!(parsed.marker);
        assert_eq!(parsed.payload_type, 0);
        assert_eq!(parsed.sequence_number, 1001);
        assert_eq!(parsed.timestamp, 16000);
        assert_eq!(parsed.ssrc, 0x12345678);
        assert_eq!(parsed.payload, vec![0x80, 0x81, 0x82, 0x83]);
    }
}
