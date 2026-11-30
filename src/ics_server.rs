use crate::db::{Database, SessionFilter};
use crate::ics;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::thread::{self, JoinHandle};
use std::time::Duration;

pub const DEFAULT_CALENDAR_PORT: u16 = 17420;

/// Background handle for the read-only `127.0.0.1` HTTP iCalendar feed.
/// Shuts down cleanly on `Drop` so toggling the setting off releases the port immediately.
pub struct IcsServerHandle {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
    pub port: u16,
    pub db_path: PathBuf,
}

impl IcsServerHandle {
    pub fn start(db_path: PathBuf, port: u16) -> std::io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        listener.set_nonblocking(true)?;
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let bg_path = db_path.clone();

        let join = thread::spawn(move || {
            serve_loop(listener, &bg_path, &stop_bg);
        });

        Ok(Self {
            stop,
            join: Some(join),
            port,
            db_path,
        })
    }
}

impl Drop for IcsServerHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

/// Runs the local `127.0.0.1` iCalendar server in the foreground (ideal for `launchd`,
/// `systemd --user`, Windows Task Scheduler, or a dedicated terminal).
pub fn serve_blocking(db_path: &Path, port: u16) -> Result<(), String> {
    let listener = TcpListener::bind(("127.0.0.1", port))
        .map_err(|e| format!("Failed to bind 127.0.0.1:{}: {}", port, e))?;
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("Failed to configure socket: {}", e))?;
    let stop = Arc::new(AtomicBool::new(false));
    serve_loop(listener, db_path, &stop);
    Ok(())
}

fn serve_loop(listener: TcpListener, db_path: &Path, stop: &AtomicBool) {
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                handle_connection(stream, db_path);
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(80));
            }
            Err(_) => {
                thread::sleep(Duration::from_millis(150));
            }
        }
    }
}

fn handle_connection(mut stream: TcpStream, db_path: &Path) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));

    let (method, raw_path, if_none_match) = {
        let mut reader = BufReader::new(&stream);
        let mut first_line = String::new();
        if reader.read_line(&mut first_line).is_err() || first_line.trim().is_empty() {
            return;
        }
        let mut parts = first_line.split_whitespace();
        let method = parts.next().unwrap_or_default().to_string();
        let raw_path = parts.next().unwrap_or("/").to_string();
        let mut if_none_match: Option<String> = None;

        for _ in 0..32 {
            let mut hdr = String::new();
            if reader.read_line(&mut hdr).is_err() || hdr.trim().is_empty() {
                break;
            }
            if let Some((k, v)) = hdr.split_once(':') {
                if k.trim().eq_ignore_ascii_case("if-none-match") {
                    if_none_match = Some(v.trim().to_string());
                }
            }
        }
        (method, raw_path, if_none_match)
    };

    if method != "GET" && method != "HEAD" {
        let _ = write_http(
            &mut stream,
            "405 Method Not Allowed",
            "text/plain; charset=utf-8",
            None,
            "Method Not Allowed\n",
            false,
        );
        return;
    }

    let path_only = raw_path.split('?').next().unwrap_or("/");
    let is_head = method == "HEAD";

    let Ok(db) = Database::open(db_path) else {
        let _ = write_http(
            &mut stream,
            "500 Internal Server Error",
            "text/plain; charset=utf-8",
            None,
            "Could not open tomatui database\n",
            is_head,
        );
        return;
    };

    let response = build_route_response(&db, path_only, if_none_match.as_deref());
    match response {
        RouteResponse::Ok {
            content_type,
            etag,
            body,
        } => {
            let _ = write_http(
                &mut stream,
                "200 OK",
                content_type,
                Some(&etag),
                &body,
                is_head,
            );
        }
        RouteResponse::NotModified { etag } => {
            let _ = write_not_modified(&mut stream, &etag);
        }
        RouteResponse::NotFound => {
            let _ = write_http(
                &mut stream,
                "404 Not Found",
                "text/plain; charset=utf-8",
                None,
                "Not Found. Try /tomatui.ics, /space/<Space>.ics, or /spaces.json\n",
                is_head,
            );
        }
    }
}

pub enum RouteResponse {
    Ok {
        content_type: &'static str,
        etag: String,
        body: String,
    },
    NotModified {
        etag: String,
    },
    NotFound,
}

pub fn build_route_response(
    db: &Database,
    path: &str,
    if_none_match: Option<&str>,
) -> RouteResponse {
    if path == "/" || path == "/tomatui.ics" {
        let body = db
            .export_ics(&SessionFilter::default(), "tomatui")
            .unwrap_or_default();
        return finish_with_etag("text/calendar; charset=utf-8", body, if_none_match);
    }

    if path == "/spaces.json" {
        let spaces = db.list_spaces().unwrap_or_default();
        let body = serde_json::to_string_pretty(&serde_json::json!({
            "all": "/tomatui.ics",
            "spaces": spaces.iter().map(|s| {
                serde_json::json!({
                    "space": s,
                    "path": format!("/space/{}.ics", percent_encode(s))
                })
            }).collect::<Vec<_>>()
        }))
        .unwrap_or_else(|_| "{}".to_string());
        return finish_with_etag("application/json; charset=utf-8", body, if_none_match);
    }

    if let Some(rest) = path.strip_prefix("/space/") {
        if let Some(raw_space) = rest.strip_suffix(".ics") {
            let space_name = percent_decode(raw_space);
            if !space_name.trim().is_empty() {
                let cal_name = format!("tomatui — {}", space_name);
                let body = db
                    .export_ics(
                        &SessionFilter {
                            space: Some(space_name),
                            ..Default::default()
                        },
                        &cal_name,
                    )
                    .unwrap_or_default();
                return finish_with_etag("text/calendar; charset=utf-8", body, if_none_match);
            }
        }
    }

    RouteResponse::NotFound
}

fn finish_with_etag(
    content_type: &'static str,
    body: String,
    if_none_match: Option<&str>,
) -> RouteResponse {
    let etag = ics::etag_for(&body);
    if if_none_match.is_some_and(|inm| inm == etag) {
        RouteResponse::NotModified { etag }
    } else {
        RouteResponse::Ok {
            content_type,
            etag,
            body,
        }
    }
}

fn write_http(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    etag: Option<&str>,
    body: &str,
    head_only: bool,
) -> std::io::Result<()> {
    let mut header = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-cache\r\nConnection: close\r\n",
        status,
        content_type,
        body.len()
    );
    if let Some(tag) = etag {
        header.push_str(&format!("ETag: {}\r\n", tag));
    }
    header.push_str("\r\n");
    stream.write_all(header.as_bytes())?;
    if !head_only {
        stream.write_all(body.as_bytes())?;
    }
    stream.flush()
}

fn write_not_modified(stream: &mut TcpStream, etag: &str) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 304 Not Modified\r\nETag: {}\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n",
        etag
    );
    stream.write_all(header.as_bytes())?;
    stream.flush()
}

pub fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

pub fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::SessionStatus;
    use crate::timer::PomodoroPhase;

    #[test]
    fn test_route_responses_and_etag_304() {
        let db = Database::open_in_memory().unwrap();
        let p = db
            .get_or_create_project_in_space("backend-api", Some("My Client"), None)
            .unwrap();
        let s = db
            .start_session(PomodoroPhase::Work, 25, Some(&p.id), None, "Done")
            .unwrap();
        db.finish_session(&s.id, SessionStatus::Completed, 1500)
            .unwrap();

        let (etag, body) = match build_route_response(&db, "/tomatui.ics", None) {
            RouteResponse::Ok { etag, body, .. } => (etag, body),
            _ => panic!("expected 200 OK"),
        };
        assert!(body.contains("My Client · backend-api"));

        // Matching If-None-Match yields 304 Not Modified
        assert!(matches!(
            build_route_response(&db, "/tomatui.ics", Some(&etag)),
            RouteResponse::NotModified { .. }
        ));

        // Percent-encoded Space route works
        let encoded = format!("/space/{}.ics", percent_encode("My Client"));
        match build_route_response(&db, &encoded, None) {
            RouteResponse::Ok { body, .. } => {
                assert!(body.contains("X-WR-CALNAME:tomatui — My Client"));
                assert!(body.contains("My Client · backend-api"));
            }
            _ => panic!("expected 200 OK for space feed"),
        }

        // Unknown route yields 404
        assert!(matches!(
            build_route_response(&db, "/nope", None),
            RouteResponse::NotFound
        ));
    }
}
