//! Full Antigravity Desktop-style tabbed Right Workbench (`inspector`):
//! - Dynamic tab bar (`文件` / `图片` / `变更` / `终端` / `提问` / `插件与 Hook`) with `+` tool menu,
//!   expand/shrink width toggle, and close button
//! - Breadcrumb sub-bar + line-numbered syntax-highlighted code editor/viewer (`.rs/.py/.js/.ts/.json/.toml/.md/...`)
//! - Native image viewer with zoom (`适应` / `100%`) and resolution readout
//! - Markdown source / rendered preview toggle
//! - Clickable file browser with search filter, colored file icons, and human sizes
//! - Git Changes / Diff view + interactive Terminal + Side Ask + Plugins/Hooks manager

use std::collections::BTreeMap;
use std::path::Path;

use egui::{
    Align, Color32, CornerRadius, FontId, Layout, Margin, Pos2, Rect, RichText, ScrollArea, Sense,
    Stroke, TextureHandle, Ui, Vec2,
};

use crate::highlight::{detect_lang, highlight_line};
use crate::hooks::HookEvent;
use crate::icons::{IconStore, VecIcon, icon_button, paint_icon};
use crate::local_data::{CommandResult, DirEntryItem, FilePreview, GitReviewReport, PluginItem};
use crate::markdown::render_markdown;
use crate::sidecar_host::SidecarState;
use crate::theme::{Palette, strong_text};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BgTaskItem {
    pub id: String,
    pub title: String,
    pub log_path: String,
    pub mtime_secs: u64,
}

/// Claw Code does not write Antigravity background task logs under `~/.gemini/antigravity/brain/`.
#[must_use]
pub fn load_session_bg_tasks(_session_id: &str) -> Vec<BgTaskItem> {
    Vec::new()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginPanelEntry {
    pub plugin_id: String,
    pub display_name: String,
    pub description: String,
    pub logo_path: Option<String>,
    pub plugin_dir: String,
    pub sidecar_dir: Option<String>,
    pub sidecar_html: Option<String>,
    pub enabled: bool,
}

#[expect(dead_code, reason = "plugin sidecar panels disabled for claw-code")]
fn find_plugin_logo(dir: &Path, dark: bool) -> Option<String> {
    let dark_cand = dir.join("assets/helm-a-dark.svg");
    let light_cand = dir.join("assets/helm-a-light.svg");
    if dark && dark_cand.is_file() {
        return Some(dark_cand.to_string_lossy().into_owned());
    }
    if !dark && light_cand.is_file() {
        return Some(light_cand.to_string_lossy().into_owned());
    }
    if let Ok(raw) = std::fs::read_to_string(dir.join("plugin.json"))
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw)
        && let Some(rel) = v.get("logo").and_then(serde_json::Value::as_str)
    {
        let p = dir.join(rel);
        if p.is_file() && !rel.contains("..") {
            return Some(p.to_string_lossy().into_owned());
        }
    }
    for rel in [
        "assets/logo.svg",
        "assets/logo.png",
        "assets/icon.png",
        "logo.svg",
        "icon.png",
    ] {
        let p = dir.join(rel);
        if p.is_file() {
            return Some(p.to_string_lossy().into_owned());
        }
    }
    None
}

/// Claw Code does not host Antigravity Node sidecar WebView panels.
#[must_use]
pub fn load_plugin_panel_entries(_installed: &[PluginItem], _dark: bool) -> Vec<PluginPanelEntry> {
    Vec::new()
}

/// Renders the cascading `插件 ›` submenu floating to the LEFT of `anchor` (matching Antigravity Desktop).
/// Returns `(clicked_plugin_id, submenu_rect)`.
pub fn render_plugin_panel_submenu(
    ctx: &egui::Context,
    area_id: egui::Id,
    anchor: Rect,
    entries: &[PluginPanelEntry],
    icons: &mut IconStore,
    pal: &Palette,
) -> (Option<String>, Rect) {
    let width = 204.0;
    let est_h = (entries.len().max(1) as f32) * 32.0 + 12.0;
    let screen = ctx.content_rect();
    let x = if anchor.left() - width - 6.0 >= 8.0 {
        anchor.left() - width - 6.0
    } else {
        (anchor.right() + 6.0).min((screen.right() - width - 8.0).max(8.0))
    };
    let y = (anchor.top() - 6.0).clamp(10.0, (screen.bottom() - est_h - 10.0).max(10.0));
    let mut clicked = None;
    let area_resp = egui::Area::new(area_id)
        .order(egui::Order::Tooltip)
        .fixed_pos(Pos2::new(x, y))
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(pal.menu_bg)
                .stroke(Stroke::new(1.0, pal.menu_border))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::symmetric(5, 5))
                .shadow(egui::Shadow {
                    offset: [0, 10],
                    blur: 28,
                    spread: 0,
                    color: pal.shadow_color,
                })
                .show(ui, |ui| {
                    ui.set_width(width - 10.0);
                    if entries.is_empty() {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("暂无已启用面板插件")
                                    .size(12.0)
                                    .color(pal.text_muted),
                            );
                        });
                        ui.add_space(4.0);
                    } else {
                        for entry in entries {
                            let w = ui.available_width();
                            let (rr, resp) =
                                ui.allocate_exact_size(Vec2::new(w, 32.0), Sense::click());
                            if resp.hovered() {
                                ui.painter()
                                    .rect_filled(rr, CornerRadius::same(7), pal.hover);
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            let mut rc = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(rr.shrink2(Vec2::new(9.0, 0.0)))
                                    .layout(Layout::left_to_right(Align::Center)),
                            );
                            rc.spacing_mut().item_spacing.x = 10.0;
                            let (ir, _) = rc.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                            if let Some(lp) = entry.logo_path.as_deref()
                                && let Some(tex) = icons.plugin_file(rc.ctx(), lp)
                            {
                                rc.painter().image(
                                    tex.id(),
                                    ir,
                                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                    Color32::WHITE,
                                );
                            } else {
                                paint_icon(rc.painter(), ir, VecIcon::Plugins, pal.text_secondary);
                            }
                            rc.add(
                                egui::Label::new(
                                    RichText::new(&entry.display_name)
                                        .size(12.8)
                                        .color(pal.text_emphasis),
                                )
                                .truncate(),
                            );
                            if resp.clicked() {
                                clicked = Some(entry.plugin_id.clone());
                            }
                        }
                    }
                });
        });
    (clicked, area_resp.response.rect)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InspectorTabKind {
    NewTab,
    File(String),
    Image(String),
    FilesBrowser,
    Changes,
    Terminal,
    Ask,
    Hooks,
    PluginPanel(String),
}

#[derive(Debug, Clone)]
pub struct InspectorTabEntry {
    pub kind: InspectorTabKind,
    pub label: String,
    pub wrap: bool,
    pub md_rendered: bool,
    pub img_actual_size: bool,
}

impl InspectorTabEntry {
    #[must_use]
    pub fn file(path: String) -> Self {
        let label = file_basename(&path);
        Self {
            kind: InspectorTabKind::File(path),
            label,
            wrap: true,
            md_rendered: false,
            img_actual_size: false,
        }
    }

    #[must_use]
    pub fn image(path: String) -> Self {
        let label = file_basename(&path);
        Self {
            kind: InspectorTabKind::Image(path),
            label,
            wrap: false,
            md_rendered: false,
            img_actual_size: false,
        }
    }

    #[must_use]
    pub fn tool(kind: InspectorTabKind) -> Self {
        let label = match &kind {
            InspectorTabKind::NewTab => "新标签".to_owned(),
            InspectorTabKind::FilesBrowser => "文件".to_owned(),
            InspectorTabKind::Changes => "变更".to_owned(),
            InspectorTabKind::Terminal => "终端".to_owned(),
            InspectorTabKind::Ask => "提问".to_owned(),
            InspectorTabKind::Hooks => "Hook".to_owned(),
            InspectorTabKind::PluginPanel(id) => id.clone(),
            InspectorTabKind::File(p) | InspectorTabKind::Image(p) => file_basename(p),
        };
        Self {
            kind,
            label,
            wrap: true,
            md_rendered: false,
            img_actual_size: false,
        }
    }
}

pub enum InspectorAction {
    OpenFile(String),
    ReloadFile(String),
    OpenDir(String),
    RevealFile(String),
    OpenExternal(String),
    CopyText(String),
    RefreshReview,
    RunTerminal(String),
    ClearTerminal,
    SideAsk(String),
    TogglePlugin { name: String, enabled: bool },
    RefreshPlugins,
    OpenPluginsPage,
    OpenPluginPanel(String),
    StartSidecar(String),
    ReloadSidecar(String),
    OpenSidecarBrowser(String),
    RefreshBgTasks,
    ToggleWide,
    ClosePanel,
    OpenUrl(String),
    Toast(String),
}

pub struct InspectorState {
    pub tabs: Vec<InspectorTabEntry>,
    pub active: usize,
    pub wide: bool,
    pub add_menu_open: bool,
    pub new_tab_query: String,
    pub focus_new_tab_search: bool,
    pub bg_tasks: Vec<BgTaskItem>,
    pub bg_tasks_expanded: bool,
    pub file_cache: BTreeMap<String, FilePreview>,
    pub image_cache: BTreeMap<String, (String, TextureHandle, [usize; 2])>,
    pub current_dir: String,
    pub dir_entries: Vec<DirEntryItem>,
    pub dir_filter: String,
    pub review: Option<GitReviewReport>,
    pub term_cmd: String,
    pub term_out: Option<CommandResult>,
    pub ask_q: String,
    pub ask_a: String,
    pub plugins: Vec<PluginItem>,
    pub plugin_panels: Vec<PluginPanelEntry>,
    pub active_sidecar_rect: Option<(String, Rect)>,
    pub plugin_submenu_open: bool,
    pub hook_events: Vec<HookEvent>,
}

impl InspectorState {
    #[must_use]
    pub fn new(initial_dir: String) -> Self {
        Self {
            tabs: vec![InspectorTabEntry::tool(InspectorTabKind::NewTab)],
            active: 0,
            wide: false,
            add_menu_open: false,
            new_tab_query: String::new(),
            focus_new_tab_search: false,
            bg_tasks: Vec::new(),
            bg_tasks_expanded: false,
            file_cache: BTreeMap::new(),
            image_cache: BTreeMap::new(),
            current_dir: initial_dir,
            dir_entries: Vec::new(),
            dir_filter: String::new(),
            review: None,
            term_cmd: String::new(),
            term_out: None,
            ask_q: String::new(),
            ask_a: String::new(),
            plugins: Vec::new(),
            plugin_panels: Vec::new(),
            active_sidecar_rect: None,
            plugin_submenu_open: false,
            hook_events: Vec::new(),
        }
    }

    pub fn open_or_focus(&mut self, kind: InspectorTabKind) {
        if let Some(pos) = self.tabs.iter().position(|t| t.kind == kind) {
            self.active = pos;
            return;
        }
        let entry = match &kind {
            InspectorTabKind::File(p) => InspectorTabEntry::file(p.clone()),
            InspectorTabKind::Image(p) => InspectorTabEntry::image(p.clone()),
            other => InspectorTabEntry::tool(other.clone()),
        };
        self.tabs.push(entry);
        self.active = self.tabs.len() - 1;
    }

    pub fn close_tab(&mut self, idx: usize) {
        if idx >= self.tabs.len() {
            return;
        }
        let removed = self.tabs.remove(idx);
        match removed.kind {
            InspectorTabKind::File(p) => {
                self.file_cache.remove(&p);
            }
            InspectorTabKind::Image(p) => {
                self.image_cache.remove(&p);
            }
            _ => {}
        }
        if self.tabs.is_empty() {
            self.tabs
                .push(InspectorTabEntry::tool(InspectorTabKind::NewTab));
            self.active = 0;
        } else if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        }
    }
}

fn file_basename(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(path)
        .to_owned()
}

fn tab_icon_style(kind: &InspectorTabKind, dark: bool) -> (VecIcon, Color32) {
    match kind {
        InspectorTabKind::NewTab => (
            VecIcon::Plus,
            if dark {
                Color32::from_rgb(0xA1, 0xA1, 0xAA)
            } else {
                Color32::from_rgb(0x71, 0x71, 0x7A)
            },
        ),
        InspectorTabKind::File(_) | InspectorTabKind::Image(_) => {
            (VecIcon::PlanBox, Color32::from_rgb(0x9C, 0xA3, 0xAF))
        }
        InspectorTabKind::FilesBrowser => (
            VecIcon::Folder,
            if dark {
                Color32::from_rgb(0xD4, 0xD4, 0xD8)
            } else {
                Color32::from_rgb(0x52, 0x52, 0x5B)
            },
        ),
        InspectorTabKind::Changes => (VecIcon::Review, Color32::from_rgb(0x22, 0xC5, 0x5E)),
        InspectorTabKind::Terminal => (
            VecIcon::Terminal,
            if dark {
                Color32::from_rgb(0xD4, 0xD4, 0xD8)
            } else {
                Color32::from_rgb(0x52, 0x52, 0x5B)
            },
        ),
        InspectorTabKind::Ask => (VecIcon::ChatDots, Color32::from_rgb(0x60, 0xA5, 0xFA)),
        InspectorTabKind::Hooks => (VecIcon::Plugins, Color32::from_rgb(0xA7, 0x8B, 0xFA)),
        InspectorTabKind::PluginPanel(_) => (VecIcon::Plugins, Color32::from_rgb(0x60, 0xA5, 0xFA)),
    }
}

fn format_bytes(n: u64) -> String {
    if n >= 1024 * 1024 {
        format!("{:.1}M", n as f64 / (1024.0 * 1024.0))
    } else if n >= 1024 {
        format!("{:.1}K", n as f64 / 1024.0)
    } else {
        format!("{n}B")
    }
}

pub fn render_inspector(
    ui: &mut Ui,
    st: &mut InspectorState,
    sidecar_state: Option<&SidecarState>,
    icons: &mut IconStore,
    pal: &Palette,
    actions: &mut Vec<InspectorAction>,
) {
    let dark = pal.is_dark();
    st.active_sidecar_rect = None;

    let only_new_tab = st.tabs.len() == 1 && matches!(st.tabs[0].kind, InspectorTabKind::NewTab);

    // Top 38px Tab Strip matching main window header height (minimal borderless on NewTab start screen)
    let bar_h = 38.0;
    let (bar_rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), bar_h), Sense::hover());
    if !only_new_tab {
        ui.painter().hline(
            bar_rect.left()..=bar_rect.right(),
            bar_rect.bottom(),
            Stroke::new(0.5, pal.sidebar_divider),
        );
    }
    let mut bar_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(bar_rect.shrink2(Vec2::new(6.0, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    bar_ui.spacing_mut().item_spacing.x = 3.0;

    // Right utility controls reserved first (`+` when tabs open, expand/shrink, close)
    let mut to_close: Option<usize> = None;
    let mut to_select: Option<usize> = None;
    bar_ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if icon_button(
            ui,
            VecIcon::PanelRight,
            24.0,
            pal.text_muted,
            pal.hover,
            "关闭侧边栏",
        )
        .clicked()
        {
            actions.push(InspectorAction::ClosePanel);
        }
        if icon_button(
            ui,
            if st.wide {
                VecIcon::Shrink
            } else {
                VecIcon::Expand
            },
            24.0,
            pal.text_muted,
            pal.hover,
            if st.wide {
                "还原宽度"
            } else {
                "加宽侧边栏"
            },
        )
        .clicked()
        {
            actions.push(InspectorAction::ToggleWide);
        }
        if !only_new_tab
            && icon_button(
                ui,
                VecIcon::Plus,
                24.0,
                pal.text_muted,
                pal.hover,
                "新建标签页",
            )
            .clicked()
        {
            st.open_or_focus(InspectorTabKind::NewTab);
        }
        if let Some(InspectorTabKind::PluginPanel(pid)) =
            st.tabs.get(st.active).map(|t| t.kind.clone())
        {
            if icon_button(
                ui,
                VecIcon::Globe,
                22.0,
                pal.text_muted,
                pal.hover,
                "在系统浏览器打开",
            )
            .clicked()
            {
                actions.push(InspectorAction::OpenSidecarBrowser(pid.clone()));
            }
            if icon_button(
                ui,
                VecIcon::Refresh,
                22.0,
                pal.text_muted,
                pal.hover,
                "重新加载插件界面",
            )
            .clicked()
            {
                actions.push(InspectorAction::ReloadSidecar(pid));
            }
        }

        if only_new_tab {
            return;
        }

        // Scrollable tabs area on remaining width
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            let max_tabs_w = ui.available_width().max(40.0);
            ScrollArea::horizontal()
                .id_salt("insp-tabs-scroll")
                .max_width(max_tabs_w)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let tab_count = st.tabs.len().max(1);
                    let avail_tabs_w =
                        (max_tabs_w - (tab_count.saturating_sub(1) as f32) * 2.0 - 2.0).max(60.0);
                    let nat_widths: Vec<f32> = st
                        .tabs
                        .iter()
                        .enumerate()
                        .map(|(i, t)| {
                            let show_x = tab_count > 1 || i == st.active;
                            let res_r = if show_x { 21.0 } else { 8.0 };
                            let g = ui.painter().layout_no_wrap(
                                t.label.clone(),
                                FontId::proportional(11.6),
                                pal.text_muted,
                            );
                            (21.0 + g.size().x + res_r).clamp(56.0, 168.0)
                        })
                        .collect();
                    let total_nat: f32 = nat_widths.iter().sum();
                    let shrink_cap = if total_nat > avail_tabs_w && tab_count > 1 {
                        let fixed_small: f32 =
                            nat_widths.iter().copied().filter(|&w| w <= 72.0).sum();
                        let big_count = nat_widths.iter().filter(|&&w| w > 72.0).count().max(1);
                        ((avail_tabs_w - fixed_small) / big_count as f32).clamp(64.0, 168.0)
                    } else {
                        168.0
                    };
                    for (idx, tab) in st.tabs.iter().enumerate() {
                        let active = idx == st.active;
                        let (ic, ic_col) = tab_icon_style(&tab.kind, dark);
                        let show_close = st.tabs.len() > 1 || active;
                        let reserve_right = if show_close { 21.0 } else { 8.0 };
                        let tw = nat_widths[idx].min(if nat_widths[idx] <= 72.0 {
                            72.0
                        } else {
                            shrink_cap
                        });
                        let max_lbl_w = (tw - 21.0 - reserve_right).max(16.0);
                        let text_fg = if active {
                            pal.text_emphasis
                        } else {
                            pal.text_secondary
                        };
                        let mut lbl_job = egui::text::LayoutJob::simple_singleline(
                            tab.label.clone(),
                            FontId::proportional(11.6),
                            if active {
                                pal.text_emphasis
                            } else {
                                pal.text_muted
                            },
                        );
                        lbl_job.wrap = egui::text::TextWrapping {
                            max_width: max_lbl_w,
                            max_rows: 1,
                            break_anywhere: true,
                            overflow_character: Some('…'),
                        };
                        let lbl_g = ui.painter().layout_job(lbl_job);
                        let (tr, resp) =
                            ui.allocate_exact_size(Vec2::new(tw, 26.0), Sense::click());
                        if active || resp.hovered() {
                            ui.painter().rect_filled(
                                tr,
                                CornerRadius::same(7),
                                if active {
                                    pal.sidebar_active
                                } else {
                                    pal.hover
                                },
                            );
                        }
                        let ir = Rect::from_center_size(
                            Pos2::new(tr.left() + 11.0, tr.center().y),
                            Vec2::splat(13.5),
                        );
                        match &tab.kind {
                            InspectorTabKind::File(p) | InspectorTabKind::Image(p) => {
                                icons.paint_file_type(ui.ctx(), ui.painter(), ir, p, dark);
                            }
                            InspectorTabKind::PluginPanel(pid) => {
                                if let Some(lp) = st
                                    .plugin_panels
                                    .iter()
                                    .find(|e| e.plugin_id == *pid)
                                    .and_then(|e| e.logo_path.as_deref())
                                    && let Some(tex) = icons.plugin_file(ui.ctx(), lp)
                                {
                                    ui.painter().image(
                                        tex.id(),
                                        ir,
                                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                        Color32::WHITE,
                                    );
                                } else {
                                    paint_icon(ui.painter(), ir, ic, ic_col);
                                }
                            }
                            _ => paint_icon(ui.painter(), ir, ic, ic_col),
                        }
                        let tx = tr.left() + 21.0;
                        let text_clip = Rect::from_min_max(
                            Pos2::new(tx, tr.top()),
                            Pos2::new(tr.right() - reserve_right + 1.0, tr.bottom()),
                        );
                        ui.painter().with_clip_rect(text_clip).galley(
                            Pos2::new(tx, tr.center().y - lbl_g.size().y * 0.5),
                            lbl_g,
                            text_fg,
                        );
                        let mut close_clicked = false;
                        if show_close && (active || resp.hovered()) {
                            let xr = Rect::from_center_size(
                                Pos2::new(tr.right() - 10.5, tr.center().y),
                                Vec2::splat(15.0),
                            );
                            let xresp =
                                ui.interact(xr, ui.scope_id().with(("tab-x", idx)), Sense::click());
                            if xresp.hovered() {
                                ui.painter()
                                    .rect_filled(xr, CornerRadius::same(4), pal.hover);
                            }
                            paint_icon(
                                ui.painter(),
                                Rect::from_center_size(xr.center(), Vec2::splat(9.5)),
                                VecIcon::XClose,
                                pal.text_muted,
                            );
                            close_clicked = xresp.clicked();
                        }
                        if close_clicked {
                            to_close = Some(idx);
                        } else if resp.clicked() {
                            to_select = Some(idx);
                        }
                    }
                });
        });
    });

    if let Some(idx) = to_close {
        st.close_tab(idx);
    } else if let Some(idx) = to_select {
        st.active = idx;
    }

    // Inline tool-tab picker strip when `+` is clicked
    if st.add_menu_open {
        egui::Frame::NONE
            .fill(pal.surface_secondary)
            .inner_margin(Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                    for (kind, lbl) in [
                        (InspectorTabKind::FilesBrowser, "文件浏览"),
                        (InspectorTabKind::Changes, "变更审查"),
                        (InspectorTabKind::Terminal, "终端"),
                        (InspectorTabKind::Ask, "侧边提问"),
                    ] {
                        if ui
                            .add(
                                egui::Button::new(RichText::new(lbl).size(11.4).color(pal.text))
                                    .fill(pal.surface)
                                    .stroke(Stroke::new(0.5, pal.border))
                                    .corner_radius(CornerRadius::same(6)),
                            )
                            .clicked()
                        {
                            let need_review = matches!(kind, InspectorTabKind::Changes);
                            let need_plugins = matches!(kind, InspectorTabKind::Hooks);
                            st.open_or_focus(kind);
                            st.add_menu_open = false;
                            if need_review {
                                actions.push(InspectorAction::RefreshReview);
                            }
                            if need_plugins {
                                actions.push(InspectorAction::RefreshPlugins);
                            }
                        }
                    }
                });
            });
    }

    if st.tabs.is_empty() {
        return;
    }
    let active_idx = st.active.min(st.tabs.len() - 1);
    let active_kind = st.tabs[active_idx].kind.clone();

    match active_kind {
        InspectorTabKind::NewTab => render_new_tab(ui, st, icons, pal, actions),
        InspectorTabKind::File(path) => {
            render_file_tab(ui, st, active_idx, &path, icons, pal, actions)
        }
        InspectorTabKind::Image(path) => {
            render_image_tab(ui, st, active_idx, &path, icons, pal, actions)
        }
        InspectorTabKind::FilesBrowser => render_files_browser(ui, st, icons, pal, actions),
        InspectorTabKind::Changes => render_changes_tab(ui, st, icons, pal, actions),
        InspectorTabKind::Terminal => render_terminal_tab(ui, st, pal, actions),
        InspectorTabKind::Ask => render_ask_tab(ui, st, icons, pal, actions),
        InspectorTabKind::Hooks => render_hooks_tab(ui, st, pal, actions),
        InspectorTabKind::PluginPanel(pid) => {
            render_plugin_panel_tab(ui, st, &pid, sidecar_state, pal, actions)
        }
    }
}

fn render_new_tab(
    ui: &mut Ui,
    st: &mut InspectorState,
    icons: &mut IconStore,
    pal: &Palette,
    actions: &mut Vec<InspectorAction>,
) {
    ScrollArea::vertical()
        .id_salt("insp-new-tab-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(Margin {
                    left: 18,
                    right: 14,
                    top: 32,
                    bottom: 18,
                })
                .show(ui, |ui| {
                    // Top "搜索或输入 URL" input with focus ring + "⋮" overflow menu
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let box_w = (ui.available_width() - 32.0).max(120.0);
                        let input_id = ui.make_persistent_id("insp-url-search");
                        let is_focused = ui.ctx().memory(|m| m.has_focus(input_id));
                        egui::Frame::NONE
                            .fill(pal.surface_secondary)
                            .stroke(Stroke::new(
                                if is_focused { 1.4 } else { 1.0 },
                                if is_focused { pal.accent } else { pal.border },
                            ))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(10, 6))
                            .show(ui, |ui| {
                                ui.set_width(box_w - 20.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    let (sr, _) =
                                        ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                                    paint_icon(ui.painter(), sr, VecIcon::Search, pal.text_muted);
                                    let te = ui.add(
                                        egui::TextEdit::singleline(&mut st.new_tab_query)
                                            .id(input_id)
                                            .frame(egui::Frame::NONE)
                                            .hint_text("搜索或输入 URL")
                                            .desired_width(ui.available_width().max(60.0)),
                                    );
                                    if st.focus_new_tab_search {
                                        te.request_focus();
                                        st.focus_new_tab_search = false;
                                    }
                                    if te.lost_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                    {
                                        let q = st.new_tab_query.trim().to_owned();
                                        if q.starts_with("http://") || q.starts_with("https://") {
                                            actions.push(InspectorAction::OpenUrl(q));
                                        } else if q.starts_with('/') || q.starts_with("~/") {
                                            let expanded = if let Some(rest) = q.strip_prefix("~/")
                                            {
                                                crate::local_data::home_dir()
                                                    .join(rest)
                                                    .to_string_lossy()
                                                    .into_owned()
                                            } else {
                                                q
                                            };
                                            let p = Path::new(&expanded);
                                            if p.is_dir() {
                                                actions.push(InspectorAction::OpenDir(expanded));
                                            } else if p.is_file() {
                                                actions.push(InspectorAction::OpenFile(expanded));
                                            } else {
                                                actions.push(InspectorAction::Toast(format!(
                                                    "路径不存在：{expanded}"
                                                )));
                                            }
                                        } else if q.contains('.') && !q.contains(' ') {
                                            actions.push(InspectorAction::OpenUrl(format!(
                                                "https://{q}"
                                            )));
                                        }
                                    }
                                });
                            });
                        let menu_btn = icon_button(
                            ui,
                            VecIcon::MoreVert,
                            24.0,
                            pal.text_muted,
                            pal.hover,
                            "更多操作",
                        );
                        egui::Popup::menu(&menu_btn).show(|ui| {
                            ui.set_min_width(136.0);
                            if ui.button("刷新后台任务").clicked() {
                                actions.push(InspectorAction::RefreshBgTasks);
                            }
                            if ui.button("打开文件浏览").clicked() {
                                st.open_or_focus(InspectorTabKind::FilesBrowser);
                            }
                            if ui.button("插件与 Hook").clicked() {
                                st.open_or_focus(InspectorTabKind::Hooks);
                                actions.push(InspectorAction::RefreshPlugins);
                            }
                        });
                    });

                    ui.add_space(16.0);

                    // Clean vertical tool menu matching Antigravity Desktop
                    let menu_row_resp = |ui: &mut Ui,
                                         icon: VecIcon,
                                         label: &str,
                                         trailing_chev: bool|
                     -> egui::Response {
                        let w = ui.available_width().max(100.0);
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(w, 34.0), Sense::click());
                        if resp.hovered() {
                            ui.painter()
                                .rect_filled(rect, CornerRadius::same(8), pal.hover);
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        let mut rc = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(rect.shrink2(Vec2::new(8.0, 0.0)))
                                .layout(Layout::left_to_right(Align::Center)),
                        );
                        rc.spacing_mut().item_spacing.x = 10.0;
                        let (ir, _) = rc.allocate_exact_size(Vec2::splat(15.0), Sense::hover());
                        paint_icon(rc.painter(), ir, icon, pal.text_secondary);
                        rc.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if trailing_chev {
                                let (cr, _) =
                                    ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                                paint_icon(ui.painter(), cr, VecIcon::ChevronRight, pal.text_muted);
                            }
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                ui.label(RichText::new(label).size(13.0).color(pal.text_emphasis));
                            });
                        });
                        resp
                    };

                    if menu_row_resp(ui, VecIcon::PlusMinusSq, "审查", false).clicked() {
                        st.open_or_focus(InspectorTabKind::Changes);
                        actions.push(InspectorAction::RefreshReview);
                    }
                    if menu_row_resp(ui, VecIcon::PlanBox, "打开文件", false).clicked() {
                        st.open_or_focus(InspectorTabKind::FilesBrowser);
                    }
                    if menu_row_resp(ui, VecIcon::Terminal, "终端", false).clicked() {
                        st.open_or_focus(InspectorTabKind::Terminal);
                    }
                    if menu_row_resp(ui, VecIcon::Globe, "浏览器", false).clicked() {
                        let q = st.new_tab_query.trim().to_owned();
                        if q.starts_with("http://") || q.starts_with("https://") {
                            actions.push(InspectorAction::OpenUrl(q));
                        } else if q.contains('.') && !q.contains(' ') {
                            actions.push(InspectorAction::OpenUrl(format!("https://{q}")));
                        } else {
                            st.focus_new_tab_search = true;
                            actions.push(InspectorAction::Toast(
                                "在上方输入网址后按回车即可用系统浏览器打开".to_owned(),
                            ));
                        }
                    }
                    if menu_row_resp(ui, VecIcon::SideAsk, "支线提问", false).clicked() {
                        st.open_or_focus(InspectorTabKind::Ask);
                    }
                    let pl_resp = menu_row_resp(ui, VecIcon::Plugins, "插件", true);
                    if pl_resp.clicked() {
                        actions.push(InspectorAction::OpenPluginsPage);
                    }
                    let ptr = ui.ctx().input(|i| i.pointer.hover_pos());
                    let prev_sub_rect = ui
                        .ctx()
                        .data(|d| d.get_temp::<Rect>(egui::Id::unique("insp-plugin-sub-rect")))
                        .unwrap_or(Rect::NOTHING);
                    let in_row_or_sub = ptr.is_some_and(|p| {
                        pl_resp.rect.expand2(Vec2::new(8.0, 2.0)).contains(p)
                            || (st.plugin_submenu_open
                                && prev_sub_rect.expand2(Vec2::new(10.0, 4.0)).contains(p))
                    });
                    st.plugin_submenu_open = in_row_or_sub;
                    if st.plugin_submenu_open {
                        let (picked, sub_rect) = render_plugin_panel_submenu(
                            ui.ctx(),
                            egui::Id::unique("insp-plugin-submenu"),
                            pl_resp.rect,
                            &st.plugin_panels,
                            icons,
                            pal,
                        );
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(egui::Id::unique("insp-plugin-sub-rect"), sub_rect);
                        });
                        if let Some(pid) = picked {
                            st.plugin_submenu_open = false;
                            actions.push(InspectorAction::OpenPluginPanel(pid));
                        }
                    }

                    // Background Tasks section ("后台任务 50")
                    let q_low = st.new_tab_query.trim().to_ascii_lowercase();
                    let filtered_tasks: Vec<&BgTaskItem> = st
                        .bg_tasks
                        .iter()
                        .filter(|t| {
                            q_low.is_empty()
                                || t.title.to_ascii_lowercase().contains(&q_low)
                                || t.id.to_ascii_lowercase().contains(&q_low)
                        })
                        .collect();
                    if !filtered_tasks.is_empty() {
                        ui.add_space(22.0);
                        ui.horizontal(|ui| {
                            ui.add_space(8.0);
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(strong_text("后台任务", 12.2, pal.text_secondary));
                            ui.label(
                                RichText::new(format!("{}", filtered_tasks.len()))
                                    .size(11.6)
                                    .color(pal.text_muted),
                            );
                        });
                        ui.add_space(6.0);
                        let limit = if st.bg_tasks_expanded {
                            filtered_tasks.len()
                        } else {
                            4.min(filtered_tasks.len())
                        };
                        for task in &filtered_tasks[..limit] {
                            let w = ui.available_width().max(100.0);
                            let (rr, rresp) =
                                ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::click());
                            if rresp.hovered() {
                                ui.painter()
                                    .rect_filled(rr, CornerRadius::same(7), pal.hover);
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            let mut rc = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(rr.shrink2(Vec2::new(8.0, 0.0)))
                                    .layout(Layout::left_to_right(Align::Center)),
                            );
                            rc.spacing_mut().item_spacing.x = 8.0;
                            let (ir, _) = rc.allocate_exact_size(Vec2::splat(13.5), Sense::hover());
                            paint_icon(rc.painter(), ir, VecIcon::Terminal, pal.text_muted);
                            rc.add(
                                egui::Label::new(
                                    RichText::new(&task.title).size(12.2).color(pal.text),
                                )
                                .truncate(),
                            );
                            if rresp.on_hover_text(&task.log_path).clicked() {
                                actions.push(InspectorAction::OpenFile(task.log_path.clone()));
                            }
                        }
                        if filtered_tasks.len() > 4 {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.add_space(8.0);
                                let lbl = if st.bg_tasks_expanded {
                                    "收起"
                                } else {
                                    "查看全部"
                                };
                                let br = ui.add(
                                    egui::Button::new(
                                        RichText::new(lbl).size(11.8).color(pal.text_muted),
                                    )
                                    .frame(false),
                                );
                                if br.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if br.clicked() {
                                    st.bg_tasks_expanded = !st.bg_tasks_expanded;
                                }
                            });
                        }
                    }
                });
        });
}

fn render_breadcrumb_bar(
    ui: &mut Ui,
    path: &str,
    icons: &mut IconStore,
    pal: &Palette,
    actions: &mut Vec<InspectorAction>,
    right_controls: impl FnOnce(&mut Ui, &mut Vec<InspectorAction>),
) {
    let dark = pal.is_dark();
    let p = Path::new(path);
    let parent_name = p
        .parent()
        .and_then(|par| par.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("");
    let file_name = file_basename(path);

    egui::Frame::NONE
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    right_controls(ui, actions);
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if !parent_name.is_empty() {
                            let par_btn = ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(parent_name).size(11.6).color(pal.text_muted),
                                    )
                                    .frame(false),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            if par_btn.clicked()
                                && let Some(par) = p.parent()
                            {
                                actions.push(InspectorAction::OpenDir(
                                    par.to_string_lossy().into_owned(),
                                ));
                            }
                            ui.label(RichText::new("›").size(11.6).color(pal.text_muted));
                        }
                        let (ir, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                        icons.paint_file_type(ui.ctx(), ui.painter(), ir, &file_name, dark);
                        ui.add(
                            egui::Label::new(
                                RichText::new(&file_name)
                                    .size(12.0)
                                    .strong()
                                    .color(pal.text_emphasis),
                            )
                            .truncate(),
                        );
                    });
                });
            });
        });
    let r = ui.cursor().top();
    ui.painter().hline(
        ui.max_rect().left()..=ui.max_rect().right(),
        r,
        Stroke::new(0.5, pal.sidebar_divider),
    );
}

fn render_file_tab(
    ui: &mut Ui,
    st: &mut InspectorState,
    idx: usize,
    path: &str,
    icons: &mut IconStore,
    pal: &Palette,
    actions: &mut Vec<InspectorAction>,
) {
    let is_md = path.to_ascii_lowercase().ends_with(".md");
    let wrap = st.tabs[idx].wrap;
    let md_rendered = st.tabs[idx].md_rendered;
    let mut toggle_wrap = false;
    let mut toggle_md = false;
    let content_opt = st.file_cache.get(path).map(|pv| pv.content.clone());

    render_breadcrumb_bar(ui, path, icons, pal, actions, |ui, actions| {
        if icon_button(
            ui,
            VecIcon::Share,
            22.0,
            pal.text_muted,
            pal.hover,
            "用系统应用打开",
        )
        .clicked()
        {
            actions.push(InspectorAction::OpenExternal(path.to_owned()));
        }
        if icon_button(
            ui,
            VecIcon::Folder,
            22.0,
            pal.text_muted,
            pal.hover,
            "在访达中显示",
        )
        .clicked()
        {
            actions.push(InspectorAction::RevealFile(path.to_owned()));
        }
        if icon_button(
            ui,
            VecIcon::Refresh,
            22.0,
            pal.text_muted,
            pal.hover,
            "重新读取",
        )
        .clicked()
        {
            actions.push(InspectorAction::ReloadFile(path.to_owned()));
        }
        if let Some(ref text) = content_opt
            && icon_button(
                ui,
                VecIcon::Copy,
                22.0,
                pal.text_muted,
                pal.hover,
                "复制全部内容",
            )
            .clicked()
        {
            actions.push(InspectorAction::CopyText(text.clone()));
            actions.push(InspectorAction::Toast("已复制文件内容".to_owned()));
        }
        if !md_rendered
            && icon_button(
                ui,
                VecIcon::WrapText,
                22.0,
                if wrap { pal.accent } else { pal.text_muted },
                pal.hover,
                "切换自动换行",
            )
            .clicked()
        {
            toggle_wrap = true;
        }
        if is_md
            && icon_button(
                ui,
                if md_rendered {
                    VecIcon::CodeBrackets
                } else {
                    VecIcon::Eye
                },
                22.0,
                if md_rendered {
                    pal.accent
                } else {
                    pal.text_muted
                },
                pal.hover,
                if md_rendered {
                    "查看源码"
                } else {
                    "预览渲染"
                },
            )
            .clicked()
        {
            toggle_md = true;
        }
    });
    if toggle_wrap {
        st.tabs[idx].wrap = !st.tabs[idx].wrap;
    }
    if toggle_md {
        st.tabs[idx].md_rendered = !st.tabs[idx].md_rendered;
    }

    let Some(pv) = st.file_cache.get(path) else {
        egui::Frame::NONE
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.label(
                    RichText::new("正在读取文件…")
                        .size(12.0)
                        .color(pal.text_muted),
                );
            });
        return;
    };

    if is_md && st.tabs[idx].md_rendered {
        ScrollArea::vertical()
            .id_salt(("insp-md", path))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Frame::NONE
                    .inner_margin(Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        let out = render_markdown(ui, &pv.content, icons, pal, 12.6);
                        if let Some(c) = out.copied {
                            actions.push(InspectorAction::CopyText(c));
                        }
                        if let Some(f) = out.open_file {
                            actions.push(InspectorAction::OpenFile(f));
                        }
                        if let Some(u) = out.open_url {
                            actions.push(InspectorAction::OpenUrl(u));
                        }
                    });
            });
        return;
    }

    let lang = detect_lang(path);
    let dark = pal.is_dark();
    let code_bg = pal.code_bg;
    let gutter_col = pal.text_muted;
    let lines: Vec<&str> = pv.content.lines().collect();
    let gutter_w = ((lines.len().max(1).to_string().len() as f32) * 7.5 + 16.0).max(34.0);
    let do_wrap = st.tabs[idx].wrap;

    egui::Frame::NONE.fill(code_bg).show(ui, |ui| {
        let show_lines = |ui: &mut Ui| {
            ui.spacing_mut().item_spacing.y = 1.5;
            let text_w = (ui.available_width() - gutter_w - 16.0).max(140.0);
            for (i, line) in lines.iter().enumerate() {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let (gr, _) = ui.allocate_exact_size(Vec2::new(gutter_w, 16.0), Sense::hover());
                    ui.painter().text(
                        Pos2::new(gr.right() - 8.0, gr.center().y),
                        egui::Align2::RIGHT_CENTER,
                        format!("{}", i + 1),
                        FontId::monospace(10.8),
                        gutter_col,
                    );
                    let mut job = highlight_line(line, lang, 11.6, dark);
                    if do_wrap {
                        job.wrap.max_width = text_w;
                        ui.add(egui::Label::new(job).selectable(true).wrap());
                    } else {
                        ui.add(egui::Label::new(job).selectable(true));
                    }
                });
            }
            if pv.truncated {
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!(
                        "（仅显示前 {} 行，总计 {} 行）",
                        lines.len(),
                        pv.line_count
                    ))
                    .size(11.0)
                    .color(pal.text_muted),
                );
            }
            ui.add_space(16.0);
        };
        if do_wrap {
            ScrollArea::vertical()
                .id_salt(("insp-code-v", path))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Frame::NONE
                        .inner_margin(Margin {
                            left: 0,
                            right: 12,
                            top: 6,
                            bottom: 6,
                        })
                        .show(ui, show_lines);
                });
        } else {
            ScrollArea::both()
                .id_salt(("insp-code-vh", path))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Frame::NONE
                        .inner_margin(Margin {
                            left: 0,
                            right: 12,
                            top: 6,
                            bottom: 6,
                        })
                        .show(ui, show_lines);
                });
        }
    });
}

fn render_image_tab(
    ui: &mut Ui,
    st: &mut InspectorState,
    idx: usize,
    path: &str,
    icons: &mut IconStore,
    pal: &Palette,
    actions: &mut Vec<InspectorAction>,
) {
    let actual = st.tabs[idx].img_actual_size;
    let mut toggle_zoom = false;
    let dim_txt = st
        .image_cache
        .get(path)
        .map(|(_, _, [w, h])| format!("{w}×{h}"))
        .unwrap_or_default();

    render_breadcrumb_bar(ui, path, icons, pal, actions, |ui, actions| {
        if icon_button(
            ui,
            VecIcon::Share,
            22.0,
            pal.text_muted,
            pal.hover,
            "用系统预览打开",
        )
        .clicked()
        {
            actions.push(InspectorAction::OpenExternal(path.to_owned()));
        }
        if icon_button(
            ui,
            VecIcon::Folder,
            22.0,
            pal.text_muted,
            pal.hover,
            "在访达中显示",
        )
        .clicked()
        {
            actions.push(InspectorAction::RevealFile(path.to_owned()));
        }
        if ui
            .add(
                egui::Button::new(
                    RichText::new(if actual { "适应" } else { "100%" })
                        .size(10.8)
                        .color(pal.text_secondary),
                )
                .frame(false),
            )
            .clicked()
        {
            toggle_zoom = true;
        }
        if !dim_txt.is_empty() {
            ui.label(RichText::new(&dim_txt).size(10.6).color(pal.text_muted));
        }
    });
    if toggle_zoom {
        st.tabs[idx].img_actual_size = !st.tabs[idx].img_actual_size;
    }

    let Some((_, tex, [iw, ih])) = st.image_cache.get(path) else {
        egui::Frame::NONE
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.label(
                    RichText::new("正在解码图片…")
                        .size(12.0)
                        .color(pal.text_muted),
                );
            });
        return;
    };

    let avail_w = (ui.available_width() - 24.0).max(120.0);
    let draw_size = if st.tabs[idx].img_actual_size {
        Vec2::new(*iw as f32, *ih as f32)
    } else {
        let aspect = (*ih as f32) / (*iw as f32).max(1.0);
        Vec2::new(avail_w, (avail_w * aspect).max(40.0))
    };
    ScrollArea::both()
        .id_salt(("insp-img", path))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    let r = ui.add(
                        egui::Image::new((tex.id(), draw_size))
                            .corner_radius(CornerRadius::same(8))
                            .sense(Sense::click()),
                    );
                    if r.on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text("点击用系统预览打开原图")
                        .clicked()
                    {
                        actions.push(InspectorAction::OpenExternal(path.to_owned()));
                    }
                });
        });
}

fn render_files_browser(
    ui: &mut Ui,
    st: &mut InspectorState,
    icons: &mut IconStore,
    pal: &Palette,
    actions: &mut Vec<InspectorAction>,
) {
    let dark = pal.is_dark();
    egui::Frame::NONE
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let p = Path::new(&st.current_dir);
                if let Some(parent) = p.parent()
                    && icon_button(
                        ui,
                        VecIcon::Back,
                        22.0,
                        pal.text_muted,
                        pal.hover,
                        "上级目录",
                    )
                    .clicked()
                {
                    actions.push(InspectorAction::OpenDir(
                        parent.to_string_lossy().into_owned(),
                    ));
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(&st.current_dir)
                            .monospace()
                            .size(11.0)
                            .color(pal.text_muted),
                    )
                    .truncate(),
                );
            });
            ui.add_space(4.0);
            ui.add(
                egui::TextEdit::singleline(&mut st.dir_filter)
                    .hint_text("筛选文件名…")
                    .desired_width(ui.available_width()),
            );
        });
    let q = st.dir_filter.trim().to_ascii_lowercase();
    ScrollArea::vertical()
        .id_salt("insp-files-list")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(Margin::symmetric(8, 2))
                .show(ui, |ui| {
                    for e in &st.dir_entries {
                        if !q.is_empty() && !e.name.to_ascii_lowercase().contains(&q) {
                            continue;
                        }
                        let (rr, resp) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 24.0),
                            Sense::click(),
                        );
                        if resp.hovered() {
                            ui.painter()
                                .rect_filled(rr, CornerRadius::same(6), pal.hover);
                        }
                        let ir = Rect::from_center_size(
                            Pos2::new(rr.left() + 12.0, rr.center().y),
                            Vec2::splat(14.5),
                        );
                        if e.is_dir {
                            paint_icon(
                                ui.painter(),
                                Rect::from_center_size(ir.center(), Vec2::splat(11.5)),
                                VecIcon::ChevronRight,
                                pal.text_muted,
                            );
                        } else {
                            icons.paint_file_type(ui.ctx(), ui.painter(), ir, &e.name, dark);
                        }
                        let mut right_x = rr.right() - 8.0;
                        if !e.is_dir {
                            let sg = ui.painter().layout_no_wrap(
                                format_bytes(e.size),
                                FontId::monospace(10.2),
                                pal.text_muted,
                            );
                            right_x -= sg.size().x;
                            ui.painter().galley(
                                Pos2::new(right_x, rr.center().y - sg.size().y * 0.5),
                                sg,
                                pal.text_muted,
                            );
                            right_x -= 8.0;
                        }
                        let max_name_w = (right_x - (rr.left() + 24.0)).max(24.0);
                        let name_col = if resp.hovered() {
                            pal.text_emphasis
                        } else {
                            pal.text
                        };
                        let mut job = egui::text::LayoutJob::simple_singleline(
                            e.name.clone(),
                            FontId::proportional(12.0),
                            name_col,
                        );
                        job.wrap = egui::text::TextWrapping {
                            max_width: max_name_w,
                            max_rows: 1,
                            break_anywhere: true,
                            overflow_character: Some('…'),
                        };
                        let ng = ui.painter().layout_job(job);
                        ui.painter().galley(
                            Pos2::new(rr.left() + 24.0, rr.center().y - ng.size().y * 0.5),
                            ng,
                            name_col,
                        );
                        if resp
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            if e.is_dir {
                                actions.push(InspectorAction::OpenDir(e.path.clone()));
                            } else {
                                actions.push(InspectorAction::OpenFile(e.path.clone()));
                            }
                        }
                    }
                });
        });
}

fn render_changes_tab(
    ui: &mut Ui,
    st: &mut InspectorState,
    icons: &mut IconStore,
    pal: &Palette,
    actions: &mut Vec<InspectorAction>,
) {
    egui::Frame::NONE
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(r) = &st.review {
                    ui.label(
                        RichText::new(format!("分支 {} · {} 个文件", r.branch, r.files.len()))
                            .size(11.8)
                            .strong()
                            .color(pal.text_emphasis),
                    );
                } else {
                    ui.label(RichText::new("Git 变更").size(12.0).color(pal.text_muted));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(
                        ui,
                        VecIcon::Refresh,
                        22.0,
                        pal.text_muted,
                        pal.hover,
                        "刷新变更",
                    )
                    .clicked()
                    {
                        actions.push(InspectorAction::RefreshReview);
                    }
                });
            });
        });
    let Some(r) = &st.review else {
        egui::Frame::NONE
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                if ui.button("加载 Git 变更").clicked() {
                    actions.push(InspectorAction::RefreshReview);
                }
            });
        return;
    };
    ScrollArea::vertical()
        .id_salt("insp-changes")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(Margin::symmetric(10, 4))
                .show(ui, |ui| {
                    for f in &r.files {
                        let row = ui
                            .horizontal(|ui| {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(format!("-{}", f.removed))
                                            .monospace()
                                            .size(10.8)
                                            .color(pal.del),
                                    );
                                    ui.label(
                                        RichText::new(format!("+{}", f.added))
                                            .monospace()
                                            .size(10.8)
                                            .color(pal.add),
                                    );
                                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                        let (ir, _) = ui
                                            .allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                                        icons.paint_file_type(
                                            ui.ctx(),
                                            ui.painter(),
                                            ir,
                                            &f.path,
                                            pal.is_dark(),
                                        );
                                        ui.label(
                                            RichText::new(&f.status)
                                                .monospace()
                                                .size(11.0)
                                                .color(pal.accent),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&f.path).size(11.6).color(pal.text),
                                            )
                                            .truncate(),
                                        );
                                    });
                                });
                            })
                            .response
                            .interact(Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        if row.clicked() {
                            let full = if Path::new(&f.path).is_absolute() {
                                f.path.clone()
                            } else {
                                Path::new(&r.cwd)
                                    .join(&f.path)
                                    .to_string_lossy()
                                    .into_owned()
                            };
                            actions.push(InspectorAction::OpenFile(full));
                        }
                    }
                    if !r.diff.is_empty() {
                        ui.add_space(8.0);
                        for line in r.diff.lines().take(260) {
                            let (col, bg) = if line.starts_with('+') && !line.starts_with("+++") {
                                (pal.add, Some(pal.add_bg))
                            } else if line.starts_with('-') && !line.starts_with("---") {
                                (pal.del, Some(pal.del_bg))
                            } else if line.starts_with("@@") {
                                (pal.accent, None)
                            } else {
                                (pal.text_secondary, None)
                            };
                            if let Some(fill) = bg {
                                egui::Frame::NONE.fill(fill).show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(RichText::new(line).monospace().size(11.0).color(col));
                                });
                            } else {
                                ui.label(RichText::new(line).monospace().size(11.0).color(col));
                            }
                        }
                    }
                });
        });
}

fn render_terminal_tab(
    ui: &mut Ui,
    st: &mut InspectorState,
    pal: &Palette,
    actions: &mut Vec<InspectorAction>,
) {
    egui::Frame::NONE
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.label(
                RichText::new(&st.current_dir)
                    .monospace()
                    .size(10.6)
                    .color(pal.text_muted),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let te = ui.add(
                    egui::TextEdit::singleline(&mut st.term_cmd)
                        .hint_text("输入命令并回车…")
                        .desired_width((ui.available_width() - 92.0).max(80.0)),
                );
                if (te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                    || ui.button("运行").clicked()
                {
                    let cmd = st.term_cmd.trim().to_owned();
                    if !cmd.is_empty() {
                        actions.push(InspectorAction::RunTerminal(cmd));
                    }
                }
                if ui.small_button("清空").clicked() {
                    actions.push(InspectorAction::ClearTerminal);
                }
            });
            if let Some(res) = &st.term_out {
                ui.add_space(6.0);
                let (exit_txt, exit_col) = match res.exit_code {
                    Some(0) => ("exit 0".to_owned(), pal.add),
                    Some(code) => (format!("exit {code}"), pal.del),
                    None => ("exit —".to_owned(), pal.text_muted),
                };
                ui.label(
                    RichText::new(exit_txt)
                        .monospace()
                        .size(10.8)
                        .color(exit_col),
                );
                ui.separator();
                ScrollArea::both()
                    .id_salt("insp-term-out")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("{}{}", res.stdout, res.stderr))
                                    .monospace()
                                    .size(11.0)
                                    .color(pal.text_secondary),
                            )
                            .selectable(true),
                        );
                    });
            }
        });
}

fn render_ask_tab(
    ui: &mut Ui,
    st: &mut InspectorState,
    icons: &mut IconStore,
    pal: &Palette,
    actions: &mut Vec<InspectorAction>,
) {
    egui::Frame::NONE
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.label(
                RichText::new("侧边快速提问（不打扰主对话）")
                    .size(11.6)
                    .color(pal.text_muted),
            );
            ui.add_space(4.0);
            ui.add(
                egui::TextEdit::multiline(&mut st.ask_q)
                    .desired_rows(3)
                    .hint_text("问一个问题…")
                    .desired_width(ui.available_width()),
            );
            if ui.button("发送提问").clicked() {
                let q = st.ask_q.trim().to_owned();
                if !q.is_empty() {
                    actions.push(InspectorAction::SideAsk(q));
                }
            }
            if !st.ask_a.is_empty() {
                ui.separator();
                ScrollArea::vertical()
                    .id_salt("insp-ask-ans")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let out = render_markdown(ui, &st.ask_a, icons, pal, 12.2);
                        if let Some(c) = out.copied {
                            actions.push(InspectorAction::CopyText(c));
                        }
                        if let Some(f) = out.open_file {
                            actions.push(InspectorAction::OpenFile(f));
                        }
                        if let Some(u) = out.open_url {
                            actions.push(InspectorAction::OpenUrl(u));
                        }
                    });
            }
        });
}

fn render_hooks_tab(
    ui: &mut Ui,
    st: &mut InspectorState,
    pal: &Palette,
    actions: &mut Vec<InspectorAction>,
) {
    ScrollArea::vertical()
        .id_salt("insp-hooks")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("当前会话 Hook / System")
                                .size(12.2)
                                .strong()
                                .color(pal.text_emphasis),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{}", st.hook_events.len()))
                                    .size(11.0)
                                    .color(pal.text_muted),
                            );
                        });
                    });
                    ui.add_space(4.0);
                    if st.hook_events.is_empty() {
                        ui.label(
                            RichText::new("本会话暂无 SYSTEM_MESSAGE 记录。")
                                .size(11.4)
                                .color(pal.text_muted),
                        );
                    } else {
                        for ev in &st.hook_events {
                            ui.horizontal(|ui| {
                                if !ev.timestamp.is_empty() {
                                    ui.label(
                                        RichText::new(&ev.timestamp)
                                            .monospace()
                                            .size(10.6)
                                            .color(pal.text_muted),
                                    );
                                }
                                ui.label(RichText::new(&ev.label).size(11.4).color(pal.text));
                                if !ev.reply_text.is_empty() {
                                    ui.label(
                                        RichText::new(&ev.reply_text)
                                            .size(11.0)
                                            .color(pal.text_muted),
                                    );
                                }
                            });
                        }
                    }
                    ui.add_space(10.0);
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("已安装插件")
                                .size(12.2)
                                .strong()
                                .color(pal.text_emphasis),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(
                                ui,
                                VecIcon::Refresh,
                                20.0,
                                pal.text_muted,
                                pal.hover,
                                "刷新插件",
                            )
                            .clicked()
                            {
                                actions.push(InspectorAction::RefreshPlugins);
                            }
                        });
                    });
                    ui.add_space(4.0);
                    for pl in &st.plugins {
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&pl.display_name).size(11.8).color(pal.text),
                                )
                                .truncate(),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let lbl = if pl.enabled { "已启用" } else { "已停用" };
                                let col = if pl.enabled { pal.add } else { pal.text_muted };
                                if ui
                                    .add(
                                        egui::Button::new(RichText::new(lbl).size(11.0).color(col))
                                            .frame(false),
                                    )
                                    .clicked()
                                {
                                    actions.push(InspectorAction::TogglePlugin {
                                        name: pl.name.clone(),
                                        enabled: !pl.enabled,
                                    });
                                }
                            });
                        });
                    }
                });
        });
}

fn render_plugin_panel_tab(
    ui: &mut Ui,
    st: &mut InspectorState,
    plugin_id: &str,
    sidecar_state: Option<&SidecarState>,
    pal: &Palette,
    actions: &mut Vec<InspectorAction>,
) {
    let display = st
        .plugin_panels
        .iter()
        .find(|p| p.plugin_id == plugin_id)
        .map_or(plugin_id, |p| p.display_name.as_str())
        .to_owned();
    let rect = ui.available_rect_before_wrap();
    match sidecar_state {
        Some(SidecarState::Ready { .. }) => {
            // Reserve full edge-to-edge area; real official sidecar WKWebView sits cleanly here.
            st.active_sidecar_rect = Some((plugin_id.to_owned(), rect));
            ui.allocate_rect(rect, Sense::hover());
        }
        Some(SidecarState::Failed(err)) => {
            ui.vertical_centered(|ui| {
                ui.add_space((rect.height() * 0.34).max(40.0));
                ui.label(strong_text(
                    format!("{display} 启动失败"),
                    13.5,
                    pal.text_emphasis,
                ));
                ui.add_space(6.0);
                ui.add(
                    egui::Label::new(RichText::new(err).size(11.6).color(pal.text_muted)).wrap(),
                );
                ui.add_space(12.0);
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("重试启动")
                                .size(12.0)
                                .color(pal.text_emphasis),
                        )
                        .fill(pal.surface_secondary)
                        .stroke(Stroke::new(1.0, pal.border))
                        .corner_radius(CornerRadius::same(7)),
                    )
                    .clicked()
                {
                    actions.push(InspectorAction::StartSidecar(plugin_id.to_owned()));
                }
            });
        }
        Some(SidecarState::Starting) => {
            ui.vertical_centered(|ui| {
                ui.add_space((rect.height() * 0.4).max(40.0));
                ui.label(
                    RichText::new(format!("正在启动 {display} 官方界面…"))
                        .size(12.5)
                        .color(pal.text_muted),
                );
            });
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(120));
        }
        None => {
            actions.push(InspectorAction::StartSidecar(plugin_id.to_owned()));
            ui.vertical_centered(|ui| {
                ui.add_space((rect.height() * 0.4).max(40.0));
                ui.label(
                    RichText::new(format!("正在连接 {display}…"))
                        .size(12.5)
                        .color(pal.text_muted),
                );
            });
        }
    }
}
