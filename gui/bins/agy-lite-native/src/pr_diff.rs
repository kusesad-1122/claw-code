//! Structured Codex-style GitHub PR diff viewer (`差异`):
//! - Parses unified diffs into file cards with accurate `N unmodified lines` hunk gap bars.
//! - File-type SVG icons via `IconStore::paint_file_type`, middle-truncated path, `+add -del`,
//!   per-file `viewed` checkbox, and `...` file menu (`复制路径` / `折叠文件`).
//! - Line numbers, 3px left red/green gutter bar, full-width row tints, word-level inline diff,
//!   lightweight syntax coloring, unified & side-by-side split modes, wrap, hide imports,
//!   and auto-collapse test files.

use std::collections::BTreeSet;

use egui::{
    Align, Color32, CornerRadius, FontId, Layout, Margin, Pos2, Rect, RichText, ScrollArea, Sense,
    Stroke, Ui, Vec2,
};

use crate::icons::{IconStore, VecIcon, compact_tooltip, icon_button, paint_icon};
use crate::theme::Palette;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffLineKind {
    Context,
    Add,
    Del,
}

#[derive(Debug, Clone)]
pub struct DiffLine {
    pub kind: DiffLineKind,
    pub old_no: Option<u32>,
    pub new_no: Option<u32>,
    pub text: String,
    pub is_import: bool,
}

#[derive(Debug, Clone)]
pub struct DiffHunk {
    pub header: String,
    pub skipped_before: u32,
    pub lines: Vec<DiffLine>,
}

#[derive(Debug, Clone)]
pub struct DiffFile {
    pub path: String,
    pub additions: usize,
    pub deletions: usize,
    pub is_test: bool,
    pub hunks: Vec<DiffHunk>,
}

#[derive(Debug, Clone)]
pub struct DiffViewPrefs {
    pub split_mode: bool,
    pub wrap_diff: bool,
    pub word_diff: bool,
    pub hide_imports: bool,
    pub collapse_tests: bool,
    pub show_file_tree: bool,
    pub collapsed_files: BTreeSet<String>,
    pub viewed_files: BTreeSet<String>,
    pub expanded_hunks: BTreeSet<String>,
    pub active_file_menu: Option<String>,
}

impl Default for DiffViewPrefs {
    fn default() -> Self {
        Self {
            split_mode: false,
            wrap_diff: false,
            word_diff: true,
            hide_imports: false,
            collapse_tests: true,
            show_file_tree: false,
            collapsed_files: BTreeSet::new(),
            viewed_files: BTreeSet::new(),
            expanded_hunks: BTreeSet::new(),
            active_file_menu: None,
        }
    }
}

pub enum DiffAction {
    CopyPath(String),
}

fn is_test_path(path: &str) -> bool {
    let low = path.to_ascii_lowercase();
    low.contains("/tests/")
        || low.contains("/test/")
        || low.contains("__tests__")
        || low.ends_with("_test.rs")
        || low.ends_with(".test.ts")
        || low.ends_with(".spec.ts")
        || low.ends_with(".test.js")
        || low.ends_with(".spec.js")
        || low.ends_with("_test.go")
        || low.contains("/test_")
}

fn is_import_line(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with("import ")
        || t.starts_with("export {")
        || t.starts_with("use ")
        || t.starts_with("from ")
        || t.starts_with("#include ")
}

fn parse_hunk_starts(header: &str) -> (u32, u32) {
    let mut old_s = 1u32;
    let mut new_s = 1u32;
    for tok in header.split_whitespace() {
        if let Some(rest) = tok.strip_prefix('-') {
            old_s = rest
                .split(',')
                .next()
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(1);
        } else if let Some(rest) = tok.strip_prefix('+') {
            new_s = rest
                .split(',')
                .next()
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(1);
        }
    }
    (old_s, new_s)
}

#[must_use]
pub fn parse_unified_diff(raw: &str) -> Vec<DiffFile> {
    let mut files: Vec<DiffFile> = Vec::new();
    let mut cur_file: Option<DiffFile> = None;
    let mut cur_hunk: Option<DiffHunk> = None;
    let mut old_no = 1u32;
    let mut new_no = 1u32;
    let mut prev_new_end = 0u32;

    let flush_hunk = |cf: &mut Option<DiffFile>, ch: &mut Option<DiffHunk>| {
        if let (Some(f), Some(h)) = (cf.as_mut(), ch.take()) {
            f.hunks.push(h);
        }
    };
    let flush_file =
        |files: &mut Vec<DiffFile>, cf: &mut Option<DiffFile>, ch: &mut Option<DiffHunk>| {
            flush_hunk(cf, ch);
            if let Some(f) = cf.take() {
                files.push(f);
            }
        };

    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            flush_file(&mut files, &mut cur_file, &mut cur_hunk);
            let path = rest
                .split_whitespace()
                .nth(1)
                .map(|s| s.strip_prefix("b/").unwrap_or(s))
                .unwrap_or(rest)
                .to_owned();
            let is_test = is_test_path(&path);
            cur_file = Some(DiffFile {
                path,
                additions: 0,
                deletions: 0,
                is_test,
                hunks: Vec::new(),
            });
            prev_new_end = 0;
            continue;
        }
        if let Some(p) = line.strip_prefix("+++ b/")
            && let Some(f) = cur_file.as_mut()
            && p != "/dev/null"
        {
            f.path = p.to_owned();
            f.is_test = is_test_path(&f.path);
            continue;
        }
        if line.starts_with("--- ")
            || line.starts_with("+++ ")
            || line.starts_with("index ")
            || line.starts_with("new file mode")
            || line.starts_with("deleted file mode")
            || line.starts_with("similarity index")
            || line.starts_with("rename from")
            || line.starts_with("rename to")
        {
            continue;
        }
        if line.starts_with("@@") {
            flush_hunk(&mut cur_file, &mut cur_hunk);
            let (os, ns) = parse_hunk_starts(line);
            old_no = os;
            new_no = ns;
            let skipped = ns.saturating_sub(prev_new_end + 1);
            cur_hunk = Some(DiffHunk {
                header: line.to_owned(),
                skipped_before: skipped,
                lines: Vec::new(),
            });
            continue;
        }
        if let (Some(f), Some(h)) = (cur_file.as_mut(), cur_hunk.as_mut()) {
            if let Some(txt) = line.strip_prefix('+') {
                f.additions += 1;
                h.lines.push(DiffLine {
                    kind: DiffLineKind::Add,
                    old_no: None,
                    new_no: Some(new_no),
                    is_import: is_import_line(txt),
                    text: txt.to_owned(),
                });
                new_no += 1;
                prev_new_end = new_no.saturating_sub(1);
            } else if let Some(txt) = line.strip_prefix('-') {
                f.deletions += 1;
                h.lines.push(DiffLine {
                    kind: DiffLineKind::Del,
                    old_no: Some(old_no),
                    new_no: None,
                    is_import: is_import_line(txt),
                    text: txt.to_owned(),
                });
                old_no += 1;
            } else if let Some(txt) = line.strip_prefix(' ') {
                h.lines.push(DiffLine {
                    kind: DiffLineKind::Context,
                    old_no: Some(old_no),
                    new_no: Some(new_no),
                    is_import: is_import_line(txt),
                    text: txt.to_owned(),
                });
                old_no += 1;
                new_no += 1;
                prev_new_end = new_no.saturating_sub(1);
            }
        }
    }
    flush_file(&mut files, &mut cur_file, &mut cur_hunk);
    files
}

type ByteRange = (usize, usize);
type WordDiffPair = (Option<ByteRange>, Option<ByteRange>);

fn tokenize_spans(s: &str) -> Vec<(usize, usize, &str)> {
    let mut out = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < s.len() {
        let start = i;
        let b = bytes[i];
        if b.is_ascii_alphanumeric() || b == b'_' {
            i += 1;
            while i < s.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
        } else {
            let ch = s[i..].chars().next().unwrap_or(' ');
            i += ch.len_utf8();
        }
        out.push((start, i, &s[start..i]));
    }
    out
}

/// Returns `(old_changed_byte_range, new_changed_byte_range)` after trimming common word tokens.
fn word_diff_ranges(old: &str, new: &str) -> WordDiffPair {
    if old == new {
        return (None, None);
    }
    let ot = tokenize_spans(old);
    let nt = tokenize_spans(new);
    let mut pref = 0usize;
    let min_len = ot.len().min(nt.len());
    while pref < min_len && ot[pref].2 == nt[pref].2 {
        pref += 1;
    }
    let mut oe = ot.len();
    let mut ne = nt.len();
    while oe > pref && ne > pref && ot[oe - 1].2 == nt[ne - 1].2 {
        oe -= 1;
        ne -= 1;
    }
    let o_range = (oe > pref).then(|| (ot[pref].0, ot[oe - 1].1));
    let n_range = (ne > pref).then(|| (nt[pref].0, nt[ne - 1].1));
    (o_range, n_range)
}

fn middle_truncate_path(path: &str, max_chars: usize) -> String {
    let chars: Vec<char> = path.chars().collect();
    if chars.len() <= max_chars || max_chars < 10 {
        return path.to_owned();
    }
    let keep_tail = (max_chars * 2) / 3;
    let keep_head = (max_chars - keep_tail).saturating_sub(1);
    let mut out = String::from("…");
    out.extend(&chars[chars.len() - (keep_tail + keep_head).min(chars.len() - 1)..]);
    out
}

fn syn_colors(dark: bool) -> (Color32, Color32, Color32, Color32, Color32) {
    // (kw, string, comment, number, default)
    if dark {
        (
            Color32::from_rgb(0xC7, 0x92, 0xEA),
            Color32::from_rgb(0xA5, 0xD6, 0xA7),
            Color32::from_rgb(0x7A, 0x82, 0x8E),
            Color32::from_rgb(0xF7, 0x8C, 0x6C),
            Color32::from_rgb(0xD8, 0xDC, 0xE2),
        )
    } else {
        (
            Color32::from_rgb(0x7C, 0x3A, 0xED),
            Color32::from_rgb(0x16, 0x65, 0x34),
            Color32::from_rgb(0x6B, 0x72, 0x80),
            Color32::from_rgb(0xB4, 0x53, 0x09),
            Color32::from_rgb(0x1F, 0x29, 0x37),
        )
    }
}

fn is_keyword(tok: &str) -> bool {
    matches!(
        tok,
        "fn" | "let"
            | "mut"
            | "pub"
            | "struct"
            | "enum"
            | "impl"
            | "trait"
            | "use"
            | "mod"
            | "return"
            | "if"
            | "else"
            | "match"
            | "for"
            | "while"
            | "loop"
            | "const"
            | "static"
            | "async"
            | "await"
            | "import"
            | "export"
            | "from"
            | "function"
            | "type"
            | "interface"
            | "def"
            | "class"
            | "true"
            | "false"
            | "None"
            | "Some"
            | "Ok"
            | "Err"
            | "null"
            | "undefined"
            | "new"
            | "try"
            | "catch"
            | "throw"
            | "this"
            | "self"
    )
}

fn build_code_job(
    text: &str,
    highlight_range: Option<(usize, usize)>,
    hl_bg: Color32,
    font_size: f32,
    dark: bool,
    wrap_w: f32,
) -> egui::text::LayoutJob {
    let (c_kw, c_str, c_cmt, c_num, c_def) = syn_colors(dark);
    let mut job = egui::text::LayoutJob::default();
    if wrap_w > 0.0 {
        job.wrap.max_width = wrap_w;
        job.wrap.break_anywhere = false;
    } else {
        job.wrap.max_width = f32::INFINITY;
    }
    let font = FontId::monospace(font_size);
    let push = |job: &mut egui::text::LayoutJob, s: &str, start: usize, color: Color32| {
        if s.is_empty() {
            return;
        }
        let end = start + s.len();
        let make_fmt = |bg: Color32| egui::TextFormat {
            font_id: font.clone(),
            color,
            background: bg,
            ..Default::default()
        };
        if let Some((hs, he)) = highlight_range {
            let a = hs.max(start);
            let b = he.min(end);
            if a < b {
                if a > start {
                    job.append(&s[..a - start], 0.0, make_fmt(Color32::TRANSPARENT));
                }
                job.append(&s[a - start..b - start], 0.0, make_fmt(hl_bg));
                if b < end {
                    job.append(&s[b - start..], 0.0, make_fmt(Color32::TRANSPARENT));
                }
                return;
            }
        }
        job.append(s, 0.0, make_fmt(Color32::TRANSPARENT));
    };

    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < text.len() {
        let b = bytes[i];
        if (b == b'/' && bytes.get(i + 1) == Some(&b'/')) || (b == b'#' && !text[..i].contains('"'))
        {
            push(&mut job, &text[i..], i, c_cmt);
            break;
        }
        if b == b'"' || b == b'\'' {
            let quote = b;
            let start = i;
            i += 1;
            while i < text.len() {
                if bytes[i] == b'\\' && i + 1 < text.len() {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            push(&mut job, &text[start..i], start, c_str);
            continue;
        }
        if b.is_ascii_digit() {
            let start = i;
            while i < text.len()
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'_')
            {
                i += 1;
            }
            push(&mut job, &text[start..i], start, c_num);
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < text.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let tok = &text[start..i];
            push(
                &mut job,
                tok,
                start,
                if is_keyword(tok) { c_kw } else { c_def },
            );
            continue;
        }
        let ch = text[i..].chars().next().unwrap_or(' ');
        let next = i + ch.len_utf8();
        push(&mut job, &text[i..next], i, c_def);
        i = next;
    }
    job
}

fn pair_word_diffs(lines: &[&DiffLine], enabled: bool) -> Vec<WordDiffPair> {
    let mut out = vec![(None, None); lines.len()];
    if !enabled {
        return out;
    }
    let mut i = 0;
    while i < lines.len() {
        if lines[i].kind != DiffLineKind::Del {
            i += 1;
            continue;
        }
        let d_start = i;
        while i < lines.len() && lines[i].kind == DiffLineKind::Del {
            i += 1;
        }
        let a_start = i;
        while i < lines.len() && lines[i].kind == DiffLineKind::Add {
            i += 1;
        }
        let d_len = a_start - d_start;
        let a_len = i - a_start;
        for k in 0..d_len.min(a_len) {
            let old_s = &lines[d_start + k].text;
            let new_s = &lines[a_start + k].text;
            let (dr, ar) = word_diff_ranges(old_s, new_s);
            let old_cov = dr.map_or(0.0, |(a, b)| (b - a) as f32 / old_s.len().max(1) as f32);
            let new_cov = ar.map_or(0.0, |(a, b)| (b - a) as f32 / new_s.len().max(1) as f32);
            if old_cov > 0.8 && new_cov > 0.8 {
                continue;
            }
            out[d_start + k].0 = dr;
            out[a_start + k].1 = ar;
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
pub fn render_pr_diff_files(
    ui: &mut Ui,
    pr_number: u64,
    raw_diff: &str,
    prefs: &mut DiffViewPrefs,
    icons: &mut IconStore,
    pal: &Palette,
    actions: &mut Vec<DiffAction>,
) {
    let files = parse_unified_diff(raw_diff);
    if files.is_empty() {
        ui.label(RichText::new("暂无可展示的文件差异").color(pal.text_muted));
        return;
    }
    let dark = pal.is_dark();
    let total_w = ui.available_width().max(240.0);
    let tree_w = if prefs.show_file_tree && total_w > 540.0 {
        186.0
    } else {
        0.0
    };
    let main_w = (total_w - if tree_w > 0.0 { tree_w + 12.0 } else { 0.0 }).max(220.0);
    let mut file_menu_anchor: Option<(Pos2, String, bool)> = None;

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        ui.allocate_ui_with_layout(
            Vec2::new(main_w, 0.0),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.set_width(main_w);
                ui.spacing_mut().item_spacing.y = 10.0;
                for file in &files {
                    let key = format!("{pr_number}:{}", file.path);
                    let default_col = prefs.collapse_tests && file.is_test;
                    let collapsed = prefs.collapsed_files.contains(&key)
                        || (default_col && !prefs.expanded_hunks.contains(&format!("open:{key}")));
                    let viewed = prefs.viewed_files.contains(&key);

                    egui::Frame::NONE
                        .fill(if dark {
                            pal.surface_secondary
                        } else {
                            pal.surface
                        })
                        .stroke(Stroke::new(1.0, pal.border))
                        .corner_radius(CornerRadius::same(10))
                        .show(ui, |ui| {
                            ui.set_width(main_w);
                            // ---- File header bar ----
                            egui::Frame::NONE
                                .fill(if dark {
                                    pal.surface_tertiary
                                } else {
                                    pal.surface_secondary
                                })
                                .corner_radius(CornerRadius {
                                    nw: 10,
                                    ne: 10,
                                    sw: if collapsed { 10 } else { 0 },
                                    se: if collapsed { 10 } else { 0 },
                                })
                                .inner_margin(Margin::symmetric(10, 6))
                                .show(ui, |ui| {
                                    ui.set_width((main_w - 22.0).max(160.0));
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        let (ir, _) = ui
                                            .allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                                        icons.paint_file_type(
                                            ui.ctx(),
                                            ui.painter(),
                                            ir,
                                            &file.path,
                                            dark,
                                        );
                                        let max_path_chars =
                                            ((main_w - 170.0) / 7.0).clamp(18.0, 56.0) as usize;
                                        let shown =
                                            middle_truncate_path(&file.path, max_path_chars);
                                        let chevron = if collapsed { " ›" } else { " ⌄" };
                                        let pr_btn = ui.add(
                                            egui::Button::new(
                                                RichText::new(format!("{shown}{chevron}"))
                                                    .size(12.0)
                                                    .color(pal.text_emphasis),
                                            )
                                            .frame(false),
                                        );
                                        compact_tooltip(pr_btn.clone(), &file.path);
                                        if pr_btn.clicked() {
                                            if collapsed {
                                                prefs.collapsed_files.remove(&key);
                                                prefs.expanded_hunks.insert(format!("open:{key}"));
                                            } else {
                                                prefs.collapsed_files.insert(key.clone());
                                                prefs.expanded_hunks.remove(&format!("open:{key}"));
                                            }
                                        }
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                ui.spacing_mut().item_spacing.x = 6.0;
                                                let more = icon_button(
                                                    ui,
                                                    VecIcon::MoreVert,
                                                    20.0,
                                                    pal.text_muted,
                                                    pal.hover,
                                                    "文件操作",
                                                );
                                                if more.clicked() {
                                                    prefs.active_file_menu =
                                                        if prefs.active_file_menu.as_deref()
                                                            == Some(file.path.as_str())
                                                        {
                                                            None
                                                        } else {
                                                            Some(file.path.clone())
                                                        };
                                                }
                                                if prefs.active_file_menu.as_deref()
                                                    == Some(file.path.as_str())
                                                {
                                                    file_menu_anchor = Some((
                                                        Pos2::new(
                                                            more.rect.right() - 128.0,
                                                            more.rect.bottom() + 4.0,
                                                        ),
                                                        file.path.clone(),
                                                        collapsed,
                                                    ));
                                                }
                                                let (vr, vresp) = ui.allocate_exact_size(
                                                    Vec2::splat(16.0),
                                                    Sense::click(),
                                                );
                                                ui.painter().rect_stroke(
                                                    vr.shrink(1.0),
                                                    CornerRadius::same(4),
                                                    Stroke::new(
                                                        1.1,
                                                        if viewed {
                                                            pal.accent
                                                        } else {
                                                            pal.border_strong
                                                        },
                                                    ),
                                                    egui::StrokeKind::Inside,
                                                );
                                                if viewed {
                                                    paint_icon(
                                                        ui.painter(),
                                                        vr.shrink(3.2),
                                                        VecIcon::Check,
                                                        pal.accent,
                                                    );
                                                }
                                                compact_tooltip(
                                                    vresp.clone(),
                                                    if viewed {
                                                        "已查看"
                                                    } else {
                                                        "标记已查看"
                                                    },
                                                );
                                                if vresp.clicked() {
                                                    if viewed {
                                                        prefs.viewed_files.remove(&key);
                                                    } else {
                                                        prefs.viewed_files.insert(key.clone());
                                                    }
                                                }
                                                ui.label(
                                                    RichText::new(format!("-{}", file.deletions))
                                                        .size(11.4)
                                                        .color(pal.del),
                                                );
                                                ui.label(
                                                    RichText::new(format!("+{}", file.additions))
                                                        .size(11.4)
                                                        .color(pal.add),
                                                );
                                            },
                                        );
                                    });
                                });

                            if collapsed {
                                return;
                            }

                            // ---- Hunks body ----
                            let inner_w = (main_w - 2.0).max(200.0);
                            let del_hl = Color32::from_rgba_unmultiplied(
                                pal.del.r(),
                                pal.del.g(),
                                pal.del.b(),
                                if dark { 85 } else { 58 },
                            );
                            let add_hl = Color32::from_rgba_unmultiplied(
                                pal.add.r(),
                                pal.add.g(),
                                pal.add.b(),
                                if dark { 82 } else { 58 },
                            );
                            let mut code_body = |ui: &mut Ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                for (hi, hunk) in file.hunks.iter().enumerate() {
                                    if hunk.skipped_before > 0 {
                                        let hkey = format!("{key}:h{hi}");
                                        let hexp = prefs.expanded_hunks.contains(&hkey);
                                        let (gr, gresp) = ui.allocate_exact_size(
                                            Vec2::new(inner_w, 22.0),
                                            Sense::click(),
                                        );
                                        ui.painter().rect_filled(
                                            gr,
                                            CornerRadius::ZERO,
                                            if dark {
                                                Color32::from_white_alpha(8)
                                            } else {
                                                Color32::from_black_alpha(6)
                                            },
                                        );
                                        ui.painter().text(
                                            Pos2::new(gr.left() + 18.0, gr.center().y),
                                            egui::Align2::CENTER_CENTER,
                                            if hexp { "⌄" } else { "^" },
                                            FontId::proportional(11.0),
                                            pal.text_muted,
                                        );
                                        ui.painter().text(
                                            Pos2::new(gr.left() + 44.0, gr.center().y),
                                            egui::Align2::LEFT_CENTER,
                                            format!("{} unmodified lines", hunk.skipped_before),
                                            FontId::proportional(11.0),
                                            pal.text_muted,
                                        );
                                        if gresp.clicked() {
                                            if hexp {
                                                prefs.expanded_hunks.remove(&hkey);
                                            } else {
                                                prefs.expanded_hunks.insert(hkey);
                                            }
                                        }
                                        if hexp {
                                            ui.label(
                                                RichText::new(format!("  {}", hunk.header))
                                                    .monospace()
                                                    .size(10.5)
                                                    .color(pal.accent),
                                            );
                                        }
                                    }

                                    let visible_lines: Vec<&DiffLine> = hunk
                                        .lines
                                        .iter()
                                        .filter(|ln| !prefs.hide_imports || !ln.is_import)
                                        .collect();
                                    let wd = pair_word_diffs(&visible_lines, prefs.word_diff);

                                    if prefs.split_mode {
                                        let half_w = (inner_w * 0.5).max(120.0);
                                        for (idx, ln) in visible_lines.iter().enumerate() {
                                            let (del_hl_r, add_hl_r) = wd[idx];
                                            let is_del = ln.kind == DiffLineKind::Del;
                                            let is_add = ln.kind == DiffLineKind::Add;
                                            let l_bg = if is_del {
                                                pal.del_bg
                                            } else {
                                                Color32::TRANSPARENT
                                            };
                                            let r_bg = if is_add {
                                                pal.add_bg
                                            } else {
                                                Color32::TRANSPARENT
                                            };
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 0.0;
                                                for (side_is_right, bg, hl_r, show_ln) in [
                                                    (false, l_bg, del_hl_r, !is_add),
                                                    (true, r_bg, add_hl_r, !is_del),
                                                ] {
                                                    egui::Frame::NONE
                                                        .fill(bg)
                                                        .inner_margin(Margin::symmetric(0, 1))
                                                        .show(ui, |ui| {
                                                            ui.set_width(half_w);
                                                            ui.horizontal(|ui| {
                                                                ui.spacing_mut().item_spacing.x =
                                                                    0.0;
                                                                let (nr, _) = ui
                                                                    .allocate_exact_size(
                                                                        Vec2::new(34.0, 16.0),
                                                                        Sense::hover(),
                                                                    );
                                                                if show_ln && (is_del || is_add) {
                                                                    ui.painter().rect_filled(
                                                                        Rect::from_min_size(
                                                                            nr.left_top(),
                                                                            Vec2::new(3.0, 16.0),
                                                                        ),
                                                                        CornerRadius::ZERO,
                                                                        if is_del {
                                                                            pal.del
                                                                        } else {
                                                                            pal.add
                                                                        },
                                                                    );
                                                                }
                                                                let num = if side_is_right {
                                                                    ln.new_no
                                                                } else {
                                                                    ln.old_no
                                                                };
                                                                if show_ln && let Some(n) = num {
                                                                    ui.painter().text(
                                                                        Pos2::new(
                                                                            nr.right() - 6.0,
                                                                            nr.center().y,
                                                                        ),
                                                                        egui::Align2::RIGHT_CENTER,
                                                                        n.to_string(),
                                                                        FontId::monospace(10.5),
                                                                        pal.text_muted,
                                                                    );
                                                                }
                                                                if show_ln {
                                                                    let hl_c = if is_del {
                                                                        del_hl
                                                                    } else {
                                                                        add_hl
                                                                    };
                                                                    let job = build_code_job(
                                                                        &ln.text,
                                                                        hl_r,
                                                                        hl_c,
                                                                        11.0,
                                                                        dark,
                                                                        if prefs.wrap_diff {
                                                                            (half_w - 42.0)
                                                                                .max(80.0)
                                                                        } else {
                                                                            0.0
                                                                        },
                                                                    );
                                                                    ui.add(
                                                                        egui::Label::new(job)
                                                                            .selectable(true),
                                                                    );
                                                                }
                                                            });
                                                        });
                                                }
                                            });
                                        }
                                    } else {
                                        for (idx, ln) in visible_lines.iter().enumerate() {
                                            let (bg, bar_col, hl_r, hl_c, num) = match ln.kind {
                                                DiffLineKind::Del => (
                                                    pal.del_bg,
                                                    Some(pal.del),
                                                    wd[idx].0,
                                                    del_hl,
                                                    ln.old_no,
                                                ),
                                                DiffLineKind::Add => (
                                                    pal.add_bg,
                                                    Some(pal.add),
                                                    wd[idx].1,
                                                    add_hl,
                                                    ln.new_no,
                                                ),
                                                DiffLineKind::Context => (
                                                    Color32::TRANSPARENT,
                                                    None,
                                                    None,
                                                    Color32::TRANSPARENT,
                                                    ln.new_no.or(ln.old_no),
                                                ),
                                            };
                                            egui::Frame::NONE
                                                .fill(bg)
                                                .inner_margin(Margin::symmetric(0, 1))
                                                .show(ui, |ui| {
                                                    ui.set_min_width(inner_w);
                                                    ui.horizontal(|ui| {
                                                        ui.spacing_mut().item_spacing.x = 0.0;
                                                        let (nr, _) = ui.allocate_exact_size(
                                                            Vec2::new(40.0, 16.5),
                                                            Sense::hover(),
                                                        );
                                                        if let Some(bc) = bar_col {
                                                            ui.painter().rect_filled(
                                                                Rect::from_min_size(
                                                                    nr.left_top(),
                                                                    Vec2::new(3.0, 16.5),
                                                                ),
                                                                CornerRadius::ZERO,
                                                                bc,
                                                            );
                                                        }
                                                        if let Some(n) = num {
                                                            ui.painter().text(
                                                                Pos2::new(
                                                                    nr.right() - 8.0,
                                                                    nr.center().y,
                                                                ),
                                                                egui::Align2::RIGHT_CENTER,
                                                                n.to_string(),
                                                                FontId::monospace(10.5),
                                                                pal.text_muted,
                                                            );
                                                        }
                                                        let job = build_code_job(
                                                            &ln.text,
                                                            hl_r,
                                                            hl_c,
                                                            11.2,
                                                            dark,
                                                            if prefs.wrap_diff {
                                                                (inner_w - 48.0).max(100.0)
                                                            } else {
                                                                0.0
                                                            },
                                                        );
                                                        ui.add(
                                                            egui::Label::new(job).selectable(true),
                                                        );
                                                    });
                                                });
                                        }
                                    }
                                }
                                // Bottom context footer bar matching Codex
                                let (fr, _) = ui
                                    .allocate_exact_size(Vec2::new(inner_w, 24.0), Sense::hover());
                                ui.painter().rect_filled(
                                    fr,
                                    CornerRadius {
                                        nw: 0,
                                        ne: 0,
                                        sw: 10,
                                        se: 10,
                                    },
                                    if dark {
                                        Color32::from_white_alpha(6)
                                    } else {
                                        Color32::from_black_alpha(5)
                                    },
                                );
                                ui.painter().text(
                                    Pos2::new(fr.left() + 18.0, fr.center().y),
                                    egui::Align2::CENTER_CENTER,
                                    "⌄",
                                    FontId::proportional(11.0),
                                    pal.text_muted,
                                );
                                ui.painter().text(
                                    Pos2::new(fr.left() + 44.0, fr.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    "More unchanged context may be available",
                                    FontId::proportional(11.0),
                                    pal.text_muted,
                                );
                            };

                            if prefs.wrap_diff {
                                code_body(ui);
                            } else {
                                ScrollArea::horizontal()
                                    .id_salt(("pr-diff-file-h", pr_number, &file.path))
                                    .show(ui, code_body);
                            }
                        });
                }
            },
        );

        // Optional right file tree panel toggled by PanelRight icon
        if tree_w > 0.0 {
            egui::Frame::NONE
                .fill(pal.surface_secondary)
                .stroke(Stroke::new(1.0, pal.border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    ui.set_width((tree_w - 18.0).max(120.0));
                    ui.label(
                        RichText::new(format!("改动文件 ({})", files.len()))
                            .size(11.4)
                            .color(pal.text_muted),
                    );
                    ui.add_space(4.0);
                    for f in &files {
                        let base = f.path.rsplit('/').next().unwrap_or(&f.path);
                        let key = format!("{pr_number}:{}", f.path);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            let (ir, _) = ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                            icons.paint_file_type(ui.ctx(), ui.painter(), ir, &f.path, dark);
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(base).size(11.4).color(pal.text_secondary),
                                    )
                                    .frame(false),
                                )
                                .clicked()
                            {
                                prefs.collapsed_files.remove(&key);
                                prefs.expanded_hunks.insert(format!("open:{key}"));
                            }
                        });
                    }
                });
        }
    });

    // Floating file header `...` menu (`复制路径` / `折叠文件`)
    if let Some((pos, path, collapsed)) = file_menu_anchor {
        let resp = egui::Area::new(egui::Id::unique("pr-diff-file-menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ui.ctx(), |ui| {
                egui::Frame::NONE
                    .fill(pal.menu_bg)
                    .stroke(Stroke::new(1.0, pal.menu_border))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(5))
                    .show(ui, |ui| {
                        ui.set_min_width(120.0);
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("复制路径")
                                        .size(12.2)
                                        .color(pal.text_emphasis),
                                )
                                .fill(Color32::TRANSPARENT)
                                .corner_radius(CornerRadius::same(6))
                                .min_size(Vec2::new(112.0, 26.0)),
                            )
                            .clicked()
                        {
                            actions.push(DiffAction::CopyPath(path.clone()));
                            prefs.active_file_menu = None;
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(if collapsed {
                                        "展开文件"
                                    } else {
                                        "折叠文件"
                                    })
                                    .size(12.2)
                                    .color(pal.text_emphasis),
                                )
                                .fill(Color32::TRANSPARENT)
                                .corner_radius(CornerRadius::same(6))
                                .min_size(Vec2::new(112.0, 26.0)),
                            )
                            .clicked()
                        {
                            let key = format!("{pr_number}:{path}");
                            if collapsed {
                                prefs.collapsed_files.remove(&key);
                                prefs.expanded_hunks.insert(format!("open:{key}"));
                            } else {
                                prefs.collapsed_files.insert(key.clone());
                                prefs.expanded_hunks.remove(&format!("open:{key}"));
                            }
                            prefs.active_file_menu = None;
                        }
                    });
            })
            .response;
        if ui.input(|i| i.key_pressed(egui::Key::Escape))
            || (ui.input(|i| i.pointer.any_click())
                && !resp.rect.contains(
                    ui.input(|i| i.pointer.interact_pos())
                        .unwrap_or(Pos2::new(-1.0, -1.0)),
                )
                && !ui
                    .input(|i| i.pointer.interact_pos())
                    .is_some_and(|p| p.y < pos.y && p.y > pos.y - 28.0))
        {
            prefs.active_file_menu = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_unified_diff, word_diff_ranges};

    #[test]
    fn parses_diff_files_and_skipped_lines() {
        let sample = r#"diff --git a/src/spawn.ts b/src/spawn.ts
index 111..222 100644
--- a/src/spawn.ts
+++ b/src/spawn.ts
@@ -10,4 +10,4 @@
 import { a } from 'x'
-import { closeSync } from 'fs'
+import { closeSync, mkdirSync } from 'fs'
 return
@@ -159,2 +159,3 @@
 return
+mkdirSync('d')
"#;
        let files = parse_unified_diff(sample);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path, "src/spawn.ts");
        assert_eq!(files[0].additions, 2);
        assert_eq!(files[0].deletions, 1);
        assert_eq!(files[0].hunks.len(), 2);
        assert_eq!(files[0].hunks[0].skipped_before, 9);
        assert!(files[0].hunks[1].skipped_before > 100);
        assert!(files[0].hunks[0].lines[0].is_import);
    }

    #[test]
    fn computes_word_diff_bounds() {
        let old = "import { closeSync, mkdtempSync }";
        let new = "import { closeSync, mkdirSync, mkdtempSync }";
        let (dr, ar) = word_diff_ranges(old, new);
        assert_eq!(dr, None);
        assert_eq!(ar.map(|(s, e)| &new[s..e]), Some("mkdirSync, "));
    }
}
