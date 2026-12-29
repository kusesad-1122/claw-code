//! Custom native widgets:
//! - Ultra-fine 9-row animated purple pixel-field `思考强度` slider (pure `egui::Painter`)
//! - Circular SVG-style quota/context progress ring
//! - 3-segment context window progress bar
//! - Token & reset-countdown formatters matching exact CLI integers

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

use crate::theme::Palette;

#[must_use]
pub fn format_tokens_upper(n: u64) -> String {
    if n >= 1_048_576 && n.is_multiple_of(1_048_576) {
        return format!("{}M", n / 1_048_576);
    }
    if n >= 1_000_000 && n.is_multiple_of(1_000_000) {
        return format!("{}M", n / 1_000_000);
    }
    if n >= 1_048_576 {
        return format!("{:.1}M", n as f64 / 1_048_576.0);
    }
    if n >= 1024 && n.is_multiple_of(1024) {
        return format!("{}K", n / 1024);
    }
    if n >= 1000 {
        return format!("{:.1}K", n as f64 / 1000.0);
    }
    n.to_string()
}

#[must_use]
#[cfg_attr(not(test), expect(dead_code, reason = "used by unit tests"))]
pub fn format_reset_countdown(iso: &str) -> String {
    if iso.trim().is_empty() {
        return String::new();
    }
    let Some(target_secs) = parse_rfc3339_utc(iso.trim()) else {
        return String::new();
    };
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0i64, |d| d.as_secs() as i64);
    let diff = target_secs - now_secs;
    if diff <= 0 {
        return "即将重置".to_owned();
    }
    let mins_total = diff / 60;
    let days = mins_total / 1440;
    let hrs = (mins_total % 1440) / 60;
    let mins = mins_total % 60;
    if days > 0 {
        format!("{days} 天 {hrs} 小时后重置")
    } else if hrs > 0 {
        format!("{hrs} 小时 {mins} 分钟后重置")
    } else {
        format!("{} 分钟后重置", mins.max(1))
    }
}

#[cfg_attr(not(test), expect(dead_code, reason = "used by unit tests"))]
fn parse_rfc3339_utc(s: &str) -> Option<i64> {
    let body = s.strip_suffix('Z').unwrap_or(s);
    let (date, time) = body.split_once('T')?;
    let mut dp = date.split('-');
    let y: i64 = dp.next()?.parse().ok()?;
    let m: i64 = dp.next()?.parse().ok()?;
    let d: i64 = dp.next()?.parse().ok()?;
    let time_clean = time.split('.').next().unwrap_or(time);
    let mut tp = time_clean.split(':');
    let hh: i64 = tp.next()?.parse().ok()?;
    let mm: i64 = tp.next()?.parse().ok()?;
    let ss: i64 = tp.next()?.parse().ok()?;
    // Howard Hinnant civil-from-days inverse (UTC)
    let y_adj = if m <= 2 { y - 1 } else { y };
    let era = y_adj.div_euclid(400);
    let yoe = y_adj - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hh * 3600 + mm * 60 + ss)
}

pub fn effort_label_zh(raw: &str) -> &'static str {
    match raw.to_ascii_lowercase().as_str() {
        "none" | "off" => "关闭",
        "low" => "低",
        "medium" | "med" => "中",
        "high" => "高",
        "xhigh" | "max" | "ultracode" => "极高",
        _ => "默认",
    }
}

/// Paints a smooth circular progress ring matching Antigravity's 15px quota/context indicators.
pub fn paint_ring(
    p: &Painter,
    center: Pos2,
    radius: f32,
    thickness: f32,
    frac: f32,
    bg: Color32,
    fg: Color32,
) {
    p.circle_stroke(center, radius, Stroke::new(thickness, bg));
    let f = frac.clamp(0.0, 1.0);
    if f <= 0.004 {
        return;
    }
    let steps = (f * 36.0).ceil().max(2.0) as usize;
    let start = -std::f32::consts::FRAC_PI_2;
    let sweep = f * std::f32::consts::TAU;
    let pts: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let a = start + sweep * (i as f32 / steps as f32);
            Pos2::new(center.x + a.cos() * radius, center.y + a.sin() * radius)
        })
        .collect();
    p.add(egui::epaint::PathShape::line(
        pts,
        Stroke::new(thickness, fg),
    ));
}

#[must_use]
#[expect(
    dead_code,
    reason = "claw-code uses API token billing rather than quota buckets"
)]
pub fn quota_ring_color(fraction: f64) -> Color32 {
    if fraction < 0.15 {
        Color32::from_rgb(0xEF, 0x44, 0x44)
    } else if fraction < 0.30 {
        Color32::from_rgb(0xF5, 0x9E, 0x0B)
    } else {
        Color32::from_rgb(0x4A, 0xDE, 0x80)
    }
}

pub fn paint_context_bar(p: &Painter, rect: Rect, sys_frac: f32, conv_frac: f32, pal: &Palette) {
    let track = if pal.is_dark() {
        Color32::from_rgba_unmultiplied(255, 255, 255, 26)
    } else {
        Color32::from_rgba_unmultiplied(0, 0, 0, 22)
    };
    let sys_col = if pal.is_dark() {
        Color32::from_rgb(0xD4, 0xD4, 0xD8)
    } else {
        Color32::from_rgb(0x52, 0x52, 0x5B)
    };
    let conv_col = if pal.is_dark() {
        Color32::from_rgb(0x71, 0x71, 0x7A)
    } else {
        Color32::from_rgb(0xA1, 0xA1, 0xAA)
    };
    let cr = CornerRadius::same(3);
    p.rect_filled(rect, cr, track);
    let sw = (rect.width() * sys_frac.clamp(0.0, 1.0)).max(0.0);
    if sw > 0.5 {
        p.rect_filled(
            Rect::from_min_size(rect.min, Vec2::new(sw, rect.height())),
            cr,
            sys_col,
        );
    }
    let cw = (rect.width() * conv_frac.clamp(0.0, (1.0 - sys_frac).max(0.0))).max(0.0);
    if cw > 0.5 {
        let gap = if sw > 0.5 { 1.0 } else { 0.0 };
        p.rect_filled(
            Rect::from_min_size(
                Pos2::new(rect.min.x + sw + gap, rect.min.y),
                Vec2::new((cw - gap).max(0.0), rect.height()),
            ),
            cr,
            conv_col,
        );
    }
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn hash01(seed: f32) -> f32 {
    (seed.sin() * 43_758.547).abs().fract()
}

/// Renders the bare 9-row animated Ultracode purple micro-pixel Effort Slider
/// with NO surrounding box frame (matches the compact Codex-style effort popover).
/// Returns `Some(selected_index)` when the user finishes dragging or clicks the track.
pub fn show_ultracode_slider(
    ui: &mut Ui,
    levels: &[(String, String)],
    current_idx: usize,
    drag_frac: &mut Option<f32>,
    pal: &Palette,
) -> Option<usize> {
    if levels.is_empty() {
        return None;
    }
    let count = levels.len();
    let base_frac = if count > 1 {
        current_idx as f32 / (count - 1) as f32
    } else {
        1.0
    };
    let frac = drag_frac.unwrap_or(base_frac).clamp(0.0, 1.0);
    let active_idx = ((frac * (count.saturating_sub(1)) as f32).round() as usize).min(count - 1);
    let is_max = count >= 2 && active_idx == count - 1;
    let dark = pal.is_dark();

    let mut committed: Option<usize> = None;
    let elapsed = ui.input(|i| i.time) as f32;

    ui.vertical(|ui| {
        // Track + animated micro-pixel field + sleek rounded-square white thumb
        let desired = Vec2::new(ui.available_width().max(110.0), 22.0);
        let (track_rect, resp) = ui.allocate_exact_size(desired, Sense::click_and_drag());
        let interacting = resp.dragged() || resp.clicked();
        if interacting && let Some(pos) = resp.interact_pointer_pos() {
            let f = ((pos.x - track_rect.left() - 10.0) / (track_rect.width() - 20.0).max(1.0))
                .clamp(0.0, 1.0);
            *drag_frac = Some(f);
        }
        if resp.drag_stopped() || resp.clicked() {
            let f = drag_frac.take().unwrap_or(frac);
            let idx = ((f * (count.saturating_sub(1)) as f32).round() as usize).min(count - 1);
            committed = Some(idx);
        }

        let p = ui.painter();
        let track_bg = if dark {
            Color32::from_rgb(0x07, 0x07, 0x09)
        } else {
            Color32::from_rgb(0xEE, 0xED, 0xF3)
        };
        p.rect_filled(track_rect, CornerRadius::same(8), track_bg);
        p.rect_stroke(
            track_rect,
            CornerRadius::same(8),
            Stroke::new(
                1.0,
                if dark {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 20)
                } else {
                    Color32::from_rgba_unmultiplied(0, 0, 0, 20)
                },
            ),
            StrokeKind::Inside,
        );

        let thumb_w = 18.0;
        let thumb_h = 18.0;
        let thumb_left = track_rect.left() + 1.0 + (track_rect.width() - 20.0).max(0.0) * frac;
        let thumb_rect = Rect::from_min_size(
            Pos2::new(thumb_left, track_rect.center().y - thumb_h * 0.5),
            Vec2::new(thumb_w, thumb_h),
        );
        let thumb_mid_x = thumb_rect.center().x;

        // Clip pixel field strictly inside track & left of thumb
        let clip_rect = Rect::from_min_max(
            track_rect.min.to_vec2().to_pos2() + Vec2::new(1.0, 1.0),
            Pos2::new(
                thumb_mid_x.min(track_rect.right() - 1.0),
                track_rect.bottom() - 1.0,
            ),
        );
        let cp = p.with_clip_rect(clip_rect);

        // Soft ambient purple bloom backing behind dense core
        if is_max {
            let bands = 14;
            for i in 0..bands {
                let t0 = i as f32 / bands as f32;
                let t1 = (i + 1) as f32 / bands as f32;
                let x0 = track_rect.left()
                    + track_rect.width() * 0.24
                    + (thumb_mid_x - (track_rect.left() + track_rect.width() * 0.24)) * t0;
                let x1 = track_rect.left()
                    + track_rect.width() * 0.24
                    + (thumb_mid_x - (track_rect.left() + track_rect.width() * 0.24)) * t1;
                let alpha = (smoothstep(0.0, 1.0, t1) * if dark { 78.0 } else { 52.0 }) as u8;
                cp.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(x0, clip_rect.top()),
                        Pos2::new(x1, clip_rect.bottom()),
                    ),
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(150, 102, 232, alpha),
                );
            }
        } else {
            let col = if frac >= 0.6 {
                (168u8, 128u8, 248u8)
            } else {
                (126u8, 168u8, 252u8)
            };
            let x_start =
                (thumb_mid_x - track_rect.width() * (0.28 + frac * 0.45)).max(track_rect.left());
            let bands = 8;
            for i in 0..bands {
                let t0 = i as f32 / bands as f32;
                let t1 = (i + 1) as f32 / bands as f32;
                let alpha = (t1 * if dark { 34.0 } else { 26.0 }) as u8;
                cp.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(mix(x_start, thumb_mid_x, t0), clip_rect.top()),
                        Pos2::new(mix(x_start, thumb_mid_x, t1), clip_rect.bottom()),
                    ),
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(col.0, col.1, col.2, alpha),
                );
            }
        }

        // Crisp micro-pixel matrix
        let pitch = 2.6_f32;
        let sq = 1.8_f32;
        let cols = ((track_rect.width() - 2.0) / pitch).floor() as usize;
        let rows = ((track_rect.height() - 2.0) / pitch).floor() as usize;
        let pad_y = (track_rect.height() - rows as f32 * pitch + (pitch - sq)) * 0.5;
        let flow_raw = elapsed / 3.2;
        let eased_flow = flow_raw.floor() + smoothstep(0.0, 1.0, flow_raw.fract());

        for r in 0..rows {
            let n_y = if rows > 1 {
                r as f32 / (rows - 1) as f32
            } else {
                0.5
            };
            let edge_v = 1.0 - ((n_y - 0.5).abs() * 2.0).powf(3.2) * 0.14;
            for c in 0..cols {
                let px = track_rect.left() + 1.0 + c as f32 * pitch;
                if px > thumb_mid_x {
                    break;
                }
                let py = track_rect.top() + pad_y + r as f32 * pitch;
                let n_x = (px - track_rect.left()) / track_rect.width().max(1.0);
                let base = hash01(c as f32 * 12.9898 + r as f32 * 78.233);
                let tempo = hash01(c as f32 * 7.13 + r as f32 * 19.41);
                let phase = hash01(c as f32 * 31.17 + r as f32 * 11.93);
                let chroma = hash01(c as f32 * 9.47 + r as f32 * 67.13);
                let spark = hash01(c as f32 * 23.71 + r as f32 * 53.39);

                let cell_col = if is_max {
                    let ramp = smoothstep(0.22, 0.86, n_x);
                    if ramp <= 0.01 {
                        continue;
                    }
                    let period = 0.46 + tempo * 1.35;
                    let local = elapsed + phase * period;
                    let cyc = (local / period).floor();
                    let prog = (local % period) / period;
                    let cyc_hash = hash01(c as f32 * 17.17 + r as f32 * 41.73 + cyc * 13.11);
                    let p_dist = (prog - (0.18 + cyc_hash * 0.62)) / (0.09 + tempo * 0.08);
                    let pulse =
                        (-p_dist * p_dist * 1.65).exp() * if cyc_hash > 0.16 { 1.0 } else { 0.25 };
                    let wave = (0.5
                        + 0.5
                            * ((n_x * 1.6 - eased_flow * 1.5 + r as f32 * 0.08)
                                * std::f32::consts::TAU)
                                .cos())
                    .powf(3.2);
                    let energy = (pulse * 0.92).max(wave * 0.42);
                    let micro_mask = smoothstep(0.0, 0.9, ramp * 1.15 + base * 0.34 - 0.18);
                    // Keep left dark ramp spotless — bright white hotspots only emerge past 0.44
                    let is_hot = (n_x > 0.44 && energy > 0.66 && spark > 0.5)
                        || (n_x > 0.72 && cyc_hash > 0.74 && pulse > 0.35);
                    let is_bright = energy > 0.42 && pulse > 0.2;
                    let tm = smoothstep(
                        0.2,
                        0.95,
                        n_x * 0.78 + energy * 0.32 + (chroma - 0.5) * 0.22,
                    );
                    let (mut rr, mut gg, mut bb) = if dark {
                        (
                            mix(102.0, mix(154.0, 196.0, tm), smoothstep(0.18, 0.72, n_x)),
                            mix(58.0, mix(108.0, 164.0, tm), smoothstep(0.18, 0.72, n_x)),
                            mix(178.0, mix(222.0, 242.0, tm), smoothstep(0.18, 0.72, n_x)),
                        )
                    } else {
                        (
                            mix(126.0, mix(148.0, 176.0, tm), smoothstep(0.18, 0.72, n_x)),
                            mix(72.0, mix(92.0, 128.0, tm), smoothstep(0.18, 0.72, n_x)),
                            mix(224.0, mix(238.0, 246.0, tm), smoothstep(0.18, 0.72, n_x)),
                        )
                    };
                    if is_hot {
                        rr = mix(rr, 252.0, 0.88);
                        gg = mix(gg, 249.0, 0.88);
                        bb = mix(bb, 255.0, 0.92);
                    } else if is_bright {
                        rr = mix(rr, 232.0, 0.52);
                        gg = mix(gg, 218.0, 0.52);
                        bb = mix(bb, 252.0, 0.60);
                    }
                    let alpha = (if is_hot {
                        0.55 + ramp * 0.45
                    } else {
                        micro_mask * (0.28 + ramp * 0.58 + energy * 0.24)
                    } * edge_v)
                        .clamp(0.0, 1.0);
                    if alpha < 0.04 {
                        continue;
                    }
                    Color32::from_rgba_unmultiplied(
                        rr as u8,
                        gg as u8,
                        bb as u8,
                        (alpha * 255.0) as u8,
                    )
                } else {
                    let span = 0.28 + frac * 0.55;
                    let dist_frac = ((thumb_mid_x - px) / track_rect.width().max(1.0)).max(0.0);
                    if dist_frac > span {
                        continue;
                    }
                    let near = 1.0 - smoothstep(0.0, span, dist_frac);
                    let flick =
                        0.5 + 0.5 * (elapsed * 8.0 + (tempo + phase) * std::f32::consts::TAU).sin();
                    let r_phase = (elapsed % 1.6) / 1.6;
                    let wave =
                        0.5 + 0.5 * ((dist_frac * 5.0 - r_phase) * std::f32::consts::TAU).sin();
                    let alpha = (near
                        * edge_v
                        * (0.18 + base * 0.34 + flick * 0.26)
                        * (0.35 + 0.65 * wave))
                        .clamp(0.0, 0.92);
                    if alpha < 0.04 {
                        continue;
                    }
                    let (r0, g0, b0) = if frac >= 0.6 {
                        if dark {
                            (168, 128, 248)
                        } else {
                            (132, 78, 232)
                        }
                    } else if dark {
                        (126, 168, 252)
                    } else {
                        (59, 130, 246)
                    };
                    Color32::from_rgba_unmultiplied(r0, g0, b0, (alpha * 255.0) as u8)
                };
                cp.rect_filled(
                    Rect::from_min_size(Pos2::new(px, py), Vec2::splat(sq)),
                    CornerRadius::ZERO,
                    cell_col,
                );
            }
        }

        // Subtle stop dots when not at max
        if !is_max && count > 1 {
            let tick_col = if dark {
                Color32::from_rgba_unmultiplied(255, 255, 255, 36)
            } else {
                Color32::from_rgba_unmultiplied(0, 0, 0, 40)
            };
            for i in 0..count {
                let f = i as f32 / (count - 1) as f32;
                let tx = track_rect.left() + 10.0 + (track_rect.width() - 20.0).max(0.0) * f;
                p.circle_filled(Pos2::new(tx, track_rect.center().y), 1.2, tick_col);
            }
        }

        // Glowing rounded-square white thumb
        if is_max {
            p.rect_filled(
                thumb_rect.expand(3.0),
                CornerRadius::same(8),
                Color32::from_rgba_unmultiplied(186, 132, 252, if dark { 68 } else { 42 }),
            );
        }
        p.rect_filled(
            thumb_rect,
            CornerRadius::same(6),
            Color32::from_rgb(0xFA, 0xFA, 0xFD),
        );
        p.rect_stroke(
            thumb_rect,
            CornerRadius::same(6),
            Stroke::new(
                1.0,
                if is_max {
                    Color32::from_rgb(0xF3, 0xE8, 0xFF)
                } else {
                    Color32::from_rgba_unmultiplied(0, 0, 0, 36)
                },
            ),
            StrokeKind::Inside,
        );
        if resp.hovered() || resp.dragged() {
            let gcol = Color32::from_rgba_unmultiplied(60, 56, 70, 62);
            let cy = thumb_rect.center().y;
            p.line_segment(
                [
                    Pos2::new(thumb_rect.center().x - 2.0, cy - 4.0),
                    Pos2::new(thumb_rect.center().x - 2.0, cy + 4.0),
                ],
                Stroke::new(1.0, gcol),
            );
            p.line_segment(
                [
                    Pos2::new(thumb_rect.center().x + 2.0, cy - 4.0),
                    Pos2::new(thumb_rect.center().x + 2.0, cy + 4.0),
                ],
                Stroke::new(1.0, gcol),
            );
        }

        ui.add_space(2.0);
        // Clickable discrete level labels
        ui.horizontal(|ui| {
            for (i, (val, _)) in levels.iter().enumerate() {
                if i > 0 {
                    ui.add_space(
                        ((ui.available_width() - 26.0 * (count - i) as f32) / (count - i) as f32)
                            .max(3.0),
                    );
                }
                let act = i == active_idx;
                let lc = if act && is_max {
                    if dark {
                        Color32::from_rgb(0xC4, 0xB5, 0xFD)
                    } else {
                        Color32::from_rgb(0x7C, 0x3A, 0xED)
                    }
                } else if act {
                    if dark {
                        Color32::from_rgb(0xF4, 0xF4, 0xF5)
                    } else {
                        Color32::from_rgb(0x18, 0x18, 0x1B)
                    }
                } else {
                    Color32::from_rgb(0x71, 0x71, 0x7A)
                };
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new(effort_label_zh(val))
                                .size(9.8)
                                .strong()
                                .color(lc),
                        )
                        .frame(false),
                    )
                    .clicked()
                {
                    committed = Some(i);
                }
            }
        });
    });

    // Only animate while visible (0% CPU when popover is closed)
    ui.ctx().request_repaint_after(Duration::from_millis(33));
    committed
}
