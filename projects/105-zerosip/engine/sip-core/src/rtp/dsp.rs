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

/// Opt-in soft noise gate / Noise Suppressor attenuating background hum below `noise_floor`.
#[derive(Debug, Clone)]
pub struct NoiseSuppressor {
    pub noise_floor_rms: f32,
    pub attenuation: f32,
}

impl NoiseSuppressor {
    pub fn new(noise_floor_rms: f32, attenuation: f32) -> Self {
        Self {
            noise_floor_rms,
            attenuation: attenuation.clamp(0.0, 1.0),
        }
    }

    pub fn process(&self, pcm16: &[i16]) -> Vec<i16> {
        if VadDetector::rms(pcm16) < self.noise_floor_rms {
            pcm16
                .iter()
                .map(|&s| ((s as f32) * self.attenuation).round() as i16)
                .collect()
        } else {
            pcm16.to_vec()
        }
    }
}

/// Opt-in NLMS (Normalized Least Mean Squares) adaptive Acoustic Echo Canceller (AEC).
#[derive(Debug, Clone)]
pub struct EchoCanceller {
    weights: Vec<f32>,
    history: Vec<f32>,
    step_size: f32,
}

impl EchoCanceller {
    pub fn new(filter_len: usize, step_size: f32) -> Self {
        let len = filter_len.max(1);
        Self {
            weights: vec![0.0; len],
            history: vec![0.0; len],
            step_size: step_size.clamp(0.001, 1.0),
        }
    }

    /// Cancel estimated echo of `far_end` (speaker playback) from `near_end` (microphone input).
    pub fn process(&mut self, near_end: &[i16], far_end: &[i16]) -> Vec<i16> {
        let mut out = Vec::with_capacity(near_end.len());
        let len = self.weights.len();
        for (i, &mic) in near_end.iter().enumerate() {
            let ref_sample = far_end.get(i).copied().unwrap_or(0) as f32 / 32768.0;
            self.history.rotate_right(1);
            self.history[0] = ref_sample;

            let mut est_echo = 0.0f32;
            let mut power = 1e-6f32;
            for k in 0..len {
                est_echo += self.weights[k] * self.history[k];
                power += self.history[k] * self.history[k];
            }

            let err = (mic as f32 / 32768.0) - est_echo;
            let gain = self.step_size / power;
            for k in 0..len {
                self.weights[k] += gain * err * self.history[k];
            }

            out.push((err * 32768.0).round().clamp(i16::MIN as f32, i16::MAX as f32) as i16);
        }
        out
    }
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

    #[test]
    fn test_noise_suppressor_attenuates_low_energy() {
        let ns = NoiseSuppressor::new(200.0, 0.1);
        let hum = vec![50i16; 160];
        let suppressed = ns.process(&hum);
        assert!(VadDetector::rms(&suppressed) < VadDetector::rms(&hum));
    }

    #[test]
    fn test_echo_canceller_reduces_echo() {
        let mut aec = EchoCanceller::new(16, 0.5);
        let far: Vec<i16> = (0..640).map(|i| ((i as f32 * 0.2).sin() * 8000.0) as i16).collect();
        let near: Vec<i16> = far.iter().map(|&s| (s as f32 * 0.5) as i16).collect();
        let cleaned = aec.process(&near, &far);
        assert!(VadDetector::rms(&cleaned[320..]) < VadDetector::rms(&near[320..]));
    }
}
