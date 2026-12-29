//! Pure-Rust native `eframe::App` shell wiring 3-pane layout, native macOS traffic-light
//! clearance, outer composer tray, floating popovers, `⌘K` palette, permission dialog,
//! and zero-copy in-process `AppHub` + background worker channel (zero `WKWebView`, zero HTTP).

use std::collections::{BTreeMap, BTreeSet, HashMap};
#[cfg(not(target_os = "macos"))]
use std::io::Write;
use std::path::Path;
use std::process::Command;
#[cfg(not(target_os = "macos"))]
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use egui::{
    Align, Area, CentralPanel, Color32, CornerRadius, Id, Layout, Margin, Order, Panel, Rect,
    RichText, ScrollArea, Sense, Shadow, Stroke, Vec2,
};

use crate::acp_client::ImageAttachment;
use crate::codex_settings::{
    CodexSettingsAction, CodexSettingsCtx, CodexSettingsState, render_codex_settings,
};
use crate::codex_settings_data::{CodexSettingsTab, parse_hex_rgb};
use crate::hooks::{HookEvent, load_session_hook_events};
use crate::icons::{
    IconStore, VecIcon, compact_tooltip, icon_button, paint_folder_animated, paint_icon,
    paint_pixel_loader,
};
use crate::inspector::{
    BgTaskItem, InspectorAction, InspectorState, InspectorTabKind, load_plugin_panel_entries,
    load_session_bg_tasks, render_inspector,
};
use crate::local_data::{
    CommandResult, ConfigAssetItem, DirEntryItem, FilePreview, GitReviewReport, MarketplacePlugin,
    PluginItem, SkillIconInfo, fetch_plugins, fetch_quota, home_dir, install_plugin,
    list_workspace_dir, load_claw_skills_and_assets, load_git_review, load_marketplace_plugins,
    load_skill_icon_map, read_workspace_file, run_side_ask, run_workspace_command,
    set_plugin_enabled, uninstall_plugin,
};
use crate::pages::{
    ChatViewState, Page, PageAction, PluginDetailMeta, PluginDetailTab, load_plugin_detail_meta,
    render_chat_area, render_plugins_page, render_skills_page,
};
use crate::popovers::{
    PopoverAction, PopoverCtx, PopoverKind, initials, mode_accent_color, mode_icon, mode_label_zh,
    model_brand, show_popover,
};
use crate::pr_review::{
    PrAction, PrReviewState, PrSummary, RepoMeta, fetch_avatar_to_cache, fetch_my_pull_requests,
    fetch_pr_diff, fetch_repo_meta, fetch_single_pull_request, mutate_pr_label, mutate_pr_reviewer,
    mutate_pr_state, render_pr_review_page,
};
use crate::sidecar_host::{SidecarHost, SidecarState};
use crate::state::{AppHub, StateSnapshot};
use crate::theme::{Palette, apply_style, strong_text};
use crate::widgets::{effort_label_zh, paint_ring};

enum BgMsg {
    Quota(Result<crate::local_data::QuotaCache, String>),
    Skills(Vec<ConfigAssetItem>),
    SkillIcons(
        BTreeMap<String, SkillIconInfo>,
        BTreeMap<String, SkillIconInfo>,
    ),
    Plugins(Vec<PluginItem>, Vec<MarketplacePlugin>),
    MarketMeta(BTreeMap<String, String>, BTreeMap<String, String>),
    PluginLogoReady(String, String),
    Review(GitReviewReport),
    PrList(Result<Vec<PrSummary>, String>),
    PrSingle(Result<Box<PrSummary>, String>),
    PrRepoMeta(String, Result<RepoMeta, String>),
    PrMutated(String, Result<String, String>),
    PrDiff(String, Result<String, String>),
    PrAvatar(String, String),
    DirEntries(String, Vec<DirEntryItem>),
    Preview(Result<FilePreview, String>),
    PreviewImage(Result<(String, String, egui::ColorImage), String>),
    PastedImage(Result<(ImageAttachment, egui::ColorImage, String), String>),
    BgTasks(String, Vec<BgTaskItem>),
    TermResult(CommandResult),
    SideAsk(Result<String, String>),
    PickedFolder(String),
    PickedFiles(Vec<String>),
    SshHosts(Vec<String>),
    HookEvents(String, Vec<HookEvent>),
    Toast(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum NavLocation {
    Chat(String),
    Skills,
    Review,
    Plugins(Option<String>),
    Settings,
}

fn short_now_hhmm() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let local = (secs + 8 * 3600) % 86_400;
    format!("{:02}:{:02}", local / 3600, (local % 3600) / 60)
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(m);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn relative_time_zh(raw: &str) -> String {
    let s = raw.trim();
    if s.len() < 10 {
        return String::new();
    }
    let y = s[0..4].parse::<i64>().ok();
    let m = s[5..7].parse::<u32>().ok();
    let d = s[8..10].parse::<u32>().ok();
    let (Some(y), Some(m), Some(d)) = (y, m, d) else {
        return String::new();
    };
    let (hh, mm, ss) = if s.len() >= 19 {
        (
            s[11..13].parse::<i64>().unwrap_or(0),
            s[14..16].parse::<i64>().unwrap_or(0),
            s[17..19].parse::<i64>().unwrap_or(0),
        )
    } else {
        (0, 0, 0)
    };
    let ts = days_from_civil(y, m, d) * 86_400 + hh * 3600 + mm * 60 + ss;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |dur| dur.as_secs() as i64);
    let diff = (now - ts).max(0);
    if diff < 60 {
        "刚刚".to_owned()
    } else if diff < 3600 {
        format!("{} 分钟前", diff / 60)
    } else if diff < 86_400 {
        format!("{} 小时前", diff / 3600)
    } else {
        format!("{} 天前", diff / 86_400)
    }
}

const NEW_DRAFT_KEY: &str = "__new__";

fn shade_rgb(col: Color32, factor: f32, lighten: bool) -> Color32 {
    let [r, g, b, a] = col.to_srgba_unmultiplied();
    let target = if lighten { 255.0 } else { 0.0 };
    let mix = |c: u8| -> u8 {
        (f32::from(c) + (target - f32::from(c)) * factor)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgba_unmultiplied(mix(r), mix(g), mix(b), a)
}

pub struct AgyNativeApp {
    hub: AppHub,
    snap: StateSnapshot,
    seen_seq: u64,
    bg_tx: Sender<BgMsg>,
    bg_rx: Receiver<BgMsg>,
    icons: IconStore,

    page: Page,
    codex_settings: CodexSettingsState,
    sidebar_open: bool,
    sidebar_anim: f32,
    inspector_open: bool,
    inspector_anim: f32,
    inspector_w_anim: f32,
    inspector: InspectorState,
    pinned_open: bool,
    projects_open: bool,
    recent_open: bool,
    archived_open: bool,
    composer_draft: String,
    pending_images: Vec<(ImageAttachment, egui::TextureHandle, String)>,
    drafts: HashMap<String, String>,
    draft_images: HashMap<String, Vec<(ImageAttachment, egui::TextureHandle, String)>>,
    draft_session_key: String,
    active_popover: Option<(PopoverKind, Rect)>,
    composer_rect: Rect,
    composer_user_h: Option<f32>,
    composer_last_scroll_rect: Rect,
    composer_sel_dragging: bool,
    effort_drag: Option<f32>,
    model_picker_list: bool,
    proj_search: String,
    host_show_ssh: bool,
    ssh_hosts: Vec<String>,
    slash_idx: usize,
    palette_open: bool,
    palette_query: String,
    confirm_delete: Option<String>,
    toast: Option<(String, Instant)>,
    recent_toasts: Vec<(String, String)>,
    unread_notifs: usize,
    nav_history: Vec<NavLocation>,
    nav_idx: usize,
    nav_applying: bool,
    overview_sub_open: bool,
    overview_more_open: bool,
    agent_sub_open: bool,
    composer_focus_req: bool,
    block_heights: HashMap<String, f32>,
    block_heights_key: (String, i32, u32),
    embedded_views: eframe::EmbeddedViews,
    sidecar_host: SidecarHost,
    webviews: BTreeMap<String, agy_wkview::SidecarWebView>,
    loaded_urls: BTreeMap<String, String>,

    expanded_thoughts: BTreeSet<u64>,
    expanded_steps: BTreeSet<String>,
    expanded_tools: BTreeSet<String>,
    expanded_diff_cards: BTreeSet<String>,
    expanded_hooks: BTreeSet<String>,
    expanded_projects: BTreeSet<String>,
    project_anims: HashMap<String, f32>,
    hook_events: Vec<HookEvent>,
    hook_session_id: String,
    skill_icons: BTreeMap<String, SkillIconInfo>,
    mcp_icons: BTreeMap<String, SkillIconInfo>,
    skills_items: Vec<ConfigAssetItem>,
    skills_search: String,
    skills_selected: Option<usize>,
    review_report: Option<GitReviewReport>,
    pr_review: PrReviewState,
    installed_plugins: Vec<PluginItem>,
    market_plugins: Vec<MarketplacePlugin>,
    market_categories: BTreeMap<String, String>,
    cached_plugin_logos: BTreeMap<String, String>,
    logo_dl_started: BTreeSet<String>,
    logo_dl_tx: Option<Sender<(String, String, String)>>,
    plugins_market_tab: bool,
    plugins_filter_open: bool,
    plugins_category: String,
    plugins_search: String,
    selected_plugin: Option<String>,
    plugin_detail_tab: PluginDetailTab,
    plugin_detail_cmds_open: bool,
    plugin_detail_cache: Option<PluginDetailMeta>,
    pending_ctx_text: String,
    sidebar_search: String,
    sidebar_search_open: bool,
    loader_dismissed: bool,
    start_instant: Instant,
    no_backend: bool,
    last_style_key: Option<(String, String, String, u64)>,
    current_frame: u64,
    popover_opened_frame: u64,
    paste_pending: Arc<AtomicBool>,
    paste_monitor: Option<agy_wkview::PasteShortcutMonitor>,
    caffeinate_child: Option<std::process::Child>,
}

impl AgyNativeApp {
    pub fn new(
        ctx: &egui::Context,
        embedded_views: eframe::EmbeddedViews,
        hub: AppHub,
        no_backend: bool,
    ) -> Self {
        let (bg_tx, bg_rx) = mpsc::channel();
        let snap = hub.snapshot();
        let seen_seq = hub.event_bus().current_seq();
        let rp_dir = snap.cwd.clone();

        // Wake the egui event loop immediately when any ACP/state event arrives (0% idle polling).
        let bus = hub.event_bus();
        let wake_ctx = ctx.clone();
        let _ = thread::Builder::new()
            .name("agy-native-wake".to_owned())
            .spawn(move || {
                let mut seq = bus.current_seq();
                loop {
                    if let Some((next_seq, _)) = bus.wait_next(seq, Duration::from_secs(2)) {
                        seq = next_seq;
                        wake_ctx.request_repaint();
                    }
                }
            });

        // Preload skill/MCP plugin icon mappings & initial workspace listing in background
        {
            let tx = bg_tx.clone();
            let dir = rp_dir.clone();
            let agy_bin = hub.agy_bin();
            let _ = thread::Builder::new()
                .name("agy-native-init".to_owned())
                .spawn(move || {
                    let (sk, mc) = load_skill_icon_map();
                    let _ = tx.send(BgMsg::SkillIcons(sk, mc));
                    let entries = list_workspace_dir(Path::new(&dir), false);
                    let _ = tx.send(BgMsg::DirEntries(dir.clone(), entries));
                    let skills = load_claw_skills_and_assets(&agy_bin, Path::new(&dir));
                    let _ = tx.send(BgMsg::Skills(skills));
                    let ssh = read_ssh_hosts();
                    let _ = tx.send(BgMsg::SshHosts(ssh));
                    let inst = fetch_plugins(&agy_bin);
                    let mkt = load_marketplace_plugins();
                    let _ = tx.send(BgMsg::Plugins(inst, mkt));
                });
        }

        let dark = snap.prefs.theme_variant != "light";
        let pal = Palette::build(
            &snap.prefs.theme,
            &snap.prefs.theme_variant,
            &snap.prefs.accent,
            dark,
        );
        apply_style(ctx, &pal, snap.prefs.font_size as f32);
        let last_style_key = Some((
            snap.prefs.theme.clone(),
            snap.prefs.theme_variant.clone(),
            snap.prefs.accent.clone(),
            snap.prefs.font_size.to_bits(),
        ));

        let initial_panels = load_plugin_panel_entries(&[], dark);
        let mut inspector = InspectorState::new(rp_dir);
        inspector.plugin_panels = initial_panels;
        let initial_nav = NavLocation::Chat(snap.session_id.clone());

        let paste_pending = Arc::new(AtomicBool::new(false));
        let paste_monitor = {
            let flag = Arc::clone(&paste_pending);
            let wake = ctx.clone();
            agy_wkview::PasteShortcutMonitor::install(Arc::new(move || {
                flag.store(true, Ordering::Release);
                wake.request_repaint();
            }))
        };
        let initial_draft_key = Self::session_draft_key(&snap.session_id);
        let mut codex_settings = CodexSettingsState::load();
        if codex_settings.prefs.default_full_view {
            inspector.wide = true;
        }
        let caffeinate_child = if codex_settings.prefs.prevent_sleep {
            Command::new("/usr/bin/caffeinate")
                .args(["-i", "-w", &std::process::id().to_string()])
                .spawn()
                .ok()
        } else {
            None
        };
        let _ = &mut codex_settings;
        Self {
            hub,
            snap,
            seen_seq,
            bg_tx,
            bg_rx,
            icons: IconStore::new(),
            page: Page::Chat,
            codex_settings,
            sidebar_open: true,
            sidebar_anim: 1.0,
            inspector_open: false,
            inspector_anim: 0.0,
            inspector_w_anim: 420.0,
            inspector,
            pinned_open: true,
            projects_open: true,
            recent_open: true,
            archived_open: false,
            composer_draft: String::new(),
            pending_images: Vec::new(),
            drafts: HashMap::new(),
            draft_images: HashMap::new(),
            draft_session_key: initial_draft_key,
            active_popover: None,
            composer_rect: Rect::NOTHING,
            composer_user_h: None,
            composer_last_scroll_rect: Rect::NOTHING,
            composer_sel_dragging: false,
            effort_drag: None,
            model_picker_list: false,
            proj_search: String::new(),
            host_show_ssh: false,
            ssh_hosts: Vec::new(),
            slash_idx: 0,
            palette_open: false,
            palette_query: String::new(),
            confirm_delete: None,
            toast: None,
            recent_toasts: Vec::new(),
            unread_notifs: 0,
            nav_history: vec![initial_nav],
            nav_idx: 0,
            nav_applying: false,
            overview_sub_open: false,
            overview_more_open: false,
            agent_sub_open: false,
            composer_focus_req: false,
            block_heights: HashMap::new(),
            block_heights_key: (String::new(), 0, 0),
            embedded_views,
            sidecar_host: SidecarHost::new(),
            webviews: BTreeMap::new(),
            loaded_urls: BTreeMap::new(),
            expanded_thoughts: BTreeSet::new(),
            expanded_steps: BTreeSet::new(),
            expanded_tools: BTreeSet::new(),
            expanded_diff_cards: BTreeSet::new(),
            expanded_hooks: BTreeSet::new(),
            expanded_projects: BTreeSet::new(),
            project_anims: HashMap::new(),
            hook_events: Vec::new(),
            hook_session_id: String::new(),
            skill_icons: BTreeMap::new(),
            mcp_icons: BTreeMap::new(),
            skills_items: Vec::new(),
            skills_search: String::new(),
            skills_selected: None,
            review_report: None,
            pr_review: PrReviewState::new(),
            installed_plugins: Vec::new(),
            market_plugins: Vec::new(),
            market_categories: BTreeMap::new(),
            cached_plugin_logos: BTreeMap::new(),
            logo_dl_started: BTreeSet::new(),
            logo_dl_tx: None,
            plugins_market_tab: false,
            plugins_filter_open: false,
            plugins_category: "全部".to_owned(),
            plugins_search: String::new(),
            selected_plugin: None,
            plugin_detail_tab: PluginDetailTab::Overview,
            plugin_detail_cmds_open: true,
            plugin_detail_cache: None,
            pending_ctx_text: String::new(),
            sidebar_search: String::new(),
            sidebar_search_open: false,
            loader_dismissed: no_backend,
            start_instant: Instant::now(),
            no_backend,
            last_style_key,
            current_frame: 0,
            popover_opened_frame: 0,
            paste_pending,
            paste_monitor,
            caffeinate_child,
        }
    }

    pub fn open_settings_tab(&mut self, tab: CodexSettingsTab) {
        self.codex_settings.tab = tab;
        self.page = Page::Settings;
        self.loader_dismissed = true;
    }

    fn set_toast(&mut self, msg: impl Into<String>) {
        let m = msg.into();
        self.recent_toasts.push((short_now_hhmm(), m.clone()));
        if self.recent_toasts.len() > 16 {
            let overflow = self.recent_toasts.len() - 16;
            self.recent_toasts.drain(0..overflow);
        }
        self.unread_notifs = self.unread_notifs.saturating_add(1).min(99);
        self.toast = Some((m, Instant::now() + Duration::from_secs(3)));
    }

    fn current_nav_loc(&self) -> NavLocation {
        match self.page {
            Page::Chat => NavLocation::Chat(self.snap.session_id.clone()),
            Page::Skills => NavLocation::Skills,
            Page::Review => NavLocation::Review,
            Page::Plugins => NavLocation::Plugins(self.selected_plugin.clone()),
            Page::Settings => NavLocation::Settings,
        }
    }

    fn sync_nav_history(&mut self) {
        let cur = self.current_nav_loc();
        if self.nav_applying {
            if self.nav_history.get(self.nav_idx) == Some(&cur) {
                self.nav_applying = false;
            }
            return;
        }
        if self.nav_history.get(self.nav_idx) != Some(&cur) {
            self.nav_history.truncate(self.nav_idx + 1);
            self.nav_history.push(cur);
            if self.nav_history.len() > 64 {
                self.nav_history.remove(0);
            }
            self.nav_idx = self.nav_history.len() - 1;
        }
    }

    fn session_draft_key(session_id: &str) -> String {
        if session_id.is_empty() {
            NEW_DRAFT_KEY.to_owned()
        } else {
            session_id.to_owned()
        }
    }

    fn switch_draft_key(&mut self, next_key: String) {
        if next_key == self.draft_session_key {
            return;
        }
        let prev_key = std::mem::replace(&mut self.draft_session_key, next_key.clone());
        if self.composer_draft.trim().is_empty() {
            self.drafts.remove(&prev_key);
        } else {
            self.drafts
                .insert(prev_key.clone(), std::mem::take(&mut self.composer_draft));
        }
        self.composer_draft = self.drafts.remove(&next_key).unwrap_or_default();
        if self.pending_images.is_empty() {
            self.draft_images.remove(&prev_key);
        } else {
            self.draft_images
                .insert(prev_key, std::mem::take(&mut self.pending_images));
        }
        self.pending_images = self.draft_images.remove(&next_key).unwrap_or_default();
    }

    fn sync_draft_session(&mut self) {
        let next_key = Self::session_draft_key(&self.snap.session_id);
        if next_key == self.draft_session_key {
            return;
        }
        // Promote an unsent new-chat draft once ACP returns the fresh session UUID.
        if self.draft_session_key == NEW_DRAFT_KEY
            && next_key != NEW_DRAFT_KEY
            && self.snap.entries.is_empty()
            && !self.drafts.contains_key(&next_key)
            && !self.draft_images.contains_key(&next_key)
        {
            self.draft_session_key = next_key;
            return;
        }
        self.switch_draft_key(next_key);
    }

    fn start_new_session(&mut self) {
        self.switch_draft_key(NEW_DRAFT_KEY.to_owned());
        let _ = self.hub.new_session(None);
        self.snap = self.hub.snapshot();
        self.seen_seq = self.hub.event_bus().current_seq();
        self.page = Page::Chat;
    }

    fn switch_to_session(&mut self, sid: &str) {
        if sid != self.snap.session_id || self.snap.entries.is_empty() {
            self.switch_draft_key(Self::session_draft_key(sid));
            let _ = self.hub.open_session(sid);
            self.snap = self.hub.snapshot();
            self.seen_seq = self.hub.event_bus().current_seq();
        }
        self.page = Page::Chat;
    }

    fn navigate_history(&mut self, ctx: &egui::Context, delta: isize) {
        let next = self.nav_idx as isize + delta;
        if next < 0 || (next as usize) >= self.nav_history.len() {
            return;
        }
        self.nav_idx = next as usize;
        self.nav_applying = true;
        let loc = self.nav_history[self.nav_idx].clone();
        match loc {
            NavLocation::Chat(sid) => {
                if sid.is_empty() {
                    self.start_new_session();
                } else if sid != self.snap.session_id {
                    self.switch_to_session(&sid);
                } else {
                    self.page = Page::Chat;
                }
            }
            NavLocation::Skills => {
                self.page = Page::Skills;
                if self.skills_items.is_empty() {
                    self.spawn_refresh_skills();
                }
            }
            NavLocation::Review => {
                self.page = Page::Review;
                self.spawn_refresh_review();
            }
            NavLocation::Plugins(sel) => {
                self.page = Page::Plugins;
                self.selected_plugin = sel;
                if self.installed_plugins.is_empty() {
                    self.spawn_refresh_plugins(ctx);
                }
            }
            NavLocation::Settings => {
                self.page = Page::Settings;
            }
        }
        self.snap = self.hub.snapshot();
        if self.nav_history.get(self.nav_idx) == Some(&self.current_nav_loc()) {
            self.nav_applying = false;
        }
    }

    fn sync_inspector_cwd_to_session(&mut self) {
        let cwd = self.hub.current_cwd();
        if !cwd.is_empty() && Path::new(&cwd).is_dir() && self.inspector.current_dir != cwd {
            self.spawn_list_dir(cwd);
        }
    }

    #[expect(dead_code, reason = "voice dictation unavailable in claw-code")]
    fn trigger_voice_dictation(&mut self, ctx: &egui::Context) {
        self.page = Page::Chat;
        self.composer_focus_req = true;
        let tx = self.bg_tx.clone();
        let repaint = ctx.clone();
        let _ = thread::spawn(move || {
            // Double-press Fn (key code 63) requests macOS system Dictation when Accessibility is enabled.
            let out = Command::new("/usr/bin/osascript")
                .args([
                    "-e",
                    "tell application \"System Events\"\nkey code 63\ndelay 0.08\nkey code 63\nend tell",
                ])
                .output();
            let msg = match out {
                Ok(o) if o.status.success() => {
                    "已请求唤起系统听写（如未响应请按两次 Fn）".to_owned()
                }
                Ok(_) => "未获辅助功能权限，请按两次 Fn / 🎤 使用系统听写".to_owned(),
                Err(e) => format!("唤起系统听写失败：{e}"),
            };
            let _ = tx.send(BgMsg::Toast(msg));
            repaint.request_repaint();
        });
    }

    fn spawn_refresh_quota(&self) {
        let tx = self.bg_tx.clone();
        let bin = self.hub.agy_bin();
        let _ = thread::spawn(move || {
            let _ = tx.send(BgMsg::Quota(fetch_quota(&bin)));
        });
    }

    fn spawn_refresh_skills(&self) {
        let tx = self.bg_tx.clone();
        let bin = self.hub.agy_bin();
        let cwd = self.hub.current_cwd();
        let _ = thread::spawn(move || {
            let _ = tx.send(BgMsg::Skills(load_claw_skills_and_assets(
                &bin,
                Path::new(&cwd),
            )));
        });
    }

    fn spawn_refresh_plugins(&self, ctx: &egui::Context) {
        let tx = self.bg_tx.clone();
        let bin = self.hub.agy_bin();
        let repaint = ctx.clone();
        let _ = thread::spawn(move || {
            let _ = tx.send(BgMsg::Plugins(
                fetch_plugins(&bin),
                load_marketplace_plugins(),
            ));
            repaint.request_repaint();
            let (cats, logos) = load_market_meta_and_cached_logos();
            let _ = tx.send(BgMsg::MarketMeta(cats, logos));
            repaint.request_repaint();
        });
    }

    fn spawn_fetch_plugin_logo(&mut self, ctx: &egui::Context, name: String, url: String) {
        if !url.starts_with("https://")
            || self.logo_dl_started.contains(&name)
            || self.logo_dl_started.len() > 200
        {
            return;
        }
        let safe_name: String = name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        if safe_name.is_empty() {
            return;
        }
        let ext = if url
            .split('?')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .ends_with(".svg")
        {
            "svg"
        } else if url
            .split('?')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .ends_with(".png")
        {
            "png"
        } else if url
            .split('?')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .ends_with(".webp")
        {
            "webp"
        } else {
            return;
        };
        self.logo_dl_started.insert(name.clone());
        let dl_tx = self.logo_dl_tx.get_or_insert_with(|| {
            let (qtx, qrx) = mpsc::channel::<(String, String, String)>();
            let out_tx = self.bg_tx.clone();
            let out_ctx = ctx.clone();
            let _ = thread::spawn(move || {
                let dir = home_dir().join("Library/Application Support/AgyLite/plugin_logos");
                let _ = std::fs::create_dir_all(&dir);
                while let Ok((pl_name, pl_url, filename)) = qrx.recv() {
                    let dst = dir.join(&filename);
                    if !dst.is_file() {
                        let status = Command::new("/usr/bin/curl")
                            .args(["-fsSL", "--max-time", "6", "-o"])
                            .arg(&dst)
                            .arg(&pl_url)
                            .status();
                        let ok = status.is_ok_and(|s| s.success())
                            && std::fs::metadata(&dst).is_ok_and(|m| m.len() > 16);
                        if !ok {
                            let _ = std::fs::remove_file(&dst);
                            continue;
                        }
                    }
                    let _ = out_tx.send(BgMsg::PluginLogoReady(
                        pl_name,
                        dst.to_string_lossy().into_owned(),
                    ));
                    out_ctx.request_repaint();
                }
            });
            qtx
        });
        let _ = dl_tx.send((name, url, format!("{safe_name}.{ext}")));
    }

    fn spawn_refresh_review(&self) {
        let tx = self.bg_tx.clone();
        let cwd = self.hub.current_cwd();
        let _ = thread::spawn(move || {
            let _ = tx.send(BgMsg::Review(load_git_review(Path::new(&cwd))));
        });
    }

    fn spawn_list_dir(&self, dir: String) {
        let tx = self.bg_tx.clone();
        let _ = thread::spawn(move || {
            let entries = list_workspace_dir(Path::new(&dir), false);
            let _ = tx.send(BgMsg::DirEntries(dir, entries));
        });
    }

    fn spawn_pick_folder(&self) {
        let tx = self.bg_tx.clone();
        let _ = thread::spawn(move || {
            if let Ok(out) = Command::new("/usr/bin/osascript")
                .args([
                    "-e",
                    r#"try
  POSIX path of (choose folder with prompt "选择项目文件夹")
on error
  ""
end try"#,
                ])
                .output()
            {
                let p = String::from_utf8_lossy(&out.stdout).trim().to_owned();
                if !p.is_empty() {
                    let _ = tx.send(BgMsg::PickedFolder(p));
                }
            }
        });
    }

    fn spawn_pick_files(&self) {
        let tx = self.bg_tx.clone();
        let _ = thread::spawn(move || {
            if let Ok(out) = Command::new("/usr/bin/osascript")
                .args([
                    "-e",
                    r#"try
  set fs to choose file with prompt "选择要附加的文件" with multiple selections allowed
  set out to ""
  repeat with f in fs
    set out to out & POSIX path of f & linefeed
  end repeat
  return out
on error
  ""
end try"#,
                ])
                .output()
            {
                let list: Vec<String> = String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect();
                if !list.is_empty() {
                    let _ = tx.send(BgMsg::PickedFiles(list));
                }
            }
        });
    }

    fn poll_updates(&mut self, ctx: &egui::Context) {
        let cur_seq = self.hub.event_bus().current_seq();
        if cur_seq != self.seen_seq {
            self.seen_seq = cur_seq;
            self.snap = self.hub.snapshot();
            self.sync_draft_session();
            if self.snap.connected || self.start_instant.elapsed() > Duration::from_secs(6) {
                self.loader_dismissed = true;
            }
        } else if !self.loader_dismissed
            && (self.snap.connected
                || self.no_backend
                || self.start_instant.elapsed() > Duration::from_secs(6))
        {
            self.loader_dismissed = true;
        }

        while let Ok(msg) = self.bg_rx.try_recv() {
            match msg {
                BgMsg::Quota(Ok(q)) => {
                    self.hub.update_quota(q);
                    self.snap = self.hub.snapshot();
                    self.seen_seq = self.hub.event_bus().current_seq();
                }
                BgMsg::Quota(Err(e)) => self.set_toast(format!("配额刷新失败：{e}")),
                BgMsg::Skills(items) => self.skills_items = items,
                BgMsg::SkillIcons(sk, mc) => {
                    self.skill_icons = sk;
                    self.mcp_icons = mc;
                }
                BgMsg::Plugins(inst, mkt) => {
                    let dark = self.snap.prefs.theme_variant != "light";
                    let panels = load_plugin_panel_entries(&inst, dark);
                    for p in &panels {
                        if let Some(lp) = &p.logo_path {
                            self.cached_plugin_logos
                                .entry(p.plugin_id.clone())
                                .or_insert_with(|| lp.clone());
                        }
                    }
                    self.inspector.plugin_panels = panels;
                    self.inspector.plugins = inst.clone();
                    self.installed_plugins = inst;
                    self.market_plugins = mkt;
                }
                BgMsg::MarketMeta(cats, logos) => {
                    self.market_categories = cats;
                    for (k, v) in logos {
                        self.cached_plugin_logos.insert(k, v);
                    }
                }
                BgMsg::PluginLogoReady(name, path) => {
                    self.icons.forget_plugin_cache(&path);
                    self.cached_plugin_logos.insert(name, path);
                    ctx.request_repaint();
                }
                BgMsg::Review(r) => {
                    self.inspector.review = Some(r.clone());
                    self.review_report = Some(r);
                }
                BgMsg::PrList(res) => {
                    self.pr_review.loading = false;
                    self.pr_review.loaded = true;
                    match res {
                        Ok(list) => {
                            self.pr_review.error.clear();
                            self.pr_review.prs = list;
                            if self.pr_review.selected_idx >= self.pr_review.prs.len() {
                                self.pr_review.selected_idx = 0;
                            }
                        }
                        Err(e) => self.pr_review.error = e,
                    }
                }
                BgMsg::PrSingle(res) => {
                    self.pr_review.loading = false;
                    match res {
                        Ok(pr) => {
                            let pr = *pr;
                            self.pr_review.error.clear();
                            if let Some(pos) = self.pr_review.prs.iter().position(|p| {
                                p.repo.eq_ignore_ascii_case(&pr.repo) && p.number == pr.number
                            }) {
                                self.pr_review.prs[pos] = pr;
                                self.pr_review.selected_idx = pos;
                            } else {
                                self.pr_review.prs.insert(0, pr);
                                self.pr_review.selected_idx = 0;
                            }
                            self.pr_review.diff_tab = false;
                            self.pr_review.search.clear();
                        }
                        Err(e) => self.set_toast(format!("查询 PR 失败：{e}")),
                    }
                }
                BgMsg::PrRepoMeta(repo, res) => {
                    self.pr_review.repo_meta_inflight.remove(&repo);
                    match res {
                        Ok(meta) => {
                            self.pr_review.repo_meta.insert(repo, meta);
                        }
                        Err(e) => self.set_toast(format!("拉取仓库信息失败：{e}")),
                    }
                }
                BgMsg::PrMutated(repo_num, res) => match res {
                    Ok(msg) => {
                        self.set_toast(msg);
                        if let Some((repo, num_s)) = repo_num.split_once('#')
                            && let Ok(num) = num_s.parse::<u64>()
                        {
                            let tx = self.bg_tx.clone();
                            let repo_s = repo.to_owned();
                            let _ = thread::spawn(move || {
                                let _ = tx.send(BgMsg::PrSingle(
                                    fetch_single_pull_request(&repo_s, num).map(Box::new),
                                ));
                            });
                        }
                    }
                    Err(e) => self.set_toast(format!("GitHub 操作失败：{e}")),
                },
                BgMsg::PrDiff(key, res) => {
                    self.pr_review.diff_loading = false;
                    match res {
                        Ok(diff) => {
                            self.pr_review.diff_cache.insert(key, diff);
                        }
                        Err(e) => self.set_toast(format!("拉取 PR Diff 失败：{e}")),
                    }
                }
                BgMsg::PrAvatar(login, path) => {
                    self.icons.forget_plugin_cache(&path);
                    self.pr_review.avatars.insert(login, path);
                }
                BgMsg::DirEntries(dir, entries) => {
                    self.inspector.current_dir = dir;
                    self.inspector.dir_entries = entries;
                }
                BgMsg::Preview(Ok(pv)) => {
                    self.inspector.file_cache.insert(pv.path.clone(), pv);
                }
                BgMsg::Preview(Err(e)) => self.set_toast(format!("预览失败：{e}")),
                BgMsg::PreviewImage(Ok((path, name, ci))) => {
                    let sz = ci.resolution();
                    let tex = ctx.load_texture(
                        format!("rp-img-{path}"),
                        ci,
                        egui::TextureOptions::LINEAR,
                    );
                    self.inspector.image_cache.insert(path, (name, tex, sz));
                }
                BgMsg::PreviewImage(Err(e)) => self.set_toast(format!("图片加载失败：{e}")),
                BgMsg::PastedImage(Ok((att, ci, name))) => {
                    let tex = ctx.load_texture(
                        format!("paste-thumb-{name}"),
                        ci,
                        egui::TextureOptions::LINEAR,
                    );
                    self.pending_images.push((att, tex, name));
                    self.set_toast("已从剪贴板粘贴图片");
                }
                BgMsg::PastedImage(Err(e)) => self.set_toast(format!("粘贴图片失败：{e}")),
                BgMsg::BgTasks(sid, tasks) => {
                    if sid == self.snap.session_id {
                        self.inspector.bg_tasks = tasks;
                    }
                }
                BgMsg::TermResult(r) => self.inspector.term_out = Some(r),
                BgMsg::SideAsk(Ok(a)) => self.inspector.ask_a = a,
                BgMsg::SideAsk(Err(e)) => self.inspector.ask_a = format!("提问失败：{e}"),
                BgMsg::PickedFolder(p) => {
                    if let Err(e) = self.hub.set_cwd(&p) {
                        self.set_toast(e);
                    } else {
                        self.snap = self.hub.snapshot();
                        self.spawn_list_dir(p);
                    }
                }
                BgMsg::PickedFiles(list) => {
                    for p in list {
                        self.composer_draft.push_str(&format!("@{p} "));
                    }
                }
                BgMsg::SshHosts(hosts) => self.ssh_hosts = hosts,
                BgMsg::HookEvents(sid, events) => {
                    if sid == self.snap.session_id {
                        self.inspector.hook_events = events.clone();
                        self.hook_events = events;
                    }
                }
                BgMsg::Toast(m) => self.set_toast(m),
            }
            ctx.request_repaint();
        }

        if self.snap.session_id != self.hook_session_id {
            self.hook_session_id = self.snap.session_id.clone();
            self.hook_events.clear();
            self.inspector.hook_events.clear();
            self.inspector.bg_tasks.clear();
            let sid = self.hook_session_id.clone();
            if !sid.is_empty() {
                let tx = self.bg_tx.clone();
                let repaint = ctx.clone();
                let _ = thread::spawn(move || {
                    let events = load_session_hook_events(&sid);
                    let _ = tx.send(BgMsg::HookEvents(sid.clone(), events));
                    let tasks = load_session_bg_tasks(&sid);
                    let _ = tx.send(BgMsg::BgTasks(sid, tasks));
                    repaint.request_repaint();
                });
            }
        }
    }

    fn toggle_popover(&mut self, kind: PopoverKind, anchor: Rect) {
        if self
            .active_popover
            .as_ref()
            .is_some_and(|(k, _)| *k == kind)
        {
            self.active_popover = None;
        } else {
            self.host_show_ssh = false;
            self.model_picker_list = false;
            self.overview_sub_open = false;
            self.overview_more_open = false;
            self.agent_sub_open = false;
            self.proj_search.clear();
            self.popover_opened_frame = self.current_frame;
            self.active_popover = Some((kind, anchor));
        }
    }

    fn spawn_paste_clipboard_image(&self, _ctx: &egui::Context) {
        let _ = self.bg_tx.send(BgMsg::Toast(
            "claw-code 暂不支持图片附件，请使用 @path 引用文件".to_owned(),
        ));
    }

    fn send_prompt(&mut self, text: String) {
        let trimmed = text.trim();
        if trimmed.is_empty() && self.pending_ctx_text.is_empty() && self.pending_images.is_empty()
        {
            return;
        }
        let body = if self.pending_ctx_text.is_empty() {
            trimmed.to_owned()
        } else {
            format!(
                "{}\n\n{trimmed}",
                std::mem::take(&mut self.pending_ctx_text)
            )
        };
        let images: Vec<ImageAttachment> = std::mem::take(&mut self.pending_images)
            .into_iter()
            .map(|(att, _, _)| att)
            .collect();
        self.composer_draft.clear();
        self.drafts.remove(&self.draft_session_key);
        self.draft_images.remove(&self.draft_session_key);
        self.page = Page::Chat;
        if let Err(e) = self.hub.send_prompt(&body, &images) {
            self.set_toast(format!("发送失败：{e}"));
        }
    }

    fn handle_popover_action(&mut self, ctx: &egui::Context, act: PopoverAction) {
        match act {
            PopoverAction::Close => self.active_popover = None,
            PopoverAction::SelectModel { config_id, value } => {
                if let Err(e) = self.hub.select_config(&config_id, &value) {
                    self.set_toast(format!("切换模型失败：{e}"));
                }
            }
            PopoverAction::SelectEffort { config_id, value } => {
                if let Err(e) = self.hub.select_config(&config_id, &value) {
                    self.set_toast(format!("切换思考强度失败：{e}"));
                }
            }
            PopoverAction::SelectAgent(agent) => {
                let was_unlocked = !self.snap.agent_locked;
                if let Err(e) = self.hub.select_agent(&agent) {
                    self.set_toast(e);
                } else {
                    if was_unlocked {
                        self.draft_session_key = NEW_DRAFT_KEY.to_owned();
                    }
                    self.snap = self.hub.snapshot();
                    self.seen_seq = self.hub.event_bus().current_seq();
                    let lbl = if agent.is_empty() {
                        "主智能体"
                    } else {
                        agent.as_str()
                    };
                    self.set_toast(format!("已切换智能体：{lbl}"));
                }
            }
            PopoverAction::OpenUsage => {
                if let Some((_, anchor)) = self.active_popover.clone() {
                    self.popover_opened_frame = self.current_frame;
                    self.active_popover = Some((PopoverKind::ContextWindow, anchor));
                }
            }
            PopoverAction::SelectMode(m) => {
                if let Err(e) = self.hub.select_mode(&m) {
                    self.set_toast(format!("切换模式失败：{e}"));
                }
            }
            PopoverAction::SetCwd(cwd) => match self.hub.set_cwd(&cwd) {
                Ok(next) => {
                    self.snap = self.hub.snapshot();
                    self.spawn_list_dir(next);
                }
                Err(e) => self.set_toast(e),
            },
            PopoverAction::PickNewProject | PopoverAction::PickFolder => self.spawn_pick_folder(),
            PopoverAction::PickFiles => self.spawn_pick_files(),
            PopoverAction::InsertText(t) => {
                if t.starts_with('/') {
                    self.composer_draft = t;
                } else {
                    self.composer_draft.push_str(&t);
                }
            }
            PopoverAction::OpenSlash => {
                self.composer_draft = "/".to_owned();
                self.slash_idx = 0;
            }
            PopoverAction::RefreshQuota => self.spawn_refresh_quota(),
            PopoverAction::RefreshState => {
                self.snap = self.hub.snapshot();
                self.set_toast("已刷新");
            }
            PopoverAction::ToggleStore => {
                if let Err(e) = self.hub.toggle_store() {
                    self.set_toast(e);
                } else {
                    self.set_toast("已切换历史库");
                }
            }
            PopoverAction::ToggleArchived => {
                let next = !self.snap.prefs.show_archived;
                let _ = self
                    .hub
                    .update_prefs(&serde_json::json!({ "showArchived": next }));
            }
            PopoverAction::ToggleTheme => {
                let next = if self.snap.prefs.theme_variant == "dark" {
                    "light"
                } else {
                    "dark"
                };
                let _ = self
                    .hub
                    .update_prefs(&serde_json::json!({ "themeVariant": next }));
            }
            PopoverAction::OpenSettings => self.page = Page::Settings,
            PopoverAction::OpenSkills => {
                self.page = Page::Skills;
                if self.skills_items.is_empty() {
                    self.spawn_refresh_skills();
                }
            }
            PopoverAction::OpenReview => {
                self.page = Page::Review;
                self.spawn_refresh_review();
            }
            PopoverAction::OpenPlugins => {
                self.page = Page::Plugins;
                if self.installed_plugins.is_empty() {
                    self.spawn_refresh_plugins(ctx);
                }
            }
            PopoverAction::OpenPalette => self.palette_open = true,
            PopoverAction::OpenBrowserAgent => self.composer_draft.push_str("/browser "),
            PopoverAction::OpenDrivePlugins => {
                self.page = Page::Plugins;
                self.plugins_market_tab = false;
                self.plugins_search = "Google Drive".to_owned();
                if self.market_plugins.is_empty() {
                    self.spawn_refresh_plugins(ctx);
                }
            }
            PopoverAction::OpenHostSsh => self.host_show_ssh = true,
            PopoverAction::BackHostMain => self.host_show_ssh = false,
            PopoverAction::PinSession(sid) => self.hub.toggle_pin(&sid),
            PopoverAction::ArchiveSession(sid) => self.hub.toggle_archive(&sid),
            PopoverAction::DeleteSession(sid) => self.confirm_delete = Some(sid),
            PopoverAction::CopyText(txt, msg) => {
                ctx.copy_text(txt);
                self.set_toast(msg);
            }
            PopoverAction::ExportMarkdown => {
                let (name, md) = self.hub.export_session_markdown();
                ctx.copy_text(md);
                self.set_toast(format!("已复制 Markdown（{name}）"));
            }
            PopoverAction::OpenInspectorReview => {
                self.inspector_open = true;
                self.inspector.open_or_focus(InspectorTabKind::Changes);
                self.spawn_refresh_review();
            }
            PopoverAction::OpenInspectorFiles => {
                self.inspector_open = true;
                self.sync_inspector_cwd_to_session();
                self.inspector.open_or_focus(InspectorTabKind::FilesBrowser);
            }
            PopoverAction::OpenInspectorTerminal => {
                self.inspector_open = true;
                self.sync_inspector_cwd_to_session();
                self.inspector.open_or_focus(InspectorTabKind::Terminal);
            }
            PopoverAction::OpenInspectorBrowser => {
                self.inspector_open = true;
                self.inspector.open_or_focus(InspectorTabKind::NewTab);
                self.inspector.focus_new_tab_search = true;
            }
            PopoverAction::OpenInspectorBgTasks => {
                self.inspector_open = true;
                self.inspector.open_or_focus(InspectorTabKind::NewTab);
                self.inspector.bg_tasks_expanded = true;
                let sid = self.snap.session_id.clone();
                if !sid.is_empty() {
                    let tx = self.bg_tx.clone();
                    let repaint = ctx.clone();
                    let _ = thread::spawn(move || {
                        let tasks = load_session_bg_tasks(&sid);
                        let _ = tx.send(BgMsg::BgTasks(sid, tasks));
                        repaint.request_repaint();
                    });
                }
            }
            PopoverAction::OpenPluginPanel(pid) => {
                self.inspector_open = true;
                self.inspector
                    .open_or_focus(InspectorTabKind::PluginPanel(pid));
            }
            PopoverAction::OpenFile(p) => self.open_file_in_inspector(p, false),
            PopoverAction::MarkNotificationsRead => {
                self.unread_notifs = 0;
                self.recent_toasts.clear();
            }
            PopoverAction::Toast(msg) => self.set_toast(msg),
        }
    }

    fn open_file_in_inspector(&mut self, path: String, force_reload: bool) {
        self.inspector_open = true;
        let is_img = crate::markdown::is_image_path(&path);
        let kind = if is_img {
            InspectorTabKind::Image(path.clone())
        } else {
            InspectorTabKind::File(path.clone())
        };
        self.inspector.open_or_focus(kind);
        let p = Path::new(&path);
        if let Some(parent) = p.parent()
            && parent.is_dir()
        {
            self.spawn_list_dir(parent.to_string_lossy().into_owned());
        }
        let tx = self.bg_tx.clone();
        if is_img {
            if !force_reload && self.inspector.image_cache.contains_key(&path) {
                return;
            }
            let _ = thread::spawn(move || {
                let res = std::fs::read(&path)
                    .map_err(|e| e.to_string())
                    .and_then(|bytes| {
                        let img = image::load_from_memory(&bytes)
                            .map_err(|e| e.to_string())?
                            .to_rgba8();
                        let sz = [img.width() as usize, img.height() as usize];
                        let ci = egui::ColorImage::from_rgba_unmultiplied(sz, img.as_raw());
                        let name = Path::new(&path)
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or(&path)
                            .to_owned();
                        Ok((path, name, ci))
                    });
                let _ = tx.send(BgMsg::PreviewImage(res));
            });
        } else {
            if !force_reload && self.inspector.file_cache.contains_key(&path) {
                return;
            }
            let _ = thread::spawn(move || {
                let _ = tx.send(BgMsg::Preview(read_workspace_file(Path::new(&path))));
            });
        }
    }

    fn handle_inspector_action(&mut self, ctx: &egui::Context, act: InspectorAction) {
        match act {
            InspectorAction::OpenFile(p) => self.open_file_in_inspector(p, false),
            InspectorAction::ReloadFile(p) => self.open_file_in_inspector(p, true),
            InspectorAction::OpenDir(dir) => {
                self.inspector.open_or_focus(InspectorTabKind::FilesBrowser);
                self.spawn_list_dir(dir);
            }
            InspectorAction::RevealFile(path) => {
                let _ = Command::new("/usr/bin/open").args(["-R", &path]).spawn();
            }
            InspectorAction::OpenExternal(path) => {
                let _ = Command::new("/usr/bin/open").arg(&path).spawn();
            }
            InspectorAction::CopyText(t) => {
                ctx.copy_text(t);
            }
            InspectorAction::RefreshReview => self.spawn_refresh_review(),
            InspectorAction::RunTerminal(cmd) => {
                let tx = self.bg_tx.clone();
                let cwd = self.inspector.current_dir.clone();
                let _ = thread::spawn(move || {
                    let _ = tx.send(BgMsg::TermResult(run_workspace_command(
                        Path::new(&cwd),
                        &cmd,
                    )));
                });
            }
            InspectorAction::ClearTerminal => self.inspector.term_out = None,
            InspectorAction::SideAsk(q) => {
                let tx = self.bg_tx.clone();
                let bin = self.hub.agy_bin();
                let (m, e) = self.hub.current_model_and_effort();
                let _ = thread::spawn(move || {
                    let _ = tx.send(BgMsg::SideAsk(run_side_ask(&bin, &m, &e, "", &q)));
                });
            }
            InspectorAction::TogglePlugin { name, enabled } => {
                let bin = self.hub.agy_bin();
                let tx = self.bg_tx.clone();
                let _ = thread::spawn(move || match set_plugin_enabled(&bin, &name, enabled) {
                    Ok(()) => {
                        let _ = tx.send(BgMsg::Plugins(
                            fetch_plugins(&bin),
                            load_marketplace_plugins(),
                        ));
                    }
                    Err(e) => {
                        let _ = tx.send(BgMsg::Toast(e));
                    }
                });
            }
            InspectorAction::RefreshPlugins => self.spawn_refresh_plugins(ctx),
            InspectorAction::OpenPluginsPage => {
                self.page = Page::Plugins;
                self.selected_plugin = None;
                if self.installed_plugins.is_empty() {
                    self.spawn_refresh_plugins(ctx);
                }
            }
            InspectorAction::OpenPluginPanel(pid) => {
                self.inspector_open = true;
                self.inspector
                    .open_or_focus(InspectorTabKind::PluginPanel(pid));
            }
            InspectorAction::StartSidecar(pid) => {
                let dark = self.snap.prefs.theme_variant != "light";
                self.sidecar_host.ensure_started(
                    &pid,
                    &self.snap.session_id,
                    dark,
                    &self.hub.agy_bin(),
                    ctx.clone(),
                );
            }
            InspectorAction::ReloadSidecar(pid) => {
                if let Some(wv) = self.webviews.get(&pid) {
                    wv.reload();
                } else {
                    let dark = self.snap.prefs.theme_variant != "light";
                    self.sidecar_host.stop_plugin(&pid);
                    self.loaded_urls.remove(&pid);
                    self.sidecar_host.ensure_started(
                        &pid,
                        &self.snap.session_id,
                        dark,
                        &self.hub.agy_bin(),
                        ctx.clone(),
                    );
                }
            }
            InspectorAction::OpenSidecarBrowser(pid) => {
                if let Some(SidecarState::Ready { url }) = self.sidecar_host.state(&pid) {
                    let _ = Command::new("/usr/bin/open").arg(url).spawn();
                }
            }
            InspectorAction::RefreshBgTasks => {
                let sid = self.snap.session_id.clone();
                if !sid.is_empty() {
                    let tx = self.bg_tx.clone();
                    let repaint = ctx.clone();
                    let _ = thread::spawn(move || {
                        let tasks = load_session_bg_tasks(&sid);
                        let _ = tx.send(BgMsg::BgTasks(sid, tasks));
                        repaint.request_repaint();
                    });
                }
            }
            InspectorAction::ToggleWide => self.inspector.wide = !self.inspector.wide,
            InspectorAction::ClosePanel => self.inspector_open = false,
            InspectorAction::OpenUrl(url) => {
                let _ = Command::new("/usr/bin/open").arg(url).spawn();
            }
            InspectorAction::Toast(msg) => self.set_toast(msg),
        }
    }

    fn handle_page_action(&mut self, ctx: &egui::Context, act: PageAction) {
        match act {
            PageAction::SendPrompt(t) => self.send_prompt(t),
            PageAction::CopyText(t) => {
                ctx.copy_text(t);
            }
            PageAction::QuoteText(t) => {
                let snippet: String = t.lines().take(6).map(|l| format!("> {l}\n")).collect();
                self.composer_draft.push_str(&snippet);
                self.composer_draft.push('\n');
                self.page = Page::Chat;
            }
            PageAction::OpenFile(path) => self.open_file_in_inspector(path, false),
            PageAction::OpenUrl(url) => {
                let _ = Command::new("/usr/bin/open").arg(url).spawn();
            }
            PageAction::OpenReview => {
                self.page = Page::Review;
                self.spawn_refresh_review();
            }
            PageAction::RefreshSkills => self.spawn_refresh_skills(),
            PageAction::RefreshReview => self.spawn_refresh_review(),
            PageAction::RefreshPlugins => self.spawn_refresh_plugins(ctx),
            PageAction::TogglePlugin { name, enabled } => {
                let bin = self.hub.agy_bin();
                let tx = self.bg_tx.clone();
                let _ = thread::spawn(move || match set_plugin_enabled(&bin, &name, enabled) {
                    Ok(()) => {
                        let _ = tx.send(BgMsg::Plugins(
                            fetch_plugins(&bin),
                            load_marketplace_plugins(),
                        ));
                    }
                    Err(e) => {
                        let _ = tx.send(BgMsg::Toast(e));
                    }
                });
            }
            PageAction::InstallPlugin(spec) => {
                let bin = self.hub.agy_bin();
                let tx = self.bg_tx.clone();
                let _ = thread::spawn(move || match install_plugin(&bin, &spec) {
                    Ok(()) => {
                        let _ = tx.send(BgMsg::Plugins(
                            fetch_plugins(&bin),
                            load_marketplace_plugins(),
                        ));
                        let _ = tx.send(BgMsg::Toast(format!("已安装 {spec}")));
                    }
                    Err(e) => {
                        let _ = tx.send(BgMsg::Toast(e));
                    }
                });
            }
            PageAction::UninstallPlugin(name) => {
                let bin = self.hub.agy_bin();
                let tx = self.bg_tx.clone();
                let _ = thread::spawn(move || match uninstall_plugin(&bin, &name) {
                    Ok(()) => {
                        let _ = tx.send(BgMsg::Plugins(
                            fetch_plugins(&bin),
                            load_marketplace_plugins(),
                        ));
                        let _ = tx.send(BgMsg::Toast(format!("已卸载 {name}")));
                    }
                    Err(e) => {
                        let _ = tx.send(BgMsg::Toast(e));
                    }
                });
            }
            PageAction::FetchPluginLogo { name, url } => {
                self.spawn_fetch_plugin_logo(ctx, name, url)
            }
            PageAction::UseSuggestedPrompt(prompt) => {
                self.start_new_session();
                self.composer_draft = prompt;
            }
            PageAction::SideAsk(q) => {
                self.inspector_open = true;
                self.inspector.open_or_focus(InspectorTabKind::Ask);
                self.inspector.ask_q = q.clone();
                let tx = self.bg_tx.clone();
                let bin = self.hub.agy_bin();
                let (m, e) = self.hub.current_model_and_effort();
                let _ = thread::spawn(move || {
                    let _ = tx.send(BgMsg::SideAsk(run_side_ask(&bin, &m, &e, "", &q)));
                });
            }
            PageAction::SetTheme { preset, variant } => {
                let _ = self
                    .hub
                    .update_prefs(&serde_json::json!({ "theme": preset, "themeVariant": variant }));
            }
            PageAction::SetAccent(ac) => {
                let _ = self.hub.update_prefs(&serde_json::json!({ "accent": ac }));
            }
            PageAction::SetFontSize(sz) => {
                let _ = self
                    .hub
                    .update_prefs(&serde_json::json!({ "fontSize": sz }));
            }
            PageAction::ToggleStore => {
                let _ = self.hub.toggle_store();
            }
            PageAction::ToggleAnimations(v) => {
                let _ = self
                    .hub
                    .update_prefs(&serde_json::json!({ "enableAnimations": v }));
            }
            PageAction::ToggleSandbox(v) => {
                let _ = self.hub.update_prefs(&serde_json::json!({ "sandbox": v }));
            }
        }
    }

    fn handle_codex_settings_action(&mut self, ctx: &egui::Context, act: CodexSettingsAction) {
        match act {
            CodexSettingsAction::BackToApp => self.page = Page::Chat,
            CodexSettingsAction::SetTheme { preset, variant } => {
                self.handle_page_action(ctx, PageAction::SetTheme { preset, variant });
            }
            CodexSettingsAction::SetAccent(ac) => {
                self.handle_page_action(ctx, PageAction::SetAccent(ac));
            }
            CodexSettingsAction::SetFontSize(sz) => {
                self.handle_page_action(ctx, PageAction::SetFontSize(sz));
            }
            CodexSettingsAction::ToggleAnimations(v) => {
                self.handle_page_action(ctx, PageAction::ToggleAnimations(v));
            }
            CodexSettingsAction::ToggleSandbox(v) => {
                self.handle_page_action(ctx, PageAction::ToggleSandbox(v));
            }
            CodexSettingsAction::TogglePreventSleep(on) => {
                if let Some(mut child) = self.caffeinate_child.take() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
                if on {
                    self.caffeinate_child = Command::new("/usr/bin/caffeinate")
                        .args(["-i", "-w", &std::process::id().to_string()])
                        .spawn()
                        .ok();
                    self.set_toast("已开启防休眠（caffeinate -i）");
                } else {
                    self.set_toast("已关闭防休眠");
                }
            }
            CodexSettingsAction::SetMode(mode) => {
                if let Err(e) = self.hub.select_mode(&mode) {
                    self.set_toast(format!("切换权限模式失败：{e}"));
                } else {
                    self.set_toast(format!("已切换权限模式：{}", mode_label_zh(&mode)));
                }
            }
            CodexSettingsAction::UnarchiveSession(sid) => {
                self.hub.toggle_archive(&sid);
                self.set_toast("已取消归档");
            }
            CodexSettingsAction::ArchiveAllSessions => {
                let ids: Vec<String> = self
                    .snap
                    .pinned_sessions
                    .iter()
                    .chain(self.snap.recent_sessions.iter())
                    .map(|s| s.session_id.clone())
                    .collect();
                for sid in &ids {
                    self.hub.toggle_archive(sid);
                }
                self.set_toast(format!("已归档 {} 个会话", ids.len()));
            }
            CodexSettingsAction::DeleteSession(sid) => {
                self.confirm_delete = Some(sid);
            }
            CodexSettingsAction::TogglePlugin { name, enabled } => {
                self.handle_page_action(ctx, PageAction::TogglePlugin { name, enabled });
            }
            CodexSettingsAction::InstallPlugin(spec) => {
                self.handle_page_action(ctx, PageAction::InstallPlugin(spec));
            }
            CodexSettingsAction::RefreshPlugins => {
                self.handle_page_action(ctx, PageAction::RefreshPlugins);
            }
            CodexSettingsAction::OpenReviewPage => {
                self.page = Page::Review;
                self.spawn_refresh_review();
            }
            CodexSettingsAction::OpenFile(p) => {
                self.page = Page::Chat;
                self.open_file_in_inspector(p, false);
            }
            CodexSettingsAction::RevealPath(p) => {
                let target = Path::new(&p);
                if target.is_dir() {
                    let _ = Command::new("/usr/bin/open").arg(target).spawn();
                } else {
                    let _ = Command::new("/usr/bin/open").args(["-R", &p]).spawn();
                }
            }
            CodexSettingsAction::SetCwd(dir) => {
                if let Err(e) = self.hub.set_cwd(&dir) {
                    self.set_toast(format!("切换目录失败：{e}"));
                } else {
                    self.set_toast(format!("当前工作目录：{dir}"));
                }
            }
            CodexSettingsAction::CopyText(txt, msg) => {
                ctx.copy_text(txt);
                self.set_toast(msg);
            }
            CodexSettingsAction::Toast(msg) => self.set_toast(msg),
        }
    }
}

impl Drop for AgyNativeApp {
    fn drop(&mut self) {
        if let Some(mut child) = self.caffeinate_child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.paste_monitor = None;
        self.webviews.clear();
        self.sidecar_host.stop_all();
        self.hub.shutdown();
    }
}

impl eframe::App for AgyNativeApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.current_frame = ctx.cumulative_frame_nr();
        self.poll_updates(&ctx);

        // Drain system clipboard paste triggered by native macOS `Cmd+V` monitor
        // (supports both focused `TextEdit` widgets and auto-focus paste into composer).
        if self.paste_pending.swap(false, Ordering::AcqRel) {
            if let Some(txt) = read_system_clipboard() {
                if !txt.is_empty() {
                    let has_focus = ctx.memory(|m| m.focused().is_some());
                    if has_focus {
                        ctx.input_mut(|i| i.events.push(egui::Event::Paste(txt)));
                    } else if self.page == Page::Chat && !self.palette_open {
                        self.composer_draft.push_str(&txt);
                        self.composer_focus_req = true;
                    }
                } else if self.page == Page::Chat && !self.palette_open {
                    self.spawn_paste_clipboard_image(&ctx);
                }
            } else if self.page == Page::Chat && !self.palette_open {
                self.spawn_paste_clipboard_image(&ctx);
            }
        }

        // Real global keyboard shortcuts matching the Shortcuts Settings table
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::K)) {
            self.palette_open = !self.palette_open;
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::N)) {
            self.start_new_session();
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Comma)) {
            self.page = if self.page == Page::Settings {
                Page::Chat
            } else {
                Page::Settings
            };
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Slash)) {
            self.codex_settings.tab = CodexSettingsTab::Shortcuts;
            self.page = Page::Settings;
        }
        if ctx.input(|i| {
            (i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::S))
                || (i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::B))
        }) {
            self.sidebar_open = !self.sidebar_open;
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::OpenBracket))
            && self.nav_idx > 0
        {
            self.navigate_history(&ctx, -1);
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::CloseBracket))
            && self.nav_idx + 1 < self.nav_history.len()
        {
            self.navigate_history(&ctx, 1);
        }
        if ctx.input(|i| {
            (i.modifiers.command && i.key_pressed(egui::Key::J))
                || (i.modifiers.ctrl && i.key_pressed(egui::Key::Backtick))
        }) {
            self.inspector_open = true;
            self.sync_inspector_cwd_to_session();
            self.inspector.open_or_focus(InspectorTabKind::Terminal);
        }
        if ctx.input(|i| i.modifiers.ctrl && i.modifiers.shift && i.key_pressed(egui::Key::G)) {
            self.inspector_open = true;
            self.inspector.open_or_focus(InspectorTabKind::Changes);
            self.spawn_refresh_review();
        }
        if ctx.input(|i| i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::C)) {
            ctx.copy_text(self.snap.cwd.clone());
            self.set_toast("已复制工作目录");
        }
        if ctx.input(|i| i.modifiers.command && i.modifiers.alt && i.key_pressed(egui::Key::P))
            && !self.snap.session_id.is_empty()
        {
            self.hub.toggle_pin(&self.snap.session_id);
        }
        if ctx.input(|i| i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::A))
            && !self.snap.session_id.is_empty()
        {
            self.hub.toggle_archive(&self.snap.session_id);
        }
        if self.page == Page::Chat && !self.palette_open {
            let pasted_imgs: Vec<std::sync::Arc<egui::ColorImage>> = ctx.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| {
                        if let egui::Event::PasteImage(img) = e {
                            Some(std::sync::Arc::clone(img))
                        } else {
                            None
                        }
                    })
                    .collect()
            });
            for img in pasted_imgs {
                let tx = self.bg_tx.clone();
                let repaint = ctx.clone();
                let _ = thread::spawn(move || {
                    let _ = tx.send(BgMsg::PastedImage(color_image_to_png_attachment(&img)));
                    repaint.request_repaint();
                });
            }
            if ctx
                .input(|i| i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::V))
            {
                self.spawn_paste_clipboard_image(&ctx);
            }
        }

        let dark = self.snap.prefs.theme_variant != "light";
        let mut pal = Palette::build(
            &self.snap.prefs.theme,
            &self.snap.prefs.theme_variant,
            &self.snap.prefs.accent,
            dark,
        );
        // Apply live hex overrides & high contrast from Appearance Settings
        let bg_override = self.codex_settings.prefs.custom_bg_hex.trim();
        let fg_override = self.codex_settings.prefs.custom_fg_hex.trim();
        if (!dark || !bg_override.eq_ignore_ascii_case("#FFFFFF"))
            && let Some((r, g, b)) = parse_hex_rgb(bg_override)
        {
            pal.surface = Color32::from_rgb(r, g, b);
        }
        if (!dark || !fg_override.eq_ignore_ascii_case("#1A1C1F"))
            && let Some((r, g, b)) = parse_hex_rgb(fg_override)
        {
            pal.text = Color32::from_rgb(r, g, b);
            pal.text_emphasis = Color32::from_rgb(r, g, b);
        }
        if self.codex_settings.prefs.high_contrast == "开启" {
            if dark {
                pal.border = Color32::from_rgba_unmultiplied(255, 255, 255, 58);
                pal.border_strong = Color32::from_rgba_unmultiplied(255, 255, 255, 92);
                pal.text_secondary = Color32::from_rgb(0xE4, 0xE4, 0xE7);
            } else {
                pal.border = Color32::from_rgba_unmultiplied(0, 0, 0, 48);
                pal.border_strong = Color32::from_rgba_unmultiplied(0, 0, 0, 86);
                pal.text_secondary = Color32::from_rgb(0x27, 0x27, 0x2A);
            }
        }
        let style_key = (
            self.snap.prefs.theme.clone(),
            self.snap.prefs.theme_variant.clone(),
            self.snap.prefs.accent.clone(),
            self.snap.prefs.font_size.to_bits(),
        );
        if self.last_style_key.as_ref() != Some(&style_key) {
            apply_style(&ctx, &pal, self.snap.prefs.font_size as f32);
            self.inspector.plugin_panels = load_plugin_panel_entries(&self.installed_plugins, dark);
            self.last_style_key = Some(style_key);
        }

        // Startup Claw Code splash overlay while connecting
        if !self.loader_dismissed {
            CentralPanel::default()
                .frame(egui::Frame::NONE.fill(pal.surface))
                .show(ui, |ui| {
                    let center = ui.max_rect().center();
                    let ar =
                        Rect::from_center_size(center - Vec2::new(0.0, 14.0), Vec2::splat(60.0));
                    if let Some(tex) = self.icons.brand(&ctx, crate::icons::BrandIcon::Claw, dark) {
                        ui.painter().image(
                            tex.id(),
                            ar,
                            Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }
                    ui.painter().text(
                        center + Vec2::new(0.0, 32.0),
                        egui::Align2::CENTER_CENTER,
                        "正在连接 Claw Code…",
                        egui::FontId::proportional(13.0),
                        pal.text_muted,
                    );
                });
            ctx.request_repaint_after(Duration::from_millis(33));
            return;
        }

        // Smooth critically-damped drawer animations (60/120fps, 0% CPU when idle).
        let dt = ctx.input(|i| i.predicted_dt).clamp(0.0, 0.05);
        let anim_on = self.snap.prefs.enable_animations;
        let side_target = if self.sidebar_open { 1.0 } else { 0.0 };
        let insp_target = if self.inspector_open { 1.0 } else { 0.0 };
        let win_w = ctx.content_rect().width().max(640.0);
        let side_occ = if self.sidebar_open { 244.0 } else { 0.0 };
        let max_insp = (win_w - side_occ - 340.0).max(260.0);
        let base_insp: f32 = if self.inspector.wide { 620.0 } else { 420.0 };
        let insp_w_target = base_insp.min(max_insp);
        let mut animating = false;
        let step = |cur: &mut f32, target: f32, speed: f32, eps: f32| -> bool {
            if !anim_on || (*cur - target).abs() < eps {
                *cur = target;
                false
            } else {
                let k = 1.0 - (-dt * speed).exp();
                *cur += (target - *cur) * k;
                true
            }
        };
        animating |= step(&mut self.sidebar_anim, side_target, 16.0, 0.004);
        animating |= step(&mut self.inspector_anim, insp_target, 16.0, 0.004);
        if self.inspector_anim > 0.004 {
            animating |= step(&mut self.inspector_w_anim, insp_w_target, 16.0, 0.5);
        } else {
            self.inspector_w_anim = insp_w_target;
        }
        if animating {
            ctx.request_repaint();
        }

        // Full-window 2-pane Claw Code Settings view (32 pages across 6 groups)
        if self.page == Page::Settings {
            let mut cs_actions = Vec::new();
            render_codex_settings(
                ui,
                &mut self.codex_settings,
                CodexSettingsCtx {
                    snap: &self.snap,
                    installed_plugins: &self.installed_plugins,
                    skills_items: &self.skills_items,
                    ssh_hosts: &self.ssh_hosts,
                    icons: &mut self.icons,
                    pal: &pal,
                },
                &mut cs_actions,
            );
            for a in cs_actions {
                self.handle_codex_settings_action(&ctx, a);
            }
            if let Some(sid) = self.confirm_delete.clone() {
                egui::Window::new("删除历史会话？")
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                    .show(&ctx, |ui| {
                        ui.label("将永久删除此会话，此操作不可撤销。");
                        ui.horizontal(|ui| {
                            if ui.button("取消").clicked() {
                                self.confirm_delete = None;
                            }
                            if ui.button(RichText::new("删除").color(pal.del)).clicked() {
                                self.hub.delete_session(&sid);
                                self.confirm_delete = None;
                                self.set_toast("已删除会话");
                            }
                        });
                    });
            }
            if let Some((msg, until)) = self.toast.clone() {
                if Instant::now() < until {
                    Area::new(Id::unique("agy-toast"))
                        .order(Order::Tooltip)
                        .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -18.0))
                        .show(&ctx, |ui| {
                            egui::Frame::NONE
                                .fill(pal.surface_tertiary)
                                .stroke(Stroke::new(1.0, pal.border_strong))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::symmetric(12, 6))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(msg).size(12.2).color(pal.text_emphasis),
                                    );
                                });
                        });
                    ctx.request_repaint_after(Duration::from_millis(250));
                } else {
                    self.toast = None;
                }
            }
            self.sync_nav_history();
            return;
        }

        // Left collapsible Sidebar (244px full width, smooth clip-slide animation, borderless)
        let side_full_w = 244.0_f32;
        if self.sidebar_anim > 0.004 {
            let side_cur_w = (side_full_w * self.sidebar_anim).round().max(1.0);
            Panel::left("agy-sidebar")
                .exact_size(side_cur_w)
                .resizable(false)
                .show_separator_line(false)
                .frame(
                    egui::Frame::NONE
                        .fill(pal.sidebar_bg)
                        .inner_margin(Margin::ZERO)
                        .stroke(Stroke::NONE),
                )
                .show(ui, |ui| {
                    let pr = ui.max_rect();
                    ui.set_clip_rect(pr);
                    let inner_rect = Rect::from_min_max(
                        egui::Pos2::new(pr.right() - (side_full_w - 8.0), pr.top() + 8.0),
                        egui::Pos2::new(pr.right() - 8.0, pr.bottom() - 8.0),
                    );
                    let mut child = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(inner_rect)
                            .layout(Layout::top_down(Align::LEFT)),
                    );
                    let ui = &mut child;
                    // Top bar clearing macOS traffic lights (~76px)
                    ui.horizontal(|ui| {
                        ui.add_space(68.0);
                        if icon_button(
                            ui,
                            VecIcon::Sidebar,
                            24.0,
                            pal.text_muted,
                            pal.sidebar_hover,
                            "隐藏侧边栏",
                        )
                        .clicked()
                        {
                            self.sidebar_open = false;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let can_fwd = self.nav_idx + 1 < self.nav_history.len();
                            let can_back = self.nav_idx > 0;
                            let fwd_col = if can_fwd {
                                pal.text_secondary
                            } else {
                                pal.text_muted.gamma_multiply(0.38)
                            };
                            let back_col = if can_back {
                                pal.text_secondary
                            } else {
                                pal.text_muted.gamma_multiply(0.38)
                            };
                            if icon_button(
                                ui,
                                VecIcon::Fwd,
                                22.0,
                                fwd_col,
                                if can_fwd {
                                    pal.sidebar_hover
                                } else {
                                    Color32::TRANSPARENT
                                },
                                "前进",
                            )
                            .clicked()
                                && can_fwd
                            {
                                self.navigate_history(&ctx, 1);
                            }
                            if icon_button(
                                ui,
                                VecIcon::Back,
                                22.0,
                                back_col,
                                if can_back {
                                    pal.sidebar_hover
                                } else {
                                    Color32::TRANSPARENT
                                },
                                "返回",
                            )
                            .clicked()
                                && can_back
                            {
                                self.navigate_history(&ctx, -1);
                            }
                        });
                    });
                    ui.add_space(4.0);
                    // Brand row
                    ui.horizontal(|ui| {
                        ui.add_space(6.0);
                        ui.label(strong_text("Claw Code", 16.0, pal.text_emphasis));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(
                                ui,
                                VecIcon::Search,
                                24.0,
                                if self.sidebar_search_open {
                                    pal.accent
                                } else {
                                    pal.text_muted
                                },
                                pal.sidebar_hover,
                                if self.sidebar_search_open {
                                    "关闭搜索"
                                } else {
                                    "搜索对话"
                                },
                            )
                            .clicked()
                            {
                                self.sidebar_search_open = !self.sidebar_search_open;
                                if !self.sidebar_search_open {
                                    self.sidebar_search.clear();
                                }
                            }
                            let bell_r = icon_button(
                                ui,
                                VecIcon::Bell,
                                24.0,
                                pal.text_muted,
                                pal.sidebar_hover,
                                "通知",
                            );
                            if self.unread_notifs > 0 {
                                ui.painter().circle_filled(
                                    bell_r.rect.right_top() + Vec2::new(-5.5, 5.5),
                                    2.7,
                                    pal.accent,
                                );
                            }
                            if bell_r.clicked() {
                                self.unread_notifs = 0;
                                self.toggle_popover(PopoverKind::Notifications, bell_r.rect);
                            }
                        });
                    });
                    if self.sidebar_search_open {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let input_w = (ui.available_width() - 24.0).max(80.0);
                            let sr = ui.add(
                                egui::TextEdit::singleline(&mut self.sidebar_search)
                                    .id_salt("sb-search-input")
                                    .hint_text("筛选会话…")
                                    .desired_width(input_w),
                            );
                            if sr.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                self.sidebar_search.clear();
                                self.sidebar_search_open = false;
                            }
                            if icon_button(
                                ui,
                                VecIcon::XClose,
                                20.0,
                                pal.text_muted,
                                pal.sidebar_hover,
                                "清除并关闭",
                            )
                            .clicked()
                            {
                                self.sidebar_search.clear();
                                self.sidebar_search_open = false;
                            }
                        });
                    }
                    ui.add_space(6.0);

                    // Primary nav (no redundant 配额 item — quota lives in Account & Context popovers!)
                    let is_empty_chat = self.page == Page::Chat && self.snap.entries.is_empty();
                    for (icon, label, active, click_id) in [
                        (VecIcon::Compose, "新聊天", is_empty_chat, 0),
                        (VecIcon::Library, "技能", self.page == Page::Skills, 1),
                        (VecIcon::Review, "代码审查", self.page == Page::Review, 2),
                        (VecIcon::Plugins, "插件", self.page == Page::Plugins, 3),
                        (VecIcon::MoreGrid, "更多", false, 4),
                    ] {
                        let w = ui.available_width();
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::click());
                        let pressed = resp.is_pointer_button_down_on();
                        if resp.hovered() || pressed {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if active || resp.hovered() || pressed {
                            ui.painter().rect_filled(
                                rect,
                                CornerRadius::same(8),
                                if pressed || active {
                                    pal.sidebar_active
                                } else {
                                    pal.sidebar_hover
                                },
                            );
                        }
                        let mut c = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(rect.shrink2(Vec2::new(9.0, 0.0)))
                                .layout(Layout::left_to_right(Align::Center)),
                        );
                        c.spacing_mut().item_spacing.x = 9.0;
                        let (ir, _) = c.allocate_exact_size(Vec2::splat(14.5), Sense::hover());
                        paint_icon(
                            c.painter(),
                            ir,
                            icon,
                            if active {
                                pal.text_emphasis
                            } else {
                                pal.text_secondary
                            },
                        );
                        c.label(RichText::new(label).size(13.0).color(if active {
                            pal.text_emphasis
                        } else {
                            pal.text
                        }));
                        if resp.clicked() {
                            match click_id {
                                0 => {
                                    self.start_new_session();
                                }
                                1 => {
                                    self.page = Page::Skills;
                                    if self.skills_items.is_empty() {
                                        self.spawn_refresh_skills();
                                    }
                                }
                                2 => {
                                    self.page = Page::Review;
                                    self.spawn_refresh_review();
                                }
                                3 => {
                                    self.page = Page::Plugins;
                                    self.selected_plugin = None;
                                    if self.installed_plugins.is_empty() {
                                        self.spawn_refresh_plugins(&ctx);
                                    }
                                }
                                _ => self.toggle_popover(PopoverKind::MoreMenu, rect),
                            }
                        }
                    }

                    ui.add_space(8.0);
                    // Scrollable pinned + project groups + recent sessions
                    let foot_h = 44.0;
                    let q = if self.sidebar_search_open {
                        self.sidebar_search.trim().to_ascii_lowercase()
                    } else {
                        String::new()
                    };
                    let mut pending_session_menu: Option<(String, Rect)> = None;
                    let mut pending_cwd: Option<String> = None;
                    let mut pending_open_sid: Option<String> = None;
                    let active_chat_sid = if self.page == Page::Chat {
                        self.snap.session_id.clone()
                    } else {
                        String::new()
                    };
                    ScrollArea::vertical()
                        .id_salt("sb-sessions-scroll")
                        .max_height((ui.available_height() - foot_h).max(60.0))
                        .show(ui, |ui| {
                            let section_header = |ui: &mut egui::Ui,
                                                  label: &str,
                                                  open: bool,
                                                  count: usize|
                             -> bool {
                                let w = ui.available_width();
                                let (rect, resp) =
                                    ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::click());
                                let pressed = resp.is_pointer_button_down_on();
                                if resp.hovered() || pressed {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    ui.painter().rect_filled(
                                        rect,
                                        CornerRadius::same(6),
                                        if pressed {
                                            pal.sidebar_active
                                        } else {
                                            pal.sidebar_hover
                                        },
                                    );
                                }
                                let mut c = ui.new_child(
                                    egui::UiBuilder::new()
                                        .max_rect(rect.shrink2(Vec2::new(6.0, 0.0)))
                                        .layout(Layout::left_to_right(Align::Center)),
                                );
                                c.spacing_mut().item_spacing.x = 4.0;
                                c.label(RichText::new(label).size(11.4).color(pal.text_muted));
                                let (cr, _) =
                                    c.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                                paint_icon(
                                    c.painter(),
                                    cr,
                                    if open {
                                        VecIcon::ChevronDown
                                    } else {
                                        VecIcon::ChevronRight
                                    },
                                    pal.text_muted,
                                );
                                if count > 0 {
                                    c.label(
                                        RichText::new(format!("{count}"))
                                            .size(10.6)
                                            .color(pal.text_muted),
                                    );
                                }
                                resp.clicked()
                            };

                            let render_session_item =
                                |ui: &mut egui::Ui,
                                 s: &crate::acp_client::SessionSummary,
                                 indent: f32,
                                 height: f32,
                                 text_size: f32,
                                 inactive_col: Color32,
                                 menu_out: &mut Option<(String, Rect)>,
                                 open_out: &mut Option<String>| {
                                    let title = if s.title.is_empty() {
                                        "未命名对话"
                                    } else {
                                        &s.title
                                    };
                                    if !q.is_empty() && !title.to_ascii_lowercase().contains(&q) {
                                        return;
                                    }
                                    let act = self.page == Page::Chat
                                        && s.session_id == self.snap.session_id;
                                    let w = ui.available_width();
                                    let (rect, resp) = ui
                                        .allocate_exact_size(Vec2::new(w, height), Sense::click());
                                    let pressed = resp.is_pointer_button_down_on();
                                    if resp.hovered() || pressed {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if act || resp.hovered() || pressed {
                                        let bg = if pressed {
                                            shade_rgb(pal.sidebar_active, 0.25, dark)
                                        } else if act {
                                            if resp.hovered() {
                                                shade_rgb(pal.sidebar_active, 0.14, dark)
                                            } else {
                                                pal.sidebar_active
                                            }
                                        } else {
                                            pal.sidebar_hover
                                        };
                                        ui.painter().rect_filled(rect, CornerRadius::same(7), bg);
                                    }
                                    let is_bg_busy = self
                                        .snap
                                        .busy_session_ids
                                        .iter()
                                        .any(|id| id == &s.session_id);
                                    let has_draft = !act
                                        && (self
                                            .drafts
                                            .get(&s.session_id)
                                            .is_some_and(|d| !d.trim().is_empty())
                                            || self
                                                .draft_images
                                                .get(&s.session_id)
                                                .is_some_and(|imgs| !imgs.is_empty()));
                                    let right_pad = if has_draft && is_bg_busy {
                                        38.0
                                    } else if has_draft || is_bg_busy {
                                        26.0
                                    } else {
                                        8.0
                                    };
                                    let mut c = ui.new_child(
                                        egui::UiBuilder::new()
                                            .max_rect(Rect::from_min_max(
                                                egui::Pos2::new(rect.left() + indent, rect.top()),
                                                egui::Pos2::new(
                                                    rect.right() - right_pad,
                                                    rect.bottom(),
                                                ),
                                            ))
                                            .layout(Layout::left_to_right(Align::Center)),
                                    );
                                    c.add(
                                        egui::Label::new(
                                            RichText::new(title).size(text_size).color(if act {
                                                pal.text_emphasis
                                            } else {
                                                inactive_col
                                            }),
                                        )
                                        .truncate(),
                                    );
                                    if has_draft {
                                        let px =
                                            rect.right() - if is_bg_busy { 27.0 } else { 14.0 };
                                        let pr = Rect::from_center_size(
                                            egui::Pos2::new(px, rect.center().y),
                                            Vec2::splat(13.0),
                                        );
                                        paint_icon(
                                            ui.painter(),
                                            pr,
                                            VecIcon::EditPencil,
                                            pal.text_muted,
                                        );
                                    }
                                    if is_bg_busy {
                                        paint_pixel_loader(
                                            ui.painter(),
                                            egui::Pos2::new(rect.right() - 12.0, rect.center().y),
                                            10.0,
                                            ui.ctx().input(|i| i.time),
                                            pal.accent,
                                        );
                                        ui.ctx().request_repaint_after(Duration::from_millis(90));
                                    }
                                    if resp.clicked() {
                                        *open_out = Some(s.session_id.clone());
                                    }
                                    if resp.secondary_clicked() {
                                        *menu_out = Some((s.session_id.clone(), rect));
                                    }
                                };

                            let match_count = |list: &[crate::acp_client::SessionSummary]| {
                                if q.is_empty() {
                                    list.len()
                                } else {
                                    list.iter()
                                        .filter(|s| {
                                            let t = if s.title.is_empty() {
                                                "未命名对话"
                                            } else {
                                                s.title.as_str()
                                            };
                                            t.to_ascii_lowercase().contains(&q)
                                        })
                                        .count()
                                }
                            };

                            if !self.snap.pinned_sessions.is_empty() {
                                let cnt = match_count(&self.snap.pinned_sessions);
                                if (q.is_empty() || cnt > 0)
                                    && section_header(ui, "置顶", self.pinned_open, cnt)
                                {
                                    self.pinned_open = !self.pinned_open;
                                }
                                if self.pinned_open && (q.is_empty() || cnt > 0) {
                                    for s in &self.snap.pinned_sessions {
                                        render_session_item(
                                            ui,
                                            s,
                                            8.0,
                                            28.0,
                                            12.4,
                                            pal.text,
                                            &mut pending_session_menu,
                                            &mut pending_open_sid,
                                        );
                                    }
                                }
                                ui.add_space(6.0);
                            }

                            if !self.snap.project_groups.is_empty() {
                                if section_header(
                                    ui,
                                    "项目",
                                    self.projects_open,
                                    self.snap.project_groups.len(),
                                ) {
                                    self.projects_open = !self.projects_open;
                                }
                                if self.projects_open {
                                    let mut project_animating = false;
                                    let mut pending_reveal: Option<String> = None;
                                    for pg in &self.snap.project_groups {
                                        let expanded = self.expanded_projects.contains(&pg.cwd);
                                        let target_t = if expanded { 1.0 } else { 0.0 };
                                        let open_t = self
                                            .project_anims
                                            .entry(pg.cwd.clone())
                                            .or_insert(target_t);
                                        if !anim_on || (*open_t - target_t).abs() < 0.004 {
                                            *open_t = target_t;
                                        } else {
                                            let k = 1.0 - (-dt * 18.0).exp();
                                            *open_t += (target_t - *open_t) * k;
                                            project_animating = true;
                                        }
                                        let open_t = *open_t;

                                        let w = ui.available_width();
                                        let (rect, resp) = ui.allocate_exact_size(
                                            Vec2::new(w, 28.0),
                                            Sense::click(),
                                        );
                                        let menu_id =
                                            egui::Id::unique(("proj-more-menu", pg.cwd.as_str()));
                                        let menu_open = egui::Popup::is_id_open(ui.ctx(), menu_id);
                                        let row_hovered =
                                            ui.rect_contains_pointer(rect) || menu_open;
                                        let row_pressed = resp.is_pointer_button_down_on();
                                        if row_hovered || row_pressed {
                                            ui.ctx()
                                                .set_cursor_icon(egui::CursorIcon::PointingHand);
                                            ui.painter().rect_filled(
                                                rect,
                                                CornerRadius::same(7),
                                                if row_pressed {
                                                    pal.sidebar_active
                                                } else {
                                                    pal.sidebar_hover
                                                },
                                            );
                                        }
                                        let mut c = ui.new_child(
                                            egui::UiBuilder::new()
                                                .max_rect(rect.shrink2(Vec2::new(8.0, 0.0)))
                                                .layout(Layout::left_to_right(Align::Center)),
                                        );
                                        c.spacing_mut().item_spacing.x = 7.0;
                                        let (ir, _) = c
                                            .allocate_exact_size(Vec2::splat(14.5), Sense::hover());
                                        paint_folder_animated(
                                            c.painter(),
                                            ir,
                                            open_t,
                                            if expanded || row_hovered {
                                                pal.text_secondary
                                            } else {
                                                pal.text_muted
                                            },
                                        );
                                        let mut new_in_proj_clicked = false;
                                        let mut toggle_clicked = false;
                                        let mut action_consumed = false;
                                        c.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            ui.spacing_mut().item_spacing.x = 2.0;
                                            if row_hovered && expanded {
                                                let plus_r = icon_button(
                                                    ui,
                                                    VecIcon::Plus,
                                                    20.0,
                                                    pal.text_muted,
                                                    pal.hover,
                                                    "在此项目新建对话",
                                                );
                                                if plus_r.clicked() {
                                                    new_in_proj_clicked = true;
                                                    action_consumed = true;
                                                }
                                            }
                                            if row_hovered {
                                                let more_r = icon_button(
                                                    ui,
                                                    VecIcon::MoreVert,
                                                    20.0,
                                                    pal.text_muted,
                                                    pal.hover,
                                                    "项目操作",
                                                );
                                                if more_r.clicked() {
                                                    action_consumed = true;
                                                }
                                                egui::Popup::menu(&more_r).id(menu_id).show(|ui| {
                                                    ui.set_min_width(136.0);
                                                    if ui.button("在此项目新建对话").clicked()
                                                    {
                                                        new_in_proj_clicked = true;
                                                    }
                                                    if ui
                                                        .button(if expanded {
                                                            "收起项目"
                                                        } else {
                                                            "展开项目"
                                                        })
                                                        .clicked()
                                                    {
                                                        toggle_clicked = true;
                                                    }
                                                    if ui.button("在 Finder 中打开").clicked() {
                                                        pending_reveal = Some(pg.cwd.clone());
                                                    }
                                                });
                                            }
                                            ui.with_layout(
                                                Layout::left_to_right(Align::Center),
                                                |ui| {
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(&pg.name)
                                                                .size(12.4)
                                                                .color(
                                                                    if expanded || row_hovered {
                                                                        pal.text_emphasis
                                                                    } else {
                                                                        pal.text
                                                                    },
                                                                ),
                                                        )
                                                        .truncate(),
                                                    );
                                                },
                                            );
                                        });
                                        if new_in_proj_clicked {
                                            pending_cwd = Some(pg.cwd.clone());
                                        } else if toggle_clicked
                                            || (resp.clicked() && !action_consumed)
                                        {
                                            if expanded {
                                                self.expanded_projects.remove(&pg.cwd);
                                            } else {
                                                self.expanded_projects.insert(pg.cwd.clone());
                                            }
                                        }
                                        if open_t > 0.004 && !pg.sessions.is_empty() {
                                            let shown_sessions: Vec<_> = pg
                                                .sessions
                                                .iter()
                                                .filter(|s| {
                                                    let t = if s.title.is_empty() {
                                                        "未命名对话"
                                                    } else {
                                                        s.title.as_str()
                                                    };
                                                    q.is_empty()
                                                        || t.to_ascii_lowercase().contains(&q)
                                                })
                                                .collect();
                                            let row_h = 26.0_f32;
                                            let row_gap = 4.0_f32;
                                            let full_h = shown_sessions.len() as f32 * row_h
                                                + shown_sessions.len().saturating_sub(1) as f32
                                                    * row_gap;
                                            if full_h <= 0.5 {
                                                continue;
                                            }
                                            let cur_h = (full_h * open_t).max(1.0);
                                            let (clip_r, _) = ui.allocate_exact_size(
                                                Vec2::new(w, cur_h),
                                                Sense::hover(),
                                            );
                                            let mut sc = ui.new_child(
                                                egui::UiBuilder::new()
                                                    .max_rect(Rect::from_min_size(
                                                        clip_r.left_top(),
                                                        Vec2::new(w, full_h),
                                                    ))
                                                    .layout(Layout::top_down(Align::LEFT)),
                                            );
                                            sc.set_clip_rect(clip_r);
                                            sc.spacing_mut().item_spacing.y = row_gap;
                                            for s in shown_sessions {
                                                let title = if s.title.is_empty() {
                                                    "未命名对话"
                                                } else {
                                                    &s.title
                                                };
                                                let act = !active_chat_sid.is_empty()
                                                    && s.session_id == active_chat_sid;
                                                let (sr, sresp) = sc.allocate_exact_size(
                                                    Vec2::new(w, row_h),
                                                    Sense::click(),
                                                );
                                                let spressed = sresp.is_pointer_button_down_on();
                                                if sresp.hovered() || spressed {
                                                    sc.ctx().set_cursor_icon(
                                                        egui::CursorIcon::PointingHand,
                                                    );
                                                }
                                                if act || sresp.hovered() || spressed {
                                                    sc.painter().rect_filled(
                                                        sr,
                                                        CornerRadius::same(7),
                                                        if spressed {
                                                            shade_rgb(
                                                                pal.sidebar_active,
                                                                0.25,
                                                                dark,
                                                            )
                                                        } else if act {
                                                            pal.sidebar_active
                                                        } else {
                                                            pal.sidebar_hover
                                                        },
                                                    );
                                                }
                                                let is_bg_busy = self
                                                    .snap
                                                    .busy_session_ids
                                                    .iter()
                                                    .any(|id| id == &s.session_id);
                                                let has_draft = !act
                                                    && (self
                                                        .drafts
                                                        .get(&s.session_id)
                                                        .is_some_and(|d| !d.trim().is_empty())
                                                        || self
                                                            .draft_images
                                                            .get(&s.session_id)
                                                            .is_some_and(|imgs| !imgs.is_empty()));
                                                let mut rc = sc.new_child(
                                                    egui::UiBuilder::new()
                                                        .max_rect(Rect::from_min_max(
                                                            egui::Pos2::new(
                                                                sr.left() + 26.0,
                                                                sr.top(),
                                                            ),
                                                            egui::Pos2::new(
                                                                sr.right() - 8.0,
                                                                sr.bottom(),
                                                            ),
                                                        ))
                                                        .layout(Layout::right_to_left(
                                                            Align::Center,
                                                        )),
                                                );
                                                if is_bg_busy {
                                                    let (dr, _) = rc.allocate_exact_size(
                                                        Vec2::splat(11.0),
                                                        Sense::hover(),
                                                    );
                                                    paint_pixel_loader(
                                                        rc.painter(),
                                                        dr.center(),
                                                        10.0,
                                                        sc.ctx().input(|i| i.time),
                                                        pal.accent,
                                                    );
                                                    sc.ctx().request_repaint_after(
                                                        Duration::from_millis(90),
                                                    );
                                                }
                                                if has_draft {
                                                    let (pr, _) = rc.allocate_exact_size(
                                                        Vec2::splat(13.0),
                                                        Sense::hover(),
                                                    );
                                                    paint_icon(
                                                        rc.painter(),
                                                        pr,
                                                        VecIcon::EditPencil,
                                                        pal.text_muted,
                                                    );
                                                } else if !is_bg_busy {
                                                    let rel = relative_time_zh(&s.updated_at);
                                                    if !rel.is_empty() {
                                                        rc.label(
                                                            RichText::new(rel)
                                                                .size(10.8)
                                                                .color(pal.text_muted),
                                                        );
                                                    }
                                                }
                                                rc.with_layout(
                                                    Layout::left_to_right(Align::Center),
                                                    |ui| {
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(title)
                                                                    .size(12.0)
                                                                    .color(if act {
                                                                        pal.text_emphasis
                                                                    } else {
                                                                        pal.text_secondary
                                                                    }),
                                                            )
                                                            .truncate(),
                                                        );
                                                    },
                                                );
                                                if sresp.clicked() {
                                                    pending_open_sid = Some(s.session_id.clone());
                                                }
                                                if sresp.secondary_clicked() {
                                                    pending_session_menu =
                                                        Some((s.session_id.clone(), sr));
                                                }
                                            }
                                        }
                                    }
                                    if project_animating {
                                        ctx.request_repaint();
                                    }
                                    if let Some(path) = pending_reveal {
                                        let _ = Command::new("/usr/bin/open")
                                            .args(["-R", &path])
                                            .spawn();
                                    }
                                }
                                ui.add_space(6.0);
                            }

                            if !self.snap.recent_sessions.is_empty() {
                                let cnt = match_count(&self.snap.recent_sessions);
                                if (q.is_empty() || cnt > 0)
                                    && section_header(ui, "最近", self.recent_open, cnt)
                                {
                                    self.recent_open = !self.recent_open;
                                }
                                if self.recent_open && (q.is_empty() || cnt > 0) {
                                    for s in &self.snap.recent_sessions {
                                        render_session_item(
                                            ui,
                                            s,
                                            8.0,
                                            28.0,
                                            12.4,
                                            pal.text,
                                            &mut pending_session_menu,
                                            &mut pending_open_sid,
                                        );
                                    }
                                }
                                ui.add_space(6.0);
                            }

                            if !self.snap.archived_sessions.is_empty() {
                                let cnt = match_count(&self.snap.archived_sessions);
                                if (q.is_empty() || cnt > 0)
                                    && section_header(ui, "已归档", self.archived_open, cnt)
                                {
                                    self.archived_open = !self.archived_open;
                                }
                                if self.archived_open && (q.is_empty() || cnt > 0) {
                                    for s in &self.snap.archived_sessions {
                                        render_session_item(
                                            ui,
                                            s,
                                            8.0,
                                            26.0,
                                            12.0,
                                            pal.text_muted,
                                            &mut pending_session_menu,
                                            &mut pending_open_sid,
                                        );
                                    }
                                }
                            }
                        });
                    if let Some((sid, rect)) = pending_session_menu {
                        self.toggle_popover(PopoverKind::SessionMenu(sid), rect);
                    }
                    if let Some(sid) = pending_open_sid {
                        self.switch_to_session(&sid);
                    }
                    if let Some(cwd) = pending_cwd {
                        let _ = self.hub.set_cwd(&cwd);
                        self.snap = self.hub.snapshot();
                        self.spawn_list_dir(cwd);
                        self.page = Page::Chat;
                    }

                    // Bottom account button (real synced CLI email + opens quota-embedded popover)
                    ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                        let w = ui.available_width();
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(w, 36.0), Sense::click());
                        let pressed = resp.is_pointer_button_down_on();
                        if resp.hovered() || pressed {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            ui.painter().rect_filled(
                                rect,
                                CornerRadius::same(8),
                                if pressed {
                                    pal.sidebar_active
                                } else {
                                    pal.sidebar_hover
                                },
                            );
                        }
                        let mut c = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(rect.shrink2(Vec2::new(6.0, 0.0)))
                                .layout(Layout::left_to_right(Align::Center)),
                        );
                        c.spacing_mut().item_spacing.x = 8.0;
                        let (ar, _) = c.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
                        c.painter().circle_filled(ar.center(), 11.0, pal.purple);
                        c.painter().text(
                            ar.center(),
                            egui::Align2::CENTER_CENTER,
                            initials(&self.snap.account_email),
                            egui::FontId::proportional(9.5),
                            Color32::WHITE,
                        );
                        c.add(
                            egui::Label::new(
                                RichText::new(&self.snap.account_email)
                                    .size(12.2)
                                    .color(pal.text),
                            )
                            .truncate(),
                        );
                        if resp.clicked() {
                            self.toggle_popover(PopoverKind::AccountMenu, rect);
                        }
                    });
                });
        }

        // Optional Right Workbench (smooth clip-slide + width ease animation, borderless)
        if self.inspector_anim > 0.004 {
            let insp_full_w = self.inspector_w_anim.round().max(260.0);
            let insp_cur_w = (insp_full_w * self.inspector_anim).round().max(1.0);
            Panel::right("agy-inspector-anim")
                .exact_size(insp_cur_w)
                .resizable(false)
                .show_separator_line(false)
                .frame(egui::Frame::NONE.fill(pal.sidebar_bg))
                .show(ui, |ui| {
                    let pr = ui.max_rect();
                    ui.set_clip_rect(pr);
                    let inner_rect = Rect::from_min_max(
                        pr.left_top(),
                        egui::Pos2::new(pr.left() + insp_full_w, pr.bottom()),
                    );
                    let mut child = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(inner_rect)
                            .layout(Layout::top_down(Align::LEFT)),
                    );
                    let mut iacts = Vec::new();
                    let active_sc_state =
                        self.inspector
                            .tabs
                            .get(self.inspector.active)
                            .and_then(|t| match &t.kind {
                                InspectorTabKind::PluginPanel(pid) => self.sidecar_host.state(pid),
                                _ => None,
                            });
                    render_inspector(
                        &mut child,
                        &mut self.inspector,
                        active_sc_state.as_ref(),
                        &mut self.icons,
                        &pal,
                        &mut iacts,
                    );
                    for a in iacts {
                        self.handle_inspector_action(&ctx, a);
                    }
                });
        }

        // Top Header Bar (fixed 38px, continuous 16px top-left join R-corner matching styles.rs `.workspace-shell`)
        let ws_r = (16.0 * self.sidebar_anim).round().clamp(0.0, 16.0);
        Panel::top("agy-header")
            .exact_size(38.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(pal.sidebar_bg))
            .show(ui, |ui| {
                let pr = ui.max_rect();
                if ws_r >= 1.0 {
                    // Rounded main workspace surface over `pal.sidebar_bg` spandrel
                    let ws_rect = Rect::from_min_max(
                        pr.left_top(),
                        egui::Pos2::new(pr.right(), pr.bottom() + ws_r),
                    );
                    ui.painter().rect_filled(
                        ws_rect,
                        CornerRadius {
                            nw: ws_r as u8,
                            ne: 0,
                            sw: 0,
                            se: 0,
                        },
                        pal.surface,
                    );
                    // Continuous 1px curved hairline from window bottom -> left edge -> 16px arc -> top edge
                    let st = Stroke::new(1.0, pal.sidebar_divider);
                    let cx = pr.left() + 0.5 + ws_r;
                    let cy = pr.top() + 0.5 + ws_r;
                    let steps = 16usize;
                    let mut pts = Vec::with_capacity(steps + 3);
                    pts.push(egui::Pos2::new(
                        pr.left() + 0.5,
                        ctx.content_rect().bottom(),
                    ));
                    for i in 0..=steps {
                        let ang = std::f32::consts::PI
                            + (std::f32::consts::FRAC_PI_2 * i as f32) / steps as f32;
                        pts.push(egui::Pos2::new(
                            cx + ws_r * ang.cos(),
                            cy + ws_r * ang.sin(),
                        ));
                    }
                    pts.push(egui::Pos2::new(pr.right(), pr.top() + 0.5));
                    ui.ctx()
                        .layer_painter(egui::LayerId::new(
                            Order::Middle,
                            Id::unique("agy-ws-join-border"),
                        ))
                        .add(egui::Shape::line(pts, st));
                } else {
                    ui.painter()
                        .rect_filled(pr, CornerRadius::ZERO, pal.surface);
                }
                let hdr_pad_l = 78.0 * (1.0 - self.sidebar_anim) + 14.0 * self.sidebar_anim;
                ui.horizontal_centered(|ui| {
                    ui.add_space(hdr_pad_l);
                    if !self.sidebar_open
                        && icon_button(
                            ui,
                            VecIcon::Sidebar,
                            24.0,
                            pal.text_muted,
                            pal.hover,
                            "显示侧边栏",
                        )
                        .clicked()
                    {
                        self.sidebar_open = true;
                    }
                    let title = match self.page {
                        Page::Chat => {
                            if self.snap.session_title.is_empty() {
                                "新聊天"
                            } else {
                                &self.snap.session_title
                            }
                        }
                        Page::Skills => "技能",
                        Page::Review => "代码审查",
                        Page::Plugins => "插件",
                        Page::Settings => "设置",
                    };
                    let tr_bg_idx = ui.painter().add(egui::Shape::Noop);
                    let tr = ui
                        .add(
                            egui::Button::new(
                                RichText::new(format!("{title} ⌄"))
                                    .size(13.2)
                                    .strong()
                                    .color(pal.text_emphasis),
                            )
                            .frame(false),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    let hdr_open = self
                        .active_popover
                        .as_ref()
                        .is_some_and(|(k, _)| *k == PopoverKind::HeaderMenu);
                    if hdr_open || tr.hovered() || tr.is_pointer_button_down_on() {
                        ui.painter().set(
                            tr_bg_idx,
                            egui::Shape::rect_filled(
                                tr.rect.expand2(Vec2::new(6.0, 2.0)),
                                CornerRadius::same(7),
                                if hdr_open || tr.is_pointer_button_down_on() {
                                    pal.active
                                } else {
                                    pal.hover
                                },
                            ),
                        );
                    }
                    if tr.clicked() {
                        self.toggle_popover(PopoverKind::HeaderMenu, tr.rect);
                    }
                    if self.page == Page::Chat && self.snap.external_busy {
                        ui.add_space(6.0);
                        let (pr, _) = ui.allocate_exact_size(Vec2::new(80.0, 20.0), Sense::hover());
                        ui.painter()
                            .rect_filled(pr, CornerRadius::same(10), pal.accent_soft);
                        paint_pixel_loader(
                            ui.painter(),
                            egui::Pos2::new(pr.left() + 11.5, pr.center().y),
                            10.0,
                            ui.ctx().input(|i| i.time),
                            pal.accent,
                        );
                        ui.painter().text(
                            egui::Pos2::new(pr.left() + 21.0, pr.center().y),
                            egui::Align2::LEFT_CENTER,
                            "实时同步中",
                            egui::FontId::proportional(10.6),
                            pal.accent,
                        );
                        ui.ctx().request_repaint_after(Duration::from_millis(90));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(10.0);
                        if icon_button(
                            ui,
                            VecIcon::PanelRight,
                            24.0,
                            if self.inspector_open {
                                pal.text_emphasis
                            } else {
                                pal.text_muted
                            },
                            pal.hover,
                            "右侧工作台",
                        )
                        .clicked()
                        {
                            self.inspector_open = !self.inspector_open;
                        }
                        let ov_open = self
                            .active_popover
                            .as_ref()
                            .is_some_and(|(k, _)| *k == PopoverKind::OverviewMenu);
                        let (ov_r, ov_resp) =
                            ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                        let ov_pressed = ov_resp.is_pointer_button_down_on();
                        if ov_resp.hovered() || ov_pressed {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if ov_open || ov_resp.hovered() || ov_pressed {
                            ui.painter().rect_filled(
                                ov_r,
                                CornerRadius::same(7),
                                if ov_open || ov_pressed {
                                    pal.active
                                } else {
                                    pal.hover
                                },
                            );
                        }
                        paint_icon(
                            ui.painter(),
                            Rect::from_center_size(ov_r.center(), Vec2::splat(13.5)),
                            VecIcon::OverviewList,
                            if ov_open {
                                pal.text_emphasis
                            } else {
                                pal.text_muted
                            },
                        );
                        if compact_tooltip(ov_resp, "概览").clicked() {
                            self.toggle_popover(PopoverKind::OverviewMenu, ov_r);
                        }
                        if icon_button(
                            ui,
                            VecIcon::Sliders,
                            24.0,
                            pal.text_muted,
                            pal.hover,
                            "设置",
                        )
                        .clicked()
                        {
                            self.page = Page::Settings;
                        }
                        if icon_button(
                            ui,
                            VecIcon::Share,
                            24.0,
                            pal.text_muted,
                            pal.hover,
                            "导出会话",
                        )
                        .clicked()
                        {
                            let (name, md) = self.hub.export_session_markdown();
                            ctx.copy_text(md);
                            self.set_toast(format!("已复制 Markdown（{name}）"));
                        }
                    });
                });
            });

        // Bottom Composer Dock (rock-solid pinned to bottom edge before CentralPanel!)
        if self.page == Page::Chat {
            Panel::bottom("agy-composer-dock")
                .resizable(false)
                .show_separator_line(false)
                .frame(egui::Frame::NONE.fill(pal.surface).inner_margin(Margin {
                    left: 0,
                    right: 0,
                    top: 6,
                    bottom: 16,
                }))
                .show(ui, |ui| {
                    let avail_w = ui.max_rect().width();
                    let comp_w = 740.0_f32.min((avail_w - 48.0).max(280.0));
                    let pad_x = ((avail_w - comp_w) * 0.5).max(16.0);
                    let show_outer_tray = self.snap.entries.is_empty();
                    ui.horizontal(|ui| {
                        ui.add_space(pad_x);
                        let outer_frame = if show_outer_tray {
                            egui::Frame::NONE
                                .fill(pal.composer_outer)
                                .stroke(Stroke::new(1.0, pal.composer_border))
                                .corner_radius(CornerRadius::same(22))
                                .inner_margin(Margin::same(4))
                        } else {
                            egui::Frame::NONE
                        };
                        let shell_resp = outer_frame.show(ui, |ui| {
                            // Explicitly switch to vertical layout (Frame inherits parent horizontal!).
                            ui.vertical(|ui| {
                                let card_w = if show_outer_tray {
                                    comp_w - 8.0
                                } else {
                                    comp_w
                                };
                                ui.set_width(card_w);
                                // Outer tray ONLY shown on empty/new session; hidden once conversation starts!
                                if show_outer_tray {
                                    ui.horizontal(|ui| {
                                        ui.add_space(10.0);
                                        ui.set_height(26.0);
                                        let home_s = home_dir().to_string_lossy().into_owned();
                                        let is_home = self.snap.cwd.is_empty()
                                            || self.snap.cwd.trim_end_matches('/')
                                                == home_s.trim_end_matches('/');
                                        let proj_lbl = if is_home {
                                            "无项目".to_owned()
                                        } else {
                                            Path::new(&self.snap.cwd)
                                                .file_name()
                                                .and_then(|n| n.to_str())
                                                .unwrap_or("无项目")
                                                .to_owned()
                                        };
                                        let proj_bg_idx = ui.painter().add(egui::Shape::Noop);
                                        let proj_r = ui
                                            .horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 4.0;
                                                ui.label(
                                                    RichText::new(proj_lbl)
                                                        .size(11.8)
                                                        .color(pal.text_muted),
                                                );
                                                let (dr, _) = ui.allocate_exact_size(
                                                    Vec2::splat(11.0),
                                                    Sense::hover(),
                                                );
                                                paint_icon(
                                                    ui.painter(),
                                                    dr,
                                                    VecIcon::ChevronDown,
                                                    pal.text_muted,
                                                );
                                            })
                                            .response
                                            .interact(Sense::click())
                                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                                        if proj_r.hovered() || proj_r.is_pointer_button_down_on() {
                                            ui.painter().set(
                                                proj_bg_idx,
                                                egui::Shape::rect_filled(
                                                    proj_r.rect.expand2(Vec2::new(6.0, 2.5)),
                                                    CornerRadius::same(6),
                                                    if proj_r.is_pointer_button_down_on() {
                                                        pal.active
                                                    } else {
                                                        pal.hover
                                                    },
                                                ),
                                            );
                                        }
                                        if proj_r.clicked() {
                                            self.toggle_popover(
                                                PopoverKind::ProjectPicker,
                                                proj_r.rect,
                                            );
                                        }
                                    });
                                    ui.add_space(2.0);
                                }

                                // Inner rounded composer card
                                egui::Frame::NONE
                                    .fill(pal.composer_bg)
                                    .stroke(Stroke::new(1.0, pal.border_strong))
                                    .corner_radius(CornerRadius::same(18))
                                    .inner_margin(Margin {
                                        left: 12,
                                        right: 12,
                                        top: 4,
                                        bottom: 10,
                                    })
                                    .show(ui, |ui| {
                                        ui.vertical(|ui| {
                                            let inner_w = card_w - 24.0;
                                            ui.set_width(inner_w);
                                            // Sleek top drag handle to stretch/shrink composer height
                                            let max_drag_h =
                                                (ctx.content_rect().height() * 0.52).clamp(200.0, 440.0);
                                            let (grip_r, grip_resp) = ui.allocate_exact_size(
                                                Vec2::new(inner_w, 10.0),
                                                Sense::click_and_drag(),
                                            );
                                            let grip_active =
                                                grip_resp.hovered() || grip_resp.dragged();
                                            if grip_active {
                                                ui.ctx().set_cursor_icon(
                                                    egui::CursorIcon::ResizeVertical,
                                                );
                                            }
                                            let pill_w = if grip_active { 42.0 } else { 32.0 };
                                            let pill_r = Rect::from_center_size(
                                                grip_r.center(),
                                                Vec2::new(pill_w, 3.0),
                                            );
                                            ui.painter().rect_filled(
                                                pill_r,
                                                CornerRadius::same(2),
                                                if grip_resp.dragged() {
                                                    pal.accent
                                                } else if grip_resp.hovered() {
                                                    pal.text_muted
                                                } else {
                                                    pal.border_strong
                                                },
                                            );
                                            if grip_resp.dragged() {
                                                let base_h = self.composer_user_h.unwrap_or_else(
                                                    || {
                                                        self.composer_last_scroll_rect
                                                            .height()
                                                            .clamp(34.0, 156.0)
                                                    },
                                                );
                                                let next_h = (base_h - grip_resp.drag_delta().y)
                                                    .clamp(36.0, max_drag_h);
                                                self.composer_user_h = Some(next_h);
                                            } else if grip_resp.double_clicked() {
                                                self.composer_user_h = None;
                                            }
                                            let _ = compact_tooltip(
                                                grip_resp,
                                                "拖动调整输入框高度（双击恢复自动）",
                                            );
                                            if !self.pending_images.is_empty() {
                                                let mut rm_idx: Option<usize> = None;
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.spacing_mut().item_spacing =
                                                        Vec2::new(8.0, 6.0);
                                                    for (idx, (_, tex, name)) in
                                                        self.pending_images.iter().enumerate()
                                                    {
                                                        let (tr, _) = ui.allocate_exact_size(
                                                            Vec2::splat(56.0),
                                                            Sense::hover(),
                                                        );
                                                        ui.painter().image(
                                                            tex.id(),
                                                            tr,
                                                            Rect::from_min_max(
                                                                egui::Pos2::ZERO,
                                                                egui::Pos2::new(1.0, 1.0),
                                                            ),
                                                            Color32::WHITE,
                                                        );
                                                        ui.painter().rect_stroke(
                                                            tr,
                                                            CornerRadius::same(8),
                                                            Stroke::new(1.0, pal.border),
                                                            egui::StrokeKind::Inside,
                                                        );
                                                        let xr = Rect::from_center_size(
                                                            egui::Pos2::new(
                                                                tr.right() - 6.0,
                                                                tr.top() + 6.0,
                                                            ),
                                                            Vec2::splat(16.0),
                                                        );
                                                        let xresp = ui.interact(
                                                            xr,
                                                            Id::unique(("rm-paste-img", idx, name)),
                                                            Sense::click(),
                                                        );
                                                        ui.painter().circle_filled(
                                                            xr.center(),
                                                            7.5,
                                                            if xresp.hovered() {
                                                                pal.del
                                                            } else {
                                                                Color32::from_rgba_unmultiplied(
                                                                    0, 0, 0, 190,
                                                                )
                                                            },
                                                        );
                                                        paint_icon(
                                                            ui.painter(),
                                                            xr.shrink(4.0),
                                                            VecIcon::XClose,
                                                            Color32::WHITE,
                                                        );
                                                        if compact_tooltip(xresp, "移除图片")
                                                            .clicked()
                                                        {
                                                            rm_idx = Some(idx);
                                                        }
                                                    }
                                                });
                                                if let Some(i) = rm_idx {
                                                    let _ = self.pending_images.remove(i);
                                                }
                                                ui.add_space(6.0);
                                            }
                                            let est_h = estimate_composer_height(
                                                &self.composer_draft,
                                                inner_w,
                                                self.snap.prefs.font_size as f32,
                                                156.0,
                                            );
                                            let (scroll_min_h, scroll_max_h) =
                                                match self.composer_user_h {
                                                    Some(user_h) => {
                                                        let h = user_h.clamp(36.0, max_drag_h);
                                                        (h, h)
                                                    }
                                                    None => (est_h, 156.0),
                                                };
                                            let scroll_out = ScrollArea::vertical()
                                                .id_salt("composer-input-scroll")
                                                .min_scrolled_height(scroll_min_h)
                                                .max_height(scroll_max_h)
                                                .auto_shrink([false, true])
                                                .show(ui, |ui| {
                                                    if self.composer_sel_dragging
                                                        && ui.input(|i| i.pointer.primary_down())
                                                        && self.composer_last_scroll_rect.height()
                                                            > 10.0
                                                        && let Some(pos) =
                                                            ui.input(|i| i.pointer.latest_pos())
                                                    {
                                                        let vr = self.composer_last_scroll_rect;
                                                        let edge = 18.0_f32;
                                                        if pos.y < vr.top() + edge {
                                                            let over = (vr.top() + edge - pos.y)
                                                                .clamp(4.0, 120.0);
                                                            ui.scroll_with_delta_animation(
                                                                Vec2::new(
                                                                    0.0,
                                                                    over * dt.max(0.016) * 14.0,
                                                                ),
                                                                egui::style::ScrollAnimation::none(
                                                                ),
                                                            );
                                                            ui.ctx().request_repaint();
                                                        } else if pos.y > vr.bottom() - edge {
                                                            let over = (pos.y - (vr.bottom() - edge))
                                                                .clamp(4.0, 120.0);
                                                            ui.scroll_with_delta_animation(
                                                                Vec2::new(
                                                                    0.0,
                                                                    -over * dt.max(0.016) * 14.0,
                                                                ),
                                                                egui::style::ScrollAnimation::none(
                                                                ),
                                                            );
                                                            ui.ctx().request_repaint();
                                                        }
                                                    }
                                                    ui.add_sized(
                                                        Vec2::new(
                                                            ui.available_width(),
                                                            scroll_min_h,
                                                        ),
                                                        egui::TextEdit::multiline(
                                                            &mut self.composer_draft,
                                                        )
                                                        .id_salt("composer-input")
                                                        .frame(egui::Frame::NONE)
                                                        .desired_rows(1)
                                                        .hint_text(if self.snap.external_busy {
                                                            "该会话正在其他端运行，实时同步中…"
                                                        } else {
                                                            "随时提问，@ 可提及，/ 可执行操作"
                                                        })
                                                        .desired_width(ui.available_width()),
                                                    )
                                                });
                                            let te = scroll_out.inner;
                                            self.composer_last_scroll_rect = scroll_out.inner_rect;
                                            if te.drag_started()
                                                || (ctx.input(|i| i.pointer.primary_pressed())
                                                    && ctx
                                                        .input(|i| i.pointer.latest_pos())
                                                        .is_some_and(|p| {
                                                            scroll_out.inner_rect.contains(p)
                                                        }))
                                            {
                                                self.composer_sel_dragging = true;
                                            }
                                            if !ctx.input(|i| i.pointer.primary_down()) {
                                                self.composer_sel_dragging = false;
                                            }
                                            if self.composer_focus_req {
                                                te.request_focus();
                                                self.composer_focus_req = false;
                                            }
                                            let need_cmd_enter =
                                                self.codex_settings.prefs.send_key_mode
                                                    == "按 ⌘Enter";
                                            let send_enter = te.has_focus()
                                                && ui.input(|i| {
                                                    i.key_pressed(egui::Key::Enter)
                                                        && !i.modifiers.shift
                                                        && (!need_cmd_enter || i.modifiers.command)
                                                });
                                            if send_enter && !self.composer_draft.starts_with('/') {
                                                let txt = std::mem::take(&mut self.composer_draft);
                                                self.send_prompt(txt);
                                            }
                                            ui.add_space(10.0);
                                            // Bottom control bar
                                            ui.horizontal(|ui| {
                                                ui.set_height(28.0);
                                                let plus_r = icon_button(
                                                    ui,
                                                    VecIcon::Plus,
                                                    26.0,
                                                    pal.text_secondary,
                                                    pal.hover,
                                                    "添加上下文",
                                                );
                                                if plus_r.clicked() {
                                                    self.toggle_popover(
                                                        PopoverKind::PlusMenu,
                                                        plus_r.rect,
                                                    );
                                                }
                                                ui.add_space(4.0);
                                                let mode_lbl =
                                                    mode_label_zh(&self.snap.current_mode_id);
                                                let is_fast =
                                                    self.snap.current_mode_id == "unrestricted";
                                                let mode_fg = if is_fast {
                                                    mode_accent_color(&pal)
                                                } else {
                                                    pal.text_secondary
                                                };
                                                let mode_bg_idx =
                                                    ui.painter().add(egui::Shape::Noop);
                                                let mode_r = ui
                                                    .horizontal(|ui| {
                                                        ui.spacing_mut().item_spacing.x = 4.0;
                                                        let (mir, _) = ui.allocate_exact_size(
                                                            Vec2::splat(13.0),
                                                            Sense::hover(),
                                                        );
                                                        paint_icon(
                                                            ui.painter(),
                                                            mir,
                                                            mode_icon(&self.snap.current_mode_id),
                                                            mode_fg,
                                                        );
                                                        if card_w >= 350.0 {
                                                            ui.label(
                                                                RichText::new(mode_lbl)
                                                                    .size(12.2)
                                                                    .color(mode_fg),
                                                            );
                                                        }
                                                        let (dr, _) = ui.allocate_exact_size(
                                                            Vec2::splat(11.0),
                                                            Sense::hover(),
                                                        );
                                                        paint_icon(
                                                            ui.painter(),
                                                            dr,
                                                            VecIcon::ChevronDown,
                                                            if is_fast {
                                                                mode_fg
                                                            } else {
                                                                pal.text_muted
                                                            },
                                                        );
                                                    })
                                                    .response
                                                    .interact(Sense::click())
                                                    .on_hover_cursor(
                                                        egui::CursorIcon::PointingHand,
                                                    );
                                                let mode_open = self.active_popover.as_ref().is_some_and(
                                                    |(k, _)| *k == PopoverKind::ModeMenu,
                                                );
                                                if mode_open
                                                    || mode_r.hovered()
                                                    || mode_r.is_pointer_button_down_on()
                                                {
                                                    ui.painter().set(
                                                        mode_bg_idx,
                                                        egui::Shape::rect_filled(
                                                            mode_r
                                                                .rect
                                                                .expand2(Vec2::new(6.0, 3.5)),
                                                            CornerRadius::same(7),
                                                            if mode_open
                                                                || mode_r
                                                                    .is_pointer_button_down_on()
                                                            {
                                                                pal.active
                                                            } else {
                                                                pal.hover
                                                            },
                                                        ),
                                                    );
                                                }
                                                if mode_r.clicked() {
                                                    self.toggle_popover(
                                                        PopoverKind::ModeMenu,
                                                        mode_r.rect,
                                                    );
                                                }

                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        ui.spacing_mut().item_spacing.x = 8.0;
                                                        let busy = self.snap.busy;
                                                        let has_text =
                                                            !self.composer_draft.trim().is_empty()
                                                                || !self.pending_images.is_empty();
                                                        let (sr, sresp) = ui.allocate_exact_size(
                                                            Vec2::splat(28.0),
                                                            Sense::click(),
                                                        );
                                                        let s_pressed =
                                                            sresp.is_pointer_button_down_on();
                                                        if sresp.hovered() || s_pressed {
                                                            ui.ctx().set_cursor_icon(
                                                                egui::CursorIcon::PointingHand,
                                                            );
                                                        }
                                                        let sbg_base = if busy {
                                                            pal.send_stop
                                                        } else if has_text {
                                                            pal.send_ready
                                                        } else {
                                                            pal.send_idle
                                                        };
                                                        let sbg = if s_pressed {
                                                            shade_rgb(sbg_base, 0.24, false)
                                                        } else if sresp.hovered() {
                                                            shade_rgb(sbg_base, 0.12, false)
                                                        } else {
                                                            sbg_base
                                                        };
                                                        let sfg = if busy {
                                                            pal.send_stop_fg
                                                        } else {
                                                            Color32::WHITE
                                                        };
                                                        ui.painter().circle_filled(
                                                            sr.center(),
                                                            if s_pressed { 13.2 } else { 14.0 },
                                                            sbg,
                                                        );
                                                        let ir = Rect::from_center_size(
                                                            sr.center(),
                                                            Vec2::splat(13.0),
                                                        );
                                                        paint_icon(
                                                            ui.painter(),
                                                            ir,
                                                            if busy {
                                                                VecIcon::Stop
                                                            } else {
                                                                VecIcon::ArrowUp
                                                            },
                                                            sfg,
                                                        );
                                                        if sresp.clicked() {
                                                            if busy {
                                                                let _ = self.hub.cancel_turn();
                                                            } else {
                                                                let txt = std::mem::take(
                                                                    &mut self.composer_draft,
                                                                );
                                                                self.send_prompt(txt);
                                                            }
                                                        }

                                                        // Context ring button (controlled live by Settings -> 常规 -> 显示上下文使用情况)
                                                        if self.codex_settings.prefs.show_context_usage {
                                                        let (cr, cresp) = ui.allocate_exact_size(
                                                            Vec2::splat(24.0),
                                                            Sense::click(),
                                                        );
                                                        let c_open = self
                                                            .active_popover
                                                            .as_ref()
                                                            .is_some_and(|(k, _)| {
                                                                *k == PopoverKind::ContextWindow
                                                            });
                                                        let c_pressed =
                                                            cresp.is_pointer_button_down_on();
                                                        if cresp.hovered() || c_pressed {
                                                            ui.ctx().set_cursor_icon(
                                                                egui::CursorIcon::PointingHand,
                                                            );
                                                        }
                                                        if c_open || cresp.hovered() || c_pressed {
                                                            ui.painter().rect_filled(
                                                                cr,
                                                                CornerRadius::same(7),
                                                                if c_open || c_pressed {
                                                                    pal.active
                                                                } else {
                                                                    pal.hover
                                                                },
                                                            );
                                                        }
                                                        let ratio = if self.snap.context_size > 0 {
                                                            (self.snap.context_used as f32
                                                                / self.snap.context_size as f32)
                                                                .clamp(0.0, 1.0)
                                                        } else {
                                                            0.0
                                                        };
                                                        let rcol = if ratio > 0.85 {
                                                            pal.del
                                                        } else if ratio > 0.65 {
                                                            pal.warn
                                                        } else {
                                                            pal.text_secondary
                                                        };
                                                        paint_ring(
                                                            ui.painter(),
                                                            cr.center(),
                                                            6.2,
                                                            1.7,
                                                            ratio,
                                                            pal.border_strong,
                                                            rcol,
                                                        );
                                                        if compact_tooltip(
                                                            cresp,
                                                            "上下文窗口与用量",
                                                        )
                                                        .clicked()
                                                        {
                                                            self.toggle_popover(
                                                                PopoverKind::ContextWindow,
                                                                cr,
                                                            );
                                                        }
                                                        }

                                                        // Official-icon Model Picker trigger (claw-code has no switchable sub-agent process picker)
                                                        let mopt =
                                                            self.snap.config_options.iter().find(
                                                                |c| {
                                                                    c.id == "model"
                                                                        || c.category == "model"
                                                                },
                                                            );
                                                        let eopt = self
                                                            .snap
                                                            .config_options
                                                            .iter()
                                                            .find(|c| {
                                                                c.id == "thought_level"
                                                                    || c.category == "thought_level"
                                                            });
                                                        let mname = mopt
                                                            .and_then(|m| {
                                                                m.options
                                                                    .iter()
                                                                    .find(|o| {
                                                                        o.value == m.current_value
                                                                    })
                                                                    .map(|o| {
                                                                        if o.name.is_empty() {
                                                                            o.value.as_str()
                                                                        } else {
                                                                            o.name.as_str()
                                                                        }
                                                                    })
                                                            })
                                                            .unwrap_or("选择模型");
                                                        let elbl = eopt
                                                            .map(|e| {
                                                                effort_label_zh(&e.current_value)
                                                            })
                                                            .unwrap_or("");
                                                        let mr_bg_idx =
                                                            ui.painter().add(egui::Shape::Noop);
                                                        let mr = ui
                                                            .horizontal(|ui| {
                                                                ui.spacing_mut().item_spacing.x =
                                                                    5.0;
                                                                let (dr, _) = ui
                                                                    .allocate_exact_size(
                                                                        Vec2::splat(11.0),
                                                                        Sense::hover(),
                                                                    );
                                                                paint_icon(
                                                                    ui.painter(),
                                                                    dr,
                                                                    VecIcon::ChevronDown,
                                                                    pal.text_muted,
                                                                );
                                                                let show_effort = !elbl.is_empty()
                                                                    && card_w >= 430.0;
                                                                if show_effort {
                                                                    ui.label(
                                                                        RichText::new(elbl)
                                                                            .size(12.0)
                                                                            .color(
                                                                                if elbl == "极高"
                                                                                {
                                                                                    pal.purple
                                                                                } else {
                                                                                    pal.text_muted
                                                                                },
                                                                            ),
                                                                    );
                                                                }
                                                                let reserved = if show_effort {
                                                                    265.0
                                                                } else if card_w >= 350.0 {
                                                                    225.0
                                                                } else {
                                                                    185.0
                                                                };
                                                                let max_m_w = (card_w - reserved)
                                                                    .clamp(48.0, 180.0);
                                                                ui.scope(|ui| {
                                                                    ui.set_max_width(max_m_w);
                                                                    ui.add(
                                                                        egui::Label::new(
                                                                            RichText::new(mname)
                                                                                .size(12.2)
                                                                                .color(pal.text),
                                                                        )
                                                                        .truncate(),
                                                                    );
                                                                });
                                                                if let Some(b) = model_brand(mname)
                                                                {
                                                                    self.icons.draw_brand(
                                                                        ui, b, 14.5, dark,
                                                                    );
                                                                }
                                                            })
                                                            .response
                                                            .interact(Sense::click())
                                                            .on_hover_cursor(
                                                                egui::CursorIcon::PointingHand,
                                                            );
                                                        let mr_open = self
                                                            .active_popover
                                                            .as_ref()
                                                            .is_some_and(|(k, _)| {
                                                                *k == PopoverKind::ModelPicker
                                                            });
                                                        if mr_open
                                                            || mr.hovered()
                                                            || mr.is_pointer_button_down_on()
                                                        {
                                                            ui.painter().set(
                                                                mr_bg_idx,
                                                                egui::Shape::rect_filled(
                                                                    mr.rect.expand2(Vec2::new(
                                                                        6.0, 3.5,
                                                                    )),
                                                                    CornerRadius::same(7),
                                                                    if mr_open
                                                                        || mr
                                                                            .is_pointer_button_down_on()
                                                                    {
                                                                        pal.active
                                                                    } else {
                                                                        pal.hover
                                                                    },
                                                                ),
                                                            );
                                                        }
                                                        if mr.clicked() {
                                                            self.toggle_popover(
                                                                PopoverKind::ModelPicker,
                                                                mr.rect,
                                                            );
                                                        }
                                                    },
                                                );
                                            });
                                        });
                                    });
                            });
                        });
                        self.composer_rect = shell_resp.response.rect;
                    });
                });
        }

        let settled_center_w = (win_w
            - if self.sidebar_open { 244.0 } else { 0.0 }
            - if self.inspector_open {
                insp_w_target
            } else {
                0.0
            })
        .max(320.0);
        let settled_col_w = 740.0_f32.min((settled_center_w - 48.0).max(280.0));
        let h_key = (
            self.snap.session_id.clone(),
            settled_col_w.round() as i32,
            (self.snap.prefs.font_size as f32).to_bits(),
        );
        if self.block_heights_key != h_key {
            self.block_heights.clear();
            self.block_heights_key = h_key;
        }

        // Clipped Central Panel strictly filling the remaining rect between Header & Composer
        let mut page_actions = Vec::new();
        CentralPanel::default()
            .frame(egui::Frame::NONE.fill(pal.surface))
            .show(ui, |ui| match self.page {
                Page::Chat => {
                    render_chat_area(
                        ui,
                        &self.snap,
                        &mut self.icons,
                        &pal,
                        self.snap.prefs.font_size as f32,
                        ChatViewState {
                            expanded_thoughts: &mut self.expanded_thoughts,
                            expanded_steps: &mut self.expanded_steps,
                            expanded_tools: &mut self.expanded_tools,
                            expanded_diff_cards: &mut self.expanded_diff_cards,
                            expanded_hooks: &mut self.expanded_hooks,
                            hook_events: &self.hook_events,
                            settled_center_w,
                            block_heights: &mut self.block_heights,
                        },
                        &mut page_actions,
                    );
                }
                Page::Skills => render_skills_page(
                    ui,
                    &self.skills_items,
                    &mut self.skills_search,
                    &mut self.skills_selected,
                    &pal,
                    &mut page_actions,
                ),
                Page::Review => {
                    let mut pr_acts = Vec::new();
                    render_pr_review_page(
                        ui,
                        &mut self.pr_review,
                        self.review_report.as_ref(),
                        &mut self.icons,
                        &pal,
                        self.snap.prefs.font_size as f32,
                        &mut page_actions,
                        &mut pr_acts,
                    );
                    for pa in pr_acts {
                        match pa {
                            PrAction::Refresh => {
                                let tx = self.bg_tx.clone();
                                let repaint = ctx.clone();
                                let sf = self.pr_review.state_filter.clone();
                                let _ = thread::spawn(move || {
                                    let _ = tx.send(BgMsg::PrList(fetch_my_pull_requests(&sf)));
                                    repaint.request_repaint();
                                });
                            }
                            PrAction::LookupPr { repo, number } => {
                                let tx = self.bg_tx.clone();
                                let repaint = ctx.clone();
                                let _ = thread::spawn(move || {
                                    let _ = tx.send(BgMsg::PrSingle(
                                        fetch_single_pull_request(&repo, number).map(Box::new),
                                    ));
                                    repaint.request_repaint();
                                });
                            }
                            PrAction::LoadDiff { repo, number } => {
                                let tx = self.bg_tx.clone();
                                let repaint = ctx.clone();
                                let key = format!("{repo}#{number}");
                                let _ = thread::spawn(move || {
                                    let _ =
                                        tx.send(BgMsg::PrDiff(key, fetch_pr_diff(&repo, number)));
                                    repaint.request_repaint();
                                });
                            }
                            PrAction::FetchAvatar { login, url } => {
                                let tx = self.bg_tx.clone();
                                let repaint = ctx.clone();
                                let _ = thread::spawn(move || {
                                    if let Some(p) = fetch_avatar_to_cache(&login, &url) {
                                        let _ = tx.send(BgMsg::PrAvatar(login, p));
                                        repaint.request_repaint();
                                    }
                                });
                            }
                            PrAction::FetchRepoMeta { repo } => {
                                let tx = self.bg_tx.clone();
                                let repaint = ctx.clone();
                                let _ = thread::spawn(move || {
                                    let _ = tx.send(BgMsg::PrRepoMeta(
                                        repo.clone(),
                                        fetch_repo_meta(&repo),
                                    ));
                                    repaint.request_repaint();
                                });
                            }
                            PrAction::MutateState {
                                repo,
                                number,
                                target,
                            } => {
                                let tx = self.bg_tx.clone();
                                let repaint = ctx.clone();
                                let key = format!("{repo}#{number}");
                                let _ = thread::spawn(move || {
                                    let _ = tx.send(BgMsg::PrMutated(
                                        key,
                                        mutate_pr_state(&repo, number, target),
                                    ));
                                    repaint.request_repaint();
                                });
                            }
                            PrAction::ToggleLabel {
                                repo,
                                number,
                                label,
                                add,
                            } => {
                                let tx = self.bg_tx.clone();
                                let repaint = ctx.clone();
                                let key = format!("{repo}#{number}");
                                let _ = thread::spawn(move || {
                                    let _ = tx.send(BgMsg::PrMutated(
                                        key,
                                        mutate_pr_label(&repo, number, &label, add),
                                    ));
                                    repaint.request_repaint();
                                });
                            }
                            PrAction::AddReviewer {
                                repo,
                                number,
                                reviewer,
                            } => {
                                let tx = self.bg_tx.clone();
                                let repaint = ctx.clone();
                                let key = format!("{repo}#{number}");
                                let _ = thread::spawn(move || {
                                    let _ = tx.send(BgMsg::PrMutated(
                                        key,
                                        mutate_pr_reviewer(&repo, number, &reviewer),
                                    ));
                                    repaint.request_repaint();
                                });
                            }
                            PrAction::CopyText(text) => {
                                ctx.copy_text(text);
                            }
                            PrAction::OpenUrl(url) => {
                                let _ = Command::new("/usr/bin/open").arg(url).spawn();
                            }
                            PrAction::AskAi(prompt) => {
                                self.start_new_session();
                                self.composer_draft = prompt;
                                self.composer_focus_req = true;
                            }
                        }
                    }
                }
                Page::Plugins => {
                    if let Some(pid) = self.selected_plugin.as_deref()
                        && self
                            .plugin_detail_cache
                            .as_ref()
                            .is_none_or(|m| m.plugin_name != pid)
                    {
                        let ip = self
                            .installed_plugins
                            .iter()
                            .find(|p| p.name == pid)
                            .map(|p| p.path.as_str());
                        let mkt = self
                            .market_plugins
                            .iter()
                            .find(|m| m.name == pid)
                            .map(|m| m.marketplace.as_str());
                        self.plugin_detail_cache = Some(load_plugin_detail_meta(pid, ip, mkt));
                        self.plugin_detail_tab = PluginDetailTab::Overview;
                        self.plugin_detail_cmds_open = true;
                    }
                    render_plugins_page(
                        ui,
                        &self.installed_plugins,
                        &self.market_plugins,
                        &self.market_categories,
                        &self.cached_plugin_logos,
                        &mut self.plugins_market_tab,
                        &mut self.plugins_filter_open,
                        &mut self.plugins_category,
                        &mut self.plugins_search,
                        &mut self.selected_plugin,
                        &mut self.plugin_detail_tab,
                        &mut self.plugin_detail_cmds_open,
                        self.plugin_detail_cache.as_ref(),
                        &mut self.icons,
                        &pal,
                        &mut page_actions,
                    );
                }
                Page::Settings => {}
            });
        for a in page_actions {
            self.handle_page_action(&ctx, a);
        }

        // Inline Slash Command popover when composer starts with `/`
        let slash_mode = self.page == Page::Chat
            && self.composer_draft.starts_with('/')
            && !self.composer_draft.contains('\n')
            && !self.composer_draft.contains(' ');
        let mut pop_actions = Vec::new();
        if slash_mode {
            let filter = self.composer_draft.trim_start_matches('/').to_owned();
            pop_actions = show_popover(
                &ctx,
                PopoverCtx {
                    kind: &PopoverKind::SlashMenu,
                    anchor: self.composer_rect,
                    composer_rect: self.composer_rect,
                    snap: &self.snap,
                    icons: &mut self.icons,
                    pal: &pal,
                    skill_icons: &self.skill_icons,
                    mcp_icons: &self.mcp_icons,
                    effort_drag: &mut self.effort_drag,
                    model_picker_list: &mut self.model_picker_list,
                    proj_search: &mut self.proj_search,
                    host_show_ssh: self.host_show_ssh,
                    ssh_hosts: &self.ssh_hosts,
                    slash_filter: &filter,
                    slash_idx: &mut self.slash_idx,
                    just_opened: false,
                    bg_tasks: &self.inspector.bg_tasks,
                    hook_events: &self.hook_events,
                    recent_toasts: &self.recent_toasts,
                    plugin_panels: &self.inspector.plugin_panels,
                    overview_sub_open: &mut self.overview_sub_open,
                    overview_more_open: &mut self.overview_more_open,
                    agent_sub_open: &mut self.agent_sub_open,
                },
            );
        } else if let Some((kind, anchor)) = self.active_popover.clone() {
            pop_actions = show_popover(
                &ctx,
                PopoverCtx {
                    kind: &kind,
                    anchor,
                    composer_rect: self.composer_rect,
                    snap: &self.snap,
                    icons: &mut self.icons,
                    pal: &pal,
                    skill_icons: &self.skill_icons,
                    mcp_icons: &self.mcp_icons,
                    effort_drag: &mut self.effort_drag,
                    model_picker_list: &mut self.model_picker_list,
                    proj_search: &mut self.proj_search,
                    host_show_ssh: self.host_show_ssh,
                    ssh_hosts: &self.ssh_hosts,
                    slash_filter: "",
                    slash_idx: &mut self.slash_idx,
                    just_opened: self.current_frame == self.popover_opened_frame,
                    bg_tasks: &self.inspector.bg_tasks,
                    hook_events: &self.hook_events,
                    recent_toasts: &self.recent_toasts,
                    plugin_panels: &self.inspector.plugin_panels,
                    overview_sub_open: &mut self.overview_sub_open,
                    overview_more_open: &mut self.overview_more_open,
                    agent_sub_open: &mut self.agent_sub_open,
                },
            );
        }
        for a in pop_actions {
            self.handle_popover_action(&ctx, a);
        }
        self.sync_nav_history();

        // Delete confirmation dialog
        if let Some(sid) = self.confirm_delete.clone() {
            egui::Window::new("删除历史会话？")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(&ctx, |ui| {
                    ui.label("将永久删除此会话，此操作不可撤销。");
                    ui.horizontal(|ui| {
                        if ui.button("取消").clicked() {
                            self.confirm_delete = None;
                        }
                        if ui.button(RichText::new("删除").color(pal.del)).clicked() {
                            self.hub.delete_session(&sid);
                            self.confirm_delete = None;
                            self.set_toast("已删除会话");
                        }
                    });
                });
        }

        // Permission approval modal (when not in unrestricted mode)
        if let Some(req) = self.snap.active_permission.clone() {
            egui::Window::new(format!("权限请求：{}", req.title))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(&ctx, |ui| {
                    if !req.summary.is_empty() {
                        ui.label(RichText::new(&req.summary).monospace().size(11.4));
                    }
                    ui.horizontal(|ui| {
                        for opt in &req.options {
                            if ui.button(&opt.name).clicked() {
                                let _ = self.hub.answer_permission(Some(&opt.option_id));
                            }
                        }
                        if ui.button("拒绝").clicked() {
                            let _ = self.hub.answer_permission(None);
                        }
                    });
                });
        }

        // ⌘K Command Palette
        if self.palette_open {
            Area::new(Id::unique("cmd-palette"))
                .order(Order::Foreground)
                .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, 96.0))
                .show(&ctx, |ui| {
                    egui::Frame::NONE
                        .fill(pal.menu_bg)
                        .stroke(Stroke::new(1.0, pal.menu_border))
                        .corner_radius(CornerRadius::same(14))
                        .inner_margin(Margin::same(10))
                        .shadow(Shadow {
                            offset: [0, 12],
                            blur: 32,
                            spread: 0,
                            color: pal.shadow_color,
                        })
                        .show(ui, |ui| {
                            ui.set_width(420.0);
                            let te = ui.add(
                                egui::TextEdit::singleline(&mut self.palette_query)
                                    .hint_text("搜索命令或会话…")
                                    .desired_width(420.0),
                            );
                            te.request_focus();
                            ui.separator();
                            let q = self.palette_query.trim().to_ascii_lowercase();
                            for (lbl, page) in [
                                ("打开 技能", Page::Skills),
                                ("打开 代码审查", Page::Review),
                                ("打开 插件", Page::Plugins),
                                ("打开 设置", Page::Settings),
                            ] {
                                if (q.is_empty() || lbl.to_ascii_lowercase().contains(&q))
                                    && ui.selectable_label(false, lbl).clicked()
                                {
                                    self.page = page;
                                    self.palette_open = false;
                                }
                            }
                            let mut palette_open_sid: Option<String> = None;
                            for s in self
                                .snap
                                .pinned_sessions
                                .iter()
                                .chain(self.snap.recent_sessions.iter())
                                .take(10)
                            {
                                if (q.is_empty() || s.title.to_ascii_lowercase().contains(&q))
                                    && ui.selectable_label(false, &s.title).clicked()
                                {
                                    palette_open_sid = Some(s.session_id.clone());
                                    self.palette_open = false;
                                }
                            }
                            if let Some(sid) = palette_open_sid {
                                self.switch_to_session(&sid);
                            }
                        });
                });
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.palette_open = false;
            }
        }

        // Toast bar
        if let Some((msg, until)) = self.toast.clone() {
            if Instant::now() < until {
                Area::new(Id::unique("agy-toast"))
                    .order(Order::Tooltip)
                    .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -18.0))
                    .show(&ctx, |ui| {
                        egui::Frame::NONE
                            .fill(pal.surface_tertiary)
                            .stroke(Stroke::new(1.0, pal.border_strong))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(12, 6))
                            .show(ui, |ui| {
                                ui.label(RichText::new(msg).size(12.2).color(pal.text_emphasis));
                            });
                    });
                ctx.request_repaint_after(Duration::from_millis(250));
            } else {
                self.toast = None;
            }
        }

        // Sync native macOS WKWebView subviews hosting the exact original official plugin UIs.
        let open_plugin_ids: BTreeSet<String> = self
            .inspector
            .tabs
            .iter()
            .filter_map(|t| match &t.kind {
                InspectorTabKind::PluginPanel(pid) => Some(pid.clone()),
                _ => None,
            })
            .collect();
        let closed_pids: Vec<String> = self
            .webviews
            .keys()
            .filter(|k| !open_plugin_ids.contains(*k))
            .cloned()
            .collect();
        for pid in closed_pids {
            self.webviews.remove(&pid);
            self.loaded_urls.remove(&pid);
            self.sidecar_host.stop_plugin(&pid);
        }

        let modal_open = self.palette_open
            || self.confirm_delete.is_some()
            || self.snap.active_permission.is_some();
        let active_target = if self.inspector_open && self.inspector_anim > 0.96 && !modal_open {
            self.inspector
                .active_sidecar_rect
                .clone()
                .and_then(|(pid, rect)| {
                    if let Some(SidecarState::Ready { url }) = self.sidecar_host.state(&pid) {
                        Some((pid, rect, url))
                    } else {
                        None
                    }
                })
        } else {
            None
        };

        if let Some((active_pid, rect, url)) = active_target {
            if !self.webviews.contains_key(&active_pid)
                && let Ok(wv) = agy_wkview::SidecarWebView::new(&self.embedded_views)
            {
                self.webviews.insert(active_pid.clone(), wv);
            }
            for (pid, wv) in &self.webviews {
                if *pid == active_pid {
                    if self.loaded_urls.get(pid) != Some(&url) {
                        wv.load_url(&url);
                        self.loaded_urls.insert(pid.clone(), url.clone());
                    }
                    wv.set_frame(
                        f64::from(rect.left()),
                        f64::from(rect.top()),
                        f64::from(rect.width()),
                        f64::from(rect.height()),
                    );
                    wv.set_hidden(false);
                } else {
                    wv.set_hidden(true);
                }
            }
        } else {
            for wv in self.webviews.values() {
                wv.set_hidden(true);
            }
        }

        // Route all `ctx.copy_text(...)` / `TextEdit` `Cmd+C`/`Cmd+X` outputs directly
        // to macOS `pbcopy`, removing them from `platform_output.commands` so
        // `egui-winit`'s internal fallback never double-pastes alongside our `Cmd+V` monitor.
        let copied = ctx.output_mut(|o| drain_copy_text_commands(&mut o.commands));
        if let Some(last) = copied.last() {
            write_system_clipboard(last);
        }
    }
}

fn drain_copy_text_commands(commands: &mut Vec<egui::OutputCommand>) -> Vec<String> {
    let mut copied = Vec::new();
    let mut kept = Vec::with_capacity(commands.len());
    for cmd in commands.drain(..) {
        match cmd {
            egui::OutputCommand::CopyText(text) => copied.push(text),
            other => kept.push(other),
        }
    }
    *commands = kept;
    copied
}

fn estimate_composer_height(text: &str, width: f32, font_size: f32, max_h: f32) -> f32 {
    let line_h = (font_size * 1.45).clamp(18.0, 26.0);
    if text.is_empty() {
        return line_h.max(22.0);
    }
    let char_w = (font_size * 0.62).max(7.0);
    let cols = ((width - 8.0) / char_w).max(16.0);
    let mut rows = 0usize;
    for line in text.split('\n') {
        let weighted: f32 = line
            .chars()
            .map(|c| if c.is_ascii() { 0.85 } else { 1.65 })
            .sum();
        rows += ((weighted / cols).ceil() as usize).max(1);
    }
    (rows as f32 * line_h + 6.0).clamp(22.0, max_h)
}

fn write_system_clipboard(text: &str) {
    #[cfg(target_os = "macos")]
    {
        agy_wkview::clipboard_set_text(text);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let Ok(mut child) = Command::new("/usr/bin/pbcopy")
            .env("LANG", "en_US.UTF-8")
            .env("LC_ALL", "en_US.UTF-8")
            .stdin(Stdio::piped())
            .spawn()
        else {
            return;
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        let _ = child.wait();
    }
}

fn read_system_clipboard() -> Option<String> {
    #[cfg(target_os = "macos")]
    if let Some(s) = agy_wkview::clipboard_get_text() {
        return Some(s);
    }
    let out = Command::new("/usr/bin/pbpaste")
        .env("LANG", "en_US.UTF-8")
        .env("LC_ALL", "en_US.UTF-8")
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let raw = String::from_utf8(out.stdout).ok()?;
    Some(raw.replace("\r\n", "\n"))
}

fn read_ssh_hosts() -> Vec<String> {
    let mut hosts = Vec::new();
    if let Ok(raw) = std::fs::read_to_string(home_dir().join(".ssh/config")) {
        for line in raw.lines() {
            let t = line.trim();
            if let Some(rest) = t.strip_prefix("Host ").or_else(|| t.strip_prefix("host ")) {
                for h in rest.split_whitespace() {
                    if !h.contains('*') && !h.contains('?') && !h.starts_with('!') {
                        hosts.push(h.to_owned());
                    }
                }
            }
        }
    }
    hosts
}

fn load_market_meta_and_cached_logos() -> (BTreeMap<String, String>, BTreeMap<String, String>) {
    // Claw Code has no Antigravity marketplace cache.
    (BTreeMap::new(), BTreeMap::new())
}

/// Converts a native `egui::Event::PasteImage` (`egui-winit` macOS clipboard image)
/// directly to an `ImageAttachment` PNG + thumbnail with zero subprocess overhead.
fn color_image_to_png_attachment(
    ci: &egui::ColorImage,
) -> Result<(ImageAttachment, egui::ColorImage, String), String> {
    let w = u32::try_from(ci.resolution()[0]).map_err(|_| "图片宽度超限".to_owned())?;
    let h = u32::try_from(ci.resolution()[1]).map_err(|_| "图片高度超限".to_owned())?;
    let rgba: Vec<u8> = ci
        .pixels()
        .iter()
        .flat_map(|p| [p.r(), p.g(), p.b(), p.a()])
        .collect();
    let img_buf = image::RgbaImage::from_raw(w, h, rgba)
        .ok_or_else(|| "剪贴板图片缓冲长度异常".to_owned())?;
    let dyn_img = image::DynamicImage::ImageRgba8(img_buf);
    let mut png_bytes = std::io::Cursor::new(Vec::new());
    dyn_img
        .write_to(&mut png_bytes, image::ImageFormat::Png)
        .map_err(|e| format!("PNG 编码失败：{e}"))?;
    let png_bytes = png_bytes.into_inner();
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let name = format!("paste-{ts}.png");
    let thumb = dyn_img.thumbnail(160, 160).to_rgba8();
    let thumb_ci = egui::ColorImage::from_rgba_unmultiplied(
        [thumb.width() as usize, thumb.height() as usize],
        thumb.as_raw(),
    );
    use base64::Engine as _;
    let data_base64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
    Ok((
        ImageAttachment {
            name: name.clone(),
            mime_type: "image/png".to_owned(),
            data_base64,
        },
        thumb_ci,
        name,
    ))
}

/// Fallback clipboard image reader via `osascript` for `⌘⇧V` when a source app places
/// both filename text and image data on the macOS pasteboard.
#[expect(dead_code, reason = "image attachments unsupported by claw-code API")]
fn read_clipboard_image_png() -> Option<Result<(ImageAttachment, egui::ColorImage, String), String>>
{
    let info = Command::new("/usr/bin/osascript")
        .args(["-e", "clipboard info"])
        .output()
        .ok()?;
    if !info.status.success() {
        return None;
    }
    let flavors = String::from_utf8_lossy(&info.stdout);
    let (apple_type, ext) = if flavors.contains("PNGf") {
        ("«class PNGf»", "png")
    } else if flavors.contains("TIFF") {
        ("TIFF picture", "tiff")
    } else if flavors.contains("JPEG") {
        ("JPEG picture", "jpg")
    } else if flavors.contains("GIFf") {
        ("GIF picture", "gif")
    } else {
        return None;
    };

    let dir = home_dir().join("Library/Application Support/AgyLite/pasted_images");
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return Some(Err(format!("创建缓存目录失败：{e}")));
    }
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let name = format!("paste-{ts}.png");
    let raw_path = dir.join(format!("paste-{ts}.{ext}"));
    let script = format!(
        "on run argv\n\
         set outFile to POSIX file (item 1 of argv)\n\
         set imgData to the clipboard as {apple_type}\n\
         set fh to open for access outFile with write permission\n\
         set eof fh to 0\n\
         write imgData to fh\n\
         close access fh\n\
         end run"
    );
    let write_out = match Command::new("/usr/bin/osascript")
        .args(["-e", &script, &raw_path.to_string_lossy()])
        .output()
    {
        Ok(o) => o,
        Err(e) => return Some(Err(format!("读取剪贴板失败：{e}"))),
    };
    if !write_out.status.success() {
        let _ = std::fs::remove_file(&raw_path);
        return Some(Err(String::from_utf8_lossy(&write_out.stderr)
            .trim()
            .to_owned()));
    }
    let raw_bytes = match std::fs::read(&raw_path) {
        Ok(b) => b,
        Err(e) => return Some(Err(format!("读取截图文件失败：{e}"))),
    };
    if ext != "png" {
        let _ = std::fs::remove_file(&raw_path);
    }

    let dyn_img = match image::load_from_memory(&raw_bytes) {
        Ok(img) => img,
        Err(e) => return Some(Err(format!("图片解码失败：{e}"))),
    };
    let png_bytes = if ext == "png" {
        raw_bytes
    } else {
        let mut buf = std::io::Cursor::new(Vec::new());
        if let Err(e) = dyn_img.write_to(&mut buf, image::ImageFormat::Png) {
            return Some(Err(format!("PNG 转码失败：{e}")));
        }
        buf.into_inner()
    };
    let thumb = dyn_img.thumbnail(160, 160).to_rgba8();
    let ci = egui::ColorImage::from_rgba_unmultiplied(
        [thumb.width() as usize, thumb.height() as usize],
        thumb.as_raw(),
    );
    use base64::Engine as _;
    let data_base64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
    Some(Ok((
        ImageAttachment {
            name: name.clone(),
            mime_type: "image/png".to_owned(),
            data_base64,
        },
        ci,
        name,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composer_scroll_area_bounds_long_text_to_156px() {
        let ctx = egui::Context::default();
        let mut draft = (1..=35)
            .map(|i| format!("line {i}: long draft content for scroll verification"))
            .collect::<Vec<_>>()
            .join("\n");
        let mut scroll_rect = Rect::NOTHING;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(760.0, 600.0),
                )),
                ..Default::default()
            },
            |ui| {
                let r = ScrollArea::vertical()
                    .id_salt("composer-input-scroll-test")
                    .max_height(156.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut draft)
                                .id_salt("composer-input-test")
                                .frame(egui::Frame::NONE)
                                .desired_rows(1)
                                .desired_width(ui.available_width()),
                        )
                    });
                scroll_rect = r.inner_rect;
            },
        );
        out.textures_delta.clear();
        assert!(
            scroll_rect.height() <= 156.5,
            "got height {}",
            scroll_rect.height()
        );
        assert!(
            scroll_rect.height() >= 140.0,
            "got height {}",
            scroll_rect.height()
        );
    }

    #[test]
    fn shade_rgb_darkens_and_lightens_without_changing_alpha() {
        let c = Color32::from_rgba_unmultiplied(100, 120, 200, 180);
        let [cr, cg, cb, ca] = c.to_srgba_unmultiplied();
        let d = shade_rgb(c, 0.25, false);
        let [dr, dg, db, da] = d.to_srgba_unmultiplied();
        assert_eq!(da, ca);
        assert!(dr < cr && dg < cg && db < cb);
        let l = shade_rgb(c, 0.25, true);
        let [lr, lg, lb, la] = l.to_srgba_unmultiplied();
        assert_eq!(la, ca);
        assert!(lr > cr && lg > cg && lb > cb);
    }

    #[test]
    fn session_draft_key_maps_empty_to_sentinel() {
        assert_eq!(AgyNativeApp::session_draft_key(""), NEW_DRAFT_KEY);
        assert_eq!(AgyNativeApp::session_draft_key("abc-123"), "abc-123");
    }

    #[test]
    fn drain_copy_text_commands_removes_only_copy_text() {
        let mut cmds = vec![
            egui::OutputCommand::CopyText("first".to_owned()),
            egui::OutputCommand::OpenUrl(egui::OpenUrl::new_tab("https://example.com")),
            egui::OutputCommand::CopyText("second".to_owned()),
        ];
        let copied = drain_copy_text_commands(&mut cmds);
        assert_eq!(copied, vec!["first".to_owned(), "second".to_owned()]);
        assert_eq!(cmds.len(), 1);
        assert!(matches!(cmds[0], egui::OutputCommand::OpenUrl(_)));
    }

    #[test]
    fn composer_height_estimate_scales_and_scroll_delta_moves_up() {
        let h_empty = estimate_composer_height("", 700.0, 13.5, 156.0);
        assert!(h_empty <= 26.0);
        let long_text = (1..=20)
            .map(|i| format!("line {i}: long composer text"))
            .collect::<Vec<_>>()
            .join("\n");
        let h_long = estimate_composer_height(&long_text, 700.0, 13.5, 156.0);
        assert!((h_long - 156.0).abs() < 0.5, "got {h_long}");

        let ctx = egui::Context::default();
        let mut draft = (1..=30)
            .map(|i| format!("row {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let run_frame =
            |ctx: &egui::Context, draft: &mut String, start_at: Option<f32>, delta_y: f32| {
                let mut offset_y = 0.0_f32;
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(
                            egui::Pos2::ZERO,
                            Vec2::new(600.0, 400.0),
                        )),
                        ..Default::default()
                    },
                    |ui| {
                        let mut sa = ScrollArea::vertical()
                            .id_salt("drag-autoscroll-test")
                            .max_height(120.0)
                            .min_scrolled_height(120.0);
                        if let Some(y) = start_at {
                            sa = sa.vertical_scroll_offset(y);
                        }
                        let res = sa.show(ui, |ui| {
                            if delta_y != 0.0 {
                                ui.scroll_with_delta_animation(
                                    Vec2::new(0.0, delta_y),
                                    egui::style::ScrollAnimation::none(),
                                );
                            }
                            ui.add(egui::TextEdit::multiline(draft).desired_width(500.0))
                        });
                        offset_y = res.state.clamped_offset().y;
                    },
                );
                out.textures_delta.clear();
                offset_y
            };
        let _ = run_frame(&ctx, &mut draft, Some(200.0), 0.0);
        let initial_offset = run_frame(&ctx, &mut draft, None, 0.0);
        let _ = run_frame(&ctx, &mut draft, None, 40.0);
        let after_up_offset = run_frame(&ctx, &mut draft, None, 0.0);
        assert!(
            after_up_offset < initial_offset,
            "expected upward scroll: before={initial_offset}, after={after_up_offset}"
        );
    }
}
