// ---------------------------------------------------------------------------
// dialog/dialog.rs — RFC 3261 §12 Dialog implementation
// ---------------------------------------------------------------------------

use crate::error::ParseError;
use crate::types::{
    CSeqHeader, Header, Method, NameAddr, SipRequest, SipResponse, SipUri, SipVersion, ViaHeader, Transport
};

/// Uniquely identifies a SIP dialog (RFC 3261 §12.1.1).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DialogId {
    pub call_id: String,
    pub local_tag: String,
    pub remote_tag: String,
}

/// Dialog state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialogState {
    /// Early dialog established by provisional response (1xx with To tag).
    Early,
    /// Confirmed dialog established by 2xx response.
    Confirmed,
    /// Dialog is terminated (BYE sent/received or failure response).
    Terminated,
}

/// A SIP dialog tracking an active call session.
#[derive(Debug, Clone)]
pub struct Dialog {
    pub id: DialogId,
    pub state: DialogState,
    pub local_seq: u32,
    pub remote_seq: u32,
    pub local_uri: SipUri,
    pub remote_uri: SipUri,
    pub remote_target: SipUri,
    pub route_set: Vec<String>,
    pub is_server: bool,
}

impl Dialog {
    /// Create a client-side dialog from an INVITE request and its 1xx/2xx response.
    pub fn from_client_response(request: &SipRequest, response: &SipResponse) -> Result<Self, ParseError> {
        let call_id = request
            .call_id()
            .ok_or_else(|| ParseError::MalformedMessage("INVITE missing Call-ID".into()))?
            .to_string();

        let from_header = request
            .headers
            .iter()
            .find_map(|h| match h {
                Header::From(f) => Some(f),
                _ => None,
            })
            .ok_or_else(|| ParseError::MalformedMessage("INVITE missing From header".into()))?;

        let local_tag = from_header
            .tag
            .as_ref()
            .ok_or_else(|| ParseError::MalformedMessage("INVITE From missing tag".into()))?
            .clone();

        let to_header = response
            .headers
            .iter()
            .find_map(|h| match h {
                Header::To(t) => Some(t),
                _ => None,
            })
            .ok_or_else(|| ParseError::MalformedMessage("Response missing To header".into()))?;

        let remote_tag = to_header
            .tag
            .as_ref()
            .ok_or_else(|| ParseError::MalformedMessage("Response To missing tag".into()))?
            .clone();

        let contact_uri = response
            .headers
            .iter()
            .find_map(|h| match h {
                Header::Contact(c) => match c {
                    crate::types::ContactValue::Addresses(addrs) if !addrs.is_empty() => {
                        Some(addrs[0].uri.clone())
                    }
                    _ => None,
                },
                _ => None,
            })
            .unwrap_or_else(|| request.uri.clone());

        let local_cseq = request
            .cseq()
            .map(|c| c.sequence)
            .unwrap_or(1);

        let state = if response.is_success() {
            DialogState::Confirmed
        } else {
            DialogState::Early
        };

        // RFC 3261 §12.1.2: UAC builds route set from Record-Route headers in reverse order
        let mut route_set: Vec<String> = response
            .headers
            .iter()
            .filter_map(|h| match h {
                Header::Other { name, value } if name.eq_ignore_ascii_case("Record-Route") => {
                    Some(value.clone())
                }
                _ => None,
            })
            .collect();
        route_set.reverse();

        Ok(Dialog {
            id: DialogId {
                call_id,
                local_tag,
                remote_tag,
            },
            state,
            local_seq: local_cseq,
            remote_seq: 0,
            local_uri: from_header.uri.clone(),
            remote_uri: to_header.uri.clone(),
            remote_target: contact_uri,
            route_set,
            is_server: false,
        })
    }

    /// Create a server-side dialog (UAS) from an incoming INVITE and the local To-tag generated for 200 OK.
    pub fn from_server_request(request: &SipRequest, local_tag: &str) -> Result<Self, ParseError> {
        let call_id = request
            .call_id()
            .ok_or_else(|| ParseError::MalformedMessage("INVITE missing Call-ID".into()))?
            .to_string();

        let from_header = request
            .headers
            .iter()
            .find_map(|h| match h {
                Header::From(f) => Some(f),
                _ => None,
            })
            .ok_or_else(|| ParseError::MalformedMessage("INVITE missing From header".into()))?;

        let remote_tag = from_header
            .tag
            .as_ref()
            .ok_or_else(|| ParseError::MalformedMessage("INVITE From missing tag".into()))?
            .clone();

        let to_header = request
            .headers
            .iter()
            .find_map(|h| match h {
                Header::To(t) => Some(t),
                _ => None,
            })
            .ok_or_else(|| ParseError::MalformedMessage("INVITE missing To header".into()))?;

        let contact_uri = request
            .headers
            .iter()
            .find_map(|h| match h {
                Header::Contact(c) => match c {
                    crate::types::ContactValue::Addresses(addrs) if !addrs.is_empty() => {
                        Some(addrs[0].uri.clone())
                    }
                    _ => None,
                },
                _ => None,
            })
            .unwrap_or_else(|| from_header.uri.clone());

        let remote_seq = request.cseq().map(|c| c.sequence).unwrap_or(1);

        // RFC 3261 §12.1.1: UAS preserves Record-Route order
        let route_set: Vec<String> = request
            .headers
            .iter()
            .filter_map(|h| match h {
                Header::Other { name, value } if name.eq_ignore_ascii_case("Record-Route") => {
                    Some(value.clone())
                }
                _ => None,
            })
            .collect();

        Ok(Dialog {
            id: DialogId {
                call_id,
                local_tag: local_tag.to_string(),
                remote_tag,
            },
            state: DialogState::Confirmed,
            local_seq: 1,
            remote_seq,
            local_uri: to_header.uri.clone(),
            remote_uri: from_header.uri.clone(),
            remote_target: contact_uri,
            route_set,
            is_server: true,
        })
    }

    fn route_headers(&self) -> Vec<Header> {
        self.route_set
            .iter()
            .map(|r| Header::Other {
                name: "Route".to_string(),
                value: r.clone(),
            })
            .collect()
    }

    /// Determine the SIP transport required for in-dialog requests based on `remote_target`.
    pub fn preferred_transport(&self) -> Transport {
        if self.remote_target.scheme == crate::types::Scheme::Sips {
            return Transport::Tls;
        }
        for (k, v) in &self.remote_target.parameters {
            if k.eq_ignore_ascii_case("transport") {
                if let Some(val) = v {
                    if val.eq_ignore_ascii_case("tls") {
                        return Transport::Tls;
                    } else if val.eq_ignore_ascii_case("tcp") {
                        return Transport::Tcp;
                    }
                }
            }
        }
        Transport::Udp
    }

    /// Construct an ACK request for a 2xx response to an INVITE in this dialog.
    pub fn create_ack(&self) -> SipRequest {
        let mut headers = vec![
            Header::Via(ViaHeader {
                protocol: "SIP/2.0".to_string(),
                transport: self.preferred_transport(),
                host: "127.0.0.1".to_string(),
                port: None,
                branch: Some(format!("z9hG4bK-ack-{}", self.local_seq)),
                parameters: vec![],
            }),
            Header::From(NameAddr {
                display_name: None,
                uri: self.local_uri.clone(),
                tag: Some(self.id.local_tag.clone()),
                parameters: vec![("tag".to_string(), Some(self.id.local_tag.clone()))],
            }),
            Header::To(NameAddr {
                display_name: None,
                uri: self.remote_uri.clone(),
                tag: Some(self.id.remote_tag.clone()),
                parameters: vec![("tag".to_string(), Some(self.id.remote_tag.clone()))],
            }),
            Header::CallId(self.id.call_id.clone()),
            Header::CSeq(CSeqHeader {
                sequence: self.local_seq,
                method: Method::Ack,
            }),
            Header::MaxForwards(70),
        ];
        headers.extend(self.route_headers());
        SipRequest {
            method: Method::Ack,
            uri: self.remote_target.clone(),
            version: SipVersion::two_dot_zero(),
            headers,
            body: vec![],
        }
    }

    /// Construct a re-INVITE request for this dialog.
    pub fn create_reinvite(&mut self, sdp: Option<Vec<u8>>) -> SipRequest {
        self.local_seq += 1;
        let body = sdp.unwrap_or_default();
        let mut headers = vec![
            Header::Via(ViaHeader {
                protocol: "SIP/2.0".to_string(),
                transport: self.preferred_transport(),
                host: "127.0.0.1".to_string(),
                port: None,
                branch: Some(format!("z9hG4bK-reinv-{}", self.local_seq)),
                parameters: vec![],
            }),
            Header::From(NameAddr {
                display_name: None,
                uri: self.local_uri.clone(),
                tag: Some(self.id.local_tag.clone()),
                parameters: vec![("tag".to_string(), Some(self.id.local_tag.clone()))],
            }),
            Header::To(NameAddr {
                display_name: None,
                uri: self.remote_uri.clone(),
                tag: Some(self.id.remote_tag.clone()),
                parameters: vec![("tag".to_string(), Some(self.id.remote_tag.clone()))],
            }),
            Header::CallId(self.id.call_id.clone()),
            Header::CSeq(CSeqHeader {
                sequence: self.local_seq,
                method: Method::Invite,
            }),
            Header::MaxForwards(70),
        ];
        headers.extend(self.route_headers());
        if !body.is_empty() {
            headers.push(Header::ContentType("application/sdp".to_string()));
            headers.push(Header::ContentLength(body.len() as u32));
        }
        SipRequest {
            method: Method::Invite,
            uri: self.remote_target.clone(),
            version: SipVersion::two_dot_zero(),
            headers,
            body,
        }
    }

    /// Construct a REFER request to transfer this dialog.
    pub fn create_refer(&mut self, target_uri: &str) -> SipRequest {
        self.local_seq += 1;
        SipRequest {
            method: Method::Extension("REFER".to_string()),
            uri: self.remote_target.clone(),
            version: SipVersion::two_dot_zero(),
            headers: vec![
                Header::Via(ViaHeader {
                    protocol: "SIP/2.0".to_string(),
                    transport: self.preferred_transport(),
                    host: "127.0.0.1".to_string(),
                    port: None,
                    branch: Some(format!("z9hG4bK-ref-{}", self.local_seq)),
                    parameters: vec![],
                }),
                Header::From(NameAddr {
                    display_name: None,
                    uri: self.local_uri.clone(),
                    tag: Some(self.id.local_tag.clone()),
                    parameters: vec![("tag".to_string(), Some(self.id.local_tag.clone()))],
                }),
                Header::To(NameAddr {
                    display_name: None,
                    uri: self.remote_uri.clone(),
                    tag: Some(self.id.remote_tag.clone()),
                    parameters: vec![("tag".to_string(), Some(self.id.remote_tag.clone()))],
                }),
                Header::CallId(self.id.call_id.clone()),
                Header::CSeq(CSeqHeader {
                    sequence: self.local_seq,
                    method: Method::Extension("REFER".to_string()),
                }),
                Header::MaxForwards(70),
                Header::Other { name: "Refer-To".to_string(), value: format!("<{}>", target_uri) },
            ]
            .into_iter()
            .chain(self.route_headers())
            .collect(),
            body: vec![],
        }
    }

    /// Construct an attended-transfer REFER request with an RFC 3891 `Replaces` parameter.
    pub fn create_attended_refer(
        &mut self,
        target_uri: &str,
        replace_call_id: &str,
        to_tag: &str,
        from_tag: &str,
    ) -> SipRequest {
        self.local_seq += 1;
        let refer_to = format!(
            "<{}?Replaces={}%3Bto-tag%3D{}%3Bfrom-tag%3D{}>",
            target_uri, replace_call_id, to_tag, from_tag
        );
        let mut headers = vec![
            Header::Via(ViaHeader {
                protocol: "SIP/2.0".to_string(),
                transport: self.preferred_transport(),
                host: "127.0.0.1".to_string(),
                port: None,
                branch: Some(format!("z9hG4bK-aref-{}", self.local_seq)),
                parameters: vec![],
            }),
            Header::From(NameAddr {
                display_name: None,
                uri: self.local_uri.clone(),
                tag: Some(self.id.local_tag.clone()),
                parameters: vec![("tag".to_string(), Some(self.id.local_tag.clone()))],
            }),
            Header::To(NameAddr {
                display_name: None,
                uri: self.remote_uri.clone(),
                tag: Some(self.id.remote_tag.clone()),
                parameters: vec![("tag".to_string(), Some(self.id.remote_tag.clone()))],
            }),
            Header::CallId(self.id.call_id.clone()),
            Header::CSeq(CSeqHeader {
                sequence: self.local_seq,
                method: Method::Extension("REFER".to_string()),
            }),
            Header::MaxForwards(70),
            Header::Other { name: "Refer-To".to_string(), value: refer_to },
        ];
        headers.extend(self.route_headers());
        SipRequest {
            method: Method::Extension("REFER".to_string()),
            uri: self.remote_target.clone(),
            version: SipVersion::two_dot_zero(),
            headers,
            body: vec![],
        }
    }

    /// Construct a BYE request to terminate this dialog.
    pub fn create_bye(&mut self) -> SipRequest {
        self.local_seq += 1;
        let mut headers = vec![
            Header::Via(ViaHeader {
                protocol: "SIP/2.0".to_string(),
                transport: self.preferred_transport(),
                host: "127.0.0.1".to_string(),
                port: None,
                branch: Some(format!("z9hG4bK-bye-{}", self.local_seq)),
                parameters: vec![],
            }),
            Header::From(NameAddr {
                display_name: None,
                uri: self.local_uri.clone(),
                tag: Some(self.id.local_tag.clone()),
                parameters: vec![("tag".to_string(), Some(self.id.local_tag.clone()))],
            }),
            Header::To(NameAddr {
                display_name: None,
                uri: self.remote_uri.clone(),
                tag: Some(self.id.remote_tag.clone()),
                parameters: vec![("tag".to_string(), Some(self.id.remote_tag.clone()))],
            }),
            Header::CallId(self.id.call_id.clone()),
            Header::CSeq(CSeqHeader {
                sequence: self.local_seq,
                method: Method::Bye,
            }),
            Header::MaxForwards(70),
        ];
        headers.extend(self.route_headers());
        SipRequest {
            method: Method::Bye,
            uri: self.remote_target.clone(),
            version: SipVersion::two_dot_zero(),
            headers,
            body: vec![],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;

    fn sample_invite_and_response() -> (SipRequest, SipResponse) {
        let req_bytes = b"INVITE sip:bob@biloxi.com SIP/2.0\r\n\
Via: SIP/2.0/UDP pc33.atlanta.com;branch=z9hG4bK776\r\n\
From: Alice <sip:alice@atlanta.com>;tag=1928301774\r\n\
To: Bob <sip:bob@biloxi.com>\r\n\
Call-ID: a84b4c76e66710@pc33.atlanta.com\r\n\
CSeq: 314159 INVITE\r\n\
Contact: <sip:alice@pc33.atlanta.com>\r\n\
Content-Length: 0\r\n\
\r\n";

        let resp_bytes = b"SIP/2.0 200 OK\r\n\
Via: SIP/2.0/UDP pc33.atlanta.com;branch=z9hG4bK776\r\n\
From: Alice <sip:alice@atlanta.com>;tag=1928301774\r\n\
To: Bob <sip:bob@biloxi.com>;tag=a6c85cf\r\n\
Call-ID: a84b4c76e66710@pc33.atlanta.com\r\n\
CSeq: 314159 INVITE\r\n\
Contact: <sip:bob@192.0.2.4>\r\n\
Content-Length: 0\r\n\
\r\n";

        (
            parser::parse_request(req_bytes).unwrap(),
            parser::parse_response(resp_bytes).unwrap(),
        )
    }

    #[test]
    fn test_dialog_creation_from_response() {
        let (req, resp) = sample_invite_and_response();
        let dialog = Dialog::from_client_response(&req, &resp).unwrap();

        assert_eq!(dialog.id.call_id, "a84b4c76e66710@pc33.atlanta.com");
        assert_eq!(dialog.id.local_tag, "1928301774");
        assert_eq!(dialog.id.remote_tag, "a6c85cf");
        assert_eq!(dialog.state, DialogState::Confirmed);
        assert_eq!(dialog.remote_target.host, "192.0.2.4");
        assert_eq!(dialog.local_seq, 314159);
    }

    #[test]
    fn test_dialog_create_ack() {
        let (req, resp) = sample_invite_and_response();
        let dialog = Dialog::from_client_response(&req, &resp).unwrap();
        let ack = dialog.create_ack();

        assert_eq!(ack.method, Method::Ack);
        assert_eq!(ack.uri.host, "192.0.2.4");
        assert_eq!(ack.call_id(), Some("a84b4c76e66710@pc33.atlanta.com"));
        assert_eq!(ack.cseq().map(|c| c.sequence), Some(314159));
    }

    #[test]
    fn test_dialog_create_bye() {
        let (req, resp) = sample_invite_and_response();
        let mut dialog = Dialog::from_client_response(&req, &resp).unwrap();
        let bye = dialog.create_bye();

        assert_eq!(bye.method, Method::Bye);
        assert_eq!(bye.uri.host, "192.0.2.4");
        assert_eq!(bye.cseq().map(|c| c.sequence), Some(314160));
    }

    #[test]
    fn test_dialog_server_and_record_route_set() {
        let req_bytes = b"INVITE sip:bob@biloxi.com SIP/2.0\r\n\
Via: SIP/2.0/UDP pc33.atlanta.com;branch=z9hG4bK776\r\n\
Record-Route: <sip:p2.biloxi.com;lr>\r\n\
Record-Route: <sip:p1.atlanta.com;lr>\r\n\
From: Alice <sip:alice@atlanta.com>;tag=1928301774\r\n\
To: Bob <sip:bob@biloxi.com>\r\n\
Call-ID: rr-test@atlanta.com\r\n\
CSeq: 1 INVITE\r\n\
Contact: <sip:alice@192.0.2.1>\r\n\
Content-Length: 0\r\n\
\r\n";

        let resp_bytes = b"SIP/2.0 200 OK\r\n\
Via: SIP/2.0/UDP pc33.atlanta.com;branch=z9hG4bK776\r\n\
Record-Route: <sip:p2.biloxi.com;lr>\r\n\
Record-Route: <sip:p1.atlanta.com;lr>\r\n\
From: Alice <sip:alice@atlanta.com>;tag=1928301774\r\n\
To: Bob <sip:bob@biloxi.com>;tag=bob-tag-1\r\n\
Call-ID: rr-test@atlanta.com\r\n\
CSeq: 1 INVITE\r\n\
Contact: <sip:bob@192.0.2.2>\r\n\
Content-Length: 0\r\n\
\r\n";

        let req = parser::parse_request(req_bytes).unwrap();
        let resp = parser::parse_response(resp_bytes).unwrap();

        // Client reverses Record-Route
        let mut client_dialog = Dialog::from_client_response(&req, &resp).unwrap();
        assert_eq!(
            client_dialog.route_set,
            vec!["<sip:p1.atlanta.com;lr>", "<sip:p2.biloxi.com;lr>"]
        );
        let bye = client_dialog.create_bye();
        let bye_routes: Vec<_> = bye
            .headers
            .iter()
            .filter_map(|h| match h {
                Header::Other { name, value } if name == "Route" => Some(value.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(bye_routes, vec!["<sip:p1.atlanta.com;lr>", "<sip:p2.biloxi.com;lr>"]);

        // Server preserves Record-Route order
        let server_dialog = Dialog::from_server_request(&req, "bob-tag-1").unwrap();
        assert!(server_dialog.is_server);
        assert_eq!(server_dialog.id.local_tag, "bob-tag-1");
        assert_eq!(server_dialog.id.remote_tag, "1928301774");
        assert_eq!(
            server_dialog.route_set,
            vec!["<sip:p2.biloxi.com;lr>", "<sip:p1.atlanta.com;lr>"]
        );
    }

    #[test]
    fn test_dialog_in_dialog_transport_selection() {
        let (req, resp) = sample_invite_and_response();
        let mut dialog = Dialog::from_client_response(&req, &resp).unwrap();
        assert_eq!(dialog.preferred_transport(), Transport::Udp);

        dialog.remote_target.parameters.push(("transport".to_string(), Some("tcp".to_string())));
        assert_eq!(dialog.preferred_transport(), Transport::Tcp);
        let bye_tcp = dialog.create_bye();
        assert!(matches!(bye_tcp.headers[0], Header::Via(ref v) if v.transport == Transport::Tcp));

        dialog.remote_target.scheme = crate::types::Scheme::Sips;
        assert_eq!(dialog.preferred_transport(), Transport::Tls);
        let bye_tls = dialog.create_bye();
        assert!(matches!(bye_tls.headers[0], Header::Via(ref v) if v.transport == Transport::Tls));
    }

    #[test]
    fn test_attended_refer_includes_replaces() {
        let (req, resp) = sample_invite_and_response();
        let mut dialog = Dialog::from_client_response(&req, &resp).unwrap();
        let refer = dialog.create_attended_refer("sip:carol@biloxi.com", "call-99", "t2", "f1");
        let refer_to = refer.headers.iter().find_map(|h| match h {
            Header::Other { name, value } if name == "Refer-To" => Some(value.as_str()),
            _ => None,
        });
        assert_eq!(
            refer_to,
            Some("<sip:carol@biloxi.com?Replaces=call-99%3Bto-tag%3Dt2%3Bfrom-tag%3Df1>")
        );
    }
}
