//! All primary views and subpages rendered natively in `egui`:
//! - Empty Chat Home (centered metallic Antigravity `A` + greeting + 3 official-icon quick rows)
//! - Live Chat Transcript (user bubbles, Markdown assistant replies, collapsible thoughts & tool steps)
//! - Skills (`技能`), Code Review (`代码审查`), Plugins (`插件`), Settings (`设置` 4 tabs)
//! - Right Inspector (`文件` / `变更` / `终端` / `提问`)

use std::collections::{BTreeMap, BTreeSet};

use codex_shell::domain::{ACCENT_COLORS, THEMES};
use egui::{
    Align, CornerRadius, FontId, Layout, Margin, Pos2, Rect, RichText, ScrollArea, Sense, Stroke,
    Ui, Vec2,
};

use crate::hooks::HookEvent;
use crate::icons::{BrandIcon, IconStore, VecIcon, icon_button, paint_icon, paint_pixel_loader};
use crate::local_data::{ConfigAssetItem, GitReviewReport, MarketplacePlugin, PluginItem};
use crate::markdown::render_markdown;
use crate::state::{ChatEntry, ChatEntryKind, StateSnapshot};
use crate::theme::{Palette, accent_color, mono_semibold_family, strong_text};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Chat,
    Skills,
    Review,
    Plugins,
    Settings,
}

#[expect(dead_code, reason = "replaced by 32-page Codex Settings view")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Models,
    Storage,
    About,
}

#[derive(Debug, Clone)]
pub enum PageAction {
    SendPrompt(String),
    CopyText(String),
    QuoteText(String),
    OpenFile(String),
    OpenUrl(String),
    OpenReview,
    RefreshSkills,
    RefreshReview,
    RefreshPlugins,
    TogglePlugin {
        name: String,
        enabled: bool,
    },
    InstallPlugin(String),
    UninstallPlugin(String),
    FetchPluginLogo {
        name: String,
        url: String,
    },
    UseSuggestedPrompt(String),
    SideAsk(String),
    SetTheme {
        preset: String,
        variant: String,
    },
    SetAccent(String),
    SetFontSize(f32),
    #[expect(dead_code, reason = "single session store in claw-code")]
    ToggleStore,
    ToggleAnimations(bool),
    ToggleSandbox(bool),
}

#[cfg_attr(not(test), expect(dead_code, reason = "used by unit tests"))]
pub fn account_greeting_name(email: &str) -> String {
    let raw = email.trim();
    if raw.is_empty() {
        return String::new();
    }
    let base = raw.split('@').next().unwrap_or(raw);
    let mut chars = base.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    if first.is_ascii_alphabetic() {
        format!("{}{}", first.to_ascii_uppercase(), chars.as_str())
    } else {
        base.to_owned()
    }
}

pub struct ChatViewState<'a> {
    pub expanded_thoughts: &'a mut BTreeSet<u64>,
    pub expanded_steps: &'a mut BTreeSet<String>,
    pub expanded_tools: &'a mut BTreeSet<String>,
    pub expanded_diff_cards: &'a mut BTreeSet<String>,
    pub expanded_hooks: &'a mut BTreeSet<String>,
    pub hook_events: &'a [HookEvent],
    pub settled_center_w: f32,
    pub block_heights: &'a mut std::collections::HashMap<String, f32>,
}

#[derive(Debug, Clone)]
pub struct TurnDiffFile {
    pub path: String,
    pub added: usize,
    pub removed: usize,
}

pub enum TranscriptBlock<'a> {
    Entry {
        entry: &'a ChatEntry,
        is_last_asst: bool,
    },
    StepGroup {
        id: String,
        tools: Vec<&'a ChatEntry>,
    },
    KeepaliveGroup {
        id: String,
        entries: Vec<&'a ChatEntry>,
    },
    DiffCard {
        id: String,
        files: Vec<TurnDiffFile>,
    },
}

fn is_bare_ok_reply(entry: &ChatEntry) -> bool {
    matches!(entry.kind, ChatEntryKind::Assistant { streaming: false })
        && entry.text.trim().eq_ignore_ascii_case("ok")
}

/// Splits trailing consecutive bare `OK` keepalive/hook lines (`>= 2`) off an assistant message.
#[must_use]
pub fn split_trailing_keepalive_oks(text: &str) -> (&str, usize) {
    let trimmed_end = text.trim_end();
    if trimmed_end.is_empty() {
        return (text, 0);
    }
    let mut count = 0usize;
    let mut cut = trimmed_end.len();
    loop {
        let slice = &trimmed_end[..cut];
        let (head, tail) = match slice.rfind('\n') {
            Some(pos) => (&slice[..pos], &slice[pos + 1..]),
            None => ("", slice),
        };
        let t = tail.trim();
        if t.is_empty() {
            if slice.rfind('\n').is_none() {
                break;
            }
            cut = head.trim_end().len();
            continue;
        }
        if t.eq_ignore_ascii_case("ok") {
            count += 1;
            if slice.rfind('\n').is_none() {
                cut = 0;
                break;
            }
            cut = head.trim_end().len();
        } else {
            break;
        }
    }
    if count >= 2 {
        (trimmed_end[..cut].trim_end(), count)
    } else {
        (text, 0)
    }
}

fn render_hook_keepalive_disclosure(
    ui: &mut Ui,
    col_w: f32,
    id: &str,
    ok_count: usize,
    expanded_hooks: &mut BTreeSet<String>,
    hook_events: &[HookEvent],
    pal: &Palette,
) {
    let items: Vec<(String, String, String)> = if !hook_events.is_empty() {
        hook_events
            .iter()
            .map(|ev| {
                let is_json =
                    ev.detail.trim_start().starts_with('{') || ev.detail.contains("PreInvocation");
                let hdr = if is_json {
                    "Hook Json PreInvocation".to_owned()
                } else {
                    "来自 System 的消息".to_owned()
                };
                let body = if ev.detail.is_empty() {
                    ev.label.clone()
                } else {
                    ev.detail.clone()
                };
                let reply = if ev.reply_text.is_empty() {
                    "OK".to_owned()
                } else {
                    ev.reply_text.clone()
                };
                (hdr, body, reply)
            })
            .collect()
    } else {
        (0..ok_count)
            .map(|_| {
                (
                    "来自 System 的消息".to_owned(),
                    String::new(),
                    "OK".to_owned(),
                )
            })
            .collect()
    };

    // Borderless inline disclosure matching Screenshot 1 (zero code-box chrome).
    let group_open = expanded_hooks.contains(id);
    let total = items.len();
    let group_label = if total == 1 {
        items[0].0.clone()
    } else {
        format!("来自 System 的消息（{total}）")
    };
    if quiet_disclosure_row(ui, col_w, None, &group_label, group_open, pal).clicked() {
        if group_open {
            expanded_hooks.remove(id);
        } else {
            expanded_hooks.insert(id.to_owned());
        }
    }
    if group_open {
        ui.spacing_mut().item_spacing.y = 4.0;
        for (idx, (hdr, body, reply)) in items.into_iter().enumerate() {
            let item_key = format!("{id}-{idx}");
            let item_open = expanded_hooks.contains(&item_key);
            if quiet_disclosure_row(ui, col_w, None, &hdr, item_open, pal).clicked() {
                if item_open {
                    expanded_hooks.remove(&item_key);
                } else {
                    expanded_hooks.insert(item_key.clone());
                }
            }
            if item_open && !body.is_empty() {
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    ui.add(
                        egui::Label::new(RichText::new(body).size(12.2).color(pal.text_secondary))
                            .selectable(true)
                            .wrap(),
                    );
                });
            }
            ui.label(
                RichText::new(reply)
                    .size(13.0)
                    .strong()
                    .color(pal.text_emphasis),
            );
        }
    }
}

#[must_use]
pub fn build_transcript_blocks<'a>(entries: &'a [ChatEntry]) -> Vec<TranscriptBlock<'a>> {
    let mut blocks = Vec::new();
    let mut i = 0;
    while i < entries.len() {
        let e = &entries[i];
        if matches!(e.kind, ChatEntryKind::User) {
            blocks.push(TranscriptBlock::Entry {
                entry: e,
                is_last_asst: false,
            });
            i += 1;
            continue;
        }
        let turn_start = i;
        let mut turn_edits: BTreeMap<String, TurnDiffFile> = BTreeMap::new();
        let mut last_asst_idx: Option<usize> = None;
        while i < entries.len() && !matches!(entries[i].kind, ChatEntryKind::User) {
            let cur = &entries[i];
            match &cur.kind {
                ChatEntryKind::Assistant { .. } if !is_bare_ok_reply(cur) => {
                    last_asst_idx = Some(i);
                }
                ChatEntryKind::Tool(t) => {
                    if let Some(fp) = t.file_path.as_deref()
                        && !fp.is_empty()
                        && (t.tool_kind == "edit" || t.added_lines > 0 || t.removed_lines > 0)
                    {
                        let rec = turn_edits.entry(fp.to_owned()).or_insert(TurnDiffFile {
                            path: fp.to_owned(),
                            added: 0,
                            removed: 0,
                        });
                        rec.added += t.added_lines;
                        rec.removed += t.removed_lines;
                    }
                }
                _ => {}
            }
            i += 1;
        }

        let mut j = turn_start;
        while j < i {
            if matches!(entries[j].kind, ChatEntryKind::Tool(_)) {
                let mut grp = Vec::new();
                while j < i && matches!(entries[j].kind, ChatEntryKind::Tool(_)) {
                    grp.push(&entries[j]);
                    j += 1;
                }
                blocks.push(TranscriptBlock::StepGroup {
                    id: format!("sg-{}", grp[0].id),
                    tools: grp,
                });
            } else if is_bare_ok_reply(&entries[j]) {
                let start = j;
                while j < i && is_bare_ok_reply(&entries[j]) {
                    j += 1;
                }
                if j - start >= 2 {
                    blocks.push(TranscriptBlock::KeepaliveGroup {
                        id: format!("hk-{}", entries[start].id),
                        entries: entries[start..j].iter().collect(),
                    });
                } else {
                    blocks.push(TranscriptBlock::Entry {
                        entry: &entries[start],
                        is_last_asst: last_asst_idx == Some(start),
                    });
                }
            } else {
                blocks.push(TranscriptBlock::Entry {
                    entry: &entries[j],
                    is_last_asst: last_asst_idx == Some(j),
                });
                j += 1;
            }
        }
        if !turn_edits.is_empty() {
            blocks.push(TranscriptBlock::DiffCard {
                id: format!("dc-{turn_start}"),
                files: turn_edits.into_values().collect(),
            });
        }
    }
    blocks
}

#[must_use]
pub fn step_summary_text(tools: &[&ChatEntry]) -> String {
    let (mut r, mut ed, mut cmd, mut sr, mut ot) = (0usize, 0usize, 0usize, 0usize, 0usize);
    for raw in tools {
        if let ChatEntryKind::Tool(t) = &raw.kind {
            match t.tool_kind.as_str() {
                "read" => r += 1,
                "edit" => ed += 1,
                "execute" => cmd += 1,
                "search" => sr += 1,
                _ => ot += 1,
            }
        }
    }
    let mut parts = Vec::new();
    if r > 0 {
        parts.push(format!("已读取 {r} 个文件"));
    }
    if ed > 0 {
        parts.push(format!("已编辑 {ed} 个文件"));
    }
    if cmd > 0 {
        parts.push(format!("已运行 {cmd} 条命令"));
    }
    if sr > 0 {
        parts.push(format!("已搜索 {sr} 次"));
    }
    if ot > 0 {
        parts.push(format!("已执行 {ot} 步"));
    }
    if parts.is_empty() {
        format!("已执行 {} 步", tools.len())
    } else {
        parts.join(" ")
    }
}

fn tool_vec_icon(kind: &str) -> VecIcon {
    match kind {
        "read" => VecIcon::ReadBook,
        "execute" => VecIcon::Terminal,
        "search" => VecIcon::Search,
        "edit" => VecIcon::EditPencil,
        _ => VecIcon::Bolt,
    }
}

fn short_path_parts(path: &str) -> (&str, &str) {
    if let Some(idx) = path.rfind('/') {
        (&path[..=idx], &path[idx + 1..])
    } else {
        ("", path)
    }
}

fn quiet_disclosure_row(
    ui: &mut Ui,
    max_w: f32,
    lead_icon: Option<VecIcon>,
    label: &str,
    open: bool,
    pal: &Palette,
) -> egui::Response {
    let h = 22.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(max_w.min(520.0), h), Sense::click());
    let fg = if resp.hovered() {
        pal.text_secondary
    } else {
        pal.text_muted
    };
    let mut x = rect.left();
    let cy = rect.center().y;
    if let Some(ic) = lead_icon {
        let ir = egui::Rect::from_center_size(egui::Pos2::new(x + 6.5, cy), Vec2::splat(13.0));
        paint_icon(ui.painter(), ir, ic, fg);
        x += 19.0;
    }
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_owned(), egui::FontId::proportional(12.2), fg);
    let tw = galley.size().x.min((rect.right() - x - 18.0).max(40.0));
    ui.painter()
        .galley(egui::Pos2::new(x, cy - galley.size().y * 0.5), galley, fg);
    let cr =
        egui::Rect::from_center_size(egui::Pos2::new(x + tw + 9.0, cy + 0.5), Vec2::splat(10.5));
    paint_icon(
        ui.painter(),
        cr,
        if open {
            VecIcon::ChevronDown
        } else {
            VecIcon::ChevronRight
        },
        fg,
    );
    resp
}

/// Renders either the minimal Antigravity empty-chat hero or the live transcript.
pub fn render_chat_area(
    ui: &mut Ui,
    snap: &StateSnapshot,
    icons: &mut IconStore,
    pal: &Palette,
    font_size: f32,
    view: ChatViewState<'_>,
    actions: &mut Vec<PageAction>,
) {
    let dark = pal.is_dark();
    if snap.entries.is_empty() {
        let avail = ui.max_rect().size();
        let max_w = 740.0_f32.min((avail.x - 48.0).max(280.0));
        let pad_x = ((avail.x - max_w) * 0.5).max(16.0);
        let quick_h = 104.0;
        let top_h = (avail.y - quick_h - 14.0).max(140.0);

        ui.vertical(|ui| {
            // Centered Claw Code emblem + clean greeting
            ui.allocate_ui_with_layout(
                Vec2::new(avail.x, top_h),
                Layout::top_down(Align::Center),
                |ui| {
                    ui.add_space(((top_h - 110.0) * 0.52).max(20.0));
                    let (lr, _) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
                    if let Some(tex) = icons.brand(ui.ctx(), BrandIcon::Claw, dark) {
                        ui.painter().image(
                            tex.id(),
                            lr,
                            Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                        ui.painter().rect_stroke(
                            lr,
                            CornerRadius::same(14),
                            Stroke::new(1.0, pal.border),
                            egui::StrokeKind::Inside,
                        );
                    }
                    ui.add_space(14.0);
                    let g_size = if avail.x < 460.0 { 18.0 } else { 22.0 };
                    ui.scope(|ui| {
                        ui.set_max_width((avail.x - 32.0).max(200.0));
                        ui.add(
                            egui::Label::new(strong_text(
                                "Claw Code · 今天想处理什么任务？",
                                g_size,
                                pal.text_emphasis,
                            ))
                            .wrap(),
                        );
                    });
                },
            );

            // 3 vertical left-aligned Claw Code quick actions
            ui.horizontal(|ui| {
                ui.add_space(pad_x + 4.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    for (ic, text) in [
                        (VecIcon::Folder, "分析当前项目结构与核心入口"),
                        (VecIcon::Review, "检查当前 git 变更并做代码审查"),
                        (VecIcon::Terminal, "/status"),
                    ] {
                        let row_w = 290.0_f32.min(max_w);
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(row_w, 30.0), Sense::click());
                        if resp.hovered() {
                            ui.painter()
                                .rect_filled(rect, CornerRadius::same(8), pal.hover);
                        }
                        let mut child = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(rect.shrink2(Vec2::new(8.0, 0.0)))
                                .layout(Layout::left_to_right(Align::Center)),
                        );
                        child.spacing_mut().item_spacing.x = 10.0;
                        let (ir, _) = child.allocate_exact_size(Vec2::splat(15.0), Sense::hover());
                        paint_icon(child.painter(), ir, ic, pal.text_secondary);
                        child.label(RichText::new(text).size(13.0).color(if resp.hovered() {
                            pal.text_emphasis
                        } else {
                            pal.text_secondary
                        }));
                        if resp.clicked() {
                            actions.push(PageAction::SendPrompt(text.to_owned()));
                        }
                    }
                });
            });
            ui.add_space(10.0);
        });
        return;
    }

    let col_w = 740.0_f32.min((view.settled_center_w - 48.0).max(280.0));
    ScrollArea::vertical()
        .id_salt("chat-transcript-scroll")
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show_viewport(ui, |ui, viewport| {
            let avail_w = ui.max_rect().width().max(col_w);
            let pad = ((avail_w - col_w) * 0.5).max(16.0);
            let vis_top = viewport.top() - 260.0;
            let vis_bot = viewport.bottom() + 260.0;
            let scroll_origin_y = ui.cursor().top();
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.add_space(pad);
                ui.vertical(|ui| {
                    ui.set_width(col_w);
                    ui.set_max_width(col_w);
                    ui.spacing_mut().item_spacing.y = 12.0;

                    let blocks = build_transcript_blocks(&snap.entries);
                    for block in blocks {
                        let (cache_key, force_render) = match &block {
                            TranscriptBlock::StepGroup { id, .. } => {
                                let open = view.expanded_steps.contains(id);
                                (format!("{id}:{open}:{}", view.expanded_tools.len()), false)
                            }
                            TranscriptBlock::KeepaliveGroup { id, .. } => {
                                let open = view.expanded_hooks.contains(id);
                                (format!("{id}:{open}:{}", view.expanded_hooks.len()), false)
                            }
                            TranscriptBlock::DiffCard { id, files } => {
                                let open = view.expanded_diff_cards.contains(id);
                                (format!("{id}:{open}:{}", files.len()), false)
                            }
                            TranscriptBlock::Entry {
                                entry,
                                is_last_asst,
                            } => match &entry.kind {
                                ChatEntryKind::Assistant { streaming } => (
                                    format!(
                                        "e{}:{}:{}:{}",
                                        entry.id,
                                        is_last_asst,
                                        entry.text.len(),
                                        view.expanded_hooks.len()
                                    ),
                                    *streaming || *is_last_asst,
                                ),
                                ChatEntryKind::Thought => {
                                    let open = view.expanded_thoughts.contains(&entry.id);
                                    (format!("th{}:{open}", entry.id), false)
                                }
                                _ => (format!("e{}:{}", entry.id, entry.text.len()), false),
                            },
                        };
                        let cur_y = ui.cursor().top() - scroll_origin_y;
                        if !force_render
                            && let Some(&cached_h) = view.block_heights.get(&cache_key)
                            && (cur_y + cached_h < vis_top || cur_y > vis_bot)
                        {
                            ui.allocate_space(Vec2::new(col_w, cached_h));
                            continue;
                        }
                        let block_top = ui.cursor().top();
                        match block {
                            TranscriptBlock::StepGroup { id, tools } => {
                                let open = view.expanded_steps.contains(&id);
                                let lead = tools.first().and_then(|e| {
                                    if let ChatEntryKind::Tool(t) = &e.kind {
                                        Some(tool_vec_icon(&t.tool_kind))
                                    } else {
                                        None
                                    }
                                });
                                let summary = step_summary_text(&tools);
                                if quiet_disclosure_row(ui, col_w, lead, &summary, open, pal)
                                    .clicked()
                                {
                                    if open {
                                        view.expanded_steps.remove(&id);
                                    } else {
                                        view.expanded_steps.insert(id.clone());
                                    }
                                }
                                if open {
                                    ui.add_space(-2.0);
                                    let grp_start = ui.cursor().top();
                                    let line_x = ui.max_rect().left() + 6.0;
                                    ui.horizontal(|ui| {
                                        ui.add_space(14.0);
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 3.0;
                                            let row_w = (col_w - 20.0).max(160.0);
                                            for raw in tools {
                                                let ChatEntryKind::Tool(info) = &raw.kind else {
                                                    continue;
                                                };
                                                let t_open = view.expanded_tools.contains(&info.id);
                                                let ic = tool_vec_icon(&info.tool_kind);
                                                let dur_secs =
                                                    match (info.started_at_ms, info.finished_at_ms)
                                                    {
                                                        (st, Some(en)) if en >= st && st > 0 => {
                                                            Some((en - st) as f64 / 1000.0)
                                                        }
                                                        _ => None,
                                                    };
                                                let failed = info.status == "failed";
                                                let muted =
                                                    if failed { pal.del } else { pal.text_muted };
                                                let is_edit = info.tool_kind == "edit";
                                                let is_create = is_edit
                                                    && info.added_lines > 0
                                                    && info.removed_lines == 0
                                                    && {
                                                        let tl = info.title.to_ascii_lowercase();
                                                        tl.contains("creat")
                                                            || tl.contains("write")
                                                            || info.title.contains("创建")
                                                    };
                                                let frame = if t_open {
                                                    egui::Frame::NONE
                                                        .fill(pal.surface_secondary)
                                                        .stroke(Stroke::new(1.0, pal.border))
                                                        .corner_radius(CornerRadius::same(8))
                                                        .inner_margin(Margin::symmetric(8, 5))
                                                } else {
                                                    egui::Frame::NONE
                                                        .inner_margin(Margin::symmetric(2, 1))
                                                };
                                                frame.show(ui, |ui| {
                                                    ui.set_max_width(row_w);
                                                    let (rr, resp) = ui.allocate_exact_size(
                                                        Vec2::new(row_w, 21.0),
                                                        Sense::click(),
                                                    );
                                                    if resp.hovered() && !t_open {
                                                        ui.painter().rect_filled(
                                                            rr,
                                                            CornerRadius::same(5),
                                                            pal.hover,
                                                        );
                                                    }
                                                    let ir = egui::Rect::from_center_size(
                                                        Pos2::new(rr.left() + 7.5, rr.center().y),
                                                        Vec2::splat(12.5),
                                                    );
                                                    paint_icon(ui.painter(), ir, ic, muted);
                                                    let mut x = rr.left() + 19.0;
                                                    let cy = rr.center().y;
                                                    let dyn_prefix = if is_create {
                                                        "已创建 ".to_owned()
                                                    } else if is_edit {
                                                        "已编辑 ".to_owned()
                                                    } else if info.tool_kind == "execute" {
                                                        if let Some(d) = dur_secs
                                                            && d >= 1.0
                                                        {
                                                            format!("已在 {d:.0}s 内运行 ")
                                                        } else if info.status == "in_progress" {
                                                            "运行中 ".to_owned()
                                                        } else {
                                                            "已运行 ".to_owned()
                                                        }
                                                    } else if info.tool_kind == "read" {
                                                        "已读取 ".to_owned()
                                                    } else if info.tool_kind == "search" {
                                                        "已搜索 ".to_owned()
                                                    } else {
                                                        String::new()
                                                    };
                                                    if !dyn_prefix.is_empty() {
                                                        let pg = ui.painter().layout_no_wrap(
                                                            dyn_prefix,
                                                            FontId::proportional(12.0),
                                                            muted,
                                                        );
                                                        let pw = pg.size().x;
                                                        ui.painter().galley(
                                                            Pos2::new(x, cy - pg.size().y * 0.5),
                                                            pg,
                                                            muted,
                                                        );
                                                        x += pw;
                                                    }
                                                    let target_raw = if is_edit
                                                        || info.tool_kind == "read"
                                                    {
                                                        info.file_path
                                                            .as_deref()
                                                            .map(|fp| short_path_parts(fp).1)
                                                            .filter(|s| !s.is_empty())
                                                            .unwrap_or({
                                                                let raw = if info.title.is_empty() {
                                                                    info.summary.as_str()
                                                                } else {
                                                                    info.title.as_str()
                                                                };
                                                                let stripped = raw
                                                                    .strip_prefix("File ")
                                                                    .unwrap_or(raw);
                                                                if info.tool_kind == "read" {
                                                                    short_path_parts(stripped).1
                                                                } else {
                                                                    stripped
                                                                }
                                                            })
                                                    } else if info.tool_kind == "execute" {
                                                        // Prefer full command line (`summary`) over CLI-shortened `title` (`python3 - <<'PY'...`).
                                                        let full = info.summary.trim();
                                                        let short = info.title.trim();
                                                        if !full.is_empty()
                                                            && (short.is_empty()
                                                                || short.ends_with("...")
                                                                || short.ends_with('…')
                                                                || full.len() > short.len())
                                                        {
                                                            full
                                                        } else if !short.is_empty() {
                                                            short
                                                        } else {
                                                            full
                                                        }
                                                    } else if info.title.is_empty() {
                                                        info.summary.as_str()
                                                    } else {
                                                        info.title.as_str()
                                                    };
                                                    let tooltip_cmd = target_raw;
                                                    let owned_cmd;
                                                    let target_raw = if info.tool_kind == "execute"
                                                    {
                                                        owned_cmd = target_raw
                                                            .lines()
                                                            .map(str::trim)
                                                            .filter(|l| !l.is_empty())
                                                            .collect::<Vec<_>>()
                                                            .join(" ");
                                                        owned_cmd.as_str()
                                                    } else {
                                                        target_raw
                                                    };
                                                    let stats_w = if is_edit
                                                        && (info.added_lines > 0
                                                            || info.removed_lines > 0)
                                                    {
                                                        74.0 + if is_create { 12.0 } else { 0.0 }
                                                    } else {
                                                        0.0
                                                    };
                                                    let max_tw =
                                                        (rr.right() - x - stats_w - 6.0).max(40.0);
                                                    let mut fmt = egui::TextFormat::simple(
                                                        FontId::proportional(12.0),
                                                        if resp.hovered() {
                                                            pal.text_secondary
                                                        } else {
                                                            muted
                                                        },
                                                    );
                                                    if is_edit {
                                                        fmt.underline = Stroke::new(
                                                            0.7,
                                                            egui::Color32::from_rgba_unmultiplied(
                                                                muted.r(),
                                                                muted.g(),
                                                                muted.b(),
                                                                120,
                                                            ),
                                                        );
                                                    }
                                                    let mut job =
                                                        egui::text::LayoutJob::single_section(
                                                            target_raw.to_owned(),
                                                            fmt,
                                                        );
                                                    job.wrap.max_width = max_tw;
                                                    job.wrap.max_rows = 1;
                                                    job.wrap.break_anywhere = true;
                                                    job.wrap.overflow_character = Some('…');
                                                    let tg = ui.painter().layout_job(job);
                                                    let tw = tg.size().x;
                                                    ui.painter().galley(
                                                        Pos2::new(x, cy - tg.size().y * 0.5),
                                                        tg,
                                                        muted,
                                                    );
                                                    x += tw + 6.0;
                                                    if is_edit
                                                        && (info.added_lines > 0
                                                            || info.removed_lines > 0)
                                                    {
                                                        let ag = ui.painter().layout_no_wrap(
                                                            format!("+{}", info.added_lines),
                                                            FontId::proportional(11.6),
                                                            muted,
                                                        );
                                                        let aw = ag.size().x;
                                                        ui.painter().galley(
                                                            Pos2::new(x, cy - ag.size().y * 0.5),
                                                            ag,
                                                            muted,
                                                        );
                                                        x += aw + 4.0;
                                                        let dg = ui.painter().layout_no_wrap(
                                                            format!("-{}", info.removed_lines),
                                                            FontId::proportional(11.6),
                                                            muted,
                                                        );
                                                        let dw = dg.size().x;
                                                        ui.painter().galley(
                                                            Pos2::new(x, cy - dg.size().y * 0.5),
                                                            dg,
                                                            muted,
                                                        );
                                                        x += dw + 6.0;
                                                        if is_create {
                                                            ui.painter().circle_filled(
                                                                Pos2::new(x + 2.0, cy),
                                                                2.6,
                                                                pal.accent,
                                                            );
                                                        }
                                                    }
                                                    let resp = if !tooltip_cmd.is_empty()
                                                        && tooltip_cmd.len() > 24
                                                    {
                                                        crate::icons::compact_tooltip(
                                                            resp,
                                                            tooltip_cmd,
                                                        )
                                                    } else {
                                                        resp
                                                    };
                                                    if resp
                                                        .on_hover_cursor(
                                                            egui::CursorIcon::PointingHand,
                                                        )
                                                        .clicked()
                                                    {
                                                        if is_edit
                                                            && let Some(fp) = &info.file_path
                                                            && !fp.is_empty()
                                                        {
                                                            actions.push(PageAction::OpenFile(
                                                                fp.clone(),
                                                            ));
                                                        } else if t_open {
                                                            view.expanded_tools.remove(&info.id);
                                                        } else {
                                                            view.expanded_tools
                                                                .insert(info.id.clone());
                                                        }
                                                    }
                                                    if t_open {
                                                        let body = if info.output.is_empty() {
                                                            if info.summary.is_empty() {
                                                                "（无输出）"
                                                            } else {
                                                                info.summary.as_str()
                                                            }
                                                        } else {
                                                            info.output.as_str()
                                                        };
                                                        ui.separator();
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(body)
                                                                    .monospace()
                                                                    .size(11.1)
                                                                    .color(pal.text_secondary),
                                                            )
                                                            .selectable(true)
                                                            .wrap(),
                                                        );
                                                    }
                                                });
                                            }
                                        });
                                    });
                                    let grp_end = ui.cursor().top() - 4.0;
                                    if grp_end > grp_start + 6.0 {
                                        ui.painter().vline(
                                            line_x,
                                            grp_start..=grp_end,
                                            Stroke::new(1.0, pal.border),
                                        );
                                    }
                                    ui.add_space(4.0);
                                }
                            }
                            TranscriptBlock::KeepaliveGroup { id, entries } => {
                                render_hook_keepalive_disclosure(
                                    ui,
                                    col_w,
                                    &id,
                                    entries.len(),
                                    view.expanded_hooks,
                                    view.hook_events,
                                    pal,
                                );
                            }
                            TranscriptBlock::DiffCard { id, files } => {
                                let total_add: usize = files.iter().map(|f| f.added).sum();
                                let total_del: usize = files.iter().map(|f| f.removed).sum();
                                let show_all = view.expanded_diff_cards.contains(&id);
                                let shown_len = if show_all {
                                    files.len()
                                } else {
                                    files.len().min(3)
                                };
                                let remain = files.len().saturating_sub(shown_len);
                                egui::Frame::NONE
                                    .fill(pal.surface)
                                    .stroke(Stroke::new(1.0, pal.border))
                                    .corner_radius(CornerRadius::same(14))
                                    .inner_margin(Margin::symmetric(12, 10))
                                    .show(ui, |ui| {
                                        ui.set_max_width(col_w - 24.0);
                                        ui.horizontal(|ui| {
                                            let (ir, _) = ui.allocate_exact_size(
                                                Vec2::splat(16.0),
                                                Sense::hover(),
                                            );
                                            paint_icon(
                                                ui.painter(),
                                                ir,
                                                VecIcon::PlusMinusSq,
                                                pal.text_secondary,
                                            );
                                            ui.label(strong_text(
                                                format!("已编辑 {} 个文件", files.len()),
                                                12.8,
                                                pal.text_emphasis,
                                            ));
                                            ui.label(
                                                RichText::new(format!("+{total_add}"))
                                                    .monospace()
                                                    .size(11.5)
                                                    .color(pal.add),
                                            );
                                            ui.label(
                                                RichText::new(format!("-{total_del}"))
                                                    .monospace()
                                                    .size(11.5)
                                                    .color(pal.del),
                                            );
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    if ui
                                                        .add(
                                                            egui::Button::new(
                                                                RichText::new("查看变更")
                                                                    .size(11.6)
                                                                    .color(pal.text_emphasis),
                                                            )
                                                            .fill(pal.surface_secondary)
                                                            .stroke(Stroke::new(1.0, pal.border))
                                                            .corner_radius(CornerRadius::same(8)),
                                                        )
                                                        .clicked()
                                                    {
                                                        actions.push(PageAction::OpenReview);
                                                    }
                                                },
                                            );
                                        });
                                        ui.add_space(5.0);
                                        for f in &files[..shown_len] {
                                            let (dir, name) = short_path_parts(&f.path);
                                            let row_w = ui.available_width().max(120.0);
                                            let (rr, row_resp) = ui.allocate_exact_size(
                                                Vec2::new(row_w, 22.0),
                                                Sense::click(),
                                            );
                                            if row_resp.hovered() {
                                                ui.painter().rect_filled(
                                                    rr,
                                                    CornerRadius::same(6),
                                                    pal.hover,
                                                );
                                            }
                                            let mut right_x = rr.right() - 4.0;
                                            let del_g = ui.painter().layout_no_wrap(
                                                format!("-{}", f.removed),
                                                FontId::monospace(11.2),
                                                pal.del,
                                            );
                                            right_x -= del_g.size().x;
                                            ui.painter().galley(
                                                Pos2::new(
                                                    right_x,
                                                    rr.center().y - del_g.size().y * 0.5,
                                                ),
                                                del_g,
                                                pal.del,
                                            );
                                            right_x -= 6.0;
                                            let add_g = ui.painter().layout_no_wrap(
                                                format!("+{}", f.added),
                                                FontId::monospace(11.2),
                                                pal.add,
                                            );
                                            right_x -= add_g.size().x;
                                            ui.painter().galley(
                                                Pos2::new(
                                                    right_x,
                                                    rr.center().y - add_g.size().y * 0.5,
                                                ),
                                                add_g,
                                                pal.add,
                                            );
                                            right_x -= 10.0;
                                            let left_x = rr.left() + 4.0;
                                            let ic_rect = Rect::from_center_size(
                                                Pos2::new(left_x + 7.0, rr.center().y),
                                                Vec2::splat(13.5),
                                            );
                                            icons.paint_file_type(
                                                ui.ctx(),
                                                ui.painter(),
                                                ic_rect,
                                                name,
                                                dark,
                                            );
                                            let text_left = left_x + 18.0;
                                            let max_path_w = (right_x - text_left).max(24.0);
                                            let mut name_job =
                                                egui::text::LayoutJob::simple_singleline(
                                                    name.to_owned(),
                                                    FontId::new(11.4, mono_semibold_family()),
                                                    pal.text_emphasis,
                                                );
                                            name_job.wrap = egui::text::TextWrapping {
                                                max_width: max_path_w,
                                                max_rows: 1,
                                                break_anywhere: true,
                                                overflow_character: Some('…'),
                                            };
                                            let name_g = ui.painter().layout_job(name_job);
                                            let dir_budget =
                                                (max_path_w - name_g.size().x - 6.0).max(0.0);
                                            let mut cur_x = text_left;
                                            if dir_budget > 24.0 && !dir.is_empty() {
                                                let mut dir_job =
                                                    egui::text::LayoutJob::simple_singleline(
                                                        dir.to_owned(),
                                                        FontId::monospace(11.4),
                                                        pal.text_muted,
                                                    );
                                                dir_job.wrap = egui::text::TextWrapping {
                                                    max_width: dir_budget,
                                                    max_rows: 1,
                                                    break_anywhere: true,
                                                    overflow_character: Some('…'),
                                                };
                                                let dir_g = ui.painter().layout_job(dir_job);
                                                ui.painter()
                                                    .with_clip_rect(Rect::from_min_max(
                                                        Pos2::new(text_left, rr.top()),
                                                        Pos2::new(
                                                            text_left + dir_budget,
                                                            rr.bottom(),
                                                        ),
                                                    ))
                                                    .galley(
                                                        Pos2::new(
                                                            cur_x,
                                                            rr.center().y - dir_g.size().y * 0.5,
                                                        ),
                                                        dir_g.clone(),
                                                        pal.text_muted,
                                                    );
                                                cur_x += dir_g.size().x.min(dir_budget) + 2.0;
                                            }
                                            ui.painter()
                                                .with_clip_rect(Rect::from_min_max(
                                                    Pos2::new(cur_x, rr.top()),
                                                    Pos2::new(right_x, rr.bottom()),
                                                ))
                                                .galley(
                                                    Pos2::new(
                                                        cur_x,
                                                        rr.center().y - name_g.size().y * 0.5,
                                                    ),
                                                    name_g,
                                                    pal.text_emphasis,
                                                );
                                            if row_resp
                                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                .on_hover_text(&f.path)
                                                .clicked()
                                            {
                                                actions.push(PageAction::OpenFile(f.path.clone()));
                                            }
                                        }
                                        if remain > 0
                                            && ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new(format!(
                                                            "再显示 {remain} 个文件 ›"
                                                        ))
                                                        .size(11.4)
                                                        .color(pal.text_muted),
                                                    )
                                                    .frame(false),
                                                )
                                                .clicked()
                                        {
                                            view.expanded_diff_cards.insert(id.clone());
                                        }
                                    });
                            }
                            TranscriptBlock::Entry {
                                entry,
                                is_last_asst,
                            } => match &entry.kind {
                                ChatEntryKind::User => {
                                    ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                                        egui::Frame::NONE
                                            .fill(pal.user_bubble)
                                            .corner_radius(CornerRadius::same(16))
                                            .inner_margin(Margin::symmetric(14, 9))
                                            .show(ui, |ui| {
                                                ui.set_max_width(col_w * 0.78);
                                                if !entry.attachments.is_empty() {
                                                    ui.horizontal_wrapped(|ui| {
                                                        ui.spacing_mut().item_spacing =
                                                            Vec2::new(6.0, 4.0);
                                                        for att in &entry.attachments {
                                                            egui::Frame::NONE
                                                                .fill(pal.surface_tertiary)
                                                                .corner_radius(CornerRadius::same(
                                                                    8,
                                                                ))
                                                                .inner_margin(Margin::symmetric(
                                                                    7, 3,
                                                                ))
                                                                .show(ui, |ui| {
                                                                    ui.label(
                                                                        RichText::new(format!(
                                                                            "图片 · {}",
                                                                            att.name
                                                                        ))
                                                                        .size(11.0)
                                                                        .color(pal.text_secondary),
                                                                    );
                                                                });
                                                        }
                                                    });
                                                    ui.add_space(4.0);
                                                }
                                                if !entry.text.is_empty() {
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(&entry.text)
                                                                .size(font_size)
                                                                .color(pal.text_emphasis),
                                                        )
                                                        .selectable(true)
                                                        .wrap(),
                                                    );
                                                }
                                            });
                                    });
                                }
                                ChatEntryKind::Assistant { streaming } => {
                                    let (main_text, ok_count) = if !*streaming {
                                        split_trailing_keepalive_oks(&entry.text)
                                    } else {
                                        (entry.text.as_str(), 0)
                                    };
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 3.0;
                                        if !main_text.trim().is_empty() {
                                            let md = render_markdown(
                                                ui, main_text, icons, pal, font_size,
                                            );
                                            if let Some(code) = md.copied {
                                                actions.push(PageAction::CopyText(code));
                                            }
                                            if let Some(path) = md.open_file {
                                                actions.push(PageAction::OpenFile(path));
                                            }
                                            if let Some(url) = md.open_url {
                                                actions.push(PageAction::OpenUrl(url));
                                            }
                                        }
                                        if ok_count >= 2 {
                                            ui.add_space(4.0);
                                            render_hook_keepalive_disclosure(
                                                ui,
                                                col_w,
                                                &format!("hk-tail-{}", entry.id),
                                                ok_count,
                                                view.expanded_hooks,
                                                view.hook_events,
                                                pal,
                                            );
                                        }
                                        if is_last_asst
                                            && !*streaming
                                            && !main_text.trim().is_empty()
                                        {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 2.0;
                                                let cid =
                                                    egui::Id::unique(("msg-copy-ok", entry.id));
                                                let copied_at = ui.ctx().data(|d| {
                                                    d.get_temp::<std::time::Instant>(cid)
                                                });
                                                let is_copied = copied_at.is_some_and(|t| {
                                                    t.elapsed()
                                                        < std::time::Duration::from_millis(1250)
                                                });
                                                if is_copied {
                                                    ui.ctx().request_repaint_after(
                                                        std::time::Duration::from_millis(90),
                                                    );
                                                }
                                                if icon_button(
                                                    ui,
                                                    if is_copied {
                                                        VecIcon::Check
                                                    } else {
                                                        VecIcon::Copy
                                                    },
                                                    22.0,
                                                    if is_copied {
                                                        pal.add
                                                    } else {
                                                        pal.text_muted
                                                    },
                                                    if is_copied { pal.add_bg } else { pal.hover },
                                                    "",
                                                )
                                                .clicked()
                                                {
                                                    ui.ctx().copy_text(main_text.to_owned());
                                                    ui.ctx().data_mut(|d| {
                                                        d.insert_temp(
                                                            cid,
                                                            std::time::Instant::now(),
                                                        )
                                                    });
                                                    ui.ctx().request_repaint();
                                                }
                                                if icon_button(
                                                    ui,
                                                    VecIcon::Quote,
                                                    22.0,
                                                    pal.text_muted,
                                                    pal.hover,
                                                    "引用到输入框",
                                                )
                                                .clicked()
                                                {
                                                    actions.push(PageAction::QuoteText(
                                                        main_text.to_owned(),
                                                    ));
                                                }
                                                if icon_button(
                                                    ui,
                                                    VecIcon::SideAsk,
                                                    22.0,
                                                    pal.text_muted,
                                                    pal.hover,
                                                    "侧边提问",
                                                )
                                                .clicked()
                                                {
                                                    actions.push(PageAction::SideAsk(format!(
                                                        "解释这段回复：{}",
                                                        main_text
                                                            .chars()
                                                            .take(240)
                                                            .collect::<String>()
                                                    )));
                                                }
                                            });
                                        }
                                    });
                                }
                                ChatEntryKind::Thought => {
                                    let open = view.expanded_thoughts.contains(&entry.id);
                                    if quiet_disclosure_row(ui, col_w, None, "已思考", open, pal)
                                        .clicked()
                                    {
                                        if open {
                                            view.expanded_thoughts.remove(&entry.id);
                                        } else {
                                            view.expanded_thoughts.insert(entry.id);
                                        }
                                    }
                                    if open {
                                        ui.add_space(-4.0);
                                        egui::Frame::NONE
                                            .inner_margin(Margin {
                                                left: 12,
                                                right: 4,
                                                top: 4,
                                                bottom: 4,
                                            })
                                            .show(ui, |ui| {
                                                let resp = ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&entry.text)
                                                            .size((font_size - 1.1).max(11.4))
                                                            .color(pal.text_secondary),
                                                    )
                                                    .selectable(true)
                                                    .wrap(),
                                                );
                                                ui.painter().line_segment(
                                                    [
                                                        egui::Pos2::new(
                                                            resp.rect.left() - 10.0,
                                                            resp.rect.top(),
                                                        ),
                                                        egui::Pos2::new(
                                                            resp.rect.left() - 10.0,
                                                            resp.rect.bottom(),
                                                        ),
                                                    ],
                                                    Stroke::new(2.0, pal.border_strong),
                                                );
                                            });
                                    }
                                }
                                ChatEntryKind::Notice { is_error } => {
                                    let col = if *is_error { pal.del } else { pal.text_muted };
                                    ui.label(RichText::new(&entry.text).size(11.8).color(col));
                                }
                                ChatEntryKind::Tool(_) => {}
                            },
                        }
                        let measured_h = (ui.cursor().top() - block_top - 12.0).max(0.0);
                        view.block_heights.insert(cache_key, measured_h);
                    }
                    if snap.busy {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 7.0;
                            let (dr, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                            paint_pixel_loader(
                                ui.painter(),
                                dr.center(),
                                11.0,
                                ui.ctx().input(|i| i.time),
                                pal.accent,
                            );
                            ui.label(RichText::new("正在生成…").size(12.0).color(pal.text_muted));
                        });
                        ui.ctx()
                            .request_repaint_after(std::time::Duration::from_millis(90));
                    } else if snap.external_busy {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 7.0;
                            let (dr, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                            paint_pixel_loader(
                                ui.painter(),
                                dr.center(),
                                11.0,
                                ui.ctx().input(|i| i.time),
                                pal.accent,
                            );
                            ui.label(
                                RichText::new("正在其他端运行，实时同步最新进展…")
                                    .size(12.0)
                                    .color(pal.text_muted),
                            );
                        });
                        ui.ctx()
                            .request_repaint_after(std::time::Duration::from_millis(90));
                    }
                    ui.add_space(16.0);
                });
            });
        });
}

#[allow(clippy::too_many_arguments)]
pub fn render_skills_page(
    ui: &mut Ui,
    items: &[ConfigAssetItem],
    search: &mut String,
    selected: &mut Option<usize>,
    pal: &Palette,
    actions: &mut Vec<PageAction>,
) {
    ScrollArea::vertical()
        .id_salt("skills-scroll")
        .show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(Margin::symmetric(28, 22))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("技能与配置资产")
                                    .size(20.0)
                                    .strong()
                                    .color(pal.text_emphasis),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "共 {} 项（SKILL.md / 规则 / Hook / MCP）",
                                    items.len()
                                ))
                                .size(12.0)
                                .color(pal.text_muted),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(
                                ui,
                                VecIcon::Refresh,
                                28.0,
                                pal.text_secondary,
                                pal.hover,
                                "刷新",
                            )
                            .clicked()
                            {
                                actions.push(PageAction::RefreshSkills);
                            }
                        });
                    });
                    ui.add_space(10.0);
                    ui.add(
                        egui::TextEdit::singleline(search)
                            .hint_text("搜索技能名称、描述或来源…")
                            .desired_width(340.0),
                    );
                    ui.add_space(10.0);
                    let q = search.trim().to_ascii_lowercase();
                    for (i, it) in items.iter().enumerate() {
                        if !q.is_empty()
                            && !it.title.to_ascii_lowercase().contains(&q)
                            && !it.subtitle.to_ascii_lowercase().contains(&q)
                            && !it.source.to_ascii_lowercase().contains(&q)
                        {
                            continue;
                        }
                        let act = *selected == Some(i);
                        egui::Frame::NONE
                            .fill(if act {
                                pal.surface_tertiary
                            } else {
                                pal.surface_secondary
                            })
                            .stroke(Stroke::new(1.0, pal.border))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(12, 9))
                            .show(ui, |ui| {
                                let resp = ui
                                    .horizontal(|ui| {
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{} · {}",
                                                        it.kind, it.source
                                                    ))
                                                    .size(11.0)
                                                    .color(pal.text_muted),
                                                );
                                                ui.with_layout(
                                                    Layout::top_down(Align::LEFT),
                                                    |ui| {
                                                        ui.label(
                                                            RichText::new(&it.title)
                                                                .size(13.0)
                                                                .strong()
                                                                .color(pal.text_emphasis),
                                                        );
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(&it.subtitle)
                                                                    .size(11.6)
                                                                    .color(pal.text_muted),
                                                            )
                                                            .wrap(),
                                                        );
                                                    },
                                                );
                                            },
                                        );
                                    })
                                    .response
                                    .interact(Sense::click());
                                if resp.clicked() {
                                    *selected = if act { None } else { Some(i) };
                                }
                                if act && !it.preview_text.is_empty() {
                                    ui.separator();
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&it.preview_text)
                                                .monospace()
                                                .size(11.2)
                                                .color(pal.text_secondary),
                                        )
                                        .selectable(true)
                                        .wrap(),
                                    );
                                }
                            });
                        ui.add_space(4.0);
                    }
                });
        });
}

pub fn render_review_page(
    ui: &mut Ui,
    report: Option<&GitReviewReport>,
    pal: &Palette,
    actions: &mut Vec<PageAction>,
) {
    ScrollArea::vertical()
        .id_salt("review-scroll")
        .show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(Margin::symmetric(28, 22))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("代码审查（Git Diff）")
                                    .size(20.0)
                                    .strong()
                                    .color(pal.text_emphasis),
                            );
                            if let Some(r) = report {
                                ui.label(
                                    RichText::new(format!(
                                        "{} · 分支 {} · {} 个变动文件",
                                        r.cwd,
                                        r.branch,
                                        r.files.len()
                                    ))
                                    .size(12.0)
                                    .color(pal.text_muted),
                                );
                            }
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(
                                ui,
                                VecIcon::Refresh,
                                28.0,
                                pal.text_secondary,
                                pal.hover,
                                "刷新 Diff",
                            )
                            .clicked()
                            {
                                actions.push(PageAction::RefreshReview);
                            }
                        });
                    });
                    ui.add_space(10.0);
                    let Some(r) = report else {
                        ui.label(RichText::new("正在读取 Git 状态…").color(pal.text_muted));
                        return;
                    };
                    if !r.is_repo {
                        ui.label(
                            RichText::new("当前工作目录不是 Git 仓库。").color(pal.text_muted),
                        );
                        return;
                    }
                    if r.files.is_empty() {
                        ui.label(
                            RichText::new("工作区干净，暂无未提交改动。").color(pal.text_muted),
                        );
                        return;
                    }
                    for f in &r.files {
                        egui::Frame::NONE
                            .fill(pal.surface_secondary)
                            .stroke(Stroke::new(1.0, pal.border))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(12, 8))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(&f.status)
                                            .monospace()
                                            .size(11.4)
                                            .color(pal.accent),
                                    );
                                    ui.label(
                                        RichText::new(&f.path)
                                            .size(12.6)
                                            .strong()
                                            .color(pal.text_emphasis),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(
                                            RichText::new(format!("-{}", f.removed))
                                                .size(11.4)
                                                .color(pal.del),
                                        );
                                        ui.label(
                                            RichText::new(format!("+{}", f.added))
                                                .size(11.4)
                                                .color(pal.add),
                                        );
                                    });
                                });
                            });
                        ui.add_space(3.0);
                    }
                    if !r.diff.is_empty() {
                        ui.add_space(8.0);
                        egui::Frame::NONE
                            .fill(pal.code_bg)
                            .stroke(Stroke::new(1.0, pal.border))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(10, 8))
                            .show(ui, |ui| {
                                for line in r.diff.lines().take(260) {
                                    let (col, bg) = if line.starts_with('+')
                                        && !line.starts_with("+++")
                                    {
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
                                            ui.label(
                                                RichText::new(line)
                                                    .monospace()
                                                    .size(11.2)
                                                    .color(col),
                                            );
                                        });
                                    } else {
                                        ui.label(
                                            RichText::new(line).monospace().size(11.2).color(col),
                                        );
                                    }
                                }
                            });
                    }
                });
        });
}

struct MarketSectionSpec {
    id: &'static str,
    title: &'static str,
    subtitle: &'static str,
}

const MARKET_SECTIONS: &[MarketSectionSpec] = &[
    MarketSectionSpec {
        id: "Google Workspace",
        title: "Google Workspace",
        subtitle: "连接到 Google Workspace，包括 Google 文档、表格、幻灯片、云端硬盘、日历和 Gmail。",
    },
    MarketSectionSpec {
        id: "使用 Google 构建",
        title: "使用 Google 构建",
        subtitle: "基于 Google 开发者平台进行构建，涵盖 Android、Chrome、Gemini 与 Google Cloud。",
    },
    MarketSectionSpec {
        id: "科学研究",
        title: "科学研究",
        subtitle: "覆盖化学、地球科学、基因组学、质谱、结构生物学与学术文献深度审阅。",
    },
    MarketSectionSpec {
        id: "机器人与 3D 仿真",
        title: "机器人与 3D 仿真",
        subtitle: "涵盖机器人设计、运动规划、MuJoCo 仿真、CAD 建模与 Blender 渲染。",
    },
    MarketSectionSpec {
        id: "开发工具",
        title: "开发工具",
        subtitle: "代码协作、测试、API 与工程自动化合作伙伴插件。",
    },
    MarketSectionSpec {
        id: "云服务",
        title: "云服务",
        subtitle: "云计算、部署托管、容器与基础设施扩展。",
    },
    MarketSectionSpec {
        id: "数据库与搜索",
        title: "数据库与搜索",
        subtitle: "关系型/NoSQL 数据库、向量检索与数据分析集成。",
    },
    MarketSectionSpec {
        id: "设计与创意",
        title: "设计与创意",
        subtitle: "UI/UX 设计、图像/视频生成与内容创作工具。",
    },
    MarketSectionSpec {
        id: "安全与合规",
        title: "安全与合规",
        subtitle: "身份认证、权限管理、代码审计与安全合规插件。",
    },
    MarketSectionSpec {
        id: "效率与协作",
        title: "效率与协作",
        subtitle: "文档、邮件、项目管理、营销与业务流程连接器。",
    },
    MarketSectionSpec {
        id: "观测与运维",
        title: "观测与运维",
        subtitle: "日志、指标、链路追踪、报错监控与可观测性平台。",
    },
];

pub const MARKET_CATEGORIES: &[&str] = &[
    "全部",
    "Google Workspace",
    "使用 Google 构建",
    "科学研究",
    "机器人与 3D 仿真",
    "开发工具",
    "云服务",
    "设计与创意",
    "数据库与搜索",
    "安全与合规",
    "效率与协作",
    "观测与运维",
];

fn workspace_display_name<'a>(name: &str, fallback: &'a str) -> &'a str {
    match name {
        "gdrive" => "Google 云端硬盘",
        "gsheets" => "Google 表格",
        "gdocs" => "Google 文档",
        "gmail" => "Gmail",
        "gcalendar" => "Google 日历",
        "gslides" => "Google 幻灯片",
        _ => fallback,
    }
}

fn section_sort_rank(name: &str) -> usize {
    match name {
        // Google Workspace bundle order matching Antigravity Desktop
        "gdrive" => 0,
        "gsheets" => 1,
        "gdocs" => 2,
        "gmail" => 3,
        "gcalendar" => 4,
        "gslides" => 5,
        // Build with Google top featured order matching Antigravity Desktop
        "chrome-devtools-plugin" => 0,
        "gemini-api" => 1,
        "android-cli-plugin" => 2,
        "google-antigravity-sdk" => 3,
        "firebase" => 4,
        "google-cloud-developer" => 5,
        "google-developer-knowledge" => 6,
        "modern-web-guidance-plugin" => 7,
        "flutter" => 8,
        "stitch" => 9,
        _ => 100,
    }
}

pub fn classify_market_plugin(
    mp: &MarketplacePlugin,
    raw_cats: &BTreeMap<String, String>,
) -> &'static str {
    if mp.marketplace == "antigravity-plugins-official" {
        return match mp.name.as_str() {
            "gdrive" | "gdocs" | "gsheets" | "gslides" | "gcalendar" | "gmail" => {
                "Google Workspace"
            }
            "science-overview"
            | "scientific-literature"
            | "chemistry"
            | "earth-science"
            | "genomics"
            | "mass-spectrometry"
            | "structural-biology"
            | "deep-review" => "科学研究",
            "robotics-overview"
            | "robotics-hardware-design"
            | "robotics-planning-and-control"
            | "robotics-simulation"
            | "human-robot-interaction"
            | "cad"
            | "blender" => "机器人与 3D 仿真",
            _ => "使用 Google 构建",
        };
    }
    let raw = raw_cats
        .get(&mp.name)
        .map(String::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    let hay = format!(
        "{raw} {} {}",
        mp.name.to_ascii_lowercase(),
        mp.description.to_ascii_lowercase()
    );
    if hay.contains("security")
        || hay.contains("auth")
        || hay.contains("identity")
        || hay.contains("iam")
    {
        "安全与合规"
    } else if hay.contains("design")
        || hay.contains("canva")
        || hay.contains("stitch")
        || hay.contains("figma")
        || hay.contains("media")
        || hay.contains("video")
    {
        "设计与创意"
    } else if hay.contains("database")
        || hay.contains("postgres")
        || hay.contains("mongo")
        || hay.contains("redis")
        || hay.contains("search")
        || hay.contains("algolia")
        || hay.contains("aiven")
        || hay.contains("sql")
        || hay.contains("supabase")
    {
        "数据库与搜索"
    } else if hay.contains("observab")
        || hay.contains("monitor")
        || hay.contains("sentry")
        || hay.contains("datadog")
        || hay.contains("trace")
        || hay.contains("log")
    {
        "观测与运维"
    } else if hay.contains("cloud")
        || hay.contains("cloudflare")
        || hay.contains("vercel")
        || hay.contains("aws")
        || hay.contains("gcp")
        || hay.contains("deploy")
        || hay.contains("docker")
        || hay.contains("kuber")
    {
        "云服务"
    } else if hay.contains("calendar")
        || hay.contains("gmail")
        || hay.contains("docs")
        || hay.contains("sheets")
        || hay.contains("slides")
        || hay.contains("drive")
        || hay.contains("slack")
        || hay.contains("notion")
        || hay.contains("linear")
        || hay.contains("productiv")
        || hay.contains("marketing")
        || hay.contains("stripe")
        || hay.contains("legal")
    {
        "效率与协作"
    } else {
        "开发工具"
    }
}

fn brand_for_plugin(name: &str) -> Option<BrandIcon> {
    let low = name.to_ascii_lowercase();
    if low.contains("github") {
        Some(BrandIcon::GitHub)
    } else if low.contains("gdrive") || low == "drive" {
        Some(BrandIcon::GDrive)
    } else if low.contains("exa") {
        Some(BrandIcon::Exa)
    } else if low.contains("gemini") {
        Some(BrandIcon::Gemini)
    } else if low.contains("chrome") || low.contains("browser") {
        Some(BrandIcon::Chrome)
    } else if low.contains("antigravity") {
        Some(BrandIcon::Antigravity)
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PluginDetailTab {
    #[default]
    Overview,
    Account,
    Skills,
    Mcp,
    Permissions,
}

#[derive(Debug, Clone, Default)]
pub struct PluginDetailMeta {
    pub plugin_name: String,
    pub install_dir: Option<String>,
    /// `(slug, description, skill_md_path)`
    pub skills: Vec<(String, String, String)>,
    /// `(server_name, transport, url_or_command)` — never stores env/header secrets.
    pub mcp_servers: Vec<(String, String, String)>,
    pub rules: Vec<String>,
    pub hooks: Vec<String>,
}

fn parse_skill_frontmatter(path: &std::path::Path, fallback_name: &str) -> (String, String) {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return (fallback_name.to_owned(), String::new());
    };
    let mut name = fallback_name.to_owned();
    let mut desc = String::new();
    let mut in_fm = false;
    let mut collecting_desc = false;
    for (idx, line) in raw.lines().enumerate() {
        let t = line.trim();
        if idx == 0 && t == "---" {
            in_fm = true;
            continue;
        }
        if !in_fm {
            break;
        }
        if t == "---" {
            break;
        }
        if let Some(rest) = line.strip_prefix("name:") {
            let v = rest.trim().trim_matches('"').trim_matches('\'');
            if !v.is_empty() {
                name = v.to_owned();
            }
            collecting_desc = false;
        } else if let Some(rest) = line.strip_prefix("description:") {
            let v = rest.trim().trim_matches('"').trim_matches('\'');
            if matches!(v, ">" | "|" | ">-" | "|-") {
                collecting_desc = true;
            } else {
                desc = v.to_owned();
                collecting_desc = false;
            }
        } else if collecting_desc && (line.starts_with(' ') || line.starts_with('\t')) {
            if !desc.is_empty() {
                desc.push(' ');
            }
            desc.push_str(t);
        } else if !t.is_empty() && !line.starts_with(' ') && !line.starts_with('\t') {
            collecting_desc = false;
        }
    }
    (name, desc)
}

/// Reads non-secret local metadata (`skills/*/SKILL.md`, `mcp.json`, `rules/`, `hooks/`)
/// for an installed or cached plugin directory.
#[must_use]
pub fn load_plugin_detail_meta(
    name: &str,
    install_path: Option<&str>,
    _marketplace: Option<&str>,
) -> PluginDetailMeta {
    let mut meta = PluginDetailMeta {
        plugin_name: name.to_owned(),
        ..PluginDetailMeta::default()
    };
    let mut candidates = Vec::new();
    if let Some(p) = install_path.filter(|s| !s.is_empty()) {
        candidates.push(std::path::PathBuf::from(p));
    }

    let Some(root) = candidates.into_iter().find(|p| p.is_dir()) else {
        return meta;
    };
    meta.install_dir = Some(root.to_string_lossy().into_owned());

    let skills_dir = root.join("skills");
    if let Ok(entries) = std::fs::read_dir(skills_dir) {
        for ent in entries.flatten() {
            let sd = ent.path();
            let sm = sd.join("SKILL.md");
            if sm.is_file() {
                let fallback = ent.file_name().to_string_lossy().into_owned();
                let (slug, desc) = parse_skill_frontmatter(&sm, &fallback);
                meta.skills
                    .push((slug, desc, sm.to_string_lossy().into_owned()));
            }
        }
        meta.skills.sort_by(|a, b| a.0.cmp(&b.0));
    }

    for mf in ["mcp.json", "mcp_config.json", ".mcp.json"] {
        let p = root.join(mf);
        let Ok(bytes) = std::fs::read(&p) else {
            continue;
        };
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            continue;
        };
        if let Some(servers) = v.get("mcpServers").and_then(serde_json::Value::as_object) {
            for (sname, cfg) in servers {
                if meta.mcp_servers.iter().any(|x| &x.0 == sname) {
                    continue;
                }
                let transport = cfg
                    .get("type")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        if cfg.get("serverUrl").is_some() || cfg.get("url").is_some() {
                            "streamable-http".to_owned()
                        } else {
                            "stdio".to_owned()
                        }
                    });
                let target = cfg
                    .get("url")
                    .or_else(|| cfg.get("serverUrl"))
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned)
                    .or_else(|| {
                        cfg.get("command")
                            .and_then(serde_json::Value::as_str)
                            .map(|c| {
                                std::path::Path::new(c)
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or(c)
                                    .to_owned()
                            })
                    })
                    .unwrap_or_default();
                meta.mcp_servers.push((sname.clone(), transport, target));
            }
        }
    }

    let rules_dir = root.join("rules");
    if let Ok(entries) = std::fs::read_dir(rules_dir) {
        for ent in entries.flatten() {
            if ent.path().is_file() {
                meta.rules
                    .push(ent.file_name().to_string_lossy().into_owned());
            }
        }
        meta.rules.sort();
    }

    let hooks_file = root.join("hooks/hooks.json");
    if let Ok(bytes) = std::fs::read(hooks_file)
        && let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes)
        && let Some(obj) = v.get("hooks").and_then(serde_json::Value::as_object)
    {
        for k in obj.keys() {
            meta.hooks.push(k.clone());
        }
        meta.hooks.sort();
    }
    meta
}

fn draw_plugin_logo_slot(
    ui: &mut Ui,
    id: &str,
    logo_path: Option<&str>,
    size: f32,
    icons: &mut IconStore,
    pal: &Palette,
) {
    let dark = pal.is_dark();
    if logo_path.is_some() {
        icons.draw_plugin_or_fallback(ui, logo_path, size, VecIcon::Plugins, pal.text_muted);
    } else if let Some(b) = brand_for_plugin(id) {
        icons.draw_brand(ui, b, size, dark);
    } else {
        let (ir, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
        ui.painter().rect_filled(
            ir,
            CornerRadius::same((size * 0.25) as u8),
            pal.surface_secondary,
        );
        paint_icon(
            ui.painter(),
            ir.shrink(size * 0.24),
            VecIcon::Plugins,
            pal.text_muted,
        );
    }
}

struct PluginCardData<'a> {
    id: &'a str,
    title: &'a str,
    description: &'a str,
    logo_path: Option<&'a str>,
    install_spec: Option<&'a str>,
    installed_state: Option<bool>, // None = not installed, Some(enabled) = installed
}

fn render_plugin_card(
    ui: &mut Ui,
    card: &PluginCardData<'_>,
    card_w: f32,
    icons: &mut IconStore,
    pal: &Palette,
    open_detail: &mut Option<String>,
    actions: &mut Vec<PageAction>,
) {
    let card_h = 68.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
    let hovered = ui.rect_contains_pointer(rect);
    if hovered {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(12), pal.hover);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let mut inner = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(Vec2::new(10.0, 10.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    inner.spacing_mut().item_spacing.x = 12.0;

    draw_plugin_logo_slot(&mut inner, card.id, card.logo_path, 38.0, icons, pal);

    let mut action_btn_rect = Rect::NOTHING;
    let mut action_clicked = false;
    inner.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if let Some(enabled) = card.installed_state {
            let btn = icon_button(
                ui,
                VecIcon::MoreVert,
                28.0,
                pal.text_secondary,
                pal.active,
                "管理插件",
            );
            action_btn_rect = btn.rect;
            if btn.clicked() {
                action_clicked = true;
            }
            egui::Popup::menu(&btn).show(|ui| {
                ui.set_min_width(116.0);
                let toggle_lbl = if enabled { "停用" } else { "启用" };
                if ui.button(toggle_lbl).clicked() {
                    actions.push(PageAction::TogglePlugin {
                        name: card.id.to_owned(),
                        enabled: !enabled,
                    });
                }
                if ui.button(RichText::new("卸载").color(pal.del)).clicked() {
                    actions.push(PageAction::UninstallPlugin(card.id.to_owned()));
                }
            });
        } else if let Some(spec) = card.install_spec {
            let btn = icon_button(
                ui,
                VecIcon::Plus,
                28.0,
                pal.text_secondary,
                pal.active,
                "安装插件",
            );
            action_btn_rect = btn.rect;
            if btn.clicked() {
                action_clicked = true;
                actions.push(PageAction::InstallPlugin(spec.to_owned()));
            }
        }

        ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
            ui.set_width(ui.available_width().max(40.0));
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.add(
                    egui::Label::new(strong_text(card.title, 13.4, pal.text_emphasis)).truncate(),
                );
                if card.installed_state == Some(false) {
                    egui::Frame::NONE
                        .fill(pal.surface_tertiary)
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(5, 1))
                        .show(ui, |ui| {
                            ui.label(RichText::new("已停用").size(10.0).color(pal.text_muted));
                        });
                }
            });
            ui.add(
                egui::Label::new(
                    RichText::new(card.description)
                        .size(11.8)
                        .color(pal.text_muted),
                )
                .truncate(),
            );
        });
    });

    let clicked_action_area = resp
        .interact_pointer_pos()
        .is_some_and(|p| action_btn_rect.contains(p));
    if resp.clicked() && !action_clicked && !clicked_action_area {
        *open_detail = Some(card.id.to_owned());
    }
}

#[allow(clippy::too_many_arguments)]
fn render_plugin_detail_page(
    ui: &mut Ui,
    plugin_id: &str,
    inst: Option<&PluginItem>,
    mp: Option<&MarketplacePlugin>,
    meta: &PluginDetailMeta,
    cached_logos: &BTreeMap<String, String>,
    detail_tab: &mut PluginDetailTab,
    cmds_open: &mut bool,
    selected_plugin: &mut Option<String>,
    icons: &mut IconStore,
    pal: &Palette,
    actions: &mut Vec<PageAction>,
) {
    let raw_title = inst
        .map(|p| p.display_name.as_str())
        .or_else(|| mp.map(|m| m.display_name.as_str()))
        .unwrap_or(plugin_id);
    let title = workspace_display_name(plugin_id, raw_title);
    let desc = inst
        .map(|p| p.description.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| mp.map(|m| m.description.as_str()))
        .unwrap_or("暂无描述");
    let logo_path = inst
        .and_then(|p| p.logo_path.as_deref())
        .or_else(|| cached_logos.get(plugin_id).map(String::as_str));
    let suggested = inst
        .map(|p| p.suggested_prompts.as_slice())
        .filter(|s| !s.is_empty())
        .or_else(|| mp.map(|m| m.suggested_prompts.as_slice()))
        .unwrap_or(&[]);
    let homepage = inst
        .map(|p| p.homepage.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("");
    let version = inst
        .map(|p| p.version.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| mp.map(|m| m.version.as_str()))
        .unwrap_or("");
    let author = mp.map(|m| m.author.as_str()).unwrap_or("");
    let has_remote_mcp = meta.mcp_servers.iter().any(|(_, t, u)| {
        t.contains("http") || u.starts_with("https://") || u.starts_with("http://")
    });

    if logo_path.is_none()
        && brand_for_plugin(plugin_id).is_none()
        && let Some(url) = mp.and_then(|m| m.logo_url.as_deref())
        && url.starts_with("https://")
    {
        actions.push(PageAction::FetchPluginLogo {
            name: plugin_id.to_owned(),
            url: url.to_owned(),
        });
    }

    // Breadcrumb row ("插件 / canva")
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let back = ui.add(
            egui::Button::new(RichText::new("插件").size(12.6).color(pal.text_muted)).frame(false),
        );
        if back.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if back.clicked() {
            *selected_plugin = None;
        }
        ui.label(RichText::new("/").size(12.4).color(pal.text_muted));
        ui.label(RichText::new(plugin_id).size(12.6).color(pal.text_emphasis));
    });

    ui.add_space(22.0);

    // Hero header: large logo + title + "✓ 已添加" pill & "⋮" menu (or "+ 添加")
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        draw_plugin_logo_slot(ui, plugin_id, logo_path, 48.0, icons, pal);
        ui.label(strong_text(title, 20.0, pal.text_emphasis));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if let Some(p) = inst {
                let menu_btn = icon_button(
                    ui,
                    VecIcon::MoreVert,
                    28.0,
                    pal.text_secondary,
                    pal.hover,
                    "管理插件",
                );
                egui::Popup::menu(&menu_btn).show(|ui| {
                    ui.set_min_width(120.0);
                    let lbl = if p.enabled { "停用" } else { "启用" };
                    if ui.button(lbl).clicked() {
                        actions.push(PageAction::TogglePlugin {
                            name: p.name.clone(),
                            enabled: !p.enabled,
                        });
                    }
                    if ui.button(RichText::new("卸载").color(pal.del)).clicked() {
                        actions.push(PageAction::UninstallPlugin(p.name.clone()));
                    }
                });
                egui::Frame::NONE
                    .fill(pal.surface_secondary)
                    .stroke(Stroke::new(1.0, pal.border))
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(Margin::symmetric(12, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            if p.enabled {
                                let (cr, _) =
                                    ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                                paint_icon(ui.painter(), cr, VecIcon::Check, pal.text_secondary);
                                ui.label(
                                    RichText::new("已添加").size(12.0).color(pal.text_secondary),
                                );
                            } else {
                                ui.label(RichText::new("已停用").size(12.0).color(pal.text_muted));
                            }
                        });
                    });
            } else if let Some(m) = mp {
                let spec = if m.install_spec.is_empty() {
                    m.name.clone()
                } else {
                    m.install_spec.clone()
                };
                if ui
                    .add(
                        egui::Button::new(strong_text("+ 添加", 12.2, egui::Color32::WHITE))
                            .fill(pal.accent)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(14))
                            .min_size(Vec2::new(72.0, 28.0)),
                    )
                    .clicked()
                {
                    actions.push(PageAction::InstallPlugin(spec));
                }
            }
        });
    });

    ui.add_space(16.0);
    ui.add(egui::Label::new(RichText::new(desc).size(13.0).color(pal.text_secondary)).wrap());

    // Subtle amber notice for remote HTTP MCP plugins (matches Antigravity visual layout honestly)
    if has_remote_mcp && inst.is_some() {
        ui.add_space(18.0);
        let warn_bg =
            egui::Color32::from_rgba_unmultiplied(pal.warn.r(), pal.warn.g(), pal.warn.b(), 18);
        let warn_border =
            egui::Color32::from_rgba_unmultiplied(pal.warn.r(), pal.warn.g(), pal.warn.b(), 95);
        egui::Frame::NONE
            .fill(warn_bg)
            .stroke(Stroke::new(1.0, warn_border))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(16, 12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let (ir, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                    paint_icon(ui.painter(), ir, VecIcon::AlertTriangle, pal.warn);
                    ui.label(
                        RichText::new("远程 MCP 服务可能需要在首次调用时完成账号授权")
                            .size(12.6)
                            .color(pal.text),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("前往“账号”")
                                        .size(12.0)
                                        .color(pal.text_emphasis),
                                )
                                .fill(pal.surface_tertiary)
                                .stroke(Stroke::new(1.0, pal.border))
                                .corner_radius(CornerRadius::same(14))
                                .min_size(Vec2::new(82.0, 28.0)),
                            )
                            .clicked()
                        {
                            *detail_tab = PluginDetailTab::Account;
                        }
                    });
                });
            });
    }

    // Clickable suggested prompts box
    if !suggested.is_empty() {
        ui.add_space(18.0);
        egui::Frame::NONE
            .fill(pal.surface_secondary)
            .stroke(Stroke::new(1.0, pal.border))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(6))
            .show(ui, |ui| {
                for prompt in suggested.iter().take(4) {
                    let row_w = ui.available_width().max(120.0);
                    let (rr, rresp) =
                        ui.allocate_exact_size(Vec2::new(row_w, 38.0), Sense::click());
                    if rresp.hovered() {
                        ui.painter()
                            .rect_filled(rr, CornerRadius::same(8), pal.hover);
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    let mut rc = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(rr.shrink2(Vec2::new(10.0, 0.0)))
                            .layout(Layout::left_to_right(Align::Center)),
                    );
                    rc.spacing_mut().item_spacing.x = 10.0;
                    draw_plugin_logo_slot(&mut rc, plugin_id, logo_path, 18.0, icons, pal);
                    rc.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if rresp.hovered() {
                            let (ar, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                            paint_icon(ui.painter(), ar, VecIcon::ArrowRight, pal.text_muted);
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add(
                                egui::Label::new(RichText::new(prompt).size(12.8).color(pal.text))
                                    .truncate(),
                            );
                        });
                    });
                    if rresp.clicked() {
                        actions.push(PageAction::UseSuggestedPrompt(prompt.clone()));
                    }
                }
            });
    }

    ui.add_space(20.0);

    // 5 pill tabs matching Antigravity Desktop: 概览 | 账号 ● | 技能 | MCP | 权限
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (tab, lbl, dot) in [
            (PluginDetailTab::Overview, "概览", false),
            (PluginDetailTab::Account, "账号", has_remote_mcp),
            (PluginDetailTab::Skills, "技能", false),
            (PluginDetailTab::Mcp, "MCP", false),
            (PluginDetailTab::Permissions, "权限", false),
        ] {
            let act = *detail_tab == tab;
            let (tr, tresp) = ui.allocate_exact_size(
                Vec2::new(if dot { 64.0 } else { 52.0 }, 30.0),
                Sense::click(),
            );
            if act {
                ui.painter()
                    .rect_filled(tr, CornerRadius::same(15), pal.surface_tertiary);
            } else if tresp.hovered() {
                ui.painter()
                    .rect_filled(tr, CornerRadius::same(15), pal.hover);
            }
            if tresp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let fg = if act {
                pal.text_emphasis
            } else {
                pal.text_muted
            };
            let g = ui
                .painter()
                .layout_no_wrap(lbl.to_owned(), FontId::proportional(12.6), fg);
            let tx = tr.center().x - g.size().x * 0.5 - if dot { 4.0 } else { 0.0 };
            ui.painter()
                .galley(Pos2::new(tx, tr.center().y - g.size().y * 0.5), g, fg);
            if dot {
                ui.painter().circle_filled(
                    Pos2::new(tr.right() - 13.0, tr.center().y),
                    3.0,
                    pal.warn,
                );
            }
            if tresp.clicked() {
                *detail_tab = tab;
            }
        }
    });

    ui.add_space(16.0);

    match *detail_tab {
        PluginDetailTab::Overview => {
            // Collapsible "命令 <N> ⌄" section
            if !meta.skills.is_empty() {
                let hdr_resp = ui
                    .horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.label(strong_text("命令", 13.6, pal.text_emphasis));
                        egui::Frame::NONE
                            .fill(pal.surface_tertiary)
                            .corner_radius(CornerRadius::same(9))
                            .inner_margin(Margin::symmetric(6, 1))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!("{}", meta.skills.len()))
                                        .size(10.6)
                                        .color(pal.text_muted),
                                );
                            });
                        let (cr, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                        paint_icon(
                            ui.painter(),
                            cr,
                            if *cmds_open {
                                VecIcon::ChevronDown
                            } else {
                                VecIcon::ChevronRight
                            },
                            pal.text_muted,
                        );
                    })
                    .response
                    .interact(Sense::click());
                if hdr_resp.clicked() {
                    *cmds_open = !*cmds_open;
                }
                if *cmds_open {
                    ui.add_space(8.0);
                    for (slug, sdesc, sm_path) in &meta.skills {
                        let rw = ui.available_width().max(120.0);
                        let (rr, rresp) =
                            ui.allocate_exact_size(Vec2::new(rw, 28.0), Sense::click());
                        if rresp.hovered() {
                            ui.painter()
                                .rect_filled(rr, CornerRadius::same(6), pal.hover);
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        let mut rc = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(rr.shrink2(Vec2::new(6.0, 0.0)))
                                .layout(Layout::left_to_right(Align::Center)),
                        );
                        rc.spacing_mut().item_spacing.x = 10.0;
                        rc.label(strong_text(format!("/{slug}"), 12.6, pal.text_emphasis));
                        rc.add(
                            egui::Label::new(RichText::new(sdesc).size(12.2).color(pal.text_muted))
                                .truncate(),
                        );
                        if rresp.on_hover_text("点击在右侧打开 SKILL.md").clicked() {
                            actions.push(PageAction::OpenFile(sm_path.clone()));
                        }
                    }
                }
                ui.add_space(16.0);
            }

            // Compact metadata line
            let mut bits = Vec::new();
            if !version.is_empty() {
                bits.push(format!("版本 v{version}"));
            }
            if !author.is_empty() {
                bits.push(format!("作者 {author}"));
            }
            if !meta.mcp_servers.is_empty() {
                bits.push(format!("{} 个 MCP 服务", meta.mcp_servers.len()));
            }
            if !meta.rules.is_empty() {
                bits.push(format!("{} 条规则", meta.rules.len()));
            }
            if !meta.hooks.is_empty() {
                bits.push(format!("{} 个 Hook", meta.hooks.len()));
            }
            if !bits.is_empty() {
                ui.label(
                    RichText::new(bits.join("  ·  "))
                        .size(11.6)
                        .color(pal.text_muted),
                );
            }
            if !homepage.is_empty() {
                ui.add_space(6.0);
                if ui
                    .link(RichText::new(homepage).size(11.8).color(pal.accent))
                    .clicked()
                {
                    actions.push(PageAction::OpenUrl(homepage.to_owned()));
                }
            }
        }
        PluginDetailTab::Account => {
            egui::Frame::NONE
                .fill(pal.surface_secondary)
                .stroke(Stroke::new(1.0, pal.border))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::symmetric(16, 14))
                .show(ui, |ui| {
                    let status_txt = match inst {
                        Some(p) if p.enabled => "已安装 · 已启用",
                        Some(_) => "已安装 · 已停用",
                        None => "未安装",
                    };
                    ui.label(strong_text(status_txt, 13.4, pal.text_emphasis));
                    ui.add_space(6.0);
                    if has_remote_mcp {
                        ui.add(
                            egui::Label::new(
                                RichText::new(
                                    "该插件连接远程 HTTP MCP 服务。若首次调用提示未登录，请通过 Antigravity 官方授权流程或在插件官网完成连接；本壳不会读取或展示任何凭证令牌。",
                                )
                                .size(12.2)
                                .color(pal.text_secondary),
                            )
                            .wrap(),
                        );
                    } else {
                        ui.label(
                            RichText::new("该插件使用本地资源或本地 MCP 进程，无需额外网页登录。")
                                .size(12.2)
                                .color(pal.text_secondary),
                        );
                    }
                    if !homepage.is_empty() {
                        ui.add_space(8.0);
                        if ui.button("打开插件官网 / 文档").clicked() {
                            actions.push(PageAction::OpenUrl(homepage.to_owned()));
                        }
                    }
                });
        }
        PluginDetailTab::Skills => {
            if meta.skills.is_empty() {
                ui.label(
                    RichText::new("当前本地目录未检测到 SKILL.md 技能定义。")
                        .size(12.4)
                        .color(pal.text_muted),
                );
            } else {
                for (slug, sdesc, sm_path) in &meta.skills {
                    egui::Frame::NONE
                        .fill(pal.surface_secondary)
                        .stroke(Stroke::new(1.0, pal.border))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(14, 10))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(strong_text(format!("/{slug}"), 13.0, pal.text_emphasis));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("打开 SKILL.md")
                                                    .size(11.4)
                                                    .color(pal.accent),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        actions.push(PageAction::OpenFile(sm_path.clone()));
                                    }
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("使用")
                                                    .size(11.4)
                                                    .color(pal.text_secondary),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        actions.push(PageAction::UseSuggestedPrompt(format!(
                                            "/{slug} "
                                        )));
                                    }
                                });
                            });
                            if !sdesc.is_empty() {
                                ui.add_space(4.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(sdesc).size(12.0).color(pal.text_secondary),
                                    )
                                    .wrap(),
                                );
                            }
                        });
                    ui.add_space(6.0);
                }
            }
        }
        PluginDetailTab::Mcp => {
            if meta.mcp_servers.is_empty() {
                ui.label(
                    RichText::new("未配置 MCP 服务器。")
                        .size(12.4)
                        .color(pal.text_muted),
                );
            } else {
                for (sname, transport, target) in &meta.mcp_servers {
                    egui::Frame::NONE
                        .fill(pal.surface_secondary)
                        .stroke(Stroke::new(1.0, pal.border))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(14, 10))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(strong_text(sname, 13.0, pal.text_emphasis));
                                egui::Frame::NONE
                                    .fill(pal.surface_tertiary)
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(Margin::symmetric(6, 1))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(transport)
                                                .monospace()
                                                .size(10.6)
                                                .color(pal.text_muted),
                                        );
                                    });
                            });
                            if !target.is_empty() {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(target)
                                        .monospace()
                                        .size(11.6)
                                        .color(pal.text_secondary),
                                );
                            }
                        });
                    ui.add_space(6.0);
                }
            }
        }
        PluginDetailTab::Permissions => {
            egui::Frame::NONE
                .fill(pal.surface_secondary)
                .stroke(Stroke::new(1.0, pal.border))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::symmetric(16, 14))
                .show(ui, |ui| {
                    ui.label(strong_text("组件与权限摘要", 13.4, pal.text_emphasis));
                    ui.add_space(8.0);
                    for (k, v) in [
                        ("技能命令", format!("{} 个", meta.skills.len())),
                        ("MCP 服务", format!("{} 个", meta.mcp_servers.len())),
                        ("规则文件", format!("{} 个", meta.rules.len())),
                        ("Hook 事件", format!("{} 个", meta.hooks.len())),
                    ] {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(k).size(12.2).color(pal.text_muted));
                            ui.label(RichText::new(v).size(12.2).color(pal.text));
                        });
                    }
                    if let Some(dir) = &meta.install_dir {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(format!("本地路径：{dir}"))
                                .monospace()
                                .size(11.2)
                                .color(pal.text_muted),
                        );
                    }
                });
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_plugins_page(
    ui: &mut Ui,
    installed: &[PluginItem],
    marketplace: &[MarketplacePlugin],
    market_cats: &BTreeMap<String, String>,
    cached_logos: &BTreeMap<String, String>,
    market_tab: &mut bool,
    filter_open: &mut bool,
    selected_cat: &mut String,
    search: &mut String,
    selected_plugin: &mut Option<String>,
    detail_tab: &mut PluginDetailTab,
    detail_cmds_open: &mut bool,
    detail_meta: Option<&PluginDetailMeta>,
    icons: &mut IconStore,
    pal: &Palette,
    actions: &mut Vec<PageAction>,
) {
    ScrollArea::vertical()
        .id_salt("plugins-scroll")
        .show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(Margin::symmetric(34, 24))
                .show(ui, |ui| {
                    let full_w = ui.available_width().max(260.0);
                    ui.set_max_width(full_w);

                    if let Some(pid) = selected_plugin.clone() {
                        let inst = installed.iter().find(|p| p.name == pid);
                        let mp = marketplace.iter().find(|m| m.name == pid);
                        let empty_meta = PluginDetailMeta::default();
                        let meta_ref = detail_meta
                            .filter(|m| m.plugin_name == pid)
                            .unwrap_or(&empty_meta);
                        render_plugin_detail_page(
                            ui,
                            &pid,
                            inst,
                            mp,
                            meta_ref,
                            cached_logos,
                            detail_tab,
                            detail_cmds_open,
                            selected_plugin,
                            icons,
                            pal,
                            actions,
                        );
                        return;
                    }

                    // Top bar: bold title left, refresh right (Claw Code has no remote marketplace)
                    ui.horizontal(|ui| {
                        ui.label(strong_text("插件", 20.0, pal.text_emphasis));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(
                                ui,
                                VecIcon::Refresh,
                                28.0,
                                pal.text_muted,
                                pal.hover,
                                "刷新插件",
                            )
                            .clicked()
                            {
                                actions.push(PageAction::RefreshPlugins);
                            }
                        });
                    });

                    ui.add_space(16.0);

                    // Full-width rounded search bar + circular filter icon button
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let filter_sz = 36.0;
                        let search_w = (ui.available_width() - filter_sz - 10.0).max(160.0);
                        egui::Frame::NONE
                            .fill(pal.surface_secondary)
                            .stroke(Stroke::new(1.0, pal.border))
                            .corner_radius(CornerRadius::same(18))
                            .inner_margin(Margin::symmetric(14, 0))
                            .show(ui, |ui| {
                                ui.set_min_height(filter_sz);
                                ui.set_max_height(filter_sz);
                                ui.set_width(search_w - 28.0);
                                ui.horizontal_centered(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    let (sr, _) =
                                        ui.allocate_exact_size(Vec2::splat(15.0), Sense::hover());
                                    paint_icon(ui.painter(), sr, VecIcon::Search, pal.text_muted);
                                    ui.add(
                                        egui::TextEdit::singleline(search)
                                            .frame(egui::Frame::NONE)
                                            .hint_text("搜索插件...")
                                            .desired_width(ui.available_width().max(60.0)),
                                    );
                                });
                            });

                        let (fr, fresp) =
                            ui.allocate_exact_size(Vec2::splat(filter_sz), Sense::click());
                        let filter_active = *filter_open
                            || (!selected_cat.is_empty() && selected_cat.as_str() != "全部");
                        ui.painter().circle_filled(
                            fr.center(),
                            filter_sz * 0.5,
                            if filter_active {
                                pal.surface_tertiary
                            } else if fresp.hovered() {
                                pal.hover
                            } else {
                                egui::Color32::TRANSPARENT
                            },
                        );
                        ui.painter().circle_stroke(
                            fr.center(),
                            filter_sz * 0.5 - 0.5,
                            Stroke::new(
                                1.0,
                                if filter_active {
                                    pal.border_strong
                                } else {
                                    pal.border
                                },
                            ),
                        );
                        paint_icon(
                            ui.painter(),
                            fr.shrink(10.0),
                            VecIcon::FilterLines,
                            if filter_active {
                                pal.text_emphasis
                            } else {
                                pal.text_secondary
                            },
                        );
                        if fresp.on_hover_text("按分类筛选").clicked() {
                            *filter_open = !*filter_open;
                        }
                    });

                    let q = search.trim().to_ascii_lowercase();
                    let cols = if ui.available_width() >= 540.0 { 2 } else { 1 };
                    let col_gap = 18.0;
                    let card_w = ((ui.available_width() - col_gap * ((cols - 1) as f32))
                        / (cols as f32))
                        .max(220.0);

                    if !*market_tab {
                        ui.add_space(16.0);
                        let list: Vec<&PluginItem> = installed
                            .iter()
                            .filter(|pl| {
                                q.is_empty()
                                    || pl.display_name.to_ascii_lowercase().contains(&q)
                                    || pl.name.to_ascii_lowercase().contains(&q)
                                    || pl.description.to_ascii_lowercase().contains(&q)
                            })
                            .collect();
                        ui.label(strong_text(
                            format!("已安装 ({})", list.len()),
                            15.0,
                            pal.text_emphasis,
                        ));
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new("已启用与已停用的本机 Claw Code 插件（claw plugins）。")
                                .size(12.0)
                                .color(pal.text_muted),
                        );
                        ui.add_space(10.0);
                        if list.is_empty() {
                            ui.label(
                                RichText::new("暂无匹配插件")
                                    .size(12.4)
                                    .color(pal.text_muted),
                            );
                        } else {
                            for chunk in list.chunks(cols) {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = col_gap;
                                    for pl in chunk {
                                        let title =
                                            workspace_display_name(&pl.name, &pl.display_name);
                                        let card = PluginCardData {
                                            id: &pl.name,
                                            title,
                                            description: &pl.description,
                                            logo_path: pl.logo_path.as_deref(),
                                            install_spec: None,
                                            installed_state: Some(pl.enabled),
                                        };
                                        render_plugin_card(
                                            ui,
                                            &card,
                                            card_w,
                                            icons,
                                            pal,
                                            selected_plugin,
                                            actions,
                                        );
                                    }
                                });
                                ui.add_space(6.0);
                            }
                        }
                    } else {
                        if *filter_open {
                            ui.add_space(10.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                for &cat in MARKET_CATEGORIES {
                                    let act = selected_cat.as_str() == cat
                                        || (selected_cat.is_empty() && cat == "全部");
                                    let cnt = marketplace
                                        .iter()
                                        .filter(|mp| {
                                            cat == "全部"
                                                || classify_market_plugin(mp, market_cats) == cat
                                        })
                                        .count();
                                    if cnt == 0 && cat != "全部" {
                                        continue;
                                    }
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(format!("{cat} ({cnt})"))
                                                    .size(11.4)
                                                    .color(if act {
                                                        pal.text_emphasis
                                                    } else {
                                                        pal.text_muted
                                                    }),
                                            )
                                            .fill(if act {
                                                pal.accent_soft
                                            } else {
                                                pal.surface_secondary
                                            })
                                            .stroke(Stroke::new(
                                                1.0,
                                                if act { pal.accent } else { pal.border },
                                            ))
                                            .corner_radius(CornerRadius::same(12)),
                                        )
                                        .clicked()
                                    {
                                        *selected_cat = cat.to_owned();
                                    }
                                }
                            });
                        }

                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let (ir, _) = ui.allocate_exact_size(Vec2::splat(13.5), Sense::hover());
                            paint_icon(ui.painter(), ir, VecIcon::InfoCircle, pal.text_muted);
                            ui.label(
                                RichText::new("已添加的插件会与本机 Antigravity CLI 同步。")
                                    .size(12.0)
                                    .color(pal.text_muted),
                            );
                        });
                        ui.add_space(16.0);

                        let active_cat = if selected_cat.is_empty() {
                            "全部"
                        } else {
                            selected_cat.as_str()
                        };

                        // Group marketplace plugins into Antigravity-style titled sections.
                        let mut grouped: BTreeMap<&'static str, Vec<&MarketplacePlugin>> =
                            BTreeMap::new();
                        for mp in marketplace {
                            let sec = classify_market_plugin(mp, market_cats);
                            if active_cat != "全部" && sec != active_cat {
                                continue;
                            }
                            let zh_title = workspace_display_name(&mp.name, &mp.display_name)
                                .to_ascii_lowercase();
                            if !q.is_empty()
                                && !mp.display_name.to_ascii_lowercase().contains(&q)
                                && !zh_title.contains(&q)
                                && !mp.name.to_ascii_lowercase().contains(&q)
                                && !mp.description.to_ascii_lowercase().contains(&q)
                            {
                                continue;
                            }
                            grouped.entry(sec).or_default().push(mp);
                        }

                        let mut any_rendered = false;
                        for spec in MARKET_SECTIONS {
                            let Some(items) = grouped.get_mut(spec.id) else {
                                continue;
                            };
                            if items.is_empty() {
                                continue;
                            }
                            any_rendered = true;
                            items.sort_by_key(|mp| {
                                (
                                    section_sort_rank(&mp.name),
                                    mp.display_name.to_ascii_lowercase(),
                                )
                            });

                            ui.label(strong_text(spec.title, 15.0, pal.text_emphasis));
                            ui.add_space(3.0);
                            ui.label(
                                RichText::new(spec.subtitle)
                                    .size(12.0)
                                    .color(pal.text_muted),
                            );
                            ui.add_space(10.0);

                            for chunk in items.chunks(cols) {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = col_gap;
                                    for mp in chunk {
                                        let inst = installed.iter().find(|p| p.name == mp.name);
                                        let local_logo =
                                            inst.and_then(|p| p.logo_path.as_deref()).or_else(
                                                || cached_logos.get(&mp.name).map(String::as_str),
                                            );
                                        if local_logo.is_none()
                                            && brand_for_plugin(&mp.name).is_none()
                                            && let Some(url) = mp.logo_url.as_deref()
                                            && url.starts_with("https://")
                                        {
                                            actions.push(PageAction::FetchPluginLogo {
                                                name: mp.name.clone(),
                                                url: url.to_owned(),
                                            });
                                        }
                                        let install_spec = if mp.install_spec.is_empty() {
                                            mp.name.as_str()
                                        } else {
                                            mp.install_spec.as_str()
                                        };
                                        let title =
                                            workspace_display_name(&mp.name, &mp.display_name);
                                        let card = PluginCardData {
                                            id: &mp.name,
                                            title,
                                            description: &mp.description,
                                            logo_path: local_logo,
                                            install_spec: Some(install_spec),
                                            installed_state: inst.map(|p| p.enabled),
                                        };
                                        render_plugin_card(
                                            ui,
                                            &card,
                                            card_w,
                                            icons,
                                            pal,
                                            selected_plugin,
                                            actions,
                                        );
                                    }
                                });
                                ui.add_space(6.0);
                            }
                            ui.add_space(20.0);
                        }

                        if !any_rendered {
                            ui.label(
                                RichText::new("暂无匹配插件")
                                    .size(12.6)
                                    .color(pal.text_muted),
                            );
                        }
                    }
                });
        });
}

#[expect(dead_code, reason = "replaced by 32-page Codex Settings view")]
pub fn render_settings_page(
    ui: &mut Ui,
    snap: &StateSnapshot,
    tab: &mut SettingsTab,
    pal: &Palette,
    actions: &mut Vec<PageAction>,
) {
    ScrollArea::vertical()
        .id_salt("settings-scroll")
        .show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(Margin::symmetric(28, 22))
                .show(ui, |ui| {
                    ui.label(strong_text("设置", 20.0, pal.text_emphasis));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        for (t, lbl) in [
                            (SettingsTab::General, "常规"),
                            (SettingsTab::Models, "模型与权限"),
                            (SettingsTab::Storage, "历史与存储"),
                            (SettingsTab::About, "关于"),
                        ] {
                            if ui.selectable_label(*tab == t, lbl).clicked() {
                                *tab = t;
                            }
                        }
                    });
                    ui.separator();
                    ui.add_space(8.0);
                    match *tab {
                        SettingsTab::General => {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("外观模式")
                                        .size(13.0)
                                        .color(pal.text_emphasis),
                                );
                                let dark = pal.is_dark();
                                if ui.selectable_label(!dark, "亮色").clicked() {
                                    actions.push(PageAction::SetTheme {
                                        preset: snap.prefs.theme.clone(),
                                        variant: "light".to_owned(),
                                    });
                                }
                                if ui.selectable_label(dark, "暗色").clicked() {
                                    actions.push(PageAction::SetTheme {
                                        preset: snap.prefs.theme.clone(),
                                        variant: "dark".to_owned(),
                                    });
                                }
                            });
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("强调色（11 种）")
                                    .size(12.6)
                                    .color(pal.text_secondary),
                            );
                            ui.horizontal_wrapped(|ui| {
                                for ac in ACCENT_COLORS {
                                    let c = accent_color(ac, pal.is_dark());
                                    let (dr, resp) =
                                        ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                                    ui.painter().circle_filled(dr.center(), 8.5, c);
                                    if snap.prefs.accent == ac {
                                        ui.painter().circle_stroke(
                                            dr.center(),
                                            10.5,
                                            Stroke::new(1.8, pal.text_emphasis),
                                        );
                                    }
                                    if resp.on_hover_text(ac).clicked() {
                                        actions.push(PageAction::SetAccent(ac.to_owned()));
                                    }
                                }
                            });
                            ui.add_space(10.0);
                            let mut fs = snap.prefs.font_size as f32;
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("正文字号")
                                        .size(12.6)
                                        .color(pal.text_secondary),
                                );
                                if ui
                                    .add(egui::Slider::new(&mut fs, 11.0..=18.0).step_by(0.5))
                                    .changed()
                                {
                                    actions.push(PageAction::SetFontSize(fs));
                                }
                            });
                            let mut anim = snap.prefs.enable_animations;
                            if ui.checkbox(&mut anim, "启用微交互动画").changed() {
                                actions.push(PageAction::ToggleAnimations(anim));
                            }
                            ui.add_space(10.0);
                            ui.label(
                                RichText::new("主题预设（29 套）")
                                    .size(12.6)
                                    .color(pal.text_secondary),
                            );
                            ui.horizontal_wrapped(|ui| {
                                for th in THEMES {
                                    let act = snap.prefs.theme == th.id;
                                    if ui.selectable_label(act, th.label).clicked() {
                                        actions.push(PageAction::SetTheme {
                                            preset: th.id.to_owned(),
                                            variant: snap.prefs.theme_variant.clone(),
                                        });
                                    }
                                }
                            });
                        }
                        SettingsTab::Models => {
                            ui.label(
                                RichText::new(format!("当前模型：{}", snap.prefs.base_model))
                                    .size(12.6),
                            );
                            ui.label(
                                RichText::new(format!("思考强度：{}", snap.prefs.thought_level))
                                    .size(12.6),
                            );
                            let mut sb = snap.prefs.sandbox;
                            if ui
                                .checkbox(&mut sb, "启用 CLI 沙箱模式 (--sandbox)")
                                .changed()
                            {
                                actions.push(PageAction::ToggleSandbox(sb));
                            }
                        }
                        SettingsTab::Storage => {
                            let home = crate::local_data::home_dir();
                            ui.label(
                                RichText::new(format!("当前模型供应商源：{}", snap.account_email))
                                    .size(12.8),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(format!(
                                    "GUI 配置：{}",
                                    home.join(".claw/gui-prefs.json").display()
                                ))
                                .monospace()
                                .size(11.6)
                                .color(pal.text_muted),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "会话索引：{}",
                                    home.join(".claw/gui-sessions.json").display()
                                ))
                                .monospace()
                                .size(11.6)
                                .color(pal.text_muted),
                            );
                            ui.label(
                                RichText::new("会话正文：<项目目录>/.claw/sessions/")
                                    .monospace()
                                    .size(11.6)
                                    .color(pal.text_muted),
                            );
                        }
                        SettingsTab::About => {
                            ui.label(
                                RichText::new("Claw Code GUI · 纯 Rust eframe/egui 原生桌面壳")
                                    .size(13.6)
                                    .strong()
                                    .color(pal.text_emphasis),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "Claw Code CLI 版本：{}",
                                    snap.server_version
                                ))
                                .size(12.4)
                                .color(pal.text_secondary),
                            );
                            ui.label(
                                RichText::new(format!("CLI 路径：{}", snap.agy_bin))
                                    .monospace()
                                    .size(11.6)
                                    .color(pal.text_muted),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "当前进程 RSS：{:.1} MB（零 WebKit / 零 Electron）",
                                    snap.rss_mb
                                ))
                                .monospace()
                                .size(12.0)
                                .color(pal.add),
                            );
                        }
                    }
                });
        });
}
