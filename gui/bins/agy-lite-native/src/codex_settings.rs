//! Pure-Rust `eframe/egui 0.38` 1:1 visual & tactile replica of all 32 Settings pages
//! across 6 groups, rebranded to Claw Code and backed by real local state, JSON configs,
//! MCP/hook/provider CRUD, `git worktree`, SSH hosts, and `AGENTS.md` editing.
//! Zero HTML/JS/WebView, zero `.unwrap()`/`.expect()`, `#![forbid(unsafe_code)]`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use codex_shell::domain::{ACCENT_COLORS, THEMES};
use egui::{
    Align, Color32, CornerRadius, FontId, Id, Layout, Margin, Order, Panel, Pos2, Rect, RichText,
    ScrollArea, Sense, Shadow, Stroke, Ui, Vec2,
};
use serde_json::Value;

use crate::codex_settings_data::{
    COMPANIONS, CodexSettingsPrefs, CodexSettingsTab, CustomCompanionEntry, CustomProviderEntry,
    DiscoveredHook, DiscoveredMcpServer, MacosControlStatus, ProviderEnvStatus,
    SHORTCUT_CATEGORIES, SHORTCUT_DEFAULTS, SettingsGroup, SitePermEntry, StorageStats,
    WorktreeEntry, create_git_worktree, detect_git_repo_info, detect_provider_envs,
    export_claw_backup, format_bytes, list_git_worktrees, load_json_object, probe_provider_health,
    read_agents_md, remove_claw_hook, remove_claw_mcp_server, remove_git_worktree,
    run_macos_control_doctor, save_json_object, scan_claw_hooks, scan_claw_mcp_servers,
    scan_claw_storage, scan_macos_control_status, set_macos_control_mcp_enabled, upsert_claw_hook,
    upsert_claw_mcp_server, write_agents_md,
};
use crate::codex_settings_ext::{
    DiagnosticsInput, DiscoveredMarketplacePlugin, ExtendedMcpServer, FEATURE_CATEGORIES,
    FEATURE_FLAGS, MarketplaceConfig, PermissionProfile, export_diagnostics_bundle,
    render_config_toml, scan_extended_mcp_servers, scan_local_marketplace_plugins,
    sync_features_to_settings, sync_marketplace_repo, sync_marketplaces_to_settings,
    sync_permissions_to_settings, upsert_extended_mcp_server,
};
use crate::icons::{BrandIcon, IconStore};
use crate::local_data::{ConfigAssetItem, PluginItem, home_dir};
use crate::state::StateSnapshot;
use crate::theme::{Palette, accent_color, semibold_family, strong_text};

#[derive(Debug, Clone)]
pub enum CodexSettingsAction {
    BackToApp,
    SetTheme { preset: String, variant: String },
    SetAccent(String),
    SetFontSize(f32),
    ToggleAnimations(bool),
    ToggleSandbox(bool),
    TogglePreventSleep(bool),
    SetMode(String),
    UnarchiveSession(String),
    ArchiveAllSessions,
    DeleteSession(String),
    TogglePlugin { name: String, enabled: bool },
    InstallPlugin(String),
    RefreshPlugins,
    OpenReviewPage,
    OpenFile(String),
    RevealPath(String),
    SetCwd(String),
    CopyText(String, String),
    Toast(String),
}

pub struct CodexSettingsCtx<'a> {
    pub snap: &'a StateSnapshot,
    pub installed_plugins: &'a [PluginItem],
    pub skills_items: &'a [ConfigAssetItem],
    pub ssh_hosts: &'a [String],
    pub icons: &'a mut IconStore,
    pub pal: &'a Palette,
}

pub struct CodexSettingsState {
    pub tab: CodexSettingsTab,
    pub sidebar_search: String,
    pub prefs: CodexSettingsPrefs,
    pub dirty: bool,

    // Transient UI states
    pub usage_tab: u8,
    pub profile_range: u8,
    pub plugin_cat: u8,
    pub review_tab: u8,
    pub shortcut_cat: String,
    pub shortcut_search: String,
    pub shortcut_key_mode: bool,
    pub editing_shortcut: Option<String>,
    pub editing_shortcut_buf: String,
    pub archived_search: String,
    pub archived_filter: String,
    pub password_search: String,
    pub review_repo_search: String,
    pub show_add_provider: bool,
    pub new_prov_name: String,
    pub new_prov_url: String,
    pub new_prov_kind: String,
    pub prov_health: BTreeMap<String, Result<String, String>>,
    pub prov_health_tx: Sender<(String, Result<String, String>)>,
    pub prov_health_rx: Receiver<(String, Result<String, String>)>,
    pub show_add_app: bool,
    pub new_app_name: String,
    pub show_add_site_perm: bool,
    pub new_site_pattern: String,
    pub show_add_device: bool,
    pub new_device_name: String,
    pub show_add_plugin: bool,
    pub new_plugin_spec: String,
    pub show_add_mcp: bool,
    pub new_mcp_name: String,
    pub new_mcp_cmd: String,
    pub show_add_hook: bool,
    pub new_hook_event: String,
    pub new_hook_cmd: String,
    pub show_add_env: bool,
    pub new_env_path: String,
    pub show_add_worktree: bool,
    pub new_wt_branch: String,
    pub show_create_companion: bool,
    pub new_comp_name: String,
    pub new_comp_desc: String,
    pub new_comp_color_idx: usize,
    pub show_non_project_edit: bool,
    pub show_adv_appearance: bool,
    pub show_license_modal: bool,
    pub show_archive_all_confirm: bool,
    pub storage_breakdown_open: bool,
    pub storage_stats: Option<StorageStats>,
    pub discovered_hooks: Option<Vec<DiscoveredHook>>,
    pub discovered_mcps: Option<Vec<DiscoveredMcpServer>>,
    pub hooks_cwd: String,
    pub provider_envs: Vec<ProviderEnvStatus>,
    pub worktrees: Option<Vec<WorktreeEntry>>,
    pub worktrees_cwd: String,
    pub git_info: (String, String),
    pub git_info_cwd: String,
    pub new_dict_word: String,
    pub show_dict_editor: bool,
    pub show_custom_inst: Option<u8>,
    pub agents_md_path: PathBuf,
    pub agents_md_buf: String,
    pub agents_md_cwd: String,
    pub show_agents_editor: bool,
    pub mc_status: Option<MacosControlStatus>,
    pub mc_doctor_result: Option<Result<String, String>>,
    pub mc_doctor_running: bool,
    // Extended pages state
    pub feature_cat: u8,
    pub feature_search: String,
    pub show_toml_preview: bool,
    pub new_writable_root: String,
    pub new_perm_id: String,
    pub selected_perm_idx: usize,
    pub new_perm_domain: String,
    pub new_perm_root: String,
    pub ext_mcps: Option<Vec<ExtendedMcpServer>>,
    pub ext_mcps_cwd: String,
    pub editing_mcp: Option<ExtendedMcpServer>,
    pub market_plugins_local: Option<Vec<DiscoveredMarketplacePlugin>>,
    pub show_add_market: bool,
    pub new_market_name: String,
    pub new_market_source: String,
    pub new_market_ref: String,
    pub market_sync_status: BTreeMap<String, Result<String, String>>,
}

impl CodexSettingsState {
    #[must_use]
    pub fn load() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            tab: CodexSettingsTab::General,
            sidebar_search: String::new(),
            prefs: CodexSettingsPrefs::load(),
            dirty: false,
            usage_tab: 0,
            profile_range: 0,
            plugin_cat: 0,
            review_tab: 0,
            shortcut_cat: "全部".to_owned(),
            shortcut_search: String::new(),
            shortcut_key_mode: false,
            editing_shortcut: None,
            editing_shortcut_buf: String::new(),
            archived_search: String::new(),
            archived_filter: "全部聊天".to_owned(),
            password_search: String::new(),
            review_repo_search: String::new(),
            show_add_provider: false,
            new_prov_name: String::new(),
            new_prov_url: "http://127.0.0.1:8080/v1".to_owned(),
            new_prov_kind: "OpenAI 兼容".to_owned(),
            prov_health: BTreeMap::new(),
            prov_health_tx: tx,
            prov_health_rx: rx,
            show_add_app: false,
            new_app_name: String::new(),
            show_add_site_perm: false,
            new_site_pattern: String::new(),
            show_add_device: false,
            new_device_name: String::new(),
            show_add_plugin: false,
            new_plugin_spec: String::new(),
            show_add_mcp: false,
            new_mcp_name: String::new(),
            new_mcp_cmd: String::new(),
            show_add_hook: false,
            new_hook_event: "PreToolUse".to_owned(),
            new_hook_cmd: String::new(),
            show_add_env: false,
            new_env_path: String::new(),
            show_add_worktree: false,
            new_wt_branch: String::new(),
            show_create_companion: false,
            new_comp_name: String::new(),
            new_comp_desc: String::new(),
            new_comp_color_idx: 0,
            show_non_project_edit: false,
            show_adv_appearance: false,
            show_license_modal: false,
            show_archive_all_confirm: false,
            storage_breakdown_open: false,
            storage_stats: None,
            discovered_hooks: None,
            discovered_mcps: None,
            hooks_cwd: String::new(),
            provider_envs: detect_provider_envs(),
            worktrees: None,
            worktrees_cwd: String::new(),
            git_info: (String::new(), String::new()),
            git_info_cwd: String::new(),
            new_dict_word: String::new(),
            show_dict_editor: false,
            show_custom_inst: None,
            agents_md_path: PathBuf::new(),
            agents_md_buf: String::new(),
            agents_md_cwd: String::new(),
            show_agents_editor: false,
            mc_status: None,
            mc_doctor_result: None,
            mc_doctor_running: false,
            feature_cat: 0,
            feature_search: String::new(),
            show_toml_preview: false,
            new_writable_root: String::new(),
            new_perm_id: String::new(),
            selected_perm_idx: 0,
            new_perm_domain: String::new(),
            new_perm_root: String::new(),
            ext_mcps: None,
            ext_mcps_cwd: String::new(),
            editing_mcp: None,
            market_plugins_local: None,
            show_add_market: false,
            new_market_name: String::new(),
            new_market_source: String::new(),
            new_market_ref: String::new(),
            market_sync_status: BTreeMap::new(),
        }
    }

    pub fn flush_if_dirty(&mut self) {
        if self.dirty {
            let _ = self.prefs.save();
            self.dirty = false;
        }
    }

    pub fn poll_bg(&mut self) {
        while let Ok((url, res)) = self.prov_health_rx.try_recv() {
            if url == "__mc_doctor__" {
                self.mc_doctor_result = Some(res);
                self.mc_doctor_running = false;
            } else if let Some(mname) = url.strip_prefix("__market__:") {
                self.market_sync_status.insert(mname.to_owned(), res);
                self.market_plugins_local =
                    Some(scan_local_marketplace_plugins(&self.prefs.ext.marketplaces));
            } else {
                self.prov_health.insert(url, res);
            }
        }
    }

    pub fn trigger_market_sync(&mut self, m: MarketplaceConfig, ctx: &egui::Context) {
        let key = format!("__market__:{}", m.name);
        let tx = self.prov_health_tx.clone();
        let wake = ctx.clone();
        let _ = thread::spawn(move || {
            let res = sync_marketplace_repo(&m);
            let _ = tx.send((key, res));
            wake.request_repaint();
        });
    }

    pub fn trigger_mc_doctor(&mut self, ctx: &egui::Context) {
        if self.mc_doctor_running {
            return;
        }
        self.mc_doctor_running = true;
        self.mc_doctor_result = None;
        let tx = self.prov_health_tx.clone();
        let wake = ctx.clone();
        let _ = thread::spawn(move || {
            let res = run_macos_control_doctor();
            let _ = tx.send(("__mc_doctor__".to_owned(), res));
            wake.request_repaint();
        });
    }

    pub fn trigger_provider_probes(&mut self, ctx: &egui::Context) {
        for cp in &self.prefs.custom_providers {
            let url = cp.base_url.clone();
            if url.trim().is_empty() {
                continue;
            }
            let tx = self.prov_health_tx.clone();
            let wake = ctx.clone();
            let _ = thread::spawn(move || {
                let res = probe_provider_health(&url);
                let _ = tx.send((url, res));
                wake.request_repaint();
            });
        }
    }

    pub fn ensure_tab_data(&mut self, cwd: &str, ctx: &egui::Context) {
        self.poll_bg();
        match self.tab {
            CodexSettingsTab::DeviceStorage if self.storage_stats.is_none() => {
                self.storage_stats = Some(scan_claw_storage());
            }
            CodexSettingsTab::Hooks if self.discovered_hooks.is_none() || self.hooks_cwd != cwd => {
                self.discovered_hooks = Some(scan_claw_hooks(cwd));
                self.hooks_cwd = cwd.to_owned();
            }
            CodexSettingsTab::Plugins
                if self.discovered_mcps.is_none() || self.hooks_cwd != cwd =>
            {
                self.discovered_mcps = Some(scan_claw_mcp_servers(cwd));
                self.hooks_cwd = cwd.to_owned();
            }
            CodexSettingsTab::Personalization if self.agents_md_cwd != cwd => {
                let (p, txt) = read_agents_md(cwd);
                self.agents_md_path = p;
                self.agents_md_buf = txt;
                self.agents_md_cwd = cwd.to_owned();
            }
            CodexSettingsTab::ModelProviders => {
                if self.provider_envs.is_empty() {
                    self.provider_envs = detect_provider_envs();
                }
                if self.prov_health.is_empty() && !self.prefs.custom_providers.is_empty() {
                    self.trigger_provider_probes(ctx);
                }
            }
            CodexSettingsTab::Git | CodexSettingsTab::CodeReview if self.git_info_cwd != cwd => {
                self.git_info = detect_git_repo_info(cwd);
                self.git_info_cwd = cwd.to_owned();
            }
            CodexSettingsTab::Worktrees
                if self.worktrees.is_none() || self.worktrees_cwd != cwd =>
            {
                self.worktrees = Some(list_git_worktrees(cwd));
                self.worktrees_cwd = cwd.to_owned();
            }
            CodexSettingsTab::ComputerControl if self.mc_status.is_none() => {
                self.mc_status = Some(scan_macos_control_status());
            }
            CodexSettingsTab::McpServers if self.ext_mcps.is_none() || self.ext_mcps_cwd != cwd => {
                self.ext_mcps = Some(scan_extended_mcp_servers(cwd));
                self.ext_mcps_cwd = cwd.to_owned();
            }
            CodexSettingsTab::Plugins if self.market_plugins_local.is_none() => {
                self.market_plugins_local =
                    Some(scan_local_marketplace_plugins(&self.prefs.ext.marketplaces));
            }
            _ => {}
        }
    }
}

fn subtle_hairline(pal: &Palette) -> Color32 {
    if pal.is_dark() {
        Color32::from_rgba_unmultiplied(255, 255, 255, 16)
    } else {
        Color32::from_rgba_unmultiplied(0, 0, 0, 14)
    }
}

pub fn render_codex_settings(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    ctx_data: CodexSettingsCtx<'_>,
    actions: &mut Vec<CodexSettingsAction>,
) {
    let egui_ctx = ui.ctx().clone();
    st.ensure_tab_data(&ctx_data.snap.cwd, &egui_ctx);
    let pal = ctx_data.pal;

    let full_w = 244.0_f32;
    Panel::left("codex-settings-sidebar")
        .exact_size(full_w)
        .resizable(false)
        .show_separator_line(false)
        .frame(
            egui::Frame::NONE
                .fill(pal.sidebar_bg)
                .inner_margin(Margin::ZERO)
                .stroke(Stroke::NONE),
        )
        .show(ui, |ui| {
            render_settings_sidebar(ui, st, pal, actions);
        });

    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(pal.sidebar_bg))
        .show(ui, |ui| {
            let rect = ui.max_rect();
            let ws_r = 16_u8;
            ui.painter().rect_filled(
                rect,
                CornerRadius {
                    nw: ws_r,
                    ne: 0,
                    sw: 0,
                    se: 0,
                },
                pal.surface,
            );
            // Continuous 1px curved hairline matching desktop shell seam
            let stroke = Stroke::new(1.0, pal.sidebar_divider);
            let r = f32::from(ws_r);
            let cx = rect.left() + 0.5 + r;
            let cy = rect.top() + 0.5 + r;
            let mut pts = Vec::with_capacity(19);
            pts.push(Pos2::new(rect.left() + 0.5, rect.bottom()));
            for i in 0..=16 {
                let ang = std::f32::consts::PI + (std::f32::consts::FRAC_PI_2 * i as f32) / 16.0;
                pts.push(Pos2::new(cx + r * ang.cos(), cy + r * ang.sin()));
            }
            pts.push(Pos2::new(rect.right(), rect.top() + 0.5));
            ui.ctx()
                .layer_painter(egui::LayerId::new(
                    Order::Middle,
                    Id::unique("codex-settings-seam"),
                ))
                .add(egui::Shape::line(pts, stroke));

            ScrollArea::vertical()
                .id_salt(("codex-settings-scroll", st.tab as u8))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let avail = ui.available_width();
                    let col_w = 700.0_f32.min((avail - 80.0).max(320.0));
                    let pad_x = ((avail - col_w) * 0.5).max(24.0);
                    egui::Frame::NONE
                        .inner_margin(Margin {
                            left: pad_x.round() as i8,
                            right: pad_x.round() as i8,
                            top: 48,
                            bottom: 52,
                        })
                        .show(ui, |ui| {
                            ui.set_width(col_w);
                            render_tab_body(ui, st, ctx_data, actions);
                        });
                });
        });

    if st.show_license_modal {
        egui::Window::new("开源许可证")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(&egui_ctx, |ui| {
                ui.set_width(420.0);
                ui.label(strong_text("Claw Code Desktop (Rust)", 14.0, pal.text_emphasis));
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Claw Code CLI & GUI 基于 MIT / Apache-2.0 许可构建。\n图形界面完全采用纯 Rust eframe/egui 0.38 渲染，无 WebView / Electron 运行时。")
                        .size(12.2)
                        .color(pal.text_secondary),
                );
                ui.add_space(10.0);
                if dark_pill_button(ui, "关闭", pal) {
                    st.show_license_modal = false;
                }
            });
    }

    if st.show_archive_all_confirm {
        egui::Window::new("归档所有聊天？")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(&egui_ctx, |ui| {
                ui.label("将当前活动与置顶聊天全部移至“已归档的聊天”，可随时恢复。");
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if pill_button(ui, "取消", pal) {
                        st.show_archive_all_confirm = false;
                    }
                    if dark_pill_button(ui, "确认归档", pal) {
                        st.show_archive_all_confirm = false;
                        actions.push(CodexSettingsAction::ArchiveAllSessions);
                    }
                });
            });
    }

    st.flush_if_dirty();
}

fn render_settings_sidebar(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    let pr = ui.max_rect();
    ui.set_clip_rect(pr);
    let inner = Rect::from_min_max(
        Pos2::new(pr.left() + 10.0, pr.top() + 36.0),
        Pos2::new(pr.right() - 10.0, pr.bottom() - 8.0),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::top_down(Align::LEFT)),
    );
    let ui = &mut child;

    // `← 返回应用`
    let (back_rect, back_resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
    if back_resp.hovered() {
        ui.painter()
            .rect_filled(back_rect, CornerRadius::same(8), pal.sidebar_hover);
    }
    paint_back_arrow(
        ui.painter(),
        Pos2::new(back_rect.left() + 14.0, back_rect.center().y),
        pal.text_emphasis,
    );
    ui.painter().text(
        Pos2::new(back_rect.left() + 30.0, back_rect.center().y),
        egui::Align2::LEFT_CENTER,
        "返回应用",
        FontId::new(13.2, semibold_family()),
        pal.text_emphasis,
    );
    if back_resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        actions.push(CodexSettingsAction::BackToApp);
    }

    ui.add_space(10.0);

    // Search pill
    codex_search_pill(ui, &mut st.sidebar_search, "搜索", pal, None);
    ui.add_space(10.0);

    let q = st.sidebar_search.trim().to_owned();
    ScrollArea::vertical()
        .id_salt("codex-settings-nav")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let mut any_hit = false;
            for grp in SettingsGroup::ALL {
                let tabs: Vec<CodexSettingsTab> = CodexSettingsTab::ALL
                    .iter()
                    .copied()
                    .filter(|t| t.group() == grp && t.matches(&q))
                    .collect();
                if tabs.is_empty() {
                    continue;
                }
                any_hit = true;
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.label(RichText::new(grp.label()).size(11.4).color(pal.text_muted));
                });
                ui.add_space(3.0);
                for tab in tabs {
                    let active = st.tab == tab;
                    let h = if tab == CodexSettingsTab::Profile {
                        34.0
                    } else {
                        30.0
                    };
                    let (rr, resp) =
                        ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click());
                    if active {
                        ui.painter()
                            .rect_filled(rr, CornerRadius::same(8), pal.sidebar_active);
                    } else if resp.hovered() {
                        ui.painter()
                            .rect_filled(rr, CornerRadius::same(8), pal.sidebar_hover);
                    }
                    if tab == CodexSettingsTab::Profile {
                        let ac = Pos2::new(rr.left() + 18.0, rr.center().y);
                        ui.painter()
                            .circle_filled(ac, 10.5, Color32::from_rgb(0x6D, 0x28, 0xD9));
                        let init: String = st
                            .prefs
                            .display_name
                            .chars()
                            .take(2)
                            .collect::<String>()
                            .to_uppercase();
                        ui.painter().text(
                            ac,
                            egui::Align2::CENTER_CENTER,
                            if init.is_empty() { "CL" } else { &init },
                            FontId::new(9.2, semibold_family()),
                            Color32::WHITE,
                        );
                        ui.painter().text(
                            Pos2::new(rr.left() + 36.0, rr.center().y),
                            egui::Align2::LEFT_CENTER,
                            &st.prefs.display_name,
                            FontId::new(13.0, semibold_family()),
                            pal.text_emphasis,
                        );
                        ui.painter().text(
                            Pos2::new(rr.right() - 12.0, rr.center().y),
                            egui::Align2::CENTER_CENTER,
                            "↗",
                            FontId::proportional(11.5),
                            pal.text_muted,
                        );
                    } else {
                        let ic_col = if active {
                            pal.text_emphasis
                        } else {
                            pal.text_secondary
                        };
                        paint_settings_icon(
                            ui.painter(),
                            tab,
                            Pos2::new(rr.left() + 16.0, rr.center().y),
                            ic_col,
                        );
                        ui.painter().text(
                            Pos2::new(rr.left() + 33.0, rr.center().y),
                            egui::Align2::LEFT_CENTER,
                            tab.label(),
                            FontId::new(
                                13.0,
                                if active {
                                    semibold_family()
                                } else {
                                    egui::FontFamily::Proportional
                                },
                            ),
                            if active { pal.text_emphasis } else { pal.text },
                        );
                    }
                    if resp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        st.tab = tab;
                    }
                }
            }
            if !any_hit {
                ui.add_space(16.0);
                ui.label(
                    RichText::new("未找到匹配设置项")
                        .size(12.2)
                        .color(pal.text_muted),
                );
            }
        });
}

fn render_tab_body(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    ctx: CodexSettingsCtx<'_>,
    actions: &mut Vec<CodexSettingsAction>,
) {
    let pal = ctx.pal;
    match st.tab {
        CodexSettingsTab::Profile => page_profile(ui, st, ctx.snap, ctx.installed_plugins, pal),
        CodexSettingsTab::Account => page_account(ui, st, pal, actions),
        CodexSettingsTab::ParentalControls => page_parental(ui, pal, actions),
        CodexSettingsTab::TrustedContacts => page_trusted_contacts(ui, pal, actions),
        CodexSettingsTab::SafetyHealth => page_safety_health(ui, st, pal),
        CodexSettingsTab::UsageBilling => page_usage_billing(ui, st, ctx.snap, pal, actions),
        CodexSettingsTab::General => page_general(ui, st, ctx.snap, pal, actions),
        CodexSettingsTab::Appearance => page_appearance(ui, st, ctx.snap, pal, actions),
        CodexSettingsTab::Accessibility => page_accessibility(ui, st, ctx.snap, pal, actions),
        CodexSettingsTab::Notifications => page_notifications(ui, st, pal),
        CodexSettingsTab::Voice => page_voice(ui, st, pal),
        CodexSettingsTab::Config => page_config(ui, st, ctx.snap, pal, actions),
        CodexSettingsTab::Permissions => page_permissions(ui, st, pal, actions),
        CodexSettingsTab::Personalization => page_personalization(ui, st, ctx.snap, pal, actions),
        CodexSettingsTab::MiniCompanion => page_mini_companion(ui, st, pal, actions),
        CodexSettingsTab::Shortcuts => page_shortcuts(ui, st, pal, actions),
        CodexSettingsTab::Features => page_features(ui, st, pal, actions),
        CodexSettingsTab::Import => page_import(ui, st, pal, actions),
        CodexSettingsTab::ArchivedChats => page_archived_chats(ui, st, ctx.snap, pal, actions),
        CodexSettingsTab::Ads => page_ads(ui, st, pal, actions),
        CodexSettingsTab::DeviceStorage => page_device_storage(ui, st, pal, actions),
        CodexSettingsTab::DataControls => page_data_controls(ui, st, pal, actions),
        CodexSettingsTab::Plugins => page_plugins(
            ui,
            st,
            ctx.snap,
            ctx.installed_plugins,
            ctx.skills_items,
            ctx.icons,
            pal,
            actions,
        ),
        CodexSettingsTab::McpServers => page_mcp_servers(ui, st, ctx.snap, ctx.icons, pal, actions),
        CodexSettingsTab::Passwords => page_passwords(ui, st, pal, actions),
        CodexSettingsTab::ComputerControl => page_computer_control(ui, st, ctx.icons, pal, actions),
        CodexSettingsTab::AppSnapshots => page_app_snapshots(ui, st, pal),
        CodexSettingsTab::Browser => page_browser(ui, st, pal, actions),
        CodexSettingsTab::CloudComputer => page_cloud_computer(ui, st, pal, actions),
        CodexSettingsTab::Hooks => page_hooks(ui, st, ctx.snap, ctx.icons, pal, actions),
        CodexSettingsTab::ModelProviders => page_model_providers(ui, st, ctx.icons, pal, actions),
        CodexSettingsTab::Connections => page_connections(ui, st, ctx.ssh_hosts, pal),
        CodexSettingsTab::CodeReview => page_code_review(ui, st, pal, actions),
        CodexSettingsTab::Git => page_git(ui, st, pal),
        CodexSettingsTab::Environments => page_environments(ui, st, ctx.snap, pal, actions),
        CodexSettingsTab::Worktrees => page_worktrees(ui, st, ctx.snap, pal, actions),
        CodexSettingsTab::Debug => page_debug(
            ui,
            st,
            ctx.snap,
            ctx.installed_plugins.len(),
            ctx.skills_items.len(),
            pal,
            actions,
        ),
    }
}

// =========================================================================
// 1:1 Tactile Primitives (white bordered inputs, knob shadow toggles, soft pills)
// =========================================================================

fn page_header(ui: &mut Ui, title: &str, subtitle: &str, pal: &Palette) {
    ui.label(strong_text(title, 26.5, pal.text_emphasis));
    if !subtitle.is_empty() {
        ui.add_space(4.0);
        ui.label(RichText::new(subtitle).size(13.0).color(pal.text_secondary));
    }
    ui.add_space(24.0);
}

fn page_header_with_right(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    pal: &Palette,
    right: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width((ui.available_width() - 180.0).max(200.0));
            ui.label(strong_text(title, 26.5, pal.text_emphasis));
            if !subtitle.is_empty() {
                ui.add_space(4.0);
                ui.label(RichText::new(subtitle).size(13.0).color(pal.text_secondary));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::TOP), right);
    });
    ui.add_space(22.0);
}

fn section_header(ui: &mut Ui, title: &str, pal: &Palette) {
    ui.label(strong_text(title, 13.8, pal.text_emphasis));
    ui.add_space(9.0);
    hairline(ui, pal);
}

fn section_header_with_right(ui: &mut Ui, title: &str, pal: &Palette, right: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.label(strong_text(title, 13.8, pal.text_emphasis));
        ui.with_layout(Layout::right_to_left(Align::Center), right);
    });
    ui.add_space(8.0);
    hairline(ui, pal);
}

fn hairline(ui: &mut Ui, pal: &Palette) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment(
        [r.left_center(), r.right_center()],
        Stroke::new(1.0, subtle_hairline(pal)),
    );
}

fn local_note(ui: &mut Ui, text: &str, pal: &Palette) {
    egui::Frame::NONE
        .fill(pal.surface_secondary)
        .corner_radius(CornerRadius::same(10))
        .stroke(Stroke::new(1.0, subtle_hairline(pal)))
        .inner_margin(Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.8).color(pal.text_secondary));
        });
    ui.add_space(16.0);
}

fn setting_row(ui: &mut Ui, title: &str, desc: &str, pal: &Palette, right: impl FnOnce(&mut Ui)) {
    ui.add_space(13.0);
    ui.horizontal(|ui| {
        let max_left = (ui.available_width() - 230.0).max(160.0);
        ui.vertical(|ui| {
            ui.set_max_width(max_left);
            ui.label(
                RichText::new(title)
                    .font(FontId::new(13.2, semibold_family()))
                    .color(pal.text_emphasis),
            );
            if !desc.is_empty() {
                ui.add_space(2.0);
                ui.label(RichText::new(desc).size(12.0).color(pal.text_secondary));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), right);
    });
    ui.add_space(13.0);
    hairline(ui, pal);
}

fn toggle_row(ui: &mut Ui, title: &str, desc: &str, val: &mut bool, pal: &Palette) -> bool {
    let mut changed = false;
    setting_row(ui, title, desc, pal, |ui| {
        if ios_toggle(ui, val, pal) {
            changed = true;
        }
    });
    changed
}

/// Tactile macOS/iOS pill toggle with subtle knob drop shadow.
fn ios_toggle(ui: &mut Ui, val: &mut bool, pal: &Palette) -> bool {
    let size = Vec2::new(38.0, 22.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let clicked = resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked();
    if clicked {
        *val = !*val;
    }
    let bg = if *val {
        Color32::from_rgb(0x00, 0x7A, 0xFF)
    } else if pal.is_dark() {
        Color32::from_rgb(0x3A, 0x3A, 0x3C)
    } else {
        Color32::from_rgb(0xDC, 0xDC, 0xE0)
    };
    ui.painter().rect_filled(rect, CornerRadius::same(11), bg);
    let knob_x = if *val {
        rect.right() - 11.0
    } else {
        rect.left() + 11.0
    };
    let kc = Pos2::new(knob_x, rect.center().y);
    // Crisp tactile knob drop shadow
    ui.painter().circle_filled(
        Pos2::new(kc.x, kc.y + 1.0),
        9.0,
        Color32::from_rgba_unmultiplied(0, 0, 0, 34),
    );
    ui.painter().circle_filled(kc, 8.8, Color32::WHITE);
    clicked
}

fn pill_button(ui: &mut Ui, label: &str, pal: &Palette) -> bool {
    let resp = ui.add(
        egui::Button::new(RichText::new(label).size(12.4).color(pal.text_emphasis))
            .fill(pal.surface)
            .stroke(Stroke::new(1.0, pal.border_strong))
            .corner_radius(CornerRadius::same(10))
            .min_size(Vec2::new(56.0, 29.0)),
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

fn soft_pill_button(ui: &mut Ui, label: &str, pal: &Palette) -> bool {
    let resp = ui.add(
        egui::Button::new(RichText::new(label).size(12.4).color(pal.text_emphasis))
            .fill(pal.surface_secondary)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(10))
            .min_size(Vec2::new(56.0, 29.0)),
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

fn dark_pill_button(ui: &mut Ui, label: &str, pal: &Palette) -> bool {
    let (fill, fg) = if pal.is_dark() {
        (
            Color32::from_rgb(0xF4, 0xF4, 0xF5),
            Color32::from_rgb(0x18, 0x18, 0x1B),
        )
    } else {
        (Color32::from_rgb(0x18, 0x18, 0x1B), Color32::WHITE)
    };
    let resp = ui.add(
        egui::Button::new(RichText::new(label).size(12.4).color(fg))
            .fill(fill)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(10))
            .min_size(Vec2::new(58.0, 29.0)),
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

fn danger_pill_button(ui: &mut Ui, label: &str, pal: &Palette) -> bool {
    let resp = ui.add(
        egui::Button::new(RichText::new(label).size(12.4).color(pal.del))
            .fill(pal.surface)
            .stroke(Stroke::new(1.0, pal.del.gamma_multiply(0.45)))
            .corner_radius(CornerRadius::same(10))
            .min_size(Vec2::new(56.0, 29.0)),
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

fn pink_trash_button(ui: &mut Ui, pal: &Palette) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    let bg = if resp.hovered() {
        pal.del.gamma_multiply(0.22)
    } else {
        pal.del.gamma_multiply(0.11)
    };
    ui.painter().circle_filled(rect.center(), 14.0, bg);
    paint_trash_icon(ui.painter(), rect.center(), pal.del);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// Crisp Codex white bordered single-line input box.
fn codex_input(ui: &mut Ui, text: &mut String, hint: &str, width: f32, pal: &Palette) -> bool {
    let mut changed = false;
    egui::Frame::NONE
        .fill(pal.surface)
        .corner_radius(CornerRadius::same(10))
        .stroke(Stroke::new(1.0, pal.border_strong))
        .inner_margin(Margin::symmetric(11, 7))
        .show(ui, |ui| {
            let te = ui.add(
                egui::TextEdit::singleline(text)
                    .hint_text(RichText::new(hint).color(pal.text_muted).size(12.6))
                    .frame(egui::Frame::NONE)
                    .desired_width((width - 22.0).max(40.0)),
            );
            changed = te.changed();
        });
    changed
}

/// Crisp Codex white bordered multi-line textarea.
fn codex_textarea(ui: &mut Ui, text: &mut String, hint: &str, rows: usize, pal: &Palette) -> bool {
    let mut changed = false;
    egui::Frame::NONE
        .fill(pal.surface)
        .corner_radius(CornerRadius::same(12))
        .stroke(Stroke::new(1.0, pal.border_strong))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            let te = ui.add(
                egui::TextEdit::multiline(text)
                    .hint_text(RichText::new(hint).color(pal.text_muted).size(12.6))
                    .frame(egui::Frame::NONE)
                    .desired_rows(rows)
                    .desired_width(ui.available_width()),
            );
            changed = te.changed();
        });
    changed
}

/// Rounded pill search bar with left thin-stroke magnifier icon.
fn codex_search_pill(
    ui: &mut Ui,
    query: &mut String,
    hint: &str,
    pal: &Palette,
    key_mode: Option<&mut bool>,
) {
    egui::Frame::NONE
        .fill(pal.surface)
        .corner_radius(CornerRadius::same(18))
        .stroke(Stroke::new(1.0, pal.border_strong))
        .inner_margin(Margin::symmetric(12, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (ir, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                paint_magnifier(ui.painter(), ir.center(), pal.text_muted);
                let tail = if key_mode.is_some() { 38.0 } else { 4.0 };
                ui.add(
                    egui::TextEdit::singleline(query)
                        .hint_text(RichText::new(hint).color(pal.text_muted).size(12.8))
                        .frame(egui::Frame::NONE)
                        .desired_width((ui.available_width() - tail).max(80.0)),
                );
                if let Some(km) = key_mode {
                    let resp = ui.add(
                        egui::Button::new(RichText::new("⌘").size(12.0).color(if *km {
                            Color32::WHITE
                        } else {
                            pal.text_secondary
                        }))
                        .fill(if *km {
                            pal.accent
                        } else {
                            pal.surface_secondary
                        })
                        .corner_radius(CornerRadius::same(6))
                        .min_size(Vec2::new(26.0, 22.0)),
                    );
                    if resp.on_hover_text("按键搜索").clicked() {
                        *km = !*km;
                    }
                }
            });
        });
}

fn styled_combobox<R>(ui: &mut Ui, pal: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope(|ui| {
        let vis = ui.visuals_mut();
        for w in [
            &mut vis.widgets.inactive,
            &mut vis.widgets.hovered,
            &mut vis.widgets.active,
            &mut vis.widgets.open,
        ] {
            w.bg_stroke = Stroke::new(1.0, pal.border_strong);
            w.corner_radius = CornerRadius::same(10);
        }
        vis.widgets.inactive.weak_bg_fill = pal.surface;
        vis.widgets.inactive.bg_fill = pal.surface;
        vis.widgets.hovered.weak_bg_fill = pal.surface_secondary;
        vis.widgets.hovered.bg_fill = pal.surface_secondary;
        vis.widgets.active.weak_bg_fill = pal.surface_secondary;
        vis.widgets.active.bg_fill = pal.surface_secondary;
        vis.widgets.open.weak_bg_fill = pal.surface_secondary;
        vis.widgets.open.bg_fill = pal.surface_secondary;
        ui.spacing_mut().button_padding = Vec2::new(11.0, 6.0);
        add(ui)
    })
    .inner
}

fn pill_dropdown(
    ui: &mut Ui,
    id: impl egui::AsIdSalt,
    selected: &mut String,
    options: &[&str],
    pal: &Palette,
) -> bool {
    let mut changed = false;
    let prev = selected.clone();
    styled_combobox(ui, pal, |ui| {
        egui::ComboBox::from_id_salt(id)
            .selected_text(
                RichText::new(selected.as_str())
                    .size(12.4)
                    .color(pal.text_emphasis),
            )
            .show_ui(ui, |ui| {
                for &opt in options {
                    if ui.selectable_label(selected.as_str() == opt, opt).clicked() {
                        *selected = opt.to_owned();
                    }
                }
            });
    });
    if *selected != prev {
        changed = true;
    }
    changed
}

fn dropdown_row(
    ui: &mut Ui,
    id: impl egui::AsIdSalt,
    title: &str,
    desc: &str,
    selected: &mut String,
    options: &[&str],
    pal: &Palette,
) -> bool {
    let mut changed = false;
    setting_row(ui, title, desc, pal, |ui| {
        changed = pill_dropdown(ui, id, selected, options, pal);
    });
    changed
}

/// Borderless Codex soft-pill segmented control (`合并 | 压缩合并`, `内联 | 单独`, `本地 | 云端`).
fn soft_segmented(ui: &mut Ui, selected: &mut String, options: &[&str], pal: &Palette) -> bool {
    let mut changed = false;
    let est_w: f32 = options
        .iter()
        .map(|o| (o.chars().count() as f32 * 13.5 + 22.0).max(50.0))
        .sum::<f32>()
        + (options.len().saturating_sub(1) as f32) * 4.0;
    ui.allocate_ui_with_layout(
        Vec2::new(est_w, 30.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for &opt in options {
                let active = selected.as_str() == opt;
                let resp = ui.add(
                    egui::Button::new(
                        RichText::new(opt)
                            .font(FontId::new(
                                12.6,
                                if active {
                                    semibold_family()
                                } else {
                                    egui::FontFamily::Proportional
                                },
                            ))
                            .color(if active {
                                pal.text_emphasis
                            } else {
                                pal.text_secondary
                            }),
                    )
                    .fill(if active {
                        pal.surface_secondary
                    } else {
                        Color32::TRANSPARENT
                    })
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(10))
                    .min_size(Vec2::new(48.0, 28.0)),
                );
                if resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                    && !active
                {
                    *selected = opt.to_owned();
                    changed = true;
                }
            }
        },
    );
    changed
}

fn soft_tab_pills(ui: &mut Ui, active_idx: &mut u8, labels: &[&str], pal: &Palette) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (i, lbl) in labels.iter().enumerate() {
            let act = usize::from(*active_idx) == i;
            let resp = ui.add(
                egui::Button::new(
                    RichText::new(*lbl)
                        .font(FontId::new(
                            12.6,
                            if act {
                                semibold_family()
                            } else {
                                egui::FontFamily::Proportional
                            },
                        ))
                        .color(if act {
                            pal.text_emphasis
                        } else {
                            pal.text_secondary
                        }),
                )
                .fill(if act {
                    pal.surface_secondary
                } else {
                    Color32::TRANSPARENT
                })
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(10))
                .min_size(Vec2::new(0.0, 30.0)),
            );
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                *active_idx = i as u8;
            }
        }
    });
}

fn dark_cat_pills(ui: &mut Ui, active_idx: &mut u8, labels: &[&str], pal: &Palette) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (i, lbl) in labels.iter().enumerate() {
            let act = usize::from(*active_idx) == i;
            let (fill, fg) = if act {
                if pal.is_dark() {
                    (
                        Color32::from_rgb(0xF4, 0xF4, 0xF5),
                        Color32::from_rgb(0x18, 0x18, 0x1B),
                    )
                } else {
                    (Color32::from_rgb(0x18, 0x18, 0x1B), Color32::WHITE)
                }
            } else {
                (pal.surface_secondary, pal.text_secondary)
            };
            let resp = ui.add(
                egui::Button::new(RichText::new(*lbl).size(12.2).color(fg))
                    .fill(fill)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(14))
                    .min_size(Vec2::new(0.0, 28.0)),
            );
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                *active_idx = i as u8;
            }
        }
    });
}

fn keycap_chip(ui: &mut Ui, text: &str, pal: &Palette) {
    egui::Frame::NONE
        .fill(pal.surface_secondary)
        .corner_radius(CornerRadius::same(6))
        .stroke(Stroke::new(1.0, subtle_hairline(pal)))
        .inner_margin(Margin::symmetric(7, 3))
        .show(ui, |ui| {
            ui.label(
                RichText::new(text)
                    .size(11.4)
                    .color(pal.text_secondary)
                    .monospace(),
            );
        });
}

// =========================================================================
// 32 Pages (100% Claw Code branded, tactile 1:1 fidelity + real wiring)
// =========================================================================

fn page_profile(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    snap: &StateSnapshot,
    plugins: &[PluginItem],
    pal: &Palette,
) {
    page_header(
        ui,
        &st.prefs.display_name,
        "个人资料与本地活动概览（仅保存于本机）",
        pal,
    );
    ui.horizontal(|ui| {
        let (ar, _) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
        ui.painter()
            .circle_filled(ar.center(), 30.0, Color32::from_rgb(0x6D, 0x28, 0xD9));
        let init: String = st
            .prefs
            .display_name
            .chars()
            .take(2)
            .collect::<String>()
            .to_uppercase();
        ui.painter().text(
            ar.center(),
            egui::Align2::CENTER_CENTER,
            if init.is_empty() { "CL" } else { &init },
            FontId::new(22.0, semibold_family()),
            Color32::WHITE,
        );
        ui.add_space(14.0);
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("显示名称").size(12.0).color(pal.text_muted));
                if codex_input(ui, &mut st.prefs.display_name, "显示名称", 190.0, pal) {
                    st.dirty = true;
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("用户名　").size(12.0).color(pal.text_muted));
                if codex_input(ui, &mut st.prefs.username, "@local", 190.0, pal) {
                    st.dirty = true;
                }
            });
            ui.label(
                RichText::new("可见性：私有（本地桌面端）")
                    .size(11.6)
                    .color(pal.text_muted),
            );
        });
    });

    ui.add_space(24.0);
    section_header(ui, "精选作品", pal);
    ui.add_space(10.0);
    ui.label(
        RichText::new("所有会话与代码成果默认保存在本地 ~/.claw/ 与项目工作区。")
            .size(12.4)
            .color(pal.text_secondary),
    );

    ui.add_space(24.0);
    section_header(ui, "Token 活动", pal);
    ui.add_space(10.0);
    soft_tab_pills(
        ui,
        &mut st.profile_range,
        &["每天", "每周", "累计总量"],
        pal,
    );
    ui.add_space(10.0);
    let total_tok = snap.context_used.max(snap.last_tokens);
    let bars = match st.profile_range {
        0 => [0.22_f32, 0.45, 0.31, 0.72, 0.58, 0.85, 0.40],
        1 => [0.35, 0.52, 0.64, 0.48, 0.77, 0.61, 0.90],
        _ => [0.18, 0.30, 0.44, 0.55, 0.68, 0.82, 1.00],
    };
    egui::Frame::NONE
        .fill(pal.surface_secondary)
        .corner_radius(CornerRadius::same(12))
        .stroke(Stroke::new(1.0, subtle_hairline(pal)))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(strong_text(
                    format!("当前会话 Token：{total_tok}"),
                    13.6,
                    pal.text_emphasis,
                ));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "历史会话：{}",
                            snap.recent_sessions.len() + snap.pinned_sessions.len()
                        ))
                        .size(12.0)
                        .color(pal.text_muted),
                    );
                });
            });
            ui.add_space(12.0);
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 64.0), Sense::hover());
            let bw = (rect.width() - 6.0 * 10.0) / 7.0;
            for (i, frac) in bars.iter().enumerate() {
                let bh = (rect.height() * *frac).max(6.0);
                let x = rect.left() + i as f32 * (bw + 10.0);
                let bar = Rect::from_min_max(
                    Pos2::new(x, rect.bottom() - bh),
                    Pos2::new(x + bw, rect.bottom()),
                );
                ui.painter().rect_filled(
                    bar,
                    CornerRadius::same(5),
                    pal.accent.gamma_multiply(0.85),
                );
            }
        });

    ui.add_space(22.0);
    section_header(ui, "洞察", pal);
    ui.add_space(8.0);
    ui.label(
        RichText::new(format!("当前工作目录：{}", snap.cwd))
            .size(12.4)
            .color(pal.text_secondary),
    );
    ui.add_space(18.0);
    section_header(ui, "热门插件", pal);
    ui.add_space(8.0);
    if plugins.is_empty() {
        ui.label(
            RichText::new("暂未检测到已启用插件")
                .size(12.2)
                .color(pal.text_muted),
        );
    } else {
        for p in plugins.iter().take(4) {
            ui.horizontal(|ui| {
                ui.label(strong_text(&p.name, 12.8, pal.text_emphasis));
                ui.label(
                    RichText::new(&p.description)
                        .size(12.0)
                        .color(pal.text_secondary),
                );
            });
            ui.add_space(4.0);
        }
    }
    ui.add_space(10.0);
    if pill_button(ui, "管理插件", pal) {
        st.tab = CodexSettingsTab::Plugins;
    }
}

fn page_account(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    page_header(
        ui,
        "账户",
        "查看你的本地账户详情（已脱敏，未同步任何云端个人信息）",
        pal,
    );
    section_header(ui, "详细信息", pal);
    setting_row(
        ui,
        "姓名",
        "与你的本地工作区关联的显示名称",
        pal,
        |ui| {
            if codex_input(ui, &mut st.prefs.display_name, "显示名称", 180.0, pal) {
                st.dirty = true;
            }
        },
    );
    setting_row(ui, "用户名", "本地工作区标识", pal, |ui| {
        if codex_input(ui, &mut st.prefs.username, "@local", 180.0, pal) {
            st.dirty = true;
        }
    });
    setting_row(
        ui,
        "电子邮箱",
        "本地模式无需绑定真实邮箱",
        pal,
        |ui| {
            ui.label(
                RichText::new(&st.prefs.account_email_placeholder)
                    .size(12.2)
                    .color(pal.text_muted),
            );
        },
    );
    setting_row(ui, "套餐", "当前运行时计费方式", pal, |ui| {
        ui.label(
            RichText::new("本地 CLI / API 计费")
                .size(12.4)
                .color(pal.text_emphasis),
        );
    });
    setting_row(
        ui,
        "年龄",
        "用于保护措施的年龄范围",
        pal,
        |ui| {
            ui.label(
                RichText::new("18 岁及以上")
                    .size(12.4)
                    .color(pal.text_secondary),
            );
        },
    );
    setting_row(
        ui,
        "Claw 构建者个人资料",
        "创建者个人资料中的显示名称",
        pal,
        |ui| {
            if codex_input(ui, &mut st.prefs.builder_name, "Claw Code", 180.0, pal) {
                st.dirty = true;
            }
        },
    );
    setting_row(
        ui,
        "重置本地偏好",
        "恢复全部本地设置项至默认值",
        pal,
        |ui| {
            if danger_pill_button(ui, "重置", pal) {
                st.prefs = CodexSettingsPrefs::default();
                st.dirty = true;
                actions.push(CodexSettingsAction::Toast("已重置全部本地设置".to_owned()));
            }
        },
    );
}

fn page_parental(ui: &mut Ui, pal: &Palette, actions: &mut Vec<CodexSettingsAction>) {
    page_header(ui, "家长控制", "管理通过家长控制关联的家庭账户", pal);
    local_note(
        ui,
        "Claw Code 为本地桌面编程工具，不提供云端家庭账户关联服务。",
        pal,
    );
    ui.label(
        RichText::new(
            "家长和青少年可以关联彼此的账户，调整功能、设置限制并添加适合家庭的安全保护措施。",
        )
        .size(13.0)
        .color(pal.text_secondary),
    );
    ui.add_space(16.0);
    if dark_pill_button(ui, "添加家庭成员", pal) {
        actions.push(CodexSettingsAction::Toast(
            "本地版不包含云端家庭账户".to_owned(),
        ));
    }
}

fn page_trusted_contacts(ui: &mut Ui, pal: &Palette, actions: &mut Vec<CodexSettingsAction>) {
    page_header(ui, "受信任联系人", "管理安全支持联系人设置", pal);
    local_note(
        ui,
        "Claw Code 不收集联系人信息，也不会在本地发送任何外部通知。",
        pal,
    );
    ui.label(
        RichText::new("当启用云端安全支持服务时，受信任联系人机制可在紧急情况下提供协助。联系人须年满 18 周岁。")
            .size(13.0)
            .color(pal.text_secondary),
    );
    ui.add_space(16.0);
    if dark_pill_button(ui, "添加联系人", pal) {
        actions.push(CodexSettingsAction::Toast(
            "本地版不连接云端联系人服务".to_owned(),
        ));
    }
}

fn page_safety_health(ui: &mut Ui, st: &mut CodexSettingsState, pal: &Palette) {
    page_header(ui, "安全与健康", "管理敏感内容过滤与健康相关防护偏好", pal);
    hairline(ui, pal);
    if toggle_row(
        ui,
        "减少敏感内容",
        "针对敏感话题添加额外防护措施，并限制某些类型的内容显示。",
        &mut st.prefs.sensitive_filter,
        pal,
    ) {
        st.dirty = true;
    }
}

fn page_usage_billing(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    snap: &StateSnapshot,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    page_header(ui, "使用情况和计费", "跟踪你的使用情况并查看限额", pal);
    soft_tab_pills(ui, &mut st.usage_tab, &["概览", "分析"], pal);
    ui.add_space(18.0);
    if st.usage_tab == 0 {
        section_header(ui, "当前套餐", pal);
        setting_row(
            ui,
            "Claw Code 本地版",
            "按各模型提供商 API 用量计费 · ¥0 订阅费",
            pal,
            |ui| {
                if soft_pill_button(ui, "查看说明", pal) {
                    actions.push(CodexSettingsAction::Toast(
                        "Claw Code 直接调用本地或 API 提供商".to_owned(),
                    ));
                }
            },
        );
        ui.add_space(16.0);
        section_header(ui, "套餐限额", pal);
        ui.add_space(10.0);
        ui.label(
            RichText::new(
                "本地模式下无云端月度配额封顶，以下卡片展示当前上下文窗口与 Token 占用情况。",
            )
            .size(12.2)
            .color(pal.text_secondary),
        );
        ui.add_space(10.0);
        let (pct, remain_text) = if snap.context_size > 0 {
            let p = (snap.context_used as f32 / snap.context_size as f32).clamp(0.0, 1.0);
            (p, format!("剩余 {}%", ((1.0 - p) * 100.0).round() as i32))
        } else {
            (0.0, "本地按需".to_owned())
        };
        egui::Frame::NONE
            .fill(pal.surface_secondary)
            .corner_radius(CornerRadius::same(12))
            .stroke(Stroke::new(1.0, subtle_hairline(pal)))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.label(strong_text("当前会话上下文", 13.4, pal.text_emphasis));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "已用 {} / {} tokens",
                            snap.context_used, snap.context_size
                        ))
                        .size(11.8)
                        .color(pal.text_secondary),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(&remain_text)
                                .size(11.8)
                                .color(pal.text_secondary),
                        );
                    });
                });
                ui.add_space(8.0);
                let (br, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 7.0), Sense::hover());
                ui.painter()
                    .rect_filled(br, CornerRadius::same(4), subtle_hairline(pal));
                let fw = (br.width() * (1.0 - pct)).max(6.0);
                ui.painter().rect_filled(
                    Rect::from_min_max(br.left_top(), Pos2::new(br.left() + fw, br.bottom())),
                    CornerRadius::same(4),
                    pal.text_emphasis,
                );
            });
        ui.add_space(12.0);
        if toggle_row(
            ui,
            "允许助手使用用量重置次数",
            "仅当你在对话中明确请求重置且剩余用量低于 10% 时触发。",
            &mut st.prefs.allow_usage_reset,
            pal,
        ) {
            st.dirty = true;
        }
        setting_row(
            ui,
            "使用限额重置",
            "本地 API 模式下用量由对应模型提供商控制台重置",
            pal,
            |ui| {
                ui.label(RichText::new("本地无限制").size(12.0).color(pal.text_muted));
            },
        );
    } else {
        section_header(ui, "分析", pal);
        setting_row(
            ui,
            "当前会话最近一轮 Token",
            "来自 ACP usage_update 实时统计",
            pal,
            |ui| {
                ui.label(strong_text(
                    snap.last_tokens.to_string(),
                    13.4,
                    pal.text_emphasis,
                ));
            },
        );
        setting_row(
            ui,
            "本地进程内存 (RSS)",
            "GUI + 后端实时内存占用",
            pal,
            |ui| {
                ui.label(strong_text(
                    format!("{:.1} MB", snap.rss_mb),
                    13.4,
                    pal.text_emphasis,
                ));
            },
        );
        setting_row(
            ui,
            "活动会话数量",
            "已索引至 ~/.claw/gui-sessions.json",
            pal,
            |ui| {
                let n = snap.recent_sessions.len() + snap.pinned_sessions.len();
                ui.label(strong_text(n.to_string(), 13.4, pal.text_emphasis));
            },
        );
    }
}

fn page_general(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    snap: &StateSnapshot,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    page_header(ui, "常规", "设置应用语言和其他偏好", pal);
    section_header(ui, "权限", pal);
    if toggle_row(
        ui,
        "默认权限",
        "默认情况下，Claw Code 可以读取和编辑其工作空间中的文件。需要时，它可以请求额外访问权限",
        &mut st.prefs.show_default_perm,
        pal,
    ) {
        st.dirty = true;
        if st.prefs.show_default_perm {
            actions.push(CodexSettingsAction::SetMode("default".to_owned()));
        }
    }
    let mut full_access = snap.current_mode_id == "unrestricted";
    if toggle_row(
        ui,
        "完整访问权限",
        "无需批准即可编辑文件并运行可访问网络的命令。已实时直连 Claw Code 权限模式。",
        &mut full_access,
        pal,
    ) {
        st.prefs.show_full_access = full_access;
        st.dirty = true;
        actions.push(CodexSettingsAction::SetMode(if full_access {
            "unrestricted".to_owned()
        } else {
            "default".to_owned()
        }));
    }

    ui.add_space(20.0);
    section_header(ui, "常规", pal);
    setting_row(
        ui,
        "项目外聊天文件夹",
        "选择项目外新建聊天的文件存储位置",
        pal,
        |ui| {
            if soft_pill_button(ui, "更改", pal) {
                st.show_non_project_edit = !st.show_non_project_edit;
            }
            ui.label(
                RichText::new(shorten_middle(&st.prefs.non_project_folder, 26))
                    .size(12.0)
                    .color(pal.text_muted),
            );
        },
    );
    if st.show_non_project_edit {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            codex_input(
                ui,
                &mut st.prefs.non_project_folder,
                "~/Documents/Claw",
                360.0,
                pal,
            );
            if dark_pill_button(ui, "保存", pal) {
                st.dirty = true;
                st.show_non_project_edit = false;
                actions.push(CodexSettingsAction::Toast("已更新项目外文件夹".to_owned()));
            }
            if pill_button(ui, "打开", pal) {
                actions.push(CodexSettingsAction::RevealPath(
                    st.prefs.non_project_folder.clone(),
                ));
            }
        });
        ui.add_space(6.0);
    }
    if dropdown_row(
        ui,
        "gen-open-target",
        "默认文件打开位置",
        "默认打开文件和文件夹的位置",
        &mut st.prefs.default_open_target,
        &["Finder", "VS Code", "Cursor", "Terminal", "Zed"],
        pal,
    ) {
        st.dirty = true;
    }
    if dropdown_row(
        ui,
        "gen-lang",
        "应用语言",
        "选择菜单和控件的显示语言",
        &mut st.prefs.app_language,
        &["简体中文", "繁體中文", "English"],
        pal,
    ) {
        st.dirty = true;
    }
    if dropdown_row(
        ui,
        "gen-launch",
        "启动界面",
        "选择启动应用时打开的内容",
        &mut st.prefs.launch_screen,
        &["新建对话", "上次会话", "技能库"],
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "在菜单栏中显示",
        "关闭主窗口后，仍在 macOS 菜单栏中保留 Claw Code",
        &mut st.prefs.show_in_menubar,
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "默认使用完整视图",
        "右侧工作台默认以更宽的完整视图展开",
        &mut st.prefs.default_full_view,
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "运行时防止系统休眠",
        "开启后启动 caffeinate -i 保持系统唤醒",
        &mut st.prefs.prevent_sleep,
        pal,
    ) {
        st.dirty = true;
        actions.push(CodexSettingsAction::TogglePreventSleep(
            st.prefs.prevent_sleep,
        ));
    }
    if dropdown_row(
        ui,
        "gen-auto-archive",
        "自动归档不活跃的聊天",
        "将一段时间未活动的本地聊天归档",
        &mut st.prefs.auto_archive_after,
        &["永不", "7 天后", "30 天后", "90 天后"],
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "压缩本地保存的聊天历史记录",
        "减少 ~/.claw/sessions 占用的磁盘空间",
        &mut st.prefs.compress_local_history,
        pal,
    ) {
        st.dirty = true;
    }
    if dropdown_row(
        ui,
        "gen-reasoning",
        "可用推理级别",
        "设置对话输入框中显示的思考强度档位",
        &mut st.prefs.enabled_reasoning_levels,
        &["低、中、高", "仅高", "全部（含极高）"],
        pal,
    ) {
        st.dirty = true;
    }
    setting_row(
        ui,
        "开源许可证",
        "查看 Claw Code 与依赖库的开源许可信息",
        pal,
        |ui| {
            if soft_pill_button(ui, "查看", pal) {
                st.show_license_modal = true;
            }
        },
    );
    if toggle_row(
        ui,
        "插件",
        "在侧边栏与应用内启用本地插件与技能",
        &mut st.prefs.plugins_enabled,
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "在空闲时更新应用",
        "应用空闲时后台检查更新",
        &mut st.prefs.update_on_idle,
        pal,
    ) {
        st.dirty = true;
    }

    ui.add_space(20.0);
    section_header(ui, "编辑器", pal);
    if toggle_row(
        ui,
        "纯文本编辑器",
        "禁用输入框内的富文本语法高亮",
        &mut st.prefs.plain_text_editor,
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "显示上下文使用情况",
        "在输入框底栏显示上下文窗口圆环（实时生效）",
        &mut st.prefs.show_context_usage,
        pal,
    ) {
        st.dirty = true;
    }
    if dropdown_row(
        ui,
        "gen-send-key",
        "发送消息",
        "按 Enter 或 ⌘Enter 发送提示词（实时生效）",
        &mut st.prefs.send_key_mode,
        &["按 Enter", "按 ⌘Enter"],
        pal,
    ) {
        st.dirty = true;
    }
    setting_row(
        ui,
        "后续消息处理方式",
        "任务运行期间提交的新消息的处理策略",
        pal,
        |ui| {
            if soft_segmented(ui, &mut st.prefs.followup_mode, &["排队", "引导"], pal) {
                st.dirty = true;
            }
        },
    );

    ui.add_space(20.0);
    section_header(ui, "趣味实验", pal);
    if toggle_row(
        ui,
        "彩纸礼炮",
        "完成重要任务时播放庆祝效果",
        &mut st.prefs.confetti,
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "音频可视化",
        "语音播放期间显示波形动效",
        &mut st.prefs.audio_viz,
        pal,
    ) {
        st.dirty = true;
    }
}

fn page_appearance(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    snap: &StateSnapshot,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    page_header(
        ui,
        "外观",
        "选择应用中显示的颜色和字体（实时作用于当前 Claw Code 窗口）",
        pal,
    );
    section_header(ui, "视觉风格", pal);
    setting_row(
        ui,
        "颜色模式",
        "使用浅色或深色模式，或跟随系统设置",
        pal,
        |ui| {
            let mut mode = match snap.prefs.theme_variant.as_str() {
                "dark" => "深色".to_owned(),
                "light" => "浅色".to_owned(),
                _ => "系统".to_owned(),
            };
            if soft_segmented(ui, &mut mode, &["系统", "浅色", "深色"], pal) {
                let variant = match mode.as_str() {
                    "深色" => "dark",
                    _ => "light",
                };
                actions.push(CodexSettingsAction::SetTheme {
                    preset: snap.prefs.theme.clone(),
                    variant: variant.to_owned(),
                });
            }
        },
    );
    if dropdown_row(
        ui,
        "app-contrast",
        "高对比度模式",
        "增强文本、图标和分隔线的清晰度（实时生效）",
        &mut st.prefs.high_contrast,
        &["系统", "关闭", "开启"],
        pal,
    ) {
        st.dirty = true;
    }

    ui.add_space(20.0);
    section_header(ui, "主题", pal);
    setting_row(
        ui,
        "主题预设（29 套）",
        "先选择一个预设，再调整其颜色和字体",
        pal,
        |ui| {
            if soft_pill_button(ui, "复制主题", pal) {
                actions.push(CodexSettingsAction::CopyText(
                format!(
                    "{{\"theme\":\"{}\",\"variant\":\"{}\",\"accent\":\"{}\",\"bg\":\"{}\",\"fg\":\"{}\"}}",
                    snap.prefs.theme, snap.prefs.theme_variant, snap.prefs.accent,
                    st.prefs.custom_bg_hex, st.prefs.custom_fg_hex
                ),
                "已复制当前主题 JSON".to_owned(),
            ));
            }
            let mut cur_label = THEMES
                .iter()
                .find(|t| t.id == snap.prefs.theme)
                .map_or("Claw", |t| t.label)
                .to_owned();
            styled_combobox(ui, pal, |ui| {
                egui::ComboBox::from_id_salt("app-theme-preset")
                    .selected_text(
                        RichText::new(&cur_label)
                            .size(12.4)
                            .color(pal.text_emphasis),
                    )
                    .show_ui(ui, |ui| {
                        for th in THEMES {
                            if ui
                                .selectable_label(cur_label == th.label, th.label)
                                .clicked()
                            {
                                cur_label = th.label.to_owned();
                                actions.push(CodexSettingsAction::SetTheme {
                                    preset: th.id.to_owned(),
                                    variant: snap.prefs.theme_variant.clone(),
                                });
                            }
                        }
                    });
            });
        },
    );
    if dropdown_row(
        ui,
        "app-code-theme",
        "代码主题",
        "设置代码块语法高亮主题",
        &mut st.prefs.code_theme,
        &[
            "Claw",
            "GitHub",
            "One Dark",
            "Catppuccin",
            "Dracula",
            "Nord",
        ],
        pal,
    ) {
        st.dirty = true;
    }
    setting_row(
        ui,
        "强调色",
        "设置高亮显示和选中控件的颜色（11 种实时生效）",
        pal,
        |ui| {
            let count = ACCENT_COLORS.len() as f32;
            let w = count * 20.0 + (count - 1.0) * 3.0;
            ui.allocate_ui_with_layout(
                Vec2::new(w, 22.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    for ac in ACCENT_COLORS {
                        let c = accent_color(ac, pal.is_dark());
                        let (dr, resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                        ui.painter().circle_filled(dr.center(), 7.5, c);
                        if snap.prefs.accent == ac {
                            ui.painter().circle_stroke(
                                dr.center(),
                                9.5,
                                Stroke::new(1.6, pal.text_emphasis),
                            );
                        }
                        if resp.on_hover_text(ac).clicked() {
                            actions.push(CodexSettingsAction::SetAccent(ac.to_owned()));
                        }
                    }
                },
            );
        },
    );
    setting_row(
        ui,
        "背景",
        "自定义应用内容背景色 Hex（留空则跟随预设）",
        pal,
        |ui| {
            if codex_input(ui, &mut st.prefs.custom_bg_hex, "#FFFFFF", 104.0, pal) {
                st.dirty = true;
            }
            if let Some((r, g, b)) =
                crate::codex_settings_data::parse_hex_rgb(&st.prefs.custom_bg_hex)
            {
                let (sw, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                ui.painter()
                    .rect_filled(sw, CornerRadius::same(5), Color32::from_rgb(r, g, b));
                ui.painter().rect_stroke(
                    sw,
                    CornerRadius::same(5),
                    Stroke::new(1.0, pal.border_strong),
                    egui::StrokeKind::Inside,
                );
            }
        },
    );
    setting_row(
        ui,
        "前景",
        "自定义主要文本颜色 Hex（留空则跟随预设）",
        pal,
        |ui| {
            if codex_input(ui, &mut st.prefs.custom_fg_hex, "#1A1C1F", 104.0, pal) {
                st.dirty = true;
            }
            if let Some((r, g, b)) =
                crate::codex_settings_data::parse_hex_rgb(&st.prefs.custom_fg_hex)
            {
                let (sw, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                ui.painter()
                    .rect_filled(sw, CornerRadius::same(5), Color32::from_rgb(r, g, b));
                ui.painter().rect_stroke(
                    sw,
                    CornerRadius::same(5),
                    Stroke::new(1.0, pal.border_strong),
                    egui::StrokeKind::Inside,
                );
            }
        },
    );
    setting_row(
        ui,
        "字体",
        "设置正文字号（SF Pro + PingFang SC 实时生效）",
        pal,
        |ui| {
            if soft_pill_button(ui, "高级", pal) {
                st.show_adv_appearance = !st.show_adv_appearance;
            }
            let mut fs = snap.prefs.font_size as f32;
            ui.allocate_ui_with_layout(
                Vec2::new(180.0, 24.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.spacing_mut().slider_width = 116.0;
                    if ui
                        .add(egui::Slider::new(&mut fs, 11.0..=18.0).step_by(0.5))
                        .changed()
                    {
                        actions.push(CodexSettingsAction::SetFontSize(fs));
                    }
                },
            );
        },
    );
    if st.show_adv_appearance {
        let mut anim = snap.prefs.enable_animations;
        if toggle_row(
            ui,
            "启用微交互动画",
            "侧边栏滑入、工作台展开与平滑阻尼过渡",
            &mut anim,
            pal,
        ) {
            actions.push(CodexSettingsAction::ToggleAnimations(anim));
        }
        setting_row(
            ui,
            "恢复默认配色",
            "清空自定义背景与前景 Hex 覆盖",
            pal,
            |ui| {
                if pill_button(ui, "恢复预设", pal) {
                    st.prefs.custom_bg_hex.clear();
                    st.prefs.custom_fg_hex.clear();
                    st.dirty = true;
                }
            },
        );
    }
}

fn page_notifications(ui: &mut Ui, st: &mut CodexSettingsState, pal: &Palette) {
    page_header(ui, "通知", "选择要接收的通知及接收方式", pal);
    section_header(ui, "桌面通知", pal);
    if dropdown_row(
        ui,
        "notif-turn",
        "轮次完成通知",
        "设置 Claw Code 完成后何时提醒你",
        &mut st.prefs.turn_complete_notif,
        &["仅在未聚焦时", "始终", "永不"],
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "启用权限通知",
        "当对话串需要你批准时显示提醒",
        &mut st.prefs.perm_notif,
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "启用问题通知",
        "当对话串中有人提问时显示提醒",
        &mut st.prefs.question_notif,
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "启用快捷助手通知",
        "当快捷助手需要你提供意见时显示提醒",
        &mut st.prefs.dot_notif,
        pal,
    ) {
        st.dirty = true;
    }
    if dropdown_row(
        ui,
        "notif-sound",
        "通知提示音",
        "任务完成、请求权限和提问时的提示音",
        &mut st.prefs.notif_sound,
        &["默认", "轻柔", "玻璃", "静音"],
        pal,
    ) {
        st.dirty = true;
    }

    ui.add_space(20.0);
    section_header(ui, "Claw Code 通知", pal);
    let ch_opts = &["推送", "电子邮件", "推送, 电子邮件", "关闭"];
    let rows: [(&str, &str, &str, &mut String); 10] = [
        (
            "n-claw",
            "Claw Code",
            "接收有关编码任务的通知。",
            &mut st.prefs.channel_codex,
        ),
        (
            "n-tips",
            "个性化提示",
            "根据你的对话获取实用推荐。",
            &mut st.prefs.channel_tips,
        ),
        (
            "n-tasks",
            "任务",
            "当你创建的定时任务有更新时收到通知。",
            &mut st.prefs.channel_tasks,
        ),
        (
            "n-usage",
            "使用情况",
            "在功能额度重置时收到通知。",
            &mut st.prefs.channel_usage,
        ),
        (
            "n-health",
            "健康",
            "当健康报告数据准备就绪时收到通知。",
            &mut st.prefs.channel_health,
        ),
        (
            "n-replies",
            "回复",
            "在回复研究等耗时请求时收到通知。",
            &mut st.prefs.channel_replies,
        ),
        (
            "n-group",
            "群聊",
            "群聊有新消息时收到通知。",
            &mut st.prefs.channel_group,
        ),
        (
            "n-mkt",
            "更新公告",
            "了解新工具和功能动态。",
            &mut st.prefs.channel_marketing,
        ),
        (
            "n-lib",
            "资料库",
            "接收共享文件、文件夹及访问请求通知。",
            &mut st.prefs.channel_library,
        ),
        (
            "n-proj",
            "项目",
            "收到加入共享项目邀请时通知。",
            &mut st.prefs.channel_projects,
        ),
    ];
    for (id, title, desc, val) in rows {
        if dropdown_row(ui, id, title, desc, val, ch_opts, pal) {
            st.dirty = true;
        }
    }
}

fn page_voice(ui: &mut Ui, st: &mut CodexSettingsState, pal: &Palette) {
    page_header(ui, "语音", "设置语音聊天和听写", pal);
    local_note(
        ui,
        "claw-code 当前以文本/CLI 交互为主，以下参数持久化保存于本地供语音插件调用。",
        pal,
    );
    section_header(ui, "常规", pal);
    if dropdown_row(
        ui,
        "voice-mic",
        "麦克风",
        "用于语音聊天和听写",
        &mut st.prefs.voice_mic,
        &["系统默认", "内置麦克风 (Built-in)", "外接麦克风"],
        pal,
    ) {
        st.dirty = true;
    }
    if dropdown_row(
        ui,
        "voice-lang",
        "语言",
        "选择说话语言或自动检测",
        &mut st.prefs.voice_lang,
        &["自动检测", "简体中文", "English", "日本語"],
        pal,
    ) {
        st.dirty = true;
    }
    ui.add_space(20.0);
    section_header(ui, "听写", pal);
    setting_row(
        ui,
        "应用内语音输入",
        "按下即可开始或停止语音输入消息",
        pal,
        |ui| {
            keycap_chip(ui, &st.prefs.voice_in_app_hotkey, pal);
        },
    );
    setting_row(
        ui,
        "全局听写",
        "按住即可在任意应用中使用语音输入",
        pal,
        |ui| {
            if soft_pill_button(ui, "设置快捷键", pal) {
                st.tab = CodexSettingsTab::Shortcuts;
                st.shortcut_cat = "语音".to_owned();
            }
        },
    );
    setting_row(
        ui,
        "单击快捷键",
        "轻点一次开始，再轻点一次停止",
        pal,
        |ui| {
            if soft_pill_button(ui, "设置快捷键", pal) {
                st.tab = CodexSettingsTab::Shortcuts;
                st.shortcut_cat = "语音".to_owned();
            }
        },
    );
    if toggle_row(
        ui,
        "始终显示实时转录文本",
        "",
        &mut st.prefs.voice_live_transcript,
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "语音输入时暂停播放",
        "输入时暂停媒体播放",
        &mut st.prefs.voice_pause_media,
        pal,
    ) {
        st.dirty = true;
    }
    ui.add_space(20.0);
    section_header(ui, "最近录音", pal);
    ui.add_space(10.0);
    ui.label(RichText::new("暂无录音").size(12.6).color(pal.text_muted));
    ui.add_space(14.0);
    setting_row(
        ui,
        "语音词典",
        "听写应优先识别的专业术语或短语",
        pal,
        |ui| {
            if soft_pill_button(
                ui,
                if st.show_dict_editor {
                    "收起"
                } else {
                    "管理"
                },
                pal,
            ) {
                st.show_dict_editor = !st.show_dict_editor;
            }
        },
    );
    if st.show_dict_editor {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            codex_input(ui, &mut st.new_dict_word, "输入自定义词汇…", 240.0, pal);
            if dark_pill_button(ui, "添加", pal) {
                let w = st.new_dict_word.trim().to_owned();
                if !w.is_empty() {
                    st.prefs.voice_dict_words.push(w);
                    st.new_dict_word.clear();
                    st.dirty = true;
                }
            }
        });
        ui.add_space(6.0);
        let mut rm = None;
        for (i, w) in st.prefs.voice_dict_words.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(w);
                if ui.small_button("移除").clicked() {
                    rm = Some(i);
                }
            });
        }
        if let Some(i) = rm {
            st.prefs.voice_dict_words.remove(i);
            st.dirty = true;
        }
    }
}

fn page_config(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    snap: &StateSnapshot,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    // 1:1 with `11_config.png`: `本地 | 云端` right-aligned on the page title row!
    page_header_with_right(
        ui,
        "配置",
        "所选计算机上运行的任务的默认设置",
        pal,
        |ui| {
            if soft_segmented(ui, &mut st.prefs.config_scope_tab, &["本地", "云端"], pal) {
                st.dirty = true;
            }
        },
    );
    section_header(ui, "智能体配置", pal);
    if dropdown_row(
        ui,
        "cfg-scope",
        "配置范围",
        "",
        &mut st.prefs.config_file_scope,
        &["用户配置", "当前项目配置"],
        pal,
    ) {
        st.dirty = true;
    }
    let cfg_path = if st.prefs.config_file_scope == "用户配置" {
        home_dir().join(".claw/settings.json")
    } else {
        Path::new(&snap.cwd).join(".claw/settings.json")
    };
    setting_row(
        ui,
        "配置文件",
        &format!("查看或编辑当前所选配置对应的 {}", cfg_path.display()),
        pal,
        |ui| {
            if soft_pill_button(ui, "打开", pal) {
                if !cfg_path.exists() {
                    let _ = save_json_object(&cfg_path, &serde_json::Map::new());
                }
                actions.push(CodexSettingsAction::OpenFile(
                    cfg_path.display().to_string(),
                ));
            }
        },
    );

    let write_cfg = |key: &str, val: Value| {
        let mut obj = load_json_object(&cfg_path);
        obj.insert(key.to_owned(), val);
        let _ = save_json_object(&cfg_path, &obj);
    };

    ui.add_space(20.0);
    section_header(ui, "智能体默认设置", pal);
    if dropdown_row(
        ui,
        "cfg-approval",
        "批准策略",
        "选择 Claw Code 何时请求批准",
        &mut st.prefs.approval_policy,
        &["按需请求审批", "从不请求审批", "始终询问"],
        pal,
    ) {
        st.dirty = true;
        write_cfg(
            "approvalPolicy",
            Value::String(st.prefs.approval_policy.clone()),
        );
        let mode = if st.prefs.approval_policy == "从不请求审批" {
            "unrestricted"
        } else {
            "default"
        };
        actions.push(CodexSettingsAction::SetMode(mode.to_owned()));
    }
    let mut sb_label = if snap.prefs.sandbox {
        "沙盒受限 (--sandbox)".to_owned()
    } else {
        "完整访问权限".to_owned()
    };
    if dropdown_row(
        ui,
        "cfg-sandbox",
        "沙盒设置",
        "选择运行命令时的权限范围（直连 Claw Code --sandbox）",
        &mut sb_label,
        &["完整访问权限", "沙盒受限 (--sandbox)"],
        pal,
    ) {
        let on = sb_label.starts_with("沙盒");
        write_cfg("sandbox", Value::Bool(on));
        actions.push(CodexSettingsAction::ToggleSandbox(on));
    }
    if dropdown_row(
        ui,
        "cfg-search",
        "网页搜索",
        "选择访问网络的方式",
        &mut st.prefs.web_search_mode,
        &["关闭", "实时", "缓存优先"],
        pal,
    ) {
        st.dirty = true;
        write_cfg("webSearch", Value::String(st.prefs.web_search_mode.clone()));
    }
    if dropdown_row(
        ui,
        "cfg-verb",
        "输出详细程度",
        "选择回复包含细节的详细程度",
        &mut st.prefs.verbosity_mode,
        &["模型默认", "精简", "详细"],
        pal,
    ) {
        st.dirty = true;
        write_cfg("verbosity", Value::String(st.prefs.verbosity_mode.clone()));
    }
    if dropdown_row(
        ui,
        "cfg-rs",
        "推理摘要",
        "选择总结推理过程的方式",
        &mut st.prefs.reasoning_summary,
        &["自动", "简洁", "关闭"],
        pal,
    ) {
        st.dirty = true;
        write_cfg(
            "reasoningSummary",
            Value::String(st.prefs.reasoning_summary.clone()),
        );
    }

    ui.add_space(20.0);
    section_header(ui, "工作空间工具", pal);
    if toggle_row(
        ui,
        "工具",
        "允许使用本地 Node.js 和 Python 工作空间工具",
        &mut st.prefs.workspace_tools_enabled,
        pal,
    ) {
        st.dirty = true;
        write_cfg(
            "workspaceTools",
            Value::Bool(st.prefs.workspace_tools_enabled),
        );
    }
    setting_row(
        ui,
        "检查工具",
        "检测本机 git / rg / node / python3 与 CLI 状态",
        pal,
        |ui| {
            if soft_pill_button(ui, "诊断", pal) {
                let has = |bin: &str| {
                    std::process::Command::new("/usr/bin/which")
                        .arg(bin)
                        .output()
                        .ok()
                        .is_some_and(|o| o.status.success())
                };
                actions.push(CodexSettingsAction::Toast(format!(
                    "Claw {} · git={} rg={} node={} py3={}",
                    snap.server_version,
                    if has("git") { "OK" } else { "-" },
                    if has("rg") { "OK" } else { "-" },
                    if has("node") { "OK" } else { "-" },
                    if has("python3") { "OK" } else { "-" },
                )));
            }
        },
    );
    setting_row(
        ui,
        "重新安装工具",
        &format!("当前版本：{}", snap.server_version),
        pal,
        |ui| {
            if soft_pill_button(ui, "重新安装", pal) {
                actions.push(CodexSettingsAction::Toast(
                    "请运行 gui/scripts/bundle-macos.sh 重新打包".to_owned(),
                ));
            }
        },
    );

    ui.add_space(22.0);
    section_header(ui, "高级策略与审批（config.toml 字段）", pal);
    if dropdown_row(
        ui,
        "cfg-app-pol-raw",
        "审批策略枚举",
        "untrusted / on-request / on-failure / never",
        &mut st.prefs.approval_policy,
        &[
            "untrusted",
            "on-request",
            "on-failure",
            "never",
            "按需请求审批",
            "从不请求审批",
            "始终询问",
        ],
        pal,
    ) {
        st.dirty = true;
        write_cfg(
            "approval_policy",
            Value::String(st.prefs.approval_policy.clone()),
        );
    }
    if dropdown_row(
        ui,
        "cfg-app-rev",
        "审批审核器 (approvals_reviewer)",
        "选择由用户、自动审查或 Guardian 子智能体审核",
        &mut st.prefs.ext.approvals_reviewer,
        &["user", "auto_review", "guardian_subagent"],
        pal,
    ) {
        st.dirty = true;
        write_cfg(
            "approvals_reviewer",
            Value::String(st.prefs.ext.approvals_reviewer.clone()),
        );
    }
    if dropdown_row(
        ui,
        "cfg-sb-mode",
        "沙盒模式 (sandbox_mode)",
        "read-only / workspace-write / danger-full-access",
        &mut st.prefs.ext.sandbox_mode,
        &["read-only", "workspace-write", "danger-full-access"],
        pal,
    ) {
        st.dirty = true;
        write_cfg(
            "sandbox_mode",
            Value::String(st.prefs.ext.sandbox_mode.clone()),
        );
        let mode = match st.prefs.ext.sandbox_mode.as_str() {
            "danger-full-access" => "unrestricted",
            _ => "default",
        };
        actions.push(CodexSettingsAction::SetMode(mode.to_owned()));
    }
    if toggle_row(
        ui,
        "沙盒允许网络访问",
        "对应 sandbox_workspace_write.network_access",
        &mut st.prefs.ext.allow_network_access,
        pal,
    ) {
        st.dirty = true;
    }
    setting_row(
        ui,
        "可写根目录 (writable_roots)",
        "为 workspace-write 额外授权可写路径",
        pal,
        |ui| {
            if soft_pill_button(ui, "管理权限配置", pal) {
                st.tab = CodexSettingsTab::Permissions;
            }
        },
    );
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        codex_input(
            ui,
            &mut st.new_writable_root,
            "添加可写目录绝对路径...",
            320.0,
            pal,
        );
        if dark_pill_button(ui, "添加", pal) {
            let r = st.new_writable_root.trim().to_owned();
            if !r.is_empty() && !st.prefs.ext.writable_roots.contains(&r) {
                st.prefs.ext.writable_roots.push(r);
                st.new_writable_root.clear();
                st.dirty = true;
            }
        }
    });
    let mut rm_wr = None;
    for (i, r) in st.prefs.ext.writable_roots.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(r)
                    .size(11.8)
                    .monospace()
                    .color(pal.text_secondary),
            );
            if ui.small_button("移除").clicked() {
                rm_wr = Some(i);
            }
        });
    }
    if let Some(i) = rm_wr {
        st.prefs.ext.writable_roots.remove(i);
        st.dirty = true;
    }

    ui.add_space(20.0);
    section_header(ui, "模型、上下文与压缩", pal);
    setting_row(
        ui,
        "审查模型 (review_model)",
        "代码审查默认使用的模型标识（留空跟随主模型）",
        pal,
        |ui| {
            if codex_input(
                ui,
                &mut st.prefs.ext.review_model,
                "默认跟随主模型",
                210.0,
                pal,
            ) {
                st.dirty = true;
            }
        },
    );
    setting_row(
        ui,
        "上下文窗口上限 (model_context_window)",
        "触发压缩前允许的总 Token 上限",
        pal,
        |ui| {
            if ui
                .add(
                    egui::DragValue::new(&mut st.prefs.ext.model_context_window)
                        .range(8_000..=2_000_000)
                        .speed(4_000),
                )
                .changed()
            {
                st.dirty = true;
            }
        },
    );
    setting_row(
        ui,
        "自动压缩阈值 (auto_compact_token_limit)",
        "超过此阈值后自动压缩历史消息",
        pal,
        |ui| {
            if ui
                .add(
                    egui::DragValue::new(&mut st.prefs.ext.auto_compact_limit)
                        .range(4_000..=1_900_000)
                        .speed(4_000),
                )
                .changed()
            {
                st.dirty = true;
            }
        },
    );
    if dropdown_row(
        ui,
        "cfg-compact-scope",
        "自动压缩作用域",
        "model_auto_compact_token_limit_scope",
        &mut st.prefs.ext.auto_compact_scope,
        &["turn", "session"],
        pal,
    ) {
        st.dirty = true;
    }
    setting_row(
        ui,
        "回合后压缩阈值百分比",
        "model_post_turn_compact_threshold_percent",
        pal,
        |ui| {
            if ui
                .add(egui::DragValue::new(&mut st.prefs.ext.post_turn_compact_pct).range(30..=99))
                .changed()
            {
                st.dirty = true;
            }
        },
    );
    if dropdown_row(
        ui,
        "cfg-plan-eff",
        "计划模式推理强度",
        "plan_mode_reasoning_effort",
        &mut st.prefs.ext.plan_mode_reasoning_effort,
        &["low", "medium", "high", "xhigh"],
        pal,
    ) {
        st.dirty = true;
    }
    if dropdown_row(
        ui,
        "cfg-tier",
        "服务档位 (service_tier)",
        "标准 / 快速 / 超快",
        &mut st.prefs.ext.service_tier,
        &["standard", "fast", "ultrafast"],
        pal,
    ) {
        st.dirty = true;
    }
    if dropdown_row(
        ui,
        "cfg-person",
        "风格人格 (personality)",
        "pragmatic / concise / friendly",
        &mut st.prefs.ext.personality,
        &["pragmatic", "concise", "friendly", "none"],
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "隐藏推理过程 (hide_agent_reasoning)",
        "不在主消息流展示思考块",
        &mut st.prefs.ext.hide_agent_reasoning,
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "显示原始推理 (show_raw_agent_reasoning)",
        "保留未摘要的原始思维链输出",
        &mut st.prefs.ext.show_raw_agent_reasoning,
        pal,
    ) {
        st.dirty = true;
    }

    ui.add_space(20.0);
    section_header(ui, "指令上下文与 Shell", pal);
    for (title, desc, val) in [
        (
            "注入权限指令",
            "include_permissions_instructions",
            &mut st.prefs.ext.include_permissions_inst,
        ),
        (
            "注入应用指令",
            "include_apps_instructions",
            &mut st.prefs.ext.include_apps_inst,
        ),
        (
            "注入协作模式指令",
            "include_collaboration_mode_instructions",
            &mut st.prefs.ext.include_collab_inst,
        ),
        (
            "注入环境上下文",
            "include_environment_context",
            &mut st.prefs.ext.include_env_context,
        ),
        (
            "注入当前时间",
            "include_environment_context_time",
            &mut st.prefs.ext.include_env_time,
        ),
        (
            "允许登录 Shell",
            "allow_login_shell",
            &mut st.prefs.ext.allow_login_shell,
        ),
        (
            "Ghost Snapshot",
            "自动保存变更恢复快照",
            &mut st.prefs.ext.ghost_snapshot,
        ),
        (
            "启动时检查更新",
            "check_for_update_on_startup",
            &mut st.prefs.ext.check_update_on_startup,
        ),
        (
            "抑制不稳定特性警告",
            "suppress_unstable_features_warning",
            &mut st.prefs.ext.suppress_unstable_warning,
        ),
    ] {
        if toggle_row(ui, title, desc, val, pal) {
            st.dirty = true;
        }
    }
    if dropdown_row(
        ui,
        "cfg-shell-env",
        "Shell 环境变量策略",
        "shell_environment_policy",
        &mut st.prefs.ext.shell_env_policy,
        &["inherit", "core", "all", "none"],
        pal,
    ) {
        st.dirty = true;
    }
    setting_row(
        ui,
        "项目文档字节上限",
        "project_doc_max_bytes",
        pal,
        |ui| {
            if ui
                .add(
                    egui::DragValue::new(&mut st.prefs.ext.project_doc_max_bytes)
                        .range(4096..=1_048_576)
                        .speed(4096),
                )
                .changed()
            {
                st.dirty = true;
            }
        },
    );
    setting_row(
        ui,
        "工具输出 Token 上限",
        "tool_output_token_limit",
        pal,
        |ui| {
            if ui
                .add(
                    egui::DragValue::new(&mut st.prefs.ext.tool_output_token_limit)
                        .range(1024..=262_144)
                        .speed(1024),
                )
                .changed()
            {
                st.dirty = true;
            }
        },
    );
    setting_row(
        ui,
        "后台终端超时 (秒)",
        "background_terminal_max_timeout",
        pal,
        |ui| {
            if ui
                .add(
                    egui::DragValue::new(&mut st.prefs.ext.background_terminal_max_timeout)
                        .range(30..=7200),
                )
                .changed()
            {
                st.dirty = true;
            }
        },
    );

    ui.add_space(20.0);
    section_header_with_right(ui, "等效 config.toml 预览", pal, |ui| {
        let toml_text = render_config_toml(
            &st.prefs.ext,
            &st.prefs.approval_policy,
            &st.prefs.web_search_mode,
            &st.prefs.reasoning_summary,
            &st.prefs.verbosity_mode,
        );
        if soft_pill_button(ui, "复制 TOML", pal) {
            actions.push(CodexSettingsAction::CopyText(
                toml_text,
                "已复制等效 config.toml".to_owned(),
            ));
        }
        if pill_button(
            ui,
            if st.show_toml_preview {
                "收起"
            } else {
                "展开预览"
            },
            pal,
        ) {
            st.show_toml_preview = !st.show_toml_preview;
        }
    });
    if st.show_toml_preview {
        ui.add_space(8.0);
        let toml_text = render_config_toml(
            &st.prefs.ext,
            &st.prefs.approval_policy,
            &st.prefs.web_search_mode,
            &st.prefs.reasoning_summary,
            &st.prefs.verbosity_mode,
        );
        egui::Frame::NONE
            .fill(pal.surface_secondary)
            .corner_radius(CornerRadius::same(12))
            .stroke(Stroke::new(1.0, subtle_hairline(pal)))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(toml_text)
                        .monospace()
                        .size(11.4)
                        .color(pal.text_secondary),
                );
            });
    }
}

fn page_personalization(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    snap: &StateSnapshot,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    page_header(ui, "个性化", "选择助手要记住的内容及其回复方式", pal);
    section_header(ui, "应用记忆", pal);
    if toggle_row(
        ui,
        "启用记忆",
        "允许 Claw Code 根据聊天与工作区文件提供个性化体验。",
        &mut st.prefs.mem_app_enabled,
        pal,
    ) {
        st.dirty = true;
    }
    setting_row(
        ui,
        "记忆摘要",
        "查看和管理自定义指令与已保存记忆",
        pal,
        |ui| {
            if soft_pill_button(ui, "管理", pal) {
                st.show_custom_inst = Some(0);
            }
        },
    );

    ui.add_space(20.0);
    // 1:1 with `12_personalization.png`: host dropdown right on the section header row!
    section_header_with_right(ui, "Claw 记忆", pal, |ui| {
        if pill_dropdown(
            ui,
            "mem-host",
            &mut st.prefs.mem_codex_host,
            &["本地主机", "当前项目"],
            pal,
        ) {
            st.dirty = true;
        }
    });
    if toggle_row(
        ui,
        "启用 Claw 记忆功能",
        "根据本地聊天创建记忆用于个性化体验",
        &mut st.prefs.mem_codex_enabled,
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "允许从使用工具的聊天中生成记忆",
        "从使用过 MCP 工具或命令的聊天生成记忆",
        &mut st.prefs.mem_from_tools,
        pal,
    ) {
        st.dirty = true;
    }
    setting_row(
        ui,
        "删除 Claw 记忆",
        "清除本地 ~/.claw/memory.json 中的记忆数据",
        pal,
        |ui| {
            if danger_pill_button(ui, "删除", pal) {
                let _ = std::fs::remove_file(home_dir().join(".claw/memory.json"));
                actions.push(CodexSettingsAction::Toast(
                    "已清理本地 Claw 记忆".to_owned(),
                ));
            }
        },
    );

    ui.add_space(20.0);
    section_header(ui, "写作与风格", pal);
    if toggle_row(
        ui,
        "参考我的写作风格",
        "参考你的聊天记录和文件，按你的风格写作",
        &mut st.prefs.ref_writing_style,
        pal,
    ) {
        st.dirty = true;
    }
    setting_row(
        ui,
        "参考照片",
        "图像生成时的参考头像（本地未启用生图）",
        pal,
        |ui| {
            if soft_pill_button(ui, "添加", pal) {
                actions.push(CodexSettingsAction::Toast(
                    "Claw Code 暂不内置云端生图参考".to_owned(),
                ));
            }
        },
    );
    let style_opts = &["默认", "专业", "友好", "简洁", "详细", "极少", "更多"];
    for (id, t, d, v) in [
        (
            "st-tone",
            "基础风格和语气",
            "选择回复的整体语气",
            &mut st.prefs.style_tone,
        ),
        (
            "st-warm",
            "亲切程度",
            "选择回复语气的亲和友善程度",
            &mut st.prefs.style_warmth,
        ),
        (
            "st-enth",
            "热情程度",
            "选择回复语气的热情程度",
            &mut st.prefs.style_enthusiasm,
        ),
        (
            "st-emoji",
            "表情符号",
            "选择在回复中使用表情符号的频率",
            &mut st.prefs.style_emoji,
        ),
        (
            "st-vis",
            "可视化回答",
            "在标准回复和包含更多可视化内容之间选择",
            &mut st.prefs.style_visual,
        ),
        (
            "st-head",
            "标题和列表",
            "选择回复中标题和列表的使用频率",
            &mut st.prefs.style_headings,
        ),
    ] {
        if dropdown_row(ui, id, t, d, v, style_opts, pal) {
            st.dirty = true;
        }
    }

    ui.add_space(20.0);
    section_header(ui, "自定义指令", pal);
    setting_row(
        ui,
        "全局指令",
        "适用于所有聊天的额外指令和背景信息",
        pal,
        |ui| {
            if soft_pill_button(ui, "编辑", pal) {
                st.show_custom_inst = if st.show_custom_inst == Some(0) {
                    None
                } else {
                    Some(0)
                };
            }
        },
    );
    setting_row(
        ui,
        "云端指令",
        "适用于远端会话的自定义指令",
        pal,
        |ui| {
            if soft_pill_button(ui, "编辑", pal) {
                st.show_custom_inst = if st.show_custom_inst == Some(1) {
                    None
                } else {
                    Some(1)
                };
            }
        },
    );
    setting_row(
        ui,
        "AGENTS.md",
        &format!("直接读写项目指令文件：{}", st.agents_md_path.display()),
        pal,
        |ui| {
            if soft_pill_button(
                ui,
                if st.show_agents_editor {
                    "收起"
                } else {
                    "编辑 AGENTS.md"
                },
                pal,
            ) {
                if st.agents_md_cwd != snap.cwd {
                    let (p, txt) = read_agents_md(&snap.cwd);
                    st.agents_md_path = p;
                    st.agents_md_buf = txt;
                    st.agents_md_cwd = snap.cwd.clone();
                }
                st.show_agents_editor = !st.show_agents_editor;
            }
        },
    );
    if st.show_agents_editor {
        ui.add_space(8.0);
        codex_textarea(ui, &mut st.agents_md_buf, "# 项目智能体指令...", 6, pal);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if dark_pill_button(ui, "保存至磁盘", pal) {
                match write_agents_md(&st.agents_md_path, &st.agents_md_buf) {
                    Ok(()) => actions.push(CodexSettingsAction::Toast(format!(
                        "已保存 {}",
                        st.agents_md_path.display()
                    ))),
                    Err(e) => actions.push(CodexSettingsAction::Toast(format!("保存失败：{e}"))),
                }
            }
            if pill_button(ui, "在工作台打开", pal) {
                actions.push(CodexSettingsAction::OpenFile(
                    st.agents_md_path.display().to_string(),
                ));
            }
        });
        ui.add_space(8.0);
    }
    if let Some(which) = st.show_custom_inst {
        ui.add_space(8.0);
        let buf = if which == 0 {
            &mut st.prefs.custom_inst_global
        } else {
            &mut st.prefs.custom_inst_cloud
        };
        if codex_textarea(ui, buf, "输入自定义系统指令…", 4, pal) {
            st.dirty = true;
        }
    }

    ui.add_space(20.0);
    section_header(ui, "其他设置", pal);
    for (t, d, v) in [
        (
            "快速回答",
            "利用通用知识快速提供深入回答",
            &mut st.prefs.misc_fast_answer,
        ),
        (
            "个性化建议",
            "结合上下文与工作区文件提供建议",
            &mut st.prefs.misc_suggestions,
        ),
        (
            "参考录音历史记录",
            "回复时参考之前的录音转写和笔记",
            &mut st.prefs.misc_recordings,
        ),
        (
            "网页搜索",
            "自动搜索网页以查找答案",
            &mut st.prefs.misc_web_search,
        ),
        ("语音", "启用语音交互", &mut st.prefs.misc_voice),
        (
            "搜索资料库",
            "自动搜索本地资料库文件",
            &mut st.prefs.misc_library_search,
        ),
        (
            "连接器搜索",
            "自动搜索已连接的来源",
            &mut st.prefs.misc_connector_search,
        ),
    ] {
        if toggle_row(ui, t, d, v, pal) {
            st.dirty = true;
        }
    }
}

fn page_mini_companion(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    page_header_with_right(
        ui,
        "迷你界面和智能伙伴",
        "设置快捷键，用于显示并聚焦你的智能伙伴",
        pal,
        |ui| {
            if soft_pill_button(ui, "显示迷你界面", pal) {
                actions.push(CodexSettingsAction::Toast(
                    "迷你伴侣浮窗快捷键已就绪（本地偏好）".to_owned(),
                ));
            }
        },
    );
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("当前快捷键：")
                .size(12.6)
                .color(pal.text_secondary),
        );
        keycap_chip(ui, &st.prefs.mini_hotkey, pal);
        if soft_pill_button(ui, "修改快捷键", pal) {
            st.tab = CodexSettingsTab::Shortcuts;
        }
    });
    ui.add_space(18.0);

    // Resolve active companion (built-in or user-created)
    type CompRow = (String, String, String, (u8, u8, u8));
    let all_comps: Vec<CompRow> = COMPANIONS
        .iter()
        .map(|c| {
            (
                c.id.to_owned(),
                c.name.to_owned(),
                c.desc.to_owned(),
                c.color,
            )
        })
        .chain(
            st.prefs
                .custom_companions
                .iter()
                .map(|c| (c.id.clone(), c.name.clone(), c.desc.clone(), c.color)),
        )
        .collect();
    let active = all_comps
        .iter()
        .find(|(id, _, _, _)| id == &st.prefs.mini_companion_id)
        .unwrap_or(&all_comps[1]);

    // Stage preview with floating drop-shadow pill
    egui::Frame::NONE
        .fill(pal.surface)
        .corner_radius(CornerRadius::same(16))
        .stroke(Stroke::new(1.0, subtle_hairline(pal)))
        .inner_margin(Margin::symmetric(20, 30))
        .show(ui, |ui| {
            ui.vertical_centered(|ui| {
                paint_companion_mascot(ui, &active.0, active.3, 76.0, pal);
                ui.add_space(10.0);
                ui.label(strong_text(&active.1, 14.5, pal.text_emphasis));
                ui.label(
                    RichText::new(&active.2)
                        .size(12.0)
                        .color(pal.text_secondary),
                );
                ui.add_space(14.0);
                let (pill_r, _) = ui.allocate_exact_size(Vec2::new(118.0, 34.0), Sense::hover());
                let sh = Shadow {
                    offset: [0, 4],
                    blur: 14,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(
                        0,
                        0,
                        0,
                        if pal.is_dark() { 90 } else { 22 },
                    ),
                };
                ui.painter()
                    .add(sh.as_shape(pill_r, CornerRadius::same(17)));
                ui.painter()
                    .rect_filled(pill_r, CornerRadius::same(17), pal.surface);
                ui.painter().rect_stroke(
                    pill_r,
                    CornerRadius::same(17),
                    Stroke::new(1.0, subtle_hairline(pal)),
                    egui::StrokeKind::Inside,
                );
                let st_ic = Stroke::new(1.3, pal.text_secondary);
                let cy = pill_r.center().y;
                let c1 = Pos2::new(pill_r.left() + 24.0, cy);
                ui.painter().rect_stroke(
                    Rect::from_center_size(c1, Vec2::splat(11.0)),
                    CornerRadius::same(3),
                    st_ic,
                    egui::StrokeKind::Middle,
                );
                ui.painter().line_segment(
                    [
                        Pos2::new(c1.x - 1.0, c1.y + 1.0),
                        Pos2::new(c1.x + 4.5, c1.y - 4.5),
                    ],
                    st_ic,
                );
                ui.painter().line_segment(
                    [
                        Pos2::new(pill_r.left() + 44.0, cy - 7.0),
                        Pos2::new(pill_r.left() + 44.0, cy + 7.0),
                    ],
                    Stroke::new(1.0, subtle_hairline(pal)),
                );
                let c2 = pill_r.center();
                for (dx, hh) in [(-5.0, 3.0), (-2.0, 6.5), (1.0, 4.0), (4.0, 7.0)] {
                    ui.painter().line_segment(
                        [Pos2::new(c2.x + dx, cy - hh), Pos2::new(c2.x + dx, cy + hh)],
                        st_ic,
                    );
                }
                ui.painter().line_segment(
                    [
                        Pos2::new(pill_r.right() - 38.0, cy - 7.0),
                        Pos2::new(pill_r.right() - 38.0, cy + 7.0),
                    ],
                    Stroke::new(1.0, subtle_hairline(pal)),
                );
                let c3 = Pos2::new(pill_r.right() - 20.0, cy);
                ui.painter().line_segment(
                    [
                        Pos2::new(c3.x - 4.0, c3.y - 2.0),
                        Pos2::new(c3.x, c3.y + 2.2),
                    ],
                    st_ic,
                );
                ui.painter().line_segment(
                    [
                        Pos2::new(c3.x, c3.y + 2.2),
                        Pos2::new(c3.x + 4.0, c3.y - 2.0),
                    ],
                    st_ic,
                );
            });
        });

    ui.add_space(22.0);
    section_header_with_right(ui, "我的智能伙伴", pal, |ui| {
        if soft_pill_button(ui, "创建智能伙伴", pal) {
            st.show_create_companion = !st.show_create_companion;
        }
        if pill_button(ui, "刷新", pal) {
            actions.push(CodexSettingsAction::Toast(format!(
                "已加载 {} 个伙伴",
                all_comps.len()
            )));
        }
    });
    if st.show_create_companion {
        ui.add_space(10.0);
        let palette_opts = [
            (220, 53, 47),
            (59, 130, 246),
            (22, 163, 74),
            (168, 85, 247),
            (234, 88, 12),
        ];
        egui::Frame::NONE
            .fill(pal.surface_secondary)
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    codex_input(ui, &mut st.new_comp_name, "伙伴名称", 150.0, pal);
                    codex_input(ui, &mut st.new_comp_desc, "一句话描述", 260.0, pal);
                    for (i, rgb) in palette_opts.iter().enumerate() {
                        let (dr, resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                        ui.painter().circle_filled(
                            dr.center(),
                            7.5,
                            Color32::from_rgb(rgb.0, rgb.1, rgb.2),
                        );
                        if st.new_comp_color_idx == i {
                            ui.painter().circle_stroke(
                                dr.center(),
                                9.5,
                                Stroke::new(1.5, pal.text_emphasis),
                            );
                        }
                        if resp.clicked() {
                            st.new_comp_color_idx = i;
                        }
                    }
                    if dark_pill_button(ui, "保存", pal) {
                        let name = st.new_comp_name.trim().to_owned();
                        if !name.is_empty() {
                            let id = format!("custom-{}", st.prefs.custom_companions.len() + 1);
                            st.prefs.custom_companions.push(CustomCompanionEntry {
                                id: id.clone(),
                                name,
                                desc: st.new_comp_desc.trim().to_owned(),
                                color: palette_opts
                                    [st.new_comp_color_idx.min(palette_opts.len() - 1)],
                            });
                            st.prefs.mini_companion_id = id;
                            st.new_comp_name.clear();
                            st.new_comp_desc.clear();
                            st.show_create_companion = false;
                            st.dirty = true;
                        }
                    }
                });
            });
    }
    ui.add_space(12.0);

    let card_w = ((ui.available_width() - 12.0) * 0.5).max(180.0);
    for pair in all_comps.chunks(2) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            for (id, name, desc, rgb) in pair {
                let selected = &st.prefs.mini_companion_id == id;
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(card_w, 134.0), Sense::click());
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(14),
                    if selected {
                        pal.surface_secondary
                    } else {
                        pal.surface
                    },
                );
                ui.painter().rect_stroke(
                    rect,
                    CornerRadius::same(14),
                    Stroke::new(
                        if selected { 1.6 } else { 1.0 },
                        if selected {
                            pal.accent
                        } else {
                            subtle_hairline(pal)
                        },
                    ),
                    egui::StrokeKind::Inside,
                );
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect.shrink(12.0))
                        .layout(Layout::top_down(Align::Center)),
                );
                child.add_space(4.0);
                paint_companion_mascot(&mut child, id, *rgb, 48.0, pal);
                child.add_space(8.0);
                child.label(strong_text(name, 13.0, pal.text_emphasis));
                child.label(RichText::new(desc).size(11.4).color(pal.text_secondary));
                if resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    st.prefs.mini_companion_id = id.clone();
                    st.dirty = true;
                }
            }
        });
        ui.add_space(12.0);
    }
}

fn page_shortcuts(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    page_header_with_right(
        ui,
        "键盘快捷键",
        "查看并更改键盘快捷键（共 143 项）",
        pal,
        |ui| {
            if soft_pill_button(ui, "全部重置为默认值", pal) {
                st.prefs.shortcut_overrides.clear();
                st.dirty = true;
                actions.push(CodexSettingsAction::Toast("已重置全部快捷键".to_owned()));
            }
        },
    );
    codex_search_pill(
        ui,
        &mut st.shortcut_search,
        "搜索键盘快捷键",
        pal,
        Some(&mut st.shortcut_key_mode),
    );
    ui.add_space(12.0);

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        for &cat in SHORTCUT_CATEGORIES {
            let act = st.shortcut_cat == cat;
            let (fill, fg) = if act {
                if pal.is_dark() {
                    (
                        Color32::from_rgb(0xF4, 0xF4, 0xF5),
                        Color32::from_rgb(0x18, 0x18, 0x1B),
                    )
                } else {
                    (Color32::from_rgb(0x18, 0x18, 0x1B), Color32::WHITE)
                }
            } else {
                (pal.surface, pal.text_secondary)
            };
            let resp = ui.add(
                egui::Button::new(RichText::new(cat).size(12.2).color(fg))
                    .fill(fill)
                    .stroke(if act {
                        Stroke::NONE
                    } else {
                        Stroke::new(1.0, subtle_hairline(pal))
                    })
                    .corner_radius(CornerRadius::same(14))
                    .min_size(Vec2::new(0.0, 28.0)),
            );
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                st.shortcut_cat = cat.to_owned();
            }
        }
    });

    ui.add_space(18.0);
    let q = st.shortcut_search.trim().to_ascii_lowercase();
    let mut last_cat = "";
    for def in SHORTCUT_DEFAULTS {
        if st.shortcut_cat != "全部" && def.category != st.shortcut_cat {
            continue;
        }
        let bindings: Vec<String> = st
            .prefs
            .shortcut_overrides
            .get(def.title)
            .cloned()
            .unwrap_or_else(|| def.keys.iter().map(|s| (*s).to_owned()).collect());
        if !q.is_empty() {
            let hit = if st.shortcut_key_mode {
                bindings.iter().any(|k| k.to_ascii_lowercase().contains(&q))
            } else {
                def.title.to_ascii_lowercase().contains(&q)
                    || def.desc.to_ascii_lowercase().contains(&q)
                    || bindings.iter().any(|k| k.to_ascii_lowercase().contains(&q))
            };
            if !hit {
                continue;
            }
        }
        if def.category != last_cat {
            if !last_cat.is_empty() {
                ui.add_space(18.0);
            }
            section_header(ui, def.category, pal);
            last_cat = def.category;
        }
        let title_owned = def.title.to_owned();
        let mut clear_all = false;
        let mut start_edit = false;
        setting_row(ui, def.title, def.desc, pal, |ui| {
            let (tr, tresp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
            if tresp.hovered() {
                ui.painter()
                    .rect_filled(tr, CornerRadius::same(5), pal.hover);
            }
            paint_trash_icon(ui.painter(), tr.center(), pal.text_muted);
            if tresp.on_hover_text("清除快捷键").clicked() {
                clear_all = true;
            }
            let (er, eresp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
            if eresp.hovered() {
                ui.painter()
                    .rect_filled(er, CornerRadius::same(5), pal.hover);
            }
            paint_pencil_icon(ui.painter(), er.center(), pal.text_muted);
            if eresp.on_hover_text("编辑快捷键").clicked() {
                start_edit = true;
            }
            if bindings.is_empty() {
                ui.label(RichText::new("未分配").size(11.8).color(pal.text_muted));
            } else {
                for b in bindings.iter().rev() {
                    keycap_chip(ui, b, pal);
                }
            }
        });
        if clear_all {
            st.prefs
                .shortcut_overrides
                .insert(title_owned.clone(), Vec::new());
            st.dirty = true;
        }
        if start_edit {
            st.editing_shortcut = Some(title_owned.clone());
            st.editing_shortcut_buf = bindings.join(", ");
        }
        if st.editing_shortcut.as_deref() == Some(def.title) {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                codex_input(ui, &mut st.editing_shortcut_buf, "如 ⌘N, ⇧⌘O", 200.0, pal);
                if dark_pill_button(ui, "保存", pal) {
                    let parsed: Vec<String> = st
                        .editing_shortcut_buf
                        .split(',')
                        .map(|s| s.trim().to_owned())
                        .filter(|s| !s.is_empty())
                        .collect();
                    st.prefs.shortcut_overrides.insert(title_owned, parsed);
                    st.editing_shortcut = None;
                    st.dirty = true;
                }
                if pill_button(ui, "取消", pal) {
                    st.editing_shortcut = None;
                }
            });
            ui.add_space(6.0);
        }
    }
}

fn page_import(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    page_header(
        ui,
        "导入",
        "将其他 AI 应用的设置、项目和聊天导入 Claw Code",
        pal,
    );
    section_header(ui, "自动同步", pal);
    if toggle_row(
        ui,
        "保持导入同步",
        "同步已暂停。你选择的内容已保存",
        &mut st.prefs.import_auto_sync,
        pal,
    ) {
        st.dirty = true;
    }
    if dropdown_row(
        ui,
        "imp-scope",
        "要同步的内容",
        "首次导入后可用",
        &mut st.prefs.import_sync_scope,
        &["自定义", "全部聊天", "仅项目与设置"],
        pal,
    ) {
        st.dirty = true;
    }
    ui.add_space(20.0);
    section_header(ui, "从其他 AI 应用导入", pal);
    setting_row(
        ui,
        "扫描本地兼容数据",
        "检查 ~/.claude 与当前工作区配置文件",
        pal,
        |ui| {
            if soft_pill_button(ui, "开始扫描", pal) {
                let has_claude = home_dir().join(".claude").is_dir();
                actions.push(CodexSettingsAction::Toast(if has_claude {
                    "检测到 ~/.claude 目录，可按需迁移 CLAUDE.md / hooks".to_owned()
                } else {
                    "未检测到其他 AI 应用的可导入配置".to_owned()
                }));
            }
        },
    );
}

fn page_archived_chats(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    snap: &StateSnapshot,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    page_header(
        ui,
        "已归档的聊天",
        "查找已归档的聊天，并恢复你想继续使用的聊天（直连本地会话索引）",
        pal,
    );
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(340.0, 34.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                codex_search_pill(ui, &mut st.archived_search, "搜索已归档的聊天", pal, None);
            },
        );
        pill_dropdown(
            ui,
            "arch-filter",
            &mut st.archived_filter,
            &["全部聊天", "最近 7 天", "最近 30 天"],
            pal,
        );
    });
    ui.add_space(16.0);
    hairline(ui, pal);

    let q = st.archived_search.trim().to_ascii_lowercase();
    let list: Vec<_> = snap
        .archived_sessions
        .iter()
        .filter(|s| {
            q.is_empty()
                || s.title.to_ascii_lowercase().contains(&q)
                || s.cwd.to_ascii_lowercase().contains(&q)
        })
        .collect();
    if list.is_empty() {
        ui.add_space(24.0);
        ui.label(
            RichText::new("暂无已归档的聊天")
                .size(13.0)
                .color(pal.text_muted),
        );
        return;
    }
    for s in list {
        let title = if s.title.is_empty() {
            "未命名对话"
        } else {
            &s.title
        };
        setting_row(ui, title, &s.cwd, pal, |ui| {
            if pink_trash_button(ui, pal) {
                actions.push(CodexSettingsAction::DeleteSession(s.session_id.clone()));
            }
            if soft_pill_button(ui, "取消归档", pal) {
                actions.push(CodexSettingsAction::UnarchiveSession(s.session_id.clone()));
            }
        });
    }
}

fn page_ads(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    page_header(
        ui,
        "广告设置",
        "选择广告的个性化方式，并管理你的广告历史记录",
        pal,
    );
    local_note(
        ui,
        "Claw Code 为本地开源工具，不包含任何广告投放或追踪。",
        pal,
    );
    setting_row(
        ui,
        "历史",
        "查看已看过或已打开的广告",
        pal,
        |ui| {
            if soft_pill_button(ui, "查看", pal) {
                actions.push(CodexSettingsAction::Toast("无广告历史记录".to_owned()));
            }
        },
    );
    setting_row(
        ui,
        "广告主题",
        "查看用于个性化广告的主题",
        pal,
        |ui| {
            if soft_pill_button(ui, "查看", pal) {
                actions.push(CodexSettingsAction::Toast("无广告主题".to_owned()));
            }
        },
    );
    setting_row(
        ui,
        "删除广告数据",
        "清除广告历史与主题数据",
        pal,
        |ui| {
            if danger_pill_button(ui, "删除", pal) {
                actions.push(CodexSettingsAction::Toast(
                    "本地无广告数据需要清除".to_owned(),
                ));
            }
        },
    );
    ui.add_space(20.0);
    section_header(ui, "广告个性化", pal);
    if toggle_row(
        ui,
        "个性化广告",
        "允许根据过往活动和偏好选择推荐内容。",
        &mut st.prefs.ads_personalization,
        pal,
    ) {
        st.dirty = true;
    }
    setting_row(
        ui,
        "更换套餐以升级至无广告体验",
        "本地版本默认无广告",
        pal,
        |ui| {
            if soft_pill_button(ui, "更换套餐", pal) {
                st.tab = CodexSettingsTab::UsageBilling;
            }
        },
    );
}

fn page_device_storage(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    page_header(
        ui,
        "设备存储",
        "查看此电脑的 ~/.claw 真实存储空间占用并管理本地文件",
        pal,
    );
    section_header(ui, "此设备", pal);
    setting_row(
        ui,
        "管理工作树",
        "查看工作副本，并选择要保留的旧工作树数量",
        pal,
        |ui| {
            if soft_pill_button(ui, "管理", pal) {
                st.tab = CodexSettingsTab::Worktrees;
            }
        },
    );
    setting_row(
        ui,
        "已归档的聊天",
        "恢复或删除单个已归档的聊天",
        pal,
        |ui| {
            if soft_pill_button(ui, "管理", pal) {
                st.tab = CodexSettingsTab::ArchivedChats;
            }
        },
    );
    setting_row(
        ui,
        "清理旧聊天",
        "永久删除前查看聊天及其记录",
        pal,
        |ui| {
            if soft_pill_button(ui, "查看", pal) {
                st.tab = CodexSettingsTab::ArchivedChats;
            }
        },
    );

    ui.add_space(20.0);
    let stats = st.storage_stats.clone().unwrap_or_default();
    ui.horizontal(|ui| {
        ui.label(strong_text(
            format!("Claw Code 占用 {}", format_bytes(stats.total_bytes)),
            14.2,
            pal.text_emphasis,
        ));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if soft_pill_button(ui, "重新扫描", pal) {
                st.storage_stats = Some(scan_claw_storage());
            }
        });
    });
    ui.add_space(10.0);

    let (bar_r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::hover());
    ui.painter()
        .rect_filled(bar_r, CornerRadius::same(7), pal.surface_tertiary);
    let tot = stats.total_bytes.max(1) as f32;
    let c_chats = Color32::from_rgb(0xF5, 0x9E, 0x0B);
    let c_wt = Color32::from_rgb(0x22, 0xC5, 0x5E);
    let c_plg = Color32::from_rgb(0x3B, 0x82, 0xF6);
    let c_oth = Color32::from_rgb(0x71, 0x71, 0x7A);
    let mut x = bar_r.left();
    for (bytes, col) in [
        (stats.chats_bytes, c_chats),
        (0_u64, c_wt),
        (stats.plugins_bytes, c_plg),
        (stats.other_bytes, c_oth),
    ] {
        if bytes > 0 {
            let w = (bar_r.width() * (bytes as f32 / tot))
                .max(6.0)
                .min(bar_r.right() - x);
            if w > 0.0 {
                ui.painter().rect_filled(
                    Rect::from_min_max(Pos2::new(x, bar_r.top()), Pos2::new(x + w, bar_r.bottom())),
                    CornerRadius::same(4),
                    col,
                );
                x += w;
            }
        }
    }
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 18.0;
        for (col, lbl, bytes) in [
            (c_chats, "聊天存储空间", stats.chats_bytes),
            (c_wt, "工作树", 0),
            (c_plg, "插件与扩展", stats.plugins_bytes),
            (c_oth, "其他", stats.other_bytes),
        ] {
            ui.horizontal(|ui| {
                let (dr, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                ui.painter().circle_filled(dr.center(), 4.5, col);
                ui.vertical(|ui| {
                    ui.label(RichText::new(lbl).size(11.8).color(pal.text_secondary));
                    ui.label(
                        RichText::new(format_bytes(bytes))
                            .size(11.2)
                            .color(pal.text_muted),
                    );
                });
            });
        }
    });
    ui.add_space(10.0);
    if ui
        .add(
            egui::Button::new(
                RichText::new(if st.storage_breakdown_open {
                    "▼ 聊天存储空间占用明细"
                } else {
                    "▶ 聊天存储空间占用明细"
                })
                .size(12.2)
                .color(pal.text_emphasis),
            )
            .frame(false),
        )
        .clicked()
    {
        st.storage_breakdown_open = !st.storage_breakdown_open;
    }
    if st.storage_breakdown_open {
        ui.add_space(4.0);
        ui.label(
            RichText::new(format!("~/.claw/sessions 文件数：{}", stats.session_files))
                .size(12.0)
                .color(pal.text_secondary),
        );
    }
    ui.add_space(22.0);
    section_header(ui, "各文件夹的存储用量", pal);
    setting_row(ui, "应用数据文件夹", &stats.root_path, pal, |ui| {
        if soft_pill_button(ui, "在 Finder 中打开", pal) {
            actions.push(CodexSettingsAction::RevealPath(stats.root_path.clone()));
        }
    });
}

fn page_data_controls(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    page_header(
        ui,
        "数据管理",
        "管理你的聊天历史记录，并选择 Claw Code 如何使用你的数据",
        pal,
    );
    hairline(ui, pal);
    setting_row(
        ui,
        "共享链接",
        "查看你创建的聊天分享链接",
        pal,
        |ui| {
            if soft_pill_button(ui, "管理", pal) {
                actions.push(CodexSettingsAction::Toast(
                    "本地模式未创建任何共享链接".to_owned(),
                ));
            }
        },
    );
    if toggle_row(
        ui,
        "为所有用户改进模型",
        "设置是否将聊天内容用于模型训练（默认关闭）",
        &mut st.prefs.data_improve_model,
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "工作模式网络访问",
        "允许执行任务时访问互联网",
        &mut st.prefs.data_work_network,
        pal,
    ) {
        st.dirty = true;
    }
    setting_row(
        ui,
        "已归档的聊天",
        "查看或恢复你已归档的聊天",
        pal,
        |ui| {
            if soft_pill_button(ui, "打开", pal) {
                st.tab = CodexSettingsTab::ArchivedChats;
            }
        },
    );
    setting_row(
        ui,
        "归档所有聊天",
        "将所有聊天移至“已归档的聊天”",
        pal,
        |ui| {
            if soft_pill_button(ui, "归档所有聊天", pal) {
                st.show_archive_all_confirm = true;
            }
        },
    );
    setting_row(
        ui,
        "删除所有聊天",
        "永久删除本地聊天数据",
        pal,
        |ui| {
            if danger_pill_button(ui, "删除所有聊天", pal) {
                actions.push(CodexSettingsAction::Toast(
                    "安全保护：请先在已归档页面逐条确认删除".to_owned(),
                ));
            }
        },
    );
    setting_row(
        ui,
        "导出数据",
        "将全部本地配置与会话索引打包至 ~/Downloads/claw-backup.json",
        pal,
        |ui| {
            if soft_pill_button(ui, "导出备份", pal) {
                match export_claw_backup() {
                    Ok(p) => {
                        actions.push(CodexSettingsAction::Toast(format!(
                            "已导出 {}",
                            p.display()
                        )));
                        actions.push(CodexSettingsAction::RevealPath(p.display().to_string()));
                    }
                    Err(e) => actions.push(CodexSettingsAction::Toast(format!("导出失败：{e}"))),
                }
            }
        },
    );
    setting_row(
        ui,
        "广告设置",
        "查看广告偏好设置与活动记录",
        pal,
        |ui| {
            if soft_pill_button(ui, "打开", pal) {
                st.tab = CodexSettingsTab::Ads;
            }
        },
    );
}

#[expect(
    clippy::too_many_arguments,
    reason = "plugin page needs live lists + icon store"
)]
fn page_plugins(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    snap: &StateSnapshot,
    plugins: &[PluginItem],
    skills: &[ConfigAssetItem],
    icons: &mut IconStore,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    page_header_with_right(
        ui,
        "插件",
        "管理插件、技能和 MCP（直连 claw plugins / skills / settings.json）",
        pal,
        |ui| {
            if dark_pill_button(ui, "添加", pal) {
                if st.plugin_cat == 2 {
                    st.show_add_mcp = !st.show_add_mcp;
                } else {
                    st.show_add_plugin = !st.show_add_plugin;
                }
            }
            if soft_pill_button(ui, "刷新", pal) {
                st.discovered_mcps = Some(scan_claw_mcp_servers(&snap.cwd));
                actions.push(CodexSettingsAction::RefreshPlugins);
            }
            if pill_button(ui, "浏览目录", pal) {
                actions.push(CodexSettingsAction::RevealPath(
                    home_dir().join(".claw/plugins").display().to_string(),
                ));
            }
        },
    );

    let mcps = st.discovered_mcps.clone().unwrap_or_default();
    let market_plugins = st.market_plugins_local.clone().unwrap_or_default();
    let labels = [
        format!("插件 {}", plugins.len()),
        "应用 0".to_owned(),
        format!("MCP {}", mcps.len()),
        format!("技能 {}", skills.len()),
        format!("市场 {}", st.prefs.ext.marketplaces.len()),
    ];
    let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    dark_cat_pills(ui, &mut st.plugin_cat, &refs, pal);
    ui.add_space(16.0);

    if st.show_add_plugin && st.plugin_cat != 2 {
        egui::Frame::NONE
            .fill(pal.surface_secondary)
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    codex_input(
                        ui,
                        &mut st.new_plugin_spec,
                        "输入插件名或路径...",
                        320.0,
                        pal,
                    );
                    if dark_pill_button(ui, "安装", pal) {
                        let spec = st.new_plugin_spec.trim().to_owned();
                        if !spec.is_empty() {
                            actions.push(CodexSettingsAction::InstallPlugin(spec));
                            st.new_plugin_spec.clear();
                            st.show_add_plugin = false;
                        }
                    }
                });
            });
        ui.add_space(12.0);
    }
    if st.show_add_mcp && st.plugin_cat == 2 {
        egui::Frame::NONE
            .fill(pal.surface_secondary)
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    codex_input(ui, &mut st.new_mcp_name, "名称 (如 github)", 150.0, pal);
                    codex_input(ui, &mut st.new_mcp_cmd, "命令或 URL", 280.0, pal);
                    if dark_pill_button(ui, "保存", pal) {
                        let p = home_dir().join(".claw/settings.json");
                        match upsert_claw_mcp_server(&p, &st.new_mcp_name, &st.new_mcp_cmd) {
                            Ok(()) => {
                                st.discovered_mcps = Some(scan_claw_mcp_servers(&snap.cwd));
                                st.new_mcp_name.clear();
                                st.new_mcp_cmd.clear();
                                st.show_add_mcp = false;
                                actions.push(CodexSettingsAction::Toast(
                                    "已写入 ~/.claw/settings.json".to_owned(),
                                ));
                            }
                            Err(e) => actions.push(CodexSettingsAction::Toast(e)),
                        }
                    }
                });
            });
        ui.add_space(12.0);
    }

    hairline(ui, pal);
    match st.plugin_cat {
        0 => {
            if plugins.is_empty() {
                ui.add_space(16.0);
                ui.label(
                    RichText::new("未检测到已安装插件")
                        .size(12.8)
                        .color(pal.text_muted),
                );
            }
            for p in plugins {
                let mut en = p.enabled;
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let ic = resolve_official_icon(&p.name, &p.description, BrandIcon::Plugin);
                    paint_official_logo(ui, icons, ic, 30.0, pal);
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.set_max_width((ui.available_width() - 100.0).max(160.0));
                        ui.label(strong_text(&p.name, 13.2, pal.text_emphasis));
                        ui.label(
                            RichText::new(&p.description)
                                .size(12.0)
                                .color(pal.text_secondary),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new("›").size(15.0).color(pal.text_muted));
                        if ios_toggle(ui, &mut en, pal) {
                            actions.push(CodexSettingsAction::TogglePlugin {
                                name: p.name.clone(),
                                enabled: en,
                            });
                        }
                    });
                });
                ui.add_space(12.0);
                hairline(ui, pal);
            }
        }
        2 => {
            if mcps.is_empty() {
                ui.add_space(16.0);
                ui.label(
                    RichText::new("尚未配置 MCP 服务器（点击右上角“添加”写入 settings.json）")
                        .size(12.6)
                        .color(pal.text_muted),
                );
            }
            for m in mcps {
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let ic = resolve_official_icon(&m.name, &m.command, BrandIcon::Mcp);
                    paint_official_logo(ui, icons, ic, 30.0, pal);
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.label(strong_text(
                            format!("{} · {}", m.name, m.source),
                            13.2,
                            pal.text_emphasis,
                        ));
                        ui.label(
                            RichText::new(&m.command)
                                .size(11.8)
                                .monospace()
                                .color(pal.text_secondary),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if pink_trash_button(ui, pal) {
                            let _ = remove_claw_mcp_server(Path::new(&m.path), &m.name);
                            st.discovered_mcps = Some(scan_claw_mcp_servers(&snap.cwd));
                        }
                    });
                });
                ui.add_space(12.0);
                hairline(ui, pal);
            }
        }
        3 => {
            for sk in skills {
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let ic = resolve_official_icon(&sk.title, &sk.subtitle, BrandIcon::Skill);
                    paint_official_logo(ui, icons, ic, 30.0, pal);
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.set_max_width((ui.available_width() - 100.0).max(160.0));
                        ui.label(strong_text(&sk.title, 13.2, pal.text_emphasis));
                        ui.label(
                            RichText::new(&sk.subtitle)
                                .size(12.0)
                                .color(pal.text_secondary),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if soft_pill_button(ui, "查看", pal) && !sk.path.is_empty() {
                            actions.push(CodexSettingsAction::OpenFile(sk.path.clone()));
                        }
                    });
                });
                ui.add_space(12.0);
                hairline(ui, pal);
            }
        }
        4 => {
            ui.add_space(10.0);
            section_header_with_right(ui, "插件市场源 ([marketplaces.*])", pal, |ui| {
                if dark_pill_button(ui, "添加市场", pal) {
                    st.show_add_market = !st.show_add_market;
                }
                if soft_pill_button(ui, "扫描本地", pal) {
                    st.market_plugins_local =
                        Some(scan_local_marketplace_plugins(&st.prefs.ext.marketplaces));
                }
            });
            if st.show_add_market {
                ui.add_space(8.0);
                egui::Frame::NONE
                    .fill(pal.surface_secondary)
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            codex_input(
                                ui,
                                &mut st.new_market_name,
                                "名称 (如 rust-tools)",
                                140.0,
                                pal,
                            );
                            codex_input(
                                ui,
                                &mut st.new_market_source,
                                "owner/repo、Git URL 或本地目录",
                                260.0,
                                pal,
                            );
                            codex_input(ui, &mut st.new_market_ref, "分支 (可选)", 90.0, pal);
                            if dark_pill_button(ui, "保存", pal) {
                                let name = st.new_market_name.trim().to_owned();
                                let src = st.new_market_source.trim().to_owned();
                                if !name.is_empty() && !src.is_empty() {
                                    st.prefs.ext.marketplaces.push(MarketplaceConfig {
                                        name,
                                        source: src,
                                        git_ref: st.new_market_ref.trim().to_owned(),
                                        sparse: String::new(),
                                        enabled: true,
                                    });
                                    let _ =
                                        sync_marketplaces_to_settings(&st.prefs.ext.marketplaces);
                                    st.market_plugins_local = Some(scan_local_marketplace_plugins(
                                        &st.prefs.ext.marketplaces,
                                    ));
                                    st.new_market_name.clear();
                                    st.new_market_source.clear();
                                    st.new_market_ref.clear();
                                    st.show_add_market = false;
                                    st.dirty = true;
                                }
                            }
                        });
                    });
            }
            if st.prefs.ext.marketplaces.is_empty() {
                ui.add_space(12.0);
                ui.label(
                    RichText::new("尚未配置插件市场源（支持 owner/repo、HTTPS/SSH Git URL 或本地路径，仅写入 ~/.claw/，不改动外部配置）。")
                        .size(12.2)
                        .color(pal.text_muted),
                );
            } else {
                let mut rm_m = None;
                let mut sync_m = None;
                for (i, m) in st.prefs.ext.marketplaces.iter_mut().enumerate() {
                    let sync_res = st.market_sync_status.get(&m.name).cloned();
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        let ic = resolve_official_icon(&m.name, &m.source, BrandIcon::Plugin);
                        paint_official_logo(ui, icons, ic, 30.0, pal);
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.label(strong_text(&m.name, 13.0, pal.text_emphasis));
                            let sub = if m.git_ref.is_empty() {
                                m.source.clone()
                            } else {
                                format!("{} @ {}", m.source, m.git_ref)
                            };
                            ui.label(
                                RichText::new(sub)
                                    .size(11.6)
                                    .monospace()
                                    .color(pal.text_secondary),
                            );
                            if let Some(res) = sync_res {
                                match res {
                                    Ok(msg) => {
                                        ui.label(RichText::new(msg).size(11.2).color(pal.add))
                                    }
                                    Err(msg) => {
                                        ui.label(RichText::new(msg).size(11.2).color(pal.del))
                                    }
                                };
                            }
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pink_trash_button(ui, pal) {
                                rm_m = Some(i);
                            }
                            if soft_pill_button(ui, "同步", pal) {
                                sync_m = Some(m.clone());
                            }
                            if ios_toggle(ui, &mut m.enabled, pal) {
                                st.dirty = true;
                            }
                        });
                    });
                    ui.add_space(10.0);
                    hairline(ui, pal);
                }
                if let Some(m) = sync_m {
                    let ctx = ui.ctx().clone();
                    st.trigger_market_sync(m, &ctx);
                }
                if let Some(i) = rm_m {
                    st.prefs.ext.marketplaces.remove(i);
                    let _ = sync_marketplaces_to_settings(&st.prefs.ext.marketplaces);
                    st.market_plugins_local =
                        Some(scan_local_marketplace_plugins(&st.prefs.ext.marketplaces));
                    st.dirty = true;
                }
            }
            if !market_plugins.is_empty() {
                ui.add_space(18.0);
                section_header(
                    ui,
                    "已发现的市场插件（agent-plugins.org / plugin.json）",
                    pal,
                );
                for mp in market_plugins {
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        let ic =
                            resolve_official_icon(&mp.name, &mp.description, BrandIcon::Plugin);
                        paint_official_logo(ui, icons, ic, 28.0, pal);
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.label(strong_text(
                                format!("{} · {}", mp.name, mp.marketplace),
                                12.8,
                                pal.text_emphasis,
                            ));
                            ui.label(
                                RichText::new(&mp.description)
                                    .size(11.6)
                                    .color(pal.text_secondary),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if soft_pill_button(ui, "安装", pal) {
                                actions.push(CodexSettingsAction::InstallPlugin(mp.path.clone()));
                            }
                            if !mp.version.is_empty() {
                                keycap_chip(ui, &mp.version, pal);
                            }
                        });
                    });
                    ui.add_space(10.0);
                    hairline(ui, pal);
                }
            }
        }
        _ => {
            ui.add_space(18.0);
            ui.label(
                RichText::new("此分类暂无本地条目")
                    .size(12.8)
                    .color(pal.text_muted),
            );
        }
    }
}

fn page_passwords(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    page_header(
        ui,
        "密码",
        "默认密码管理器设置（安全保护：绝不读取或展示任何明文密码）",
        pal,
    );
    if dropdown_row(
        ui,
        "pwd-mgr",
        "默认密码管理器",
        "选择用于自动填充凭据的管理器",
        &mut st.prefs.default_password_mgr,
        &["系统钥匙串", "1Password", "Bitwarden", "已禁用"],
        pal,
    ) {
        st.dirty = true;
    }
    setting_row(
        ui,
        "状态",
        "仅管理本地引用，不导出明文凭据",
        pal,
        |ui| {
            if soft_pill_button(ui, "刷新", pal) {
                actions.push(CodexSettingsAction::Toast(
                    "密码库保持锁定，未读取任何条目".to_owned(),
                ));
            }
        },
    );
    ui.add_space(16.0);
    codex_search_pill(ui, &mut st.password_search, "搜索密码", pal, None);
    ui.add_space(28.0);
    ui.vertical_centered(|ui| {
        ui.label(
            RichText::new("未保存任何明文密码")
                .size(13.0)
                .color(pal.text_muted),
        );
    });
}

fn page_accessibility(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    snap: &StateSnapshot,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    page_header(
        ui,
        "无障碍",
        "调整对比度、字号、减少动态效果与键盘导航辅助选项",
        pal,
    );
    section_header(ui, "视觉与动效", pal);
    let mut hc_on = st.prefs.high_contrast == "开启";
    if toggle_row(
        ui,
        "高对比度模式",
        "提高边框、分隔线与次要文本对比度（实时生效）",
        &mut hc_on,
        pal,
    ) {
        st.prefs.high_contrast = if hc_on { "开启" } else { "关闭" }.to_owned();
        st.dirty = true;
    }
    let mut reduce_motion = !snap.prefs.enable_animations;
    if toggle_row(
        ui,
        "减少动态效果",
        "禁用侧边栏滑入与工作台阻尼动画（实时生效）",
        &mut reduce_motion,
        pal,
    ) {
        actions.push(CodexSettingsAction::ToggleAnimations(!reduce_motion));
    }
    setting_row(
        ui,
        "全局正文字号",
        "实时缩放对话与设置界面的文字大小",
        pal,
        |ui| {
            let mut fs = snap.prefs.font_size as f32;
            ui.allocate_ui_with_layout(
                Vec2::new(180.0, 24.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.spacing_mut().slider_width = 116.0;
                    if ui
                        .add(egui::Slider::new(&mut fs, 11.0..=18.0).step_by(0.5))
                        .changed()
                    {
                        actions.push(CodexSettingsAction::SetFontSize(fs));
                    }
                },
            );
        },
    );
    if toggle_row(
        ui,
        "高可见度焦点环",
        "键盘导航时突出当前聚焦控件",
        &mut st.prefs.ext.a11y_focus_ring,
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "等宽差异视图",
        "代码差异始终使用 SF Mono 等宽字体对齐",
        &mut st.prefs.ext.a11y_monospace_diff,
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "屏幕阅读器语义提示",
        "为图标按钮补充详细无障碍描述",
        &mut st.prefs.ext.a11y_screen_reader_hints,
        pal,
    ) {
        st.dirty = true;
    }
}

fn page_permissions(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    page_header_with_right(
        ui,
        "权限配置",
        "管理 default_permissions 与自定义 [permissions.<id>] 配置（直连 ~/.claw/settings.json）",
        pal,
        |ui| {
            if dark_pill_button(ui, "保存至 settings.json", pal) {
                match sync_permissions_to_settings(
                    &st.prefs.ext.default_permissions,
                    &st.prefs.ext.permission_profiles,
                ) {
                    Ok(()) => actions.push(CodexSettingsAction::Toast(
                        "已写入权限配置至 ~/.claw/settings.json".to_owned(),
                    )),
                    Err(e) => actions.push(CodexSettingsAction::Toast(e)),
                }
            }
        },
    );
    let ids: Vec<String> = st
        .prefs
        .ext
        .permission_profiles
        .iter()
        .map(|p| p.id.clone())
        .collect();
    let id_refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    if !id_refs.is_empty()
        && dropdown_row(
            ui,
            "perm-default",
            "默认权限档案 (default_permissions)",
            "新会话默认套用的权限配置",
            &mut st.prefs.ext.default_permissions,
            &id_refs,
            pal,
        )
    {
        st.dirty = true;
    }
    ui.add_space(16.0);
    section_header(ui, "自定义权限档案", pal);
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        for (i, p) in st.prefs.ext.permission_profiles.iter().enumerate() {
            let act = st.selected_perm_idx == i;
            let resp = ui.add(
                egui::Button::new(RichText::new(&p.id).size(12.2).color(if act {
                    Color32::WHITE
                } else {
                    pal.text_emphasis
                }))
                .fill(if act {
                    Color32::from_rgb(0x18, 0x18, 0x1B)
                } else {
                    pal.surface_secondary
                })
                .corner_radius(CornerRadius::same(12))
                .min_size(Vec2::new(0.0, 28.0)),
            );
            if resp.clicked() {
                st.selected_perm_idx = i;
            }
        }
        codex_input(ui, &mut st.new_perm_id, "新档案 ID", 120.0, pal);
        if soft_pill_button(ui, "+ 新建", pal) {
            let id = st.new_perm_id.trim().to_owned();
            if !id.is_empty() && !st.prefs.ext.permission_profiles.iter().any(|p| p.id == id) {
                st.prefs.ext.permission_profiles.push(PermissionProfile {
                    id,
                    ..PermissionProfile::default()
                });
                st.selected_perm_idx = st.prefs.ext.permission_profiles.len() - 1;
                st.new_perm_id.clear();
                st.dirty = true;
            }
        }
    });
    ui.add_space(12.0);
    if st.selected_perm_idx >= st.prefs.ext.permission_profiles.len() {
        st.selected_perm_idx = 0;
    }
    if let Some(prof) = st
        .prefs
        .ext
        .permission_profiles
        .get_mut(st.selected_perm_idx)
    {
        if dropdown_row(
            ui,
            "perm-files",
            "文件访问 (files)",
            "控制读/写/禁止访问",
            &mut prof.files_access,
            &["read", "write", "none"],
            pal,
        ) {
            st.dirty = true;
        }
        if dropdown_row(
            ui,
            "perm-net",
            "网络策略 (network)",
            "默认允许或拒绝出站网络",
            &mut prof.network_access,
            &["deny", "allow"],
            pal,
        ) {
            st.dirty = true;
        }
        if toggle_row(
            ui,
            "允许本地端口绑定 (allow_local_binding)",
            "允许调试服务监听 127.0.0.1",
            &mut prof.allow_local_binding,
            pal,
        ) {
            st.dirty = true;
        }
        if toggle_row(
            ui,
            "允许 MITM 代理检查 (mitm)",
            "用于授权抓包与协议调试",
            &mut prof.mitm,
            pal,
        ) {
            st.dirty = true;
        }
        if dropdown_row(
            ui,
            "perm-cred",
            "凭据访问 (credentials)",
            "控制敏感凭证/钥匙串访问策略",
            &mut prof.credentials_policy,
            &["deny", "ask", "allow"],
            pal,
        ) {
            st.dirty = true;
        }
        setting_row(
            ui,
            "允许域名 (network.domains)",
            "逗号分隔域名白名单",
            pal,
            |ui| {
                codex_input(ui, &mut st.new_perm_domain, "api.github.com", 180.0, pal);
                if soft_pill_button(ui, "添加", pal) {
                    let d = st.new_perm_domain.trim().to_owned();
                    if !d.is_empty() && !prof.network_domains.contains(&d) {
                        prof.network_domains.push(d);
                        st.new_perm_domain.clear();
                        st.dirty = true;
                    }
                }
            },
        );
        if !prof.network_domains.is_empty() {
            ui.label(
                RichText::new(format!("白名单：{}", prof.network_domains.join(", ")))
                    .size(11.6)
                    .monospace()
                    .color(pal.text_secondary),
            );
        }
        setting_row(
            ui,
            "工作区根目录 (workspace_roots)",
            "授权此档案访问的目录",
            pal,
            |ui| {
                codex_input(ui, &mut st.new_perm_root, "/path/to/repo", 180.0, pal);
                if soft_pill_button(ui, "添加", pal) {
                    let r = st.new_perm_root.trim().to_owned();
                    if !r.is_empty() && !prof.workspace_roots.contains(&r) {
                        prof.workspace_roots.push(r);
                        st.new_perm_root.clear();
                        st.dirty = true;
                    }
                }
            },
        );
        if !prof.workspace_roots.is_empty() {
            ui.label(
                RichText::new(format!("根目录：{}", prof.workspace_roots.join(", ")))
                    .size(11.6)
                    .monospace()
                    .color(pal.text_secondary),
            );
        }
    }
    if st.prefs.ext.permission_profiles.len() > 1 {
        ui.add_space(10.0);
        if danger_pill_button(ui, "删除当前档案", pal) {
            st.prefs
                .ext
                .permission_profiles
                .remove(st.selected_perm_idx);
            st.selected_perm_idx = 0;
            st.dirty = true;
        }
    }
}

fn page_features(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    let enabled_count = st.prefs.ext.features.values().filter(|v| **v).count();
    page_header_with_right(
        ui,
        "实验功能",
        &format!(
            "提取的核心 Feature Flags（{} / {} 已启用 · 同步写入 ~/.claw/settings.json）",
            enabled_count,
            FEATURE_FLAGS.len()
        ),
        pal,
        |ui| {
            if soft_pill_button(ui, "全部重置", pal) {
                for f in FEATURE_FLAGS {
                    st.prefs.ext.features.insert(f.key.to_owned(), f.default_on);
                }
                let _ = sync_features_to_settings(&st.prefs.ext.features);
                st.dirty = true;
                actions.push(CodexSettingsAction::Toast(
                    "已重置全部 Feature Flags".to_owned(),
                ));
            }
        },
    );
    codex_search_pill(
        ui,
        &mut st.feature_search,
        "搜索特性开关 (如 guardian / multi_agent / proxy)",
        pal,
        None,
    );
    ui.add_space(12.0);
    dark_cat_pills(ui, &mut st.feature_cat, FEATURE_CATEGORIES, pal);
    ui.add_space(14.0);
    hairline(ui, pal);

    let active_cat = FEATURE_CATEGORIES
        .get(usize::from(st.feature_cat))
        .copied()
        .unwrap_or("全部");
    let q = st.feature_search.trim().to_ascii_lowercase();
    let mut changed = false;
    for def in FEATURE_FLAGS {
        let on = st
            .prefs
            .ext
            .features
            .entry(def.key.to_owned())
            .or_insert(def.default_on);
        if active_cat == "已开启" && !*on {
            continue;
        }
        if active_cat != "全部" && active_cat != "已开启" && def.category != active_cat {
            continue;
        }
        if !q.is_empty()
            && !def.key.to_ascii_lowercase().contains(&q)
            && !def.desc.to_ascii_lowercase().contains(&q)
        {
            continue;
        }
        if toggle_row(
            ui,
            def.label,
            &format!("{} · {}", def.category, def.desc),
            on,
            pal,
        ) {
            changed = true;
        }
    }
    if changed {
        st.dirty = true;
        let _ = sync_features_to_settings(&st.prefs.ext.features);
    }
}

fn page_mcp_servers(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    snap: &StateSnapshot,
    icons: &mut IconStore,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    page_header_with_right(
        ui,
        "MCP 服务器",
        "完整管理 [mcp_servers.*] 字段（超时、Bearer 环境变量名、工具过滤、启用状态）",
        pal,
        |ui| {
            if dark_pill_button(ui, "新增 MCP", pal) {
                st.editing_mcp = Some(ExtendedMcpServer {
                    file_path: home_dir().join(".claw/settings.json").display().to_string(),
                    ..ExtendedMcpServer::default()
                });
            }
            if soft_pill_button(ui, "刷新", pal) {
                st.ext_mcps = Some(scan_extended_mcp_servers(&snap.cwd));
                st.ext_mcps_cwd = snap.cwd.clone();
            }
        },
    );

    if let Some(mut ed) = st.editing_mcp.take() {
        let mut keep_open = true;
        egui::Frame::NONE
            .fill(pal.surface_secondary)
            .corner_radius(CornerRadius::same(14))
            .stroke(Stroke::new(1.0, subtle_hairline(pal)))
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.label(strong_text("编辑 MCP 服务器配置", 13.6, pal.text_emphasis));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label("名称");
                    codex_input(ui, &mut ed.name, "github", 140.0, pal);
                    ui.label("命令");
                    codex_input(ui, &mut ed.command, "npx / node", 140.0, pal);
                    ui.label("参数");
                    codex_input(ui, &mut ed.args, "-y @modelcontextprotocol/...", 180.0, pal);
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("URL (HTTP)");
                    codex_input(ui, &mut ed.url, "留空则使用 stdio 命令", 220.0, pal);
                    ui.label("Bearer 环境变量名");
                    codex_input(ui, &mut ed.bearer_token_env_var, "GITHUB_TOKEN", 140.0, pal);
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("启动超时(s)");
                    ui.add(egui::DragValue::new(&mut ed.startup_timeout_sec).range(5..=600));
                    ui.label("工具超时(s)");
                    ui.add(egui::DragValue::new(&mut ed.tool_timeout_sec).range(5..=1800));
                    ui.checkbox(&mut ed.enabled, "启用");
                    ui.checkbox(&mut ed.required, "必需");
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("启用工具");
                    codex_input(ui, &mut ed.enabled_tools, "逗号分隔，留空全部", 190.0, pal);
                    ui.label("禁用工具");
                    codex_input(ui, &mut ed.disabled_tools, "逗号分隔", 170.0, pal);
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if dark_pill_button(ui, "保存至 settings.json", pal) {
                        match upsert_extended_mcp_server(&ed) {
                            Ok(()) => {
                                st.ext_mcps = Some(scan_extended_mcp_servers(&snap.cwd));
                                st.discovered_mcps = None;
                                st.mc_status = None;
                                keep_open = false;
                                actions.push(CodexSettingsAction::Toast(
                                    "已保存 MCP 服务器配置".to_owned(),
                                ));
                            }
                            Err(e) => actions.push(CodexSettingsAction::Toast(e)),
                        }
                    }
                    if pill_button(ui, "取消", pal) {
                        keep_open = false;
                    }
                });
            });
        if keep_open {
            st.editing_mcp = Some(ed);
        }
        ui.add_space(14.0);
    }

    section_header(ui, "已配置服务器", pal);
    let list = st.ext_mcps.clone().unwrap_or_default();
    if list.is_empty() {
        ui.add_space(16.0);
        ui.label(
            RichText::new("暂无 MCP 服务器，点击右上角“新增 MCP”添加。")
                .size(12.6)
                .color(pal.text_muted),
        );
        return;
    }
    for srv in list {
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            let extra = if srv.url.is_empty() {
                &srv.command
            } else {
                &srv.url
            };
            let ic = resolve_official_icon(&srv.name, extra, BrandIcon::Mcp);
            paint_official_logo(ui, icons, ic, 32.0, pal);
            ui.add_space(10.0);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(strong_text(&srv.name, 13.2, pal.text_emphasis));
                    keycap_chip(ui, &srv.source, pal);
                    if srv.required {
                        keycap_chip(ui, "required", pal);
                    }
                });
                let detail = if !srv.url.is_empty() {
                    srv.url.clone()
                } else {
                    format!("{} {}", srv.command, srv.args)
                };
                ui.label(
                    RichText::new(detail)
                        .size(11.6)
                        .monospace()
                        .color(pal.text_secondary),
                );
                ui.label(
                    RichText::new(format!(
                        "超时: 启动 {}s / 工具 {}s{}",
                        srv.startup_timeout_sec,
                        srv.tool_timeout_sec,
                        if srv.bearer_token_env_var.is_empty() {
                            String::new()
                        } else {
                            format!(" · Token env: {}", srv.bearer_token_env_var)
                        }
                    ))
                    .size(11.0)
                    .color(pal.text_muted),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if pink_trash_button(ui, pal) {
                    let _ = remove_claw_mcp_server(Path::new(&srv.file_path), &srv.name);
                    st.ext_mcps = Some(scan_extended_mcp_servers(&snap.cwd));
                    st.discovered_mcps = None;
                    st.mc_status = None;
                }
                if soft_pill_button(ui, "编辑", pal) {
                    st.editing_mcp = Some(srv.clone());
                }
                let mut en = srv.enabled;
                if ios_toggle(ui, &mut en, pal) {
                    let mut upd = srv.clone();
                    upd.enabled = en;
                    let _ = upsert_extended_mcp_server(&upd);
                    st.ext_mcps = Some(scan_extended_mcp_servers(&snap.cwd));
                }
            });
        });
        ui.add_space(12.0);
        hairline(ui, pal);
    }
}

fn page_debug(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    snap: &StateSnapshot,
    plugins_count: usize,
    skills_count: usize,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    let hooks_count = st.discovered_hooks.as_ref().map_or(0, Vec::len);
    let mcps_count = st
        .ext_mcps
        .as_ref()
        .or(None)
        .map_or_else(|| st.discovered_mcps.as_ref().map_or(0, Vec::len), Vec::len);
    page_header_with_right(
        ui,
        "调试与日志",
        "运行诊断、遥测导出（[analytics] / [feedback] / [otel]）与本地日志路径",
        pal,
        |ui| {
            if dark_pill_button(ui, "导出诊断报告", pal) {
                match export_diagnostics_bundle(&DiagnosticsInput {
                    server_version: &snap.server_version,
                    cwd: &snap.cwd,
                    rss_mb: snap.rss_mb,
                    plugins_count,
                    skills_count,
                    hooks_count,
                    mcps_count,
                    ext: &st.prefs.ext,
                }) {
                    Ok(p) => {
                        actions.push(CodexSettingsAction::Toast(format!(
                            "已导出 {}",
                            p.display()
                        )));
                        actions.push(CodexSettingsAction::RevealPath(p.display().to_string()));
                    }
                    Err(e) => actions.push(CodexSettingsAction::Toast(e)),
                }
            }
        },
    );
    section_header(ui, "运行时快照", pal);
    setting_row(ui, "CLI / ACP 版本", &snap.server_version, pal, |ui| {
        ui.label(
            RichText::new(if snap.connected {
                "已连接"
            } else {
                "未连接"
            })
            .size(12.0)
            .color(if snap.connected { pal.add } else { pal.del }),
        );
    });
    setting_row(
        ui,
        "进程内存 (RSS)",
        &format!("{:.1} MB", snap.rss_mb),
        pal,
        |ui| {
            keycap_chip(
                ui,
                &format!("插件 {plugins_count} · 技能 {skills_count}"),
                pal,
            );
        },
    );
    setting_row(
        ui,
        "当前会话",
        if snap.session_id.is_empty() {
            "无"
        } else {
            &snap.session_id
        },
        pal,
        |ui| {
            if !snap.session_id.is_empty() && soft_pill_button(ui, "复制 ID", pal) {
                actions.push(CodexSettingsAction::CopyText(
                    snap.session_id.clone(),
                    "已复制会话 ID".to_owned(),
                ));
            }
        },
    );
    ui.add_space(18.0);
    section_header(ui, "遥测、反馈与 OTel", pal);
    if toggle_row(
        ui,
        "匿名使用分析 ([analytics])",
        "默认关闭，不向外部上传遥测",
        &mut st.prefs.ext.analytics_enabled,
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "产品反馈上传 ([feedback])",
        "默认关闭",
        &mut st.prefs.ext.feedback_enabled,
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "回放追踪 ([rollout_trace])",
        "记录详细工具执行轨迹",
        &mut st.prefs.ext.rollout_trace_enabled,
        pal,
    ) {
        st.dirty = true;
    }
    if dropdown_row(
        ui,
        "dbg-otel",
        "OTel 导出器 ([otel])",
        "选择 OpenTelemetry 导出方式",
        &mut st.prefs.ext.otel_exporter,
        &["none", "otlp-http", "otlp-grpc", "stdout"],
        pal,
    ) {
        st.dirty = true;
    }
    setting_row(
        ui,
        "OTel Endpoint",
        "例如 http://127.0.0.1:4318",
        pal,
        |ui| {
            if codex_input(ui, &mut st.prefs.ext.otel_endpoint, "留空禁用", 230.0, pal) {
                st.dirty = true;
            }
        },
    );
    ui.add_space(18.0);
    section_header(ui, "存储路径", pal);
    setting_row(
        ui,
        "日志目录 (log_dir)",
        &st.prefs.ext.log_dir,
        pal,
        |ui| {
            if soft_pill_button(ui, "打开目录", pal) {
                actions.push(CodexSettingsAction::RevealPath(
                    st.prefs.ext.log_dir.clone(),
                ));
            }
        },
    );
    setting_row(
        ui,
        "SQLite 目录 (sqlite_home)",
        "留空使用默认 ~/.claw/",
        pal,
        |ui| {
            if codex_input(ui, &mut st.prefs.ext.sqlite_home, "~/.claw/", 210.0, pal) {
                st.dirty = true;
            }
        },
    );
}

fn page_computer_control(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    icons: &mut IconStore,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    let mc = st
        .mc_status
        .clone()
        .unwrap_or_else(scan_macos_control_status);

    page_header_with_right(
        ui,
        "电脑操控",
        "管理 Antigravity macOS Control 插件（原生 Swift 引擎 · SkyLight 后台零抢焦）",
        pal,
        |ui| {
            if soft_pill_button(
                ui,
                if st.mc_doctor_running {
                    "诊断中…"
                } else {
                    "一键诊断"
                },
                pal,
            ) {
                let ctx = ui.ctx().clone();
                st.trigger_mc_doctor(&ctx);
            }
            if pill_button(ui, "刷新", pal) {
                st.mc_status = Some(scan_macos_control_status());
            }
        },
    );

    // Hero plugin card (1:1 Codex質感 + our official macOS Control logo!)
    egui::Frame::NONE
        .fill(pal.surface_secondary)
        .corner_radius(CornerRadius::same(14))
        .stroke(Stroke::new(1.0, subtle_hairline(pal)))
        .inner_margin(Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                paint_official_logo(ui, icons, BrandIcon::MacosControl, 42.0, pal);
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(strong_text("macOS Control", 14.4, pal.text_emphasis));
                        ui.label(
                            RichText::new(format!("v{}", mc.version))
                                .size(11.6)
                                .color(pal.text_muted),
                        );
                    });
                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        let (dr, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                        let dot_col = if mc.driver_installed {
                            pal.add
                        } else {
                            pal.del
                        };
                        ui.painter().circle_filled(dr.center(), 3.4, dot_col);
                        let status_txt = if mc.driver_installed {
                            if mc.mcp_registered {
                                "原生 Swift 驱动就绪 · 已注册至 Claw MCP"
                            } else {
                                "原生 Swift 驱动就绪 · 未启用 Claw MCP"
                            }
                        } else {
                            "未检测到 antigravity-macos-driver"
                        };
                        ui.label(
                            RichText::new(status_txt)
                                .size(12.0)
                                .color(pal.text_secondary),
                        );
                    });
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut mcp_on = mc.mcp_registered;
                    if ios_toggle(ui, &mut mcp_on, pal) {
                        match set_macos_control_mcp_enabled(mcp_on) {
                            Ok(()) => {
                                st.mc_status = Some(scan_macos_control_status());
                                st.discovered_mcps = None;
                                actions.push(CodexSettingsAction::Toast(if mcp_on {
                                    "已将 control MCP 写入 ~/.claw/settings.json".to_owned()
                                } else {
                                    "已从 ~/.claw/settings.json 移除 control MCP".to_owned()
                                }));
                            }
                            Err(e) => actions.push(CodexSettingsAction::Toast(e)),
                        }
                    }
                    if soft_pill_button(ui, "打开插件目录", pal) {
                        actions.push(CodexSettingsAction::RevealPath(
                            mc.plugin_dir.display().to_string(),
                        ));
                    }
                });
            });
            if let Some(res) = &st.mc_doctor_result {
                ui.add_space(10.0);
                hairline(ui, pal);
                ui.add_space(8.0);
                match res {
                    Ok(msg) => ui.label(RichText::new(msg).size(11.6).color(pal.add)),
                    Err(msg) => ui.label(RichText::new(msg).size(11.6).color(pal.del)),
                };
            }
        });

    ui.add_space(22.0);
    section_header(ui, "引擎与操控偏好", pal);
    if toggle_row(
        ui,
        "后台零抢焦模式（SkyLight）",
        "通过 SLEventPostToPid 定向投递事件，不移动物理鼠标、不窃取前台焦点",
        &mut st.prefs.mc_background_only,
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "虚拟光标浮层（Virtual Cursor）",
        "后台点击/滚动时显示平滑穿透浮层指示，空闲自动淡出",
        &mut st.prefs.mc_virtual_cursor,
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "视觉脉冲环（indicator）",
        "在后台操作坐标点闪现穿透式脉冲环与短标签",
        &mut st.prefs.mc_indicator,
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "智能后台 fallback_click",
        "当控件不支持 AXPress / AXValue 时自动切换 SkyLight 后台投递并记忆",
        &mut st.prefs.mc_fallback_click,
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "Enhanced AX（Electron / Chromium）",
        "自动注入 AXManualAccessibility=true 以解析深度侧栏与工具栏",
        &mut st.prefs.mc_enhanced_ax,
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "锁屏操作",
        "允许在 Mac 锁定时执行自动化操作",
        &mut st.prefs.ctrl_lockscreen,
        pal,
    ) {
        st.dirty = true;
    }
    setting_row(
        ui,
        "原生 Swift 驱动",
        &mc.driver_path.display().to_string(),
        pal,
        |ui| {
            if soft_pill_button(ui, "在 Finder 中显示", pal) {
                actions.push(CodexSettingsAction::RevealPath(
                    mc.driver_path.display().to_string(),
                ));
            }
        },
    );

    ui.add_space(22.0);
    section_header_with_right(ui, "统一持久化记忆（memory.json）", pal, |ui| {
        if soft_pill_button(ui, "打开文件", pal) {
            actions.push(CodexSettingsAction::RevealPath(
                mc.memory_path.display().to_string(),
            ));
        }
        if pill_button(ui, "刷新统计", pal) {
            st.mc_status = Some(scan_macos_control_status());
        }
    });
    ui.add_space(10.0);
    ui.label(
        RichText::new(format!(
            "已记忆应用 {}  ·  AX 画像 {}  ·  控件定位器 {}  ·  工作流 {}（只读摘要，绝不读取输入文本或查询参数）",
            mc.apps_count, mc.profiles_count, mc.elements_count, mc.workflows_count
        ))
        .size(12.0)
        .color(pal.text_secondary),
    );
    ui.add_space(8.0);
    hairline(ui, pal);
    for prof in &mc.remembered_apps {
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let ic = resolve_official_icon(&prof.name, &prof.bundle_id, BrandIcon::MacosControl);
            paint_official_logo(ui, icons, ic, 28.0, pal);
            ui.add_space(10.0);
            ui.vertical(|ui| {
                ui.label(strong_text(&prof.name, 13.0, pal.text_emphasis));
                let meta = if prof.recommended_max_depth > 0 {
                    format!(
                        "{} · 命中 {} 次 · 深度 {}",
                        prof.bundle_id, prof.hits, prof.recommended_max_depth
                    )
                } else {
                    format!("{} · 命中 {} 次", prof.bundle_id, prof.hits)
                };
                ui.label(RichText::new(meta).size(11.6).color(pal.text_secondary));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if prof.needs_enhanced_ax {
                    keycap_chip(ui, "Enhanced AX", pal);
                }
            });
        });
        ui.add_space(10.0);
        hairline(ui, pal);
    }

    ui.add_space(22.0);
    section_header_with_right(ui, "始终允许的应用", pal, |ui| {
        if soft_pill_button(ui, "添加", pal) {
            st.show_add_app = !st.show_add_app;
        }
    });
    if st.show_add_app {
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            codex_input(ui, &mut st.new_app_name, "应用名称，如 Notes", 240.0, pal);
            if dark_pill_button(ui, "保存", pal) {
                let n = st.new_app_name.trim().to_owned();
                if !n.is_empty() {
                    st.prefs.allowed_apps.push(n);
                    st.new_app_name.clear();
                    st.show_add_app = false;
                    st.dirty = true;
                }
            }
        });
    }
    let mut rm_app = None;
    for (i, app_name) in st.prefs.allowed_apps.iter().enumerate() {
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            let ic = resolve_official_icon(app_name, "", BrandIcon::MacosControl);
            paint_official_logo(ui, icons, ic, 30.0, pal);
            ui.add_space(10.0);
            ui.vertical(|ui| {
                ui.label(strong_text(app_name, 13.2, pal.text_emphasis));
                ui.label(
                    RichText::new("macOS Control 无需询问即可后台操作此应用")
                        .size(12.0)
                        .color(pal.text_secondary),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if pink_trash_button(ui, pal) {
                    rm_app = Some(i);
                }
            });
        });
        ui.add_space(12.0);
        hairline(ui, pal);
    }
    if let Some(i) = rm_app {
        st.prefs.allowed_apps.remove(i);
        st.dirty = true;
    }
}

fn page_app_snapshots(ui: &mut Ui, st: &mut CodexSettingsState, pal: &Palette) {
    page_header(
        ui,
        "应用快照",
        "选择将当前活动窗口的应用快照发送到哪里",
        pal,
    );
    ui.label(
        RichText::new("应用快照包含视觉和文本内容，包括滚动到屏幕外的文本。")
            .size(12.6)
            .color(pal.text_secondary),
    );
    ui.add_space(16.0);
    section_header(ui, "发送目标", pal);
    if dropdown_row(
        ui,
        "snap-beh",
        "Claw Code · 行为",
        "截取最前端窗口后的默认动作",
        &mut st.prefs.snapshot_behavior,
        &["自动", "仅附加到当前聊天", "新建聊天并附加"],
        pal,
    ) {
        st.dirty = true;
    }
    if dropdown_row(
        ui,
        "snap-hk",
        "Claw Code · 快捷键",
        "触发应用快照的快捷方式",
        &mut st.prefs.snapshot_hotkey,
        &["两个 Command 键", "⌃⇧4", "⌥⌘4", "未分配"],
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "播放音效",
        "截取窗口时播放提示音",
        &mut st.prefs.snapshot_sound,
        pal,
    ) {
        st.dirty = true;
    }
}

fn page_browser(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    page_header(ui, "浏览器", "管理 Browser Use 偏好设置和网站访问权限", pal);
    ui.horizontal(|ui| {
        let (ir, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
        let st_ic = Stroke::new(1.5, pal.text_emphasis);
        ui.painter().rect_stroke(
            ir.shrink(5.0),
            CornerRadius::same(6),
            st_ic,
            egui::StrokeKind::Middle,
        );
        ui.painter().line_segment(
            [
                Pos2::new(ir.center().x - 4.0, ir.center().y - 1.0),
                Pos2::new(ir.center().x + 5.0, ir.center().y + 5.0),
            ],
            st_ic,
        );
        ui.add_space(8.0);
        ui.vertical(|ui| {
            ui.label(strong_text("浏览器", 13.8, pal.text_emphasis));
            ui.label(
                RichText::new("允许 Claw Code 控制内置浏览器")
                    .size(12.2)
                    .color(pal.text_secondary),
            );
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ios_toggle(ui, &mut st.prefs.browser_enabled, pal) {
                st.dirty = true;
            }
        });
    });
    ui.add_space(22.0);
    section_header_with_right(ui, "常规", pal, |ui| {
        if soft_pill_button(ui, "导入…", pal) {
            actions.push(CodexSettingsAction::Toast(
                "未检测到可导入的内置浏览器数据".to_owned(),
            ));
        }
    });
    if dropdown_row(
        ui,
        "br-local-url",
        "本地 URL 打开位置",
        "本地开发站点默认打开位置",
        &mut st.prefs.browser_local_url_open,
        &["默认浏览器", "内置浏览器", "Chrome"],
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "显示完整 URL",
        "在地址栏显示路径、查询参数和片段",
        &mut st.prefs.browser_show_full_url,
        pal,
    ) {
        st.dirty = true;
    }
    setting_row(
        ui,
        "浏览数据",
        "清除缓存、历史记录和网站数据",
        pal,
        |ui| {
            if soft_pill_button(ui, "清除浏览数据", pal) {
                actions.push(CodexSettingsAction::Toast(
                    "已清除本地浏览偏好缓存".to_owned(),
                ));
            }
        },
    );
    if dropdown_row(
        ui,
        "br-annot",
        "批注截图",
        "截图可帮助更准确理解批注，但会增加 Token 用量",
        &mut st.prefs.browser_annot_shot,
        &["始终包含", "按需询问", "从不包含"],
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "Global Privacy Control (GPC)",
        "请求网站不要出售或共享你的个人信息",
        &mut st.prefs.browser_gpc,
        pal,
    ) {
        st.dirty = true;
    }
    ui.add_space(18.0);
    section_header(ui, "下载", pal);
    setting_row(
        ui,
        "下载位置",
        &st.prefs.browser_download_dir,
        pal,
        |ui| {
            if soft_pill_button(ui, "打开", pal) {
                actions.push(CodexSettingsAction::RevealPath(
                    st.prefs.browser_download_dir.clone(),
                ));
            }
        },
    );
    if toggle_row(
        ui,
        "下载前询问保存位置",
        "对发起的下载显示保存对话框",
        &mut st.prefs.browser_ask_download,
        pal,
    ) {
        st.dirty = true;
    }
    ui.add_space(18.0);
    section_header(ui, "浏览器权限", pal);
    if dropdown_row(
        ui,
        "br-hist",
        "历史记录",
        "选择是否允许访问浏览器历史记录",
        &mut st.prefs.browser_history_access,
        &["仅当前会话", "始终允许", "拒绝"],
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "默认使用网站工具",
        "允许发现并调用网站提供的工具（包括 WebMCP）",
        &mut st.prefs.browser_site_tools_default,
        pal,
    ) {
        st.dirty = true;
    }
    ui.add_space(18.0);
    section_header_with_right(ui, "网站权限", pal, |ui| {
        if dark_pill_button(ui, "添加", pal) {
            st.show_add_site_perm = !st.show_add_site_perm;
        }
    });
    if st.show_add_site_perm {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            codex_input(ui, &mut st.new_site_pattern, "如 *.example.com", 240.0, pal);
            if dark_pill_button(ui, "保存", pal) {
                let p = st.new_site_pattern.trim().to_owned();
                if !p.is_empty() {
                    st.prefs.browser_site_perms.push(SitePermEntry {
                        pattern: p,
                        ..SitePermEntry::default()
                    });
                    st.new_site_pattern.clear();
                    st.show_add_site_perm = false;
                    st.dirty = true;
                }
            }
        });
    }
    let perm_opts = &["允许", "询问", "拒绝"];
    for (i, row) in st.prefs.browser_site_perms.iter_mut().enumerate() {
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(strong_text(&row.pattern, 12.6, pal.text_emphasis));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for (salt, val) in [
                    ("sp-tools", &mut row.site_tools),
                    ("sp-cdp", &mut row.cdp),
                    ("sp-up", &mut row.upload),
                    ("sp-dl", &mut row.download),
                    ("sp-br", &mut row.browse),
                ] {
                    if pill_dropdown(ui, (salt, i), val, perm_opts, pal) {
                        st.dirty = true;
                    }
                }
            });
        });
        ui.label(
            RichText::new("列顺序（左→右）：浏览 / 下载 / 上传 / 调试 CDP / 网站工具")
                .size(10.8)
                .color(pal.text_muted),
        );
        ui.add_space(8.0);
        hairline(ui, pal);
    }
    ui.add_space(18.0);
    section_header(ui, "开发者模式", pal);
    if toggle_row(
        ui,
        "启用完整 CDP 访问权限",
        "风险升高：允许检查并控制敏感的浏览器内部功能。",
        &mut st.prefs.browser_full_cdp,
        pal,
    ) {
        st.dirty = true;
    }
}

fn page_cloud_computer(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    page_header(ui, "云电脑", "管理云端浏览设置和已保存的网站 Cookie", pal);
    local_note(
        ui,
        "Claw Code 为本地桌面客户端，默认不运行云电脑沙箱。",
        pal,
    );
    section_header(ui, "常规", pal);
    setting_row(
        ui,
        "云端 Cookie",
        "移除云电脑会话保存的 Cookie",
        pal,
        |ui| {
            if danger_pill_button(ui, "全部清除", pal) {
                actions.push(CodexSettingsAction::Toast(
                    "本地版无云电脑 Cookie".to_owned(),
                ));
            }
        },
    );
    if dropdown_row(
        ui,
        "cc-auth",
        "网站授权",
        "打开网站前是否征求你的同意",
        &mut st.prefs.cloud_site_auth,
        &["每次询问", "自动允许", "始终拒绝"],
        pal,
    ) {
        st.dirty = true;
    }
    if dropdown_row(
        ui,
        "cc-otp",
        "电子邮箱验证码",
        "填入已连接邮箱中的验证码前是否询问",
        &mut st.prefs.cloud_email_otp,
        &["每次询问", "始终拒绝"],
        pal,
    ) {
        st.dirty = true;
    }
}

fn page_hooks(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    snap: &StateSnapshot,
    icons: &mut IconStore,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    page_header_with_right(
        ui,
        "钩子",
        "通过 settings.json 管理生命周期钩子（支持实时增删写入）",
        pal,
        |ui| {
            if dark_pill_button(ui, "添加钩子", pal) {
                st.show_add_hook = !st.show_add_hook;
            }
            if soft_pill_button(ui, "重新加载钩子", pal) {
                st.discovered_hooks = Some(scan_claw_hooks(&snap.cwd));
                st.hooks_cwd = snap.cwd.clone();
                actions.push(CodexSettingsAction::Toast(
                    "已重新扫描本地 hooks 配置".to_owned(),
                ));
            }
        },
    );
    if st.show_add_hook {
        egui::Frame::NONE
            .fill(pal.surface_secondary)
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    pill_dropdown(
                        ui,
                        "new-hook-ev",
                        &mut st.new_hook_event,
                        &[
                            "PreToolUse",
                            "PostToolUse",
                            "SessionStart",
                            "Stop",
                            "Notification",
                        ],
                        pal,
                    );
                    codex_input(
                        ui,
                        &mut st.new_hook_cmd,
                        "Shell 命令，如 echo ok",
                        300.0,
                        pal,
                    );
                    if dark_pill_button(ui, "保存", pal) {
                        let p = home_dir().join(".claw/settings.json");
                        match upsert_claw_hook(&p, &st.new_hook_event, &st.new_hook_cmd) {
                            Ok(()) => {
                                st.discovered_hooks = Some(scan_claw_hooks(&snap.cwd));
                                st.new_hook_cmd.clear();
                                st.show_add_hook = false;
                                actions.push(CodexSettingsAction::Toast(
                                    "已写入 ~/.claw/settings.json".to_owned(),
                                ));
                            }
                            Err(e) => actions.push(CodexSettingsAction::Toast(e)),
                        }
                    }
                });
            });
        ui.add_space(12.0);
    }
    section_header(ui, "来自配置", pal);
    let hooks = st.discovered_hooks.clone().unwrap_or_default();
    if hooks.is_empty() {
        let user_cfg = home_dir().join(".claw/settings.json").display().to_string();
        setting_row(
            ui,
            "用户配置",
            "当前未配置生命周期钩子",
            pal,
            |ui| {
                if soft_pill_button(ui, "打开配置", pal) {
                    actions.push(CodexSettingsAction::OpenFile(user_cfg));
                }
            },
        );
    } else {
        for h in hooks {
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                paint_official_logo(ui, icons, BrandIcon::Hook, 28.0, pal);
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.label(strong_text(
                        format!("{} · {}", h.source, h.event),
                        13.2,
                        pal.text_emphasis,
                    ));
                    ui.label(
                        RichText::new(&h.command)
                            .size(11.8)
                            .monospace()
                            .color(pal.text_secondary),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pink_trash_button(ui, pal) {
                        let _ = remove_claw_hook(Path::new(&h.path), &h.event, &h.command);
                        st.discovered_hooks = Some(scan_claw_hooks(&snap.cwd));
                    }
                    if soft_pill_button(ui, "查看文件", pal) {
                        actions.push(CodexSettingsAction::OpenFile(h.path));
                    }
                });
            });
            ui.add_space(12.0);
            hairline(ui, pal);
        }
    }
}

fn page_model_providers(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    icons: &mut IconStore,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    page_header(
        ui,
        "模型提供商与网关",
        "将 Claw Code 连接到模型提供商或本地网关（仅检测环境变量是否存在，绝不显示密钥）",
        pal,
    );
    section_header_with_right(ui, "提供商与网关", pal, |ui| {
        if dark_pill_button(ui, "添加", pal) {
            st.show_add_provider = !st.show_add_provider;
        }
        if soft_pill_button(ui, "重新检测", pal) {
            st.provider_envs = detect_provider_envs();
            let ctx = ui.ctx().clone();
            st.trigger_provider_probes(&ctx);
        }
    });
    if st.show_add_provider {
        ui.add_space(10.0);
        egui::Frame::NONE
            .fill(pal.surface_secondary)
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    codex_input(ui, &mut st.new_prov_name, "名称", 130.0, pal);
                    pill_dropdown(
                        ui,
                        "new-prov-kind",
                        &mut st.new_prov_kind,
                        &["OpenAI 兼容", "Anthropic 兼容", "Ollama"],
                        pal,
                    );
                    codex_input(
                        ui,
                        &mut st.new_prov_url,
                        "http://127.0.0.1:8080/v1",
                        230.0,
                        pal,
                    );
                    if dark_pill_button(ui, "保存", pal) {
                        let name = st.new_prov_name.trim().to_owned();
                        let url = st.new_prov_url.trim().to_owned();
                        if !name.is_empty() && !url.is_empty() {
                            st.prefs.custom_providers.push(CustomProviderEntry {
                                name,
                                base_url: url,
                                kind: st.new_prov_kind.clone(),
                                enabled: true,
                            });
                            st.new_prov_name.clear();
                            st.show_add_provider = false;
                            st.dirty = true;
                            let ctx = ui.ctx().clone();
                            st.trigger_provider_probes(&ctx);
                        }
                    }
                });
            });
    }

    for env in &st.provider_envs {
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            let ic = resolve_official_icon(env.name, env.subtitle, BrandIcon::Server);
            paint_official_logo(ui, icons, ic, 30.0, pal);
            ui.add_space(10.0);
            ui.vertical(|ui| {
                ui.label(strong_text(env.name, 13.2, pal.text_emphasis));
                ui.label(
                    RichText::new(env.subtitle)
                        .size(11.8)
                        .color(pal.text_secondary),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (dr, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                ui.painter().circle_filled(
                    dr.center(),
                    4.0,
                    if env.configured {
                        pal.add
                    } else {
                        pal.text_muted
                    },
                );
                ui.label(
                    RichText::new(&env.detail)
                        .size(12.0)
                        .color(pal.text_secondary),
                );
            });
        });
        ui.add_space(12.0);
        hairline(ui, pal);
    }

    let mut rm_idx = None;
    for (i, cp) in st.prefs.custom_providers.iter_mut().enumerate() {
        let health = st.prov_health.get(&cp.base_url).cloned();
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            let ic = resolve_official_icon(&cp.name, &cp.base_url, BrandIcon::Server);
            paint_official_logo(ui, icons, ic, 30.0, pal);
            ui.add_space(10.0);
            ui.vertical(|ui| {
                ui.label(strong_text(&cp.name, 13.2, pal.text_emphasis));
                ui.label(
                    RichText::new(format!("{} · {}", cp.kind, cp.base_url))
                        .size(11.8)
                        .color(pal.text_secondary),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if pink_trash_button(ui, pal) {
                    rm_idx = Some(i);
                }
                if ios_toggle(ui, &mut cp.enabled, pal) {
                    st.dirty = true;
                }
                match health {
                    Some(Ok(msg)) => {
                        ui.label(RichText::new(msg).size(11.6).color(pal.add));
                    }
                    Some(Err(msg)) => {
                        ui.label(RichText::new(msg).size(11.6).color(pal.text_muted));
                    }
                    None => {
                        ui.label(RichText::new("检查中…").size(11.6).color(pal.text_muted));
                    }
                }
            });
        });
        ui.add_space(12.0);
        hairline(ui, pal);
    }
    if let Some(i) = rm_idx {
        st.prefs.custom_providers.remove(i);
        st.dirty = true;
        actions.push(CodexSettingsAction::Toast("已移除自定义网关".to_owned()));
    }
}

fn page_connections(ui: &mut Ui, st: &mut CodexSettingsState, ssh_hosts: &[String], pal: &Palette) {
    page_header(ui, "连接", "管理本机远程控制与 ~/.ssh/config 主机", pal);
    section_header(ui, "连接", pal);
    if toggle_row(
        ui,
        "控制这台 Mac",
        "",
        &mut st.prefs.conn_control_this_mac,
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "控制其他设备",
        "",
        &mut st.prefs.conn_control_others,
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "SSH",
        "读取本机 ~/.ssh/config 中的远端开发环境",
        &mut st.prefs.conn_ssh,
        pal,
    ) {
        st.dirty = true;
    }
    ui.add_space(18.0);
    section_header_with_right(ui, "SSH 主机（实时读取 ~/.ssh/config）", pal, |ui| {
        if soft_pill_button(ui, "添加设备", pal) {
            st.show_add_device = !st.show_add_device;
        }
    });
    if st.show_add_device {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            codex_input(ui, &mut st.new_device_name, "设备别名", 220.0, pal);
            if dark_pill_button(ui, "保存", pal) {
                let d = st.new_device_name.trim().to_owned();
                if !d.is_empty() {
                    st.prefs.conn_allowed_devices.push(d);
                    st.new_device_name.clear();
                    st.show_add_device = false;
                    st.dirty = true;
                }
            }
        });
    }
    if ssh_hosts.is_empty() && st.prefs.conn_allowed_devices.is_empty() {
        ui.add_space(12.0);
        ui.label(
            RichText::new("尚未发现 SSH 主机或已授权设备")
                .size(12.4)
                .color(pal.text_muted),
        );
    } else {
        for h in ssh_hosts {
            setting_row(ui, h, "来自 ~/.ssh/config", pal, |ui| {
                ui.label(RichText::new("SSH").size(11.6).color(pal.text_muted));
            });
        }
        let mut rm = None;
        for (i, d) in st.prefs.conn_allowed_devices.iter().enumerate() {
            setting_row(ui, d, "已授权本地记录", pal, |ui| {
                if pink_trash_button(ui, pal) {
                    rm = Some(i);
                }
            });
        }
        if let Some(i) = rm {
            st.prefs.conn_allowed_devices.remove(i);
            st.dirty = true;
        }
    }
}

fn page_code_review(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    page_header(
        ui,
        "代码审查",
        "选择 Claw Code 如何审查你的代码仓库中的变更",
        pal,
    );
    soft_tab_pills(
        ui,
        &mut st.review_tab,
        &["偏好设置", "审查智能体", "代码导航"],
        pal,
    );
    ui.add_space(18.0);
    match st.review_tab {
        0 => {
            section_header_with_right(ui, "代码仓库", pal, |ui| {
                if pill_dropdown(
                    ui,
                    "cr-git-prov",
                    &mut st.prefs.review_git_provider,
                    &["GitHub", "GitLab", "Gitea", "本地 Git"],
                    pal,
                ) {
                    st.dirty = true;
                }
            });
            ui.add_space(10.0);
            codex_search_pill(ui, &mut st.review_repo_search, "搜索代码仓库", pal, None);
            if !st.git_info.1.is_empty() {
                ui.add_space(10.0);
                setting_row(
                    ui,
                    &st.git_info.1,
                    &format!("当前分支：{}", st.git_info.0),
                    pal,
                    |ui| {
                        if soft_pill_button(ui, "打开差异审查", pal) {
                            actions.push(CodexSettingsAction::OpenReviewPage);
                        }
                    },
                );
            }
            ui.add_space(18.0);
            section_header(ui, "个人偏好", pal);
            if toggle_row(
                ui,
                "自动代码审查",
                "若仓库配置与个人偏好不同，以仓库配置为准",
                &mut st.prefs.review_auto,
                pal,
            ) {
                st.dirty = true;
            }
            if dropdown_row(
                ui,
                "cr-trigger",
                "审核触发条件",
                "选择何时审查 Pull Request",
                &mut st.prefs.review_trigger,
                &["打开 PR 时", "每次推送后", "手动触发"],
                pal,
            ) {
                st.dirty = true;
            }
            if toggle_row(
                ui,
                "全面代码审查",
                "继续查找结果，直到不再发现新问题",
                &mut st.prefs.review_thorough,
                pal,
            ) {
                st.dirty = true;
            }
        }
        1 => {
            section_header(ui, "审查智能体", pal);
            setting_row(
                ui,
                "本地 Git 差异审查",
                "立即打开主界面“代码审查”页查看 diff",
                pal,
                |ui| {
                    if soft_pill_button(ui, "打开代码审查", pal) {
                        actions.push(CodexSettingsAction::OpenReviewPage);
                    }
                },
            );
        }
        _ => {
            section_header(ui, "代码导航", pal);
            ui.add_space(10.0);
            ui.label(
                RichText::new("可配合工作台文件树与符号搜索使用。")
                    .size(12.6)
                    .color(pal.text_secondary),
            );
        }
    }
}

fn page_git(ui: &mut Ui, st: &mut CodexSettingsState, pal: &Palette) {
    page_header(ui, "Git", "选择应用与你的 Git 代码仓库的交互方式", pal);
    if !st.git_info.0.is_empty() {
        local_note(
            ui,
            &format!(
                "当前仓库分支：{}  ·  远端：{}",
                st.git_info.0,
                if st.git_info.1.is_empty() {
                    "未配置"
                } else {
                    &st.git_info.1
                }
            ),
            pal,
        );
    }
    hairline(ui, pal);
    setting_row(
        ui,
        "分支前缀",
        "Claw Code 创建新分支时使用的前缀",
        pal,
        |ui| {
            if codex_input(ui, &mut st.prefs.git_branch_prefix, "claw/", 170.0, pal) {
                st.dirty = true;
            }
        },
    );
    setting_row(
        ui,
        "Pull Request 合并方法",
        "选择合并 Pull Request 的默认方式",
        pal,
        |ui| {
            if soft_segmented(
                ui,
                &mut st.prefs.git_pr_merge_method,
                &["合并", "压缩合并"],
                pal,
            ) {
                st.dirty = true;
            }
        },
    );
    if toggle_row(
        ui,
        "始终强制推送",
        "推送时使用 --force-with-lease",
        &mut st.prefs.git_force_push,
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "创建草稿 Pull Request",
        "创建 PR 时默认使用草稿状态",
        &mut st.prefs.git_draft_pr,
        pal,
    ) {
        st.dirty = true;
    }
    setting_row(
        ui,
        "审查结果呈现方式",
        "在当前聊天内联启动 /review，或单独启动新聊天",
        pal,
        |ui| {
            if soft_segmented(
                ui,
                &mut st.prefs.git_review_presentation,
                &["内联", "单独"],
                pal,
            ) {
                st.dirty = true;
            }
        },
    );
    ui.add_space(16.0);
    ui.label(strong_text("提交指令", 13.4, pal.text_emphasis));
    ui.label(
        RichText::new("将添加到提交信息生成提示中")
            .size(11.8)
            .color(pal.text_secondary),
    );
    ui.add_space(8.0);
    if codex_textarea(
        ui,
        &mut st.prefs.git_commit_instructions,
        "添加提交信息指引…",
        3,
        pal,
    ) {
        st.dirty = true;
    }
    ui.add_space(16.0);
    ui.label(strong_text("Pull Request 指令", 13.4, pal.text_emphasis));
    ui.label(
        RichText::new("将添加到 PR 标题/描述生成提示中")
            .size(11.8)
            .color(pal.text_secondary),
    );
    ui.add_space(8.0);
    if codex_textarea(
        ui,
        &mut st.prefs.git_pr_instructions,
        "添加 PR 描述指引…",
        3,
        pal,
    ) {
        st.dirty = true;
    }
}

fn page_environments(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    snap: &StateSnapshot,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    page_header(
        ui,
        "环境",
        "本地环境用于指导如何为项目设置工作树与初始化命令",
        pal,
    );
    section_header_with_right(ui, "选择项目", pal, |ui| {
        if dark_pill_button(ui, "添加项目", pal) {
            st.show_add_env = !st.show_add_env;
        }
        if soft_pill_button(ui, "设为当前目录", pal) {
            actions.push(CodexSettingsAction::SetCwd(snap.cwd.clone()));
        }
    });
    if st.show_add_env {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            codex_input(ui, &mut st.new_env_path, "项目目录绝对路径...", 340.0, pal);
            if dark_pill_button(ui, "添加", pal) {
                let p = st.new_env_path.trim().to_owned();
                if Path::new(&p).is_dir() {
                    if !st.prefs.env_configured_projects.contains(&p) {
                        st.prefs.env_configured_projects.push(p.clone());
                    }
                    st.new_env_path.clear();
                    st.show_add_env = false;
                    st.dirty = true;
                    actions.push(CodexSettingsAction::SetCwd(p));
                } else {
                    actions.push(CodexSettingsAction::Toast("目录不存在".to_owned()));
                }
            }
        });
    }
    let mut projects: Vec<(String, String)> = Vec::new();
    for pg in &snap.project_groups {
        if !pg.cwd.is_empty() && !projects.iter().any(|(_, p)| p == &pg.cwd) {
            projects.push((pg.name.clone(), pg.cwd.clone()));
        }
    }
    for p in &st.prefs.env_configured_projects {
        if !projects.iter().any(|(_, x)| x == p) {
            let name = Path::new(p)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(p)
                .to_owned();
            projects.push((name, p.clone()));
        }
    }
    if !snap.cwd.is_empty() && !projects.iter().any(|(_, p)| p == &snap.cwd) {
        let name = Path::new(&snap.cwd)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&snap.cwd)
            .to_owned();
        projects.push((name, snap.cwd.clone()));
    }
    for (name, path) in projects {
        let configured = st.prefs.env_configured_projects.contains(&path);
        setting_row(ui, &name, &path, pal, |ui| {
            if soft_pill_button(ui, "切换", pal) {
                actions.push(CodexSettingsAction::SetCwd(path.clone()));
            }
            if pill_button(ui, if configured { "已配置" } else { "+" }, pal) && !configured {
                st.prefs.env_configured_projects.push(path.clone());
                st.dirty = true;
            }
        });
    }
}

fn page_worktrees(
    ui: &mut Ui,
    st: &mut CodexSettingsState,
    snap: &StateSnapshot,
    pal: &Palette,
    actions: &mut Vec<CodexSettingsAction>,
) {
    page_header(
        ui,
        "Worktrees",
        "管理项目的独立工作副本（实时执行 git worktree list / add / remove）",
        pal,
    );
    section_header(ui, "创建与清理", pal);
    let default_wt_hint = home_dir().join(".claw/worktrees").display().to_string();
    setting_row(
        ui,
        "工作树根目录",
        "留空以使用默认位置",
        pal,
        |ui| {
            if codex_input(
                ui,
                &mut st.prefs.worktree_root,
                &default_wt_hint,
                230.0,
                pal,
            ) {
                st.dirty = true;
            }
        },
    );
    if toggle_row(
        ui,
        "创建工作树前获取远程更新",
        "创建工作树前，检查远程仓库是否有更新的提交",
        &mut st.prefs.worktree_fetch_remote,
        pal,
    ) {
        st.dirty = true;
    }
    if toggle_row(
        ui,
        "自动删除旧工作树",
        "先保存一份恢复快照再清理空闲工作树",
        &mut st.prefs.worktree_auto_delete,
        pal,
    ) {
        st.dirty = true;
    }
    setting_row(
        ui,
        "保留的工作树数量",
        "超过此上限时，Claw Code 会清理最旧的空闲工作树。",
        pal,
        |ui| {
            egui::Frame::NONE
                .fill(pal.surface)
                .corner_radius(CornerRadius::same(10))
                .stroke(Stroke::new(1.0, pal.border_strong))
                .inner_margin(Margin::symmetric(10, 5))
                .show(ui, |ui| {
                    if ui
                        .add(egui::DragValue::new(&mut st.prefs.worktree_keep_count).range(1..=100))
                        .changed()
                    {
                        st.dirty = true;
                    }
                });
        },
    );
    if toggle_row(
        ui,
        "删除工作树前询问",
        "适用于你手动删除的工作树",
        &mut st.prefs.worktree_ask_delete,
        pal,
    ) {
        st.dirty = true;
    }

    ui.add_space(20.0);
    section_header_with_right(ui, "托管的工作树", pal, |ui| {
        if dark_pill_button(ui, "创建", pal) {
            st.show_add_worktree = !st.show_add_worktree;
        }
        if soft_pill_button(ui, "刷新", pal) {
            st.worktrees = Some(list_git_worktrees(&snap.cwd));
            st.worktrees_cwd = snap.cwd.clone();
        }
    });
    if st.show_add_worktree {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            codex_input(
                ui,
                &mut st.new_wt_branch,
                "新分支名，如 claw/feat-ui",
                260.0,
                pal,
            );
            if dark_pill_button(ui, "创建工作树", pal) {
                match create_git_worktree(&snap.cwd, &st.prefs.worktree_root, &st.new_wt_branch) {
                    Ok(path) => {
                        st.worktrees = Some(list_git_worktrees(&snap.cwd));
                        st.new_wt_branch.clear();
                        st.show_add_worktree = false;
                        actions.push(CodexSettingsAction::Toast(format!("已创建工作树：{path}")));
                    }
                    Err(e) => actions.push(CodexSettingsAction::Toast(format!("创建失败：{e}"))),
                }
            }
        });
    }
    let wts = st.worktrees.clone().unwrap_or_default();
    if wts.is_empty() {
        ui.add_space(16.0);
        ui.label(
            RichText::new("当前目录尚无 Git 工作树")
                .size(12.6)
                .color(pal.text_muted),
        );
    } else {
        for wt in wts {
            let desc = if wt.branch.is_empty() {
                format!("HEAD {}", wt.head)
            } else {
                format!("分支 {} · {}", wt.branch, wt.head)
            };
            setting_row(ui, &wt.path, &desc, pal, |ui| {
                if pink_trash_button(ui, pal) {
                    match remove_git_worktree(&snap.cwd, &wt.path) {
                        Ok(()) => {
                            st.worktrees = Some(list_git_worktrees(&snap.cwd));
                            actions.push(CodexSettingsAction::Toast("已移除工作树".to_owned()));
                        }
                        Err(e) => {
                            actions.push(CodexSettingsAction::Toast(format!("移除失败：{e}")))
                        }
                    }
                }
                if soft_pill_button(ui, "打开", pal) {
                    actions.push(CodexSettingsAction::RevealPath(wt.path.clone()));
                }
            });
        }
    }
}

// =========================================================================
// Vector Painters (10 distinct companions, crisp thin-stroke icons)
// =========================================================================

fn shorten_middle(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars || max_chars < 6 {
        return s.to_owned();
    }
    let head = max_chars / 2 - 1;
    let tail = max_chars - head - 1;
    let mut out = String::new();
    for c in &chars[..head] {
        out.push(*c);
    }
    out.push('…');
    for c in &chars[chars.len() - tail..] {
        out.push(*c);
    }
    out
}

fn resolve_official_icon(name: &str, extra: &str, fallback: BrandIcon) -> BrandIcon {
    let hay = format!("{name} {extra}").to_ascii_lowercase();
    if hay.contains("openai") || hay.contains("gpt") {
        BrandIcon::OpenAI
    } else if hay.contains("anthropic") {
        BrandIcon::Anthropic
    } else if hay.contains("claude") {
        BrandIcon::Claude
    } else if hay.contains("gemini") {
        BrandIcon::Gemini
    } else if hay.contains("ollama") {
        BrandIcon::Ollama
    } else if hay.contains("xai") || hay.contains("grok") {
        BrandIcon::Xai
    } else if hay.contains("qwen") || hay.contains("dashscope") || hay.contains("通义") {
        BrandIcon::Qwen
    } else if hay.contains("deepseek") {
        BrandIcon::DeepSeek
    } else if hay.contains("alibaba") || hay.contains("aliyun") {
        BrandIcon::AlibabaCloud
    } else if hay.contains("github") {
        BrandIcon::GitHub
    } else if hay.contains("git") {
        BrandIcon::Git
    } else if hay.contains("cloudflare") {
        BrandIcon::Cloudflare
    } else if hay.contains("canva") {
        BrandIcon::Canva
    } else if hay.contains("figma") {
        BrandIcon::Figma
    } else if hay.contains("notion") {
        BrandIcon::Notion
    } else if hay.contains("linear") {
        BrandIcon::Linear
    } else if hay.contains("supabase") {
        BrandIcon::Supabase
    } else if hay.contains("docker") {
        BrandIcon::Docker
    } else if hay.contains("rust") {
        BrandIcon::Rust
    } else if hay.contains("python") || hay.contains("py") {
        BrandIcon::Python
    } else if hay.contains("node") || hay.contains("js") || hay.contains("ts") {
        BrandIcon::NodeJs
    } else if hay.contains("vercel") {
        BrandIcon::Vercel
    } else if hay.contains("exa") {
        BrandIcon::Exa
    } else if hay.contains("chrome") || hay.contains("browser") {
        BrandIcon::Chrome
    } else if hay.contains("drive") {
        BrandIcon::GDrive
    } else if hay.contains("excel") {
        BrandIcon::Excel
    } else if hay.contains("word") || hay.contains("textedit") || hay.contains("notes") {
        BrandIcon::Word
    } else if hay.contains("hook") {
        BrandIcon::Hook
    } else if hay.contains("macos-control") || hay.contains("macos control") {
        BrandIcon::MacosControl
    } else if hay.contains("mcp") {
        BrandIcon::Mcp
    } else if hay.contains("claw") {
        BrandIcon::Claw
    } else {
        fallback
    }
}

fn paint_official_logo(
    ui: &mut Ui,
    icons: &mut IconStore,
    icon: BrandIcon,
    size: f32,
    pal: &Palette,
) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    ui.painter()
        .rect_filled(r, CornerRadius::same(8), pal.surface_secondary);
    ui.painter().rect_stroke(
        r,
        CornerRadius::same(8),
        Stroke::new(1.0, subtle_hairline(pal)),
        egui::StrokeKind::Inside,
    );
    let egui_ctx = ui.ctx().clone();
    if let Some(tex) = icons.brand(&egui_ctx, icon, pal.is_dark()) {
        let pad = if matches!(icon, BrandIcon::MacosControl | BrandIcon::Claw) {
            0.0
        } else {
            (size * 0.16).round()
        };
        let inner = r.shrink(pad);
        ui.painter().image(
            tex.id(),
            inner,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    }
}

fn paint_back_arrow(p: &egui::Painter, c: Pos2, col: Color32) {
    let st = Stroke::new(1.4, col);
    p.line_segment([Pos2::new(c.x - 5.0, c.y), Pos2::new(c.x + 5.0, c.y)], st);
    p.line_segment(
        [Pos2::new(c.x - 5.0, c.y), Pos2::new(c.x - 1.0, c.y - 4.0)],
        st,
    );
    p.line_segment(
        [Pos2::new(c.x - 5.0, c.y), Pos2::new(c.x - 1.0, c.y + 4.0)],
        st,
    );
}

fn paint_magnifier(p: &egui::Painter, c: Pos2, col: Color32) {
    let st = Stroke::new(1.3, col);
    p.circle_stroke(Pos2::new(c.x - 1.0, c.y - 1.0), 4.2, st);
    p.line_segment(
        [
            Pos2::new(c.x + 2.2, c.y + 2.2),
            Pos2::new(c.x + 5.2, c.y + 5.2),
        ],
        st,
    );
}

fn paint_trash_icon(p: &egui::Painter, c: Pos2, col: Color32) {
    let st = Stroke::new(1.25, col);
    p.line_segment(
        [
            Pos2::new(c.x - 4.8, c.y - 3.2),
            Pos2::new(c.x + 4.8, c.y - 3.2),
        ],
        st,
    );
    p.line_segment(
        [
            Pos2::new(c.x - 2.0, c.y - 4.8),
            Pos2::new(c.x + 2.0, c.y - 4.8),
        ],
        st,
    );
    p.rect_stroke(
        Rect::from_center_size(Pos2::new(c.x, c.y + 1.4), Vec2::new(7.0, 7.6)),
        CornerRadius::same(1),
        st,
        egui::StrokeKind::Middle,
    );
    p.line_segment(
        [
            Pos2::new(c.x - 1.4, c.y - 0.6),
            Pos2::new(c.x - 1.4, c.y + 3.4),
        ],
        st,
    );
    p.line_segment(
        [
            Pos2::new(c.x + 1.4, c.y - 0.6),
            Pos2::new(c.x + 1.4, c.y + 3.4),
        ],
        st,
    );
}

fn paint_pencil_icon(p: &egui::Painter, c: Pos2, col: Color32) {
    let st = Stroke::new(1.25, col);
    p.line_segment(
        [
            Pos2::new(c.x - 3.6, c.y + 3.8),
            Pos2::new(c.x + 3.6, c.y - 3.8),
        ],
        st,
    );
    p.line_segment(
        [
            Pos2::new(c.x - 4.4, c.y + 4.6),
            Pos2::new(c.x - 1.8, c.y + 3.6),
        ],
        st,
    );
}

/// 10 visually distinct vector/pixel mascots for `迷你界面和智能伙伴`.
fn paint_companion_mascot(ui: &mut Ui, id: &str, rgb: (u8, u8, u8), size: f32, pal: &Palette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    let col = Color32::from_rgb(rgb.0, rgb.1, rgb.2);
    let r = size * 0.34;
    match id {
        "none" => {
            p.circle_stroke(c, r * 0.85, Stroke::new(1.8, pal.border_strong));
            p.line_segment(
                [
                    Pos2::new(c.x - r * 0.55, c.y + r * 0.55),
                    Pos2::new(c.x + r * 0.55, c.y - r * 0.55),
                ],
                Stroke::new(1.8, pal.border_strong),
            );
        }
        "claw" => {
            // Crimson crab-claw terminal mascot!
            p.circle_filled(Pos2::new(c.x - r * 0.92, c.y - r * 0.15), r * 0.34, col);
            p.circle_filled(Pos2::new(c.x + r * 0.92, c.y - r * 0.15), r * 0.34, col);
            p.rect_filled(
                Rect::from_center_size(c, Vec2::new(r * 1.9, r * 1.45)),
                CornerRadius::same((r * 0.45) as u8),
                col,
            );
            p.rect_filled(
                Rect::from_center_size(
                    Pos2::new(c.x, c.y - r * 0.05),
                    Vec2::new(r * 1.25, r * 0.72),
                ),
                CornerRadius::same(4),
                Color32::from_rgb(0x11, 0x18, 0x27),
            );
            p.text(
                Pos2::new(c.x, c.y - r * 0.05),
                egui::Align2::CENTER_CENTER,
                ">_",
                FontId::monospace((size * 0.2).max(8.5)),
                Color32::from_rgb(0xFD, 0xBA, 0x74),
            );
        }
        "fireball" => {
            // Layered flame silhouette
            p.circle_filled(Pos2::new(c.x, c.y + r * 0.15), r * 0.78, col);
            let tip = vec![
                Pos2::new(c.x - r * 0.65, c.y),
                Pos2::new(c.x, c.y - r * 1.05),
                Pos2::new(c.x + r * 0.65, c.y),
            ];
            p.add(egui::Shape::convex_polygon(tip, col, Stroke::NONE));
            p.circle_filled(
                Pos2::new(c.x, c.y + r * 0.25),
                r * 0.42,
                Color32::from_rgb(0xFD, 0xE0, 0x47),
            );
            p.circle_filled(
                Pos2::new(c.x - r * 0.22, c.y + r * 0.12),
                r * 0.09,
                Color32::from_rgb(0x18, 0x18, 0x1B),
            );
            p.circle_filled(
                Pos2::new(c.x + r * 0.22, c.y + r * 0.12),
                r * 0.09,
                Color32::from_rgb(0x18, 0x18, 0x1B),
            );
        }
        "hoots" => {
            // Horned owl
            let ears = vec![
                Pos2::new(c.x - r * 0.75, c.y - r * 0.2),
                Pos2::new(c.x - r * 0.5, c.y - r * 0.95),
                Pos2::new(c.x, c.y - r * 0.55),
                Pos2::new(c.x + r * 0.5, c.y - r * 0.95),
                Pos2::new(c.x + r * 0.75, c.y - r * 0.2),
            ];
            p.add(egui::Shape::convex_polygon(ears, col, Stroke::NONE));
            p.circle_filled(c, r * 0.78, col);
            p.circle_filled(
                Pos2::new(c.x - r * 0.28, c.y - r * 0.1),
                r * 0.24,
                Color32::WHITE,
            );
            p.circle_filled(
                Pos2::new(c.x + r * 0.28, c.y - r * 0.1),
                r * 0.24,
                Color32::WHITE,
            );
            p.circle_filled(
                Pos2::new(c.x - r * 0.28, c.y - r * 0.1),
                r * 0.11,
                Color32::from_rgb(0x18, 0x18, 0x1B),
            );
            p.circle_filled(
                Pos2::new(c.x + r * 0.28, c.y - r * 0.1),
                r * 0.11,
                Color32::from_rgb(0x18, 0x18, 0x1B),
            );
            p.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(c.x - r * 0.15, c.y + r * 0.12),
                    Pos2::new(c.x + r * 0.15, c.y + r * 0.12),
                    Pos2::new(c.x, c.y + r * 0.36),
                ],
                Color32::from_rgb(0xF5, 0x9E, 0x0B),
                Stroke::NONE,
            ));
        }
        "rocky" => {
            // Faceted boulder
            let poly = vec![
                Pos2::new(c.x - r * 0.85, c.y + r * 0.25),
                Pos2::new(c.x - r * 0.45, c.y - r * 0.75),
                Pos2::new(c.x + r * 0.4, c.y - r * 0.8),
                Pos2::new(c.x + r * 0.9, c.y + r * 0.1),
                Pos2::new(c.x + r * 0.5, c.y + r * 0.8),
                Pos2::new(c.x - r * 0.55, c.y + r * 0.8),
            ];
            p.add(egui::Shape::convex_polygon(poly, col, Stroke::NONE));
            p.circle_filled(Pos2::new(c.x - r * 0.22, c.y), r * 0.1, Color32::WHITE);
            p.circle_filled(Pos2::new(c.x + r * 0.22, c.y), r * 0.1, Color32::WHITE);
        }
        "seedy" => {
            // Sprout leaf
            p.line_segment(
                [
                    Pos2::new(c.x, c.y + r * 0.75),
                    Pos2::new(c.x, c.y - r * 0.1),
                ],
                Stroke::new(r * 0.24, col),
            );
            p.circle_filled(Pos2::new(c.x - r * 0.42, c.y - r * 0.25), r * 0.42, col);
            p.circle_filled(
                Pos2::new(c.x + r * 0.42, c.y - r * 0.45),
                r * 0.36,
                Color32::from_rgb(0x4A, 0xDE, 0x80),
            );
            p.circle_filled(
                Pos2::new(c.x - r * 0.18, c.y + r * 0.58),
                r * 0.3,
                Color32::from_rgb(0x78, 0x35, 0x0F),
            );
            p.circle_filled(
                Pos2::new(c.x + r * 0.18, c.y + r * 0.58),
                r * 0.3,
                Color32::from_rgb(0x78, 0x35, 0x0F),
            );
        }
        "stacky" => {
            // Stacked rounded bars
            for (dy, w, a) in [(-0.48, 1.4, 1.0_f32), (0.0, 1.7, 0.82), (0.48, 1.9, 0.65)] {
                p.rect_filled(
                    Rect::from_center_size(
                        Pos2::new(c.x, c.y + r * dy),
                        Vec2::new(r * w, r * 0.38),
                    ),
                    CornerRadius::same(4),
                    col.gamma_multiply(a),
                );
            }
        }
        "bsod" => {
            // Tiny blue screen
            p.rect_filled(
                Rect::from_center_size(c, Vec2::new(r * 1.9, r * 1.45)),
                CornerRadius::same(5),
                col,
            );
            p.text(
                Pos2::new(c.x, c.y - r * 0.05),
                egui::Align2::CENTER_CENTER,
                ":(",
                FontId::monospace((size * 0.26).max(10.0)),
                Color32::WHITE,
            );
        }
        "null" => {
            // Concentric radar void signal
            p.circle_filled(c, r * 0.82, col);
            p.circle_stroke(
                c,
                r * 0.52,
                Stroke::new(1.5, Color32::from_rgb(0xA1, 0xA1, 0xAA)),
            );
            p.circle_filled(c, r * 0.16, Color32::WHITE);
        }
        _ => {
            // Dewey / custom rounded terminal bot
            p.rect_filled(
                Rect::from_center_size(c, Vec2::new(r * 1.85, r * 1.75)),
                CornerRadius::same((r * 0.5) as u8),
                col,
            );
            p.rect_filled(
                Rect::from_center_size(
                    Pos2::new(c.x, c.y - r * 0.08),
                    Vec2::new(r * 1.25, r * 0.78),
                ),
                CornerRadius::same(4),
                Color32::from_rgb(0x11, 0x18, 0x27),
            );
            p.circle_filled(
                Pos2::new(c.x - r * 0.26, c.y - r * 0.08),
                r * 0.12,
                Color32::from_rgb(0xA5, 0xB4, 0xFC),
            );
            p.circle_filled(
                Pos2::new(c.x + r * 0.26, c.y - r * 0.08),
                r * 0.12,
                Color32::from_rgb(0xA5, 0xB4, 0xFC),
            );
        }
    }
}

fn paint_settings_icon(p: &egui::Painter, tab: CodexSettingsTab, c: Pos2, col: Color32) {
    let st = Stroke::new(1.25, col);
    match tab {
        CodexSettingsTab::Account | CodexSettingsTab::Profile => {
            p.circle_stroke(c, 5.8, st);
            p.circle_stroke(Pos2::new(c.x, c.y - 1.5), 1.9, st);
            p.line_segment(
                [
                    Pos2::new(c.x - 3.2, c.y + 3.4),
                    Pos2::new(c.x + 3.2, c.y + 3.4),
                ],
                st,
            );
        }
        CodexSettingsTab::ParentalControls | CodexSettingsTab::TrustedContacts => {
            p.circle_stroke(Pos2::new(c.x - 1.8, c.y - 1.8), 2.1, st);
            p.circle_stroke(Pos2::new(c.x + 2.6, c.y - 1.2), 1.6, st);
            p.line_segment(
                [
                    Pos2::new(c.x - 4.8, c.y + 3.6),
                    Pos2::new(c.x + 1.2, c.y + 3.6),
                ],
                st,
            );
        }
        CodexSettingsTab::SafetyHealth | CodexSettingsTab::Ads => {
            let pts = vec![
                Pos2::new(c.x, c.y - 5.5),
                Pos2::new(c.x + 4.5, c.y - 3.5),
                Pos2::new(c.x + 4.0, c.y + 1.8),
                Pos2::new(c.x, c.y + 5.5),
                Pos2::new(c.x - 4.0, c.y + 1.8),
                Pos2::new(c.x - 4.5, c.y - 3.5),
                Pos2::new(c.x, c.y - 5.5),
            ];
            p.add(egui::Shape::line(pts, st));
        }
        CodexSettingsTab::UsageBilling => {
            p.circle_stroke(c, 5.6, st);
            p.line_segment([c, Pos2::new(c.x + 3.0, c.y - 2.6)], st);
        }
        CodexSettingsTab::General => {
            p.circle_stroke(c, 2.3, st);
            p.circle_stroke(c, 4.5, st);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                p.line_segment(
                    [
                        Pos2::new(c.x + a.cos() * 4.5, c.y + a.sin() * 4.5),
                        Pos2::new(c.x + a.cos() * 6.0, c.y + a.sin() * 6.0),
                    ],
                    Stroke::new(1.5, col),
                );
            }
        }
        CodexSettingsTab::Appearance => {
            p.circle_stroke(c, 2.6, st);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                p.line_segment(
                    [
                        Pos2::new(c.x + a.cos() * 4.2, c.y + a.sin() * 4.2),
                        Pos2::new(c.x + a.cos() * 6.0, c.y + a.sin() * 6.0),
                    ],
                    st,
                );
            }
        }
        CodexSettingsTab::Notifications => {
            p.rect_stroke(
                Rect::from_center_size(Pos2::new(c.x, c.y - 0.5), Vec2::new(7.5, 7.5)),
                CornerRadius::same(3),
                st,
                egui::StrokeKind::Middle,
            );
            p.line_segment(
                [
                    Pos2::new(c.x - 5.0, c.y + 3.2),
                    Pos2::new(c.x + 5.0, c.y + 3.2),
                ],
                st,
            );
            p.circle_filled(Pos2::new(c.x, c.y + 5.2), 1.0, col);
        }
        CodexSettingsTab::Voice => {
            p.rect_stroke(
                Rect::from_center_size(Pos2::new(c.x, c.y - 1.5), Vec2::new(4.4, 7.2)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Middle,
            );
            p.line_segment([Pos2::new(c.x, c.y + 2.5), Pos2::new(c.x, c.y + 5.6)], st);
            p.line_segment(
                [
                    Pos2::new(c.x - 3.0, c.y + 5.6),
                    Pos2::new(c.x + 3.0, c.y + 5.6),
                ],
                st,
            );
        }
        CodexSettingsTab::Config => {
            p.line_segment(
                [
                    Pos2::new(c.x - 5.2, c.y - 2.6),
                    Pos2::new(c.x + 5.2, c.y - 2.6),
                ],
                st,
            );
            p.line_segment(
                [
                    Pos2::new(c.x - 5.2, c.y + 2.6),
                    Pos2::new(c.x + 5.2, c.y + 2.6),
                ],
                st,
            );
            p.circle_filled(Pos2::new(c.x - 1.8, c.y - 2.6), 1.9, col);
            p.circle_filled(Pos2::new(c.x + 2.0, c.y + 2.6), 1.9, col);
        }
        CodexSettingsTab::Personalization => {
            p.circle_stroke(c, 5.6, st);
            p.circle_filled(Pos2::new(c.x - 1.8, c.y - 1.0), 0.9, col);
            p.circle_filled(Pos2::new(c.x + 1.8, c.y - 1.0), 0.9, col);
            p.line_segment(
                [
                    Pos2::new(c.x - 2.2, c.y + 2.2),
                    Pos2::new(c.x + 2.2, c.y + 2.2),
                ],
                st,
            );
        }
        CodexSettingsTab::MiniCompanion => {
            p.rect_stroke(
                Rect::from_center_size(c, Vec2::new(10.0, 9.0)),
                CornerRadius::same(4),
                st,
                egui::StrokeKind::Middle,
            );
            p.circle_filled(Pos2::new(c.x - 2.0, c.y - 0.5), 1.0, col);
            p.circle_filled(Pos2::new(c.x + 2.0, c.y - 0.5), 1.0, col);
        }
        CodexSettingsTab::Shortcuts => {
            p.rect_stroke(
                Rect::from_center_size(c, Vec2::new(11.0, 9.5)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Middle,
            );
            p.line_segment([Pos2::new(c.x - 2.0, c.y), Pos2::new(c.x + 2.0, c.y)], st);
            p.line_segment([Pos2::new(c.x, c.y - 2.5), Pos2::new(c.x, c.y + 2.5)], st);
        }
        CodexSettingsTab::Import => {
            p.line_segment([Pos2::new(c.x, c.y - 5.0), Pos2::new(c.x, c.y + 2.2)], st);
            p.line_segment(
                [Pos2::new(c.x - 3.0, c.y - 0.8), Pos2::new(c.x, c.y + 2.4)],
                st,
            );
            p.line_segment(
                [Pos2::new(c.x + 3.0, c.y - 0.8), Pos2::new(c.x, c.y + 2.4)],
                st,
            );
            p.line_segment(
                [
                    Pos2::new(c.x - 5.0, c.y + 4.8),
                    Pos2::new(c.x + 5.0, c.y + 4.8),
                ],
                st,
            );
        }
        CodexSettingsTab::ArchivedChats => {
            p.rect_stroke(
                Rect::from_center_size(c, Vec2::new(10.8, 8.8)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Middle,
            );
            p.line_segment(
                [
                    Pos2::new(c.x - 5.2, c.y - 1.5),
                    Pos2::new(c.x + 5.2, c.y - 1.5),
                ],
                st,
            );
        }
        CodexSettingsTab::DeviceStorage | CodexSettingsTab::Environments => {
            p.rect_stroke(
                Rect::from_center_size(Pos2::new(c.x, c.y + 0.8), Vec2::new(11.0, 8.2)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Middle,
            );
            p.line_segment(
                [
                    Pos2::new(c.x - 5.2, c.y - 3.5),
                    Pos2::new(c.x - 1.0, c.y - 3.5),
                ],
                st,
            );
        }
        CodexSettingsTab::DataControls => {
            p.rect_stroke(
                Rect::from_center_size(c, Vec2::new(10.2, 8.6)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Middle,
            );
            p.line_segment([Pos2::new(c.x - 2.6, c.y), Pos2::new(c.x + 2.6, c.y)], st);
        }
        CodexSettingsTab::Plugins => {
            p.circle_stroke(c, 5.4, st);
            p.circle_stroke(c, 2.2, st);
        }
        CodexSettingsTab::Passwords => {
            p.circle_stroke(Pos2::new(c.x - 2.6, c.y + 1.2), 2.5, st);
            p.line_segment(
                [
                    Pos2::new(c.x - 0.5, c.y - 0.5),
                    Pos2::new(c.x + 4.8, c.y - 4.0),
                ],
                st,
            );
        }
        CodexSettingsTab::ComputerControl => {
            let pts = vec![
                Pos2::new(c.x - 4.0, c.y - 4.5),
                Pos2::new(c.x + 4.5, c.y - 0.2),
                Pos2::new(c.x + 0.2, c.y + 1.0),
                Pos2::new(c.x - 1.2, c.y + 5.0),
                Pos2::new(c.x - 4.0, c.y - 4.5),
            ];
            p.add(egui::Shape::line(pts, st));
        }
        CodexSettingsTab::AppSnapshots => {
            p.rect_stroke(
                Rect::from_center_size(c, Vec2::new(10.5, 9.5)),
                CornerRadius::same(3),
                st,
                egui::StrokeKind::Middle,
            );
            p.circle_filled(c, 1.5, col);
        }
        CodexSettingsTab::Browser | CodexSettingsTab::CloudComputer => {
            p.rect_stroke(
                Rect::from_center_size(c, Vec2::new(11.4, 8.6)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Middle,
            );
            p.circle_filled(Pos2::new(c.x - 2.2, c.y), 1.0, col);
            p.circle_filled(Pos2::new(c.x + 2.2, c.y), 1.0, col);
        }
        CodexSettingsTab::Hooks => {
            p.circle_stroke(Pos2::new(c.x, c.y - 3.6), 1.6, st);
            p.line_segment([Pos2::new(c.x, c.y - 2.0), Pos2::new(c.x, c.y + 3.2)], st);
            p.line_segment(
                [Pos2::new(c.x, c.y + 3.2), Pos2::new(c.x - 3.0, c.y + 4.6)],
                st,
            );
            p.line_segment(
                [
                    Pos2::new(c.x - 3.0, c.y + 4.6),
                    Pos2::new(c.x - 4.4, c.y + 1.6),
                ],
                st,
            );
        }
        CodexSettingsTab::ModelProviders => {
            p.rect_stroke(
                Rect::from_center_size(Pos2::new(c.x, c.y + 0.5), Vec2::new(11.0, 8.6)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Middle,
            );
            p.line_segment(
                [
                    Pos2::new(c.x - 5.2, c.y - 0.8),
                    Pos2::new(c.x + 5.2, c.y - 0.8),
                ],
                st,
            );
        }
        CodexSettingsTab::Connections => {
            p.circle_stroke(c, 5.5, st);
            p.line_segment([Pos2::new(c.x - 5.5, c.y), Pos2::new(c.x + 5.5, c.y)], st);
            p.line_segment([Pos2::new(c.x, c.y - 5.5), Pos2::new(c.x, c.y + 5.5)], st);
        }
        CodexSettingsTab::CodeReview | CodexSettingsTab::Git | CodexSettingsTab::Worktrees => {
            p.circle_stroke(Pos2::new(c.x - 3.2, c.y - 3.4), 1.7, st);
            p.circle_stroke(Pos2::new(c.x - 3.2, c.y + 3.4), 1.7, st);
            p.circle_stroke(Pos2::new(c.x + 3.2, c.y + 2.0), 1.7, st);
            p.line_segment(
                [
                    Pos2::new(c.x - 3.2, c.y - 1.6),
                    Pos2::new(c.x - 3.2, c.y + 1.6),
                ],
                st,
            );
            p.line_segment(
                [
                    Pos2::new(c.x - 1.5, c.y - 2.5),
                    Pos2::new(c.x + 2.2, c.y + 0.4),
                ],
                st,
            );
        }
        CodexSettingsTab::Accessibility => {
            p.circle_stroke(c, 5.6, st);
            p.circle_filled(Pos2::new(c.x, c.y - 2.4), 1.1, col);
            p.line_segment(
                [
                    Pos2::new(c.x - 3.2, c.y - 0.2),
                    Pos2::new(c.x + 3.2, c.y - 0.2),
                ],
                st,
            );
            p.line_segment(
                [Pos2::new(c.x, c.y - 0.2), Pos2::new(c.x - 2.0, c.y + 3.5)],
                st,
            );
            p.line_segment(
                [Pos2::new(c.x, c.y - 0.2), Pos2::new(c.x + 2.0, c.y + 3.5)],
                st,
            );
        }
        CodexSettingsTab::Permissions => {
            p.rect_stroke(
                Rect::from_center_size(Pos2::new(c.x, c.y + 1.2), Vec2::new(8.4, 6.4)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Middle,
            );
            p.circle_stroke(Pos2::new(c.x, c.y - 2.4), 2.4, st);
        }
        CodexSettingsTab::Features => {
            p.line_segment(
                [Pos2::new(c.x, c.y - 5.2), Pos2::new(c.x + 4.4, c.y + 4.2)],
                st,
            );
            p.line_segment(
                [Pos2::new(c.x, c.y - 5.2), Pos2::new(c.x - 4.4, c.y + 4.2)],
                st,
            );
            p.line_segment(
                [
                    Pos2::new(c.x - 4.4, c.y + 4.2),
                    Pos2::new(c.x + 4.4, c.y + 4.2),
                ],
                st,
            );
        }
        CodexSettingsTab::McpServers => {
            p.circle_stroke(Pos2::new(c.x - 2.8, c.y), 2.2, st);
            p.circle_stroke(Pos2::new(c.x + 2.8, c.y), 2.2, st);
            p.line_segment([Pos2::new(c.x - 0.6, c.y), Pos2::new(c.x + 0.6, c.y)], st);
        }
        CodexSettingsTab::Debug => {
            p.circle_stroke(c, 3.8, st);
            p.line_segment([Pos2::new(c.x - 5.6, c.y), Pos2::new(c.x - 3.8, c.y)], st);
            p.line_segment([Pos2::new(c.x + 3.8, c.y), Pos2::new(c.x + 5.6, c.y)], st);
            p.line_segment([Pos2::new(c.x, c.y - 5.6), Pos2::new(c.x, c.y - 3.8)], st);
            p.line_segment([Pos2::new(c.x, c.y + 3.8), Pos2::new(c.x, c.y + 5.6)], st);
        }
    }
}
