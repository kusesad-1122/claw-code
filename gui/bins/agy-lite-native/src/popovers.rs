//! All floating native `egui` popovers anchored precisely to their trigger buttons:
//! - Model Picker (official Gemini/Claude icons, compact 26px rows, NO `>`, NO `查看用量`, single bottom Ultracode slider)
//! - Context Window + live Quota Rings (`244px` compact, exact CLI 1M/512K limit)
//! - Plus (`+`) `添加上下文` 6-row menu (official Chrome + Google Drive logos)
//! - Host Picker (`此计算机` / `远程` / `SSH 主机 >`)
//! - Searchable Project Picker (`搜索项目`, real `projectGroups`, `新建项目`, `无项目`)
//! - Account popover (live CLI email, inline quota rings + refresh, Settings/Store/Archived/Theme/RSS)
//! - Full-width Slash `/` command menu (official Canva/Chrome/Exa/GitHub/Gemini/Antigravity/plugin logos + right source label)
//! - Permission Mode menu & Command Palette (`⌘K`)

use std::collections::BTreeMap;

use egui::{
    Align, Align2, Area, Color32, CornerRadius, Id, Layout, Margin, Order, Pos2, Rect, RichText,
    ScrollArea, Sense, Shadow, Stroke, Ui, Vec2,
};

use crate::hooks::HookEvent;
use crate::icons::{BrandIcon, IconStore, VecIcon, paint_icon};
use crate::inspector::{BgTaskItem, PluginPanelEntry, render_plugin_panel_submenu};
use crate::local_data::{QuotaCache, SkillIconInfo};
use crate::state::{ChatEntryKind, StateSnapshot};
use crate::theme::{Palette, strong_text};
use crate::widgets::{
    effort_label_zh, format_reset_countdown, format_tokens_upper, paint_context_bar, paint_ring,
    quota_ring_color, show_ultracode_slider,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PopoverKind {
    ModelPicker,
    #[expect(dead_code, reason = "claw-code has no switchable sub-agent processes")]
    AgentPicker,
    ContextWindow,
    PlusMenu,
    #[expect(
        dead_code,
        reason = "claw-code runs locally without SSH remote host daemon"
    )]
    HostPicker,
    ProjectPicker,
    AccountMenu,
    ModeMenu,
    SlashMenu,
    SessionMenu(String),
    HeaderMenu,
    MoreMenu,
    OverviewMenu,
    Notifications,
}

#[derive(Debug, Clone)]
pub enum PopoverAction {
    Close,
    SelectModel {
        config_id: String,
        value: String,
    },
    SelectEffort {
        config_id: String,
        value: String,
    },
    SelectAgent(String),
    SelectMode(String),
    OpenUsage,
    SetCwd(String),
    PickNewProject,
    PickFiles,
    PickFolder,
    InsertText(String),
    OpenSlash,
    #[expect(
        dead_code,
        reason = "claw-code uses API token billing rather than quota buckets"
    )]
    RefreshQuota,
    RefreshState,
    #[expect(dead_code, reason = "single session store in claw-code")]
    ToggleStore,
    ToggleArchived,
    ToggleTheme,
    OpenSettings,
    OpenSkills,
    OpenReview,
    OpenPlugins,
    OpenPalette,
    #[expect(dead_code, reason = "claw-code has no built-in browser agent")]
    OpenBrowserAgent,
    #[expect(dead_code, reason = "claw-code has no Google Drive connector")]
    OpenDrivePlugins,
    OpenHostSsh,
    BackHostMain,
    PinSession(String),
    ArchiveSession(String),
    DeleteSession(String),
    CopyText(String, String),
    ExportMarkdown,
    OpenInspectorReview,
    OpenInspectorFiles,
    OpenInspectorTerminal,
    OpenInspectorBrowser,
    OpenInspectorBgTasks,
    OpenPluginPanel(String),
    OpenFile(String),
    MarkNotificationsRead,
    Toast(String),
}

pub fn model_brand(label: &str) -> Option<BrandIcon> {
    let low = label.to_ascii_lowercase();
    if low.contains("gemini") {
        Some(BrandIcon::Gemini)
    } else if low.contains("claude") {
        Some(BrandIcon::Claude)
    } else {
        None
    }
}

pub fn resolve_slash_icon<'a>(
    name: &str,
    skill_icons: &'a BTreeMap<String, SkillIconInfo>,
    mcp_icons: &'a BTreeMap<String, SkillIconInfo>,
) -> (Option<BrandIcon>, Option<&'a str>, &'a str) {
    let low = name.to_ascii_lowercase();
    if low == "browser" {
        return (Some(BrandIcon::Chrome), None, "");
    }
    if low == "exa agent" || low == "search" {
        return (Some(BrandIcon::Exa), None, "Exa");
    }
    if low == "gemini-frontend-design" {
        return (Some(BrandIcon::Gemini), None, "Gemini");
    }
    if low == "agy-customizations" || low == "antigravity-guide" {
        return (Some(BrandIcon::Antigravity), None, "Antigravity");
    }
    if let Some(info) = skill_icons.get(&low) {
        return (None, info.logo_path.as_deref(), info.source.as_str());
    }
    if let Some(rest) = low.strip_prefix("mcp:") {
        let server = rest.split(':').next().unwrap_or("");
        if server == "github" {
            return (Some(BrandIcon::GitHub), None, "GitHub");
        }
        if server == "exa" {
            return (Some(BrandIcon::Exa), None, "Exa");
        }
        if let Some(info) = mcp_icons.get(server) {
            return (None, info.logo_path.as_deref(), info.source.as_str());
        }
        for (k, v) in mcp_icons {
            if !server.is_empty() && (k.contains(server) || server.contains(k.as_str())) {
                return (None, v.logo_path.as_deref(), v.source.as_str());
            }
        }
    }
    (None, None, "")
}

pub fn slash_fallback_icon(name: &str) -> VecIcon {
    match name {
        "btw" | "grill-me" => VecIcon::ChatDots,
        "schedule" => VecIcon::Clock,
        "plan" => VecIcon::PlanBox,
        "diff" => VecIcon::Review,
        "compact" => VecIcon::Archive,
        _ if name.starts_with("mcp:") => VecIcon::PromptBox,
        _ => VecIcon::SlashBox,
    }
}

pub fn mode_label_zh(id: &str) -> &'static str {
    match id {
        "unrestricted" => "极速",
        "auto" => "自动",
        _ => "请求审查",
    }
}

pub fn mode_icon(id: &str) -> VecIcon {
    match id {
        "unrestricted" => VecIcon::ShieldAlert,
        "auto" => VecIcon::Shield,
        _ => VecIcon::Lock,
    }
}

/// Distinct highlight color for the unrestricted `极速` mode.
pub fn mode_accent_color(pal: &Palette) -> Color32 {
    if pal.is_dark() {
        Color32::from_rgb(0xF5, 0x9E, 0x0B)
    } else {
        Color32::from_rgb(0xD9, 0x77, 0x06)
    }
}

fn popover_pos(
    anchor: Rect,
    width: f32,
    est_h: f32,
    align_right: bool,
    above: bool,
    screen: Rect,
) -> Pos2 {
    let x = if align_right {
        anchor.right() - width
    } else {
        anchor.left()
    };
    let x = x.clamp(10.0, (screen.right() - width - 10.0).max(10.0));
    let y = if above {
        let top = anchor.top() - est_h - 8.0;
        if top >= 10.0 {
            top
        } else {
            anchor.bottom() + 6.0
        }
    } else {
        anchor.bottom() + 6.0
    };
    let y = y.clamp(10.0, (screen.bottom() - est_h - 10.0).max(10.0));
    Pos2::new(x, y)
}

fn menu_frame(pal: &Palette, pad_x: i8, pad_y: i8) -> egui::Frame {
    egui::Frame::NONE
        .fill(pal.menu_bg)
        .stroke(Stroke::new(1.0, pal.menu_border))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::symmetric(pad_x, pad_y))
        .shadow(Shadow {
            offset: [0, 10],
            blur: 28,
            spread: 0,
            color: pal.shadow_color,
        })
}

fn menu_row_button(
    ui: &mut Ui,
    height: f32,
    active: bool,
    pal: &Palette,
    draw: impl FnOnce(&mut Ui),
) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, height), Sense::click());
    if resp.hovered() || active {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(7),
            if resp.hovered() {
                pal.hover
            } else {
                Color32::TRANSPARENT
            },
        );
    }
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(Vec2::new(8.0, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 7.0;
    draw(&mut child);
    resp
}

#[expect(
    dead_code,
    reason = "claw-code uses API token billing rather than quota buckets"
)]
pub fn render_quota_groups(ui: &mut Ui, quota: Option<&QuotaCache>, pal: &Palette) {
    let Some(q) = quota else {
        ui.label(
            RichText::new("正在读取配额…")
                .size(10.6)
                .color(pal.text_muted),
        );
        return;
    };
    if q.groups.is_empty() {
        ui.label(
            RichText::new("暂无配额缓存，点击刷新。")
                .size(10.6)
                .color(pal.text_muted),
        );
        return;
    }
    let ring_bg = if pal.is_dark() {
        Color32::from_rgba_unmultiplied(255, 255, 255, 36)
    } else {
        Color32::from_rgba_unmultiplied(0, 0, 0, 30)
    };
    for (gi, g) in q.groups.iter().enumerate() {
        if gi > 0 {
            ui.add_space(4.0);
        }
        ui.label(
            RichText::new(&g.name)
                .size(11.8)
                .strong()
                .color(pal.text_emphasis),
        );
        for b in &g.buckets {
            let pct = (b.fraction * 100.0).round() as i64;
            let lbl = b
                .label
                .strip_suffix("剩余")
                .map_or_else(|| b.label.clone(), |s| format!("{s}限额"));
            let cd = format_reset_countdown(&b.reset_time);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(RichText::new(lbl).size(11.3).color(pal.text_secondary));
                    if !cd.is_empty() {
                        ui.label(RichText::new(cd).size(10.2).color(pal.text_muted));
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (rr, _) = ui.allocate_exact_size(Vec2::splat(15.0), Sense::hover());
                    paint_ring(
                        ui.painter(),
                        rr.center(),
                        5.8,
                        1.85,
                        b.fraction as f32,
                        ring_bg,
                        quota_ring_color(b.fraction),
                    );
                    ui.label(
                        RichText::new(format!("剩余 {pct}%"))
                            .size(11.3)
                            .color(pal.text_secondary),
                    );
                });
            });
            ui.add_space(4.0);
        }
    }
}

pub struct PopoverCtx<'a> {
    pub kind: &'a PopoverKind,
    pub anchor: Rect,
    pub composer_rect: Rect,
    pub snap: &'a StateSnapshot,
    pub icons: &'a mut IconStore,
    pub pal: &'a Palette,
    pub skill_icons: &'a BTreeMap<String, SkillIconInfo>,
    pub mcp_icons: &'a BTreeMap<String, SkillIconInfo>,
    pub effort_drag: &'a mut Option<f32>,
    pub model_picker_list: &'a mut bool,
    pub proj_search: &'a mut String,
    pub host_show_ssh: bool,
    pub ssh_hosts: &'a [String],
    pub slash_filter: &'a str,
    pub slash_idx: &'a mut usize,
    pub just_opened: bool,
    pub bg_tasks: &'a [BgTaskItem],
    pub hook_events: &'a [HookEvent],
    pub recent_toasts: &'a [(String, String)],
    pub plugin_panels: &'a [PluginPanelEntry],
    pub overview_sub_open: &'a mut bool,
    pub overview_more_open: &'a mut bool,
    pub agent_sub_open: &'a mut bool,
}

pub fn show_popover(ctx: &egui::Context, pc: PopoverCtx<'_>) -> Vec<PopoverAction> {
    let mut actions = Vec::new();
    let screen = ctx.content_rect();
    let dark = pc.pal.is_dark();

    // Backdrop click closes popover (except SlashMenu which follows composer input)
    if !matches!(pc.kind, PopoverKind::SlashMenu) && ctx.input(|i| i.key_pressed(egui::Key::Escape))
    {
        return vec![PopoverAction::Close];
    }

    let area_id = Id::unique(("agy-popover", std::mem::discriminant(pc.kind)));
    let h_key = Id::unique(("agy-popover-h", std::mem::discriminant(pc.kind)));
    let cached_h = ctx.data(|d| d.get_temp::<f32>(h_key));
    let pop_rect: Rect;
    let mut extra_rect = Rect::NOTHING;

    match pc.kind {
        PopoverKind::ModelPicker => {
            let model_opt = pc
                .snap
                .config_options
                .iter()
                .find(|c| c.id == "model" || c.category == "model");
            let eff_opt = pc
                .snap
                .config_options
                .iter()
                .find(|c| c.id == "thought_level" || c.category == "thought_level");
            let levels: Vec<(String, String)> = eff_opt
                .map(|o| {
                    o.options
                        .iter()
                        .map(|c| (c.value.clone(), c.name.clone()))
                        .collect()
                })
                .unwrap_or_default();
            let cur_eff_idx = eff_opt
                .and_then(|o| o.options.iter().position(|c| c.value == o.current_value))
                .unwrap_or(0);
            let active_eff_idx = if let Some(frac) = *pc.effort_drag {
                ((frac.clamp(0.0, 1.0) * levels.len().saturating_sub(1) as f32).round() as usize)
                    .min(levels.len().saturating_sub(1))
            } else {
                cur_eff_idx
            };
            let cur_eff_val = levels
                .get(active_eff_idx)
                .map(|(v, _)| v.as_str())
                .or_else(|| eff_opt.map(|o| o.current_value.as_str()))
                .unwrap_or("");
            let cur_eff_lbl = effort_label_zh(cur_eff_val);
            let is_max_cur = levels.len() >= 2 && active_eff_idx == levels.len() - 1;
            let cur_model_lbl = model_opt
                .and_then(|m| {
                    m.options
                        .iter()
                        .find(|o| o.value == m.current_value)
                        .map(|o| {
                            if o.name.is_empty() {
                                o.value.as_str()
                            } else {
                                o.name.as_str()
                            }
                        })
                })
                .unwrap_or("选择模型");

            let show_list = *pc.model_picker_list || levels.is_empty();
            let width = if show_list { 242.0 } else { 216.0 };
            let row_count = model_opt.map_or(1, |m| m.options.len().max(1));
            let est_h = cached_h.unwrap_or(if show_list {
                40.0 + row_count as f32 * 26.0
            } else {
                114.0
            });
            let pos = popover_pos(pc.anchor, width, est_h, true, true, screen);
            let resp = Area::new(area_id)
                .order(Order::Foreground)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    let frame_pad = if show_list { (5, 5) } else { (12, 10) };
                    menu_frame(pc.pal, frame_pad.0, frame_pad.1).show(ui, |ui| {
                        ui.set_width(width - frame_pad.0 as f32 * 2.0);
                        if !show_list {
                            // Compact centered effort card + sleek Claude Ultracode slider
                            let eff_col = if is_max_cur {
                                if dark {
                                    Color32::from_rgb(0xB7, 0x94, 0xF4)
                                } else {
                                    Color32::from_rgb(0x8B, 0x5C, 0xF6)
                                }
                            } else {
                                pc.pal.text_emphasis
                            };
                            let eff_hint = match cur_eff_val {
                                "xhigh" | "extra" | "max" | "high" => "使用额度消耗更快",
                                "medium" => "速度与推理平衡",
                                _ => "响应更快，消耗更低",
                            };
                            ui.vertical_centered(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.label(strong_text(
                                    if cur_eff_lbl.is_empty() {
                                        "默认"
                                    } else {
                                        cur_eff_lbl
                                    },
                                    14.8,
                                    eff_col,
                                ));
                                // Clickable model name + `>` arrow -> switches to model list
                                let mut m_job = egui::text::LayoutJob::simple_singleline(
                                    cur_model_lbl.to_owned(),
                                    egui::FontId::proportional(11.8),
                                    pc.pal.text_secondary,
                                );
                                m_job.wrap = egui::text::TextWrapping {
                                    max_width: 158.0,
                                    max_rows: 1,
                                    break_anywhere: true,
                                    overflow_character: Some('…'),
                                };
                                let mg = ui.painter().layout_job(m_job);
                                let total_w = mg.size().x + 16.0;
                                let (mr, mresp) = ui
                                    .allocate_exact_size(Vec2::new(total_w, 18.0), Sense::click());
                                if mresp.hovered() {
                                    ui.painter().rect_filled(
                                        mr.expand2(Vec2::new(5.0, 1.0)),
                                        CornerRadius::same(5),
                                        pc.pal.hover,
                                    );
                                }
                                ui.painter().galley(
                                    Pos2::new(mr.left() + 2.0, mr.center().y - mg.size().y * 0.5),
                                    mg,
                                    pc.pal.text_secondary,
                                );
                                paint_icon(
                                    ui.painter(),
                                    Rect::from_center_size(
                                        Pos2::new(mr.right() - 6.0, mr.center().y),
                                        Vec2::splat(10.0),
                                    ),
                                    VecIcon::ChevronRight,
                                    pc.pal.text_muted,
                                );
                                if mresp
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .on_hover_text("切换模型")
                                    .clicked()
                                {
                                    *pc.model_picker_list = true;
                                }
                                ui.label(
                                    RichText::new(eff_hint).size(10.4).color(pc.pal.text_muted),
                                );
                            });
                            ui.add_space(7.0);
                            if let Some(eopt) = eff_opt
                                && let Some(new_idx) = show_ultracode_slider(
                                    ui,
                                    &levels,
                                    cur_eff_idx,
                                    pc.effort_drag,
                                    pc.pal,
                                )
                            {
                                actions.push(PopoverAction::SelectEffort {
                                    config_id: eopt.id.clone(),
                                    value: levels[new_idx].0.clone(),
                                });
                            }
                        } else {
                            // Expanded model list view (reached by clicking `{model} ›`)
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.horizontal(|ui| {
                                if !levels.is_empty()
                                    && crate::icons::icon_button(
                                        ui,
                                        VecIcon::Back,
                                        20.0,
                                        pc.pal.text_muted,
                                        pc.pal.hover,
                                        "返回思考强度",
                                    )
                                    .clicked()
                                {
                                    *pc.model_picker_list = false;
                                } else {
                                    ui.add_space(4.0);
                                }
                                ui.label(
                                    RichText::new("选择模型")
                                        .size(11.8)
                                        .color(pc.pal.text_muted),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if crate::icons::icon_button(
                                        ui,
                                        VecIcon::Refresh,
                                        20.0,
                                        pc.pal.text_muted,
                                        pc.pal.hover,
                                        "刷新状态",
                                    )
                                    .clicked()
                                    {
                                        actions.push(PopoverAction::RefreshState);
                                    }
                                });
                            });
                            ui.add_space(2.0);
                            if let Some(mopt) = model_opt {
                                for m in &mopt.options {
                                    let act = m.value == mopt.current_value;
                                    let label = if m.name.is_empty() { &m.value } else { &m.name };
                                    let brand = model_brand(label);
                                    let r = menu_row_button(ui, 28.0, act, pc.pal, |ui| {
                                        if let Some(b) = brand {
                                            pc.icons.draw_brand(ui, b, 14.5, dark);
                                        } else {
                                            ui.allocate_exact_size(
                                                Vec2::splat(14.5),
                                                Sense::hover(),
                                            );
                                        }
                                        ui.label(RichText::new(label).size(12.6).color(if act {
                                            pc.pal.text_emphasis
                                        } else {
                                            pc.pal.text
                                        }));
                                        if act {
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    let (cr, _) = ui.allocate_exact_size(
                                                        Vec2::splat(13.0),
                                                        Sense::hover(),
                                                    );
                                                    paint_icon(
                                                        ui.painter(),
                                                        cr,
                                                        VecIcon::Check,
                                                        pc.pal.text_emphasis,
                                                    );
                                                },
                                            );
                                        }
                                    });
                                    if r.clicked() {
                                        if !act {
                                            actions.push(PopoverAction::SelectModel {
                                                config_id: mopt.id.clone(),
                                                value: m.value.clone(),
                                            });
                                        }
                                        *pc.model_picker_list = false;
                                    }
                                }
                            } else {
                                ui.label(
                                    RichText::new("等待 ACP 连接返回模型列表…")
                                        .size(11.5)
                                        .color(pc.pal.text_muted),
                                );
                            }
                        }
                        // Hairline divider + `查看用量 >` + `[Robot] {agent} >` matching official menu
                        let (sr, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width().max(40.0), 8.0),
                            Sense::hover(),
                        );
                        ui.painter().hline(
                            sr.left() + 4.0..=sr.right() - 4.0,
                            sr.center().y,
                            Stroke::new(0.6, pc.pal.border),
                        );
                        if !show_list {
                            let ur = menu_row_button(ui, 26.0, false, pc.pal, |ui| {
                                let (ir, _) =
                                    ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                                paint_icon(ui.painter(), ir, VecIcon::Clock, pc.pal.text_secondary);
                                ui.label(
                                    RichText::new("查看用量")
                                        .size(12.0)
                                        .color(pc.pal.text_secondary),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let (cr, _) =
                                        ui.allocate_exact_size(Vec2::splat(11.0), Sense::hover());
                                    paint_icon(
                                        ui.painter(),
                                        cr,
                                        VecIcon::ChevronRight,
                                        pc.pal.text_muted,
                                    );
                                });
                            });
                            if ur.clicked() {
                                actions.push(PopoverAction::OpenUsage);
                            }
                        } else {
                            let ur = menu_row_button(ui, 27.0, false, pc.pal, |ui| {
                                let (ir, _) =
                                    ui.allocate_exact_size(Vec2::splat(13.5), Sense::hover());
                                paint_icon(ui.painter(), ir, VecIcon::Clock, pc.pal.text_secondary);
                                ui.label(RichText::new("查看用量").size(12.4).color(pc.pal.text));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let (cr, _) =
                                        ui.allocate_exact_size(Vec2::splat(11.5), Sense::hover());
                                    paint_icon(
                                        ui.painter(),
                                        cr,
                                        VecIcon::ChevronRight,
                                        pc.pal.text_muted,
                                    );
                                });
                            });
                            if ur.clicked() {
                                actions.push(PopoverAction::OpenUsage);
                            }
                        }
                        let cur_agent_lbl = if pc.snap.current_agent.is_empty() {
                            "主智能体"
                        } else {
                            pc.snap.current_agent.as_str()
                        };
                        let ag_r = menu_row_button(ui, 27.0, *pc.agent_sub_open, pc.pal, |ui| {
                            let (ir, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                            paint_icon(
                                ui.painter(),
                                ir,
                                VecIcon::Robot,
                                if pc.snap.agent_locked {
                                    pc.pal.text_muted
                                } else {
                                    pc.pal.text_emphasis
                                },
                            );
                            ui.label(strong_text(
                                cur_agent_lbl,
                                12.4,
                                if pc.snap.agent_locked {
                                    pc.pal.text_muted
                                } else {
                                    pc.pal.text_emphasis
                                },
                            ));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let (cr, _) =
                                    ui.allocate_exact_size(Vec2::splat(11.5), Sense::hover());
                                paint_icon(
                                    ui.painter(),
                                    cr,
                                    VecIcon::ChevronRight,
                                    pc.pal.text_muted,
                                );
                            });
                        });
                        if ag_r.hovered() || ag_r.clicked() {
                            *pc.agent_sub_open = true;
                        }
                        if *pc.agent_sub_open {
                            let sub_w = 186.0;
                            let sx = if ag_r.rect.right() + sub_w + 10.0 <= screen.right() {
                                ag_r.rect.right() + 6.0
                            } else {
                                (ag_r.rect.left() - sub_w - 6.0).max(screen.left() + 6.0)
                            };
                            let sy = (ag_r.rect.top() - 28.0).clamp(
                                screen.top() + 8.0,
                                (screen.bottom() - 130.0).max(screen.top() + 8.0),
                            );
                            let sub_resp = Area::new(Id::unique("agy-agent-submenu"))
                                .order(Order::Foreground)
                                .fixed_pos(Pos2::new(sx, sy))
                                .show(ctx, |ui| {
                                    menu_frame(pc.pal, 6, 6).show(ui, |ui| {
                                        ui.set_width(sub_w - 12.0);
                                        render_agent_options_list(
                                            ui,
                                            pc.snap,
                                            pc.pal,
                                            &mut actions,
                                        );
                                    });
                                });
                            extra_rect = sub_resp.response.rect;
                        }
                    });
                });
            pop_rect = resp.response.rect;
        }
        PopoverKind::AgentPicker => {
            let width = 198.0;
            let est_h = cached_h.unwrap_or(112.0);
            let pos = popover_pos(pc.anchor, width, est_h, true, true, screen);
            let resp = Area::new(area_id)
                .order(Order::Foreground)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    menu_frame(pc.pal, 6, 6).show(ui, |ui| {
                        ui.set_width(width - 12.0);
                        render_agent_options_list(ui, pc.snap, pc.pal, &mut actions);
                    });
                });
            pop_rect = resp.response.rect;
        }
        PopoverKind::ContextWindow => {
            let width = 244.0;
            let est_h = cached_h.unwrap_or(320.0);
            let pos = popover_pos(pc.anchor, width, est_h, true, true, screen);
            let resp = Area::new(area_id)
                .order(Order::Foreground)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    menu_frame(pc.pal, 10, 8).show(ui, |ui| {
                        ui.set_width(width - 20.0);
                        ui.spacing_mut().item_spacing.y = 3.0;
                        let used = pc.snap.context_used;
                        let size = pc.snap.context_size;
                        let pct = (used * 100).checked_div(size).map_or(0, |v| v.min(100));
                        let conv_chars: usize = pc
                            .snap
                            .entries
                            .iter()
                            .filter(|e| {
                                matches!(
                                    e.kind,
                                    ChatEntryKind::User | ChatEntryKind::Assistant { .. }
                                )
                            })
                            .map(|e| e.text.chars().count())
                            .sum();
                        let conv_est = if used > 0 {
                            ((conv_chars as f64 / 3.6).round() as u64).min(used)
                        } else {
                            0
                        };
                        let sys_tools = used.saturating_sub(conv_est);
                        let free = size.saturating_sub(used);

                        ui.label(
                            RichText::new("上下文窗口")
                                .size(11.4)
                                .color(pc.pal.text_muted),
                        );
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("已用 {pct}%"))
                                    .size(12.4)
                                    .strong()
                                    .color(pc.pal.text_emphasis),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let ratio_lbl = format!(
                                    "{} / {} 个 token",
                                    format_tokens_upper(used),
                                    if size > 0 {
                                        format_tokens_upper(size)
                                    } else {
                                        "—".to_owned()
                                    }
                                );
                                let lbl = ui.label(
                                    RichText::new(ratio_lbl).size(11.2).color(pc.pal.text_muted),
                                );
                                if size > 0 {
                                    lbl.on_hover_text(format!("CLI 返回实时上限：{size} token"));
                                }
                            });
                        });
                        let (bar_r, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 5.0),
                            Sense::hover(),
                        );
                        let sf = if size > 0 {
                            sys_tools as f32 / size as f32
                        } else {
                            0.0
                        };
                        let cf = if size > 0 {
                            conv_est as f32 / size as f32
                        } else {
                            0.0
                        };
                        paint_context_bar(ui.painter(), bar_r, sf, cf, pc.pal);
                        ui.add_space(2.0);
                        let sys_dot = if dark {
                            Color32::from_rgb(0xD4, 0xD4, 0xD8)
                        } else {
                            Color32::from_rgb(0x52, 0x52, 0x5B)
                        };
                        let conv_dot = if dark {
                            Color32::from_rgb(0x71, 0x71, 0x7A)
                        } else {
                            Color32::from_rgb(0xA1, 0xA1, 0xAA)
                        };
                        for (label, val, dot, hollow) in [
                            ("指令和工具", format_tokens_upper(sys_tools), sys_dot, false),
                            ("对话", format_tokens_upper(conv_est), conv_dot, false),
                            (
                                "可用",
                                if size > 0 {
                                    format_tokens_upper(free)
                                } else {
                                    "—".to_owned()
                                },
                                pc.pal.text_muted,
                                true,
                            ),
                        ] {
                            ui.horizontal(|ui| {
                                let (dr, _) =
                                    ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                                if hollow {
                                    ui.painter().circle_stroke(
                                        dr.center(),
                                        3.2,
                                        Stroke::new(1.3, dot),
                                    );
                                } else {
                                    ui.painter().circle_filled(dr.center(), 3.2, dot);
                                }
                                ui.label(RichText::new(label).size(11.4).color(pc.pal.text));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(val).size(11.4).color(pc.pal.text_emphasis),
                                    );
                                });
                            });
                        }
                        ui.add_space(2.0);
                        ui.separator();
                        ui.label(
                            RichText::new(
                                "Claw Code 按 API Token 计费，可使用 /cost 查看估算费用。",
                            )
                            .size(11.0)
                            .color(pc.pal.text_muted),
                        );
                    });
                });
            pop_rect = resp.response.rect;
        }
        PopoverKind::PlusMenu => {
            let width = 222.0;
            let est_h = cached_h.unwrap_or(156.0);
            let pos = popover_pos(pc.anchor, width, est_h, false, true, screen);
            let resp = Area::new(area_id)
                .order(Order::Foreground)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    menu_frame(pc.pal, 6, 6).show(ui, |ui| {
                        ui.set_width(width - 12.0);
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.horizontal(|ui| {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("添加上下文")
                                    .size(11.8)
                                    .color(pc.pal.text_muted),
                            );
                        });
                        for (ic, lbl, act) in [
                            (VecIcon::Paperclip, "文件", PopoverAction::PickFiles),
                            (VecIcon::Folder, "文件夹", PopoverAction::PickFolder),
                            (
                                VecIcon::AtSign,
                                "提及 @path",
                                PopoverAction::InsertText("@".to_owned()),
                            ),
                            (VecIcon::SlashBox, "斜杠命令 /", PopoverAction::OpenSlash),
                        ] {
                            let r = menu_row_button(ui, 32.0, false, pc.pal, |ui| {
                                let (ir, _) =
                                    ui.allocate_exact_size(Vec2::splat(15.0), Sense::hover());
                                paint_icon(ui.painter(), ir, ic, pc.pal.text_secondary);
                                ui.label(RichText::new(lbl).size(12.8).color(pc.pal.text_emphasis));
                            });
                            if r.clicked() {
                                actions.push(act);
                                actions.push(PopoverAction::Close);
                            }
                        }
                    });
                });
            pop_rect = resp.response.rect;
        }
        PopoverKind::HostPicker => {
            let width = 222.0;
            let pos = popover_pos(
                pc.anchor,
                width,
                cached_h.unwrap_or(156.0),
                false,
                true,
                screen,
            );
            let resp = Area::new(area_id)
                .order(Order::Foreground)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    menu_frame(pc.pal, 5, 5).show(ui, |ui| {
                        ui.set_width(width - 10.0);
                        if pc.host_show_ssh {
                            let bk = menu_row_button(ui, 28.0, false, pc.pal, |ui| {
                                let (ir, _) =
                                    ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                                paint_icon(ui.painter(), ir, VecIcon::Back, pc.pal.text_muted);
                                ui.label(RichText::new("返回").size(12.4).color(pc.pal.text_muted));
                            });
                            if bk.clicked() {
                                actions.push(PopoverAction::BackHostMain);
                            }
                            ui.separator();
                            if pc.ssh_hosts.is_empty() {
                                ui.label(
                                    RichText::new("未在 ~/.ssh/config 找到 SSH 主机")
                                        .size(11.6)
                                        .color(pc.pal.text_muted),
                                );
                            } else {
                                for h in pc.ssh_hosts {
                                    let r = menu_row_button(ui, 28.0, false, pc.pal, |ui| {
                                        let (ir, _) = ui
                                            .allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                                        paint_icon(
                                            ui.painter(),
                                            ir,
                                            VecIcon::Terminal,
                                            pc.pal.text_muted,
                                        );
                                        ui.label(
                                            RichText::new(h).size(12.4).color(pc.pal.text_emphasis),
                                        );
                                    });
                                    if r.clicked() {
                                        actions.push(PopoverAction::Toast(format!(
                                            "已记录 SSH 主机：{h}（远程连接需 CLI 支持）"
                                        )));
                                        actions.push(PopoverAction::Close);
                                    }
                                }
                            }
                        } else {
                            let r1 = menu_row_button(ui, 40.0, true, pc.pal, |ui| {
                                let (ir, _) =
                                    ui.allocate_exact_size(Vec2::splat(15.0), Sense::hover());
                                paint_icon(
                                    ui.painter(),
                                    ir,
                                    VecIcon::Monitor,
                                    pc.pal.text_emphasis,
                                );
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    ui.label(
                                        RichText::new("此计算机")
                                            .size(12.6)
                                            .color(pc.pal.text_emphasis),
                                    );
                                    ui.label(
                                        RichText::new("在本机上运行")
                                            .size(11.0)
                                            .color(pc.pal.text_muted),
                                    );
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let (cr, _) =
                                        ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                                    paint_icon(
                                        ui.painter(),
                                        cr,
                                        VecIcon::Check,
                                        pc.pal.text_emphasis,
                                    );
                                });
                            });
                            if r1.clicked() {
                                actions.push(PopoverAction::Close);
                            }
                            let r2 = menu_row_button(ui, 40.0, false, pc.pal, |ui| {
                                let (ir, _) =
                                    ui.allocate_exact_size(Vec2::splat(15.0), Sense::hover());
                                paint_icon(ui.painter(), ir, VecIcon::Cloud, pc.pal.text_secondary);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    ui.label(
                                        RichText::new("远程")
                                            .size(12.6)
                                            .color(pc.pal.text_emphasis),
                                    );
                                    ui.label(
                                        RichText::new("在云端环境中运行")
                                            .size(11.0)
                                            .color(pc.pal.text_muted),
                                    );
                                });
                            });
                            if r2.clicked() {
                                actions.push(PopoverAction::Toast(
                                    "远程云端运行需在 CLI 启用 --remote-agent；当前保持本机运行"
                                        .to_owned(),
                                ));
                                actions.push(PopoverAction::Close);
                            }
                            ui.separator();
                            let r3 = menu_row_button(ui, 30.0, false, pc.pal, |ui| {
                                let (ir, _) =
                                    ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                                paint_icon(
                                    ui.painter(),
                                    ir,
                                    VecIcon::Terminal,
                                    pc.pal.text_secondary,
                                );
                                ui.label(
                                    RichText::new("SSH 主机")
                                        .size(12.6)
                                        .color(pc.pal.text_emphasis),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let (cr, _) =
                                        ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                                    paint_icon(
                                        ui.painter(),
                                        cr,
                                        VecIcon::ChevronRight,
                                        pc.pal.text_muted,
                                    );
                                });
                            });
                            if r3.clicked() {
                                actions.push(PopoverAction::OpenHostSsh);
                            }
                        }
                    });
                });
            pop_rect = resp.response.rect;
        }
        PopoverKind::ProjectPicker => {
            let width = 248.0;
            let cur_cwd = &pc.snap.cwd;
            let is_home = cur_cwd.is_empty()
                || cur_cwd.trim_end_matches('/')
                    == crate::local_data::home_dir()
                        .to_string_lossy()
                        .trim_end_matches('/');
            let pos = popover_pos(
                pc.anchor,
                width,
                cached_h.unwrap_or(340.0),
                false,
                true,
                screen,
            );
            let resp = Area::new(area_id)
                .order(Order::Foreground)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    menu_frame(pc.pal, 5, 5).show(ui, |ui| {
                        ui.set_width(width - 10.0);
                        ui.horizontal(|ui| {
                            ui.add_space(6.0);
                            let (sr, _) = ui.allocate_exact_size(Vec2::splat(13.5), Sense::hover());
                            paint_icon(ui.painter(), sr, VecIcon::Search, pc.pal.text_muted);
                            ui.add(
                                egui::TextEdit::singleline(pc.proj_search)
                                    .frame(egui::Frame::NONE)
                                    .hint_text("搜索项目")
                                    .desired_width(ui.available_width()),
                            );
                        });
                        ui.separator();
                        let q = pc.proj_search.trim().to_ascii_lowercase();
                        ScrollArea::vertical().max_height(226.0).show(ui, |ui| {
                            let mut any = false;
                            for pg in &pc.snap.project_groups {
                                if !q.is_empty()
                                    && !pg.name.to_ascii_lowercase().contains(&q)
                                    && !pg.cwd.to_ascii_lowercase().contains(&q)
                                {
                                    continue;
                                }
                                any = true;
                                let act = !is_home && pg.cwd == *cur_cwd;
                                let r = menu_row_button(ui, 28.0, act, pc.pal, |ui| {
                                    let (ir, _) =
                                        ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                                    paint_icon(
                                        ui.painter(),
                                        ir,
                                        VecIcon::Folder,
                                        pc.pal.text_muted,
                                    );
                                    ui.label(RichText::new(&pg.name).size(12.6).color(if act {
                                        pc.pal.text_emphasis
                                    } else {
                                        pc.pal.text
                                    }));
                                    if act {
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                let (cr, _) = ui.allocate_exact_size(
                                                    Vec2::splat(13.0),
                                                    Sense::hover(),
                                                );
                                                paint_icon(
                                                    ui.painter(),
                                                    cr,
                                                    VecIcon::Check,
                                                    pc.pal.text_emphasis,
                                                );
                                            },
                                        );
                                    }
                                });
                                if r.on_hover_text(&pg.cwd).clicked() {
                                    actions.push(PopoverAction::SetCwd(pg.cwd.clone()));
                                    actions.push(PopoverAction::Close);
                                }
                            }
                            if !any {
                                ui.label(
                                    RichText::new("无匹配项目")
                                        .size(11.6)
                                        .color(pc.pal.text_muted),
                                );
                            }
                        });
                        ui.separator();
                        let nr = menu_row_button(ui, 28.0, false, pc.pal, |ui| {
                            let (ir, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                            paint_icon(ui.painter(), ir, VecIcon::FolderPlus, pc.pal.text_muted);
                            ui.label(RichText::new("新建项目").size(12.6).color(pc.pal.text));
                        });
                        if nr.clicked() {
                            actions.push(PopoverAction::PickNewProject);
                            actions.push(PopoverAction::Close);
                        }
                        ui.separator();
                        let mr = menu_row_button(ui, 28.0, is_home, pc.pal, |ui| {
                            let (ir, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                            paint_icon(ui.painter(), ir, VecIcon::FolderOff, pc.pal.text_muted);
                            ui.label(RichText::new("无项目").size(12.6).color(if is_home {
                                pc.pal.text_emphasis
                            } else {
                                pc.pal.text
                            }));
                            if is_home {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let (cr, _) =
                                        ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                                    paint_icon(
                                        ui.painter(),
                                        cr,
                                        VecIcon::Check,
                                        pc.pal.text_emphasis,
                                    );
                                });
                            }
                        });
                        if mr.clicked() {
                            actions.push(PopoverAction::SetCwd(String::new()));
                            actions.push(PopoverAction::Close);
                        }
                    });
                });
            pop_rect = resp.response.rect;
        }
        PopoverKind::AccountMenu => {
            let width = 258.0;
            let pos = popover_pos(
                pc.anchor,
                width,
                cached_h.unwrap_or(420.0),
                false,
                true,
                screen,
            );
            let email = &pc.snap.account_email;
            let init = initials(email);
            let resp = Area::new(area_id)
                .order(Order::Foreground)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    menu_frame(pc.pal, 8, 8).show(ui, |ui| {
                        ui.set_width(width - 16.0);
                        ui.horizontal(|ui| {
                            let (ar, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                            ui.painter().circle_filled(ar.center(), 16.0, pc.pal.purple);
                            ui.painter().text(
                                ar.center(),
                                Align2::CENTER_CENTER,
                                &init,
                                egui::FontId::proportional(12.0),
                                Color32::WHITE,
                            );
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.label(
                                    RichText::new(email)
                                        .size(12.2)
                                        .strong()
                                        .color(pc.pal.text_emphasis),
                                );
                                let st_lbl = if pc.snap.connected {
                                    "已连接"
                                } else if pc.snap.connecting {
                                    "连接中"
                                } else {
                                    "未连接"
                                };
                                ui.label(
                                    RichText::new(format!("claw acp · {st_lbl}"))
                                        .size(10.8)
                                        .color(pc.pal.text_muted),
                                );
                            });
                        });
                        ui.add_space(4.0);
                        ui.separator();
                        let items = [
                            (
                                VecIcon::Gear,
                                "设置…".to_owned(),
                                PopoverAction::OpenSettings,
                            ),
                            (
                                VecIcon::Archive,
                                if pc.snap.prefs.show_archived {
                                    "隐藏已归档对话".to_owned()
                                } else {
                                    format!("显示已归档（{}）", pc.snap.archived_sessions.len())
                                },
                                PopoverAction::ToggleArchived,
                            ),
                            (
                                if dark { VecIcon::Sun } else { VecIcon::Moon },
                                if dark {
                                    "切换到亮色外观".to_owned()
                                } else {
                                    "切换到暗色外观".to_owned()
                                },
                                PopoverAction::ToggleTheme,
                            ),
                            (
                                VecIcon::Search,
                                "搜索与命令 (⌘K)".to_owned(),
                                PopoverAction::OpenPalette,
                            ),
                        ];
                        for (ic, lbl, act) in items {
                            let r = menu_row_button(ui, 28.0, false, pc.pal, |ui| {
                                let (ir, _) =
                                    ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                                paint_icon(ui.painter(), ir, ic, pc.pal.text_muted);
                                ui.label(RichText::new(lbl).size(12.4).color(pc.pal.text));
                            });
                            if r.clicked() {
                                actions.push(act);
                                actions.push(PopoverAction::Close);
                            }
                        }
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("进程内存")
                                    .size(10.8)
                                    .color(pc.pal.text_muted),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("{:.1} MB RSS", pc.snap.rss_mb))
                                        .monospace()
                                        .size(10.8)
                                        .color(pc.pal.text_muted),
                                );
                            });
                        });
                    });
                });
            pop_rect = resp.response.rect;
        }
        PopoverKind::ModeMenu => {
            // Exact 3-option execution permission selector (matching Image 5)
            let width = 250.0;
            let est_h = cached_h.unwrap_or(148.0);
            let pos = popover_pos(pc.anchor, width, est_h, false, true, screen);
            let fast_col = mode_accent_color(pc.pal);
            let cur_norm = match pc.snap.current_mode_id.as_str() {
                "unrestricted" => "unrestricted",
                "auto" => "auto",
                _ => "default",
            };
            let modes = [
                (
                    "default",
                    VecIcon::Lock,
                    "请求审查",
                    "在沙箱中运行命令；执行敏感操作前先询问。",
                    false,
                ),
                (
                    "auto",
                    VecIcon::Shield,
                    "自动",
                    "自动决定是否运行命令。",
                    false,
                ),
                (
                    "unrestricted",
                    VecIcon::ShieldAlert,
                    "极速",
                    "无限制运行所有命令。",
                    true,
                ),
            ];
            let resp = Area::new(area_id)
                .order(Order::Foreground)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    menu_frame(pc.pal, 6, 6).show(ui, |ui| {
                        ui.set_width(width - 12.0);
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.horizontal(|ui| {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("本地权限")
                                    .size(10.5)
                                    .color(pc.pal.text_muted),
                            );
                        });
                        ui.add_space(1.0);
                        for (id, ic, title, desc, is_fast) in modes {
                            let act = cur_norm == id;
                            let fg_icon = if is_fast {
                                fast_col
                            } else if act {
                                pc.pal.text_emphasis
                            } else {
                                pc.pal.text_secondary
                            };
                            let fg_title = if is_fast {
                                fast_col
                            } else if act {
                                pc.pal.text_emphasis
                            } else {
                                pc.pal.text
                            };
                            let r = menu_row_button(ui, 38.0, act, pc.pal, |ui| {
                                let (ir, _) =
                                    ui.allocate_exact_size(Vec2::splat(14.5), Sense::hover());
                                paint_icon(ui.painter(), ir, ic, fg_icon);
                                ui.add_space(2.0);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 5.0;
                                        ui.label(strong_text(title, 12.0, fg_title));
                                        if is_fast {
                                            egui::Frame::NONE
                                                .fill(pc.pal.surface_tertiary)
                                                .corner_radius(CornerRadius::same(8))
                                                .inner_margin(Margin::symmetric(5, 1))
                                                .show(ui, |ui| {
                                                    ui.horizontal(|ui| {
                                                        ui.spacing_mut().item_spacing.x = 2.5;
                                                        ui.label(
                                                            RichText::new("来自设置")
                                                                .size(9.4)
                                                                .color(pc.pal.text_secondary),
                                                        );
                                                        let (iir, _) = ui.allocate_exact_size(
                                                            Vec2::splat(9.5),
                                                            Sense::hover(),
                                                        );
                                                        paint_icon(
                                                            ui.painter(),
                                                            iir,
                                                            VecIcon::InfoCircle,
                                                            pc.pal.text_muted,
                                                        );
                                                    });
                                                });
                                        }
                                    });
                                    ui.label(
                                        RichText::new(desc).size(10.3).color(pc.pal.text_muted),
                                    );
                                });
                                if act {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let (cr, _) = ui
                                            .allocate_exact_size(Vec2::splat(12.5), Sense::hover());
                                        paint_icon(
                                            ui.painter(),
                                            cr,
                                            VecIcon::Check,
                                            if is_fast {
                                                fast_col
                                            } else {
                                                pc.pal.text_emphasis
                                            },
                                        );
                                    });
                                }
                            });
                            if r.clicked() {
                                actions.push(PopoverAction::SelectMode(id.to_owned()));
                                actions.push(PopoverAction::Close);
                            }
                        }
                    });
                });
            pop_rect = resp.response.rect;
        }
        PopoverKind::SlashMenu => {
            let q = pc.slash_filter.to_ascii_lowercase();
            let list: Vec<_> = pc
                .snap
                .slash_commands
                .iter()
                .filter(|c| {
                    c.name.to_ascii_lowercase().contains(&q)
                        || c.description.to_ascii_lowercase().contains(&q)
                })
                .take(40)
                .collect();
            if list.is_empty() {
                return vec![];
            }
            if *pc.slash_idx >= list.len() {
                *pc.slash_idx = 0;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
                *pc.slash_idx = (*pc.slash_idx + 1) % list.len();
            }
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
                *pc.slash_idx = (*pc.slash_idx + list.len() - 1) % list.len();
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Tab)) {
                actions.push(PopoverAction::InsertText(format!(
                    "/{} ",
                    list[*pc.slash_idx].name
                )));
                actions.push(PopoverAction::Close);
                return actions;
            }
            let width = pc.composer_rect.width().max(320.0);
            let h = (list.len() as f32 * 30.0 + 10.0).min(296.0);
            let pos = Pos2::new(
                pc.composer_rect.left(),
                (pc.composer_rect.top() - h - 8.0).max(10.0),
            );
            let resp = Area::new(area_id)
                .order(Order::Foreground)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    menu_frame(pc.pal, 5, 5).show(ui, |ui| {
                        ui.set_width(width - 10.0);
                        ScrollArea::vertical().max_height(286.0).show(ui, |ui| {
                            for (i, c) in list.iter().enumerate() {
                                let focused = i == *pc.slash_idx;
                                let (brand, logo_path, source) =
                                    resolve_slash_icon(&c.name, pc.skill_icons, pc.mcp_icons);
                                let r = menu_row_button(ui, 29.0, focused, pc.pal, |ui| {
                                    if focused {
                                        let bg = ui.max_rect().expand2(Vec2::new(8.0, 0.0));
                                        ui.painter().rect_filled(
                                            bg,
                                            CornerRadius::same(7),
                                            pc.pal.hover,
                                        );
                                    }
                                    if !source.is_empty() {
                                        let left_budget = (ui.available_width() - 64.0).max(120.0);
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(source)
                                                        .size(11.2)
                                                        .color(pc.pal.text_muted),
                                                );
                                                ui.with_layout(
                                                    Layout::left_to_right(Align::Center),
                                                    |ui| {
                                                        ui.set_max_width(left_budget);
                                                        if let Some(b) = brand {
                                                            pc.icons.draw_brand(ui, b, 15.5, dark);
                                                        } else {
                                                            pc.icons.draw_plugin_or_fallback(
                                                                ui,
                                                                logo_path,
                                                                15.5,
                                                                slash_fallback_icon(&c.name),
                                                                pc.pal.text_muted,
                                                            );
                                                        }
                                                        ui.label(
                                                            RichText::new(&c.name)
                                                                .size(12.5)
                                                                .strong()
                                                                .color(pc.pal.text_emphasis),
                                                        );
                                                        let desc =
                                                            slash_desc_zh(&c.name, &c.description);
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(desc)
                                                                    .size(11.8)
                                                                    .color(pc.pal.text_muted),
                                                            )
                                                            .truncate(),
                                                        );
                                                    },
                                                );
                                            },
                                        );
                                    } else {
                                        if let Some(b) = brand {
                                            pc.icons.draw_brand(ui, b, 15.5, dark);
                                        } else {
                                            pc.icons.draw_plugin_or_fallback(
                                                ui,
                                                logo_path,
                                                15.5,
                                                slash_fallback_icon(&c.name),
                                                pc.pal.text_muted,
                                            );
                                        }
                                        ui.label(
                                            RichText::new(&c.name)
                                                .size(12.5)
                                                .strong()
                                                .color(pc.pal.text_emphasis),
                                        );
                                        let desc = slash_desc_zh(&c.name, &c.description);
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(desc)
                                                    .size(11.8)
                                                    .color(pc.pal.text_muted),
                                            )
                                            .truncate(),
                                        );
                                    }
                                });
                                if r.clicked() {
                                    actions
                                        .push(PopoverAction::InsertText(format!("/{} ", c.name)));
                                    actions.push(PopoverAction::Close);
                                }
                            }
                        });
                    });
                });
            pop_rect = resp.response.rect;
        }
        PopoverKind::SessionMenu(sid) => {
            let is_pin = pc.snap.pinned_sessions.iter().any(|s| s.session_id == *sid);
            let is_arch = pc
                .snap
                .archived_sessions
                .iter()
                .any(|s| s.session_id == *sid);
            let width = 180.0;
            let pos = popover_pos(pc.anchor, width, 130.0, true, false, screen);
            let resp = Area::new(area_id)
                .order(Order::Foreground)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    menu_frame(pc.pal, 5, 5).show(ui, |ui| {
                        ui.set_width(width - 10.0);
                        for (ic, lbl, col, act) in [
                            (
                                VecIcon::Pin,
                                if is_pin { "取消置顶" } else { "置顶" },
                                pc.pal.text,
                                PopoverAction::PinSession(sid.clone()),
                            ),
                            (
                                VecIcon::Archive,
                                if is_arch { "取消归档" } else { "归档" },
                                pc.pal.text,
                                PopoverAction::ArchiveSession(sid.clone()),
                            ),
                            (
                                VecIcon::Copy,
                                "复制会话 ID",
                                pc.pal.text,
                                PopoverAction::CopyText(sid.clone(), "已复制会话 ID".to_owned()),
                            ),
                            (
                                VecIcon::Trash,
                                "删除",
                                pc.pal.del,
                                PopoverAction::DeleteSession(sid.clone()),
                            ),
                        ] {
                            let r = menu_row_button(ui, 28.0, false, pc.pal, |ui| {
                                let (ir, _) =
                                    ui.allocate_exact_size(Vec2::splat(13.5), Sense::hover());
                                paint_icon(ui.painter(), ir, ic, col);
                                ui.label(RichText::new(lbl).size(12.4).color(col));
                            });
                            if r.clicked() {
                                actions.push(act);
                                actions.push(PopoverAction::Close);
                            }
                        }
                    });
                });
            pop_rect = resp.response.rect;
        }
        PopoverKind::HeaderMenu => {
            let sid = pc.snap.session_id.clone();
            let width = 188.0;
            let pos = popover_pos(pc.anchor, width, 120.0, false, false, screen);
            let resp = Area::new(area_id)
                .order(Order::Foreground)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    menu_frame(pc.pal, 5, 5).show(ui, |ui| {
                        ui.set_width(width - 10.0);
                        for (ic, lbl, act) in [
                            (
                                VecIcon::Share,
                                "导出为 Markdown",
                                PopoverAction::ExportMarkdown,
                            ),
                            (
                                VecIcon::Pin,
                                "置顶 / 取消置顶",
                                PopoverAction::PinSession(sid.clone()),
                            ),
                            (
                                VecIcon::Archive,
                                "归档 / 取消归档",
                                PopoverAction::ArchiveSession(sid),
                            ),
                        ] {
                            let r = menu_row_button(ui, 28.0, false, pc.pal, |ui| {
                                let (ir, _) =
                                    ui.allocate_exact_size(Vec2::splat(13.5), Sense::hover());
                                paint_icon(ui.painter(), ir, ic, pc.pal.text_muted);
                                ui.label(RichText::new(lbl).size(12.4).color(pc.pal.text));
                            });
                            if r.clicked() {
                                actions.push(act);
                                actions.push(PopoverAction::Close);
                            }
                        }
                    });
                });
            pop_rect = resp.response.rect;
        }
        PopoverKind::MoreMenu => {
            let width = 180.0;
            let pos = popover_pos(pc.anchor, width, 120.0, false, false, screen);
            let resp = Area::new(area_id)
                .order(Order::Foreground)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    menu_frame(pc.pal, 5, 5).show(ui, |ui| {
                        ui.set_width(width - 10.0);
                        for (ic, lbl, act) in [
                            (VecIcon::Library, "技能与资产", PopoverAction::OpenSkills),
                            (VecIcon::Review, "代码审查", PopoverAction::OpenReview),
                            (VecIcon::Plugins, "插件", PopoverAction::OpenPlugins),
                            (VecIcon::Gear, "设置…", PopoverAction::OpenSettings),
                        ] {
                            let r = menu_row_button(ui, 28.0, false, pc.pal, |ui| {
                                let (ir, _) =
                                    ui.allocate_exact_size(Vec2::splat(13.5), Sense::hover());
                                paint_icon(ui.painter(), ir, ic, pc.pal.text_muted);
                                ui.label(RichText::new(lbl).size(12.4).color(pc.pal.text));
                            });
                            if r.clicked() {
                                actions.push(act);
                                actions.push(PopoverAction::Close);
                            }
                        }
                    });
                });
            pop_rect = resp.response.rect;
        }
        PopoverKind::OverviewMenu => {
            let width = 262.0;
            let pos = popover_pos(pc.anchor, width, 260.0, true, false, screen);
            let mut pl_row_rect = Rect::NOTHING;
            let resp = Area::new(area_id)
                .order(Order::Foreground)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    egui::Frame::NONE
                        .fill(pc.pal.menu_bg)
                        .stroke(Stroke::new(1.0, pc.pal.menu_border))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::symmetric(6, 6))
                        .shadow(Shadow {
                            offset: [0, 10],
                            blur: 28,
                            spread: 0,
                            color: pc.pal.shadow_color,
                        })
                        .show(ui, |ui| {
                            ui.set_width(width - 12.0);
                            // Top header: 概览 + ⋮
                            ui.horizontal(|ui| {
                                ui.add_space(6.0);
                                ui.label(RichText::new("概览").size(11.8).color(pc.pal.text_muted));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let (mr, mresp) =
                                        ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                                    if mresp.hovered() || *pc.overview_more_open {
                                        ui.painter().rect_filled(
                                            mr,
                                            CornerRadius::same(6),
                                            pc.pal.hover,
                                        );
                                    }
                                    paint_icon(
                                        ui.painter(),
                                        Rect::from_center_size(mr.center(), Vec2::splat(13.0)),
                                        VecIcon::MoreVert,
                                        pc.pal.text_muted,
                                    );
                                    if mresp.clicked() {
                                        *pc.overview_more_open = !*pc.overview_more_open;
                                    }
                                });
                            });
                            if *pc.overview_more_open {
                                ui.add_space(2.0);
                                for (lbl, act) in [
                                    ("打开右侧工作台", PopoverAction::OpenInspectorBgTasks),
                                    ("管理全部插件…", PopoverAction::OpenPlugins),
                                ] {
                                    let r = menu_row_button(ui, 26.0, false, pc.pal, |ui| {
                                        ui.label(
                                            RichText::new(lbl)
                                                .size(11.8)
                                                .color(pc.pal.text_secondary),
                                        );
                                    });
                                    if r.clicked() {
                                        *pc.overview_more_open = false;
                                        actions.push(act);
                                        actions.push(PopoverAction::Close);
                                    }
                                }
                                ui.add_space(2.0);
                                let sep_y = ui.cursor().top();
                                ui.painter().hline(
                                    ui.max_rect().left()..=ui.max_rect().right(),
                                    sep_y,
                                    Stroke::new(0.6, pc.pal.border),
                                );
                                ui.add_space(3.0);
                            } else {
                                ui.add_space(2.0);
                            }

                            for (ic, lbl, act) in [
                                (
                                    VecIcon::PlusMinusSq,
                                    "审查",
                                    PopoverAction::OpenInspectorReview,
                                ),
                                (VecIcon::PlanBox, "文件", PopoverAction::OpenInspectorFiles),
                                (
                                    VecIcon::Terminal,
                                    "终端",
                                    PopoverAction::OpenInspectorTerminal,
                                ),
                                (
                                    VecIcon::Globe,
                                    "浏览器",
                                    PopoverAction::OpenInspectorBrowser,
                                ),
                            ] {
                                let r = menu_row_button(ui, 34.0, false, pc.pal, |ui| {
                                    let (ir, _) =
                                        ui.allocate_exact_size(Vec2::splat(15.0), Sense::hover());
                                    paint_icon(ui.painter(), ir, ic, pc.pal.text_secondary);
                                    ui.add_space(2.0);
                                    ui.label(
                                        RichText::new(lbl).size(13.0).color(pc.pal.text_emphasis),
                                    );
                                });
                                if r.clicked() {
                                    *pc.overview_sub_open = false;
                                    actions.push(act);
                                    actions.push(PopoverAction::Close);
                                }
                            }

                            // Cascading 插件 › row (hover opens left submenu matching Antigravity Desktop)
                            let pl_r =
                                menu_row_button(ui, 34.0, *pc.overview_sub_open, pc.pal, |ui| {
                                    let (ir, _) =
                                        ui.allocate_exact_size(Vec2::splat(15.0), Sense::hover());
                                    paint_icon(
                                        ui.painter(),
                                        ir,
                                        VecIcon::Plugins,
                                        pc.pal.text_secondary,
                                    );
                                    ui.add_space(2.0);
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let (cr, _) = ui
                                            .allocate_exact_size(Vec2::splat(11.5), Sense::hover());
                                        paint_icon(
                                            ui.painter(),
                                            cr,
                                            VecIcon::ChevronRight,
                                            pc.pal.text_muted,
                                        );
                                        ui.with_layout(
                                            Layout::left_to_right(Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new("插件")
                                                        .size(13.0)
                                                        .color(pc.pal.text_emphasis),
                                                );
                                            },
                                        );
                                    });
                                });
                            pl_row_rect = pl_r.rect;
                            if *pc.overview_sub_open {
                                ui.painter().rect_filled(
                                    pl_r.rect,
                                    CornerRadius::same(7),
                                    pc.pal.hover,
                                );
                                // Redraw row contents crisp above hover fill
                                let mut rc = ui.new_child(
                                    egui::UiBuilder::new()
                                        .max_rect(pl_r.rect.shrink2(Vec2::new(8.0, 0.0)))
                                        .layout(Layout::left_to_right(Align::Center)),
                                );
                                rc.spacing_mut().item_spacing.x = 7.0;
                                let (ir, _) =
                                    rc.allocate_exact_size(Vec2::splat(15.0), Sense::hover());
                                paint_icon(
                                    rc.painter(),
                                    ir,
                                    VecIcon::Plugins,
                                    pc.pal.text_emphasis,
                                );
                                rc.add_space(2.0);
                                rc.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let (cr, _) =
                                        ui.allocate_exact_size(Vec2::splat(11.5), Sense::hover());
                                    paint_icon(
                                        ui.painter(),
                                        cr,
                                        VecIcon::ChevronRight,
                                        pc.pal.text_secondary,
                                    );
                                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                        ui.label(
                                            RichText::new("插件")
                                                .size(13.0)
                                                .color(pc.pal.text_emphasis),
                                        );
                                    });
                                });
                            }
                            if pl_r.clicked() {
                                *pc.overview_sub_open = false;
                                actions.push(PopoverAction::OpenPlugins);
                                actions.push(PopoverAction::Close);
                            }

                            // Divider + 后台任务 N pill footer
                            ui.add_space(4.0);
                            let sep_y = ui.cursor().top();
                            ui.painter().hline(
                                ui.max_rect().left() - 6.0..=ui.max_rect().right() + 6.0,
                                sep_y,
                                Stroke::new(0.7, pc.pal.border),
                            );
                            ui.add_space(5.0);
                            let bt_r = menu_row_button(ui, 30.0, false, pc.pal, |ui| {
                                ui.label(
                                    RichText::new("后台任务")
                                        .size(12.2)
                                        .color(pc.pal.text_secondary),
                                );
                                egui::Frame::NONE
                                    .fill(pc.pal.surface_tertiary)
                                    .corner_radius(CornerRadius::same(10))
                                    .inner_margin(Margin::symmetric(7, 1))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(format!("{}", pc.bg_tasks.len()))
                                                .size(11.0)
                                                .color(pc.pal.text_secondary),
                                        );
                                    });
                            });
                            if bt_r.clicked() {
                                *pc.overview_sub_open = false;
                                actions.push(PopoverAction::OpenInspectorBgTasks);
                                actions.push(PopoverAction::Close);
                            }
                        });
                });
            pop_rect = resp.response.rect;

            let ptr = ctx.input(|i| i.pointer.hover_pos());
            let sub_rect_key = Id::unique("overview-plugin-sub-rect");
            let prev_sub = ctx
                .data(|d| d.get_temp::<Rect>(sub_rect_key))
                .unwrap_or(Rect::NOTHING);
            let keep_sub = ptr.is_some_and(|p| {
                pl_row_rect.expand2(Vec2::new(8.0, 2.0)).contains(p)
                    || (*pc.overview_sub_open && prev_sub.expand2(Vec2::new(10.0, 4.0)).contains(p))
            });
            *pc.overview_sub_open = keep_sub;
            if *pc.overview_sub_open && pl_row_rect.is_positive() {
                let (picked, sub_r) = render_plugin_panel_submenu(
                    ctx,
                    Id::unique("overview-plugin-submenu"),
                    pl_row_rect,
                    pc.plugin_panels,
                    pc.icons,
                    pc.pal,
                );
                extra_rect = sub_r;
                ctx.data_mut(|d| d.insert_temp(sub_rect_key, sub_r));
                if let Some(pid) = picked {
                    *pc.overview_sub_open = false;
                    actions.push(PopoverAction::OpenPluginPanel(pid));
                    actions.push(PopoverAction::Close);
                }
            }
        }
        PopoverKind::Notifications => {
            let width = 300.0;
            let pos = popover_pos(pc.anchor, width, 300.0, false, false, screen);
            let resp = Area::new(area_id)
                .order(Order::Foreground)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    menu_frame(pc.pal, 8, 8).show(ui, |ui| {
                        ui.set_width(width - 16.0);
                        ui.horizontal(|ui| {
                            ui.label(strong_text("通知与动态", 12.6, pc.pal.text_emphasis));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("全部已读")
                                                .size(11.0)
                                                .color(pc.pal.accent),
                                        )
                                        .frame(false),
                                    )
                                    .clicked()
                                {
                                    actions.push(PopoverAction::MarkNotificationsRead);
                                }
                            });
                        });
                        ui.add_space(4.0);
                        ScrollArea::vertical()
                            .id_salt("notifs-scroll")
                            .max_height(280.0)
                            .show(ui, |ui| {
                                if pc.recent_toasts.is_empty()
                                    && pc.hook_events.is_empty()
                                    && pc.bg_tasks.is_empty()
                                {
                                    ui.add_space(8.0);
                                    ui.label(
                                        RichText::new("暂无新通知")
                                            .size(12.0)
                                            .color(pc.pal.text_muted),
                                    );
                                    ui.add_space(8.0);
                                    return;
                                }
                                if !pc.recent_toasts.is_empty() {
                                    ui.label(
                                        RichText::new("最近操作")
                                            .size(10.8)
                                            .color(pc.pal.text_muted),
                                    );
                                    ui.add_space(2.0);
                                    for (ts, msg) in pc.recent_toasts.iter().rev().take(6) {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(ts)
                                                    .monospace()
                                                    .size(10.4)
                                                    .color(pc.pal.text_muted),
                                            );
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(msg)
                                                        .size(11.8)
                                                        .color(pc.pal.text),
                                                )
                                                .wrap(),
                                            );
                                        });
                                    }
                                    ui.add_space(6.0);
                                }
                                if !pc.bg_tasks.is_empty() {
                                    ui.label(
                                        RichText::new(format!("后台任务（{}）", pc.bg_tasks.len()))
                                            .size(10.8)
                                            .color(pc.pal.text_muted),
                                    );
                                    ui.add_space(2.0);
                                    for task in pc.bg_tasks.iter().take(5) {
                                        let r = menu_row_button(ui, 26.0, false, pc.pal, |ui| {
                                            let (ir, _) = ui.allocate_exact_size(
                                                Vec2::splat(12.5),
                                                Sense::hover(),
                                            );
                                            paint_icon(
                                                ui.painter(),
                                                ir,
                                                VecIcon::Terminal,
                                                pc.pal.text_muted,
                                            );
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&task.title)
                                                        .size(11.6)
                                                        .color(pc.pal.text),
                                                )
                                                .truncate(),
                                            );
                                        });
                                        if r.clicked() {
                                            actions.push(PopoverAction::OpenFile(
                                                task.log_path.clone(),
                                            ));
                                            actions.push(PopoverAction::Close);
                                        }
                                    }
                                    ui.add_space(6.0);
                                }
                                if !pc.hook_events.is_empty() {
                                    ui.label(
                                        RichText::new(format!(
                                            "Hook / System 消息（{}）",
                                            pc.hook_events.len()
                                        ))
                                        .size(10.8)
                                        .color(pc.pal.text_muted),
                                    );
                                    ui.add_space(2.0);
                                    for ev in pc.hook_events.iter().rev().take(4) {
                                        ui.horizontal(|ui| {
                                            if !ev.timestamp.is_empty() {
                                                ui.label(
                                                    RichText::new(&ev.timestamp)
                                                        .monospace()
                                                        .size(10.2)
                                                        .color(pc.pal.text_muted),
                                                );
                                            }
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&ev.label)
                                                        .size(11.4)
                                                        .color(pc.pal.text_secondary),
                                                )
                                                .truncate(),
                                            );
                                        });
                                    }
                                }
                            });
                    });
                });
            pop_rect = resp.response.rect;
        }
    }

    if pop_rect.is_positive() {
        let changed = cached_h.is_none_or(|prev| (prev - pop_rect.height()).abs() > 0.5);
        ctx.data_mut(|d| d.insert_temp(h_key, pop_rect.height()));
        if changed && pc.just_opened {
            ctx.request_repaint();
        }
    }
    if !pc.just_opened
        && !matches!(pc.kind, PopoverKind::SlashMenu)
        && ctx.input(|i| i.pointer.primary_clicked())
        && let Some(pos) = ctx.input(|i| i.pointer.interact_pos())
        && !pop_rect.contains(pos)
        && !extra_rect.contains(pos)
        && !pc.anchor.contains(pos)
    {
        actions.push(PopoverAction::Close);
    }
    actions
}

fn slash_desc_zh<'a>(name: &str, fallback: &'a str) -> &'a str {
    match name {
        "btw" => "提出快速问题，而不打扰主对话。",
        "schedule" => "按周期循环计划或单次定时器执行指令。",
        "plan" => "在执行任务前进行周密规划。",
        "grill-me" => "通过交互式提问访谈，与我沟通对齐方案设计。",
        "goal" => "持续执行直到指定目标彻底完成。",
        "compact" => "压缩当前对话历史，释放上下文空间。",
        "teamwork" => "多智能体协作推进复杂项目。",
        "learn" => "总结并持久化偏好、规则或配置。",
        "boost" => "深度思考与多角度严格校验。",
        "diff" => "查看本轮或工作区代码变更。",
        "browser" => "委派浏览器子智能体操作网页。",
        "usage" | "quota" => "查看账号模型配额。",
        _ if !fallback.is_empty() => fallback,
        _ => "执行斜杠命令",
    }
}

fn render_agent_options_list(
    ui: &mut Ui,
    snap: &StateSnapshot,
    pal: &Palette,
    actions: &mut Vec<PopoverAction>,
) {
    ui.spacing_mut().item_spacing.y = 2.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        ui.label(RichText::new("智能体").size(11.6).color(pal.text_muted));
        let (ir, iresp) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
        paint_icon(ui.painter(), ir, VecIcon::InfoCircle, pal.text_muted);
        crate::icons::compact_tooltip(iresp, "仅新会话可切换智能体，对话开始后锁定");
    });
    ui.add_space(2.0);
    let mut choices: Vec<(&str, &str)> = vec![("", "主智能体")];
    for a in &snap.available_agents {
        if !a.trim().is_empty() && a != "main" {
            choices.push((a.as_str(), a.as_str()));
        }
    }
    for (id, label) in choices {
        let act = snap.current_agent == id;
        let locked = snap.agent_locked;
        let fg = if locked && !act {
            pal.text_muted
        } else {
            pal.text_emphasis
        };
        let r = menu_row_button(ui, 27.0, act, pal, |ui| {
            let (ir, _) = ui.allocate_exact_size(Vec2::splat(13.5), Sense::hover());
            paint_icon(ui.painter(), ir, VecIcon::PlanBox, pal.text_secondary);
            ui.label(RichText::new(label).size(12.4).color(fg));
            if act {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (cr, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                    paint_icon(ui.painter(), cr, VecIcon::Check, pal.text_emphasis);
                });
            }
        });
        if r.clicked() {
            if locked {
                actions.push(PopoverAction::Toast(
                    "对话开始后无法切换智能体，请新建会话切换".to_owned(),
                ));
            } else {
                actions.push(PopoverAction::SelectAgent(id.to_owned()));
            }
            actions.push(PopoverAction::Close);
        }
    }
    if snap.agent_locked {
        ui.add_space(2.0);
        ui.label(
            RichText::new("对话已开始，新建会话可切换")
                .size(10.5)
                .color(pal.text_muted),
        );
    }
}

pub fn initials(raw: &str) -> String {
    let clean = raw.split('@').next().unwrap_or(raw).trim();
    let parts: Vec<&str> = clean
        .split(|c: char| c.is_whitespace() || matches!(c, '.' | '_' | '-'))
        .filter(|s| !s.is_empty())
        .collect();
    if parts.len() >= 2 {
        let mut s = String::new();
        if let Some(c) = parts[0].chars().next() {
            s.extend(c.to_uppercase());
        }
        if let Some(c) = parts[1].chars().next() {
            s.extend(c.to_uppercase());
        }
        return s;
    }
    let out: String = clean.chars().take(2).flat_map(char::to_uppercase).collect();
    if out.is_empty() { "KU".to_owned() } else { out }
}
