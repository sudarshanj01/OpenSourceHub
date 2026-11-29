// ---------------------------------------------------------------------------
// transaction/key.rs — Transaction identification
// ---------------------------------------------------------------------------
//
// RFC 3261 §17.1.3: A transaction is uniquely identified by:
//   - The branch parameter of the top Via header
//   - The CSeq method (to distinguish INVITE from ACK/CANCEL on the same branch)
//
// The branch parameter MUST start with "z9hG4bK" (the RFC 3261 magic cookie)
// to indicate compliance with the modern transaction-matching rules.

use crate::types::{Header, SipRequest, SipResponse, Method};

/// Uniquely identifies a SIP transaction.
///
/// Two messages belong to the same transaction if and only if they have
/// the same TransactionKey.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TransactionKey {
    /// The branch parameter from the top Via header.
    pub branch: String,
    /// The method from CSeq (distinguishes INVITE from CANCEL on same branch).
    pub method: Method,
}

impl TransactionKey {
    /// Extract a transaction key from a SIP request.
    ///
    /// Returns None if the request doesn't have a Via with a branch parameter
    /// (which would be a malformed request per RFC 3261).
    pub fn from_request(request: &SipRequest) -> Option<Self> {
        let branch = Self::extract_top_via_branch(&request.headers)?;
        Some(TransactionKey {
            branch,
            method: request.method.clone(),
        })
    }

    /// Extract a transaction key from a SIP response.
    ///
    /// The response's transaction key comes from the top Via branch + CSeq method.
    pub fn from_response(response: &SipResponse) -> Option<Self> {
        let branch = Self::extract_top_via_branch(&response.headers)?;
        let method = response.headers.iter().find_map(|h| match h {
            Header::CSeq(cseq) => Some(cseq.method.clone()),
            _ => None,
        })?;
        Some(TransactionKey { branch, method })
    }

    /// Extract the branch parameter from the first (top) Via header.
    fn extract_top_via_branch(headers: &[Header]) -> Option<String> {
        headers.iter().find_map(|h| match h {
            Header::Via(via) => via.branch.clone(),
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;

    #[test]
    fn test_transaction_key_from_request() {
        let raw = b"INVITE sip:bob@biloxi.com SIP/2.0\r\n\
Via: SIP/2.0/UDP pc33.atlanta.com;branch=z9hG4bK776asdhds\r\n\
Call-ID: test@test\r\n\
CSeq: 1 INVITE\r\n\
From: <sip:a@b>;tag=1\r\n\
To: <sip:c@d>\r\n\
Content-Length: 0\r\n\
\r\n";
        let request = parser::parse_request(raw).unwrap();
        let key = TransactionKey::from_request(&request).unwrap();
        assert_eq!(key.branch, "z9hG4bK776asdhds");
        assert_eq!(key.method, Method::Invite);
    }

    #[test]
    fn test_transaction_key_from_response() {
        let raw = b"SIP/2.0 200 OK\r\n\
Via: SIP/2.0/UDP pc33.atlanta.com;branch=z9hG4bK776asdhds\r\n\
Call-ID: test@test\r\n\
CSeq: 1 INVITE\r\n\
From: <sip:a@b>;tag=1\r\n\
To: <sip:c@d>;tag=2\r\n\
Content-Length: 0\r\n\
\r\n";
        let response = parser::parse_response(raw).unwrap();
        let key = TransactionKey::from_response(&response).unwrap();
        assert_eq!(key.branch, "z9hG4bK776asdhds");
        assert_eq!(key.method, Method::Invite);
    }

    #[test]
    fn test_matching_keys() {
        let req_raw = b"INVITE sip:bob@biloxi.com SIP/2.0\r\n\
Via: SIP/2.0/UDP pc33.atlanta.com;branch=z9hG4bK-match-test\r\n\
CSeq: 1 INVITE\r\n\
Call-ID: test@test\r\n\
From: <sip:a@b>;tag=1\r\n\
To: <sip:c@d>\r\n\
Content-Length: 0\r\n\
\r\n";
        let resp_raw = b"SIP/2.0 200 OK\r\n\
Via: SIP/2.0/UDP pc33.atlanta.com;branch=z9hG4bK-match-test\r\n\
CSeq: 1 INVITE\r\n\
Call-ID: test@test\r\n\
From: <sip:a@b>;tag=1\r\n\
To: <sip:c@d>;tag=2\r\n\
Content-Length: 0\r\n\
\r\n";
        let req_key = TransactionKey::from_request(
            &parser::parse_request(req_raw).unwrap()
        ).unwrap();
        let resp_key = TransactionKey::from_response(
            &parser::parse_response(resp_raw).unwrap()
        ).unwrap();
        assert_eq!(req_key, resp_key, "Request and response should have same transaction key");
    }
}
