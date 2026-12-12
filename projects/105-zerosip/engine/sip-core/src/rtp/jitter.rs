// ---------------------------------------------------------------------------
// rtp/jitter.rs — Adaptive RTP Jitter Buffer with Wrap-Around Safety & PLC
// ---------------------------------------------------------------------------
//
// Collects incoming RTP packets, re-orders packets received out-of-order,
// handles 16-bit sequence number wrap-around (65535 -> 0), tracks jitter
// statistics, and provides Packet Loss Concealment (PLC) frames on gaps.

use std::collections::BTreeMap;
use crate::rtp::RtpPacket;

/// Output frame produced by `JitterBuffer::pop_with_plc()`.
#[derive(Debug, Clone)]
pub enum JitterFrame {
    /// A real received RTP packet in sequence order.
    Packet(RtpPacket),
    /// A concealed frame synthesized to bridge a missing packet gap.
    Concealed {
        sequence_number: u16,
        payload: Vec<u8>,
    },
}

/// Runtime telemetry counters for monitoring call quality (MOS / loss).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JitterStats {
    pub received: u64,
    pub dropped_late: u64,
    pub concealed: u64,
    pub gap_skips: u64,
    pub buffered: usize,
}

/// Adaptive RTP Jitter Buffer for ordering audio packets.
pub struct JitterBuffer {
    buffer: BTreeMap<u16, RtpPacket>,
    expected_seq: Option<u16>,
    last_payload: Option<Vec<u8>>,
    capacity: usize,
    stats: JitterStats,
}

impl JitterBuffer {
    /// Create a new `JitterBuffer` with max packet capacity (clamped to >= 2).
    pub fn new(capacity: usize) -> Self {
        Self {
            buffer: BTreeMap::new(),
            expected_seq: None,
            last_payload: None,
            capacity: capacity.max(2),
            stats: JitterStats::default(),
        }
    }

    /// Insert an incoming RTP packet into the buffer.
    pub fn push(&mut self, packet: RtpPacket) {
        self.stats.received += 1;

        if self.expected_seq.is_none() {
            self.expected_seq = Some(packet.sequence_number);
        }

        // Drop packets older than expected using wrap-around arithmetic
        if let Some(expected) = self.expected_seq {
            let diff = packet.sequence_number.wrapping_sub(expected);
            if diff > 32768 {
                self.stats.dropped_late += 1;
                return;
            }
        }

        if self.buffer.len() < self.capacity {
            self.buffer.insert(packet.sequence_number, packet);
        }
    }

    /// Pop the next in-sequence RTP packet, skipping a gap safely across u16 wrap-around
    /// when the buffer reaches half capacity.
    pub fn pop(&mut self) -> Option<RtpPacket> {
        let expected = self.expected_seq?;
        if let Some(packet) = self.buffer.remove(&expected) {
            self.expected_seq = Some(expected.wrapping_add(1));
            self.last_payload = Some(packet.payload.clone());
            return Some(packet);
        }

        if self.buffer.len() >= self.capacity / 2 {
            // Find the closest upcoming sequence number using wrapping distance
            if let Some(&next_seq) = self
                .buffer
                .keys()
                .min_by_key(|&&seq| seq.wrapping_sub(expected))
            {
                self.stats.gap_skips += 1;
                self.expected_seq = Some(next_seq.wrapping_add(1));
                let packet = self.buffer.remove(&next_seq)?;
                self.last_payload = Some(packet.payload.clone());
                return Some(packet);
            }
        }
        None
    }

    /// Pop the next frame, returning a Packet Loss Concealment (PLC) frame when a missing
    /// sequence gap is detected and the buffer has queued ahead.
    pub fn pop_with_plc(&mut self) -> Option<JitterFrame> {
        let expected = self.expected_seq?;
        if let Some(packet) = self.buffer.remove(&expected) {
            self.expected_seq = Some(expected.wrapping_add(1));
            self.last_payload = Some(packet.payload.clone());
            return Some(JitterFrame::Packet(packet));
        }

        if self.buffer.len() >= self.capacity / 2 {
            self.stats.concealed += 1;
            self.expected_seq = Some(expected.wrapping_add(1));
            // Repeat last good payload to prevent clicks, or fall back to PCMU silence (0xFF)
            let payload = self
                .last_payload
                .clone()
                .unwrap_or_else(|| vec![0xFFu8; 160]);
            return Some(JitterFrame::Concealed {
                sequence_number: expected,
                payload,
            });
        }

        None
    }

    /// Return current buffered packet count.
    pub fn len(&self) -> usize {
        self.buffer.len()
    }

    /// Return whether buffer is empty.
    pub fn is_empty(&self) -> bool {
        self.buffer.is_empty()
    }

    /// Snapshot current jitter buffer telemetry statistics.
    pub fn stats(&self) -> JitterStats {
        let mut s = self.stats.clone();
        s.buffered = self.buffer.len();
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_pkt(seq: u16, payload: Vec<u8>) -> RtpPacket {
        RtpPacket {
            version: 2,
            padding: false,
            extension: false,
            csrc_count: 0,
            marker: false,
            payload_type: 0,
            sequence_number: seq,
            timestamp: (seq as u32).wrapping_mul(160),
            ssrc: 12345,
            csrc_list: vec![],
            payload,
        }
    }

    #[test]
    fn test_jitter_buffer_reordering() {
        let mut jb = JitterBuffer::new(10);
        jb.push(make_pkt(100, vec![1]));
        jb.push(make_pkt(102, vec![3]));
        jb.push(make_pkt(101, vec![2]));

        assert_eq!(jb.pop().unwrap().sequence_number, 100);
        assert_eq!(jb.pop().unwrap().sequence_number, 101);
        assert_eq!(jb.pop().unwrap().sequence_number, 102);
        assert_eq!(jb.stats().received, 3);
    }

    #[test]
    fn test_jitter_buffer_sequence_wraparound() {
        let mut jb = JitterBuffer::new(6);
        jb.push(make_pkt(65534, vec![1]));
        jb.push(make_pkt(1, vec![4]));
        jb.push(make_pkt(0, vec![3]));
        jb.push(make_pkt(65535, vec![2]));

        assert_eq!(jb.pop().unwrap().sequence_number, 65534);
        assert_eq!(jb.pop().unwrap().sequence_number, 65535);
        assert_eq!(jb.pop().unwrap().sequence_number, 0);
        assert_eq!(jb.pop().unwrap().sequence_number, 1);
    }

    #[test]
    fn test_jitter_buffer_drops_late_packets() {
        let mut jb = JitterBuffer::new(6);
        jb.push(make_pkt(10, vec![1]));
        assert_eq!(jb.pop().unwrap().sequence_number, 10);
        // Late packet behind expected_seq (11)
        jb.push(make_pkt(9, vec![0]));
        assert!(jb.is_empty());
        assert_eq!(jb.stats().dropped_late, 1);
    }

    #[test]
    fn test_jitter_buffer_plc_conceals_missing_gap() {
        let mut jb = JitterBuffer::new(4);
        jb.push(make_pkt(1, vec![0xAA; 4]));
        // Packet 2 is lost; push 3 and 4 so buffer reaches capacity / 2
        jb.push(make_pkt(3, vec![0xBB; 4]));
        jb.push(make_pkt(4, vec![0xCC; 4]));

        match jb.pop_with_plc().unwrap() {
            JitterFrame::Packet(p) => assert_eq!(p.sequence_number, 1),
            _ => panic!("expected packet 1"),
        }
        match jb.pop_with_plc().unwrap() {
            JitterFrame::Concealed { sequence_number, payload } => {
                assert_eq!(sequence_number, 2);
                assert_eq!(payload, vec![0xAA; 4]);
            }
            _ => panic!("expected concealed frame for seq 2"),
        }
        match jb.pop_with_plc().unwrap() {
            JitterFrame::Packet(p) => assert_eq!(p.sequence_number, 3),
            _ => panic!("expected packet 3"),
        }
        assert_eq!(jb.stats().concealed, 1);
    }
}
