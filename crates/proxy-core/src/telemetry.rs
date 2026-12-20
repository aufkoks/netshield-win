use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::RwLock;

use chrono::Utc;
use contracts::{ProxyStats, TrafficDisposition, TrafficEvent};
use tokio::sync::broadcast;

const MAX_RECENT_EVENTS: usize = 500;
const BROADCAST_CAPACITY: usize = 1024;

#[derive(Default)]
struct DomainCounters {
    total: u64,
    blocked: u64,
    allowed: u64,
    bypassed: u64,
}

pub struct Telemetry {
    next_id: AtomicU64,
    total_requests: AtomicU64,
    blocked_requests: AtomicU64,
    allowed_requests: AtomicU64,
    bypassed_connections: AtomicU64,
    paused_allowed_requests: AtomicU64,
    error_requests: AtomicU64,
    recent: RwLock<VecDeque<TrafficEvent>>,
    domains: RwLock<HashMap<String, DomainCounters>>,
    tx: broadcast::Sender<TrafficEvent>,
}

impl Default for Telemetry {
    fn default() -> Self {
        Self::new()
    }
}

impl Telemetry {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(BROADCAST_CAPACITY);
        Self {
            next_id: AtomicU64::new(1),
            total_requests: AtomicU64::new(0),
            blocked_requests: AtomicU64::new(0),
            allowed_requests: AtomicU64::new(0),
            bypassed_connections: AtomicU64::new(0),
            paused_allowed_requests: AtomicU64::new(0),
            error_requests: AtomicU64::new(0),
            recent: RwLock::new(VecDeque::with_capacity(MAX_RECENT_EVENTS)),
            domains: RwLock::new(HashMap::new()),
            tx,
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<TrafficEvent> {
        self.tx.subscribe()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &self,
        method: String,
        host: String,
        url: String,
        is_https: bool,
        disposition: TrafficDisposition,
        matched_rule: Option<String>,
        list_id: Option<String>,
        status_code: Option<u16>,
        cosmetic_applied: bool,
    ) {
        self.total_requests.fetch_add(1, Ordering::Relaxed);
        match disposition {
            TrafficDisposition::Allowed => {
                self.allowed_requests.fetch_add(1, Ordering::Relaxed);
            }
            TrafficDisposition::Blocked => {
                self.blocked_requests.fetch_add(1, Ordering::Relaxed);
            }
            TrafficDisposition::Bypassed => {
                self.bypassed_connections.fetch_add(1, Ordering::Relaxed);
            }
            TrafficDisposition::PausedAllow => {
                self.paused_allowed_requests.fetch_add(1, Ordering::Relaxed);
            }
            TrafficDisposition::Error => {
                self.error_requests.fetch_add(1, Ordering::Relaxed);
            }
        }

        let norm_host = normalize_domain(&host);
        {
            let mut domains = self.domains.write().unwrap();
            let entry = domains.entry(norm_host.clone()).or_default();
            entry.total += 1;
            match disposition {
                TrafficDisposition::Allowed | TrafficDisposition::PausedAllow => entry.allowed += 1,
                TrafficDisposition::Blocked => entry.blocked += 1,
                TrafficDisposition::Bypassed => entry.bypassed += 1,
                TrafficDisposition::Error => {}
            }
        }

        let event = TrafficEvent {
            id: self.next_id.fetch_add(1, Ordering::Relaxed),
            timestamp: Utc::now(),
            method,
            host: norm_host,
            url,
            is_https,
            disposition,
            matched_rule,
            list_id,
            status_code,
            cosmetic_applied,
        };

        {
            let mut recent = self.recent.write().unwrap();
            if recent.len() >= MAX_RECENT_EVENTS {
                recent.pop_front();
            }
            recent.push_back(event.clone());
        }

        let _ = self.tx.send(event);
    }

    pub fn stats(&self) -> ProxyStats {
        ProxyStats {
            total_requests: self.total_requests.load(Ordering::Relaxed),
            blocked_requests: self.blocked_requests.load(Ordering::Relaxed),
            allowed_requests: self.allowed_requests.load(Ordering::Relaxed),
            bypassed_connections: self.bypassed_connections.load(Ordering::Relaxed),
            paused_allowed_requests: self.paused_allowed_requests.load(Ordering::Relaxed),
            error_requests: self.error_requests.load(Ordering::Relaxed),
        }
    }

    pub fn recent_events(&self, limit: usize, domain_filter: Option<&str>) -> Vec<TrafficEvent> {
        let filter = domain_filter.map(normalize_domain).filter(|s| !s.is_empty());
        let recent = self.recent.read().unwrap();
        recent
            .iter()
            .rev()
            .filter(|ev| match &filter {
                Some(f) => ev.host == *f || ev.host.ends_with(&format!(".{f}")),
                None => true,
            })
            .take(limit)
            .cloned()
            .collect()
    }

    pub fn domain_counts(&self, domain: &str) -> (u64, u64, u64, u64) {
        let norm = normalize_domain(domain);
        let domains = self.domains.read().unwrap();
        let (mut total, mut blocked, mut allowed, mut bypassed) = (0, 0, 0, 0);
        for (host, c) in domains.iter() {
            if host == &norm || host.ends_with(&format!(".{norm}")) {
                total += c.total;
                blocked += c.blocked;
                allowed += c.allowed;
                bypassed += c.bypassed;
            }
        }
        (total, blocked, allowed, bypassed)
    }
}

pub fn normalize_domain(host: &str) -> String {
    host.trim()
        .trim_start_matches('[')
        .split(']')
        .next()
        .unwrap_or(host)
        .split(':')
        .next()
        .unwrap_or(host)
        .trim_end_matches('.')
        .to_ascii_lowercase()
}
