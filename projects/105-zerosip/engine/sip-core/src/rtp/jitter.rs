// ---------------------------------------------------------------------------
// rtp/jitter.rs — Adaptive RTP Jitter Buffer for Audio Stream Smoothing
// ---------------------------------------------------------------------------
//
// Collects incoming RTP packets, re-orders packets received out-of-order,
// buffers jitter delay variations, and pops in-sequence audio frames.

use std::collections::BTreeMap;
use crate::rtp::RtpPacket;

/// Adaptive RTP Jitter Buffer for ordering audio packets.
pub struct JitterBuffer {
    buffer: BTreeMap<u16, RtpPacket>,
    expected_seq: Option<u16>,
    capacity: usize,
}

impl JitterBuffer {
    /// Create a new `JitterBuffer` with max packet capacity.
    pub fn new(capacity: usize) -> Self {
        Self {
            buffer: BTreeMap::new(),
            expected_seq: None,
            capacity,
        }
    }

    /// Insert an incoming RTP packet into the buffer.
    pub fn push(&mut self, packet: RtpPacket) {
        if self.expected_seq.is_none() {
            self.expected_seq = Some(packet.sequence_number);
        }

        // Drop packets older than expected (late arrival)
        if let Some(expected) = self.expected_seq {
            let diff = packet.sequence_number.wrapping_sub(expected);
            if diff > 32768 && diff != 0 {
                return; // Packet arrived too late
            }
        }

        if self.buffer.len() < self.capacity {
            self.buffer.insert(packet.sequence_number, packet);
        }
    }

    /// Pop the next in-sequence RTP packet from the buffer, if available.
    pub fn pop(&mut self) -> Option<RtpPacket> {
        let expected = self.expected_seq?;
        if let Some(packet) = self.buffer.remove(&expected) {
            self.expected_seq = Some(expected.wrapping_add(1));
            Some(packet)
        } else if self.buffer.len() >= self.capacity / 2 {
            // Buffer is filling up, skip missing sequence gap to prevent latency buildup
            if let Some((&next_seq, _)) = self.buffer.iter().next() {
                self.expected_seq = Some(next_seq.wrapping_add(1));
                self.buffer.remove(&next_seq)
            } else {
                None
            }
        } else {
            None
        }
    }

    /// Return current buffered packet count.
    pub fn len(&self) -> usize {
        self.buffer.len()
    }

    /// Return whether buffer is empty.
    pub fn is_empty(&self) -> bool {
        self.buffer.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_jitter_buffer_reordering() {
        let mut jb = JitterBuffer::new(10);

        let p1 = RtpPacket {
            version: 2,
            padding: false,
            extension: false,
            csrc_count: 0,
            marker: false,
            payload_type: 0,
            sequence_number: 100,
            timestamp: 160,
            ssrc: 12345,
            csrc_list: vec![],
            payload: vec![1, 2, 3],
        };

        let p2 = RtpPacket {
            sequence_number: 101,
            ..p1.clone()
        };

        let p3 = RtpPacket {
            sequence_number: 102,
            ..p1.clone()
        };

        // Push out of order: p1, p3, p2
        jb.push(p1.clone());
        jb.push(p3.clone());
        jb.push(p2.clone());

        // Pop should return in order: 100, 101, 102
        assert_eq!(jb.pop().unwrap().sequence_number, 100);
        assert_eq!(jb.pop().unwrap().sequence_number, 101);
        assert_eq!(jb.pop().unwrap().sequence_number, 102);
    }
}
