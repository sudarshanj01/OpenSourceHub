// ---------------------------------------------------------------------------
// rtp/session.rs — RTP Media Session Socket & Stream Management
// ---------------------------------------------------------------------------

use std::net::SocketAddr;
use std::sync::atomic::{AtomicU16, AtomicU32, Ordering};
use std::sync::Arc;
use tokio::net::UdpSocket;
use tokio::sync::mpsc;

use crate::error::ParseError;
use crate::rtp::packet::RtpPacket;

/// An RTP Media Session binding a UDP socket for real-time audio transmission.
pub struct RtpSession {
    socket: Arc<UdpSocket>,
    pub local_addr: SocketAddr,
    pub payload_type: u8,
    pub ssrc: u32,
    sequence_number: AtomicU16,
    timestamp: AtomicU32,
}

impl RtpSession {
    /// Bind an RTP session on a local UDP address.
    pub async fn bind(bind_addr: &str, payload_type: u8) -> Result<(Arc<Self>, mpsc::Receiver<RtpPacket>), std::io::Error> {
        let socket = UdpSocket::bind(bind_addr).await?;
        let local_addr = socket.local_addr()?;
        let socket_arc = Arc::new(socket);

        let ssrc = rand_u32();
        let (tx, rx) = mpsc::channel(256);

        let session = Arc::new(RtpSession {
            socket: Arc::clone(&socket_arc),
            local_addr,
            payload_type,
            ssrc,
            sequence_number: AtomicU16::new(1),
            timestamp: AtomicU32::new(0),
        });

        // Spawn background task receiving incoming RTP packets
        let socket_recv = Arc::clone(&socket_arc);
        tokio::spawn(async move {
            let mut buf = vec![0u8; 2048];
            loop {
                match socket_recv.recv_from(&mut buf).await {
                    Ok((n, _src)) => {
                        if let Ok(packet) = RtpPacket::parse(&buf[..n]) {
                            let _ = tx.send(packet).await;
                        }
                    }
                    Err(_) => break,
                }
            }
        });

        Ok((session, rx))
    }

    /// Send an audio frame payload to the target peer address.
    pub async fn send_audio_frame(
        &self,
        payload: Vec<u8>,
        samples_count: u32,
        dest: SocketAddr,
    ) -> Result<(), ParseError> {
        let seq = self.sequence_number.fetch_add(1, Ordering::Relaxed);
        let ts = self.timestamp.fetch_add(samples_count, Ordering::Relaxed);
        let packet = RtpPacket {
            version: 2,
            padding: false,
            extension: false,
            csrc_count: 0,
            marker: false,
            payload_type: self.payload_type,
            sequence_number: seq,
            timestamp: ts,
            ssrc: self.ssrc,
            csrc_list: vec![],
            payload,
        };

        let bytes = packet.to_bytes();
        self.socket
            .send_to(&bytes, dest)
            .await
            .map_err(|e| ParseError::MalformedMessage(e.to_string()))?;

        Ok(())
    }

    /// Send a DTMF event (RFC 4733) to the target peer address.
    /// Payload type is hardcoded to 101 for DTMF events.
    pub async fn send_dtmf(
        &self,
        digit: char,
        duration_ms: u32,
        dest: SocketAddr,
    ) -> Result<(), ParseError> {
        // Typically, duration is in timestamp units. Assuming 8000 Hz, 1ms = 8 units.
        let timestamp_duration = (duration_ms * 8) as u16;

        // For simplicity, we just send a single packet with end_of_event=true.
        // A full implementation would send multiple packets as the button is held down.
        let payload = crate::rtp::dtmf::create_dtmf_payload(digit, true, timestamp_duration)?;

        let seq = self.sequence_number.fetch_add(1, Ordering::Relaxed);
        let ts = self.timestamp.load(Ordering::Relaxed);
        let packet = RtpPacket {
            version: 2,
            padding: false,
            extension: false,
            csrc_count: 0,
            marker: true, // Marker bit often set for the first DTMF packet
            payload_type: 101, // 101 is the standard DTMF payload type
            sequence_number: seq,
            timestamp: ts,
            ssrc: self.ssrc,
            csrc_list: vec![],
            payload,
        };

        let bytes = packet.to_bytes();
        self.socket
            .send_to(&bytes, dest)
            .await
            .map_err(|e| ParseError::MalformedMessage(e.to_string()))?;

        Ok(())
    }
}

fn rand_u32() -> u32 {
    static COUNTER: AtomicU32 = AtomicU32::new(0x12345678);
    COUNTER.fetch_add(1, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_rtp_session_send_receive() {
        let (sender, _s_rx) = RtpSession::bind("127.0.0.1:0", 0).await.unwrap();
        let (receiver, mut r_rx) = RtpSession::bind("127.0.0.1:0", 0).await.unwrap();

        sender
            .send_audio_frame(vec![1, 2, 3, 4], 160, receiver.local_addr)
            .await
            .unwrap();

        let pkt = tokio::time::timeout(std::time::Duration::from_millis(500), r_rx.recv())
            .await
            .unwrap()
            .unwrap();

        assert_eq!(pkt.payload, vec![1, 2, 3, 4]);
        assert_eq!(pkt.payload_type, 0);
    }
}
