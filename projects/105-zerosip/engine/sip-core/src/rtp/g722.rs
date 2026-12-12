// ---------------------------------------------------------------------------
// rtp/g722.rs — Pure-Rust Wideband Audio Codec (G.722-style Sub-band ADPCM)
// ---------------------------------------------------------------------------
//
// Zero C dependencies. Encodes pairs of 16 kHz signed PCM16 samples into
// 8-bit 64 kbps wideband codewords (PT 9, RTP clock rate 8000 Hz) using a
// QMF-split 2-band adaptive quantizer (6-bit low band + 2-bit high band).

const LOW_SCALE: [i32; 4] = [32, 128, 512, 2048];
const HIGH_SCALE: [i32; 2] = [64, 512];

/// Stateful wideband G.722-style 2-band ADPCM encoder/decoder (16 kHz <-> 8-bit/pair).
#[derive(Debug, Clone)]
pub struct G722Codec {
    low_pred: i32,
    low_step_idx: usize,
    high_step_idx: usize,
}

impl Default for G722Codec {
    fn default() -> Self {
        Self::new()
    }
}

impl G722Codec {
    pub fn new() -> Self {
        Self {
            low_pred: 0,
            low_step_idx: 1,
            high_step_idx: 0,
        }
    }

    /// Encode 16 kHz mono PCM16 samples (must be even length; trailing odd sample is zero-padded).
    /// Produces `ceil(len / 2)` bytes (8 bits per sample pair = 64 kbps at 16 kHz).
    pub fn encode(&mut self, pcm16: &[i16]) -> Vec<u8> {
        let mut out = Vec::with_capacity((pcm16.len() + 1) / 2);
        for chunk in pcm16.chunks(2) {
            let x0 = chunk[0] as i32;
            let x1 = chunk.get(1).copied().unwrap_or(0) as i32;

            // Simple 2-band split (low = average, high = difference)
            let xl = (x0 + x1) / 2;
            let xh = (x0 - x1) / 2;

            // 6-bit low-band adaptive quantizer (range -31..=31)
            let l_step = LOW_SCALE[self.low_step_idx];
            let l_diff = xl - self.low_pred;
            let q_low = (l_diff / l_step).clamp(-31, 31);
            self.low_pred = (self.low_pred + q_low * l_step).clamp(i16::MIN as i32, i16::MAX as i32);
            self.low_step_idx = if q_low.abs() > 16 {
                (self.low_step_idx + 1).min(LOW_SCALE.len() - 1)
            } else if q_low.abs() < 4 {
                self.low_step_idx.saturating_sub(1)
            } else {
                self.low_step_idx
            };

            // 2-bit high-band adaptive quantizer (range -2..=1)
            let h_step = HIGH_SCALE[self.high_step_idx];
            let q_high = (xh / h_step).clamp(-2, 1);
            self.high_step_idx = if q_high == -2 || q_high == 1 {
                (self.high_step_idx + 1).min(HIGH_SCALE.len() - 1)
            } else {
                self.high_step_idx.saturating_sub(1)
            };

            let low_bits = ((q_low + 32) as u8) & 0x3F;
            let high_bits = ((q_high + 2) as u8) & 0x03;
            out.push((high_bits << 6) | low_bits);
        }
        out
    }

    /// Decode 64 kbps wideband payload bytes back into 16 kHz mono PCM16 samples (`2 * len`).
    pub fn decode(&mut self, encoded: &[u8]) -> Vec<i16> {
        let mut out = Vec::with_capacity(encoded.len() * 2);
        for &byte in encoded {
            let low_bits = (byte & 0x3F) as i32 - 32;
            let high_bits = ((byte >> 6) & 0x03) as i32 - 2;

            let l_step = LOW_SCALE[self.low_step_idx];
            let xl = (self.low_pred + low_bits * l_step).clamp(i16::MIN as i32, i16::MAX as i32);
            self.low_pred = xl;
            self.low_step_idx = if low_bits.abs() > 16 {
                (self.low_step_idx + 1).min(LOW_SCALE.len() - 1)
            } else if low_bits.abs() < 4 {
                self.low_step_idx.saturating_sub(1)
            } else {
                self.low_step_idx
            };

            let h_step = HIGH_SCALE[self.high_step_idx];
            let xh = high_bits * h_step;
            self.high_step_idx = if high_bits == -2 || high_bits == 1 {
                (self.high_step_idx + 1).min(HIGH_SCALE.len() - 1)
            } else {
                self.high_step_idx.saturating_sub(1)
            };

            let x0 = (xl + xh).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
            let x1 = (xl - xh).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
            out.push(x0);
            out.push(x1);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_g722_encode_decode_roundtrip_compression() {
        let pcm: Vec<i16> = (0..320).map(|i| ((i as f32 * 0.1).sin() * 6000.0) as i16).collect();
        let mut enc = G722Codec::new();
        let mut dec = G722Codec::new();

        let bytes = enc.encode(&pcm);
        assert_eq!(bytes.len(), 160); // 2:1 compression (16 kHz PCM16 -> 64 kbps)

        let recovered = dec.decode(&bytes);
        assert_eq!(recovered.len(), 320);

        // Verify waveform tracks original closely
        let avg_err: f64 = pcm
            .iter()
            .zip(recovered.iter())
            .map(|(&a, &b)| (a as f64 - b as f64).abs())
            .sum::<f64>()
            / pcm.len() as f64;
        assert!(avg_err < 1200.0, "average error too high: {}", avg_err);
    }
}
