//! Settings → Advanced → MCP section.

use eframe::egui;

/// Settings → Advanced → MCP section (enable checkbox, bind host/port, links).
pub(crate) fn settings_section_ui(ui: &mut eframe::egui::Ui, zh: bool, dim: eframe::egui::Color32) {
    let cfg = crate::config::load();
    let cur = cfg.mcp_port.unwrap_or(47650);
    let mut enabled = cur != 0;
    let mut port = if cur == 0 { 47650 } else { cur };
    let mut host = cfg
        .mcp_host
        .filter(|h| !h.trim().is_empty())
        .unwrap_or_else(|| "127.0.0.1".to_string());
    let pick = |zh_txt: &'static str, en_txt: &'static str| if zh { zh_txt } else { en_txt };

    ui.add_space(10.0);
    ui.label(egui::RichText::new("MCP").strong());
    if ui
        .checkbox(&mut enabled, pick("启用 MCP 服务", "Enable MCP server"))
        .on_hover_text(pick(
            "在本地提供 MCP（JSON-RPC over HTTP）服务，供 agent 读取界面测量与控制（修改后需重启生效）",
            "Serve a local MCP (JSON-RPC over HTTP) endpoint so an agent can read UI measurements and drive the app (restart to apply)",
        ))
        .changed()
    {
        let cfg_port = if enabled { port } else { 0 };
        crate::config::update(|c| c.mcp_port = Some(cfg_port));
        crate::log::log(format!(
            "mcp: {} (port {}; restart to apply)",
            if enabled { "enabled" } else { "disabled" },
            port
        ));
    }
    ui.add_space(4.0);
    ui.add_enabled_ui(enabled, |ui| {
        egui::Grid::new("settings-mcp-grid")
            .num_columns(2)
            .spacing([10.0, 6.0])
            .show(ui, |ui| {
                ui.label(egui::RichText::new(pick("监听地址", "Bind host")).size(11.0));
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut host)
                        .desired_width(160.0)
                        .hint_text("127.0.0.1"),
                );
                if resp.changed() {
                    let h = host.trim().to_string();
                    crate::config::update(|c| c.mcp_host = Some(h.clone()));
                    crate::log::log(format!("mcp: host = {h} (restart to apply)"));
                }
                resp.on_hover_text(pick(
                    "默认 127.0.0.1 仅本机可访问；设为 0.0.0.0 或局域网 IP 可远程调试（无鉴权，请仅在可信网络使用；修改后需重启生效）",
                    "Default 127.0.0.1 is local-only; 0.0.0.0 or a LAN IP allows remote debugging (no authentication; trusted networks only; restart to apply)",
                ));
                ui.end_row();

                ui.label(egui::RichText::new(pick("端口", "Port")).size(11.0));
                let resp = ui.add(
                    egui::DragValue::new(&mut port)
                        .range(1024..=65535)
                        .speed(1.0),
                );
                if resp.changed() {
                    crate::config::update(|c| c.mcp_port = Some(port));
                    crate::log::log(format!("mcp: port = {port} (restart to apply)"));
                }
                resp.on_hover_text(pick(
                    "监听端口（默认 47650）；修改后需重启生效",
                    "Listen port (default 47650); restart to apply",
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
    let dashboard_url = format!("http://{link_host}:{port}/");
    let endpoint_url = format!("http://{link_host}:{port}/mcp");
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(pick("浏览器打开", "Open in browser"))
                .size(11.0)
                .color(dim),
        );
        if enabled {
            ui.hyperlink_to(
                egui::RichText::new(pick("MCP 控制台 Dashboard", "MCP Dashboard")).size(11.5),
                dashboard_url.clone(),
            );
        } else {
            ui.label(
                egui::RichText::new(pick("启用 MCP 后可用", "Enable MCP to open"))
                    .size(11.0)
                    .color(dim),
            );
        }
    });
    ui.label(
        egui::RichText::new(&endpoint_url)
            .size(10.5)
            .monospace()
            .color(dim),
    );
    ui.label(
        egui::RichText::new(pick(
            "修改监听地址 / 端口后需重启生效；MCP 无鉴权，远程调试请仅在可信网络使用。",
            "Restart to apply host/port changes. MCP has no authentication — use remote debugging on trusted networks only.",
        ))
        .size(10.5)
        .color(dim),
    );
    ui.add_space(6.0);
    let docs_index_url = format!("http://{link_host}:{port}/api/docs/index");
    let prompt = if zh {
        format!(
            "请通过 MCP 控制 kwpiano。\n\n先读取文档索引：\n{docs_index_url}\n\n按索引获取所需文档并调用工具，操作后用状态工具验证结果。"
        )
    } else {
        format!(
            "Please control kwpiano via MCP.\n\nStart with the documentation index:\n{docs_index_url}\n\nUse the index to fetch the docs you need and call the tools; verify results with state tools."
        )
    };
    ui.label(
        egui::RichText::new(pick("大模型提示词", "LLM prompt"))
            .size(11.0)
            .color(dim),
    );
    egui::Frame::new()
        .fill(ui.style().visuals.extreme_bg_color)
        .corner_radius(6.0)
        .inner_margin(8.0)
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(&prompt)
                        .size(11.0)
                        .color(ui.style().visuals.text_color()),
                )
                .wrap(),
            );
            ui.add_space(4.0);
            if ui
                .small_button(pick("复制提示词", "Copy prompt"))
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
    ui.add_space(10.0);
}
