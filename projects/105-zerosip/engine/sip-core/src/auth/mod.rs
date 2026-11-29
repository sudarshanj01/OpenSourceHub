// ---------------------------------------------------------------------------
// auth/ — SIP Digest Authentication (RFC 2617 / RFC 3261 §22)
// ---------------------------------------------------------------------------
//
// Digest Authentication is used by SIP proxies & registrars to challenge
// client requests (REGISTER, INVITE, etc.) with 401 Unauthorized or 407 Proxy
// Authentication Required responses.

pub mod digest;

pub use digest::{DigestChallenge, DigestCredentials, DigestResponse};
