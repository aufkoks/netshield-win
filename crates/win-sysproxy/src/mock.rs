use std::sync::{Arc, Mutex};

use chrono::Utc;
use contracts::{ContractError, LoopbackAddr, ProxySnapshot, SystemProxyManager};

#[derive(Debug)]
struct MockState {
    current: ProxySnapshot,
    enable_calls: usize,
    restore_calls: usize,
    emergency_calls: usize,
}

/// Seiteneffektfreier In-Memory-Proxy-Manager für Unit- und Integrationstests.
/// Verändert niemals die echte Windows-Registry.
#[derive(Debug, Clone)]
pub struct InMemoryProxyManager {
    state: Arc<Mutex<MockState>>,
}

impl InMemoryProxyManager {
    pub fn new(initial: ProxySnapshot) -> Self {
        Self {
            state: Arc::new(Mutex::new(MockState {
                current: initial,
                enable_calls: 0,
                restore_calls: 0,
                emergency_calls: 0,
            })),
        }
    }

    pub fn disabled() -> Self {
        Self::new(ProxySnapshot::disabled())
    }

    pub fn current(&self) -> ProxySnapshot {
        self.state.lock().unwrap().current.clone()
    }

    pub fn enable_calls(&self) -> usize {
        self.state.lock().unwrap().enable_calls
    }

    pub fn restore_calls(&self) -> usize {
        self.state.lock().unwrap().restore_calls
    }

    pub fn emergency_calls(&self) -> usize {
        self.state.lock().unwrap().emergency_calls
    }
}

impl SystemProxyManager for InMemoryProxyManager {
    fn capture_snapshot(&self) -> Result<ProxySnapshot, ContractError> {
        let mut s = self.state.lock().unwrap().current.clone();
        s.captured_at = Utc::now();
        Ok(s)
    }

    fn enable_proxy(&self, addr: LoopbackAddr, bypass_list: &str) -> Result<(), ContractError> {
        let mut st = self.state.lock().unwrap();
        st.enable_calls += 1;
        st.current = ProxySnapshot {
            proxy_enable: Some(1),
            proxy_server: Some(addr.to_host_port()),
            proxy_override: Some(bypass_list.to_string()),
            captured_at: Utc::now(),
        };
        Ok(())
    }

    fn restore_snapshot(&self, snapshot: &ProxySnapshot) -> Result<(), ContractError> {
        let mut st = self.state.lock().unwrap();
        st.restore_calls += 1;
        st.current = snapshot.clone();
        Ok(())
    }

    fn emergency_disable(&self) -> Result<(), ContractError> {
        let mut st = self.state.lock().unwrap();
        st.emergency_calls += 1;
        st.current.proxy_enable = Some(0);
        if let Some(ref server) = st.current.proxy_server {
            if server.starts_with("127.0.0.1:") {
                st.current.proxy_server = None;
            }
        }
        Ok(())
    }
}
