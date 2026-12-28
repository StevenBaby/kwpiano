//! Documentation exposed to LLMs/agents over MCP
//! (`initialize.instructions`, `docs_get`, `resources/list|read`, `/api/docs`).
//!
//! All documentation prose lives in Markdown files next to this module
//! (`header.md`, `instructions.md`, and one file per section). The binary embeds
//! them with `include_str!` so the exe stays self-contained.

use serde_json::{Value, json};

pub(super) const GUIDE_URI: &str = "kwpiano://docs/guide";
pub(super) const INDEX_URI: &str = "kwpiano://docs/index";

const INSTRUCTIONS: &str = include_str!("instructions.md");
const HEADER: &str = include_str!("header.md");

const SECTIONS: &[(&str, &str)] = &[
    ("overview", include_str!("overview.md")),
    ("playback", include_str!("playback.md")),
    ("keyboard", include_str!("keyboard.md")),
    ("midi_synth", include_str!("midi_synth.md")),
    ("settings_ui", include_str!("settings_ui.md")),
    ("export", include_str!("export.md")),
    ("vst", include_str!("vst.md")),
    (
        "keymap_channels_logs",
        include_str!("keymap_channels_logs.md"),
    ),
    ("examples", include_str!("examples.md")),
];

pub(super) fn initialize_instructions() -> &'static str {
    INSTRUCTIONS.trim()
}

pub(super) fn resources_json() -> Value {
    let mut resources = vec![
        json!({
            "uri": INDEX_URI,
            "name": "kwpiano MCP docs index",
            "description": "JSON index of endpoint, guide, sections and fetch hints for LLMs/agents.",
            "mimeType": "application/json"
        }),
        json!({
            "uri": GUIDE_URI,
            "name": "kwpiano MCP guide",
            "description": "Full LLM-oriented guide (Markdown): transport, computer-keyboard performance, MIDI/synth, settings, export, VST, workflows and examples.",
            "mimeType": "text/markdown"
        }),
    ];
    for (key, body) in SECTIONS {
        resources.push(json!({
            "uri": section_resource_uri(key),
            "name": format!("kwpiano docs section: {key}"),
            "description": section_title(body),
            "mimeType": "text/markdown"
        }));
    }
    json!({ "resources": resources })
}

pub(super) fn resource_mime(uri: &str) -> &'static str {
    if uri == INDEX_URI {
        "application/json"
    } else {
        "text/markdown"
    }
}

pub(super) fn resource_text(uri: &str) -> Option<String> {
    if uri == INDEX_URI {
        return Some(index_json().to_string());
    }
    if uri == GUIDE_URI {
        return Some(guide());
    }
    if let Some(key) = uri.strip_prefix("kwpiano://docs/section/") {
        return section_markdown(key);
    }
    None
}

fn section_resource_uri(key: &str) -> String {
    format!("kwpiano://docs/section/{key}")
}

pub(super) fn section_markdown(key: &str) -> Option<String> {
    SECTIONS
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key.trim()))
        .map(|(_, body)| format!("{}\n", body.trim_end()))
}

fn docs_base_url() -> String {
    let info = super::api::api_info_json();
    let host = info
        .get("mcp_host")
        .and_then(|v| v.as_str())
        .unwrap_or("127.0.0.1");
    let host = match host.trim() {
        "" | "0.0.0.0" | "::" | "[::]" => "127.0.0.1",
        other => other,
    };
    let host = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    let port = info
        .get("mcp_port")
        .and_then(|v| v.as_u64())
        .unwrap_or(47650);
    format!("http://{host}:{port}")
}

/// JSON index intended to be the single link in a user prompt; an agent reads
/// it to discover the endpoint, guide, sections and how to fetch them.
fn docs_token() -> String {
    super::api::token_from_config()
}

fn with_token(url: &str, token: &str) -> String {
    if url.contains('?') {
        format!("{url}&token={token}")
    } else {
        format!("{url}?token={token}")
    }
}

pub(super) fn index_json() -> Value {
    let base = docs_base_url();
    let token = docs_token();
    let endpoint = with_token(&format!("{base}/mcp"), &token);
    let sections: Vec<Value> = SECTIONS
        .iter()
        .map(|(key, body)| {
            json!({
                "key": key,
                "title": section_title(body),
                "resource": section_resource_uri(key),
                "url": with_token(&format!("{base}/api/docs/section/{key}"), &token),
                "docs_get": {"section": key},
            })
        })
        .collect();
    json!({
        "name": "kwpiano MCP documentation index",
        "description": "Start here; fetch the guide or sections you need, discover tool schemas via tools/list, then call tools/call and verify with state tools.",
        "endpoint": endpoint,
        "transport": "MCP JSON-RPC 2.0 over HTTP",
        "protocol_methods": ["initialize", "tools/list", "tools/call", "resources/list", "resources/read", "ping"],
        "auth": {
            "token": token,
            "query_param": "token",
            "header": "X-KWPIANO-Token",
            "authorization": "Bearer <token>",
            "note": "All HTTP routes (dashboard, /api/* and /mcp) require this token and return 403 without it. URLs in this index already include ?token=; you may also send X-KWPIANO-Token or Authorization: Bearer. Cookies are not accepted; open the tokenized Dashboard link."
        },
        "info_url": with_token(&format!("{base}/api/info"), &token),
        "docs": {
            "index_resource": INDEX_URI,
            "index_url": with_token(&format!("{base}/api/docs/index"), &token),
            "guide_resource": GUIDE_URI,
            "guide_url": with_token(&format!("{base}/api/docs"), &token),
            "section_url_template": with_token(&format!("{base}/api/docs/section/{{key}}"), &token),
            "read_resource": "resources/read {\"uri\": \"<resource>\"}",
            "docs_tool": "docs_get {\"section\": \"<key>\"} (omit section for full guide)",
            "unlisted_section": "kwpiano://docs/section/<key>"
        },
        "quick_start": [
            "Read this index, then fetch the full guide or relevant sections.",
            "Call tools/list for exact input schemas of all tools.",
            "Call tools/call with {name, arguments}; parse result.content[0].text as JSON.",
            "Verify state changes with read tools such as song_status, keyboard_get, settings_get, ui_metrics, log_tail."
        ],
        "sections": sections,
        "dashboard_url": with_token(&format!("{base}/"), &token),
        "tool_schema_hint": "tools/list"
    })
}

pub(super) fn guide() -> String {
    let mut out = String::from(HEADER.trim_end());
    out.push_str("\n\n");
    for (_, body) in SECTIONS {
        out.push_str(body.trim_end());
        out.push_str("\n\n");
    }
    out
}

fn section_title(body: &str) -> &str {
    let heading = body
        .lines()
        .next()
        .unwrap_or("")
        .trim_start_matches('#')
        .trim();
    heading.split(" (`").next().unwrap_or(heading).trim()
}

pub(super) fn docs_get_json(section: Option<&str>) -> Value {
    let keys: Vec<&str> = SECTIONS.iter().map(|(key, _)| *key).collect();
    let markdown = match section {
        None | Some("") | Some("*") | Some("all") => guide(),
        Some(name) => {
            let needle = name.trim().to_ascii_lowercase();
            match SECTIONS.iter().find(|(key, body)| {
                key.eq_ignore_ascii_case(&needle)
                    || section_title(body).to_ascii_lowercase().contains(&needle)
            }) {
                Some((key, _)) => section_markdown(key).unwrap_or_default(),
                None => {
                    return json!({
                        "error": format!("unknown docs section: {name}"),
                        "sections": keys,
                    });
                }
            }
        }
    };
    json!({
        "ok": true,
        "uri": GUIDE_URI,
        "sections": keys,
        "markdown": markdown,
    })
}
