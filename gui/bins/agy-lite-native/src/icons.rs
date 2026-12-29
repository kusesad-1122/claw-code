//! Official brand logo rasterizer (`resvg` for SVGs, `image` for PNG/JPEG/WebP)
//! plus crisp thin-stroke vector icons drawn directly via `egui::Painter` (zero emojis).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use egui::{
    Color32, ColorImage, Context, CornerRadius, Painter, Pos2, Rect, Stroke, TextureHandle,
    TextureOptions, Vec2,
};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{Options, Tree};

use crate::local_data::home_dir;

const CLAW_LOGO_PNG: &[u8] = include_bytes!("../assets/brand/claw_logo.png");
const ANTIGRAVITY_LOGO_PNG: &[u8] = include_bytes!("../assets/brand/antigravity_logo.png");
const GEMINI_LOGO_PNG: &[u8] = include_bytes!("../assets/brand/gemini_logo.png");
const CLAUDE_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/claude_logo.svg");
const GDRIVE_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/gdrive_logo.svg");
const CHROME_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/chrome_logo.svg");
const GITHUB_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/github_logo.svg");
const EXA_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/exa_logo.svg");
const OPENAI_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/openai_logo.svg");
const ANTHROPIC_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/anthropic_logo.svg");
const OLLAMA_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/ollama_logo.svg");
const XAI_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/xai_logo.svg");
const QWEN_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/qwen_logo.svg");
const DEEPSEEK_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/deepseek_logo.svg");
const MCP_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/mcp_logo.svg");
const RUST_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/rust_logo.svg");
const GIT_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/git_logo.svg");
const CLOUDFLARE_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/cloudflare_logo.svg");
const CANVA_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/canva_logo.svg");
const FIGMA_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/figma_logo.svg");
const NOTION_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/notion_logo.svg");
const LINEAR_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/linear_logo.svg");
const SUPABASE_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/supabase_logo.svg");
const DOCKER_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/docker_logo.svg");
const PYTHON_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/python_logo.svg");
const NODEJS_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/nodejs_logo.svg");
const VERCEL_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/vercel_logo.svg");
const ALIBABA_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/alibabacloud_logo.svg");
const EXCEL_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/excel_logo.svg");
const WORD_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/word_logo.svg");
const SERVER_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/server_logo.svg");
const PLUGIN_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/plugin_logo.svg");
const SKILL_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/skill_logo.svg");
const HOOK_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/hook_logo.svg");
const MACOS_CONTROL_LOGO_PNG: &[u8] = include_bytes!("../assets/brand/macos_control_logo.png");
const AGY_ARCH_DARK_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1">
<stop offset="0%" stop-color="#5a5a64"/><stop offset="55%" stop-color="#3a3a42"/><stop offset="100%" stop-color="#1b1b1f"/>
</linearGradient></defs>
<path fill="url(#g)" d="M32 10.5C40.4 10.5 46.8 22.8 52.1 39.2C54.3 45.9 57.1 51.6 53.7 53.6C50.4 55.6 46.1 50.2 42.3 42.1C38.6 34.1 36.1 28.9 32 28.9C27.9 28.9 25.4 34.1 21.7 42.1C17.9 50.2 13.6 55.6 10.3 53.6C6.9 51.6 9.7 45.9 11.9 39.2C17.2 22.8 23.6 10.5 32 10.5Z"/>
</svg>"##;
const AGY_ARCH_LIGHT_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1">
<stop offset="0%" stop-color="#25252b"/><stop offset="58%" stop-color="#484850"/><stop offset="100%" stop-color="#7c7c86"/>
</linearGradient></defs>
<path fill="url(#g)" d="M32 10.5C40.4 10.5 46.8 22.8 52.1 39.2C54.3 45.9 57.1 51.6 53.7 53.6C50.4 55.6 46.1 50.2 42.3 42.1C38.6 34.1 36.1 28.9 32 28.9C27.9 28.9 25.4 34.1 21.7 42.1C17.9 50.2 13.6 55.6 10.3 53.6C6.9 51.6 9.7 45.9 11.9 39.2C17.2 22.8 23.6 10.5 32 10.5Z"/>
</svg>"##;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrandIcon {
    Claw,
    Antigravity,
    #[expect(dead_code, reason = "retained for BrandIcon enum completeness")]
    Arch,
    Gemini,
    Claude,
    GDrive,
    Chrome,
    GitHub,
    Exa,
    OpenAI,
    Anthropic,
    Ollama,
    Xai,
    Qwen,
    DeepSeek,
    AlibabaCloud,
    Mcp,
    Rust,
    Git,
    Cloudflare,
    Canva,
    Figma,
    Notion,
    Linear,
    Supabase,
    Docker,
    Python,
    NodeJs,
    Vercel,
    Excel,
    Word,
    Server,
    Plugin,
    Skill,
    Hook,
    MacosControl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VecIcon {
    Sidebar,
    Back,
    Fwd,
    Bell,
    Search,
    Compose,
    Library,
    Review,
    Plugins,
    MoreGrid,
    Folder,
    FolderPlus,
    FolderOff,
    Monitor,
    Cloud,
    Terminal,
    Plus,
    ChevronDown,
    ChevronRight,
    Check,
    Mic,
    ArrowUp,
    Stop,
    Refresh,
    Paperclip,
    AtSign,
    SlashBox,
    Clock,
    PlanBox,
    ChatDots,
    Gear,
    #[expect(dead_code, reason = "retained for VecIcon enum completeness")]
    Swap,
    Archive,
    Sun,
    Moon,
    Pin,
    Trash,
    Copy,
    PanelRight,
    Share,
    ReadBook,
    EditPencil,
    Bolt,
    PromptBox,
    Sliders,
    PlusMinusSq,
    Quote,
    SideAsk,
    WrapText,
    Expand,
    Shrink,
    Eye,
    CodeBrackets,
    XClose,
    Lock,
    Shield,
    ShieldAlert,
    InfoCircle,
    MoreVert,
    FilterLines,
    ArrowRight,
    AlertTriangle,
    Globe,
    OverviewList,
    Robot,
}

#[derive(Default)]
pub struct IconStore {
    brands: BTreeMap<String, TextureHandle>,
    files: BTreeMap<String, Option<TextureHandle>>,
    failed_files: BTreeSet<String>,
}

impl IconStore {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn brand(&mut self, ctx: &Context, icon: BrandIcon, dark: bool) -> Option<&TextureHandle> {
        let key = match (icon, dark) {
            (BrandIcon::Claw, _) => "claw",
            (BrandIcon::GitHub, true) => "github-dark",
            (BrandIcon::GitHub, false) => "github-light",
            (BrandIcon::Arch, true) => "arch-dark",
            (BrandIcon::Arch, false) => "arch-light",
            (BrandIcon::Antigravity, _) => "antigravity",
            (BrandIcon::Gemini, _) => "gemini",
            (BrandIcon::Claude, _) => "claude",
            (BrandIcon::GDrive, _) => "gdrive",
            (BrandIcon::Chrome, _) => "chrome",
            (BrandIcon::Exa, _) => "exa",
            (BrandIcon::OpenAI, true) => "openai-dark",
            (BrandIcon::OpenAI, false) => "openai-light",
            (BrandIcon::Anthropic, true) => "anthropic-dark",
            (BrandIcon::Anthropic, false) => "anthropic-light",
            (BrandIcon::Ollama, true) => "ollama-dark",
            (BrandIcon::Ollama, false) => "ollama-light",
            (BrandIcon::Xai, true) => "xai-dark",
            (BrandIcon::Xai, false) => "xai-light",
            (BrandIcon::Qwen, _) => "qwen",
            (BrandIcon::DeepSeek, _) => "deepseek",
            (BrandIcon::AlibabaCloud, _) => "alibabacloud",
            (BrandIcon::Mcp, true) => "mcp-dark",
            (BrandIcon::Mcp, false) => "mcp-light",
            (BrandIcon::Rust, true) => "rust-dark",
            (BrandIcon::Rust, false) => "rust-light",
            (BrandIcon::Git, _) => "git",
            (BrandIcon::Cloudflare, _) => "cloudflare",
            (BrandIcon::Canva, _) => "canva",
            (BrandIcon::Figma, _) => "figma",
            (BrandIcon::Notion, true) => "notion-dark",
            (BrandIcon::Notion, false) => "notion-light",
            (BrandIcon::Linear, _) => "linear",
            (BrandIcon::Supabase, _) => "supabase",
            (BrandIcon::Docker, _) => "docker",
            (BrandIcon::Python, _) => "python",
            (BrandIcon::NodeJs, _) => "nodejs",
            (BrandIcon::Vercel, true) => "vercel-dark",
            (BrandIcon::Vercel, false) => "vercel-light",
            (BrandIcon::Excel, true) => "excel-dark",
            (BrandIcon::Excel, false) => "excel-light",
            (BrandIcon::Word, true) => "word-dark",
            (BrandIcon::Word, false) => "word-light",
            (BrandIcon::Server, true) => "server-dark",
            (BrandIcon::Server, false) => "server-light",
            (BrandIcon::Plugin, true) => "plugin-dark",
            (BrandIcon::Plugin, false) => "plugin-light",
            (BrandIcon::Skill, true) => "skill-dark",
            (BrandIcon::Skill, false) => "skill-light",
            (BrandIcon::Hook, true) => "hook-dark",
            (BrandIcon::Hook, false) => "hook-light",
            (BrandIcon::MacosControl, _) => "macos-control",
        };
        if !self.brands.contains_key(key) {
            let img = match icon {
                BrandIcon::Claw => decode_raster(CLAW_LOGO_PNG),
                BrandIcon::Antigravity => decode_raster(ANTIGRAVITY_LOGO_PNG),
                BrandIcon::Arch => rasterize_svg(
                    if dark {
                        AGY_ARCH_DARK_SVG
                    } else {
                        AGY_ARCH_LIGHT_SVG
                    },
                    128,
                    false,
                ),
                BrandIcon::Gemini => decode_raster(GEMINI_LOGO_PNG),
                BrandIcon::Claude => rasterize_svg(CLAUDE_LOGO_SVG, 64, false),
                BrandIcon::GDrive => rasterize_svg(GDRIVE_LOGO_SVG, 64, false),
                BrandIcon::Chrome => rasterize_svg(CHROME_LOGO_SVG, 64, false),
                BrandIcon::GitHub => rasterize_svg(GITHUB_LOGO_SVG, 64, dark),
                BrandIcon::Exa => rasterize_svg(EXA_LOGO_SVG, 64, false),
                BrandIcon::OpenAI => rasterize_svg(OPENAI_LOGO_SVG, 64, dark),
                BrandIcon::Anthropic => rasterize_svg(ANTHROPIC_LOGO_SVG, 64, dark),
                BrandIcon::Ollama => rasterize_svg(OLLAMA_LOGO_SVG, 64, dark),
                BrandIcon::Xai => rasterize_svg(XAI_LOGO_SVG, 64, dark),
                BrandIcon::Qwen => rasterize_svg(QWEN_LOGO_SVG, 64, false),
                BrandIcon::DeepSeek => rasterize_svg(DEEPSEEK_LOGO_SVG, 64, false),
                BrandIcon::AlibabaCloud => rasterize_svg(ALIBABA_LOGO_SVG, 64, false),
                BrandIcon::Mcp => rasterize_svg(MCP_LOGO_SVG, 64, dark),
                BrandIcon::Rust => rasterize_svg(RUST_LOGO_SVG, 64, dark),
                BrandIcon::Git => rasterize_svg(GIT_LOGO_SVG, 64, false),
                BrandIcon::Cloudflare => rasterize_svg(CLOUDFLARE_LOGO_SVG, 64, false),
                BrandIcon::Canva => rasterize_svg(CANVA_LOGO_SVG, 64, false),
                BrandIcon::Figma => rasterize_svg(FIGMA_LOGO_SVG, 64, false),
                BrandIcon::Notion => rasterize_svg(NOTION_LOGO_SVG, 64, dark),
                BrandIcon::Linear => rasterize_svg(LINEAR_LOGO_SVG, 64, false),
                BrandIcon::Supabase => rasterize_svg(SUPABASE_LOGO_SVG, 64, false),
                BrandIcon::Docker => rasterize_svg(DOCKER_LOGO_SVG, 64, false),
                BrandIcon::Python => rasterize_svg(PYTHON_LOGO_SVG, 64, false),
                BrandIcon::NodeJs => rasterize_svg(NODEJS_LOGO_SVG, 64, false),
                BrandIcon::Vercel => rasterize_svg(VERCEL_LOGO_SVG, 64, dark),
                BrandIcon::Excel => rasterize_svg(EXCEL_LOGO_SVG, 64, dark),
                BrandIcon::Word => rasterize_svg(WORD_LOGO_SVG, 64, dark),
                BrandIcon::Server => rasterize_svg(SERVER_LOGO_SVG, 64, dark),
                BrandIcon::Plugin => rasterize_svg(PLUGIN_LOGO_SVG, 64, dark),
                BrandIcon::Skill => rasterize_svg(SKILL_LOGO_SVG, 64, dark),
                BrandIcon::Hook => rasterize_svg(HOOK_LOGO_SVG, 64, dark),
                BrandIcon::MacosControl => decode_raster(MACOS_CONTROL_LOGO_PNG),
            }?;
            let tex = ctx.load_texture(format!("brand-{key}"), img, TextureOptions::LINEAR);
            self.brands.insert(key.to_owned(), tex);
        }
        self.brands.get(key)
    }

    /// Loads a local plugin logo under `~/.gemini/config/plugins`, marketplace cache,
    /// or `~/Library/Application Support/AgyLite/plugin_logos` safely (rejects traversal).
    pub fn plugin_file(&mut self, ctx: &Context, path: &str) -> Option<&TextureHandle> {
        if self.failed_files.contains(path) {
            return None;
        }
        if !self.files.contains_key(path) {
            let home = home_dir();
            let plugins_root = home.join(".gemini/config/plugins");
            let builtin_root = home.join(".gemini/antigravity/builtin/plugins");
            let market_root = home.join(".gemini/antigravity/cache/marketplaces");
            let cache_root = home.join("Library/Application Support/AgyLite/plugin_logos");
            let cand = Path::new(path);
            let low = path.to_ascii_lowercase();
            let valid_ext = [".svg", ".png", ".jpg", ".jpeg", ".webp", ".ico"]
                .iter()
                .any(|e| low.ends_with(e));
            let in_allowed = cand.starts_with(&plugins_root)
                || cand.starts_with(&builtin_root)
                || cand.starts_with(&market_root)
                || cand.starts_with(&cache_root);
            let safe = !path.contains("..") && !path.contains('\0') && valid_ext && in_allowed;
            let img = if safe {
                fs::read(cand).ok().and_then(|bytes| {
                    if low.ends_with(".svg") {
                        rasterize_svg(&bytes, 64, false)
                    } else {
                        decode_raster(&bytes)
                    }
                })
            } else {
                None
            };
            match img {
                Some(ci) => {
                    let tex = ctx.load_texture(format!("pl-{path}"), ci, TextureOptions::LINEAR);
                    self.files.insert(path.to_owned(), Some(tex));
                }
                None => {
                    self.failed_files.insert(path.to_owned());
                    self.files.insert(path.to_owned(), None);
                }
            }
        }
        self.files.get(path).and_then(Option::as_ref)
    }

    pub fn draw_brand(&mut self, ui: &mut egui::Ui, icon: BrandIcon, size: f32, dark: bool) {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
        if let Some(tex) = self.brand(ui.ctx(), icon, dark) {
            ui.painter().image(
                tex.id(),
                rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
    }

    pub fn draw_plugin_or_fallback(
        &mut self,
        ui: &mut egui::Ui,
        logo_path: Option<&str>,
        size: f32,
        fallback: VecIcon,
        fallback_col: Color32,
    ) {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
        if let Some(p) = logo_path
            && let Some(tex) = self.plugin_file(ui.ctx(), p)
        {
            ui.painter().image(
                tex.id(),
                rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            paint_icon(ui.painter(), rect, fallback, fallback_col);
        }
    }
}

fn decode_raster(bytes: &[u8]) -> Option<ColorImage> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, img.as_raw()))
}

fn rasterize_svg(bytes: &[u8], px: u32, invert_rgb: bool) -> Option<ColorImage> {
    let opt = Options::default();
    let tree = Tree::from_data(bytes, &opt).ok()?;
    let sz = tree.size();
    if sz.width() <= 0.0 || sz.height() <= 0.0 {
        return None;
    }
    let mut pixmap = Pixmap::new(px, px)?;
    let scale = (px as f32 / sz.width()).min(px as f32 / sz.height());
    let tx = (px as f32 - sz.width() * scale) * 0.5;
    let ty = (px as f32 - sz.height() * scale) * 0.5;
    let tf = Transform::from_scale(scale, scale).post_translate(tx, ty);
    resvg::render(&tree, tf, &mut pixmap.as_mut());
    let mut rgba = Vec::with_capacity((px * px * 4) as usize);
    for p in pixmap.pixels() {
        let d = p.demultiply();
        if invert_rgb {
            rgba.extend_from_slice(&[255 - d.red(), 255 - d.green(), 255 - d.blue(), d.alpha()]);
        } else {
            rgba.extend_from_slice(&[d.red(), d.green(), d.blue(), d.alpha()]);
        }
    }
    Some(ColorImage::from_rgba_unmultiplied(
        [px as usize, px as usize],
        &rgba,
    ))
}

/// Draws a crisp thin-stroke vector icon inside `rect` matching Codex's 1.25px icon language.
/// Draws a sleek outlined folder icon whose front flap smoothly animates from closed (`0.0`)
/// to open (`1.0`), matching Antigravity Desktop's sidebar project rows (zero chevron arrow).
pub fn paint_folder_animated(painter: &Painter, rect: Rect, open_t: f32, col: Color32) {
    let t = open_t.clamp(0.0, 1.0);
    let s = rect.width().min(rect.height()) / 16.0;
    let ox = rect.center().x - 8.0 * s;
    let oy = rect.center().y - 8.0 * s;
    let pt = |x: f32, y: f32| Pos2::new(ox + x * s, oy + y * s);
    let lerp = |a: f32, b: f32| a + (b - a) * t;
    let st = Stroke::new((1.22 * s).max(1.0), col);

    if t <= 0.01 {
        let pts = vec![
            pt(2.0, 4.2),
            pt(2.0, 12.2),
            pt(13.8, 12.2),
            pt(13.8, 5.4),
            pt(7.6, 5.4),
            pt(6.3, 3.8),
            pt(2.6, 3.8),
        ];
        painter.add(egui::epaint::PathShape::closed_line(pts, st));
        return;
    }

    // Back shell with top-left tab
    let back = vec![
        pt(2.0, 12.2),
        pt(2.0, 4.2),
        pt(2.6, 3.8),
        pt(6.3, 3.8),
        pt(7.6, 5.4),
        pt(13.2, 5.4),
        pt(13.2, lerp(12.2, 7.6)),
    ];
    painter.add(egui::epaint::PathShape::line(back, st));

    // Animated tilted front flap
    let flap = vec![
        pt(2.0, 12.2),
        pt(lerp(2.0, 3.2), lerp(5.4, 7.6)),
        pt(lerp(13.8, 14.6), lerp(5.4, 7.6)),
        pt(lerp(13.8, 13.4), 12.2),
    ];
    painter.add(egui::epaint::PathShape::closed_line(flap, st));
}

pub fn paint_icon(p: &Painter, rect: Rect, icon: VecIcon, col: Color32) {
    let s = rect.width().min(rect.height()) / 16.0;
    let ox = rect.center().x - 8.0 * s;
    let oy = rect.center().y - 8.0 * s;
    let pt = |x: f32, y: f32| Pos2::new(ox + x * s, oy + y * s);
    let r = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(pt(x0, y0), pt(x1, y1));
    let st = Stroke::new((1.25 * s).max(1.0), col);
    let ln = |x0: f32, y0: f32, x1: f32, y1: f32| p.line_segment([pt(x0, y0), pt(x1, y1)], st);
    let cr = |v: f32| (v * s).round().clamp(0.0, 255.0) as u8;

    match icon {
        VecIcon::Sidebar => {
            p.rect_stroke(
                r(2.0, 2.5, 14.0, 13.5),
                cr(2.2),
                st,
                egui::StrokeKind::Middle,
            );
            ln(6.0, 2.5, 6.0, 13.5);
        }
        VecIcon::PanelRight => {
            p.rect_stroke(
                r(2.0, 2.5, 14.0, 13.5),
                cr(2.2),
                st,
                egui::StrokeKind::Middle,
            );
            ln(10.0, 2.5, 10.0, 13.5);
        }
        VecIcon::Back => {
            ln(10.0, 3.5, 5.5, 8.0);
            ln(5.5, 8.0, 10.0, 12.5);
        }
        VecIcon::Fwd => {
            ln(6.0, 3.5, 10.5, 8.0);
            ln(10.5, 8.0, 6.0, 12.5);
        }
        VecIcon::ChevronDown => {
            ln(4.2, 6.2, 8.0, 10.0);
            ln(8.0, 10.0, 11.8, 6.2);
        }
        VecIcon::ChevronRight => {
            ln(6.2, 4.2, 10.0, 8.0);
            ln(10.0, 8.0, 6.2, 11.8);
        }
        VecIcon::Search => {
            p.circle_stroke(pt(7.0, 7.0), 4.4 * s, st);
            ln(10.2, 10.2, 13.6, 13.6);
        }
        VecIcon::Bell => {
            let pts = vec![
                pt(3.4, 11.2),
                pt(4.6, 9.2),
                pt(4.8, 6.2),
                pt(6.0, 3.8),
                pt(8.0, 3.0),
                pt(10.0, 3.8),
                pt(11.2, 6.2),
                pt(11.4, 9.2),
                pt(12.6, 11.2),
            ];
            p.add(egui::epaint::PathShape::closed_line(pts, st));
            ln(6.8, 13.0, 9.2, 13.0);
        }
        VecIcon::Compose => {
            p.rect_stroke(
                r(2.5, 3.0, 12.0, 13.5),
                cr(2.0),
                st,
                egui::StrokeKind::Middle,
            );
            ln(7.6, 8.4, 13.5, 2.5);
        }
        VecIcon::Library => {
            p.rect_stroke(
                r(2.2, 3.0, 4.6, 13.0),
                cr(0.8),
                st,
                egui::StrokeKind::Middle,
            );
            p.rect_stroke(
                r(6.6, 3.0, 9.0, 13.0),
                cr(0.8),
                st,
                egui::StrokeKind::Middle,
            );
            ln(11.0, 3.4, 13.8, 12.8);
        }
        VecIcon::Review => {
            p.circle_stroke(pt(4.5, 3.8), 1.6 * s, st);
            p.circle_stroke(pt(4.5, 12.2), 1.6 * s, st);
            p.circle_stroke(pt(11.5, 12.2), 1.6 * s, st);
            ln(4.5, 5.4, 4.5, 10.6);
            ln(11.5, 10.6, 11.5, 5.0);
            ln(11.5, 5.0, 8.5, 5.0);
        }
        VecIcon::Plugins => {
            p.circle_stroke(pt(8.0, 8.0), 4.8 * s, st);
            p.circle_stroke(pt(8.0, 8.0), 2.0 * s, st);
        }
        VecIcon::MoreGrid => {
            for (x, y) in [(2.5, 2.5), (9.0, 2.5), (2.5, 9.0), (9.0, 9.0)] {
                p.rect_stroke(
                    r(x, y, x + 4.5, y + 4.5),
                    cr(1.0),
                    st,
                    egui::StrokeKind::Middle,
                );
            }
        }
        VecIcon::Folder => {
            let pts = vec![
                pt(2.0, 4.2),
                pt(2.0, 12.2),
                pt(14.0, 12.2),
                pt(14.0, 5.2),
                pt(7.8, 5.2),
                pt(6.5, 3.6),
                pt(2.6, 3.6),
            ];
            p.add(egui::epaint::PathShape::closed_line(pts, st));
        }
        VecIcon::FolderPlus => {
            paint_icon(p, rect, VecIcon::Folder, col);
            ln(8.0, 6.9, 8.0, 10.5);
            ln(6.2, 8.7, 9.8, 8.7);
        }
        VecIcon::FolderOff => {
            paint_icon(p, rect, VecIcon::Folder, col);
            ln(2.2, 2.2, 13.8, 13.8);
        }
        VecIcon::Monitor => {
            p.rect_stroke(
                r(1.8, 2.6, 14.2, 11.2),
                cr(1.6),
                st,
                egui::StrokeKind::Middle,
            );
            ln(5.4, 13.5, 10.6, 13.5);
            ln(8.0, 11.2, 8.0, 13.5);
        }
        VecIcon::Cloud => {
            p.circle_stroke(pt(5.5, 9.2), 2.8 * s, st);
            p.circle_stroke(pt(9.0, 7.6), 3.3 * s, st);
            p.circle_stroke(pt(11.7, 9.8), 2.1 * s, st);
        }
        VecIcon::Terminal | VecIcon::PromptBox => {
            p.rect_stroke(
                r(2.0, 2.8, 14.0, 13.2),
                cr(2.0),
                st,
                egui::StrokeKind::Middle,
            );
            ln(4.8, 6.4, 7.2, 8.2);
            ln(7.2, 8.2, 4.8, 10.0);
            ln(8.4, 10.0, 11.2, 10.0);
        }
        VecIcon::Plus => {
            ln(8.0, 3.2, 8.0, 12.8);
            ln(3.2, 8.0, 12.8, 8.0);
        }
        VecIcon::Check => {
            ln(3.2, 8.4, 6.6, 11.8);
            ln(6.6, 11.8, 12.8, 4.8);
        }
        VecIcon::Mic => {
            p.rect_stroke(
                r(6.0, 2.2, 10.0, 9.2),
                cr(2.0),
                st,
                egui::StrokeKind::Middle,
            );
            ln(4.0, 8.2, 4.0, 10.2);
            ln(4.0, 10.2, 12.0, 10.2);
            ln(12.0, 10.2, 12.0, 8.2);
            ln(8.0, 10.2, 8.0, 13.5);
        }
        VecIcon::ArrowUp => {
            ln(8.0, 12.8, 8.0, 3.4);
            ln(4.2, 7.2, 8.0, 3.4);
            ln(8.0, 3.4, 11.8, 7.2);
        }
        VecIcon::Stop => {
            p.rect_filled(r(4.6, 4.6, 11.4, 11.4), cr(1.4), col);
        }
        VecIcon::Refresh => {
            p.circle_stroke(pt(8.0, 8.0), 4.6 * s, st);
            ln(11.2, 3.2, 12.8, 5.6);
            ln(10.2, 5.8, 12.8, 5.6);
        }
        VecIcon::Paperclip => {
            ln(5.5, 11.8, 10.6, 6.7);
            p.circle_stroke(pt(10.4, 6.2), 2.1 * s, st);
            ln(4.0, 10.2, 8.6, 5.6);
        }
        VecIcon::AtSign => {
            p.circle_stroke(pt(8.0, 8.0), 2.3 * s, st);
            p.circle_stroke(pt(8.0, 8.0), 5.6 * s, st);
        }
        VecIcon::SlashBox => {
            p.rect_stroke(
                r(2.2, 2.2, 13.8, 13.8),
                cr(2.6),
                st,
                egui::StrokeKind::Middle,
            );
            ln(9.8, 5.0, 6.2, 11.0);
        }
        VecIcon::Clock => {
            p.circle_stroke(pt(8.0, 8.0), 5.6 * s, st);
            ln(8.0, 4.8, 8.0, 8.0);
            ln(8.0, 8.0, 10.3, 9.4);
        }
        VecIcon::PlanBox => {
            p.rect_stroke(
                r(2.2, 2.2, 13.8, 13.8),
                cr(2.2),
                st,
                egui::StrokeKind::Middle,
            );
            ln(5.0, 5.8, 11.0, 5.8);
            ln(5.0, 8.2, 11.0, 8.2);
            ln(5.0, 10.6, 8.6, 10.6);
        }
        VecIcon::ChatDots => {
            p.rect_stroke(
                r(2.2, 2.6, 13.8, 11.4),
                cr(2.4),
                st,
                egui::StrokeKind::Middle,
            );
            for x in [5.5, 8.0, 10.5] {
                p.circle_filled(pt(x, 7.0), 0.75 * s, col);
            }
        }
        VecIcon::Gear => {
            p.circle_stroke(pt(8.0, 8.0), 2.2 * s, st);
            p.circle_stroke(pt(8.0, 8.0), 4.8 * s, st);
        }
        VecIcon::Swap => {
            ln(3.0, 5.6, 12.6, 5.6);
            ln(10.2, 3.2, 12.6, 5.6);
            ln(13.0, 10.4, 3.4, 10.4);
            ln(5.8, 12.8, 3.4, 10.4);
        }
        VecIcon::Archive => {
            p.rect_stroke(
                r(2.2, 3.0, 13.8, 6.0),
                cr(1.0),
                st,
                egui::StrokeKind::Middle,
            );
            p.rect_stroke(
                r(3.0, 6.0, 13.0, 13.0),
                cr(1.0),
                st,
                egui::StrokeKind::Middle,
            );
            ln(6.2, 9.0, 9.8, 9.0);
        }
        VecIcon::Sun => {
            p.circle_stroke(pt(8.0, 8.0), 2.6 * s, st);
            for (x0, y0, x1, y1) in [
                (8.0, 1.8, 8.0, 3.4),
                (8.0, 12.6, 8.0, 14.2),
                (1.8, 8.0, 3.4, 8.0),
                (12.6, 8.0, 14.2, 8.0),
            ] {
                ln(x0, y0, x1, y1);
            }
        }
        VecIcon::Moon => {
            p.circle_stroke(pt(8.4, 8.0), 4.8 * s, st);
        }
        VecIcon::Pin => {
            ln(8.0, 9.6, 8.0, 14.0);
            p.rect_stroke(
                r(5.0, 3.2, 11.0, 9.6),
                cr(1.0),
                st,
                egui::StrokeKind::Middle,
            );
        }
        VecIcon::Trash => {
            ln(2.8, 4.2, 13.2, 4.2);
            p.rect_stroke(
                r(4.2, 4.2, 11.8, 13.2),
                cr(1.2),
                st,
                egui::StrokeKind::Middle,
            );
        }
        VecIcon::Copy => {
            p.rect_stroke(
                r(5.4, 2.4, 13.2, 10.6),
                cr(1.6),
                st,
                egui::StrokeKind::Middle,
            );
            p.rect_stroke(
                r(2.8, 5.4, 10.6, 13.4),
                cr(1.6),
                st,
                egui::StrokeKind::Middle,
            );
        }
        VecIcon::Share => {
            ln(8.0, 9.8, 8.0, 2.8);
            ln(5.5, 5.3, 8.0, 2.8);
            ln(8.0, 2.8, 10.5, 5.3);
            ln(3.0, 10.2, 3.0, 13.2);
            ln(3.0, 13.2, 13.0, 13.2);
            ln(13.0, 13.2, 13.0, 10.2);
        }
        VecIcon::ReadBook => {
            p.rect_stroke(
                r(2.4, 2.8, 13.6, 13.2),
                cr(1.4),
                st,
                egui::StrokeKind::Middle,
            );
            ln(8.0, 2.8, 8.0, 13.2);
        }
        VecIcon::EditPencil => {
            ln(3.2, 12.8, 12.4, 3.6);
            ln(9.8, 3.2, 12.8, 6.2);
        }
        VecIcon::Bolt => {
            ln(9.0, 2.0, 3.8, 8.8);
            ln(3.8, 8.8, 8.0, 8.8);
            ln(8.0, 8.8, 7.0, 14.0);
            ln(7.0, 14.0, 12.2, 7.2);
            ln(12.2, 7.2, 8.0, 7.2);
        }
        VecIcon::Sliders => {
            ln(2.5, 4.8, 13.5, 4.8);
            p.circle_filled(pt(6.0, 4.8), 1.6 * s, col);
            ln(2.5, 11.2, 13.5, 11.2);
            p.circle_filled(pt(10.2, 11.2), 1.6 * s, col);
        }
        VecIcon::PlusMinusSq => {
            p.rect_stroke(
                r(2.2, 2.2, 13.8, 13.8),
                cr(2.8),
                st,
                egui::StrokeKind::Middle,
            );
            ln(5.5, 6.2, 10.5, 6.2);
            ln(8.0, 3.9, 8.0, 8.5);
            ln(5.5, 11.0, 10.5, 11.0);
        }
        VecIcon::Quote => {
            p.rect_stroke(
                r(2.6, 4.6, 6.8, 10.2),
                cr(1.2),
                st,
                egui::StrokeKind::Middle,
            );
            p.rect_stroke(
                r(9.2, 4.6, 13.4, 10.2),
                cr(1.2),
                st,
                egui::StrokeKind::Middle,
            );
            ln(6.8, 10.2, 5.2, 12.6);
            ln(13.4, 10.2, 11.8, 12.6);
        }
        VecIcon::SideAsk => {
            p.rect_stroke(
                r(2.2, 2.8, 13.8, 12.0),
                cr(2.2),
                st,
                egui::StrokeKind::Middle,
            );
            ln(9.2, 2.8, 9.2, 12.0);
            ln(4.8, 6.4, 7.2, 6.4);
            ln(4.8, 9.0, 7.2, 9.0);
        }
        VecIcon::WrapText => {
            ln(2.5, 4.2, 13.5, 4.2);
            ln(2.5, 8.0, 11.5, 8.0);
            ln(11.5, 8.0, 11.5, 11.4);
            ln(11.5, 11.4, 8.2, 11.4);
            ln(9.8, 9.8, 8.2, 11.4);
            ln(9.8, 13.0, 8.2, 11.4);
            ln(2.5, 11.6, 6.2, 11.6);
        }
        VecIcon::Expand => {
            ln(3.0, 6.2, 3.0, 3.0);
            ln(3.0, 3.0, 6.2, 3.0);
            ln(9.8, 3.0, 13.0, 3.0);
            ln(13.0, 3.0, 13.0, 6.2);
            ln(13.0, 9.8, 13.0, 13.0);
            ln(13.0, 13.0, 9.8, 13.0);
            ln(6.2, 13.0, 3.0, 13.0);
            ln(3.0, 13.0, 3.0, 9.8);
        }
        VecIcon::Shrink => {
            ln(6.0, 3.0, 6.0, 6.0);
            ln(6.0, 6.0, 3.0, 6.0);
            ln(10.0, 3.0, 10.0, 6.0);
            ln(10.0, 6.0, 13.0, 6.0);
            ln(13.0, 10.0, 10.0, 10.0);
            ln(10.0, 10.0, 10.0, 13.0);
            ln(3.0, 10.0, 6.0, 10.0);
            ln(6.0, 10.0, 6.0, 13.0);
        }
        VecIcon::Eye => {
            p.circle_stroke(pt(8.0, 8.0), 4.6 * s, st);
            p.circle_filled(pt(8.0, 8.0), 1.6 * s, col);
        }
        VecIcon::CodeBrackets => {
            ln(5.8, 4.0, 2.8, 8.0);
            ln(2.8, 8.0, 5.8, 12.0);
            ln(10.2, 4.0, 13.2, 8.0);
            ln(13.2, 8.0, 10.2, 12.0);
        }
        VecIcon::XClose => {
            ln(4.4, 4.4, 11.6, 11.6);
            ln(11.6, 4.4, 4.4, 11.6);
        }
        VecIcon::Lock => {
            let body = Rect::from_min_max(pt(3.4, 7.6), pt(12.6, 13.6));
            p.rect_stroke(body, CornerRadius::same(2), st, egui::StrokeKind::Middle);
            p.line_segment([pt(5.5, 7.6), pt(5.5, 5.2)], st);
            p.line_segment([pt(10.5, 7.6), pt(10.5, 5.2)], st);
            p.line_segment([pt(5.5, 5.2), pt(6.5, 3.6)], st);
            p.line_segment([pt(6.5, 3.6), pt(9.5, 3.6)], st);
            p.line_segment([pt(9.5, 3.6), pt(10.5, 5.2)], st);
        }
        VecIcon::Shield => {
            let pts = [
                pt(8.0, 2.2),
                pt(13.2, 4.2),
                pt(12.8, 8.8),
                pt(10.9, 12.1),
                pt(8.0, 14.0),
                pt(5.1, 12.1),
                pt(3.2, 8.8),
                pt(2.8, 4.2),
            ];
            for w in pts.windows(2) {
                p.line_segment([w[0], w[1]], st);
            }
            p.line_segment([pts[7], pts[0]], st);
        }
        VecIcon::ShieldAlert => {
            let pts = [
                pt(8.0, 2.2),
                pt(13.2, 4.2),
                pt(12.8, 8.8),
                pt(10.9, 12.1),
                pt(8.0, 14.0),
                pt(5.1, 12.1),
                pt(3.2, 8.8),
                pt(2.8, 4.2),
            ];
            for w in pts.windows(2) {
                p.line_segment([w[0], w[1]], st);
            }
            p.line_segment([pts[7], pts[0]], st);
            p.line_segment([pt(8.0, 5.2), pt(8.0, 9.0)], Stroke::new(1.5 * s, col));
            p.circle_filled(pt(8.0, 11.2), 0.9 * s, col);
        }
        VecIcon::InfoCircle => {
            p.circle_stroke(pt(8.0, 8.0), 5.6 * s, st);
            p.circle_filled(pt(8.0, 5.4), 0.85 * s, col);
            p.line_segment([pt(8.0, 7.6), pt(8.0, 11.0)], st);
        }
        VecIcon::MoreVert => {
            p.circle_filled(pt(8.0, 3.6), 1.15 * s, col);
            p.circle_filled(pt(8.0, 8.0), 1.15 * s, col);
            p.circle_filled(pt(8.0, 12.4), 1.15 * s, col);
        }
        VecIcon::FilterLines => {
            p.line_segment([pt(2.6, 4.4), pt(13.4, 4.4)], st);
            p.line_segment([pt(4.6, 8.0), pt(11.4, 8.0)], st);
            p.line_segment([pt(6.6, 11.6), pt(9.4, 11.6)], st);
        }
        VecIcon::ArrowRight => {
            ln(3.0, 8.0, 12.6, 8.0);
            ln(8.8, 4.2, 12.6, 8.0);
            ln(8.8, 11.8, 12.6, 8.0);
        }
        VecIcon::AlertTriangle => {
            ln(8.0, 2.8, 13.6, 12.8);
            ln(13.6, 12.8, 2.4, 12.8);
            ln(2.4, 12.8, 8.0, 2.8);
            p.line_segment([pt(8.0, 6.4), pt(8.0, 9.4)], Stroke::new(1.4 * s, col));
            p.circle_filled(pt(8.0, 11.2), 0.75 * s, col);
        }
        VecIcon::Globe => {
            p.circle_stroke(pt(8.0, 8.0), 5.8 * s, st);
            p.line_segment([pt(2.4, 8.0), pt(13.6, 8.0)], st);
            let mut left_arc = Vec::with_capacity(13);
            let mut right_arc = Vec::with_capacity(13);
            for i in 0..=12 {
                let a = -std::f32::consts::FRAC_PI_2 + (i as f32 / 12.0) * std::f32::consts::PI;
                let y = 8.0 + a.sin() * 5.8;
                let dx = a.cos() * 2.7;
                left_arc.push(pt(8.0 - dx, y));
                right_arc.push(pt(8.0 + dx, y));
            }
            for w in left_arc.windows(2) {
                p.line_segment([w[0], w[1]], st);
            }
            for w in right_arc.windows(2) {
                p.line_segment([w[0], w[1]], st);
            }
        }
        VecIcon::OverviewList => {
            let r = Rect::from_min_max(pt(2.8, 2.2), pt(13.2, 13.8));
            p.rect_stroke(r, CornerRadius::same(2), st, egui::StrokeKind::Middle);
            ln(5.2, 5.4, 10.8, 5.4);
            ln(5.2, 8.0, 10.8, 8.0);
            ln(5.2, 10.6, 8.8, 10.6);
        }
        VecIcon::Robot => {
            // Minimal rounded robot head with antenna & eyes
            ln(8.0, 2.0, 8.0, 4.4);
            p.circle_filled(pt(8.0, 1.8), 1.0 * s, col);
            let head = Rect::from_min_max(pt(3.0, 4.4), pt(13.0, 12.2));
            p.rect_stroke(head, CornerRadius::same(3), st, egui::StrokeKind::Middle);
            ln(1.6, 7.6, 3.0, 7.6);
            ln(13.0, 7.6, 14.4, 7.6);
            p.circle_filled(pt(6.1, 8.1), 1.0 * s, col);
            p.circle_filled(pt(9.9, 8.1), 1.0 * s, col);
            ln(6.2, 10.5, 9.8, 10.5);
        }
    }
}

/// Official pure-`<path>` dev-file icon classification (zero `<text>` tags, MIT Material Icon Theme).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileIconKind {
    Docker,
    Yaml,
    Git,
    Agents,
    Claude,
    Markdown,
    Rust,
    Go,
    GoMod,
    Python,
    Js,
    ReactJs,
    Ts,
    ReactTs,
    Json,
    Toml,
    Sql,
    Shell,
    Html,
    Css,
    C,
    Cpp,
    Java,
    Kotlin,
    Swift,
    Vue,
    Zig,
    NodeJs,
    Xml,
    Svg,
    Image,
    Pdf,
    Zip,
    Lock,
    Env,
    Settings,
    Text,
    Generic,
}

#[must_use]
pub fn classify_file_icon(name: &str) -> FileIconKind {
    let base = Path::new(name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(name);
    let low = base.to_ascii_lowercase();
    if low == "agents.md" {
        FileIconKind::Agents
    } else if low == "claude.md" || low.starts_with(".claude") {
        FileIconKind::Claude
    } else if low == "package.json" || low == "package-lock.json" || low == ".nvmrc" {
        FileIconKind::NodeJs
    } else if low == "go.mod" || low == "go.sum" {
        FileIconKind::GoMod
    } else if low == ".dockerignore"
        || low == "dockerfile"
        || low.starts_with("dockerfile.")
        || low == "docker-compose.yml"
        || low == "docker-compose.yaml"
    {
        FileIconKind::Docker
    } else if low.starts_with("docker-compose.") || low.ends_with(".yml") || low.ends_with(".yaml")
    {
        FileIconKind::Yaml
    } else if low.starts_with(".git") {
        FileIconKind::Git
    } else if low.ends_with(".md") || low.ends_with(".markdown") || low.ends_with(".mdx") {
        FileIconKind::Markdown
    } else if low.ends_with(".rs") {
        FileIconKind::Rust
    } else if low.ends_with(".go") {
        FileIconKind::Go
    } else if low.ends_with(".py") || low.ends_with(".pyi") || low.ends_with(".pyw") {
        FileIconKind::Python
    } else if low.ends_with(".jsx") {
        FileIconKind::ReactJs
    } else if low.ends_with(".tsx") {
        FileIconKind::ReactTs
    } else if low.ends_with(".js") || low.ends_with(".mjs") || low.ends_with(".cjs") {
        FileIconKind::Js
    } else if low.ends_with(".ts") || low.ends_with(".mts") || low.ends_with(".cts") {
        FileIconKind::Ts
    } else if low.ends_with(".json") || low.ends_with(".jsonc") || low.ends_with(".jsonl") {
        FileIconKind::Json
    } else if low.ends_with(".toml") {
        FileIconKind::Toml
    } else if low.ends_with(".sql") || low.ends_with(".sqlite") || low.ends_with(".db") {
        FileIconKind::Sql
    } else if low.ends_with(".sh")
        || low.ends_with(".zsh")
        || low.ends_with(".bash")
        || low.ends_with(".fish")
        || low.ends_with(".ps1")
    {
        FileIconKind::Shell
    } else if low.ends_with(".html") || low.ends_with(".htm") {
        FileIconKind::Html
    } else if low.ends_with(".css")
        || low.ends_with(".scss")
        || low.ends_with(".sass")
        || low.ends_with(".less")
    {
        FileIconKind::Css
    } else if low.ends_with(".c") || low.ends_with(".h") {
        FileIconKind::C
    } else if low.ends_with(".cpp")
        || low.ends_with(".cc")
        || low.ends_with(".cxx")
        || low.ends_with(".hpp")
        || low.ends_with(".hh")
        || low.ends_with(".hxx")
    {
        FileIconKind::Cpp
    } else if low.ends_with(".java") {
        FileIconKind::Java
    } else if low.ends_with(".kt") || low.ends_with(".kts") {
        FileIconKind::Kotlin
    } else if low.ends_with(".swift") {
        FileIconKind::Swift
    } else if low.ends_with(".vue") {
        FileIconKind::Vue
    } else if low.ends_with(".zig") {
        FileIconKind::Zig
    } else if low.ends_with(".xml") || low.ends_with(".plist") || low.ends_with(".xsl") {
        FileIconKind::Xml
    } else if low.ends_with(".svg") {
        FileIconKind::Svg
    } else if [
        ".png", ".jpg", ".jpeg", ".webp", ".gif", ".ico", ".bmp", ".heic",
    ]
    .iter()
    .any(|e| low.ends_with(e))
    {
        FileIconKind::Image
    } else if low.ends_with(".pdf") {
        FileIconKind::Pdf
    } else if [".zip", ".tar", ".gz", ".tgz", ".xz", ".7z", ".rar"]
        .iter()
        .any(|e| low.ends_with(e))
    {
        FileIconKind::Zip
    } else if low.ends_with(".lock") {
        FileIconKind::Lock
    } else if low == ".env"
        || low.starts_with(".env.")
        || low.ends_with(".ini")
        || low.ends_with(".conf")
        || low.ends_with(".cfg")
    {
        FileIconKind::Env
    } else if low == "makefile"
        || low == "cmakelists.txt"
        || low == "justfile"
        || low == ".editorconfig"
        || low.ends_with(".cmake")
    {
        FileIconKind::Settings
    } else if low.ends_with(".txt") || low.ends_with(".log") || low.ends_with(".csv") {
        FileIconKind::Text
    } else {
        FileIconKind::Generic
    }
}

const FI_DOCKER: &[u8] = include_bytes!("../assets/file_icons/docker.svg");
const FI_YAML: &[u8] = include_bytes!("../assets/file_icons/yaml.svg");
const FI_GIT: &[u8] = include_bytes!("../assets/file_icons/git.svg");
const FI_CLAUDE: &[u8] = include_bytes!("../assets/file_icons/claude.svg");
const FI_MARKDOWN: &[u8] = include_bytes!("../assets/file_icons/markdown.svg");
const FI_RUST: &[u8] = include_bytes!("../assets/file_icons/rust.svg");
const FI_GO: &[u8] = include_bytes!("../assets/file_icons/go.svg");
const FI_GO_MOD: &[u8] = include_bytes!("../assets/file_icons/go_mod.svg");
const FI_PYTHON: &[u8] = include_bytes!("../assets/file_icons/python.svg");
const FI_JS: &[u8] = include_bytes!("../assets/file_icons/javascript.svg");
const FI_REACT_JS: &[u8] = include_bytes!("../assets/file_icons/react.svg");
const FI_TS: &[u8] = include_bytes!("../assets/file_icons/typescript.svg");
const FI_REACT_TS: &[u8] = include_bytes!("../assets/file_icons/react_ts.svg");
const FI_JSON: &[u8] = include_bytes!("../assets/file_icons/json.svg");
const FI_TOML: &[u8] = include_bytes!("../assets/file_icons/toml.svg");
const FI_SQL: &[u8] = include_bytes!("../assets/file_icons/database.svg");
const FI_SHELL: &[u8] = include_bytes!("../assets/file_icons/console.svg");
const FI_HTML: &[u8] = include_bytes!("../assets/file_icons/html.svg");
const FI_CSS: &[u8] = include_bytes!("../assets/file_icons/css.svg");
const FI_C: &[u8] = include_bytes!("../assets/file_icons/c.svg");
const FI_CPP: &[u8] = include_bytes!("../assets/file_icons/cpp.svg");
const FI_JAVA: &[u8] = include_bytes!("../assets/file_icons/java.svg");
const FI_KOTLIN: &[u8] = include_bytes!("../assets/file_icons/kotlin.svg");
const FI_SWIFT: &[u8] = include_bytes!("../assets/file_icons/swift.svg");
const FI_VUE: &[u8] = include_bytes!("../assets/file_icons/vue.svg");
const FI_ZIG: &[u8] = include_bytes!("../assets/file_icons/zig.svg");
const FI_NODEJS: &[u8] = include_bytes!("../assets/file_icons/nodejs.svg");
const FI_XML: &[u8] = include_bytes!("../assets/file_icons/xml.svg");
const FI_SVG: &[u8] = include_bytes!("../assets/file_icons/svg.svg");
const FI_IMAGE: &[u8] = include_bytes!("../assets/file_icons/image.svg");
const FI_PDF: &[u8] = include_bytes!("../assets/file_icons/pdf.svg");
const FI_ZIP: &[u8] = include_bytes!("../assets/file_icons/zip.svg");
const FI_LOCK: &[u8] = include_bytes!("../assets/file_icons/lock.svg");
const FI_ENV: &[u8] = include_bytes!("../assets/file_icons/tune.svg");
const FI_SETTINGS: &[u8] = include_bytes!("../assets/file_icons/settings.svg");
const FI_DOCUMENT: &[u8] = include_bytes!("../assets/file_icons/document.svg");

const FI_AGENTS_LIGHT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="none" stroke="#52525B" stroke-width="2" stroke-linejoin="round" d="M12 4.5L4.5 18.5h15z"/><circle cx="12" cy="4.5" r="2.2" fill="#52525B"/><circle cx="4.5" cy="18.5" r="2.2" fill="#52525B"/><circle cx="19.5" cy="18.5" r="2.2" fill="#52525B"/></svg>"##;
const FI_AGENTS_DARK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="none" stroke="#D4D4D8" stroke-width="2" stroke-linejoin="round" d="M12 4.5L4.5 18.5h15z"/><circle cx="12" cy="4.5" r="2.2" fill="#D4D4D8"/><circle cx="4.5" cy="18.5" r="2.2" fill="#D4D4D8"/><circle cx="19.5" cy="18.5" r="2.2" fill="#D4D4D8"/></svg>"##;
const FI_GENERIC: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="#9CA3AF" fill-opacity="0.55" d="M6 2h8l5 5v14a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V3a1 1 0 0 1 1-1z"/><path fill="#9CA3AF" fill-opacity="0.9" d="M14 2v5h5z"/></svg>"##;

fn file_icon_svg(kind: FileIconKind, dark: bool) -> &'static [u8] {
    match kind {
        FileIconKind::Docker => FI_DOCKER,
        FileIconKind::Yaml => FI_YAML,
        FileIconKind::Git => FI_GIT,
        FileIconKind::Agents => {
            if dark {
                FI_AGENTS_DARK
            } else {
                FI_AGENTS_LIGHT
            }
        }
        FileIconKind::Claude => FI_CLAUDE,
        FileIconKind::Markdown => FI_MARKDOWN,
        FileIconKind::Rust => FI_RUST,
        FileIconKind::Go => FI_GO,
        FileIconKind::GoMod => FI_GO_MOD,
        FileIconKind::Python => FI_PYTHON,
        FileIconKind::Js => FI_JS,
        FileIconKind::ReactJs => FI_REACT_JS,
        FileIconKind::Ts => FI_TS,
        FileIconKind::ReactTs => FI_REACT_TS,
        FileIconKind::Json => FI_JSON,
        FileIconKind::Toml => FI_TOML,
        FileIconKind::Sql => FI_SQL,
        FileIconKind::Shell => FI_SHELL,
        FileIconKind::Html => FI_HTML,
        FileIconKind::Css => FI_CSS,
        FileIconKind::C => FI_C,
        FileIconKind::Cpp => FI_CPP,
        FileIconKind::Java => FI_JAVA,
        FileIconKind::Kotlin => FI_KOTLIN,
        FileIconKind::Swift => FI_SWIFT,
        FileIconKind::Vue => FI_VUE,
        FileIconKind::Zig => FI_ZIG,
        FileIconKind::NodeJs => FI_NODEJS,
        FileIconKind::Xml => FI_XML,
        FileIconKind::Svg => FI_SVG,
        FileIconKind::Image => FI_IMAGE,
        FileIconKind::Pdf => FI_PDF,
        FileIconKind::Zip => FI_ZIP,
        FileIconKind::Lock => FI_LOCK,
        FileIconKind::Env => FI_ENV,
        FileIconKind::Settings => FI_SETTINGS,
        FileIconKind::Text => FI_DOCUMENT,
        FileIconKind::Generic => FI_GENERIC,
    }
}

impl IconStore {
    pub fn file_type_tex(
        &mut self,
        ctx: &Context,
        kind: FileIconKind,
        dark: bool,
    ) -> Option<&TextureHandle> {
        let key = if kind == FileIconKind::Agents {
            format!("ft-{kind:?}-{dark}")
        } else {
            format!("ft-{kind:?}")
        };
        if !self.brands.contains_key(&key) {
            let img = rasterize_svg(file_icon_svg(kind, dark), 48, false)?;
            let tex = ctx.load_texture(key.clone(), img, TextureOptions::LINEAR);
            self.brands.insert(key.clone(), tex);
        }
        self.brands.get(&key)
    }

    pub fn paint_file_type(
        &mut self,
        ctx: &Context,
        painter: &Painter,
        rect: Rect,
        name: &str,
        dark: bool,
    ) {
        let kind = classify_file_icon(name);
        if let Some(tex) = self.file_type_tex(ctx, kind, dark) {
            painter.image(
                tex.id(),
                rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            paint_icon(
                painter,
                rect,
                VecIcon::PlanBox,
                Color32::from_rgb(0x9C, 0xA3, 0xAF),
            );
        }
    }

    pub fn forget_plugin_cache(&mut self, path: &str) {
        self.failed_files.remove(path);
        self.files.remove(path);
    }
}

/// Sleek single-line macOS tooltip pill (replaces egui's oversized 14px-radius default).
pub fn compact_tooltip(resp: egui::Response, text: &str) -> egui::Response {
    if text.is_empty() {
        return resp;
    }
    let style = resp.ctx.global_style();
    let v = &style.visuals;
    let shadow_alpha = if v.dark_mode { 115 } else { 34 };
    let mut tip = egui::Tooltip::for_enabled(&resp).gap(4.0);
    tip.popup = tip.popup.frame(
        egui::Frame::NONE
            .fill(v.window_fill)
            .stroke(v.window_stroke)
            .corner_radius(CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(7, 3))
            .shadow(egui::Shadow {
                offset: [0, 3],
                blur: 10,
                spread: 0,
                color: Color32::from_rgba_unmultiplied(0, 0, 0, shadow_alpha),
            }),
    );
    tip.show(|ui| {
        ui.label(
            egui::RichText::new(text)
                .size(11.4)
                .color(v.strong_text_color()),
        );
    });
    resp
}

/// Renders a crisp 3x3 retro pixel-matrix perimeter chase loader (zero blur, integer-snapped
/// squares) suitable for sidebar rows, header sync pills, and chat transcript footers.
pub fn paint_pixel_loader(
    p: &egui::Painter,
    center: Pos2,
    size: f32,
    time_secs: f64,
    col: Color32,
) {
    const RING: [(usize, usize); 8] = [
        (0, 0),
        (1, 0),
        (2, 0),
        (2, 1),
        (2, 2),
        (1, 2),
        (0, 2),
        (0, 1),
    ];
    let gap = 1.0_f32;
    let cell = ((size - gap * 2.0) / 3.0).clamp(2.0, 4.0).floor();
    let grid = cell * 3.0 + gap * 2.0;
    let ox = (center.x - grid * 0.5).round();
    let oy = (center.y - grid * 0.5).round();
    let head = ((time_secs.max(0.0) * 11.0).floor() as usize) % RING.len();
    let [r, g, b, _] = col.to_srgba_unmultiplied();

    for (idx, &(gx, gy)) in RING.iter().enumerate() {
        let dist = (head + RING.len() - idx) % RING.len();
        let alpha: u8 = match dist {
            0 => 255,
            1 => 190,
            2 => 122,
            3 => 68,
            _ => 30,
        };
        let x = ox + gx as f32 * (cell + gap);
        let y = oy + gy as f32 * (cell + gap);
        let px = Rect::from_min_size(Pos2::new(x, y), Vec2::splat(cell));
        p.rect_filled(
            px,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(r, g, b, alpha),
        );
    }
}

pub fn icon_button(
    ui: &mut egui::Ui,
    icon: VecIcon,
    size: f32,
    col: Color32,
    hover_bg: Color32,
    tooltip: &str,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::click());
    let pressed = resp.is_pointer_button_down_on();
    let hovered = resp.hovered();
    let [hr, hg, hb, ha] = hover_bg.to_srgba_unmultiplied();
    if hovered || pressed {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        let bg = if pressed {
            let a = (u16::from(ha) * 9 / 5).min(64) as u8;
            Color32::from_rgba_unmultiplied(hr, hg, hb, a)
        } else {
            hover_bg
        };
        ui.painter().rect_filled(rect, CornerRadius::same(7), bg);
    }
    let ic_col = if hovered || pressed {
        if hr > 128 {
            col.lerp_to_gamma(Color32::WHITE, if pressed { 0.45 } else { 0.25 })
        } else {
            col.lerp_to_gamma(Color32::BLACK, if pressed { 0.45 } else { 0.25 })
        }
    } else {
        col
    };
    let ic_sz = (size * 0.56).clamp(12.0, 16.0) - if pressed { 0.6 } else { 0.0 };
    let ir = Rect::from_center_size(rect.center(), Vec2::splat(ic_sz));
    paint_icon(ui.painter(), ir, icon, ic_col);
    if !tooltip.is_empty() {
        compact_tooltip(resp, tooltip)
    } else {
        resp
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_file_type_svgs_rasterize_without_text_elements() {
        let all = [
            FileIconKind::Docker,
            FileIconKind::Yaml,
            FileIconKind::Git,
            FileIconKind::Agents,
            FileIconKind::Claude,
            FileIconKind::Markdown,
            FileIconKind::Rust,
            FileIconKind::Go,
            FileIconKind::GoMod,
            FileIconKind::Python,
            FileIconKind::Js,
            FileIconKind::ReactJs,
            FileIconKind::Ts,
            FileIconKind::ReactTs,
            FileIconKind::Json,
            FileIconKind::Toml,
            FileIconKind::Sql,
            FileIconKind::Shell,
            FileIconKind::Html,
            FileIconKind::Css,
            FileIconKind::C,
            FileIconKind::Cpp,
            FileIconKind::Java,
            FileIconKind::Kotlin,
            FileIconKind::Swift,
            FileIconKind::Vue,
            FileIconKind::Zig,
            FileIconKind::NodeJs,
            FileIconKind::Xml,
            FileIconKind::Svg,
            FileIconKind::Image,
            FileIconKind::Pdf,
            FileIconKind::Zip,
            FileIconKind::Lock,
            FileIconKind::Env,
            FileIconKind::Settings,
            FileIconKind::Text,
            FileIconKind::Generic,
        ];
        for kind in all {
            for dark in [false, true] {
                let raw = file_icon_svg(kind, dark);
                assert!(
                    !raw.windows(5).any(|w| w == b"<text"),
                    "{kind:?} contains unsupported <text> tag"
                );
                let img = rasterize_svg(raw, 48, false)
                    .unwrap_or_else(|| panic!("{kind:?} (dark={dark}) failed to rasterize"));
                let opaque = img.pixels().iter().filter(|p| p.a() > 20).count();
                assert!(
                    opaque >= 25,
                    "{kind:?} (dark={dark}) rendered nearly empty ({opaque} pixels)"
                );
            }
        }
        assert_eq!(classify_file_icon("src/main.rs"), FileIconKind::Rust);
        assert_eq!(classify_file_icon("Cargo.toml"), FileIconKind::Toml);
        assert_eq!(classify_file_icon("go.mod"), FileIconKind::GoMod);
        assert_eq!(classify_file_icon("CLAUDE.md"), FileIconKind::Claude);
        assert_eq!(classify_file_icon("AGENTS.md"), FileIconKind::Agents);
    }

    #[test]
    fn all_official_brand_icons_rasterize_cleanly() {
        let mut store = IconStore::new();
        let ctx = egui::Context::default();
        let brands = [
            BrandIcon::Claw,
            BrandIcon::Gemini,
            BrandIcon::Claude,
            BrandIcon::GDrive,
            BrandIcon::Chrome,
            BrandIcon::GitHub,
            BrandIcon::Exa,
            BrandIcon::OpenAI,
            BrandIcon::Anthropic,
            BrandIcon::Ollama,
            BrandIcon::Xai,
            BrandIcon::Qwen,
            BrandIcon::DeepSeek,
            BrandIcon::AlibabaCloud,
            BrandIcon::Mcp,
            BrandIcon::Rust,
            BrandIcon::Git,
            BrandIcon::Cloudflare,
            BrandIcon::Canva,
            BrandIcon::Figma,
            BrandIcon::Notion,
            BrandIcon::Linear,
            BrandIcon::Supabase,
            BrandIcon::Docker,
            BrandIcon::Python,
            BrandIcon::NodeJs,
            BrandIcon::Vercel,
            BrandIcon::Excel,
            BrandIcon::Word,
            BrandIcon::Server,
            BrandIcon::Plugin,
            BrandIcon::Skill,
            BrandIcon::Hook,
            BrandIcon::MacosControl,
        ];
        for b in brands {
            for dark in [false, true] {
                assert!(
                    store.brand(&ctx, b, dark).is_some(),
                    "brand {b:?} dark={dark} failed to rasterize"
                );
            }
        }
    }
}
