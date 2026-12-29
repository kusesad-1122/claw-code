//! Pure-Rust Markdown renderer powered by `pulldown-cmark 0.13` -> `egui`.
//! Supports clickable `file://` links (with inline file/image vector icons, pointing-hand cursor,
//! hover underline, UTF-8 percent decoding, and `#L...` anchor stripping) and `https://` links.

use std::ops::Range;

use egui::text::{CCursor, LayoutJob};
use egui::{
    Color32, CornerRadius, CursorIcon, FontFamily, FontId, Margin, Pos2, Rect, RichText, Sense,
    Stroke, Ui, Vec2,
};
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use crate::icons::IconStore;
use crate::theme::{Palette, mono_semibold_family, semibold_family};

#[derive(Debug, Default)]
pub struct MarkdownOutcome {
    pub copied: Option<String>,
    pub open_file: Option<String>,
    pub open_url: Option<String>,
}

#[derive(Clone)]
struct LinkSpan {
    chars: Range<usize>,
    url: String,
    icon_char: Option<(usize, String)>,
}

struct ActiveLink {
    url: String,
    text_start: usize,
    icon_char: Option<(usize, String)>,
}

struct CodeSpan {
    chars: Range<usize>,
    size: f32,
}

#[must_use]
pub fn is_image_path(path: &str) -> bool {
    let low = path.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg", ".webp", ".gif"]
        .iter()
        .any(|ext| low.ends_with(ext))
}

/// Converts a `file://...` URL (optional `#L10-L20` fragment) into a decoded local path.
#[must_use]
pub fn parse_file_url(raw: &str) -> Option<String> {
    let body = raw.strip_prefix("file://")?;
    let no_frag = body.split('#').next().unwrap_or(body);
    let no_query = no_frag.split('?').next().unwrap_or(no_frag);
    let path_part = no_query.strip_prefix("localhost").unwrap_or(no_query);
    let bytes = path_part.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    let decoded = String::from_utf8(out).ok()?;
    (!decoded.is_empty()).then_some(decoded)
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn render_rich_job(
    ui: &mut Ui,
    mut job: LayoutJob,
    links: Vec<LinkSpan>,
    code_spans: Vec<CodeSpan>,
    icons: &mut IconStore,
    pal: &Palette,
    outcome: &mut MarkdownOutcome,
) -> Rect {
    let avail = ui.available_width().max(80.0);
    job.wrap.max_width = avail;
    let galley = ui.painter().layout_job(job);
    let size = galley.size();
    let sense = if links.is_empty() {
        Sense::hover()
    } else {
        Sense::click()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);

    // Paint smooth rounded inline-code pills behind the text galley (matching Codex).
    for cs in &code_spans {
        let sr = galley.pos_from_cursor(CCursor::new(cs.chars.start));
        let er = galley.pos_from_cursor(CCursor::new(cs.chars.end));
        let pill_h = (cs.size + 4.5).min(sr.height().max(cs.size + 2.0));
        let painter = ui.painter();
        if (sr.top() - er.top()).abs() < 2.0 {
            let cy = rect.top() + (sr.top() + er.bottom()) * 0.5;
            let pill = Rect::from_min_max(
                Pos2::new(rect.left() + sr.left() + 2.0, cy - pill_h * 0.5),
                Pos2::new(rect.left() + er.left() - 2.0, cy + pill_h * 0.5),
            );
            if pill.width() > 2.0 {
                painter.rect_filled(pill, CornerRadius::same(5), pal.inline_code_bg);
            }
        } else {
            // Wrapped inline code span: paint one rounded pill per occupied galley row.
            for row in &galley.rows {
                let row_top = row.rect().top();
                if row_top + 1.0 < sr.top() || row_top > er.top() + 1.0 {
                    continue;
                }
                let x0 = if (row_top - sr.top()).abs() < 2.0 {
                    sr.left() + 2.0
                } else {
                    row.rect().left()
                };
                let x1 = if (row_top - er.top()).abs() < 2.0 {
                    er.left() - 2.0
                } else {
                    row.rect().right()
                };
                let cy = rect.top() + (row.rect().top() + row.rect().bottom()) * 0.5;
                let pill = Rect::from_min_max(
                    Pos2::new(rect.left() + x0, cy - pill_h * 0.5),
                    Pos2::new(rect.left() + x1, cy + pill_h * 0.5),
                );
                if pill.width() > 2.0 {
                    painter.rect_filled(pill, CornerRadius::same(5), pal.inline_code_bg);
                }
            }
        }
    }

    ui.painter().galley(rect.min, galley.clone(), pal.text);

    // Draw crisp official file-type SVG icons for local `file://` links inside reserved spacer slots.
    let dark = pal.is_dark();
    for span in &links {
        if let Some((ic_idx, path)) = &span.icon_char {
            let ic_rect = galley.pos_from_cursor(CCursor::new(*ic_idx));
            let line_h = ic_rect.height().max(13.0);
            let center = Pos2::new(
                rect.left() + ic_rect.left() + 7.0,
                rect.top() + ic_rect.top() + line_h * 0.5,
            );
            let draw_r = Rect::from_center_size(center, Vec2::splat(13.5));
            icons.paint_file_type(ui.ctx(), ui.painter(), draw_r, path, dark);
        }
    }

    if !links.is_empty()
        && let Some(pos) = resp.hover_pos().or_else(|| resp.interact_pointer_pos())
    {
        let local = pos - rect.min;
        let cur = galley.cursor_from_pos(local);
        if let Some(hit) = links.iter().find(|s| {
            let idx = cur.index.0;
            idx >= s.chars.start && idx <= s.chars.end
        }) {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            let start_r = galley.pos_from_cursor(CCursor::new(hit.chars.start));
            let end_r = galley.pos_from_cursor(CCursor::new(hit.chars.end));
            if (start_r.top() - end_r.top()).abs() < 2.0 {
                let y = rect.top() + end_r.bottom() - 1.5;
                ui.painter().line_segment(
                    [
                        Pos2::new(rect.left() + start_r.left(), y),
                        Pos2::new(rect.left() + end_r.left(), y),
                    ],
                    Stroke::new(1.0, pal.accent),
                );
            }
            if resp.clicked() {
                if let Some(path) = parse_file_url(&hit.url) {
                    outcome.open_file = Some(path);
                } else if hit.url.starts_with("https://") || hit.url.starts_with("http://") {
                    outcome.open_url = Some(hit.url.clone());
                }
            }
        }
    }
    rect
}

pub fn render_markdown(
    ui: &mut Ui,
    src: &str,
    icons: &mut IconStore,
    pal: &Palette,
    base_size: f32,
) -> MarkdownOutcome {
    let opts = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS;
    let mut parser = Parser::new_ext(src, opts).peekable();
    let mut outcome = MarkdownOutcome::default();

    let mut in_code_block = false;
    let mut code_lang = String::new();
    let mut code_buf = String::new();
    let mut in_heading: Option<HeadingLevel> = None;
    let mut in_blockquote = false;
    let mut list_stack: Vec<Option<u64>> = Vec::new();
    let mut job = LayoutJob::default();
    let mut job_links: Vec<LinkSpan> = Vec::new();
    let mut job_codes: Vec<CodeSpan> = Vec::new();
    let mut bold_depth: usize = 0;
    let mut italic = false;
    let mut strike = false;
    let mut active_link: Option<ActiveLink> = None;

    let flush_job = |ui: &mut Ui,
                     job: &mut LayoutJob,
                     links: &mut Vec<LinkSpan>,
                     codes: &mut Vec<CodeSpan>,
                     in_bq: bool,
                     list_depth: usize,
                     icons: &mut IconStore,
                     outcome: &mut MarkdownOutcome| {
        if job.sections.is_empty() {
            links.clear();
            codes.clear();
            return;
        }
        let finished = std::mem::take(job);
        let finished_links = std::mem::take(links);
        let finished_codes = std::mem::take(codes);
        if in_bq {
            egui::Frame::NONE
                .stroke(Stroke::NONE)
                .inner_margin(Margin {
                    left: 10,
                    right: 4,
                    top: 2,
                    bottom: 2,
                })
                .show(ui, |ui| {
                    let rect = render_rich_job(
                        ui,
                        finished,
                        finished_links,
                        finished_codes,
                        icons,
                        pal,
                        outcome,
                    );
                    ui.painter().line_segment(
                        [
                            Pos2::new(rect.left() - 8.0, rect.top()),
                            Pos2::new(rect.left() - 8.0, rect.bottom()),
                        ],
                        Stroke::new(2.0, pal.border_strong),
                    );
                });
        } else if list_depth > 0 {
            ui.horizontal_top(|ui| {
                let indent = ((list_depth - 1) as f32) * 18.0;
                ui.add_space(indent);
                render_rich_job(
                    ui,
                    finished,
                    finished_links,
                    finished_codes,
                    icons,
                    pal,
                    outcome,
                );
            });
        } else {
            render_rich_job(
                ui,
                finished,
                finished_links,
                finished_codes,
                icons,
                pal,
                outcome,
            );
        }
    };

    let push_text = |job: &mut LayoutJob,
                     txt: &str,
                     size: f32,
                     color: Color32,
                     bold: bool,
                     italic: bool,
                     strike: bool,
                     mono: bool,
                     bg: Color32| {
        let family = match (mono, bold) {
            (true, true) => mono_semibold_family(),
            (true, false) => FontFamily::Monospace,
            (false, true) => semibold_family(),
            (false, false) => FontFamily::Proportional,
        };
        let mut fmt = egui::TextFormat {
            font_id: FontId::new(size, family),
            color,
            italics: italic,
            line_height: Some(size * 1.54),
            strikethrough: if strike {
                Stroke::new(1.0, color)
            } else {
                Stroke::NONE
            },
            background: bg,
            ..Default::default()
        };
        if bold {
            fmt.color = pal.text_emphasis;
        }
        job.append(txt, 0.0, fmt);
    };

    while let Some(ev) = parser.next() {
        match ev {
            Event::Start(Tag::CodeBlock(kind)) => {
                flush_job(
                    ui,
                    &mut job,
                    &mut job_links,
                    &mut job_codes,
                    in_blockquote,
                    list_stack.len(),
                    icons,
                    &mut outcome,
                );
                in_code_block = true;
                code_buf.clear();
                code_lang = match kind {
                    CodeBlockKind::Fenced(lang) => lang.to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
            }
            Event::End(TagEnd::CodeBlock) => {
                in_code_block = false;
                let code_text = code_buf.trim_end_matches('\n').to_owned();
                ui.add_space(3.0);
                egui::Frame::NONE
                    .fill(pal.code_bg)
                    .stroke(Stroke::new(1.0, pal.border))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        let max_w = ui.available_width().max(120.0);
                        ui.set_max_width(max_w);
                        ui.vertical(|ui| {
                            ui.set_max_width(max_w);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(if code_lang.is_empty() {
                                        "code"
                                    } else {
                                        code_lang.as_str()
                                    })
                                    .size(10.8)
                                    .color(pal.text_muted),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let hash =
                                            code_text.bytes().take(32).fold(0u64, |acc, b| {
                                                acc.wrapping_mul(131).wrapping_add(u64::from(b))
                                            });
                                        let cid =
                                            egui::Id::unique(("md-copy-ok", code_text.len(), hash));
                                        let copied_at = ui
                                            .ctx()
                                            .data(|d| d.get_temp::<std::time::Instant>(cid));
                                        let is_copied = copied_at.is_some_and(|t| {
                                            t.elapsed() < std::time::Duration::from_millis(1250)
                                        });
                                        if is_copied {
                                            ui.ctx().request_repaint_after(
                                                std::time::Duration::from_millis(90),
                                            );
                                        }
                                        let (br, bresp) = ui.allocate_exact_size(
                                            Vec2::new(if is_copied { 56.0 } else { 42.0 }, 20.0),
                                            Sense::click(),
                                        );
                                        let pressed = bresp.is_pointer_button_down_on();
                                        if bresp.hovered() || pressed {
                                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                        }
                                        if pressed || bresp.hovered() || is_copied {
                                            let bg = if pressed {
                                                pal.active
                                            } else if is_copied {
                                                pal.add_bg
                                            } else {
                                                pal.hover
                                            };
                                            ui.painter().rect_filled(br, CornerRadius::same(5), bg);
                                        }
                                        let fg = if is_copied {
                                            pal.add
                                        } else if bresp.hovered() || pressed {
                                            pal.text_emphasis
                                        } else {
                                            pal.text_muted
                                        };
                                        if is_copied {
                                            let ir = Rect::from_center_size(
                                                Pos2::new(br.left() + 9.5, br.center().y),
                                                Vec2::splat(10.5),
                                            );
                                            crate::icons::paint_icon(
                                                ui.painter(),
                                                ir,
                                                crate::icons::VecIcon::Check,
                                                fg,
                                            );
                                            ui.painter().text(
                                                Pos2::new(ir.right() + 3.0, br.center().y),
                                                egui::Align2::LEFT_CENTER,
                                                "已复制",
                                                FontId::proportional(10.4),
                                                fg,
                                            );
                                        } else {
                                            ui.painter().text(
                                                br.center(),
                                                egui::Align2::CENTER_CENTER,
                                                "复制",
                                                FontId::proportional(10.8),
                                                fg,
                                            );
                                        }
                                        if bresp.clicked() {
                                            ui.ctx().copy_text(code_text.clone());
                                            ui.ctx().data_mut(|d| {
                                                d.insert_temp(cid, std::time::Instant::now())
                                            });
                                            ui.ctx().request_repaint();
                                        }
                                    },
                                );
                            });
                            ui.add_space(3.0);
                            let hash = code_text.bytes().take(24).fold(0u64, |acc, b| {
                                acc.wrapping_mul(131).wrapping_add(u64::from(b))
                            });
                            egui::ScrollArea::horizontal()
                                .id_salt(("md-code", code_text.len(), hash))
                                .max_width(max_w)
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&code_text)
                                                .monospace()
                                                .size((base_size - 1.5).max(11.0))
                                                .color(pal.text),
                                        )
                                        .selectable(true),
                                    );
                                });
                        });
                    });
                ui.add_space(3.0);
                code_buf.clear();
                code_lang.clear();
            }
            Event::Start(Tag::Heading { level, .. }) => {
                flush_job(
                    ui,
                    &mut job,
                    &mut job_links,
                    &mut job_codes,
                    in_blockquote,
                    list_stack.len(),
                    icons,
                    &mut outcome,
                );
                in_heading = Some(level);
                ui.add_space(match level {
                    HeadingLevel::H1 => 16.0,
                    HeadingLevel::H2 => 13.0,
                    _ => 10.0,
                });
            }
            Event::End(TagEnd::Heading(_)) => {
                flush_job(
                    ui,
                    &mut job,
                    &mut job_links,
                    &mut job_codes,
                    in_blockquote,
                    list_stack.len(),
                    icons,
                    &mut outcome,
                );
                in_heading = None;
                ui.add_space(5.0);
            }
            Event::Start(Tag::Paragraph) => {}
            Event::End(TagEnd::Paragraph) => {
                flush_job(
                    ui,
                    &mut job,
                    &mut job_links,
                    &mut job_codes,
                    in_blockquote,
                    list_stack.len(),
                    icons,
                    &mut outcome,
                );
                ui.add_space(7.0);
            }
            Event::Start(Tag::BlockQuote(_)) => {
                flush_job(
                    ui,
                    &mut job,
                    &mut job_links,
                    &mut job_codes,
                    in_blockquote,
                    list_stack.len(),
                    icons,
                    &mut outcome,
                );
                in_blockquote = true;
            }
            Event::End(TagEnd::BlockQuote(_)) => {
                flush_job(
                    ui,
                    &mut job,
                    &mut job_links,
                    &mut job_codes,
                    in_blockquote,
                    list_stack.len(),
                    icons,
                    &mut outcome,
                );
                in_blockquote = false;
                ui.add_space(3.0);
            }
            Event::Start(Tag::List(start)) => {
                flush_job(
                    ui,
                    &mut job,
                    &mut job_links,
                    &mut job_codes,
                    in_blockquote,
                    list_stack.len(),
                    icons,
                    &mut outcome,
                );
                list_stack.push(start);
            }
            Event::End(TagEnd::List(_)) => {
                flush_job(
                    ui,
                    &mut job,
                    &mut job_links,
                    &mut job_codes,
                    in_blockquote,
                    list_stack.len(),
                    icons,
                    &mut outcome,
                );
                list_stack.pop();
                if list_stack.is_empty() {
                    ui.add_space(6.0);
                }
            }
            Event::Start(Tag::Item) => {
                let depth = list_stack.len();
                let next_is_strong = matches!(parser.peek(), Some(Event::Start(Tag::Strong)));
                let (bullet, b_col, b_bold) = match list_stack.last_mut() {
                    Some(Some(n)) => {
                        let b = format!("{n}.  ");
                        *n += 1;
                        (
                            b,
                            if next_is_strong {
                                pal.text_emphasis
                            } else {
                                pal.text_secondary
                            },
                            next_is_strong,
                        )
                    }
                    _ if depth >= 2 => ("◦  ".to_owned(), pal.text_muted, false),
                    _ => ("•  ".to_owned(), pal.text_emphasis, true),
                };
                push_text(
                    &mut job,
                    &bullet,
                    base_size,
                    b_col,
                    b_bold,
                    false,
                    false,
                    false,
                    Color32::TRANSPARENT,
                );
            }
            Event::End(TagEnd::Item) => {
                flush_job(
                    ui,
                    &mut job,
                    &mut job_links,
                    &mut job_codes,
                    in_blockquote,
                    list_stack.len(),
                    icons,
                    &mut outcome,
                );
                ui.add_space(3.0);
            }
            Event::Start(Tag::Strong) => bold_depth += 1,
            Event::End(TagEnd::Strong) => bold_depth = bold_depth.saturating_sub(1),
            Event::Start(Tag::Emphasis) => italic = true,
            Event::End(TagEnd::Emphasis) => italic = false,
            Event::Start(Tag::Strikethrough) => strike = true,
            Event::End(TagEnd::Strikethrough) => strike = false,
            Event::Start(Tag::Link { dest_url, .. }) => {
                let url = dest_url.to_string();
                let start_chars = job.text.chars().count();
                let icon_char = if let Some(path) = parse_file_url(&url) {
                    // Reserve ~17px inline gap for the official file-type SVG icon.
                    job.append(
                        "     ",
                        0.0,
                        egui::TextFormat::simple(
                            FontId::proportional(base_size),
                            Color32::TRANSPARENT,
                        ),
                    );
                    Some((start_chars, path))
                } else {
                    None
                };
                let text_start = job.text.chars().count();
                active_link = Some(ActiveLink {
                    url,
                    text_start,
                    icon_char,
                });
            }
            Event::End(TagEnd::Link) => {
                if let Some(link) = active_link.take() {
                    let end_chars = job.text.chars().count();
                    if end_chars > link.text_start {
                        job_links.push(LinkSpan {
                            chars: link.text_start..end_chars,
                            url: link.url,
                            icon_char: link.icon_char,
                        });
                    }
                }
            }
            Event::Code(txt) => {
                if in_code_block {
                    code_buf.push_str(&txt);
                } else {
                    let is_bold = bold_depth > 0 || in_heading.is_some();
                    let sz = (base_size - 1.1).max(11.0);
                    let col = if active_link.is_some() {
                        pal.accent
                    } else {
                        pal.text_emphasis
                    };
                    let start_chars = job.text.chars().count();
                    push_text(
                        &mut job,
                        &format!("\u{00A0}{txt}\u{00A0}"),
                        sz,
                        col,
                        is_bold,
                        false,
                        false,
                        true,
                        Color32::TRANSPARENT,
                    );
                    let end_chars = job.text.chars().count();
                    if end_chars > start_chars {
                        job_codes.push(CodeSpan {
                            chars: start_chars..end_chars,
                            size: sz,
                        });
                    }
                }
            }
            Event::Text(txt) => {
                if in_code_block {
                    code_buf.push_str(&txt);
                } else {
                    let is_bold = bold_depth > 0 || in_heading.is_some();
                    let sz = match in_heading {
                        Some(HeadingLevel::H1) => base_size + 5.5,
                        Some(HeadingLevel::H2) => base_size + 3.2,
                        Some(HeadingLevel::H3) => base_size + 1.8,
                        _ => base_size,
                    };
                    let col = if active_link.is_some() {
                        pal.accent
                    } else if in_blockquote {
                        pal.text_secondary
                    } else {
                        pal.text
                    };
                    push_text(
                        &mut job,
                        &txt,
                        sz,
                        col,
                        is_bold && active_link.is_none(),
                        italic,
                        strike,
                        false,
                        Color32::TRANSPARENT,
                    );
                }
            }
            Event::SoftBreak => {
                if in_code_block {
                    code_buf.push('\n');
                } else {
                    push_text(
                        &mut job,
                        " ",
                        base_size,
                        pal.text,
                        bold_depth > 0 || in_heading.is_some(),
                        italic,
                        strike,
                        false,
                        Color32::TRANSPARENT,
                    );
                }
            }
            Event::HardBreak => {
                if in_code_block {
                    code_buf.push('\n');
                } else {
                    push_text(
                        &mut job,
                        "\n",
                        base_size,
                        pal.text,
                        bold_depth > 0 || in_heading.is_some(),
                        italic,
                        strike,
                        false,
                        Color32::TRANSPARENT,
                    );
                }
            }
            Event::Rule => {
                flush_job(
                    ui,
                    &mut job,
                    &mut job_links,
                    &mut job_codes,
                    in_blockquote,
                    list_stack.len(),
                    icons,
                    &mut outcome,
                );
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(6.0);
            }
            _ => {}
        }
    }
    flush_job(
        ui,
        &mut job,
        &mut job_links,
        &mut job_codes,
        in_blockquote,
        list_stack.len(),
        icons,
        &mut outcome,
    );
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_block_copy_emits_clipboard_command_without_toast_outcome() {
        let ctx = egui::Context::default();
        let pal = Palette::build("default", "light", "blue", false);
        let mut icons = IconStore::new();
        let md = "```bash\necho hello_v29\n```";
        let mut copy_btn_center = None;
        let mut last_outcome_copied = None;

        let make_input = |events: Vec<egui::Event>| egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 240.0))),
            events,
            ..Default::default()
        };

        // Frame 1: lay out and locate the rendered copy button center inside the code card.
        let mut f1 = ctx.run_ui(make_input(Vec::new()), |ui| {
            let out = render_markdown(ui, md, &mut icons, &pal, 13.5);
            last_outcome_copied = out.copied;
            // Right-aligned button sits near frame right edge inside 10px frame margin.
            copy_btn_center = Some(Pos2::new(
                ui.min_rect().right() - 31.0,
                ui.min_rect().top() + 20.0,
            ));
        });
        f1.textures_delta.clear();
        assert!(last_outcome_copied.is_none());
        let pos = copy_btn_center.expect("button center");

        // Frame 2: pointer move + down.
        let mut f2 = ctx.run_ui(
            make_input(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ]),
            |ui| {
                let _ = render_markdown(ui, md, &mut icons, &pal, 13.5);
            },
        );
        f2.textures_delta.clear();

        // Frame 3: pointer up triggers direct ctx.copy_text (no outcome.copied toast).
        let mut out = ctx.run_ui(
            make_input(vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }]),
            |ui| {
                let md_out = render_markdown(ui, md, &mut icons, &pal, 13.5);
                last_outcome_copied = md_out.copied;
            },
        );
        out.textures_delta.clear();
        assert!(last_outcome_copied.is_none());
        let copied_texts: Vec<String> = out
            .platform_output
            .commands
            .into_iter()
            .filter_map(|c| match c {
                egui::OutputCommand::CopyText(s) => Some(s),
                _ => None,
            })
            .collect();
        assert_eq!(copied_texts, vec!["echo hello_v29".to_owned()]);

        let hash = "echo hello_v29".bytes().take(32).fold(0u64, |acc, b| {
            acc.wrapping_mul(131).wrapping_add(u64::from(b))
        });
        let cid = egui::Id::unique(("md-copy-ok", "echo hello_v29".len(), hash));
        let stored = ctx.data(|d| d.get_temp::<std::time::Instant>(cid));
        assert!(stored.is_some());
    }
}
