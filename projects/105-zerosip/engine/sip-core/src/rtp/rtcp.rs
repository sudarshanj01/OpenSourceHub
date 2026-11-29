// ---------------------------------------------------------------------------
// rtp/rtcp.rs — RFC 3550 RTCP (Real-Time Control Protocol) Receiver Reports
// ---------------------------------------------------------------------------

/// RTCP Receiver Report (RR) Packet structure (RFC 3550 §6.4.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RtcpReceiverReport {
    pub ssrc: u32,
    pub media_ssrc: u32,
    pub fraction_lost: u8,
    pub packets_lost: u32, // 24-bit integer
    pub highest_seq: u32,
    pub jitter: u32,
}

impl RtcpReceiverReport {
    /// Serialize RTCP Receiver Report packet into wire bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(32);
        // Header: Version=2, Padding=0, Count=1 (1 report block), Packet Type=201 (RR), Length=7 (32-bit words - 1)
        buf.push(0x81); // V=2, P=0, RC=1
        buf.push(201);  // PT = Receiver Report (201)
        buf.extend_from_slice(&(7u16.to_be_bytes())); // Length = 7 words (32 bytes)

        buf.extend_from_slice(&self.ssrc.to_be_bytes());
        buf.extend_from_slice(&self.media_ssrc.to_be_bytes());

        let lost_combined = ((self.fraction_lost as u32) << 24) | (self.packets_lost & 0x00FFFFFF);
        buf.extend_from_slice(&lost_combined.to_be_bytes());

        buf.extend_from_slice(&self.highest_seq.to_be_bytes());
        buf.extend_from_slice(&self.jitter.to_be_bytes());

        // LSR & DLSR (0 for default)
        buf.extend_from_slice(&[0u8; 8]);
        buf
    }

    /// Parse RTCP Receiver Report packet from bytes.
    pub fn parse(input: &[u8]) -> Option<Self> {
        if input.len() < 32 {
            return None;
        }

        let pt = input[1];
        if pt != 201 {
            return None; // Not a Receiver Report
        }

        let ssrc = u32::from_be_bytes([input[4], input[5], input[6], input[7]]);
        let media_ssrc = u32::from_be_bytes([input[8], input[9], input[10], input[11]]);

        let lost_word = u32::from_be_bytes([input[12], input[13], input[14], input[15]]);
        let fraction_lost = ((lost_word >> 24) & 0xFF) as u8;
        let packets_lost = lost_word & 0x00FFFFFF;

        let highest_seq = u32::from_be_bytes([input[16], input[17], input[18], input[19]]);
        let jitter = u32::from_be_bytes([input[20], input[21], input[22], input[23]]);

        Some(Self {
            ssrc,
            media_ssrc,
            fraction_lost,
            packets_lost,
            highest_seq,
            jitter,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rtcp_receiver_report_roundtrip() {
        let rr = RtcpReceiverReport {
            ssrc: 0x12345678,
            media_ssrc: 0x87654321,
            fraction_lost: 5,
            packets_lost: 12,
            highest_seq: 1500,
            jitter: 25,
        };

        let bytes = rr.to_bytes();
        let parsed = RtcpReceiverReport::parse(&bytes).unwrap();
        assert_eq!(rr, parsed);
    }
}
