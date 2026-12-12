// ---------------------------------------------------------------------------
// engine/dispatcher.rs — Opt-in Trunk Dispatcher, Rate Limiter & Metrics
// ---------------------------------------------------------------------------
//
// Strictly opt-in building blocks for Kamailio-style scale deployments.
// Zero external dependencies; simple UserAgent callers never need to touch this.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Upstream SIP trunk entry managed by `TrunkDispatcher`.
#[derive(Debug, Clone)]
pub struct Trunk {
    pub name: String,
    pub addr: SocketAddr,
    pub priority: u32,
    pub healthy: bool,
}

/// Priority-ordered round-robin trunk selector with automatic failover.
pub struct TrunkDispatcher {
    trunks: Vec<Trunk>,
    cursor: usize,
}

impl TrunkDispatcher {
    pub fn new(trunks: Vec<Trunk>) -> Self {
        Self { trunks, cursor: 0 }
    }

    /// Pick the next healthy trunk (lowest priority number wins; round-robin among ties).
    pub fn next_healthy(&mut self) -> Option<&Trunk> {
        let best_prio = self
            .trunks
            .iter()
            .filter(|t| t.healthy)
            .map(|t| t.priority)
            .min()?;

        let indices: Vec<usize> = self
            .trunks
            .iter()
            .enumerate()
            .filter(|(_, t)| t.healthy && t.priority == best_prio)
            .map(|(i, _)| i)
            .collect();

        if indices.is_empty() {
            return None;
        }
        let chosen = indices[self.cursor % indices.len()];
        self.cursor = self.cursor.wrapping_add(1);
        self.trunks.get(chosen)
    }

    /// Update a trunk's health status (e.g. from periodic `OPTIONS` pings).
    pub fn set_health(&mut self, name: &str, healthy: bool) {
        if let Some(t) = self.trunks.iter_mut().find(|t| t.name == name) {
            t.healthy = healthy;
        }
    }

    pub fn healthy_count(&self) -> usize {
        self.trunks.iter().filter(|t| t.healthy).count()
    }
}

/// Fixed-window per-IP rate limiter (anti-flood / Kamailio `pike`-style protection).
pub struct RateLimiter {
    max_requests: u32,
    window: Duration,
    buckets: Mutex<HashMap<IpAddr, (Instant, u32)>>,
}

impl RateLimiter {
    pub fn new(max_requests: u32, window: Duration) -> Self {
        Self {
            max_requests,
            window,
            buckets: Mutex::new(HashMap::new()),
        }
    }

    /// Returns `true` if the request from `ip` is allowed, `false` if rate-limited.
    pub fn allow(&self, ip: IpAddr) -> bool {
        let now = Instant::now();
        let mut map = self.buckets.lock().unwrap_or_else(|e| e.into_inner());
        let entry = map.entry(ip).or_insert((now, 0));
        if now.duration_since(entry.0) >= self.window {
            *entry = (now, 1);
            true
        } else if entry.1 < self.max_requests {
            entry.1 += 1;
            true
        } else {
            false
        }
    }
}

/// Lock-free atomic telemetry counters with Prometheus text export.
#[derive(Debug, Default)]
pub struct EngineMetrics {
    pub invites_total: AtomicU64,
    pub calls_active: AtomicU64,
    pub calls_failed: AtomicU64,
    pub rate_limited: AtomicU64,
    pub options_pings: AtomicU64,
}

impl EngineMetrics {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn inc_invites(&self) {
        self.invites_total.fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_rate_limited(&self) {
        self.rate_limited.fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_options(&self) {
        self.options_pings.fetch_add(1, Ordering::Relaxed);
    }

    /// Render metrics in standard Prometheus exposition text format.
    pub fn to_prometheus_text(&self) -> String {
        format!(
            "# TYPE zerosip_invites_total counter\n\
             zerosip_invites_total {}\n\
             # TYPE zerosip_calls_active gauge\n\
             zerosip_calls_active {}\n\
             # TYPE zerosip_calls_failed_total counter\n\
             zerosip_calls_failed_total {}\n\
             # TYPE zerosip_rate_limited_total counter\n\
             zerosip_rate_limited_total {}\n\
             # TYPE zerosip_options_pings_total counter\n\
             zerosip_options_pings_total {}\n",
            self.invites_total.load(Ordering::Relaxed),
            self.calls_active.load(Ordering::Relaxed),
            self.calls_failed.load(Ordering::Relaxed),
            self.rate_limited.load(Ordering::Relaxed),
            self.options_pings.load(Ordering::Relaxed),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_trunk_dispatcher_round_robin_and_failover() {
        let mut disp = TrunkDispatcher::new(vec![
            Trunk { name: "primary-a".into(), addr: "10.0.0.1:5060".parse().unwrap(), priority: 1, healthy: true },
            Trunk { name: "primary-b".into(), addr: "10.0.0.2:5060".parse().unwrap(), priority: 1, healthy: true },
            Trunk { name: "backup".into(), addr: "10.0.0.3:5060".parse().unwrap(), priority: 2, healthy: true },
        ]);

        assert_eq!(disp.next_healthy().unwrap().name, "primary-a");
        assert_eq!(disp.next_healthy().unwrap().name, "primary-b");

        disp.set_health("primary-a", false);
        disp.set_health("primary-b", false);
        assert_eq!(disp.healthy_count(), 1);
        assert_eq!(disp.next_healthy().unwrap().name, "backup");
    }

    #[test]
    fn test_rate_limiter_blocks_flood() {
        let rl = RateLimiter::new(2, Duration::from_secs(1));
        let ip: IpAddr = "192.0.2.10".parse().unwrap();
        assert!(rl.allow(ip));
        assert!(rl.allow(ip));
        assert!(!rl.allow(ip));
    }

    #[test]
    fn test_engine_metrics_prometheus_export() {
        let m = EngineMetrics::new();
        m.inc_invites();
        m.inc_invites();
        m.inc_rate_limited();
        m.inc_options();
        let text = m.to_prometheus_text();
        assert!(text.contains("zerosip_invites_total 2"));
        assert!(text.contains("zerosip_rate_limited_total 1"));
        assert!(text.contains("zerosip_options_pings_total 1"));
    }
}
