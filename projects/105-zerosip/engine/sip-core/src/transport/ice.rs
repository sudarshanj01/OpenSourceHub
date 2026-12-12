// ---------------------------------------------------------------------------
// transport/ice.rs — RFC 8445 ICE Candidate Gathering & SDP Helpers
// ---------------------------------------------------------------------------

use std::net::SocketAddr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IceCandidateKind {
    Host,
    ServerReflexive,
    Relay,
}

impl IceCandidateKind {
    pub fn as_sdp(&self) -> &'static str {
        match self {
            IceCandidateKind::Host => "host",
            IceCandidateKind::ServerReflexive => "srflx",
            IceCandidateKind::Relay => "relay",
        }
    }

    pub fn from_sdp(s: &str) -> Option<Self> {
        match s {
            "host" => Some(IceCandidateKind::Host),
            "srflx" => Some(IceCandidateKind::ServerReflexive),
            "relay" => Some(IceCandidateKind::Relay),
            _ => None,
        }
    }

    /// RFC 8445 §5.1.2.2 recommended type preferences.
    pub fn type_preference(&self) -> u32 {
        match self {
            IceCandidateKind::Host => 126,
            IceCandidateKind::ServerReflexive => 100,
            IceCandidateKind::Relay => 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IceCandidate {
    pub foundation: String,
    pub component: u8,
    pub transport: String,
    pub priority: u32,
    pub addr: SocketAddr,
    pub kind: IceCandidateKind,
    pub rel_addr: Option<SocketAddr>,
}

impl IceCandidate {
    /// RFC 8445 §5.1.2.1 priority formula:
    /// `(2^24)*type_pref + (2^8)*local_pref + (256 - component_id)`
    pub fn compute_priority(kind: IceCandidateKind, local_pref: u16, component: u8) -> u32 {
        (kind.type_preference() << 24)
            | ((local_pref as u32) << 8)
            | (256u32.saturating_sub(component as u32))
    }

    /// Format as SDP `a=candidate:...` attribute value (without the `a=candidate:` prefix).
    pub fn to_sdp_value(&self) -> String {
        let mut s = format!(
            "{} {} {} {} {} {} typ {}",
            self.foundation,
            self.component,
            self.transport,
            self.priority,
            self.addr.ip(),
            self.addr.port(),
            self.kind.as_sdp()
        );
        if let Some(rel) = self.rel_addr {
            s.push_str(&format!(" raddr {} rport {}", rel.ip(), rel.port()));
        }
        s
    }

    /// Parse an SDP `candidate:` attribute value into an `IceCandidate`.
    pub fn from_sdp_value(val: &str) -> Option<Self> {
        let parts: Vec<&str> = val.split_whitespace().collect();
        if parts.len() < 8 || parts[6] != "typ" {
            return None;
        }
        let foundation = parts[0].to_string();
        let component: u8 = parts[1].parse().ok()?;
        let transport = parts[2].to_ascii_lowercase();
        let priority: u32 = parts[3].parse().ok()?;
        let ip: std::net::IpAddr = parts[4].parse().ok()?;
        let port: u16 = parts[5].parse().ok()?;
        let kind = IceCandidateKind::from_sdp(parts[7])?;

        let mut raddr = None;
        let mut rport = None;
        let mut i = 8;
        while i + 1 < parts.len() {
            match parts[i] {
                "raddr" => raddr = parts[i + 1].parse().ok(),
                "rport" => rport = parts[i + 1].parse().ok(),
                _ => {}
            }
            i += 2;
        }
        let rel_addr = match (raddr, rport) {
            (Some(ip), Some(p)) => Some(SocketAddr::new(ip, p)),
            _ => None,
        };

        Some(IceCandidate {
            foundation,
            component,
            transport,
            priority,
            addr: SocketAddr::new(ip, port),
            kind,
            rel_addr,
        })
    }
}

/// Lightweight ICE-lite candidate collector for SDP offer/answer negotiation.
#[derive(Debug, Clone)]
pub struct IceAgent {
    pub ice_ufrag: String,
    pub ice_pwd: String,
    pub candidates: Vec<IceCandidate>,
}

impl IceAgent {
    pub fn new(ice_ufrag: impl Into<String>, ice_pwd: impl Into<String>) -> Self {
        Self {
            ice_ufrag: ice_ufrag.into(),
            ice_pwd: ice_pwd.into(),
            candidates: Vec::new(),
        }
    }

    pub fn add_host_candidate(&mut self, addr: SocketAddr, component: u8) {
        let foundation = (self.candidates.len() + 1).to_string();
        let priority = IceCandidate::compute_priority(IceCandidateKind::Host, 65535, component);
        self.candidates.push(IceCandidate {
            foundation,
            component,
            transport: "udp".to_string(),
            priority,
            addr,
            kind: IceCandidateKind::Host,
            rel_addr: None,
        });
    }

    pub fn add_srflx_candidate(&mut self, mapped_addr: SocketAddr, base_addr: SocketAddr, component: u8) {
        let foundation = (self.candidates.len() + 1).to_string();
        let priority = IceCandidate::compute_priority(IceCandidateKind::ServerReflexive, 65535, component);
        self.candidates.push(IceCandidate {
            foundation,
            component,
            transport: "udp".to_string(),
            priority,
            addr: mapped_addr,
            kind: IceCandidateKind::ServerReflexive,
            rel_addr: Some(base_addr),
        });
    }

    pub fn add_relay_candidate(&mut self, relay_addr: SocketAddr, base_addr: SocketAddr, component: u8) {
        let foundation = (self.candidates.len() + 1).to_string();
        let priority = IceCandidate::compute_priority(IceCandidateKind::Relay, 65535, component);
        self.candidates.push(IceCandidate {
            foundation,
            component,
            transport: "udp".to_string(),
            priority,
            addr: relay_addr,
            kind: IceCandidateKind::Relay,
            rel_addr: Some(base_addr),
        });
    }

    /// Render ICE attributes (`ice-ufrag`, `ice-pwd`, `ice-lite`, and `candidate` lines) for SDP.
    pub fn to_sdp_lines(&self) -> String {
        let mut s = format!(
            "a=ice-ufrag:{}\r\na=ice-pwd:{}\r\na=ice-lite\r\n",
            self.ice_ufrag, self.ice_pwd
        );
        for c in &self.candidates {
            s.push_str(&format!("a=candidate:{}\r\n", c.to_sdp_value()));
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ice_candidate_sdp_roundtrip_and_priority() {
        let host_p = IceCandidate::compute_priority(IceCandidateKind::Host, 65535, 1);
        let srflx_p = IceCandidate::compute_priority(IceCandidateKind::ServerReflexive, 65535, 1);
        let relay_p = IceCandidate::compute_priority(IceCandidateKind::Relay, 65535, 1);
        assert!(host_p > srflx_p && srflx_p > relay_p);

        let mut agent = IceAgent::new("ufrag1", "supersecretpassword12345");
        let base: SocketAddr = "192.168.1.10:40000".parse().unwrap();
        let pub_addr: SocketAddr = "203.0.113.5:51234".parse().unwrap();
        agent.add_host_candidate(base, 1);
        agent.add_srflx_candidate(pub_addr, base, 1);

        let sdp = agent.to_sdp_lines();
        assert!(sdp.contains("a=ice-ufrag:ufrag1"));
        assert!(sdp.contains("a=ice-lite"));

        let cand_val = agent.candidates[1].to_sdp_value();
        let parsed = IceCandidate::from_sdp_value(&cand_val).unwrap();
        assert_eq!(parsed.kind, IceCandidateKind::ServerReflexive);
        assert_eq!(parsed.addr, pub_addr);
        assert_eq!(parsed.rel_addr, Some(base));
    }
}
