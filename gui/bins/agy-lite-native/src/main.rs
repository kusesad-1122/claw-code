#![forbid(unsafe_code)]
//! AgyLite-Native: 100% pure-Rust `eframe/egui 0.38` native desktop shell
//! connected directly in-process to Antigravity CLI (`agy acp --stdio`).
//! Zero `WKWebView`, zero Electron, zero HTML/CSS/JS, zero HTTP/SSE loopback.

#[path = "backend/acp_client.rs"]
mod acp_client;
#[path = "backend/local_data.rs"]
mod local_data;
#[expect(dead_code, reason = "shared backend module with HTTP host")]
#[path = "backend/state.rs"]
mod state;

mod app;
mod codex_settings;
mod codex_settings_data;
mod codex_settings_ext;
mod highlight;
mod hooks;
mod icons;
mod inspector;
mod markdown;
mod pages;
mod popovers;
mod pr_diff;
mod pr_review;
mod sidecar_host;
mod theme;
mod widgets;

use std::path::PathBuf;
use std::process::ExitCode;

use acp_client::{DataStore, resolve_agy_binary};
use app::AgyNativeApp;
use state::AppHub;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("agy-lite-native: {err}");
            ExitCode::FAILURE
        }
    }
}

fn next_val(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    args.next()
        .ok_or_else(|| format!("missing value for {flag}"))
}

fn default_shell_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let bundled = dir.join("../Resources/codex-frontend-shell");
        if bundled.is_dir() {
            return bundled;
        }
        let sibling = dir.join("codex-frontend-shell");
        if sibling.is_dir() {
            return sibling;
        }
    }
    let local = PathBuf::from("codex-frontend-shell");
    if local.is_dir() {
        return local;
    }
    PathBuf::new()
}

fn run() -> Result<(), String> {
    let mut agy_req = PathBuf::from("claw");
    let mut shell_dir = default_shell_dir();
    let mut store_override = None;
    let mut no_backend = false;
    let mut initial_settings_tab = None;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--claw-bin" | "--agy-bin" => {
                agy_req = PathBuf::from(next_val(&mut args, arg.as_str())?);
            }
            "--shell-dir" => shell_dir = PathBuf::from(next_val(&mut args, "--shell-dir")?),
            "--store" => {
                let s = next_val(&mut args, "--store")?;
                store_override = match s.as_str() {
                    "desktop" => Some(DataStore::Desktop),
                    "cli" => Some(DataStore::Cli),
                    other => {
                        return Err(format!("invalid --store {other:?} (expected desktop|cli)"));
                    }
                };
            }
            "--settings-tab" => {
                let slug = next_val(&mut args, "--settings-tab")?;
                initial_settings_tab = codex_settings_data::CodexSettingsTab::from_slug(&slug);
                if initial_settings_tab.is_none() {
                    return Err(format!("unknown --settings-tab {slug:?}"));
                }
            }
            "--no-backend" => no_backend = true,
            "--help" | "-h" => {
                println!(
                    "usage: claw-code-gui [--claw-bin <path>] [--shell-dir <dir>] [--store desktop|cli] [--settings-tab <slug>] [--no-backend]"
                );
                return Ok(());
            }
            other => return Err(format!("unknown argument {other:?}")),
        }
    }

    let agy_bin = resolve_agy_binary(&agy_req);
    let hub = AppHub::new(agy_bin, shell_dir, store_override);
    if !no_backend {
        let _ = hub.start_backend();
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1240.0, 820.0])
            .with_min_inner_size([860.0, 560.0])
            .with_title("Claw Code")
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false),
        centered: true,
        ..eframe::NativeOptions::default()
    };

    eframe::run_native(
        "Claw Code",
        options,
        Box::new(move |cc| {
            theme::configure_fonts(&cc.egui_ctx);
            let mut app = AgyNativeApp::new(
                &cc.egui_ctx,
                cc.embedded_views().clone(),
                hub,
                no_backend,
            );
            if let Some(tab) = initial_settings_tab {
                app.open_settings_tab(tab);
            }
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use crate::icons::BrandIcon;
    use crate::pages::account_greeting_name;
    use crate::popovers::{initials, model_brand, resolve_slash_icon};
    use crate::widgets::{format_reset_countdown, format_tokens_upper};

    #[test]
    fn formats_tokens_and_countdown() {
        assert_eq!(format_tokens_upper(1_048_576), "1M");
        assert_eq!(format_tokens_upper(524_288), "512K");
        assert_eq!(format_tokens_upper(12_345), "12.3K");
        assert_eq!(format_tokens_upper(42), "42");
        assert_eq!(format_reset_countdown(""), "");
        assert_eq!(format_reset_countdown("1970-01-01T00:00:00Z"), "即将重置");
    }

    #[test]
    fn resolves_brand_icons_and_greeting() {
        assert_eq!(account_greeting_name("alice@example.com"), "Alice");
        assert_eq!(account_greeting_name(""), "");
        assert_eq!(initials("alice.smith@example.com"), "AS");
        assert_eq!(initials("solo"), "SO");
        assert_eq!(model_brand("Gemini Helium"), Some(BrandIcon::Gemini));
        assert_eq!(model_brand("Claude Opus 5.5"), Some(BrandIcon::Claude));
        assert_eq!(model_brand("Orchestrator (Neon)"), None);

        let empty = BTreeMap::new();
        assert_eq!(
            resolve_slash_icon("browser", &empty, &empty).0,
            Some(BrandIcon::Chrome)
        );
        assert_eq!(
            resolve_slash_icon("Exa Agent", &empty, &empty),
            (Some(BrandIcon::Exa), None, "Exa")
        );
        assert_eq!(
            resolve_slash_icon("mcp:github:create_pr", &empty, &empty),
            (Some(BrandIcon::GitHub), None, "GitHub")
        );
        assert_eq!(
            resolve_slash_icon("gemini-frontend-design", &empty, &empty),
            (Some(BrandIcon::Gemini), None, "Gemini")
        );
        assert_eq!(
            resolve_slash_icon("antigravity-guide", &empty, &empty),
            (Some(BrandIcon::Antigravity), None, "Antigravity")
        );
    }

    #[test]
    fn groups_tools_diffs_and_hook_keepalives() {
        use crate::hooks::{load_session_hook_events, summarize_hook_label};
        use crate::pages::{TranscriptBlock, build_transcript_blocks, step_summary_text};
        use crate::state::{ChatEntry, ChatEntryKind, ToolCallInfo};

        let tool = |id: u64, kind: &str, path: Option<&str>, add: usize, rem: usize| ChatEntry {
            id,
            text: String::new(),
            attachments: Vec::new(),
            kind: ChatEntryKind::Tool(Box::new(ToolCallInfo {
                id: format!("t{id}"),
                title: format!("Tool {id}"),
                tool_kind: kind.to_owned(),
                status: "completed".to_owned(),
                summary: String::new(),
                output: String::new(),
                file_path: path.map(str::to_owned),
                added_lines: add,
                removed_lines: rem,
                started_at_ms: 1000,
                finished_at_ms: Some(1200),
            })),
        };
        let asst = |id: u64, text: &str| ChatEntry {
            id,
            text: text.to_owned(),
            attachments: Vec::new(),
            kind: ChatEntryKind::Assistant { streaming: false },
        };
        let user = |id: u64, text: &str| ChatEntry {
            id,
            text: text.to_owned(),
            attachments: Vec::new(),
            kind: ChatEntryKind::User,
        };

        let entries = vec![
            user(1, "go"),
            tool(2, "read", None, 0, 0),
            tool(3, "read", None, 0, 0),
            tool(4, "execute", None, 0, 0),
            tool(5, "edit", Some("/tmp/demo.rs"), 10, 2),
            asst(6, "Done."),
            asst(7, "OK"),
            asst(8, "OK"),
            asst(9, "ok"),
        ];
        let blocks = build_transcript_blocks(&entries);
        assert!(matches!(blocks[0], TranscriptBlock::Entry { .. }));
        match &blocks[1] {
            TranscriptBlock::StepGroup { tools, .. } => {
                assert_eq!(tools.len(), 4);
                assert_eq!(
                    step_summary_text(tools),
                    "已读取 2 个文件 已编辑 1 个文件 已运行 1 条命令"
                );
            }
            _ => panic!("expected StepGroup"),
        }
        assert!(matches!(
            blocks[2],
            TranscriptBlock::Entry {
                is_last_asst: true,
                ..
            }
        ));
        match &blocks[3] {
            TranscriptBlock::KeepaliveGroup { entries, .. } => assert_eq!(entries.len(), 3),
            _ => panic!("expected KeepaliveGroup"),
        }
        match &blocks[4] {
            TranscriptBlock::DiffCard { files, .. } => {
                assert_eq!(files.len(), 1);
                assert_eq!(files[0].added, 10);
                assert_eq!(files[0].removed, 2);
            }
            _ => panic!("expected DiffCard"),
        }

        let (lbl, _) = summarize_hook_label(
            "[Message] content=[agy-dart TTL保活 3/12] 仅回复 OK 以保持上下文缓存热度",
        );
        assert_eq!(lbl, "agy-dart TTL保活 3/12");
        assert!(load_session_hook_events("../etc/passwd").is_empty());

        use crate::pages::split_trailing_keepalive_oks;
        assert_eq!(
            split_trailing_keepalive_oks("已交付。\nOK\nOK\nok\n"),
            ("已交付。", 3)
        );
        assert_eq!(
            split_trailing_keepalive_oks("已交付。\nOK"),
            ("已交付。\nOK", 0)
        );
        assert_eq!(split_trailing_keepalive_oks("OK\nOK"), ("", 2));

        use crate::markdown::{is_image_path, parse_file_url};
        assert_eq!(
            parse_file_url("file:///tmp/%E4%B8%AD%E6%96%87.png#L10-L20"),
            Some("/tmp/中文.png".to_owned())
        );
        assert_eq!(parse_file_url("https://example.com/a.png"), None);
        assert!(is_image_path("/tmp/shot.PNG"));
        assert!(!is_image_path("/tmp/main.rs"));

        use crate::highlight::{SyntaxLang, detect_lang, highlight_line};
        assert_eq!(detect_lang("src/pages.rs"), SyntaxLang::Rust);
        assert_eq!(detect_lang("script.py"), SyntaxLang::Python);
        let job = highlight_line(
            "pub fn demo() { let x = 42; }",
            SyntaxLang::Rust,
            12.0,
            true,
        );
        assert!(job.sections.len() >= 4);
    }
}
