//! Local HTTP server (MCP JSON-RPC + browser dashboard/API routes).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde_json::{Value, json};

use super::log::mcp_log;

fn dashboard_html_with_token(html: &str, token: &str) -> String {
    let token_q = format!("?token={token}");
    let html = html
        .replace(
            "href=\"style.css\"",
            &format!("href=\"style.css{token_q}\""),
        )
        .replace("src=\"app.js\"", &format!("src=\"app.js{token_q}\""));
    let js = format!(
        "<script>window.KWPIANO_TOKEN = {};</script>\n",
        json!(token)
    );
    html.replace(
        "<script src=\"app.js?token=",
        &format!("{js}<script src=\"app.js?token="),
    )
}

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
        401 => "Unauthorized",
        404 => "Not Found",
        403 => "Forbidden",
        405 => "Method Not Allowed",
        _ => "Error",
    };
    write!(
        w,
        "HTTP/1.1 {code} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Content-Type, X-KWPIANO-Token, Authorization\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nConnection: close\r\n\r\n{body}",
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

fn docs_lang_setting(query: &str) -> super::docs::DocsLang {
    if query_param(query, "lang").is_some_and(|v| v.eq_ignore_ascii_case("en")) {
        super::docs::DocsLang::En
    } else {
        super::docs::DocsLang::Zh
    }
}

fn docs_lang(route: &str, query: &str) -> super::docs::DocsLang {
    if route.starts_with("/api/docs/en") {
        super::docs::DocsLang::En
    } else {
        docs_lang_setting(query)
    }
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
    let mut authorization = String::new();
    let mut x_token = String::new();
    loop {
        let mut h = String::new();
        match reader.read_line(&mut h) {
            Ok(0) => break,
            Ok(_) => {
                if h.trim().is_empty() {
                    break;
                }
                let Some((name, value)) = h.split_once(':') else {
                    continue;
                };
                let value = value.trim();
                match name.trim().to_ascii_lowercase().as_str() {
                    "content-length" => content_len = value.parse().unwrap_or(0),
                    "authorization" => authorization = value.to_string(),
                    "x-kwpiano-token" => x_token = value.to_string(),
                    _ => {}
                }
            }
            Err(_) => return,
        }
    }
    if method == "OPTIONS" {
        let _ = http_response(&mut out, 204, "text/plain", "");
        return;
    }
    let expected_token = super::api::token_from_config();
    let get_is_dashboard = route == "/" || route == "/index.html";
    let query_token = query_param(query, "token");
    let bearer = authorization
        .strip_prefix("Bearer ")
        .or_else(|| authorization.strip_prefix("bearer "))
        .map(str::trim);
    let supplied = query_token
        .filter(|t| !t.is_empty())
        .or((!x_token.is_empty()).then_some(x_token.as_str()))
        .or(bearer.filter(|t| !t.is_empty()));
    if supplied != Some(expected_token.as_str()) {
        let _ = http_line(
            &mut out,
            403,
            r#"{"error":"forbidden: missing or invalid token"}"#,
        );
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
            "/api/docs" | "/api/docs/en" => {
                let lang = docs_lang(route, query);
                (
                    200,
                    "text/markdown; charset=utf-8",
                    super::docs::guide_for(lang),
                )
            }
            "/api/docs/index" | "/api/docs/en/index" => {
                let lang = docs_lang(route, query);
                (
                    200,
                    "application/json",
                    super::docs::index_json_for(lang).to_string(),
                )
            }
            other
                if other.starts_with("/api/docs/section/")
                    || other.starts_with("/api/docs/en/section/") =>
            {
                let (lang, key) = if let Some(key) = other.strip_prefix("/api/docs/en/section/") {
                    (super::docs::DocsLang::En, key)
                } else {
                    (
                        docs_lang_setting(query),
                        &other["/api/docs/section/".len()..],
                    )
                };
                match super::docs::section_markdown_for(lang, key) {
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
        let body = if get_is_dashboard && code == 200 {
            dashboard_html_with_token(&body, &expected_token)
        } else {
            body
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

struct ServerHandle {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

static SERVER: Mutex<Option<ServerHandle>> = Mutex::new(None);

fn stop_locked(slot: &mut Option<ServerHandle>) {
    if let Some(mut handle) = slot.take() {
        handle.stop.store(true, Ordering::Relaxed);
        if let Some(join) = handle.join.take() {
            let _ = join.join();
        }
        crate::log::log("mcp: server stopped");
    }
}

fn bind_addr(host: &str, port: u16) -> String {
    let host = host.trim();
    let host = if host.is_empty() { "127.0.0.1" } else { host };
    if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

fn spawn_server_thread(host: &str, port: u16) -> Option<ServerHandle> {
    if port == 0 {
        return None;
    }
    let addr = bind_addr(host, port);
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = stop.clone();
    let join = thread::Builder::new()
        .name("kwpiano-mcp".to_string())
        .spawn(move || {
            let mut listener = None;
            let mut last_err = String::new();
            for _ in 0..25 {
                if stop_thread.load(Ordering::Relaxed) {
                    return;
                }
                match TcpListener::bind(&addr) {
                    Ok(l) => {
                        listener = Some(l);
                        break;
                    }
                    Err(e) => {
                        last_err = e.to_string();
                        thread::sleep(Duration::from_millis(200));
                    }
                }
            }
            let Some(listener) = listener else {
                crate::log::log(format!("mcp: cannot bind {addr}: {last_err}"));
                return;
            };
            let _ = listener.set_nonblocking(true);
            crate::log::log(format!("mcp: server on http://{addr}/mcp"));
            mcp_log(format!("server listening on http://{addr}/mcp"));
            while !stop_thread.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        // Windows can inherit the listener's non-blocking mode on
                        // accepted sockets; force blocking for the connection thread.
                        let _ = stream.set_nonblocking(false);
                        thread::spawn(move || serve_conn(stream));
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(15));
                    }
                    Err(_) => {
                        thread::sleep(Duration::from_millis(15));
                    }
                }
            }
            drop(listener);
        })
        .ok()?;
    Some(ServerHandle {
        stop,
        join: Some(join),
    })
}

/// Start, stop or rebind the MCP HTTP server. Host/port edits take effect when
/// this is called; disabling closes the listening socket immediately.
pub(super) fn reconfigure(enabled: bool, host: &str, port: u16) {
    let mut slot = SERVER.lock().unwrap_or_else(|e| e.into_inner());
    stop_locked(&mut slot);
    if enabled && port != 0 {
        let _ = super::api::token_from_config();
        if let Some(handle) = spawn_server_thread(host, port) {
            *slot = Some(handle);
            crate::log::log(format!("mcp: enabled on {}", bind_addr(host, port)));
        }
    } else if !enabled {
        crate::log::log("mcp: disabled");
    }
}

/// Start the MCP HTTP server from persisted config (no-op if disabled).
pub(super) fn spawn_server() {
    let port = super::api::port_from_config();
    if port == 0 {
        return;
    }
    let host = super::api::host_from_config();
    reconfigure(true, &host, port);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpStream;

    #[test]
    fn reconfigure_starts_and_stops_listener() {
        let port = 47913u16;
        reconfigure(true, "127.0.0.1", port);
        let mut ok = false;
        for _ in 0..50 {
            if TcpStream::connect(("127.0.0.1", port)).is_ok() {
                ok = true;
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        assert!(ok, "MCP server should accept connections after enabling");
        reconfigure(false, "127.0.0.1", port);
        let mut closed = false;
        for _ in 0..50 {
            if TcpStream::connect(("127.0.0.1", port)).is_err() {
                closed = true;
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        assert!(closed, "MCP server should stop listening after disabling");
    }
}
