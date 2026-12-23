//! Ordnet eine Verbindung dem Programm zu, das sie geöffnet hat, und entscheidet daraus, wie
//! stark gefiltert wird. Der Proxy läuft auf demselben PC, deshalb kennt Windows den Prozess.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use contracts::{app_catalog, exempt_processes, AppConfig};

/// Findet den Dateinamen des Prozesses, dem der lokale Port `client_port` gehört.
pub trait ProcessResolver: Send + Sync {
    fn process_name(&self, client_port: u16, proxy_port: u16) -> Option<String>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientClass {
    /// Webbrowser: volle Filterung inklusive Entschlüsselung.
    Browser,
    /// Programm aus einem aktiven App-Profil: wird komplett in Ruhe gelassen.
    Exempt { profile: String },
    /// Alles andere: nur Domain-Filter, keine Entschlüsselung.
    Other,
}

#[derive(Debug, Clone)]
pub struct ClientInfo {
    pub process: Option<String>,
    pub class: ClientClass,
}

#[derive(Default)]
struct Rules {
    exempt: HashMap<String, String>,
    browser_only: bool,
}

pub struct ClientPolicy {
    resolver: Arc<dyn ProcessResolver>,
    rules: RwLock<Rules>,
}

impl ClientPolicy {
    pub fn new(resolver: Arc<dyn ProcessResolver>, config: &AppConfig) -> Self {
        let policy = Self {
            resolver,
            rules: RwLock::default(),
        };
        policy.apply(config);
        policy
    }

    /// Übernimmt App-Profile und Einstellungen; gilt ab der nächsten Verbindung.
    pub fn apply(&self, config: &AppConfig) {
        *self.rules.write().unwrap() = Rules {
            exempt: exempt_processes(config).into_iter().collect(),
            browser_only: config.settings.browser_only_inspection,
        };
    }

    pub fn classify(&self, client_port: u16, proxy_port: u16) -> ClientInfo {
        let process = self.resolver.process_name(client_port, proxy_port);
        let rules = self.rules.read().unwrap();
        let class = match process.as_deref() {
            Some(exe) if app_catalog().browsers.iter().any(|b| b == exe) => ClientClass::Browser,
            Some(exe) => match rules.exempt.get(exe) {
                Some(profile) => ClientClass::Exempt {
                    profile: profile.clone(),
                },
                None if rules.browser_only => ClientClass::Other,
                None => ClientClass::Browser,
            },
            None if rules.browser_only => ClientClass::Other,
            None => ClientClass::Browser,
        };
        ClientInfo { process, class }
    }
}

/// PIDs werden wiederverwendet, deshalb gilt ein gemerkter Name nur kurz.
const NAME_TTL: Duration = Duration::from_secs(10);

#[derive(Default)]
pub struct WindowsProcessResolver {
    names: Mutex<HashMap<u32, (String, Instant)>>,
}

impl ProcessResolver for WindowsProcessResolver {
    fn process_name(&self, client_port: u16, proxy_port: u16) -> Option<String> {
        let pid = owning_pid(client_port, proxy_port).filter(|pid| *pid != 0)?;
        let now = Instant::now();
        let mut names = self.names.lock().unwrap();
        names.retain(|_, (_, seen)| now.duration_since(*seen) < NAME_TTL);
        if let Some((name, _)) = names.get(&pid) {
            return Some(name.clone());
        }
        let name = image_name(pid).or_else(|| snapshot_name(pid))?;
        names.insert(pid, (name.clone(), now));
        Some(name)
    }
}

fn owning_pid(client_port: u16, proxy_port: u16) -> Option<u32> {
    use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, TCP_TABLE_OWNER_PID_CONNECTIONS,
    };
    use windows_sys::Win32::Networking::WinSock::AF_INET;

    let mut size = 32 * 1024u32;
    // Die Tabelle kann zwischen zwei Aufrufen wachsen, deshalb mehrere Versuche mit Reserve.
    for _ in 0..4 {
        // u32-Puffer: garantiert die Ausrichtung, die die Tabellenzeilen brauchen.
        let mut buf = vec![0u32; (size as usize).div_ceil(4)];
        let mut len = (buf.len() * 4) as u32;
        let res = unsafe {
            GetExtendedTcpTable(
                buf.as_mut_ptr().cast(),
                &mut len,
                0,
                u32::from(AF_INET),
                TCP_TABLE_OWNER_PID_CONNECTIONS,
                0,
            )
        };
        if res == ERROR_INSUFFICIENT_BUFFER {
            size = len + 16 * 1024;
            continue;
        }
        if res != NO_ERROR {
            return None;
        }
        let row_words = std::mem::size_of::<MIB_TCPROW_OWNER_PID>() / 4;
        let count = (buf[0] as usize).min((buf.len() - 1) / row_words);
        // SAFETY: Windows hat `count` Zeilen direkt hinter den Zähler geschrieben; die Anzahl ist
        // oben zusätzlich auf die Puffergröße begrenzt.
        let rows = unsafe {
            std::slice::from_raw_parts(buf.as_ptr().add(1).cast::<MIB_TCPROW_OWNER_PID>(), count)
        };
        let port = |raw: u32| u16::from_be(raw as u16);
        return rows
            .iter()
            .find(|r| port(r.dwLocalPort) == client_port && port(r.dwRemotePort) == proxy_port)
            .map(|r| r.dwOwningPid);
    }
    None
}

fn file_name(path: &[u16]) -> Option<String> {
    let path = String::from_utf16_lossy(path);
    let name = path.rsplit(['\\', '/']).next()?.to_ascii_lowercase();
    (!name.is_empty()).then_some(name)
}

fn image_name(pid: u32) -> Option<String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(handle);
        if ok == 0 {
            return None;
        }
        file_name(&buf[..len as usize])
    }
}

/// Geschützte Prozesse (Anti-Cheat, Virenscanner) lassen sich nicht öffnen; die Prozessliste
/// nennt ihren Namen trotzdem.
fn snapshot_name(pid: u32) -> Option<String> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = None;
        let mut more = Process32FirstW(snapshot, &mut entry);
        while more != 0 {
            if entry.th32ProcessID == pid {
                let end = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(260);
                found = file_name(&entry.szExeFile[..end]);
                break;
            }
            more = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixed(Option<&'static str>);
    impl ProcessResolver for Fixed {
        fn process_name(&self, _: u16, _: u16) -> Option<String> {
            self.0.map(str::to_string)
        }
    }

    fn class(exe: Option<&'static str>, config: &AppConfig) -> ClientClass {
        ClientPolicy::new(Arc::new(Fixed(exe)), config)
            .classify(1, 2)
            .class
    }

    #[test]
    fn only_browsers_are_inspected_and_profiles_are_exempt() {
        let mut cfg = AppConfig::default();
        assert_eq!(class(Some("chrome.exe"), &cfg), ClientClass::Browser);
        assert_eq!(class(Some("irgendwas.exe"), &cfg), ClientClass::Other);
        assert_eq!(class(None, &cfg), ClientClass::Other);
        for exe in [
            "escapefromtarkov.exe",
            "beservice.exe",
            "bsglauncher.exe",
            "chatterino.exe",
        ] {
            assert!(
                matches!(class(Some(exe), &cfg), ClientClass::Exempt { .. }),
                "{exe}"
            );
        }

        cfg.disabled_app_profiles.push("tarkov".into());
        assert_eq!(
            class(Some("escapefromtarkov.exe"), &cfg),
            ClientClass::Other
        );

        cfg.settings.browser_only_inspection = false;
        assert_eq!(class(Some("irgendwas.exe"), &cfg), ClientClass::Browser);
        assert!(matches!(
            class(Some("beservice.exe"), &cfg),
            ClientClass::Exempt { .. }
        ));
    }

    #[test]
    fn windows_finds_the_process_behind_a_socket() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let proxy_port = listener.local_addr().unwrap().port();
        let client = std::net::TcpStream::connect(("127.0.0.1", proxy_port)).unwrap();
        let _server = listener.accept().unwrap();
        let own_exe = std::env::current_exe().unwrap();
        let own_exe = own_exe
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_ascii_lowercase();
        let pid = std::process::id();
        assert_eq!(image_name(pid), Some(own_exe.clone()));
        assert_eq!(snapshot_name(pid), Some(own_exe.clone()));

        let client_port = client.local_addr().unwrap().port();
        let owner = owning_pid(client_port, proxy_port).expect("Verbindung steht in der Tabelle");
        // Wine kennt den Besitzer nicht und meldet 0; echtes Windows nennt immer den Prozess.
        if owner != 0 {
            assert_eq!(owner, pid);
            let resolver = WindowsProcessResolver::default();
            assert_eq!(
                resolver.process_name(client_port, proxy_port),
                Some(own_exe)
            );
        }
    }
}
