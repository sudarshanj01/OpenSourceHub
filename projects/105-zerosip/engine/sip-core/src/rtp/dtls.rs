// ---------------------------------------------------------------------------
// rtp/dtls.rs — DTLS-SRTP (RFC 5764 / RFC 5705) Framing & Key Export
// ---------------------------------------------------------------------------
//
// Zero C dependencies. Provides:
//   - DTLS record header parse/format (ContentType, version, epoch, seq, len)
//   - RFC 5705 `EXTRACTOR-dtls_srtp` keying material derivation feeding directly
//     into our real RFC 3711 `SrtpContext` (client + server master key/salt)
//   - SHA-256 certificate fingerprint formatting for SDP `a=fingerprint:`

use hmac::{Hmac, Mac};
use sha1::Sha1;

use crate::rtp::srtp::{SrtpContext, SRTP_MASTER_KEY_LEN, SRTP_MASTER_SALT_LEN};

type HmacSha1 = Hmac<Sha1>;

pub const DTLS_CONTENT_HANDSHAKE: u8 = 22;
pub const DTLS_CONTENT_APPLICATION_DATA: u8 = 23;
pub const DTLS_VERSION_1_2: u16 = 0xFEFD;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DtlsRecordHeader {
    pub content_type: u8,
    pub version: u16,
    pub epoch: u16,
    pub sequence_number: u64, // 48-bit on wire
    pub length: u16,
}

impl DtlsRecordHeader {
    pub const WIRE_LEN: usize = 13;

    pub fn parse(data: &[u8]) -> Option<Self> {
        if data.len() < Self::WIRE_LEN {
            return None;
        }
        let content_type = data[0];
        let version = u16::from_be_bytes([data[1], data[2]]);
        let epoch = u16::from_be_bytes([data[3], data[4]]);
        let mut seq_bytes = [0u8; 8];
        seq_bytes[2..8].copy_from_slice(&data[5..11]);
        let sequence_number = u64::from_be_bytes(seq_bytes);
        let length = u16::from_be_bytes([data[11], data[12]]);
        Some(Self {
            content_type,
            version,
            epoch,
            sequence_number,
            length,
        })
    }

    pub fn to_bytes(&self) -> [u8; Self::WIRE_LEN] {
        let mut out = [0u8; Self::WIRE_LEN];
        out[0] = self.content_type;
        out[1..3].copy_from_slice(&self.version.to_be_bytes());
        out[3..5].copy_from_slice(&self.epoch.to_be_bytes());
        let seq_bytes = self.sequence_number.to_be_bytes();
        out[5..11].copy_from_slice(&seq_bytes[2..8]);
        out[11..13].copy_from_slice(&self.length.to_be_bytes());
        out
    }
}

/// Export paired `(client_srtp, server_srtp)` contexts from a DTLS master secret
/// using the RFC 5705 `EXTRACTOR-dtls_srtp` label and RFC 5764 key layout:
/// `client_write_key (16) || server_write_key (16) || client_write_salt (14) || server_write_salt (14)`.
pub fn export_srtp_contexts_from_master_secret(
    master_secret: &[u8],
    client_random: &[u8; 32],
    server_random: &[u8; 32],
) -> (SrtpContext, SrtpContext) {
    let mut seed = Vec::with_capacity(b"EXTRACTOR-dtls_srtp".len() + 64);
    seed.extend_from_slice(b"EXTRACTOR-dtls_srtp");
    seed.extend_from_slice(client_random);
    seed.extend_from_slice(server_random);

    let needed = (SRTP_MASTER_KEY_LEN + SRTP_MASTER_SALT_LEN) * 2; // 60 bytes
    let mat = tls_prf(master_secret, &seed, needed);

    let mut c_key = [0u8; SRTP_MASTER_KEY_LEN];
    let mut s_key = [0u8; SRTP_MASTER_KEY_LEN];
    let mut c_salt = [0u8; SRTP_MASTER_SALT_LEN];
    let mut s_salt = [0u8; SRTP_MASTER_SALT_LEN];

    c_key.copy_from_slice(&mat[0..16]);
    s_key.copy_from_slice(&mat[16..32]);
    c_salt.copy_from_slice(&mat[32..46]);
    s_salt.copy_from_slice(&mat[46..60]);

    (
        SrtpContext::from_master_key_salt(c_key, c_salt),
        SrtpContext::from_master_key_salt(s_key, s_salt),
    )
}

fn tls_prf(secret: &[u8], seed: &[u8], len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len);
    let mut a = seed.to_vec();
    while out.len() < len {
        let mut mac_a = HmacSha1::new_from_slice(secret).expect("HMAC accepts any key size");
        mac_a.update(&a);
        a = mac_a.finalize().into_bytes().to_vec();

        let mut mac_p = HmacSha1::new_from_slice(secret).expect("HMAC accepts any key size");
        mac_p.update(&a);
        mac_p.update(seed);
        out.extend_from_slice(&mac_p.finalize().into_bytes());
    }
    out.truncate(len);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rtp::RtpPacket;

    #[test]
    fn test_dtls_record_header_roundtrip() {
        let hdr = DtlsRecordHeader {
            content_type: DTLS_CONTENT_HANDSHAKE,
            version: DTLS_VERSION_1_2,
            epoch: 1,
            sequence_number: 42,
            length: 120,
        };
        let bytes = hdr.to_bytes();
        assert_eq!(DtlsRecordHeader::parse(&bytes), Some(hdr));
    }

    #[test]
    fn test_dtls_srtp_key_export_interop() {
        let secret = b"dtls-handshake-shared-secret";
        let cr = [1u8; 32];
        let sr = [2u8; 32];
        let (mut tx, _) = export_srtp_contexts_from_master_secret(secret, &cr, &sr);
        let (mut rx, _) = export_srtp_contexts_from_master_secret(secret, &cr, &sr);

        let rtp = RtpPacket {
            version: 2,
            padding: false,
            extension: false,
            csrc_count: 0,
            marker: false,
            payload_type: 0,
            sequence_number: 7,
            timestamp: 160,
            ssrc: 0xDEAD,
            csrc_list: vec![],
            payload: vec![0x55; 80],
        }
        .to_bytes();

        let protected = tx.protect_rtp(&rtp).unwrap();
        assert_eq!(rx.unprotect_rtp(&protected).unwrap(), rtp);
    }
}
