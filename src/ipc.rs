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
    /// Progress for every enabled goal, including the running session.
    #[serde(default)]
    pub goals: Vec<crate::goals::GoalProgress>,
    /// Database the TUI is using (lets clients ignore a TUI on another database).
    #[serde(default)]
    pub db_path: Option<String>,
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

/// Parses one newline-delimited JSON request, runs `handler`, and returns the
/// newline-terminated JSON response. Shared by every platform transport.
fn handle_request_line<F>(line: Option<&str>, handler: &mut F) -> Vec<u8>
where
    F: FnMut(IpcRequest) -> IpcResponse,
{
    let resp = match line {
        Some(line) => match serde_json::from_str::<IpcRequest>(line.trim()) {
            Ok(req) => handler(req),
            Err(e) => IpcResponse {
                ok: false,
                message: Some(format!("Invalid IPC request: {}", e)),
                live: None,
            },
        },
        None => IpcResponse {
            ok: false,
            message: Some("Failed to read IPC request".to_string()),
            live: None,
        },
    };
    let mut json = serde_json::to_string(&resp).unwrap_or_else(|_| "{\"ok\":false}".to_string());
    json.push('\n');
    json.into_bytes()
}

fn encode_request(req: &IpcRequest) -> Result<Vec<u8>, String> {
    let mut payload =
        serde_json::to_string(req).map_err(|e| format!("Failed to serialize request: {}", e))?;
    payload.push('\n');
    Ok(payload.into_bytes())
}

fn decode_response(line: &str) -> Result<IpcResponse, String> {
    serde_json::from_str::<IpcResponse>(line.trim())
        .map_err(|e| format!("Invalid IPC response: {}", e))
}

/// Windows named-pipe name (`\\.\pipe\<name>`). Pipe names are machine-global,
/// so the default includes the user name to keep users' TUIs apart.
/// `TOMATUI_SOCK` overrides it; only its final path component is used.
pub fn windows_pipe_name() -> String {
    if let Ok(custom) = std::env::var("TOMATUI_SOCK") {
        let custom = custom.trim();
        if !custom.is_empty() {
            let leaf = custom
                .rsplit(['/', '\\'])
                .find(|s| !s.is_empty())
                .unwrap_or(custom);
            return leaf.to_string();
        }
    }
    let user = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_default();
    let user: String = user
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .collect();
    if user.is_empty() {
        "tomatui.sock".to_string()
    } else {
        format!("tomatui-{}.sock", user)
    }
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
            // Only this user may connect: the socket can pause, stop and
            // relabel sessions.
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
            }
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
                        // On macOS/BSD an accepted socket inherits the listener's
                        // O_NONBLOCK, so a client that hasn't written yet would read
                        // as WouldBlock and get hung up on. Block (with a timeout).
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
                        let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));
                        let mut line = String::new();
                        let read_ok = {
                            let mut reader = BufReader::new(&stream);
                            reader.read_line(&mut line).is_ok()
                        };
                        let out =
                            handle_request_line(read_ok.then_some(line.as_str()), &mut handler);
                        let _ = stream.write_all(&out);
                        let _ = stream.flush();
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
        stream
            .write_all(&encode_request(req)?)
            .map_err(|e| format!("Failed to send IPC request: {}", e))?;
        stream
            .flush()
            .map_err(|e| format!("Failed to flush IPC request: {}", e))?;

        let mut reader = BufReader::new(&stream);
        let mut line = String::new();
        reader
            .read_line(&mut line)
            .map_err(|e| format!("Failed to read IPC response: {}", e))?;
        decode_response(&line)
    }

    pub fn send_request(req: &IpcRequest) -> Result<IpcResponse, String> {
        send_request_to(&default_socket_path(), req)
    }
}

#[cfg(windows)]
mod windows_impl {
    use super::*;
    use interprocess::local_socket::{
        prelude::*, GenericNamespaced, ListenerNonblockingMode, ListenerOptions, Stream,
    };
    use std::io::{BufRead, BufReader, Write};
    use std::time::Duration;

    /// Live IPC over a Windows named pipe (`\\.\pipe\tomatui-<user>.sock`).
    pub struct IpcServer {
        listener: interprocess::local_socket::Listener,
        path: PathBuf,
    }

    fn pipe_display(name: &str) -> PathBuf {
        PathBuf::from(format!(r"\\.\pipe\{}", name))
    }

    impl IpcServer {
        /// On Windows only the final component of `path` is used as the pipe name.
        pub fn bind(path: &Path) -> std::io::Result<Self> {
            let leaf = path
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(windows_pipe_name);
            Self::bind_name(&leaf)
        }

        fn bind_name(name: &str) -> std::io::Result<Self> {
            let ns = name.to_ns_name::<GenericNamespaced>()?;
            let listener = ListenerOptions::new()
                .name(ns)
                .nonblocking(ListenerNonblockingMode::Accept)
                .create_sync()?;
            Ok(Self {
                listener,
                path: pipe_display(name),
            })
        }

        pub fn bind_default() -> Option<Self> {
            Self::bind_name(&windows_pipe_name()).ok()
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
                    Ok(stream) => {
                        let _ = stream.set_recv_timeout(Some(Duration::from_millis(250)));
                        let _ = stream.set_send_timeout(Some(Duration::from_millis(250)));
                        let mut reader = BufReader::new(stream);
                        let mut line = String::new();
                        let read_ok = reader.read_line(&mut line).is_ok();
                        let out =
                            handle_request_line(read_ok.then_some(line.as_str()), &mut handler);
                        let stream = reader.get_mut();
                        let _ = stream.write_all(&out);
                        let _ = stream.flush();
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(_) => break,
                }
            }
        }
    }

    pub fn send_request_to(path: &Path, req: &IpcRequest) -> Result<IpcResponse, String> {
        let leaf = path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(windows_pipe_name);
        send_request_named(&leaf, req)
    }

    fn send_request_named(name: &str, req: &IpcRequest) -> Result<IpcResponse, String> {
        let not_running = || {
            format!(
                "No running tomatui TUI instance found (pipe: {})",
                pipe_display(name).display()
            )
        };
        let ns = name
            .to_ns_name::<GenericNamespaced>()
            .map_err(|_| not_running())?;
        let stream = Stream::connect(ns).map_err(|_| not_running())?;
        let _ = stream.set_recv_timeout(Some(Duration::from_secs(2)));
        let _ = stream.set_send_timeout(Some(Duration::from_secs(2)));
        let mut reader = BufReader::new(stream);
        {
            let stream = reader.get_mut();
            stream
                .write_all(&encode_request(req)?)
                .map_err(|e| format!("Failed to send IPC request: {}", e))?;
            stream
                .flush()
                .map_err(|e| format!("Failed to flush IPC request: {}", e))?;
        }
        let mut line = String::new();
        reader
            .read_line(&mut line)
            .map_err(|e| format!("Failed to read IPC response: {}", e))?;
        decode_response(&line)
    }

    pub fn send_request(req: &IpcRequest) -> Result<IpcResponse, String> {
        send_request_named(&windows_pipe_name(), req)
    }
}

#[cfg(not(any(unix, windows)))]
mod fallback_impl {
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
        Err("Live IPC is not supported on this platform".to_string())
    }

    pub fn send_request(req: &IpcRequest) -> Result<IpcResponse, String> {
        send_request_to(&default_socket_path(), req)
    }
}

#[cfg(not(any(unix, windows)))]
pub use fallback_impl::{send_request, send_request_to, IpcServer};
#[cfg(unix)]
pub use unix_impl::{send_request, send_request_to, IpcServer};
#[cfg(windows)]
pub use windows_impl::{send_request, send_request_to, IpcServer};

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
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&sock).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "socket must be owner-only");
        }
        // Restricted sandboxes (e.g. macOS Seatbelt) may forbid UnixStream::connect
        if let Err(e) = std::os::unix::net::UnixStream::connect(&sock) {
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                return;
            }
        }

        let client_sock = sock.clone();
        let handle =
            std::thread::spawn(move || send_request_to(&client_sock, &IpcRequest::Status).unwrap());

        // Poll until the client connects (generous deadline: parallel test runs are slow)
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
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
                        goals: Vec::new(),
                        db_path: None,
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
