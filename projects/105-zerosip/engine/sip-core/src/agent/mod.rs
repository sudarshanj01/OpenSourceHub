// ---------------------------------------------------------------------------
// agent/ — High-Level User Agent API
// ---------------------------------------------------------------------------
//
// The UserAgent ties together Transport, TransactionManager, Dialog tracking,
// and Digest Authentication into a simple, high-level API.

pub mod ua;
pub mod auth;

pub use ua::{UserAgent, UserAgentEvent};
