// ---------------------------------------------------------------------------
// rtp/video.rs — VP8 (RFC 7741) & H.264 (RFC 6184) RTP Packetizers
// ---------------------------------------------------------------------------
//
// Strictly opt-in pure-Rust video RTP framing (zero external codecs/C deps).

/// Packetize a VP8 encoded frame into RTP payloads with RFC 7741 1-byte descriptor.
pub fn packetize_vp8(frame: &[u8], max_payload: usize) -> Vec<Vec<u8>> {
    if frame.is_empty() || max_payload < 2 {
        return Vec::new();
    }
    let chunk_size = max_payload - 1;
    let mut packets = Vec::new();
    for (idx, chunk) in frame.chunks(chunk_size).enumerate() {
        let mut pkt = Vec::with_capacity(1 + chunk.len());
        // RFC 7741 §4.2: S=1 (0x10) on start of VP8 partition
        let descriptor = if idx == 0 { 0x10 } else { 0x00 };
        pkt.push(descriptor);
        pkt.extend_from_slice(chunk);
        packets.push(pkt);
    }
    packets
}

/// Depacketize RFC 7741 VP8 RTP payloads (handles optional X/I/L/T/K header extensions).
pub fn depacketize_vp8(payloads: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    for p in payloads {
        if p.is_empty() {
            continue;
        }
        let mut offset = 1;
        let has_ext = (p[0] & 0x80) != 0;
        if has_ext && offset < p.len() {
            let ext = p[offset];
            offset += 1;
            if (ext & 0x80) != 0 && offset < p.len() {
                // PictureID (7-bit or 15-bit)
                let m = (p[offset] & 0x80) != 0;
                offset += if m { 2 } else { 1 };
            }
            if (ext & 0x40) != 0 {
                offset += 1; // TL0PICIDX
            }
            if (ext & 0x30) != 0 {
                offset += 1; // TID/Y/KEYIDX
            }
        }
        if offset < p.len() {
            out.extend_from_slice(&p[offset..]);
        }
    }
    out
}

/// Packetize an H.264 Annex-B / raw NALU into RFC 6184 single-NALU or FU-A RTP payloads.
pub fn packetize_h264_nalu(nalu: &[u8], max_payload: usize) -> Vec<Vec<u8>> {
    if nalu.is_empty() || max_payload < 3 {
        return Vec::new();
    }
    if nalu.len() <= max_payload {
        return vec![nalu.to_vec()];
    }

    let nal_hdr = nalu[0];
    let nri = nal_hdr & 0x60;
    let nal_type = nal_hdr & 0x1F;
    let fu_indicator = nri | 28; // Type 28 = FU-A

    let body = &nalu[1..];
    let chunk_size = max_payload - 2;
    let chunks: Vec<&[u8]> = body.chunks(chunk_size).collect();
    let last_idx = chunks.len().saturating_sub(1);

    chunks
        .into_iter()
        .enumerate()
        .map(|(i, chunk)| {
            let start = if i == 0 { 0x80 } else { 0x00 };
            let end = if i == last_idx { 0x40 } else { 0x00 };
            let fu_header = start | end | nal_type;
            let mut pkt = Vec::with_capacity(2 + chunk.len());
            pkt.push(fu_indicator);
            pkt.push(fu_header);
            pkt.extend_from_slice(chunk);
            pkt
        })
        .collect()
}

/// Reassemble RFC 6184 single-NALU or FU-A H.264 RTP payloads back into raw NALUs.
pub fn depacketize_h264(payloads: &[Vec<u8>]) -> Vec<Vec<u8>> {
    let mut nalus = Vec::new();
    let mut current: Option<Vec<u8>> = None;

    for p in payloads {
        if p.is_empty() {
            continue;
        }
        let nal_type = p[0] & 0x1F;
        if nal_type == 28 && p.len() >= 2 {
            let fu_hdr = p[1];
            let is_start = (fu_hdr & 0x80) != 0;
            let is_end = (fu_hdr & 0x40) != 0;
            let orig_hdr = (p[0] & 0xE0) | (fu_hdr & 0x1F);

            if is_start {
                let mut buf = Vec::with_capacity(1 + p.len() - 2);
                buf.push(orig_hdr);
                buf.extend_from_slice(&p[2..]);
                current = Some(buf);
            } else if let Some(ref mut buf) = current {
                buf.extend_from_slice(&p[2..]);
            }
            if is_end {
                if let Some(done) = current.take() {
                    nalus.push(done);
                }
            }
        } else {
            nalus.push(p.clone());
        }
    }
    nalus
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_vp8_packetize_depacketize_roundtrip() {
        let frame: Vec<u8> = (0..300).map(|i| (i % 251) as u8).collect();
        let pkts = packetize_vp8(&frame, 100);
        assert!(pkts.len() >= 3);
        assert_eq!(pkts[0][0] & 0x10, 0x10); // S bit set
        assert_eq!(pkts[1][0] & 0x10, 0x00);
        let recovered = depacketize_vp8(&pkts);
        assert_eq!(recovered, frame);
    }

    #[test]
    fn test_h264_fua_packetize_depacketize_roundtrip() {
        let mut nalu = vec![0x65u8]; // IDR slice NALU
        nalu.extend((0..400).map(|i| (i % 253) as u8));
        let pkts = packetize_h264_nalu(&nalu, 120);
        assert!(pkts.len() > 1);
        assert_eq!(pkts[0][0] & 0x1F, 28); // FU-A
        let reassembled = depacketize_h264(&pkts);
        assert_eq!(reassembled.len(), 1);
        assert_eq!(reassembled[0], nalu);
    }
}
