// ---------------------------------------------------------------------------
// engine/store.rs — Opt-in Pluggable LocationStore Trait & CallTraceBuffer
// ---------------------------------------------------------------------------
//
// Keeps ZeroSIP zero-dependency while letting scale deployments plug in
// Redis, PostgreSQL, or any distributed store for multi-node `usrloc` clustering.

use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// Pluggable backend for SIP registrar / location (`usrloc`) state.
/// Implement this trait for Redis, PostgreSQL, etcd, etc. in multi-node deployments.
pub trait LocationStore: Send + Sync {
    fn set(&self, aor: &str, contact: SocketAddr);
    fn get(&self, aor: &str) -> Option<SocketAddr>;
    fn remove(&self, aor: &str);
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Default zero-dependency in-memory `LocationStore`.
#[derive(Debug, Default)]
pub struct InMemoryLocationStore {
    map: RwLock<HashMap<String, SocketAddr>>,
}

impl InMemoryLocationStore {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            map: RwLock::new(HashMap::new()),
        })
    }
}

impl LocationStore for InMemoryLocationStore {
    fn set(&self, aor: &str, contact: SocketAddr) {
        if let Ok(mut guard) = self.map.write() {
            guard.insert(aor.to_string(), contact);
        }
    }

    fn get(&self, aor: &str) -> Option<SocketAddr> {
        self.map.read().ok().and_then(|g| g.get(aor).copied())
    }

    fn remove(&self, aor: &str) {
        if let Ok(mut guard) = self.map.write() {
            guard.remove(aor);
        }
    }

    fn len(&self) -> usize {
        self.map.read().map(|g| g.len()).unwrap_or(0)
    }
}

/// Zero-dependency persistent file-backed `LocationStore` (survives process restarts).
pub struct FileLocationStore {
    path: std::path::PathBuf,
    inner: InMemoryLocationStore,
}

impl FileLocationStore {
    pub fn open(path: impl Into<std::path::PathBuf>) -> Result<Arc<Self>, std::io::Error> {
        let path = path.into();
        let map = HashMap::new();
        let inner = InMemoryLocationStore { map: RwLock::new(map) };
        if path.exists() {
            let content = std::fs::read_to_string(&path)?;
            if let Ok(mut guard) = inner.map.write() {
                for line in content.lines() {
                    if let Some((aor, addr_str)) = line.split_once('\t') {
                        if let Ok(addr) = addr_str.parse::<SocketAddr>() {
                            guard.insert(aor.to_string(), addr);
                        }
                    }
                }
            }
        }
        Ok(Arc::new(Self { path, inner }))
    }

    fn flush(&self) {
        if let Ok(guard) = self.inner.map.read() {
            let mut buf = String::new();
            for (k, v) in guard.iter() {
                buf.push_str(&format!("{}\t{}\n", k, v));
            }
            let _ = std::fs::write(&self.path, buf);
        }
    }
}

impl LocationStore for FileLocationStore {
    fn set(&self, aor: &str, contact: SocketAddr) {
        self.inner.set(aor, contact);
        self.flush();
    }

    fn get(&self, aor: &str) -> Option<SocketAddr> {
        self.inner.get(aor)
    }

    fn remove(&self, aor: &str) {
        self.inner.remove(aor);
        self.flush();
    }

    fn len(&self) -> usize {
        self.inner.len()
    }
}

/// Structured trace record for opt-in call/SIP observability.
#[derive(Debug, Clone)]
pub struct TraceEntry {
    pub timestamp_ms: u128,
    pub call_id: String,
    pub event: String,
    pub detail: String,
}

/// Bounded ring-buffer of call traces (never grows unbounded in memory).
pub struct CallTraceBuffer {
    capacity: usize,
    entries: RwLock<VecDeque<TraceEntry>>,
}

impl CallTraceBuffer {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            entries: RwLock::new(VecDeque::new()),
        }
    }

    pub fn record(&self, call_id: &str, event: &str, detail: &str) {
        let timestamp_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        if let Ok(mut q) = self.entries.write() {
            if q.len() >= self.capacity {
                q.pop_front();
            }
            q.push_back(TraceEntry {
                timestamp_ms,
                call_id: call_id.to_string(),
                event: event.to_string(),
                detail: detail.to_string(),
            });
        }
    }

    pub fn snapshot(&self) -> Vec<TraceEntry> {
        self.entries
            .read()
            .map(|q| q.iter().cloned().collect())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_in_memory_location_store_trait() {
        let store: Arc<dyn LocationStore> = InMemoryLocationStore::new();
        let addr: SocketAddr = "10.0.0.5:5060".parse().unwrap();
        assert!(store.is_empty());

        store.set("sip:alice@zerosip.local", addr);
        assert_eq!(store.len(), 1);
        assert_eq!(store.get("sip:alice@zerosip.local"), Some(addr));

        store.remove("sip:alice@zerosip.local");
        assert!(store.is_empty());
    }

    #[test]
    fn test_call_trace_buffer_bounded() {
        let buf = CallTraceBuffer::new(2);
        buf.record("c1", "INVITE", "sent");
        buf.record("c2", "200 OK", "received");
        buf.record("c3", "BYE", "sent");

        let snap = buf.snapshot();
        assert_eq!(snap.len(), 2);
        assert_eq!(snap[0].call_id, "c2");
        assert_eq!(snap[1].call_id, "c3");
    }
}
