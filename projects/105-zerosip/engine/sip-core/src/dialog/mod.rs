// ---------------------------------------------------------------------------
// dialog/ — RFC 3261 §12 Dialog Layer
// ---------------------------------------------------------------------------
//
// A SIP "dialog" represents a peer-to-peer relationship between two UAs that
// persists for a call session. It is established by 2xx/1xx responses to INVITE.
//
// A Dialog is identified by:
//   - Call-ID
//   - Local Tag (From tag if local initiated, To tag if remote initiated)
//   - Remote Tag (To tag if local initiated, From tag if remote initiated)
//
// The Dialog maintains:
//   - CSeq sequence numbers (local & remote)
//   - Target Contact URI for in-dialog requests (BYE, re-INVITE, ACK)
//   - Route set (Record-Route headers)

pub mod dialog;

pub use dialog::{Dialog, DialogId, DialogState};
