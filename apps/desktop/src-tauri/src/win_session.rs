use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr;
use std::sync::{Arc, OnceLock};
use std::thread::{self, JoinHandle};

use tracing::{info, warn};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, PostMessageW,
    PostQuitMessage, RegisterClassW, TranslateMessage, UnregisterClassW, MSG, WM_CLOSE,
    WM_DESTROY, WM_ENDSESSION, WM_QUERYENDSESSION, WNDCLASSW, WS_OVERLAPPEDWINDOW,
};

type ShutdownCallback = Arc<dyn Fn(&'static str) + Send + Sync>;

static SESSION_CALLBACK: OnceLock<ShutdownCallback> = OnceLock::new();

/// Hintergrund-Thread mit unsichtbarem Top-Level-Win32-Fenster, das
/// `WM_QUERYENDSESSION` und `WM_ENDSESSION` bei Windows-Abmeldung / Herunterfahren empfängt
/// und den Windows-Systemproxy garantiert sofort wiederherstellt.
pub struct WindowsSessionWatcher {
    hwnd: usize,
    thread: Option<JoinHandle<()>>,
}

impl WindowsSessionWatcher {
    pub fn spawn<F>(on_session_end: F) -> Result<Self, String>
    where
        F: Fn(&'static str) + Send + Sync + 'static,
    {
        let _ = SESSION_CALLBACK.set(Arc::new(on_session_end));

        let (tx, rx) = std::sync::mpsc::channel::<Result<usize, String>>();

        let handle = thread::Builder::new()
            .name("netshield-win-session-watcher".to_string())
            .spawn(move || {
                let class_name: Vec<u16> = OsStr::new("NetShieldWinSessionWatcherClass")
                    .encode_wide()
                    .chain(std::iter::once(0))
                    .collect();
                let window_title: Vec<u16> = OsStr::new("NetShieldWinSessionWatcher")
                    .encode_wide()
                    .chain(std::iter::once(0))
                    .collect();

                unsafe {
                    let hinstance = GetModuleHandleW(ptr::null());
                    let wc = WNDCLASSW {
                        style: 0,
                        lpfnWndProc: Some(session_wnd_proc),
                        cbClsExtra: 0,
                        cbWndExtra: 0,
                        hInstance: hinstance,
                        hIcon: ptr::null_mut(),
                        hCursor: ptr::null_mut(),
                        hbrBackground: ptr::null_mut(),
                        lpszMenuName: ptr::null(),
                        lpszClassName: class_name.as_ptr(),
                    };

                    // RegisterClassW kann fehlschlagen, wenn Klasse bereits registriert ist;
                    // CreateWindowExW liefert danach trotzdem ein gültiges HWND.
                    let _ = RegisterClassW(&wc);

                    // Top-Level unsichtbares Fenster (NICHT HWND_MESSAGE!), damit Windows
                    // WM_QUERYENDSESSION und WM_ENDSESSION zuverlässig zustellt.
                    let hwnd = CreateWindowExW(
                        0,
                        class_name.as_ptr(),
                        window_title.as_ptr(),
                        WS_OVERLAPPEDWINDOW,
                        0,
                        0,
                        0,
                        0,
                        ptr::null_mut(),
                        ptr::null_mut(),
                        hinstance,
                        ptr::null(),
                    );

                    if hwnd.is_null() {
                        let _ = tx.send(Err(
                            "Verstecktes Session-Watcher-Fenster konnte nicht erzeugt werden"
                                .to_string(),
                        ));
                        return;
                    }

                    let _ = tx.send(Ok(hwnd as usize));

                    let mut msg: MSG = std::mem::zeroed();
                    while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }

                    let _ = UnregisterClassW(class_name.as_ptr(), hinstance);
                }
            })
            .map_err(|e| format!("Session-Watcher-Thread konnte nicht gestartet werden: {e}"))?;

        let hwnd = rx
            .recv()
            .map_err(|e| format!("Session-Watcher-Handshake fehlgeschlagen: {e}"))??;

        info!("Win32 WM_QUERYENDSESSION/WM_ENDSESSION Cleanup-Watcher aktiv");
        Ok(Self {
            hwnd,
            thread: Some(handle),
        })
    }
}

impl Drop for WindowsSessionWatcher {
    fn drop(&mut self) {
        if self.hwnd != 0 {
            unsafe {
                let _ = PostMessageW(self.hwnd as HWND, WM_CLOSE, 0, 0);
            }
            self.hwnd = 0;
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

unsafe extern "system" fn session_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_QUERYENDSESSION => {
            warn!("WM_QUERYENDSESSION empfangen — stelle Windows-Systemproxy vorsorglich wieder her");
            if let Some(cb) = SESSION_CALLBACK.get() {
                cb("WM_QUERYENDSESSION");
            }
            1 // TRUE: Windows-Abmeldung/Herunterfahren nicht blockieren
        }
        WM_ENDSESSION => {
            if wparam != 0 {
                warn!("WM_ENDSESSION empfangen — führe finalen Proxy-Cleanup aus");
                if let Some(cb) = SESSION_CALLBACK.get() {
                    cb("WM_ENDSESSION");
                }
            }
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
