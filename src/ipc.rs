use crate::ids::SessionId;
use crate::timer::PomodoroPhase;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum IpcRequest {
    Status,
    Pause,
    Resume,
    Toggle,
    Skip,
    Stop,
    Switch {
        #[serde(default)]
        space: Option<String>,
        #[serde(default)]
        project: Option<String>,
        #[serde(default)]
        activity: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveStatus {
    pub mode: String,
    pub status: String,
    pub phase: PomodoroPhase,
    pub current_batch: u32,
    pub total_batches: u32,
    pub elapsed_secs: u32,
    pub remaining_secs: u32,
    pub total_secs: u32,
    pub progress_pct: u8,
    pub space: Option<String>,
    pub project: Option<String>,
    pub activity: Option<String>,
    pub note: String,
    pub active_session_id: Option<SessionId>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live: Option<LiveStatus>,
}

pub fn default_socket_path() -> PathBuf {
    if let Ok(custom) = std::env::var("TOMATUI_SOCK") {
        if !custom.trim().is_empty() {
            return PathBuf::from(custom.trim());
        }
    }
    if let Some(proj_dirs) = ProjectDirs::from("com", "tomatui", "tomatui") {
        if let Some(runtime) = proj_dirs.runtime_dir() {
            return runtime.join("tomatui.sock");
        }
        return proj_dirs.data_dir().join("tomatui.sock");
    }
    std::env::temp_dir().join("tomatui.sock")
}

#[cfg(unix)]
mod unix_impl {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::time::Duration;

    pub struct IpcServer {
        listener: UnixListener,
        path: PathBuf,
    }

    impl IpcServer {
        pub fn bind(path: &Path) -> std::io::Result<Self> {
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    let _ = std::fs::create_dir_all(parent);
                }
            }
            // If an old socket file exists, check if it's stale before replacing
            if path.exists() {
                if UnixStream::connect(path).is_err() {
                    let _ = std::fs::remove_file(path);
                } else {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::AddrInUse,
                        "another tomatui TUI instance is already listening",
                    ));
                }
            }
            let listener = UnixListener::bind(path)?;
            listener.set_nonblocking(true)?;
            Ok(Self {
                listener,
                path: path.to_path_buf(),
            })
        }

        pub fn bind_default() -> Option<Self> {
            Self::bind(&default_socket_path()).ok()
        }

        pub fn path(&self) -> &Path {
            &self.path
        }

        /// Non-blocking drain of any pending IPC requests, invoking `handler` for each.
        pub fn poll<F>(&self, mut handler: F)
        where
            F: FnMut(IpcRequest) -> IpcResponse,
        {
            loop {
                match self.listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
                        let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));
                        let mut line = String::new();
                        let read_ok = {
                            let mut reader = BufReader::new(&stream);
                            reader.read_line(&mut line).is_ok()
                        };
                        let resp = if read_ok {
                            match serde_json::from_str::<IpcRequest>(line.trim()) {
                                Ok(req) => handler(req),
                                Err(e) => IpcResponse {
                                    ok: false,
                                    message: Some(format!("Invalid IPC request: {}", e)),
                                    live: None,
                                },
                            }
                        } else {
                            IpcResponse {
                                ok: false,
                                message: Some("Failed to read IPC request".to_string()),
                                live: None,
                            }
                        };
                        if let Ok(mut json) = serde_json::to_string(&resp) {
                            json.push('\n');
                            let _ = stream.write_all(json.as_bytes());
                            let _ = stream.flush();
                        }
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(_) => break,
                }
            }
        }
    }

    impl Drop for IpcServer {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    pub fn send_request_to(path: &Path, req: &IpcRequest) -> Result<IpcResponse, String> {
        let mut stream = UnixStream::connect(path).map_err(|_| {
            format!(
                "No running tomatui TUI instance found (socket: {})",
                path.display()
            )
        })?;
        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
        let mut payload = serde_json::to_string(req)
            .map_err(|e| format!("Failed to serialize request: {}", e))?;
        payload.push('\n');
        stream
            .write_all(payload.as_bytes())
            .map_err(|e| format!("Failed to send IPC request: {}", e))?;
        stream
            .flush()
            .map_err(|e| format!("Failed to flush IPC request: {}", e))?;

        let mut reader = BufReader::new(&stream);
        let mut line = String::new();
        reader
            .read_line(&mut line)
            .map_err(|e| format!("Failed to read IPC response: {}", e))?;
        serde_json::from_str::<IpcResponse>(line.trim())
            .map_err(|e| format!("Invalid IPC response: {}", e))
    }

    pub fn send_request(req: &IpcRequest) -> Result<IpcResponse, String> {
        send_request_to(&default_socket_path(), req)
    }
}

#[cfg(not(unix))]
mod unix_impl {
    use super::*;

    pub struct IpcServer;

    impl IpcServer {
        pub fn bind(_path: &Path) -> std::io::Result<Self> {
            Ok(Self)
        }

        pub fn bind_default() -> Option<Self> {
            None
        }

        pub fn poll<F>(&self, _handler: F)
        where
            F: FnMut(IpcRequest) -> IpcResponse,
        {
        }
    }

    pub fn send_request_to(_path: &Path, _req: &IpcRequest) -> Result<IpcResponse, String> {
        Err("Live IPC over Unix domain sockets is only supported on Unix platforms".to_string())
    }

    pub fn send_request(req: &IpcRequest) -> Result<IpcResponse, String> {
        send_request_to(&default_socket_path(), req)
    }
}

pub use unix_impl::{send_request, send_request_to, IpcServer};

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn test_ipc_json_protocol_round_trip() {
        let req = IpcRequest::Switch {
            space: Some("Work".to_string()),
            project: Some("backend-api".to_string()),
            activity: Some("API schema".to_string()),
        };
        let wire = serde_json::to_string(&req).unwrap();
        let decoded: IpcRequest = serde_json::from_str(&wire).unwrap();
        assert!(matches!(
            decoded,
            IpcRequest::Switch {
                space: Some(_),
                project: Some(_),
                activity: Some(_)
            }
        ));
    }

    #[test]
    fn test_unix_ipc_round_trip() {
        let short_id = &uuid::Uuid::new_v4().to_string()[..8];
        let sock = PathBuf::from(format!("/tmp/tomatui_t_{}.sock", short_id));
        let server = match IpcServer::bind(&sock) {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => return,
            Err(e) => panic!("bind failed: {}", e),
        };
        // Restricted sandboxes (e.g. macOS Seatbelt) may forbid UnixStream::connect
        if let Err(e) = std::os::unix::net::UnixStream::connect(&sock) {
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                return;
            }
        }

        let client_sock = sock.clone();
        let handle =
            std::thread::spawn(move || send_request_to(&client_sock, &IpcRequest::Status).unwrap());

        // Poll briefly until client connects
        for _ in 0..50 {
            let mut handled = false;
            server.poll(|req| {
                handled = true;
                assert!(matches!(req, IpcRequest::Status));
                IpcResponse {
                    ok: true,
                    message: Some("ok".to_string()),
                    live: Some(LiveStatus {
                        mode: "timer".to_string(),
                        status: "running".to_string(),
                        phase: PomodoroPhase::Work,
                        current_batch: 1,
                        total_batches: 2,
                        elapsed_secs: 0,
                        remaining_secs: 1500,
                        total_secs: 1500,
                        progress_pct: 0,
                        space: Some("Work".to_string()),
                        project: Some("backend-api".to_string()),
                        activity: None,
                        note: String::new(),
                        active_session_id: None,
                    }),
                }
            });
            if handled {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }

        let resp = handle.join().unwrap();
        assert!(resp.ok);
        let live = resp.live.unwrap();
        assert_eq!(live.status, "running");
        assert_eq!(live.space.as_deref(), Some("Work"));
        drop(server);
        assert!(!sock.exists());
    }
}
