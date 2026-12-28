//! Documentation exposed to LLMs/agents over MCP
//! (`initialize.instructions`, `docs_get`, `resources/list|read`, `/api/docs`).
//!
//! All documentation prose lives in Markdown files next to this module:
//! `zh/*.md` (Chinese), `en/*.md` (English), plus `instructions.md` for MCP
//! `initialize.instructions`. The binary embeds them with `include_str!` so
//! the exe stays self-contained.

use serde_json::{Value, json};

pub(super) const GUIDE_URI: &str = "kwpiano://docs/guide";
pub(super) const INDEX_URI: &str = "kwpiano://docs/index";
pub(super) const GUIDE_EN_URI: &str = "kwpiano://docs/en/guide";
pub(super) const INDEX_EN_URI: &str = "kwpiano://docs/en/index";

const INSTRUCTIONS: &str = include_str!("instructions.md");

const HEADER_ZH: &str = include_str!("zh/header.md");
const SECTIONS_ZH: &[(&str, &str)] = &[
    ("overview", include_str!("zh/overview.md")),
    ("playback", include_str!("zh/playback.md")),
    ("keyboard", include_str!("zh/keyboard.md")),
    ("midi_synth", include_str!("zh/midi_synth.md")),
    ("settings_ui", include_str!("zh/settings_ui.md")),
    ("export", include_str!("zh/export.md")),
    ("vst", include_str!("zh/vst.md")),
    (
        "keymap_channels_logs",
        include_str!("zh/keymap_channels_logs.md"),
    ),
    ("examples", include_str!("zh/examples.md")),
];

const HEADER_EN: &str = include_str!("en/header.md");
const SECTIONS_EN: &[(&str, &str)] = &[
    ("overview", include_str!("en/overview.md")),
    ("playback", include_str!("en/playback.md")),
    ("keyboard", include_str!("en/keyboard.md")),
    ("midi_synth", include_str!("en/midi_synth.md")),
    ("settings_ui", include_str!("en/settings_ui.md")),
    ("export", include_str!("en/export.md")),
    ("vst", include_str!("en/vst.md")),
    (
        "keymap_channels_logs",
        include_str!("en/keymap_channels_logs.md"),
    ),
    ("examples", include_str!("en/examples.md")),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DocsLang {
    Zh,
    En,
}

impl DocsLang {
    pub(super) fn key(self) -> &'static str {
        match self {
            DocsLang::Zh => "zh",
            DocsLang::En => "en",
        }
    }

    pub(super) fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "zh" | "cn" | "chinese" => Some(DocsLang::Zh),
            "en" | "english" => Some(DocsLang::En),
            _ => None,
        }
    }
}

fn header(lang: DocsLang) -> &'static str {
    match lang {
        DocsLang::Zh => HEADER_ZH,
        DocsLang::En => HEADER_EN,
    }
}

fn sections(lang: DocsLang) -> &'static [(&'static str, &'static str)] {
    match lang {
        DocsLang::Zh => SECTIONS_ZH,
        DocsLang::En => SECTIONS_EN,
    }
}

fn guide_uri(lang: DocsLang) -> &'static str {
    match lang {
        DocsLang::Zh => GUIDE_URI,
        DocsLang::En => GUIDE_EN_URI,
    }
}

fn index_uri(lang: DocsLang) -> &'static str {
    match lang {
        DocsLang::Zh => INDEX_URI,
        DocsLang::En => INDEX_EN_URI,
    }
}

fn section_resource_uri(lang: DocsLang, key: &str) -> String {
    match lang {
        DocsLang::Zh => format!("kwpiano://docs/section/{key}"),
        DocsLang::En => format!("kwpiano://docs/en/section/{key}"),
    }
}

fn http_prefix(lang: DocsLang) -> &'static str {
    match lang {
        DocsLang::Zh => "/api/docs",
        DocsLang::En => "/api/docs/en",
    }
}

pub(super) fn initialize_instructions() -> &'static str {
    INSTRUCTIONS.trim()
}

fn resource_entry(lang: DocsLang) -> Vec<Value> {
    let mut resources = vec![
        json!({
            "uri": index_uri(lang),
            "name": format!("kwpiano MCP docs index ({})", lang.key()),
            "description": "JSON index of endpoint, guide, sections and fetch hints for LLMs/agents.",
            "mimeType": "application/json"
        }),
        json!({
            "uri": guide_uri(lang),
            "name": format!("kwpiano MCP guide ({})", lang.key()),
            "description": "Full LLM-oriented guide (Markdown): transport, computer-keyboard performance, MIDI/synth, settings, export, VST, workflows and examples.",
            "mimeType": "text/markdown"
        }),
    ];
    for (key, body) in sections(lang) {
        resources.push(json!({
            "uri": section_resource_uri(lang, key),
            "name": format!("kwpiano docs section ({}, {key})", lang.key()),
            "description": section_title(body),
            "mimeType": "text/markdown"
        }));
    }
    resources
}

pub(super) fn resources_json() -> Value {
    let mut resources = resource_entry(DocsLang::En);
    resources.extend(resource_entry(DocsLang::Zh));
    json!({ "resources": resources })
}

pub(super) fn resource_mime(uri: &str) -> &'static str {
    if uri == INDEX_URI || uri == INDEX_EN_URI {
        "application/json"
    } else {
        "text/markdown"
    }
}

pub(super) fn resource_text(uri: &str) -> Option<String> {
    if uri == INDEX_URI {
        return Some(index_json_for(DocsLang::Zh).to_string());
    }
    if uri == INDEX_EN_URI {
        return Some(index_json_for(DocsLang::En).to_string());
    }
    if uri == GUIDE_URI {
        return Some(guide_for(DocsLang::Zh));
    }
    if uri == GUIDE_EN_URI {
        return Some(guide_for(DocsLang::En));
    }
    if let Some(key) = uri.strip_prefix("kwpiano://docs/en/section/") {
        return section_markdown_for(DocsLang::En, key);
    }
    if let Some(key) = uri.strip_prefix("kwpiano://docs/section/") {
        return section_markdown_for(DocsLang::Zh, key);
    }
    None
}

pub(super) fn section_markdown_for(lang: DocsLang, key: &str) -> Option<String> {
    sections(lang)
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

fn section_title(body: &str) -> &str {
    let heading = body
        .lines()
        .next()
        .unwrap_or("")
        .trim_start_matches('#')
        .trim();
    heading.split(" (`").next().unwrap_or(heading).trim()
}

pub(super) fn index_json_for(lang: DocsLang) -> Value {
    let base = docs_base_url();
    let token = docs_token();
    let endpoint = with_token(&format!("{base}/mcp"), &token);
    let prefix = http_prefix(lang);
    let sections: Vec<Value> = sections(lang)
        .iter()
        .map(|(key, body)| {
            let mut get_args = serde_json::Map::new();
            get_args.insert("section".to_string(), json!(key));
            if lang == DocsLang::En {
                get_args.insert("lang".to_string(), json!("en"));
            }
            json!({
                "key": key,
                "title": section_title(body),
                "resource": section_resource_uri(lang, key),
                "url": with_token(&format!("{base}{prefix}/section/{key}"), &token),
                "docs_get": Value::Object(get_args),
            })
        })
        .collect();
    let other = if lang == DocsLang::En {
        DocsLang::Zh
    } else {
        DocsLang::En
    };
    let other_prefix = http_prefix(other);
    json!({
        "name": "kwpiano MCP documentation index",
        "language": lang.key(),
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
            "lang": lang.key(),
            "index_resource": index_uri(lang),
            "index_url": with_token(&format!("{base}{prefix}/index"), &token),
            "guide_resource": guide_uri(lang),
            "guide_url": with_token(&format!("{base}{prefix}"), &token),
            "section_url_template": with_token(&format!("{base}{prefix}/section/{{key}}"), &token),
            "read_resource": "resources/read {\"uri\": \"<resource>\"}",
            "docs_tool": "docs_get {\"section\": \"<key>\", \"lang\": \"en\"} (omit section for full guide; lang=zh for Chinese)",
            "other_language": {
                "lang": other.key(),
                "index_resource": index_uri(other),
                "index_url": with_token(&format!("{base}{other_prefix}/index"), &token),
                "guide_resource": guide_uri(other),
                "guide_url": with_token(&format!("{base}{other_prefix}"), &token),
                "section_url_template": with_token(&format!("{base}{other_prefix}/section/{{key}}"), &token),
                "docs_get_lang": other.key(),
            }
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

pub(super) fn guide_for(lang: DocsLang) -> String {
    let mut out = String::from(header(lang).trim_end());
    out.push_str("\n\n");
    for (_, body) in sections(lang) {
        out.push_str(body.trim_end());
        out.push_str("\n\n");
    }
    out
}

pub(super) fn docs_get_json(section: Option<&str>, lang: Option<&str>) -> Value {
    let lang = match lang {
        None | Some("") => DocsLang::Zh,
        Some(raw) => match DocsLang::parse(raw) {
            Some(l) => l,
            None => {
                return json!({
                    "error": format!("unknown docs language: {raw}"),
                    "languages": ["en", "zh"],
                });
            }
        },
    };
    let keys: Vec<&str> = sections(lang).iter().map(|(key, _)| *key).collect();
    let markdown = match section {
        None | Some("") | Some("*") | Some("all") => guide_for(lang),
        Some(name) => {
            let needle = name.trim().to_ascii_lowercase();
            match sections(lang).iter().find(|(key, body)| {
                key.eq_ignore_ascii_case(&needle)
                    || section_title(body).to_ascii_lowercase().contains(&needle)
            }) {
                Some((key, _)) => section_markdown_for(lang, key).unwrap_or_default(),
                None => {
                    return json!({
                        "error": format!("unknown docs section: {name}"),
                        "sections": keys,
                        "lang": lang.key(),
                    });
                }
            }
        }
    };
    json!({
        "ok": true,
        "lang": lang.key(),
        "uri": guide_uri(lang),
        "sections": keys,
        "markdown": markdown,
    })
}
