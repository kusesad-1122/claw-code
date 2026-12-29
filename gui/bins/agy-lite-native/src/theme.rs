//! Codex & Antigravity design tokens, 29 theme presets, 11 accent colors,
//! Codex-matched macOS system font loading with TRUE Regular + Semibold families:
//! - UI Regular: `SF Pro` (`SFNS.ttf`, `wght=415`, `opsz=17`) + `PingFangSC-Regular`
//! - UI Semibold: `SF Pro` (`SFNS.ttf`, `wght=620`, `opsz=17`) + `PingFangSC-Semibold`
//! - Code Regular: `SF Mono` (`SFNSMono.ttf`, `wght=465`, `YAXS=322.0`) + `PingFangSC-Regular`
//! - Code Semibold: `SF Mono` (`SFNSMono.ttf`, `wght=620`, `YAXS=332.0`) + `PingFangSC-Semibold`
//!
//! Also hosts the monochrome metallic Antigravity arch vector mark.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::epaint::text::{Blob, FontTweak, VariationCoords};
use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Painter, Pos2,
    Rect, RichText, Shadow, Stroke, Style, TextStyle, Theme, ThemePreference, Vec2, Visuals,
};

#[must_use]
pub fn semibold_family() -> FontFamily {
    FontFamily::Name(Arc::from("semibold"))
}

#[must_use]
pub fn mono_semibold_family() -> FontFamily {
    FontFamily::Name(Arc::from("mono-semibold"))
}

/// True Semibold text using real `SF Pro Semibold` + `PingFang SC Semibold`
/// (unlike `RichText::strong()`, which in `egui` only changes color).
#[must_use]
pub fn strong_text(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .font(FontId::new(size, semibold_family()))
        .color(color)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Polarity {
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub polarity: Polarity,
    pub surface: Color32,
    pub surface_secondary: Color32,
    pub surface_tertiary: Color32,
    pub sidebar_bg: Color32,
    pub sidebar_divider: Color32,
    pub sidebar_hover: Color32,
    pub sidebar_active: Color32,
    pub text: Color32,
    pub text_emphasis: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub hover: Color32,
    pub active: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub purple: Color32,
    pub add: Color32,
    pub add_bg: Color32,
    pub del: Color32,
    pub del_bg: Color32,
    pub warn: Color32,
    pub user_bubble: Color32,
    pub code_bg: Color32,
    pub inline_code_bg: Color32,
    pub composer_bg: Color32,
    pub composer_outer: Color32,
    pub composer_border: Color32,
    pub menu_bg: Color32,
    pub menu_border: Color32,
    pub send_idle: Color32,
    pub send_ready: Color32,
    pub send_stop: Color32,
    pub send_stop_fg: Color32,
    pub shadow_color: Color32,
}

impl Palette {
    #[must_use]
    pub fn build(preset: &str, variant: &str, accent_id: &str, is_dark_pref: bool) -> Self {
        let dark = match variant {
            "dark" => true,
            "light" => false,
            _ => is_dark_pref,
        };
        let mut p = if dark {
            Self::base_dark()
        } else {
            Self::base_light()
        };
        apply_preset(&mut p, preset, dark);
        apply_accent(&mut p, accent_id, dark);
        p
    }

    fn base_dark() -> Self {
        Self {
            polarity: Polarity::Dark,
            surface: Color32::from_rgb(0x13, 0x13, 0x16),
            surface_secondary: Color32::from_rgb(0x1C, 0x1C, 0x20),
            surface_tertiary: Color32::from_rgb(0x26, 0x26, 0x2B),
            sidebar_bg: Color32::from_rgb(0x0D, 0x0D, 0x10),
            sidebar_divider: Color32::from_rgba_unmultiplied(255, 255, 255, 18),
            sidebar_hover: Color32::from_rgba_unmultiplied(255, 255, 255, 20),
            sidebar_active: Color32::from_rgba_unmultiplied(255, 255, 255, 34),
            text: Color32::from_rgb(0xEC, 0xEC, 0xEC),
            text_emphasis: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            text_secondary: Color32::from_rgba_unmultiplied(255, 255, 255, 170),
            text_muted: Color32::from_rgba_unmultiplied(255, 255, 255, 108),
            border: Color32::from_rgba_unmultiplied(255, 255, 255, 23),
            border_strong: Color32::from_rgba_unmultiplied(255, 255, 255, 42),
            hover: Color32::from_rgba_unmultiplied(255, 255, 255, 24),
            active: Color32::from_rgba_unmultiplied(255, 255, 255, 42),
            accent: Color32::from_rgb(0x33, 0x9C, 0xFF),
            accent_soft: Color32::from_rgba_unmultiplied(0x33, 0x9C, 0xFF, 42),
            purple: Color32::from_rgb(0xB3, 0x88, 0xFF),
            add: Color32::from_rgb(0x2E, 0xD5, 0x73),
            add_bg: Color32::from_rgba_unmultiplied(0x2E, 0xD5, 0x73, 30),
            del: Color32::from_rgb(0xFF, 0x6B, 0x6B),
            del_bg: Color32::from_rgba_unmultiplied(0xFF, 0x6B, 0x6B, 30),
            warn: Color32::from_rgb(0xF5, 0x9E, 0x0B),
            user_bubble: Color32::from_rgb(0x26, 0x26, 0x28),
            code_bg: Color32::from_rgb(0x1C, 0x1C, 0x1F),
            inline_code_bg: Color32::from_rgb(0x2A, 0x2A, 0x2F),
            composer_bg: Color32::from_rgb(0x20, 0x20, 0x23),
            composer_outer: Color32::from_rgba_unmultiplied(255, 255, 255, 8),
            composer_border: Color32::from_rgba_unmultiplied(255, 255, 255, 20),
            menu_bg: Color32::from_rgb(0x1F, 0x1F, 0x22),
            menu_border: Color32::from_rgba_unmultiplied(255, 255, 255, 32),
            send_idle: Color32::from_rgb(0x49, 0x60, 0x88),
            send_ready: Color32::from_rgb(0x33, 0x9C, 0xFF),
            send_stop: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            send_stop_fg: Color32::from_rgb(0x16, 0x16, 0x18),
            shadow_color: Color32::from_rgba_unmultiplied(0, 0, 0, 140),
        }
    }

    fn base_light() -> Self {
        Self {
            polarity: Polarity::Light,
            surface: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            surface_secondary: Color32::from_rgb(0xF6, 0xF6, 0xF7),
            surface_tertiary: Color32::from_rgb(0xEC, 0xEC, 0xEF),
            sidebar_bg: Color32::from_rgb(0xF3, 0xF3, 0xF4),
            sidebar_divider: Color32::from_rgba_unmultiplied(0, 0, 0, 18),
            sidebar_hover: Color32::from_rgba_unmultiplied(0, 0, 0, 18),
            sidebar_active: Color32::from_rgba_unmultiplied(0, 0, 0, 30),
            text: Color32::from_rgb(0x1B, 0x1B, 0x1E),
            text_emphasis: Color32::from_rgb(0x09, 0x09, 0x0B),
            text_secondary: Color32::from_rgba_unmultiplied(13, 13, 15, 174),
            text_muted: Color32::from_rgba_unmultiplied(13, 13, 15, 122),
            border: Color32::from_rgba_unmultiplied(0, 0, 0, 22),
            border_strong: Color32::from_rgba_unmultiplied(0, 0, 0, 42),
            hover: Color32::from_rgba_unmultiplied(0, 0, 0, 19),
            active: Color32::from_rgba_unmultiplied(0, 0, 0, 36),
            accent: Color32::from_rgb(0x01, 0x69, 0xCC),
            accent_soft: Color32::from_rgba_unmultiplied(0x01, 0x69, 0xCC, 30),
            purple: Color32::from_rgb(0x7C, 0x3A, 0xED),
            add: Color32::from_rgb(0x16, 0xA3, 0x4A),
            add_bg: Color32::from_rgba_unmultiplied(0x16, 0xA3, 0x4A, 28),
            del: Color32::from_rgb(0xDC, 0x26, 0x26),
            del_bg: Color32::from_rgba_unmultiplied(0xDC, 0x26, 0x26, 26),
            warn: Color32::from_rgb(0xD9, 0x77, 0x06),
            user_bubble: Color32::from_rgb(0xF1, 0xF1, 0xF3),
            code_bg: Color32::from_rgb(0xF6, 0xF6, 0xF8),
            inline_code_bg: Color32::from_rgb(0xEF, 0xEF, 0xF2),
            composer_bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            composer_outer: Color32::from_rgba_unmultiplied(0, 0, 0, 10),
            composer_border: Color32::from_rgba_unmultiplied(0, 0, 0, 20),
            menu_bg: Color32::from_rgb(0xFC, 0xFC, 0xFD),
            menu_border: Color32::from_rgba_unmultiplied(0, 0, 0, 26),
            send_idle: Color32::from_rgb(0x9E, 0xBD, 0xE6),
            send_ready: Color32::from_rgb(0x01, 0x69, 0xCC),
            send_stop: Color32::from_rgb(0x11, 0x11, 0x13),
            send_stop_fg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            shadow_color: Color32::from_rgba_unmultiplied(0, 0, 0, 38),
        }
    }

    #[must_use]
    pub fn is_dark(&self) -> bool {
        self.polarity == Polarity::Dark
    }
}

fn apply_preset(p: &mut Palette, preset: &str, dark: bool) {
    let set_dark = |p: &mut Palette, surf: u32, sb: u32, comp: u32| {
        p.surface = hex(surf);
        p.sidebar_bg = hex(sb);
        p.composer_bg = hex(comp);
        p.surface_secondary = hex(comp);
        p.menu_bg = hex(comp);
    };
    let set_light = |p: &mut Palette, surf: u32, sb: u32| {
        p.surface = hex(surf);
        p.sidebar_bg = hex(sb);
    };
    match (preset, dark) {
        ("ayu", true) => set_dark(p, 0x0D1017, 0x0A0E14, 0x131721),
        ("catppuccin", true) => {
            set_dark(p, 0x1E1E2E, 0x181825, 0x252538);
            p.purple = hex(0xCBA6F7);
        }
        ("catppuccin", false) => set_light(p, 0xEFF1F5, 0xE6E9EF),
        ("absolutely", true) => set_dark(p, 0x1C1917, 0x161412, 0x26221E),
        ("absolutely", false) => set_light(p, 0xFCFBF9, 0xF5F2EC),
        ("dracula", true) => {
            set_dark(p, 0x282A36, 0x21222C, 0x303341);
            p.purple = hex(0xBD93F9);
        }
        ("everforest", true) => set_dark(p, 0x2D353B, 0x272E33, 0x343F44),
        ("everforest", false) => set_light(p, 0xFDF6E3, 0xF4F0D9),
        ("github", true) => set_dark(p, 0x0D1117, 0x010409, 0x161B22),
        ("github", false) => set_light(p, 0xFFFFFF, 0xF6F8FA),
        ("gruvbox", true) => set_dark(p, 0x282828, 0x1D2021, 0x32302F),
        ("gruvbox", false) => set_light(p, 0xFBF1C7, 0xF2E5BC),
        ("linear", true) => set_dark(p, 0x0F1014, 0x0B0C0F, 0x17181D),
        ("linear", false) => set_light(p, 0xFCFCFD, 0xF4F5F7),
        ("lobster", true) => set_dark(p, 0x1C1214, 0x140C0E, 0x271A1D),
        ("material", true) => set_dark(p, 0x263238, 0x1E272C, 0x2E3C43),
        ("matrix", true) => set_dark(p, 0x050B07, 0x030704, 0x0A150E),
        ("monokai", true) => set_dark(p, 0x272822, 0x1E1F1C, 0x31322B),
        ("night-owl", true) => set_dark(p, 0x011627, 0x01111D, 0x0B253A),
        ("nord", true) => set_dark(p, 0x2E3440, 0x272C36, 0x3B4252),
        ("notion", true) => set_dark(p, 0x191919, 0x202020, 0x252525),
        ("notion", false) => set_light(p, 0xFFFFFF, 0xF7F7F5),
        ("og", true) => set_dark(p, 0x0E0E0F, 0x09090A, 0x171719),
        ("oscurange", true) => set_dark(p, 0x141210, 0x0E0D0B, 0x1D1A17),
        ("one", true) => set_dark(p, 0x282C34, 0x21252B, 0x2C313C),
        ("one", false) => set_light(p, 0xFAFAFA, 0xF0F0F2),
        ("proof", false) => set_light(p, 0xFFFDF8, 0xF7F3EA),
        ("raycast", true) => set_dark(p, 0x18181B, 0x121214, 0x222226),
        ("raycast", false) => set_light(p, 0xFFFFFF, 0xF5F5F7),
        ("rose-pine", true) => set_dark(p, 0x191724, 0x15131F, 0x1F1D2E),
        ("rose-pine", false) => set_light(p, 0xFAF4ED, 0xF2E9E1),
        ("sentry", true) => set_dark(p, 0x181223, 0x130E1C, 0x221A30),
        ("solarized", true) => set_dark(p, 0x002B36, 0x00212B, 0x073642),
        ("solarized", false) => set_light(p, 0xFDF6E3, 0xEEE8D5),
        ("vercel", true) => set_dark(p, 0x0A0A0A, 0x000000, 0x141414),
        ("vercel", false) => set_light(p, 0xFFFFFF, 0xFAFAFA),
        ("vscode-plus", true) => set_dark(p, 0x1E1E1E, 0x252526, 0x2A2A2C),
        ("vscode-plus", false) => set_light(p, 0xFFFFFF, 0xF3F3F3),
        ("xcode", true) => set_dark(p, 0x1F1F24, 0x26262B, 0x2B2B31),
        ("xcode", false) => set_light(p, 0xFFFFFF, 0xF5F5F7),
        _ => {}
    }
}

pub fn accent_color(id: &str, dark: bool) -> Color32 {
    match id {
        "cyan" => hex(0x0891B2),
        "green" => hex(0x04A140),
        "lime" => hex(0x65A30D),
        "magenta" => hex(0xC026D3),
        "neutral" => {
            if dark {
                hex(0xE5E5E7)
            } else {
                hex(0x1C1C1E)
            }
        }
        "orange" => hex(0xEA580C),
        "pink" => hex(0xDB2777),
        "purple" => hex(0x7C3AED),
        "slate" => hex(0x475569),
        "yellow" => hex(0xCA8A04),
        _ => {
            if dark {
                hex(0x339CFF)
            } else {
                hex(0x0169CC)
            }
        }
    }
}

fn apply_accent(p: &mut Palette, accent_id: &str, dark: bool) {
    let ac = accent_color(accent_id, dark);
    p.accent = ac;
    p.send_ready = ac;
    p.accent_soft =
        Color32::from_rgba_unmultiplied(ac.r(), ac.g(), ac.b(), if dark { 42 } else { 30 });
}

#[must_use]
pub const fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb(
        ((rgb >> 16) & 0xFF) as u8,
        ((rgb >> 8) & 0xFF) as u8,
        (rgb & 0xFF) as u8,
    )
}

fn read_be_u16(data: &[u8], off: usize) -> Option<u16> {
    let b = data.get(off..off.checked_add(2)?)?;
    Some(u16::from_be_bytes([b[0], b[1]]))
}

fn read_be_u32(data: &[u8], off: usize) -> Option<u32> {
    let b = data.get(off..off.checked_add(4)?)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

fn ttc_face_ps_name(data: &[u8], face_off: usize) -> Option<String> {
    let num_tables = usize::from(read_be_u16(data, face_off.checked_add(4)?)?);
    let mut name_table = None;
    for i in 0..num_tables {
        let rec = face_off.checked_add(12)?.checked_add(i.checked_mul(16)?)?;
        let tag = data.get(rec..rec.checked_add(4)?)?;
        if tag == b"name" {
            let toff = usize::try_from(read_be_u32(data, rec.checked_add(8)?)?).ok()?;
            let tlen = usize::try_from(read_be_u32(data, rec.checked_add(12)?)?).ok()?;
            name_table = Some((toff, tlen));
            break;
        }
    }
    let (no, nl) = name_table?;
    let nt = data.get(no..no.checked_add(nl)?)?;
    let count = usize::from(read_be_u16(nt, 2)?);
    let storage = usize::from(read_be_u16(nt, 4)?);
    let mut fallback = None;
    for i in 0..count {
        let rec = 6_usize.checked_add(i.checked_mul(12)?)?;
        let pid = read_be_u16(nt, rec)?;
        let lid = read_be_u16(nt, rec + 4)?;
        let nid = read_be_u16(nt, rec + 6)?;
        if nid != 6 || (pid != 3 && pid != 1) {
            continue;
        }
        let slen = usize::from(read_be_u16(nt, rec + 8)?);
        let soff = usize::from(read_be_u16(nt, rec + 10)?);
        let start = storage.checked_add(soff)?;
        let raw = nt.get(start..start.checked_add(slen)?)?;
        let decoded = if pid == 3 {
            let units: Vec<u16> = raw
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16(&units).ok()?
        } else {
            raw.iter().map(|&b| char::from(b)).collect()
        };
        if pid == 3 && lid == 0x0409 {
            return Some(decoded);
        }
        fallback = Some(decoded);
    }
    fallback
}

/// Extracts a single standalone OpenType/TrueType face from a `.ttc` collection
/// so only the selected face stays resident in RAM (~12.6 MB vs ~75 MB).
pub fn extract_ttc_face_by_ps_name(data: &[u8], target_ps: &str) -> Option<Vec<u8>> {
    if data.get(0..4)? != b"ttcf" {
        return None;
    }
    let num_fonts = usize::try_from(read_be_u32(data, 8)?).ok()?;
    let mut target_off = None;
    for i in 0..num_fonts {
        let off =
            usize::try_from(read_be_u32(data, 12_usize.checked_add(i.checked_mul(4)?)?)?).ok()?;
        if ttc_face_ps_name(data, off).as_deref() == Some(target_ps) {
            target_off = Some(off);
            break;
        }
    }
    let face_off = target_off?;
    let sfnt_ver = read_be_u32(data, face_off)?;
    let num_tables = usize::from(read_be_u16(data, face_off.checked_add(4)?)?);
    let mut tables: Vec<([u8; 4], u32, &[u8])> = Vec::with_capacity(num_tables);
    for i in 0..num_tables {
        let rec = face_off.checked_add(12)?.checked_add(i.checked_mul(16)?)?;
        let tag_s = data.get(rec..rec.checked_add(4)?)?;
        let tag = [tag_s[0], tag_s[1], tag_s[2], tag_s[3]];
        let csum = read_be_u32(data, rec.checked_add(4)?)?;
        let toff = usize::try_from(read_be_u32(data, rec.checked_add(8)?)?).ok()?;
        let tlen = usize::try_from(read_be_u32(data, rec.checked_add(12)?)?).ok()?;
        let slice = data.get(toff..toff.checked_add(tlen)?)?;
        tables.push((tag, csum, slice));
    }
    tables.sort_by_key(|(tag, _, _)| *tag);

    let dir_size = 12_usize.checked_add(num_tables.checked_mul(16)?)?;
    let total_payload: usize = tables.iter().map(|(_, _, s)| (s.len() + 3) & !3).sum();
    let mut out = Vec::with_capacity(dir_size.checked_add(total_payload)?);
    let nt_u16 = u16::try_from(num_tables).ok()?;
    let max_pow2 = nt_u16.next_power_of_two() / if nt_u16.is_power_of_two() { 1 } else { 2 };
    let search_range = max_pow2.saturating_mul(16);
    let entry_selector = max_pow2.trailing_zeros() as u16;
    let range_shift = nt_u16.saturating_mul(16).saturating_sub(search_range);
    out.extend_from_slice(&sfnt_ver.to_be_bytes());
    out.extend_from_slice(&nt_u16.to_be_bytes());
    out.extend_from_slice(&search_range.to_be_bytes());
    out.extend_from_slice(&entry_selector.to_be_bytes());
    out.extend_from_slice(&range_shift.to_be_bytes());

    let mut cur_off = dir_size;
    for (tag, csum, slice) in &tables {
        out.extend_from_slice(tag);
        out.extend_from_slice(&csum.to_be_bytes());
        out.extend_from_slice(&u32::try_from(cur_off).ok()?.to_be_bytes());
        out.extend_from_slice(&u32::try_from(slice.len()).ok()?.to_be_bytes());
        cur_off = cur_off.checked_add((slice.len() + 3) & !3)?;
    }
    for (_, _, slice) in &tables {
        out.extend_from_slice(slice);
        let pad = (4 - (slice.len() % 4)) % 4;
        out.resize(out.len() + pad, 0);
    }
    Some(out)
}

fn find_pingfang_ttc() -> Option<PathBuf> {
    let assets_root = Path::new("/System/Library/AssetsV2");
    let entries = fs::read_dir(assets_root).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        if !name
            .to_string_lossy()
            .starts_with("com_apple_MobileAsset_Font")
        {
            continue;
        }
        let Ok(sub_entries) = fs::read_dir(entry.path()) else {
            continue;
        };
        for sub in sub_entries.flatten() {
            let candidate = sub.path().join("AssetData/PingFang.ttc");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

type LoadedFont = (&'static str, Vec<u8>);

fn load_codex_cjk_fonts() -> (Option<LoadedFont>, Option<LoadedFont>) {
    if let Some(ttc_path) = find_pingfang_ttc()
        && let Ok(ttc_bytes) = fs::read(&ttc_path)
    {
        let reg = extract_ttc_face_by_ps_name(&ttc_bytes, "PingFangSC-Regular")
            .map(|b| ("PingFangSC", b));
        let semi = extract_ttc_face_by_ps_name(&ttc_bytes, "PingFangSC-Semibold")
            .map(|b| ("PingFangSCSemibold", b));
        // `ttc_bytes` (~75 MB) is dropped immediately; only the two ~12.5 MB faces remain.
        if reg.is_some() {
            return (reg, semi);
        }
    }
    let fallback = fs::read("/System/Library/Fonts/Hiragino Sans GB.ttc")
        .ok()
        .map(|b| ("HiraginoSansGB", b));
    (fallback, None)
}

/// Loads Codex-matched macOS system fonts with genuine Regular + Semibold families:
/// - `Proportional`: `SFNS` (`wght=415`, `opsz=17`) + `PingFangSC-Regular`
/// - `Name("semibold")`: `SFNS` (`wght=620`, `opsz=17`) + `PingFangSC-Semibold`
/// - `Monospace`: `SFNSMono` (`wght=465`, `YAXS=322.0`) + `PingFangSC-Regular`
/// - `Name("mono-semibold")`: `SFNSMono` (`wght=620`, `YAXS=332.0`) + `PingFangSC-Semibold`
///
/// `SFNS` and `SFNSMono` share `Arc` blobs between weights (zero duplicate RAM).
/// Hinting is disabled (`Some(false)`) to match macOS Retina CoreText anti-aliasing.
pub fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let semi_fam = semibold_family();
    let mono_semi_fam = mono_semibold_family();

    let mut prop_list = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut mono_list = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    let mut semi_list = prop_list.clone();
    let mut mono_semi_list = mono_list.clone();

    if let Ok(bytes) = fs::read("/System/Library/Fonts/SFNS.ttf") {
        let blob: Blob = Arc::new(bytes);
        let mut reg = FontData::from_blob(Arc::clone(&blob), 0);
        reg.tweak = FontTweak {
            hinting: Some(false),
            coords: VariationCoords::new([("wght", 415.0), ("opsz", 17.0)]),
            ..FontTweak::default()
        };
        fonts.font_data.insert("SFNS".to_owned(), Arc::new(reg));
        prop_list.insert(0, "SFNS".to_owned());

        let mut semi = FontData::from_blob(blob, 0);
        semi.tweak = FontTweak {
            hinting: Some(false),
            coords: VariationCoords::new([("wght", 620.0), ("opsz", 17.0)]),
            ..FontTweak::default()
        };
        fonts
            .font_data
            .insert("SFNSSemibold".to_owned(), Arc::new(semi));
        semi_list.insert(0, "SFNSSemibold".to_owned());
    }

    if let Ok(bytes) = fs::read("/System/Library/Fonts/SFNSMono.ttf") {
        let blob: Blob = Arc::new(bytes);
        let mut reg = FontData::from_blob(Arc::clone(&blob), 0);
        reg.tweak = FontTweak {
            hinting: Some(false),
            coords: VariationCoords::new([("wght", 465.0), ("YAXS", 322.0)]),
            ..FontTweak::default()
        };
        fonts.font_data.insert("SFNSMono".to_owned(), Arc::new(reg));
        mono_list.insert(0, "SFNSMono".to_owned());

        let mut semi = FontData::from_blob(blob, 0);
        semi.tweak = FontTweak {
            hinting: Some(false),
            coords: VariationCoords::new([("wght", 620.0), ("YAXS", 332.0)]),
            ..FontTweak::default()
        };
        fonts
            .font_data
            .insert("SFNSMonoSemibold".to_owned(), Arc::new(semi));
        mono_semi_list.insert(0, "SFNSMonoSemibold".to_owned());
    }

    let (cjk_reg, cjk_semi) = load_codex_cjk_fonts();
    if let Some((name, bytes)) = cjk_reg {
        let blob: Blob = Arc::new(bytes);
        let mut data = FontData::from_blob(Arc::clone(&blob), 0);
        data.tweak = FontTweak {
            hinting: Some(false),
            ..FontTweak::default()
        };
        fonts.font_data.insert(name.to_owned(), Arc::new(data));
        let p_idx = usize::from(prop_list.first().map(String::as_str) == Some("SFNS"));
        prop_list.insert(p_idx, name.to_owned());
        let m_idx = usize::from(mono_list.first().map(String::as_str) == Some("SFNSMono"));
        mono_list.insert(m_idx, name.to_owned());

        if let Some((sname, sbytes)) = cjk_semi {
            let mut sdata = FontData::from_owned(sbytes);
            sdata.tweak = FontTweak {
                hinting: Some(false),
                ..FontTweak::default()
            };
            fonts.font_data.insert(sname.to_owned(), Arc::new(sdata));
            let sp_idx = usize::from(semi_list.first().map(String::as_str) == Some("SFNSSemibold"));
            semi_list.insert(sp_idx, sname.to_owned());
            let sm_idx =
                usize::from(mono_semi_list.first().map(String::as_str) == Some("SFNSMonoSemibold"));
            mono_semi_list.insert(sm_idx, sname.to_owned());
        } else {
            let sp_idx = usize::from(semi_list.first().map(String::as_str) == Some("SFNSSemibold"));
            semi_list.insert(sp_idx, name.to_owned());
            let sm_idx =
                usize::from(mono_semi_list.first().map(String::as_str) == Some("SFNSMonoSemibold"));
            mono_semi_list.insert(sm_idx, name.to_owned());
        }
    }

    fonts.families.insert(FontFamily::Proportional, prop_list);
    fonts.families.insert(FontFamily::Monospace, mono_list);
    fonts.families.insert(semi_fam, semi_list);
    fonts.families.insert(mono_semi_fam, mono_semi_list);
    ctx.set_fonts(fonts);
}

/// Applies the active palette and font scale to the `egui` context.
pub fn apply_style(ctx: &egui::Context, pal: &Palette, font_size: f32) {
    let mut visuals = if pal.is_dark() {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    visuals.panel_fill = pal.surface;
    visuals.window_fill = pal.menu_bg;
    visuals.faint_bg_color = pal.surface_secondary;
    visuals.extreme_bg_color = pal.code_bg;
    visuals.override_text_color = Some(pal.text);
    visuals.hyperlink_color = pal.accent;
    visuals.selection.bg_fill = pal.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0, pal.accent);
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.menu_corner_radius = CornerRadius::same(10);
    visuals.window_stroke = Stroke::new(1.0, pal.menu_border);
    visuals.window_shadow = Shadow {
        offset: [0, 10],
        blur: 28,
        spread: 0,
        color: pal.shadow_color,
    };
    visuals.popup_shadow = visuals.window_shadow;
    visuals.widgets.noninteractive.bg_fill = Color32::TRANSPARENT;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, pal.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, pal.text);
    visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, pal.text);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);
    visuals.widgets.hovered.bg_fill = pal.hover;
    visuals.widgets.hovered.weak_bg_fill = pal.hover;
    visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, pal.text_emphasis);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);
    visuals.widgets.active.bg_fill = pal.active;
    visuals.widgets.active.weak_bg_fill = pal.active;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, pal.text_emphasis);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);

    let mut style = Style {
        visuals,
        animation_time: 0.14,
        ..Style::default()
    };
    style.text_styles.insert(
        TextStyle::Body,
        FontId::new(font_size, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new((font_size - 0.5).max(11.5), FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new((font_size - 2.0).max(10.5), FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new((font_size + 7.5).max(18.0), semibold_family()),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new((font_size - 1.3).max(11.0), FontFamily::Monospace),
    );
    style.spacing.item_spacing = Vec2::new(6.0, 4.0);
    style.spacing.button_padding = Vec2::new(8.0, 4.0);
    style.spacing.window_margin = Margin::symmetric(7, 4);
    style.spacing.menu_margin = Margin::symmetric(6, 4);
    style.spacing.scroll.floating = true;
    style.spacing.scroll.bar_width = 5.0;
    // Prevent UI labels on clickable rows/pills from swallowing clicks or drag-selecting chrome.
    // Chat bubbles, markdown prose, code blocks, tool output, and file previews opt into `.selectable(true)`.
    style.interaction.selectable_labels = false;
    style.interaction.multi_widget_text_select = false;

    let theme = if pal.is_dark() {
        ctx.set_theme(ThemePreference::Dark);
        Theme::Dark
    } else {
        ctx.set_theme(ThemePreference::Light);
        Theme::Light
    };
    ctx.set_style_of(theme, style);
}

/// Draws the monochrome metallic Antigravity arch `A` mark cleanly at any size.
#[expect(dead_code, reason = "replaced by Claw Code emblem")]
pub fn paint_agy_arch(painter: &Painter, rect: Rect, dark: bool, phase_shift: Option<f32>) {
    let s = rect.width().min(rect.height()) / 64.0;
    let ox = rect.center().x - 32.0 * s;
    let oy = rect.center().y - 32.0 * s;
    let pt = |x: f32, y: f32| Pos2::new(ox + x * s, oy + y * s);

    // Render as a smooth thick anti-aliased arch stroke with rounded feet (zero concave polygon artifacts).
    let mut spine = Vec::with_capacity(41);
    for i in 0..=40 {
        let t = (i as f32 / 40.0) * 2.0 - 1.0; // -1..1
        let x = 32.0 + t * 18.8;
        let y = 16.5 + t.abs().powf(1.55) * 32.5;
        spine.push(pt(x, y));
    }
    let thickness = 11.4 * s;
    let segments = spine.len() - 1;
    for i in 0..segments {
        let y_frac = ((spine[i].y + spine[i + 1].y) * 0.5 - oy) / (64.0 * s);
        let col = if let Some(p) = phase_shift {
            let wave = (y_frac * 2.0 + (spine[i].x - ox) / (64.0 * s) - p * 2.0).sin() * 0.5 + 0.5;
            if dark {
                let c = (118.0 + wave * 95.0) as u8;
                Color32::from_rgb(c, c, c.saturating_add(6))
            } else {
                let c = (140.0 + wave * 68.0) as u8;
                Color32::from_rgb(c, c, c)
            }
        } else if dark {
            let t = ((y_frac - 0.25) / 0.62).clamp(0.0, 1.0);
            let c = (86.0 * (1.0 - t) + 28.0 * t) as u8;
            Color32::from_rgb(c, c, c.saturating_add(6))
        } else {
            let t = ((y_frac - 0.25) / 0.62).clamp(0.0, 1.0);
            let c = (42.0 * (1.0 - t) + 92.0 * t) as u8;
            Color32::from_rgb(c, c, c.saturating_add(4))
        };
        painter.line_segment([spine[i], spine[i + 1]], Stroke::new(thickness, col));
        painter.circle_filled(spine[i], thickness * 0.5, col);
    }
    if let Some(last) = spine.last() {
        let end_col = if dark {
            if phase_shift.is_some() {
                Color32::from_rgb(138, 138, 144)
            } else {
                Color32::from_rgb(28, 28, 34)
            }
        } else if phase_shift.is_some() {
            Color32::from_rgb(155, 155, 155)
        } else {
            Color32::from_rgb(92, 92, 96)
        };
        painter.circle_filled(*last, thickness * 0.5, end_col);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_distinct_pingfang_regular_and_semibold() {
        let (reg, semi) = load_codex_cjk_fonts();
        let (rname, rbytes) = reg.expect("PingFangSC-Regular or fallback should load");
        let (sname, sbytes) = semi.expect("PingFangSC-Semibold should load from PingFang.ttc");
        eprintln!(
            "loaded cjk: reg={rname} ({} bytes), semi={sname} ({} bytes)",
            rbytes.len(),
            sbytes.len()
        );
        assert_eq!(rname, "PingFangSC");
        assert_eq!(sname, "PingFangSCSemibold");
        assert_ne!(rbytes, sbytes);

        let ctx = egui::Context::default();
        configure_fonts(&ctx);
        let (reg_bmp_cov, semi_bmp_cov, reg_w, semi_w) = ctx.fonts_mut(|f| {
            let prop_id = FontId::new(28.0, FontFamily::Proportional);
            let semi_id = FontId::new(28.0, semibold_family());
            let prop_chars = f.characters(&FontFamily::Proportional).get(&'必').cloned();
            let semi_chars = f.characters(&semibold_family()).get(&'必').cloned();
            let prop_3 = f.characters(&FontFamily::Proportional).get(&'3').cloned();
            let semi_3 = f.characters(&semibold_family()).get(&'3').cloned();
            eprintln!("face '必': prop={prop_chars:?} semi={semi_chars:?}");
            eprintln!("face '3':  prop={prop_3:?} semi={semi_3:?}");
            eprintln!("families: {:?}", f.families());
            assert_eq!(
                prop_chars.as_deref(),
                Some(&["PingFangSC".to_owned()][..]),
                "Proportional CJK should resolve to PingFangSC"
            );
            assert_eq!(
                semi_chars.as_deref(),
                Some(&["PingFangSCSemibold".to_owned()][..]),
                "Semibold CJK should resolve to PingFangSCSemibold"
            );
            assert_eq!(
                prop_3
                    .as_deref()
                    .and_then(<[String]>::first)
                    .map(String::as_str),
                Some("SFNS"),
                "Proportional ASCII should resolve first to SFNS"
            );
            assert_eq!(
                semi_3
                    .as_deref()
                    .and_then(<[String]>::first)
                    .map(String::as_str),
                Some("SFNSSemibold"),
                "Semibold ASCII should resolve first to SFNSSemibold"
            );
            let rg = f.layout_no_wrap("必须提前说透".to_owned(), prop_id, Color32::BLACK);
            let sg = f.layout_no_wrap("必须提前说透".to_owned(), semi_id, Color32::BLACK);
            let r_faces: Vec<_> = rg
                .rows
                .iter()
                .flat_map(|r| r.glyphs.iter().map(|g| g.chr))
                .collect();
            let s_faces: Vec<_> = sg
                .rows
                .iter()
                .flat_map(|r| r.glyphs.iter().map(|g| g.chr))
                .collect();
            let f_res = f.font_image_resolution();
            eprintln!(
                "layout reg={:?} ({} chars) semi={:?} ({} chars) atlas={f_res:?}",
                rg.size(),
                r_faces.len(),
                sg.size(),
                s_faces.len(),
            );
            (rg.size().x, sg.size().x, r_faces.len(), s_faces.len())
        });
        assert!(reg_bmp_cov > 0.0 && semi_bmp_cov > 0.0);
        assert_eq!(reg_w, semi_w);
    }
}
