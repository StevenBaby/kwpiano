//! Settings → Advanced → MCP section.

use eframe::egui;

/// Settings → Advanced → MCP section (enable checkbox, bind host/port, links).
pub(crate) fn settings_section_ui(
    ui: &mut eframe::egui::Ui,
    zh: bool,
    dim: eframe::egui::Color32,
    s: f32,
) {
    let cfg = crate::config::load();
    let cur = cfg.mcp_port.unwrap_or(0);
    let mut enabled = cur != 0;
    let mut port = if cur == 0 { 47650 } else { cur };
    let mut host = cfg
        .mcp_host
        .filter(|h| !h.trim().is_empty())
        .unwrap_or_else(|| "127.0.0.1".to_string());
    let pick = |zh_txt: &'static str, en_txt: &'static str| if zh { zh_txt } else { en_txt };

    ui.add_space(10.0 * s);
    ui.label(egui::RichText::new("MCP").strong());
    if ui
        .checkbox(&mut enabled, pick("启用 MCP 服务", "Enable MCP server"))
        .on_hover_text(pick(
            "在本地提供 MCP（JSON-RPC over HTTP）服务，供 agent 读取界面测量与控制（立即生效）",
            "Serve a local MCP (JSON-RPC over HTTP) endpoint so an agent can read UI measurements and drive the app (applies immediately)",
        ))
        .changed()
    {
        let cfg_port = if enabled { port } else { 0 };
        crate::config::update(|c| c.mcp_port = Some(cfg_port));
        crate::log::log(format!(
            "mcp: {} (port {})",
            if enabled { "enabled" } else { "disabled" },
            port
        ));
        super::server::reconfigure(enabled, &host, port);
    }
    ui.add_space(4.0 * s);
    ui.add_enabled_ui(enabled, |ui| {
        egui::Grid::new("settings-mcp-grid")
            .num_columns(2)
            .spacing([10.0 * s, 6.0 * s])
            .show(ui, |ui| {
                ui.label(egui::RichText::new(pick("监听地址", "Bind host")).size(11.0 * s));
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut host)
                        .desired_width(160.0 * s)
                        .hint_text("127.0.0.1"),
                );
                let host_changed = resp.changed();
                if host_changed {
                    let h = host.trim().to_string();
                    crate::config::update(|c| c.mcp_host = Some(h.clone()));
                    crate::log::log(format!("mcp: host = {h}"));
                }
                if enabled && resp.lost_focus() && host_changed {
                    super::server::reconfigure(true, &host, port);
                }
                resp.on_hover_text(pick(
                    "默认 127.0.0.1 仅本机可访问；设为 0.0.0.0 或局域网 IP 可远程调试（需要访问令牌；结束编辑后生效）",
                    "Default 127.0.0.1 is local-only; 0.0.0.0 or a LAN IP allows remote debugging (access token required; applies when editing ends)",
                ));
                ui.end_row();

                ui.label(egui::RichText::new(pick("端口", "Port")).size(11.0 * s));
                let resp = ui.add(
                    egui::DragValue::new(&mut port)
                        .range(1024..=65535)
                        .speed(1.0),
                );
                let port_changed = resp.changed();
                if port_changed {
                    crate::config::update(|c| c.mcp_port = Some(port));
                    crate::log::log(format!("mcp: port = {port}"));
                }
                if enabled && port_changed && (resp.drag_stopped() || resp.lost_focus()) {
                    super::server::reconfigure(true, &host, port);
                }
                resp.on_hover_text(pick(
                    "监听端口（默认 47650）；修改后结束编辑生效",
                    "Listen port (default 47650); applies when editing ends",
                ));
                ui.end_row();
            });
    });

    // Browser links (wildcard bind addresses are opened via localhost).
    let raw_host = host.trim();
    let link_host = match raw_host {
        "" | "0.0.0.0" | "::" | "[::]" => "127.0.0.1",
        other => other,
    };
    let link_host = if link_host.contains(':') && !link_host.starts_with('[') {
        format!("[{link_host}]")
    } else {
        link_host.to_string()
    };
    let mut token = super::api::token_from_config();
    let token_edit_id = egui::Id::unique("settings-mcp-token-edit");
    let token_msg_id = egui::Id::unique("settings-mcp-token-msg");
    let mut token_edit = ui
        .data_mut(|d| d.get_temp::<String>(token_edit_id))
        .unwrap_or_else(|| token.clone());
    let mut token_msg = ui
        .data_mut(|d| d.get_temp::<(String, bool)>(token_msg_id))
        .unwrap_or((String::new(), false));
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(pick("访问令牌", "Access token")).size(11.0 * s));
        ui.add(
            egui::TextEdit::singleline(&mut token_edit)
                .desired_width(230.0 * s)
                .font(egui::FontId::monospace(13.0 * s))
                .hint_text("A-Z a-z 0-9 . _ ~ -"),
        );
        if mcp_small_button(ui, pick("应用", "Apply"), s)
            .on_hover_text(pick(
                "保存并立即生效；旧链接会失效，请使用下方新链接",
                "Save and apply immediately; old links stop working, use the new links below",
            ))
            .clicked()
        {
            match super::api::set_token(&token_edit) {
                Ok(t) => {
                    token_edit = t;
                    token_msg = (
                        pick("已更新访问令牌", "Access token updated").to_string(),
                        false,
                    );
                }
                Err(e) => {
                    token_msg = (format!("{}: {e}", pick("令牌无效", "Invalid token")), true);
                }
            }
        }
        if mcp_small_button(ui, pick("重新生成", "Regenerate"), s)
            .on_hover_text(pick(
                "生成新的随机令牌并立即生效；旧链接会失效",
                "Generate a new random token and apply it immediately; old links stop working",
            ))
            .clicked()
        {
            token_edit = super::api::regenerate_token();
            token_msg = (
                pick("已重新生成访问令牌", "Access token regenerated").to_string(),
                false,
            );
        }
    });
    ui.data_mut(|d| {
        d.insert_temp(token_edit_id, token_edit.clone());
        d.insert_temp(token_msg_id, token_msg.clone());
    });
    if !token_msg.0.is_empty() {
        let color = if token_msg.1 {
            egui::Color32::from_rgb(220, 90, 90)
        } else {
            dim
        };
        ui.label(
            egui::RichText::new(&token_msg.0)
                .size(11.0 * s)
                .color(color),
        );
    }
    token = super::api::token_from_config();
    let dashboard_url = format!("http://{link_host}:{port}/?token={token}");
    let endpoint_url = format!("http://{link_host}:{port}/mcp?token={token}");
    ui.add_space(4.0 * s);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(pick("浏览器打开", "Open in browser"))
                .size(11.0 * s)
                .color(dim),
        );
        if enabled {
            ui.hyperlink_to(
                egui::RichText::new(pick("MCP 控制台 Dashboard", "MCP Dashboard")).size(11.0 * s),
                dashboard_url.clone(),
            );
            if mcp_small_button(ui, pick("复制链接", "Copy link"), s)
                .on_hover_text(pick(
                    "复制带访问令牌的 Dashboard 链接",
                    "Copy the Dashboard link with the access token",
                ))
                .clicked()
            {
                ui.ctx().copy_text(dashboard_url.clone());
                crate::log::log("mcp: copied dashboard link");
            }
        } else {
            ui.label(
                egui::RichText::new(pick("启用 MCP 后可用", "Enable MCP to open"))
                    .size(11.0 * s)
                    .color(dim),
            );
        }
    });
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(&endpoint_url)
                .size(11.0 * s)
                .monospace()
                .color(dim),
        );
        if enabled
            && mcp_small_button(ui, pick("复制地址", "Copy endpoint"), s)
                .on_hover_text(pick(
                    "复制带访问令牌的 MCP 地址",
                    "Copy the MCP endpoint with the access token",
                ))
                .clicked()
        {
            ui.ctx().copy_text(endpoint_url.clone());
            crate::log::log("mcp: copied endpoint link");
        }
    });
    ui.label(
        egui::RichText::new(pick(
            "启用 / 禁用立即生效；修改监听地址 / 端口后结束编辑生效。Dashboard、/api 与 /mcp 均需要访问令牌（此处链接已自带 token），不带 token 直接返回 403。",
            "Enable/disable applies immediately; host/port changes apply when editing ends. Dashboard, /api and /mcp all require the access token (links here include it); requests without a token return 403.",
        ))
        .size(11.0 * s)
        .color(dim),
    );
    ui.add_space(6.0 * s);
    let docs_index_url = format!("http://{link_host}:{port}/api/docs/index?token={token}");
    let prompt = if zh {
        format!(
            "请通过 MCP 控制 kwpiano。\n\n先读取文档索引：\n{docs_index_url}\n\n按索引获取所需文档并调用工具，操作后用状态工具验证结果。"
        )
    } else {
        format!(
            "Please control kwpiano via MCP.\n\nStart with the documentation index:\n{docs_index_url}\n\nUse the index to fetch the docs you need and call the tools; verify results with state tools."
        )
    };
    ui.add_enabled_ui(enabled, |ui| {
        let prompt_color = if enabled {
            ui.style().visuals.text_color()
        } else {
            dim
        };
        ui.label(
            egui::RichText::new(pick("大模型提示词", "LLM prompt"))
                .size(11.0 * s)
                .color(dim),
        );
        egui::Frame::new()
            .fill(ui.style().visuals.extreme_bg_color)
            .corner_radius(6.0 * s)
            .inner_margin(8.0 * s)
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&prompt)
                            .size(11.0 * s)
                            .color(prompt_color),
                    )
                    .wrap(),
                );
                ui.add_space(4.0 * s);
                if mcp_small_button(ui, pick("复制提示词", "Copy prompt"), s)
                    .on_hover_text(pick(
                        "复制到剪贴板，粘贴给 Claude / ChatGPT / Hermes 等支持 MCP 的客户端",
                        "Copy to clipboard and paste into an MCP-capable client such as Claude / ChatGPT / Hermes",
                    ))
                    .clicked()
                {
                    ui.ctx().copy_text(prompt.clone());
                    crate::log::log("mcp: copied LLM prompt");
                }
            });
    });
    ui.add_space(10.0 * s);
}

/// Small button whose text follows the settings dialog scale like the rest of
/// the MCP section (default small buttons use unscaled class styling).
fn mcp_small_button(ui: &mut egui::Ui, text: &str, s: f32) -> egui::Response {
    ui.add(
        egui::Button::new(egui::RichText::new(text).size(11.0 * s))
            .small()
            .min_size(egui::vec2(0.0, 20.0 * s)),
    )
}
