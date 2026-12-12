// ---------------------------------------------------------------------------
// rtp/codec.rs — G.711 PCMU (µ-law) and PCMA (A-law) Audio Codec Utilities
// ---------------------------------------------------------------------------
//
// G.711 is the primary narrowband telephony audio codec defined in ITU-T G.711.
// 8,000 Hz sample rate, 8 bits per sample = 64 kbps bit rate.

/// Convert single 8-bit G.711 µ-law sample to 16-bit signed PCM audio.
pub fn pcmu_to_pcm16(u_val: u8) -> i16 {
    let u_val = !u_val;
    let exponent = ((u_val >> 4) & 0x07) as i32;
    let mantissa = (u_val & 0x0F) as i32;
    let sample = ((mantissa << 3) + 0x84) << exponent;
    let sample = sample - 0x84;
    if (u_val & 0x80) != 0 {
        -sample as i16
    } else {
        sample as i16
    }
}

/// Convert single 16-bit signed PCM audio sample to 8-bit G.711 µ-law.
pub fn pcm16_to_pcmu(pcm_val: i16) -> u8 {
    const BIAS: i32 = 0x84;
    const CLIP: i32 = 32635;

    let sign = (pcm_val >> 8) & 0x80;
    let mut sample = pcm_val.abs() as i32;
    if sample > CLIP {
        sample = CLIP;
    }
    sample += BIAS;

    let mut exponent = 7;
    let mut mask = 0x4000;
    while (sample & mask) == 0 && exponent > 0 {
        exponent -= 1;
        mask >>= 1;
    }
    let mantissa = (sample >> (exponent + 3)) & 0x0F;
    let u_val = (sign as i32) | (exponent << 4) | mantissa;
    !(u_val as u8)
}

/// Convert a buffer of G.711 µ-law payload bytes to 16-bit PCM audio samples.
pub fn decode_pcmu_buffer(pcmu_buf: &[u8]) -> Vec<i16> {
    pcmu_buf.iter().map(|&b| pcmu_to_pcm16(b)).collect()
}

/// Convert a buffer of 16-bit PCM audio samples to G.711 µ-law payload bytes.
pub fn encode_pcmu_buffer(pcm_buf: &[i16]) -> Vec<u8> {
    pcm_buf.iter().map(|&s| pcm16_to_pcmu(s)).collect()
}

/// Convert single 8-bit G.711 A-law sample to 16-bit signed PCM audio.
pub fn pcma_to_pcm16(a_val: u8) -> i16 {
    let a_val = a_val ^ 0x55;
    let sign = a_val & 0x80;
    let exponent = ((a_val >> 4) & 0x07) as i32;
    let mantissa = (a_val & 0x0F) as i32;
    let sample = if exponent == 0 {
        (mantissa << 4) + 8
    } else {
        ((mantissa << 4) + 0x108) << (exponent - 1)
    };
    if sign != 0 {
        sample as i16
    } else {
        -(sample as i16)
    }
}

/// Convert single 16-bit signed PCM audio sample to 8-bit G.711 A-law.
pub fn pcm16_to_pcma(pcm_val: i16) -> u8 {
    const CLIP: i32 = 32635;
    let sign = if pcm_val >= 0 { 0x80 } else { 0x00 };
    let mut sample = (pcm_val as i32).abs();
    if sample > CLIP {
        sample = CLIP;
    }

    let encoded = if sample < 256 {
        (sample >> 4) as u8
    } else {
        let mut exponent = 7;
        let mut mask = 0x4000;
        while (sample & mask) == 0 && exponent > 1 {
            exponent -= 1;
            mask >>= 1;
        }
        let mantissa = (sample >> (exponent + 3)) & 0x0F;
        ((exponent << 4) | mantissa) as u8
    };

    (sign | encoded) ^ 0x55
}

/// Convert a buffer of G.711 A-law payload bytes to 16-bit PCM audio samples.
pub fn decode_pcma_buffer(pcma_buf: &[u8]) -> Vec<i16> {
    pcma_buf.iter().map(|&b| pcma_to_pcm16(b)).collect()
}

/// Convert a buffer of 16-bit PCM audio samples to G.711 A-law payload bytes.
pub fn encode_pcma_buffer(pcm_buf: &[i16]) -> Vec<u8> {
    pcm_buf.iter().map(|&s| pcm16_to_pcma(s)).collect()
}

/// Transcode an RTP audio payload between G.711 PCMU (PT 0) and G.711 PCMA (PT 8).
/// Returns the input unchanged if `from_pt == to_pt` or the pair is unsupported.
pub fn transcode_g711_payload(payload: &[u8], from_pt: u8, to_pt: u8) -> Vec<u8> {
    match (from_pt, to_pt) {
        (0, 8) => payload.iter().map(|&b| pcm16_to_pcma(pcmu_to_pcm16(b))).collect(),
        (8, 0) => payload.iter().map(|&b| pcm16_to_pcmu(pcma_to_pcm16(b))).collect(),
        _ => payload.to_vec(),
    }
}

/// Supported codec descriptors for SDP offer/answer negotiation (zero C deps).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodecKind {
    Pcmu,
    Pcma,
    G722,
    Opus,
    TelephoneEvent,
}

impl CodecKind {
    pub fn from_encoding_name(name: &str) -> Option<Self> {
        match name.to_ascii_uppercase().as_str() {
            "PCMU" => Some(CodecKind::Pcmu),
            "PCMA" => Some(CodecKind::Pcma),
            "G722" => Some(CodecKind::G722),
            "OPUS" => Some(CodecKind::Opus),
            "TELEPHONE-EVENT" => Some(CodecKind::TelephoneEvent),
            _ => None,
        }
    }

    pub fn rtp_clock_rate(&self) -> u32 {
        match self {
            CodecKind::Pcmu | CodecKind::Pcma | CodecKind::G722 | CodecKind::TelephoneEvent => 8000,
            CodecKind::Opus => 48000,
        }
    }

    pub fn default_payload_type(&self) -> u8 {
        match self {
            CodecKind::Pcmu => 0,
            CodecKind::Pcma => 8,
            CodecKind::G722 => 9,
            CodecKind::TelephoneEvent => 101,
            CodecKind::Opus => 111,
        }
    }
}

/// Resample 16-bit signed mono PCM audio between sample rates (e.g. 8000 <-> 16000 / 24000 / 48000 Hz)
/// using linear interpolation for low-latency Voice AI streaming.
pub fn resample_pcm16(samples: &[i16], from_rate: u32, to_rate: u32) -> Vec<i16> {
    if samples.is_empty() || from_rate == 0 || to_rate == 0 || from_rate == to_rate {
        return samples.to_vec();
    }

    let out_len = ((samples.len() as u64 * to_rate as u64) / from_rate as u64) as usize;
    if out_len == 0 {
        return Vec::new();
    }

    let mut out = Vec::with_capacity(out_len);
    let ratio = from_rate as f64 / to_rate as f64;
    let last_idx = samples.len() - 1;

    for i in 0..out_len {
        let pos = i as f64 * ratio;
        let idx = (pos as usize).min(last_idx);
        let frac = pos - idx as f64;
        let s0 = samples[idx] as f64;
        let s1 = samples[(idx + 1).min(last_idx)] as f64;
        let interp = s0 + (s1 - s0) * frac;
        out.push(interp.round().clamp(i16::MIN as f64, i16::MAX as f64) as i16);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pcmu_pcm16_roundtrip_approx() {
        let pcm_original: i16 = 1000;
        let pcmu = pcm16_to_pcmu(pcm_original);
        let decoded = pcmu_to_pcm16(pcmu);
        // G.711 is lossy 8-bit companding, check error within quantization step size
        assert!((pcm_original - decoded).abs() < 64);
    }

    #[test]
    fn test_pcmu_buffer_roundtrip() {
        let pcm_buf = vec![0i16, 500, 1000, -500, -1000];
        let encoded = encode_pcmu_buffer(&pcm_buf);
        let decoded = decode_pcmu_buffer(&encoded);
        assert_eq!(decoded.len(), pcm_buf.len());
    }

    #[test]
    fn test_pcma_pcm16_roundtrip_approx() {
        for &pcm_original in &[0i16, 500, 1000, -1000, 12000, -12000] {
            let pcma = pcm16_to_pcma(pcm_original);
            let decoded = pcma_to_pcm16(pcma);
            assert!((pcm_original - decoded).abs() < 512, "orig={} dec={}", pcm_original, decoded);
        }
    }

    #[test]
    fn test_pcma_buffer_roundtrip() {
        let pcm_buf = vec![0i16, 500, 1000, -500, -1000];
        let encoded = encode_pcma_buffer(&pcm_buf);
        let decoded = decode_pcma_buffer(&encoded);
        assert_eq!(decoded.len(), pcm_buf.len());
    }

    #[test]
    fn test_resample_8k_to_16k_and_back() {
        let pcm_8k: Vec<i16> = (0..160).map(|i| (i * 100) as i16).collect();
        let pcm_16k = resample_pcm16(&pcm_8k, 8000, 16000);
        assert_eq!(pcm_16k.len(), 320);

        let pcm_24k = resample_pcm16(&pcm_8k, 8000, 24000);
        assert_eq!(pcm_24k.len(), 480);

        let back_8k = resample_pcm16(&pcm_16k, 16000, 8000);
        assert_eq!(back_8k.len(), 160);
    }

    #[test]
    fn test_transcode_pcmu_pcma_roundtrip() {
        let pcm: Vec<i16> = vec![0, 500, 1500, -1500, 4000, -4000];
        let pcmu = encode_pcmu_buffer(&pcm);
        let pcma = transcode_g711_payload(&pcmu, 0, 8);
        assert_eq!(pcma.len(), pcmu.len());
        let back_pcmu = transcode_g711_payload(&pcma, 8, 0);
        assert_eq!(back_pcmu.len(), pcmu.len());
        let decoded = decode_pcmu_buffer(&back_pcmu);
        for (orig, dec) in pcm.iter().zip(decoded.iter()) {
            assert!((orig - dec).abs() < 512, "orig={} dec={}", orig, dec);
        }
        // Same PT returns unchanged
        assert_eq!(transcode_g711_payload(&pcmu, 0, 0), pcmu);
    }
}
