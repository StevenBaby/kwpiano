//! Local HTTP server (MCP JSON-RPC + browser dashboard/API routes).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;

use serde_json::{Value, json};

use super::log::mcp_log;

fn http_response(
    w: &mut impl Write,
    code: u16,
    content_type: &str,
    body: &str,
) -> std::io::Result<()> {
    let reason = match code {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "Error",
    };
    write!(
        w,
        "HTTP/1.1 {code} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Content-Type\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn http_line(w: &mut impl Write, code: u16, body: &str) -> std::io::Result<()> {
    http_response(w, code, "application/json", body)
}

pub(super) fn query_param<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query.split('&').find_map(|part| {
        let (k, v) = part.split_once('=')?;
        (k == key).then_some(v)
    })
}

fn serve_conn(stream: std::net::TcpStream) {
    let Ok(mut out) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return;
    }
    // "POST /mcp HTTP/1.1" / "GET / HTTP/1.1"
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");
    let (route, query) = path.split_once('?').unwrap_or((path, ""));
    let mut content_len = 0usize;
    loop {
        let mut h = String::new();
        match reader.read_line(&mut h) {
            Ok(0) => break,
            Ok(_) => {
                if h.trim().is_empty() {
                    break;
                }
                let lower = h.to_ascii_lowercase();
                if let Some(v) = lower.strip_prefix("content-length:") {
                    content_len = v.trim().parse().unwrap_or(0);
                }
            }
            Err(_) => return,
        }
    }
    if method == "OPTIONS" {
        let _ = http_response(&mut out, 204, "text/plain", "");
        return;
    }
    if method == "GET" {
        let (code, ctype, body) = match route {
            "/" | "/index.html" => (
                200,
                "text/html; charset=utf-8",
                super::dashboard::dashboard_html(),
            ),
            "/dashboard.css" => (
                200,
                "text/css; charset=utf-8",
                super::dashboard::style_css().to_string(),
            ),
            "/dashboard.js" => (
                200,
                "application/javascript; charset=utf-8",
                super::dashboard::app_js().to_string(),
            ),
            "/style.css" => (
                200,
                "text/css; charset=utf-8",
                super::dashboard::style_css().to_string(),
            ),
            "/app.js" => (
                200,
                "application/javascript; charset=utf-8",
                super::dashboard::app_js().to_string(),
            ),
            "/api/info" => (
                200,
                "application/json",
                super::api::api_info_json().to_string(),
            ),
            "/api/docs" => (200, "text/markdown; charset=utf-8", super::docs::guide()),
            "/api/docs/index" => (
                200,
                "application/json",
                super::docs::index_json().to_string(),
            ),
            other if other.starts_with("/api/docs/section/") => {
                let key = &other["/api/docs/section/".len()..];
                match super::docs::section_markdown(key) {
                    Some(text) => (200, "text/markdown; charset=utf-8", text),
                    None => (
                        404,
                        "application/json",
                        r#"{"error":"unknown docs section"}"#.to_string(),
                    ),
                }
            }
            "/api/metrics" => (
                200,
                "application/json",
                super::metrics::api_metrics_json().to_string(),
            ),
            "/api/viewports" => (
                200,
                "application/json",
                super::viewport::viewport_info().to_string(),
            ),
            "/api/config" => {
                match std::fs::read_to_string(crate::paths::data_dir().join("config.json")) {
                    Ok(s) => (200, "application/json", s),
                    Err(e) => (
                        200,
                        "application/json",
                        json!({"error": e.to_string()}).to_string(),
                    ),
                }
            }
            "/api/log" => (
                200,
                "application/json",
                super::api::api_log_json(query).to_string(),
            ),
            "/api/mcp-log" => (
                200,
                "application/json",
                super::api::api_mcp_log_json(query).to_string(),
            ),
            "/favicon.ico" => (204, "text/plain", String::new()),
            _ => (
                404,
                "application/json",
                r#"{"error":"not found"}"#.to_string(),
            ),
        };
        let _ = http_response(&mut out, code, ctype, &body);
        return;
    }
    if route != "/mcp" && route != "/" {
        let _ = http_line(&mut out, 404, r#"{"error":"not found"}"#);
        return;
    }
    if method != "POST" {
        let _ = http_line(
            &mut out,
            405,
            r#"{"error":"use POST /mcp or GET / for the dashboard"}"#,
        );
        return;
    }
    let mut body = vec![0u8; content_len.min(1 << 20)];
    if reader.read_exact(&mut body).is_err() {
        return;
    }
    let req: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => {
            let _ = http_line(
                &mut out,
                400,
                &json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":e.to_string()}})
                    .to_string(),
            );
            return;
        }
    };
    let resp = super::tools::handle_request(&req);
    match resp {
        Some(v) => {
            let _ = http_line(&mut out, 200, &v.to_string());
        }
        None => {
            let _ = http_line(&mut out, 200, "{}");
        }
    }
}

/// Spawn a fresh kwpiano (same exe, same arguments) and exit this process.
pub(super) fn restart_self() -> Result<u32, String> {
    let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    // On Linux, when the binary has been replaced on disk since this process
    // started (e.g. a rebuild), /proc/self/exe resolves to "<path> (deleted)"
    // which cannot be executed: strip the suffix to get the new file.
    let exe = {
        let s = exe.to_string_lossy();
        if let Some(stripped) = s.strip_suffix(" (deleted)") {
            std::path::PathBuf::from(stripped)
        } else {
            exe
        }
    };
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut cmd = std::process::Command::new(&exe);
    cmd.args(&args);
    // The new process must bypass the Windows single-instance guard while this
    // process is still shutting down (it also waits briefly in main before
    // initializing audio).
    cmd.env(crate::probe::RESTART_CHILD_ENV, "1");
    if let Ok(cwd) = std::env::current_dir() {
        cmd.current_dir(cwd);
    }
    // Never create a console window for the restarted process, even when this
    // build or the parent terminal is console-attached.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let child = cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("spawn {}: {e}", exe.display()))?;
    let pid = child.id();
    // Let the response reach the client before this process goes away.
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(200));
        std::process::exit(0);
    });
    Ok(pid)
}

/// Start the MCP HTTP server on a background thread (no-op if disabled).
pub(super) fn spawn_server() {
    let port = super::api::port_from_config();
    if port == 0 {
        return;
    }
    let host = super::api::host_from_config();
    let addr = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    std::thread::Builder::new()
        .name("kwpiano-mcp".to_string())
        .spawn(move || {
            // On `app_restart` the new process may reach this before the old
            // one has exited and released the port: retry for a couple of
            // seconds — on this thread, never blocking startup.
            let mut listener = None;
            let mut last_err = String::new();
            for _ in 0..25 {
                match TcpListener::bind(&addr) {
                    Ok(l) => {
                        listener = Some(l);
                        break;
                    }
                    Err(e) => {
                        last_err = e.to_string();
                        std::thread::sleep(std::time::Duration::from_millis(200));
                    }
                }
            }
            let Some(listener) = listener else {
                crate::log::log(format!("mcp: cannot bind {addr}: {last_err}"));
                return;
            };
            crate::log::log(format!("mcp: server on http://{addr}/mcp"));
            mcp_log(format!("server listening on http://{addr}/mcp"));
            for stream in listener.incoming() {
                if let Ok(s) = stream {
                    std::thread::spawn(move || serve_conn(s));
                }
            }
        })
        .ok();
}
