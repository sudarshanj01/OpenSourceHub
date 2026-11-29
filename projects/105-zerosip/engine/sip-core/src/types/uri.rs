// ---------------------------------------------------------------------------
// SIP URI (RFC 3261 §19)
// ---------------------------------------------------------------------------
//
// A SIP URI identifies a user or resource. Examples:
//   sip:alice@atlanta.com
//   sip:alice:secretpassword@atlanta.com:5060;transport=tcp
//   sips:bob@biloxi.com                   (sips = SIP over TLS)
//
// Structure:  scheme ":" [userinfo "@"] hostport [uri-parameters] [headers]
//
// RUST CONCEPT — Ownership and String vs &str:
//   We use `String` (owned, heap-allocated) rather than `&str` (borrowed reference)
//   for all fields because a parsed SipUri needs to outlive the input buffer.
//   In Rust, references (&str) must always point to data that someone else owns
//   and keeps alive — but we want our parsed types to be self-contained and
//   movable, so we copy the data into owned Strings during parsing.

use std::fmt;

/// The URI scheme — determines whether TLS is required.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scheme {
    /// `sip:` — standard SIP (may or may not use TLS depending on transport param)
    Sip,
    /// `sips:` — SIP Secure, mandates TLS for the entire signaling path
    Sips,
}

impl fmt::Display for Scheme {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Scheme::Sip => write!(f, "sip"),
            Scheme::Sips => write!(f, "sips"),
        }
    }
}

/// A parsed SIP or SIPS URI.
///
/// Example: `sip:alice@atlanta.com:5060;transport=tcp?subject=hello`
///           ^^^  ^^^^^ ^^^^^^^^^^^^ ^^^^ ^^^^^^^^^^^^^  ^^^^^^^^^^^^^^
///           scheme user  host       port  parameters     headers
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SipUri {
    /// `sip` or `sips`
    pub scheme: Scheme,

    /// The user part (before `@`). Optional — a URI can be just `sip:atlanta.com`.
    pub user: Option<String>,

    /// Password (between `:` and `@` in userinfo). Rare and deprecated for
    /// security reasons, but it's in the spec so we parse it.
    pub password: Option<String>,

    /// The hostname or IP address.
    pub host: String,

    /// Port number. If absent, defaults to 5060 (SIP) or 5061 (SIPS).
    /// We store `None` for "not specified" rather than filling in the default,
    /// so serialization is faithful to what was actually on the wire.
    pub port: Option<u16>,

    /// URI parameters, e.g., `;transport=tcp;lr`.
    /// Each parameter has a name and an optional value.
    /// Stored as a Vec of tuples rather than a HashMap to preserve order.
    pub parameters: Vec<(String, Option<String>)>,

    /// URI headers, e.g., `?subject=hello&priority=urgent`.
    /// These appear after `?` and are separated by `&`.
    pub headers: Vec<(String, String)>,
}

impl fmt::Display for SipUri {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:", self.scheme)?;

        if let Some(ref user) = self.user {
            write!(f, "{}", user)?;
            if let Some(ref password) = self.password {
                write!(f, ":{}", password)?;
            }
            write!(f, "@")?;
        }

        write!(f, "{}", self.host)?;
        if let Some(port) = self.port {
            write!(f, ":{}", port)?;
        }

        for (key, value) in &self.parameters {
            match value {
                Some(v) => write!(f, ";{}={}", key, v)?,
                None => write!(f, ";{}", key)?,
            }
        }

        for (i, (key, value)) in self.headers.iter().enumerate() {
            let sep = if i == 0 { '?' } else { '&' };
            write!(f, "{}{}={}", sep, key, value)?;
        }

        Ok(())
    }
}
