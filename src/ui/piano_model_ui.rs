use super::*;
use crate::engine::nocturne::params::PianoModel;

/// Compact tab strip used by the Nocturne engine settings.
pub(super) fn model_tab_bar(
    ui: &mut egui::Ui,
    lang: UiLang,
    current: NocturneTab,
    id_prefix: &'static str,
    pal: Palette,
    s: f32,
) -> Option<NocturneTab> {
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0 * s;
        let font = egui::FontId::proportional(13.0 * s);
        for (tab, zh, en) in [
            (NocturneTab::Tone, "音色", "Tone"),
            (NocturneTab::Hammer, "锤击", "Hammer"),
            (NocturneTab::Strings, "弦", "Strings"),
            (NocturneTab::Body, "琴体", "Body"),
            (NocturneTab::Output, "输出", "Output"),
        ] {
            let active = current == tab;
            let galley = ui.painter().layout_no_wrap(
                lang.pick(zh, en).to_string(),
                font.clone(),
                Color32::PLACEHOLDER,
            );
            let w = galley.size().x + 16.0 * s;
            let (_, rect) = ui.allocate_space(egui::vec2(w, 24.0 * s));
            let id = ui.make_persistent_id(("model-tab", id_prefix, tab as u8));
            let resp = ui
                .interact(rect, id, Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let color = if active {
                pal.accent
            } else if resp.hovered() {
                pal.text
            } else {
                pal.dim
            };
            let pt = ui.painter_at(rect);
            let pos = egui::pos2(
                rect.center().x - galley.size().x * 0.5,
                rect.center().y - galley.size().y * 0.5 - 1.0 * s,
            );
            pt.galley(pos, galley, color);
            if active {
                let line = egui::Rect::from_min_size(
                    egui::pos2(rect.left() + 6.0 * s, rect.bottom() - 2.0 * s),
                    egui::vec2(rect.width() - 12.0 * s, 2.0 * s),
                );
                pt.rect_filled(line, cr(1.0 * s), pal.accent);
            }
            if resp.clicked() && !active {
                picked = Some(tab);
            }
        }
    });
    picked
}

pub(super) fn model_slider(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    decimals: usize,
    scale: f64,
    pal: Palette,
    s: f32,
) -> (bool, bool) {
    let box_w = 54.0 * s;
    let gap = 6.0 * s;
    let row_w = ui.available_width();
    let slider_w = (row_w - box_w - gap).max(120.0 * s);
    let mut changed = false;
    let mut finished = false;
    let mut shown = *value * scale;
    ui.label(egui::RichText::new(label).size(11.5 * s).color(pal.text));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.spacing_mut().slider_width = slider_w;
        let sr = ui.add_sized(
            [slider_w, 22.0 * s],
            egui::Slider::new(&mut shown, range.clone()).show_value(false),
        );
        changed |= sr.changed();
        finished |= sr.drag_stopped() || sr.clicked() || sr.lost_focus();
        ui.add_space(gap);
        ui.spacing_mut().button_padding = egui::vec2(2.0, 0.0);
        let dr = ui
            .allocate_ui_with_layout(
                egui::vec2(box_w, 22.0 * s),
                egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                |ui| {
                    ui.add(
                        egui::DragValue::new(&mut shown)
                            .range(range.clone())
                            .speed(0.5)
                            .fixed_decimals(decimals)
                            .min_size(egui::vec2(box_w, 18.0 * s)),
                    )
                },
            )
            .inner;
        changed |= dr.changed();
        finished |= dr.drag_stopped() || dr.clicked() || dr.lost_focus();
    });
    if changed {
        *value = shown / scale;
    }
    (changed, finished)
}

/// Draws the model-parameter controls of one tab.
pub(super) fn model_controls(
    ui: &mut egui::Ui,
    lang: UiLang,
    tab: NocturneTab,
    m: &mut PianoModel,
    pal: Palette,
    s: f32,
) -> (bool, bool) {
    let mut sb = m.soundboard.unwrap_or_default();
    let mut changed = false;
    let mut finished = false;
    macro_rules! row {
        ($ui:expr, $field:expr, $zh:expr, $en:expr, $lo:expr, $hi:expr, $dec:expr, $scale:expr) => {{
            let (c, f) = model_slider(
                $ui,
                lang.pick($zh, $en),
                &mut $field,
                $lo..=$hi,
                $dec,
                $scale,
                pal,
                s,
            );
            changed |= c;
            finished |= f;
        }};
    }
    match tab {
        NocturneTab::Tone => {
            ui.label(
                egui::RichText::new(lang.pick(
                    "相对当前模型的整体音色偏移：负值更柔和/短/近，正值更明亮/长/开阔；0 为原值。",
                    "Musician's offsets on top of the current model: negative is softer/shorter/closer, positive brighter/longer/roomier; 0 keeps the preset.",
                ))
                .size(11.0 * s)
                .color(pal.dim),
            );
            ui.add_space(4.0 * s);
            row!(ui, m.macros.tone, "明亮度", "Tone", -1.0, 1.0, 0, 100.0);
            row!(ui, m.macros.touch, "触键动态", "Touch", -1.0, 1.0, 0, 100.0);
            row!(
                ui,
                m.macros.sustain,
                "余音长短",
                "Sustain",
                -1.0,
                1.0,
                0,
                100.0
            );
            row!(
                ui,
                m.macros.resonance,
                "共鸣",
                "Resonance",
                -1.0,
                1.0,
                0,
                100.0
            );
            row!(
                ui,
                m.macros.release,
                "制音手感",
                "Release",
                -1.0,
                1.0,
                0,
                100.0
            );
            row!(
                ui,
                m.macros.unisons,
                "齐音活跃度",
                "Unisons",
                -1.0,
                1.0,
                0,
                100.0
            );
            row!(
                ui,
                m.macros.mechanism,
                "机械噪声",
                "Mechanism",
                -1.0,
                1.0,
                0,
                100.0
            );
            row!(ui, m.macros.size, "琴体大小", "Size", -1.0, 1.0, 0, 100.0);
            row!(ui, m.macros.lid, "顶盖开合", "Lid", -1.0, 1.0, 0, 100.0);
            row!(ui, m.macros.space, "空间感", "Space", -1.0, 1.0, 0, 100.0);
            row!(
                ui,
                m.macros.stretch,
                "音准拉伸",
                "Stretch",
                -1.0,
                1.0,
                0,
                100.0
            );
            ui.add_space(6.0 * s);
            if ui
                .button(lang.pick("清零所有音色偏移", "Reset tone offsets"))
                .clicked()
            {
                m.macros = crate::engine::nocturne::macros::Macros::NONE;
                changed = true;
                finished = true;
            }
        }
        NocturneTab::Hammer => {
            row!(
                ui,
                m.hardness,
                "毛毡硬度",
                "Felt Hardness",
                0.2,
                3.0,
                3,
                1.0
            );
            row!(
                ui,
                m.hardness_slope,
                "硬度斜率 (中音)",
                "Hardness Slope",
                -0.3,
                0.3,
                3,
                1.0
            );
            row!(
                ui,
                m.hardness_slope_bass,
                "低音硬度斜率",
                "Bass Hardness Slope",
                -0.05,
                0.15,
                4,
                1.0
            );
            row!(
                ui,
                m.hardness_slope_top,
                "高音硬度斜率",
                "Top Hardness Slope",
                0.0,
                0.6,
                2,
                1.0
            );
            row!(
                ui,
                m.strike_ratio,
                "击弦点比例",
                "Strike Ratio",
                0.05,
                0.25,
                4,
                1.0
            );
            row!(
                ui,
                m.strike_ratio_top,
                "高音击弦点偏移",
                "Strike Top",
                0.0,
                0.15,
                4,
                1.0
            );
            row!(
                ui,
                m.strike_ratio_spread,
                "击弦点散布",
                "Strike Spread",
                0.0,
                0.003,
                4,
                1.0
            );
            row!(
                ui,
                m.hammer_mass_scale,
                "锤头质量 (×)",
                "Hammer Mass (×)",
                0.5,
                2.0,
                3,
                1.0
            );
            row!(
                ui,
                m.hammer_mass_slope,
                "锤头质量斜率",
                "Hammer Mass Slope",
                -0.003,
                0.003,
                5,
                1.0
            );
            row!(
                ui,
                m.core_hardness,
                "内芯硬度",
                "Core Hardness",
                0.0,
                20.0,
                2,
                1.0
            );
            row!(
                ui,
                m.core_depth_bass,
                "内芯深度 (低音)",
                "Core Depth Bass",
                0.0,
                1.0,
                2,
                1.0
            );
            row!(
                ui,
                m.core_depth_mid,
                "内芯深度 (中音)",
                "Core Depth Mid",
                0.0,
                1.0,
                2,
                1.0
            );
            row!(
                ui,
                m.p_bass,
                "低音指数偏移",
                "Bass p Offset",
                -3.0,
                2.0,
                2,
                1.0
            );
            row!(
                ui,
                m.shank_freq_mid,
                "槌柄共振 (Hz)",
                "Shank Freq Mid (Hz)",
                100.0,
                1200.0,
                0,
                1.0
            );
        }
        NocturneTab::Strings => {
            row!(
                ui,
                m.polarization.h_coupling,
                "水平极化耦合",
                "Polarization h",
                0.0,
                1.0,
                3,
                1.0
            );
            row!(
                ui,
                m.polarization.cross,
                "交叉耦合",
                "Polarization Cross",
                0.0,
                0.5,
                4,
                1.0
            );
            row!(
                ui,
                m.polarization.detune_cents,
                "极化失谐 (cent)",
                "Polarization Detune",
                0.0,
                1.0,
                3,
                1.0
            );
            row!(
                ui,
                m.polarization.radiation,
                "极化辐射",
                "Polarization Radiation",
                0.0,
                2.0,
                2,
                1.0
            );
            row!(
                ui,
                m.polarization.hammer_tilt,
                "锤击倾斜",
                "Hammer Tilt",
                0.0,
                0.5,
                3,
                1.0
            );
            row!(
                ui,
                m.polarization.slope,
                "极化斜率",
                "Polarization Slope",
                0.0,
                3.0,
                3,
                1.0
            );
            row!(
                ui,
                m.polarization.slope_from,
                "极化斜率起点 (Hz)",
                "Polarization Slope From",
                50.0,
                500.0,
                0,
                1.0
            );
            row!(
                ui,
                m.polarization.slope_to,
                "极化斜率终点 (Hz)",
                "Polarization Slope To",
                100.0,
                2000.0,
                0,
                1.0
            );
            row!(
                ui,
                m.inharmonicity.a_bass,
                "非谐性 低音 a",
                "Inharm. Bass a",
                -0.2,
                0.05,
                4,
                1.0
            );
            row!(
                ui,
                m.inharmonicity.b_bass,
                "非谐性 低音 b",
                "Inharm. Bass b",
                -9.0,
                -4.0,
                3,
                1.0
            );
            row!(
                ui,
                m.inharmonicity.a_treble,
                "非谐性 高音 a",
                "Inharm. Treble a",
                0.0,
                0.2,
                4,
                1.0
            );
            row!(
                ui,
                m.inharmonicity.b_treble,
                "非谐性 高音 b",
                "Inharm. Treble b",
                -15.0,
                -10.0,
                3,
                1.0
            );
            row!(
                ui,
                m.stretch.a_t,
                "拉伸调律 a_t",
                "Stretch a_t",
                0.0,
                3.0,
                4,
                1.0
            );
            row!(
                ui,
                m.stretch.k_t,
                "拉伸调律 k_t",
                "Stretch k_t",
                0.0,
                0.2,
                4,
                1.0
            );
            row!(
                ui,
                m.stretch.a_b,
                "拉伸调律 a_b",
                "Stretch a_b",
                0.0,
                1.0,
                4,
                1.0
            );
            row!(
                ui,
                m.stretch.k_b,
                "拉伸调律 k_b",
                "Stretch k_b",
                0.0,
                0.3,
                4,
                1.0
            );
            row!(
                ui,
                m.losses.b2,
                "高频损耗 b2 (×1e-7)",
                "Loss b2 (×1e-7)",
                0.0,
                6.0,
                2,
                1e7
            );
            row!(
                ui,
                m.losses.b2_top,
                "高音损耗 b2_top (×1e-7)",
                "Loss b2_top (×1e-7)",
                0.0,
                8.0,
                2,
                1e7
            );
            row!(
                ui,
                m.losses.b2_high,
                "顶端损耗 b2_high (×1e-7)",
                "Loss b2_high (×1e-7)",
                0.0,
                6.0,
                2,
                1e7
            );
            row!(
                ui,
                m.losses.b1_floor,
                "低音损耗底",
                "Loss b1 floor",
                0.0,
                0.5,
                3,
                1.0
            );
            {
                let mut wu = m.losses.wound_until as f64;
                let (c, f) = model_slider(
                    ui,
                    lang.pick("缠弦截止键", "Wound Until"),
                    &mut wu,
                    21.0..=60.0,
                    0,
                    1.0,
                    pal,
                    s,
                );
                if c {
                    m.losses.wound_until = wu.round().clamp(21.0, 60.0) as u8;
                }
                changed |= c;
                finished |= f;
            }
            row!(
                ui,
                m.unison.width_bass,
                "同度宽度 低音",
                "Unison Width Bass",
                0.0,
                1.0,
                3,
                1.0
            );
            row!(
                ui,
                m.unison.width_treble,
                "同度宽度 高音",
                "Unison Width Treble",
                0.0,
                5.0,
                2,
                1.0
            );
            row!(
                ui,
                m.unison.width_curve,
                "同度宽度曲线",
                "Unison Width Curve",
                0.2,
                3.0,
                2,
                1.0
            );
            row!(
                ui,
                m.unison.b_spread,
                "非谐性散布",
                "B Spread",
                0.0,
                0.1,
                3,
                1.0
            );
            row!(
                ui,
                m.unison.hit_spread,
                "击弦力度散布",
                "Hit Spread",
                0.0,
                0.8,
                2,
                1.0
            );
            row!(
                ui,
                m.unison.strike_spread,
                "击弦点散布",
                "Strike Spread",
                0.0,
                0.002,
                4,
                1.0
            );
        }
        NocturneTab::Body => {
            row!(
                ui,
                m.damper.strength,
                "制音强度",
                "Damper Strength",
                0.0,
                1.0,
                3,
                1.0
            );
            row!(
                ui,
                m.damper.contact_exponent,
                "制音接触指数",
                "Damper Exponent",
                0.5,
                3.0,
                2,
                1.0
            );
            row!(
                ui,
                m.damper.node_floor,
                "节点底限",
                "Damper Node Floor",
                0.0,
                1.0,
                2,
                1.0
            );
            row!(
                ui,
                m.damper.horizontal,
                "水平极化制音",
                "Damper Horizontal",
                0.0,
                1.0,
                2,
                1.0
            );
            row!(
                ui,
                m.damper.pedal_free,
                "踏板自由行程",
                "Pedal Free",
                0.0,
                0.8,
                2,
                1.0
            );
            row!(
                ui,
                m.damper.pedal_contact,
                "踏板接触点",
                "Pedal Contact",
                0.1,
                1.0,
                2,
                1.0
            );
            row!(
                ui,
                m.damper.pedal_curve,
                "踏板曲线",
                "Pedal Curve",
                0.5,
                3.0,
                2,
                1.0
            );
            row!(
                ui,
                m.damper.fall_time,
                "制音落下时间 (s)",
                "Fall Time (s)",
                0.001,
                0.1,
                4,
                1.0
            );
            row!(
                ui,
                m.damper.lift_time,
                "制音抬起时间 (s)",
                "Lift Time (s)",
                0.001,
                0.05,
                4,
                1.0
            );
            row!(
                ui,
                m.damper.behind_strike,
                "制音距击弦点 (m)",
                "Behind Strike (m)",
                0.0,
                0.2,
                4,
                1.0
            );
            row!(
                ui,
                m.damper.width,
                "制音毡宽 (m)",
                "Damper Width (m)",
                0.01,
                0.1,
                4,
                1.0
            );
            row!(
                ui,
                sb.loss_factor,
                "音板损耗系数",
                "Board Loss",
                0.0,
                0.1,
                4,
                1.0
            );
            row!(
                ui,
                sb.loss_corner,
                "音板损耗拐点 (Hz)",
                "Board Loss Corner",
                1000.0,
                10000.0,
                0,
                1.0
            );
            row!(
                ui,
                sb.loss_low_corner,
                "低模损耗拐点 (Hz)",
                "Low Loss Corner",
                0.0,
                300.0,
                1,
                1.0
            );
            row!(
                ui,
                sb.crown_freq,
                "音板拱起 (Hz)",
                "Crown Freq (Hz)",
                0.0,
                100.0,
                1,
                1.0
            );
            row!(
                ui,
                sb.yield_conductance,
                "琴桥屈服导纳",
                "Yield Conductance",
                0.0,
                0.01,
                5,
                1.0
            );
            row!(
                ui,
                sb.yield_corner,
                "琴桥屈服拐点 (Hz)",
                "Yield Corner",
                500.0,
                8000.0,
                0,
                1.0
            );
            row!(
                ui,
                sb.edge_loss,
                "边缘损耗",
                "Edge Loss",
                0.0,
                0.005,
                5,
                1.0
            );
            row!(ui, sb.back_gain, "背板增益", "Back Gain", 0.0, 2.0, 2, 1.0);
            row!(
                ui,
                sb.back_depth,
                "背板深度",
                "Back Depth",
                0.0,
                3.0,
                2,
                1.0
            );
            row!(ui, m.body.gain, "琴体增益", "Body Gain", 0.0, 0.2, 4, 1.0);
            row!(
                ui,
                m.body.slope,
                "琴体斜率 (dB/oct)",
                "Body Slope",
                -6.0,
                0.0,
                2,
                1.0
            );
            row!(
                ui,
                m.body.rise,
                "琴体建立时间 (s)",
                "Body Rise (s)",
                0.0,
                0.5,
                3,
                1.0
            );
            row!(
                ui,
                m.nonlinear.coupling,
                "非线性耦合",
                "Nonlinear Coupling",
                0.0,
                2.0,
                2,
                1.0
            );
            row!(ui, m.noise.case, "琴壳噪声", "Noise Case", 0.0, 0.2, 3, 1.0);
            row!(
                ui,
                m.noise.key_return,
                "键回弹噪声",
                "Noise Key Return",
                0.0,
                0.2,
                3,
                1.0
            );
            row!(
                ui,
                m.noise.damper_landing,
                "制音落地噪声",
                "Noise Damper Landing",
                0.0,
                0.1,
                4,
                1.0
            );
            if ui
                .checkbox(&mut m.body.enabled, lang.pick("琴体共鸣", "Body enabled"))
                .changed()
            {
                changed = true;
                finished = true;
            }
            if ui
                .checkbox(
                    &mut m.sympathetic.brake,
                    lang.pick("共鸣弦制动", "Sympathetic brake"),
                )
                .changed()
            {
                changed = true;
                finished = true;
            }
            if ui
                .checkbox(
                    &mut m.sympathetic.rear,
                    lang.pick("后段共鸣弦", "Sympathetic rear"),
                )
                .changed()
            {
                changed = true;
                finished = true;
            }
        }
        NocturneTab::Output => {
            row!(
                ui,
                m.output_gain_db,
                "输出增益 (dB)",
                "Output Gain (dB)",
                -12.0,
                12.0,
                1,
                1.0
            );
            let lim = m.limiter > 0.5;
            let mut lim_v = lim;
            if ui
                .checkbox(&mut lim_v, lang.pick("输出限幅器", "Output limiter"))
                .changed()
            {
                m.limiter = if lim_v { 1.0 } else { 0.0 };
                changed = true;
                finished = true;
            }
            row!(
                ui,
                m.limiter_ceiling_db,
                "限幅上限 (dBFS)",
                "Limiter Ceiling (dBFS)",
                -12.0,
                0.0,
                1,
                1.0
            );
            row!(
                ui,
                m.limiter_lookahead_ms,
                "限幅前瞻 (ms)",
                "Limiter Lookahead (ms)",
                0.0,
                10.0,
                2,
                1.0
            );
            row!(
                ui,
                sb.f_max,
                "音板最高频率 (Hz)",
                "Board f_max (Hz)",
                1000.0,
                6000.0,
                0,
                1.0
            );
            ui.label(
                                        egui::RichText::new(lang.pick(
                                            "音板结构为求构建速度用 2cm/3kHz 的较粗 FEM 网格；f_max 调高后重建会更慢。",
                                            "The board uses a coarser 2 cm / 3 kHz FEM grid for startup speed; raising f_max makes rebuilds slower.",
                                        ))
                                        .size(11.0 * s)
                                        .color(pal.dim),
                                    );
        }
    }
    m.soundboard = Some(sb);
    (changed, finished)
}
