// ---------------------------------------------------------------------------
// rtp/srtp.rs — Pure-Rust SRTP (RFC 3711) AES_CM_128_HMAC_SHA1_80
// ---------------------------------------------------------------------------
//
// Zero C dependencies (uses pure-Rust `aes`, `ctr`, `hmac`, `sha1`, `base64`).
// Implements:
//   - RFC 3711 §4.3.1 master -> session key derivation (cipher key, auth key, salt)
//   - AES-128-CM (CTR) RTP payload encryption & decryption
//   - HMAC-SHA1-80 authentication tag generation & constant-time verification
//   - 64-packet sliding-window anti-replay protection
//   - SDES `a=crypto:<tag> AES_CM_128_HMAC_SHA1_80 inline:<base64>` parse/format

use aes::Aes128;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use ctr::cipher::{KeyIvInit, StreamCipher};
use hmac::{Hmac, Mac};
use sha1::Sha1;

type Aes128Ctr = ctr::Ctr128BE<Aes128>;
type HmacSha1 = Hmac<Sha1>;

pub const SRTP_AUTH_TAG_LEN: usize = 10; // HMAC-SHA1-80
pub const SRTP_MASTER_KEY_LEN: usize = 16;
pub const SRTP_MASTER_SALT_LEN: usize = 14;
pub const SRTP_PROFILE_AES_CM_128_HMAC_SHA1_80: &str = "AES_CM_128_HMAC_SHA1_80";

const LABEL_RTP_ENCR: u8 = 0x00;
const LABEL_RTP_AUTH: u8 = 0x01;
const LABEL_RTP_SALT: u8 = 0x02;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SrtpError {
    PacketTooShort,
    InvalidKeyMaterial,
    AuthenticationFailed,
    ReplayDetected,
    InvalidHeader,
}

impl std::fmt::Display for SrtpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SrtpError::PacketTooShort => write!(f, "SRTP packet too short"),
            SrtpError::InvalidKeyMaterial => write!(f, "Invalid SRTP master key/salt"),
            SrtpError::AuthenticationFailed => write!(f, "SRTP authentication tag verification failed"),
            SrtpError::ReplayDetected => write!(f, "SRTP replay packet detected"),
            SrtpError::InvalidHeader => write!(f, "Invalid RTP header length"),
        }
    }
}

impl std::error::Error for SrtpError {}

/// SRTP cryptographic session context for a single media stream (AES_CM_128_HMAC_SHA1_80).
#[derive(Debug, Clone)]
pub struct SrtpContext {
    master_key: [u8; SRTP_MASTER_KEY_LEN],
    master_salt: [u8; SRTP_MASTER_SALT_LEN],
    session_encr_key: [u8; 16],
    session_auth_key: [u8; 20],
    session_salt: [u8; 14],
    roc: u32,
    highest_seq: u16,
    initialized: bool,
    replay_window: u64,
}

impl SrtpContext {
    /// Create a new SRTP context and derive session keys per RFC 3711 §4.3.1.
    pub fn from_master_key_salt(
        master_key: [u8; SRTP_MASTER_KEY_LEN],
        master_salt: [u8; SRTP_MASTER_SALT_LEN],
    ) -> Self {
        let mut session_encr_key = [0u8; 16];
        let mut session_auth_key = [0u8; 20];
        let mut session_salt = [0u8; 14];

        kdf_aes_cm(&master_key, &master_salt, LABEL_RTP_ENCR, &mut session_encr_key);
        kdf_aes_cm(&master_key, &master_salt, LABEL_RTP_AUTH, &mut session_auth_key);
        kdf_aes_cm(&master_key, &master_salt, LABEL_RTP_SALT, &mut session_salt);

        Self {
            master_key,
            master_salt,
            session_encr_key,
            session_auth_key,
            session_salt,
            roc: 0,
            highest_seq: 0,
            initialized: false,
            replay_window: 0,
        }
    }

    /// Generate a fresh SRTP context using OS-seeded entropy (no C deps).
    pub fn generate() -> Self {
        use std::collections::hash_map::RandomState;
        use std::hash::{BuildHasher, Hasher};
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(1);

        let mut fill = |dst: &mut [u8]| {
            for chunk in dst.chunks_mut(8) {
                let mut h = RandomState::new().build_hasher();
                h.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
                let bytes = h.finish().to_be_bytes();
                chunk.copy_from_slice(&bytes[..chunk.len()]);
            }
        };

        let mut key = [0u8; SRTP_MASTER_KEY_LEN];
        let mut salt = [0u8; SRTP_MASTER_SALT_LEN];
        fill(&mut key);
        fill(&mut salt);
        Self::from_master_key_salt(key, salt)
    }

    /// Parse SDES inline base64 key material (`30` bytes = 16-byte key + 14-byte salt).
    pub fn from_sdes_inline(b64_key_salt: &str) -> Result<Self, SrtpError> {
        let raw = BASE64
            .decode(b64_key_salt.trim())
            .map_err(|_| SrtpError::InvalidKeyMaterial)?;
        if raw.len() != SRTP_MASTER_KEY_LEN + SRTP_MASTER_SALT_LEN {
            return Err(SrtpError::InvalidKeyMaterial);
        }
        let mut key = [0u8; SRTP_MASTER_KEY_LEN];
        let mut salt = [0u8; SRTP_MASTER_SALT_LEN];
        key.copy_from_slice(&raw[..SRTP_MASTER_KEY_LEN]);
        salt.copy_from_slice(&raw[SRTP_MASTER_KEY_LEN..]);
        Ok(Self::from_master_key_salt(key, salt))
    }

    /// Parse a full SDP `a=crypto:...` attribute value (e.g. `1 AES_CM_128_HMAC_SHA1_80 inline:...`).
    pub fn from_sdes_attribute(attr_value: &str) -> Result<Self, SrtpError> {
        let parts: Vec<&str> = attr_value.split_whitespace().collect();
        if parts.len() < 3 || parts[1] != SRTP_PROFILE_AES_CM_128_HMAC_SHA1_80 {
            return Err(SrtpError::InvalidKeyMaterial);
        }
        let inline = parts[2]
            .strip_prefix("inline:")
            .ok_or(SrtpError::InvalidKeyMaterial)?;
        let key_part = inline.split('|').next().unwrap_or(inline);
        Self::from_sdes_inline(key_part)
    }

    /// Format an SDP `a=crypto:` line value for SDES negotiation.
    pub fn to_sdes_attribute(&self, tag: u32) -> String {
        let mut combined = [0u8; SRTP_MASTER_KEY_LEN + SRTP_MASTER_SALT_LEN];
        combined[..SRTP_MASTER_KEY_LEN].copy_from_slice(&self.master_key);
        combined[SRTP_MASTER_KEY_LEN..].copy_from_slice(&self.master_salt);
        format!(
            "{} {} inline:{}",
            tag,
            SRTP_PROFILE_AES_CM_128_HMAC_SHA1_80,
            BASE64.encode(combined)
        )
    }

    /// Encrypt an RTP packet into an SRTP packet (`header || encrypted_payload || auth_tag`).
    pub fn protect_rtp(&mut self, rtp_packet: &[u8]) -> Result<Vec<u8>, SrtpError> {
        let hdr_len = rtp_header_len(rtp_packet)?;
        let seq = u16::from_be_bytes([rtp_packet[2], rtp_packet[3]]);
        let ssrc = u32::from_be_bytes([
            rtp_packet[8],
            rtp_packet[9],
            rtp_packet[10],
            rtp_packet[11],
        ]);
        let index = self.estimate_index(seq);

        let mut out = rtp_packet.to_vec();
        let iv = build_iv(&self.session_salt, ssrc, index);
        let mut cipher = Aes128Ctr::new(&self.session_encr_key.into(), &iv.into());
        cipher.apply_keystream(&mut out[hdr_len..]);

        let roc = (index >> 16) as u32;
        let tag = compute_auth_tag(&self.session_auth_key, &out, roc);
        out.extend_from_slice(&tag);

        self.update_seq(seq, roc);
        Ok(out)
    }

    /// Authenticate, replay-check, and decrypt an SRTP packet back into a plain RTP packet.
    pub fn unprotect_rtp(&mut self, srtp_packet: &[u8]) -> Result<Vec<u8>, SrtpError> {
        if srtp_packet.len() < 12 + SRTP_AUTH_TAG_LEN {
            return Err(SrtpError::PacketTooShort);
        }
        let body_len = srtp_packet.len() - SRTP_AUTH_TAG_LEN;
        let authenticated = &srtp_packet[..body_len];
        let recv_tag = &srtp_packet[body_len..];

        let hdr_len = rtp_header_len(authenticated)?;
        let seq = u16::from_be_bytes([authenticated[2], authenticated[3]]);
        let ssrc = u32::from_be_bytes([
            authenticated[8],
            authenticated[9],
            authenticated[10],
            authenticated[11],
        ]);

        // Replay protection check (64-packet sliding window)
        if self.initialized {
            let delta = self.highest_seq.wrapping_sub(seq);
            if delta < 64 && (self.replay_window & (1u64 << delta)) != 0 {
                return Err(SrtpError::ReplayDetected);
            }
            if delta >= 64 && delta < 32768 {
                return Err(SrtpError::ReplayDetected);
            }
        }

        let index = self.estimate_index(seq);
        let roc = (index >> 16) as u32;

        // Constant-time HMAC-SHA1-80 verification
        let expected_tag = compute_auth_tag(&self.session_auth_key, authenticated, roc);
        let mut mac = HmacSha1::new_from_slice(&self.session_auth_key)
            .map_err(|_| SrtpError::AuthenticationFailed)?;
        mac.update(authenticated);
        mac.update(&roc.to_be_bytes());
        let full_mac = mac.finalize().into_bytes();
        if !ct_eq(&full_mac[..SRTP_AUTH_TAG_LEN], recv_tag) || !ct_eq(&expected_tag, recv_tag) {
            return Err(SrtpError::AuthenticationFailed);
        }

        let mut plain = authenticated.to_vec();
        let iv = build_iv(&self.session_salt, ssrc, index);
        let mut cipher = Aes128Ctr::new(&self.session_encr_key.into(), &iv.into());
        cipher.apply_keystream(&mut plain[hdr_len..]);

        self.update_seq(seq, roc);
        Ok(plain)
    }

    fn estimate_index(&self, seq: u16) -> u64 {
        let roc = if !self.initialized {
            self.roc
        } else if self.highest_seq < 32768 {
            if seq > self.highest_seq && (seq - self.highest_seq) > 32768 {
                self.roc.saturating_sub(1)
            } else {
                self.roc
            }
        } else if self.highest_seq > seq && (self.highest_seq - seq) > 32768 {
            self.roc.wrapping_add(1)
        } else {
            self.roc
        };
        ((roc as u64) << 16) | (seq as u64)
    }

    fn update_seq(&mut self, seq: u16, roc: u32) {
        if !self.initialized {
            self.initialized = true;
            self.highest_seq = seq;
            self.roc = roc;
            self.replay_window = 1;
            return;
        }
        let diff = seq.wrapping_sub(self.highest_seq);
        if diff > 0 && diff < 32768 {
            if diff >= 64 {
                self.replay_window = 1;
            } else {
                self.replay_window = (self.replay_window << diff) | 1;
            }
            self.highest_seq = seq;
            self.roc = roc;
        } else {
            let delta = self.highest_seq.wrapping_sub(seq);
            if delta < 64 {
                self.replay_window |= 1u64 << delta;
            }
        }
    }
}

fn rtp_header_len(packet: &[u8]) -> Result<usize, SrtpError> {
    if packet.len() < 12 {
        return Err(SrtpError::PacketTooShort);
    }
    let cc = (packet[0] & 0x0F) as usize;
    let has_ext = (packet[0] & 0x10) != 0;
    let mut len = 12 + cc * 4;
    if packet.len() < len {
        return Err(SrtpError::InvalidHeader);
    }
    if has_ext {
        if packet.len() < len + 4 {
            return Err(SrtpError::InvalidHeader);
        }
        let ext_words = u16::from_be_bytes([packet[len + 2], packet[len + 3]]) as usize;
        len += 4 + ext_words * 4;
        if packet.len() < len {
            return Err(SrtpError::InvalidHeader);
        }
    }
    Ok(len)
}

fn build_iv(salt: &[u8; 14], ssrc: u32, index: u64) -> [u8; 16] {
    let mut iv = [0u8; 16];
    iv[..14].copy_from_slice(salt);
    let ssrc_bytes = ssrc.to_be_bytes();
    for i in 0..4 {
        iv[4 + i] ^= ssrc_bytes[i];
    }
    let idx_bytes = index.to_be_bytes(); // 8 bytes; RFC 3711 uses 48-bit index at bytes 8..14
    for i in 0..6 {
        iv[8 + i] ^= idx_bytes[2 + i];
    }
    iv
}

fn kdf_aes_cm(master_key: &[u8; 16], master_salt: &[u8; 14], label: u8, out: &mut [u8]) {
    let mut iv = [0u8; 16];
    iv[..14].copy_from_slice(master_salt);
    iv[7] ^= label;
    out.fill(0);
    let mut cipher = Aes128Ctr::new(master_key.into(), &iv.into());
    cipher.apply_keystream(out);
}

fn compute_auth_tag(auth_key: &[u8; 20], data: &[u8], roc: u32) -> [u8; SRTP_AUTH_TAG_LEN] {
    let mut mac = HmacSha1::new_from_slice(auth_key).expect("HMAC accepts any key size");
    mac.update(data);
    mac.update(&roc.to_be_bytes());
    let result = mac.finalize().into_bytes();
    let mut tag = [0u8; SRTP_AUTH_TAG_LEN];
    tag.copy_from_slice(&result[..SRTP_AUTH_TAG_LEN]);
    tag
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Returns `true` if an SDP offer/answer negotiates DTLS-SRTP (`UDP/TLS/RTP/SAVPF` or `a=fingerprint:`).
pub fn is_dtls_srtp_sdp(sdp: &str) -> bool {
    sdp.contains("UDP/TLS/RTP/SAVP") || sdp.contains("a=fingerprint:")
}

/// Format an RFC 4572 / RFC 5764 SHA-256 fingerprint SDP attribute value.
pub fn format_dtls_fingerprint_attr(sha256_colon_hex: &str) -> String {
    format!("sha-256 {}", sha256_colon_hex.trim().to_ascii_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rtp::RtpPacket;

    fn sample_rtp(seq: u16) -> Vec<u8> {
        RtpPacket {
            version: 2,
            padding: false,
            extension: false,
            csrc_count: 0,
            marker: false,
            payload_type: 0,
            sequence_number: seq,
            timestamp: (seq as u32) * 160,
            ssrc: 0x11223344,
            csrc_list: vec![],
            payload: vec![0x7F; 160],
        }
        .to_bytes()
    }

    #[test]
    fn test_srtp_protect_unprotect_roundtrip() {
        let mut sender = SrtpContext::generate();
        let sdes = sender.to_sdes_attribute(1);
        let mut receiver = SrtpContext::from_sdes_attribute(&sdes).unwrap();

        let plain = sample_rtp(10);
        let srtp = sender.protect_rtp(&plain).unwrap();
        assert_eq!(srtp.len(), plain.len() + SRTP_AUTH_TAG_LEN);
        assert_ne!(&srtp[12..plain.len()], &plain[12..]); // payload is encrypted

        let recovered = receiver.unprotect_rtp(&srtp).unwrap();
        assert_eq!(recovered, plain);
    }

    #[test]
    fn test_srtp_rejects_tampered_and_replayed_packets() {
        let mut sender = SrtpContext::generate();
        let sdes = sender.to_sdes_attribute(1);
        let mut receiver = SrtpContext::from_sdes_attribute(&sdes).unwrap();

        let plain = sample_rtp(42);
        let srtp = sender.protect_rtp(&plain).unwrap();

        // Tamper 1 bit in payload -> must fail auth
        let mut tampered = srtp.clone();
        tampered[20] ^= 0x01;
        assert_eq!(receiver.unprotect_rtp(&tampered), Err(SrtpError::AuthenticationFailed));

        // First legitimate packet succeeds; replay is rejected
        assert!(receiver.unprotect_rtp(&srtp).is_ok());
        assert_eq!(receiver.unprotect_rtp(&srtp), Err(SrtpError::ReplayDetected));
    }
}
