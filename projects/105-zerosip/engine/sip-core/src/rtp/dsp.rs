// ---------------------------------------------------------------------------
// rtp/dsp.rs — Opt-in Audio DSP Helpers (VAD & Multi-Party PCM Mixer)
// ---------------------------------------------------------------------------
//
// Strictly opt-in: callers who only need pass-through RTP never touch this module.
// Zero external C/Rust dependencies.

/// Simple RMS energy Voice Activity Detector (VAD) for Voice AI turn-taking.
#[derive(Debug, Clone)]
pub struct VadDetector {
    /// Minimum RMS amplitude (0.0..=32768.0) considered speech.
    pub threshold: f32,
    /// Number of quiet frames to keep reporting speech before dropping back to silence.
    pub hangover_frames: u32,
    remaining_hangover: u32,
}

impl VadDetector {
    pub fn new(threshold: f32, hangover_frames: u32) -> Self {
        Self {
            threshold,
            hangover_frames,
            remaining_hangover: 0,
        }
    }

    /// Compute the RMS energy of a 16-bit mono PCM frame.
    pub fn rms(pcm16: &[i16]) -> f32 {
        if pcm16.is_empty() {
            return 0.0;
        }
        let sum_sq: f64 = pcm16.iter().map(|&s| (s as f64) * (s as f64)).sum();
        (sum_sq / pcm16.len() as f64).sqrt() as f32
    }

    /// Returns `true` if the frame contains speech (or is inside hangover window).
    pub fn is_speech(&mut self, pcm16: &[i16]) -> bool {
        if Self::rms(pcm16) >= self.threshold {
            self.remaining_hangover = self.hangover_frames;
            true
        } else if self.remaining_hangover > 0 {
            self.remaining_hangover -= 1;
            true
        } else {
            false
        }
    }

    pub fn reset(&mut self) {
        self.remaining_hangover = 0;
    }
}

/// Mix multiple 16-bit signed mono PCM streams into a single frame using saturating arithmetic.
/// Length of the output matches the longest input slice.
pub fn mix_pcm16_frames(streams: &[&[i16]]) -> Vec<i16> {
    let max_len = streams.iter().map(|s| s.len()).max().unwrap_or(0);
    if max_len == 0 {
        return Vec::new();
    }
    let mut mixed = Vec::with_capacity(max_len);
    for i in 0..max_len {
        let mut acc: i32 = 0;
        for stream in streams {
            if let Some(&sample) = stream.get(i) {
                acc = acc.saturating_add(sample as i32);
            }
        }
        mixed.push(acc.clamp(i16::MIN as i32, i16::MAX as i32) as i16);
    }
    mixed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_vad_detects_speech_with_hangover() {
        let mut vad = VadDetector::new(500.0, 2);
        let silence = vec![0i16; 160];
        let speech = vec![1200i16; 160];

        assert!(!vad.is_speech(&silence));
        assert!(vad.is_speech(&speech));
        // Hangover keeps speech active for 2 quiet frames
        assert!(vad.is_speech(&silence));
        assert!(vad.is_speech(&silence));
        assert!(!vad.is_speech(&silence));
    }

    #[test]
    fn test_mix_pcm16_frames_and_saturation() {
        let a = vec![1000i16, 20000, -20000];
        let b = vec![500i16, 20000, -20000, 42];
        let out = mix_pcm16_frames(&[&a, &b]);
        assert_eq!(out, vec![1500, i16::MAX, i16::MIN, 42]);
    }
}
