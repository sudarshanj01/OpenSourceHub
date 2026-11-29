// ---------------------------------------------------------------------------
// rtp/dtmf.rs — RFC 4733 DTMF RTP Payload Format
// ---------------------------------------------------------------------------

use crate::error::ParseError;

/// Generates the payload for an RFC 4733 DTMF event.
/// 
/// The payload format is:
///  0                   1                   2                   3
///  0 1 2 3 4 5 6 7 8 9 0 1 2 3 4 5 6 7 8 9 0 1 2 3 4 5 6 7 8 9 0 1
/// +-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
/// |     event     |E|R| volume    |          duration             |
/// +-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
pub fn create_dtmf_payload(digit: char, end_of_event: bool, duration: u16) -> Result<Vec<u8>, ParseError> {
    let event = match digit {
        '0' => 0,
        '1' => 1,
        '2' => 2,
        '3' => 3,
        '4' => 4,
        '5' => 5,
        '6' => 6,
        '7' => 7,
        '8' => 8,
        '9' => 9,
        '*' => 10,
        '#' => 11,
        'A' | 'a' => 12,
        'B' | 'b' => 13,
        'C' | 'c' => 14,
        'D' | 'd' => 15,
        _ => return Err(ParseError::MalformedMessage(format!("Invalid DTMF digit: {}", digit))),
    };

    let mut payload = vec![0u8; 4];
    payload[0] = event;
    
    // Volume is typically around 10 (-10 dBm0).
    let volume = 10 & 0x3F;
    let flags = if end_of_event { 0x80 | volume } else { volume };
    payload[1] = flags;
    
    payload[2] = (duration >> 8) as u8;
    payload[3] = (duration & 0xFF) as u8;

    Ok(payload)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dtmf_payload_generation() {
        let payload = create_dtmf_payload('5', false, 160).unwrap();
        assert_eq!(payload[0], 5); // event
        assert_eq!(payload[1], 10); // E=0, volume=10
        assert_eq!(payload[2], 0);
        assert_eq!(payload[3], 160);

        let payload_end = create_dtmf_payload('#', true, 800).unwrap();
        assert_eq!(payload_end[0], 11); // event
        assert_eq!(payload_end[1], 0x80 | 10); // E=1, volume=10
        assert_eq!(payload_end[2], 3); // 800 = 0x0320
        assert_eq!(payload_end[3], 0x20);
    }
}
