use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use codex_shell::assets::{
    AssetCategory, classify_asset, count_rspack_async_chunks, inspect_css_bundle,
};
use codex_shell::bridge::{
    BufferedLogger, DROPPED_LOG_WARNING, FocusStatus, FocusTracker, HostAction, LogLevel, LogTags,
    MAX_BUFFERED_LOG_MESSAGES, MessageBus, MessageSource, SanitizedIssue, StartupPhase,
    StartupState, VisibilityState, WarmupClipMode, WarmupOpacityMode, WindowFocus,
    graphics_prewarmer_samples, resolve_initial_route, route_view_message, sanitize_error,
};
use codex_shell::chunked_message::{
    CHUNKED_MESSAGE_MARKER, ChunkError, ChunkReceiver, ReceiveOutcome, StreamToken,
    encode_chunked_message, is_trusted_message_origin,
};
use codex_shell::domain::{
    ACCENT_COLORS, ReleaseChannel, SUPPORTED_APP_SERVER_METHODS, THEMES, ThemeVariant,
    app_server_error_attributes, classify_app_server_error, default_in_memory_config,
    is_json_rpc_error_code, is_kebab_html_filename, is_safe_single_segment, is_sha256_hex,
    is_valid_data_image_uri, is_windows_path, list_themes, normalize_service_tier,
    normalize_shell_name, parse_heartbeat, parse_thread_deep_link, resolve_accent, resolve_theme,
    rewrite_visualize_directives, truncate_with_ellipsis, workspace_label,
};
use codex_shell::manifest::{ASSET_ENTRIES, PAGE_ENTRIES, verify_shell_dir};
use codex_shell::orbit::{
    ActivityKind, CrossOriginIsolation, NuxPhase, NuxPlaylistConfig, NuxPlaylistState,
    OrbitFrameHost, PlaylistCommand, PresentationMode, ReactionResult, RuntimeSelection,
    SharedArrayBufferSupport, compute_alpha_bounds, fit_neutral, parse_orbit_data_archive,
    point_in_canvas,
};
use codex_shell::templates::ShellPageId;
use codex_shell::templates::csp::{CSP_ELECTRON_WEBVIEW, CSP_ORBIT_FRAME, parse_csp};
use codex_shell::templates::orbit_pages::{FRAME_CSS, NUX_AVATAR_CSS};
use codex_shell::templates::sign_in_error::{SignInErrorView, render_view};
use codex_shell::templates::sign_into_codex::{
    SignInCallbackParams, SignInCallbackState, format_countdown_message,
};
use codex_shell::templates::signed_in_to_codex::SignedInPageParams;
use codex_shell::templates::visualization_viewer::{
    decode_core_fmt_template, encode_core_fmt_template, render_iframe_raw_bytes,
    render_inline_raw_bytes, render_inline_viewer, render_sandboxed_iframe_viewer,
};
use serde_json::json;

fn shell_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("codex-frontend-shell")
}

#[test]
fn all_58_extracted_files_and_11_rust_templates_match_byte_for_byte() {
    let dir = shell_dir();
    if !dir.is_dir() {
        return;
    }
    let report = verify_shell_dir(&dir);
    assert_eq!(report.rendered_pages_total, 11);
    assert_eq!(
        report.rendered_pages_ok,
        11,
        "failures: {:?}",
        report.checks.iter().filter(|c| !c.ok).collect::<Vec<_>>()
    );
    assert_eq!(report.disk_pages_ok, PAGE_ENTRIES.len());
    assert_eq!(report.disk_assets_ok, ASSET_ENTRIES.len());
    assert!(report.manifest_ok);
    assert!(
        report.extra_files.is_empty(),
        "extra files: {:?}",
        report.extra_files
    );
    assert!(report.is_clean());
}

#[test]
fn orbit_companion_stylesheets_match_byte_for_byte() {
    let dir = shell_dir();
    if !dir.is_dir() {
        return;
    }
    let base = dir.join("assets/webview/assets/orbit-character-0c00b3b7469cd4fd/dc076f1e58d59c4e");
    assert_eq!(
        FRAME_CSS.as_bytes(),
        fs::read(base.join("frame.css")).unwrap()
    );
    assert_eq!(
        NUX_AVATAR_CSS.as_bytes(),
        fs::read(base.join("nux-avatar.css")).unwrap()
    );
}

#[test]
fn csp_headers_parse_cleanly() {
    let webview_csp = parse_csp(CSP_ELECTRON_WEBVIEW);
    assert!(
        webview_csp
            .iter()
            .any(|d| d.name == "default-src" && d.sources == ["'none'"])
    );
    assert!(webview_csp.iter().any(|d| d.name == "script-src" && d.sources.contains(&"'wasm-unsafe-eval'".to_owned())));
    let orbit_csp = parse_csp(CSP_ORBIT_FRAME);
    assert_eq!(orbit_csp.len(), 6);
}

#[test]
fn core_fmt_visualization_templates_round_trip_and_render_escaped() {
    for raw in [render_inline_raw_bytes(), render_iframe_raw_bytes()] {
        let pieces = decode_core_fmt_template(&raw).unwrap();
        let encoded = encode_core_fmt_template(&pieces).unwrap();
        assert_eq!(encoded, raw);
    }
    let inline = render_inline_viewer("default-src 'none'", "<Demo>", "body{}", "<p>ok</p>");
    assert!(inline.contains("<title>&lt;Demo&gt;</title>"));
    assert!(inline.contains("html>body{padding:0}"));

    let iframe = render_sandboxed_iframe_viewer("default-src 'none'", "A&B", "", "<h1>hi</h1>");
    assert!(iframe.contains(r#"<title>A&amp;B</title>"#));
    assert!(iframe.contains(r#"title="A&amp;B" srcdoc="&lt;h1&gt;hi&lt;/h1&gt;""#));
}

#[test]
fn auth_pages_enforce_origin_allowlist_and_escape_placeholders() {
    assert_eq!(format_countdown_message(3), "Redirecting in 3s\u{2026}");

    let close = SignInCallbackParams::from_query("needs_setup=false").resolve_state();
    assert_eq!(close, SignInCallbackState::ReadyToClose);

    let rejected =
        SignInCallbackParams::from_query("needs_setup=true&platform_url=https://evil.example")
            .resolve_state();
    assert!(matches!(
        rejected,
        SignInCallbackState::RejectedPlatformOrigin { .. }
    ));

    let allowed = SignInCallbackParams::from_query(
        "needs_setup=true&platform_url=https://platform.api.openai.org&org_id=org_1&project_id=proj_2&plan_type=pro&id_token=tok",
    )
    .resolve_state();
    match allowed {
        SignInCallbackState::RedirectToOrgSetup {
            redirect_url,
            countdown_seconds,
        } => {
            assert_eq!(countdown_seconds, 3);
            assert!(redirect_url.starts_with("https://platform.api.openai.org/org-setup?"));
            assert!(redirect_url.contains("with_org=org_1"));
            assert!(redirect_url.contains("project_id=proj_2"));
        }
        other => panic!("unexpected state: {other:?}"),
    }

    let preview = SignedInPageParams::from_query("preview=true").resolve_state();
    assert_eq!(preview.auto_open_delay_ms, None);
    let live = SignedInPageParams::from_query("").resolve_state();
    assert_eq!(live.auto_open_delay_ms, Some(250));
    assert_eq!(live.deep_link, "codex://threads/new");

    let rendered = render_view(&SignInErrorView {
        error_title: "<script>".to_owned(),
        error_message: "bad & sad".to_owned(),
        error_code: "E_AUTH".to_owned(),
        error_description: "\"quoted\"".to_owned(),
        error_help: "try again".to_owned(),
    });
    assert!(rendered.contains("&lt;script&gt;"));
    assert!(rendered.contains("bad &amp; sad"));
    assert!(rendered.contains("&quot;quoted&quot;"));
    assert!(!rendered.contains("{{error_"));
}

#[test]
fn chunked_message_codec_round_trips_and_rejects_malformed_streams() {
    let repeated = "alpha-beta-gamma-delta-epsilon-zeta-eta-theta";
    let payload = json!({
        "type": "turn-result",
        "text": repeated,
        "copy": repeated,
        "items": [1, true, null, "中文测试字符串足够长以便触发分片编码器"]
    });
    let envelopes = encode_chunked_message("xfer-1", &payload, 10);
    assert_eq!(envelopes.len(), 3);
    assert_eq!(envelopes[0].marker, CHUNKED_MESSAGE_MARKER);

    let mut receiver = ChunkReceiver::new();
    let r0 = receiver
        .receive(serde_json::to_value(&envelopes[0]).unwrap())
        .unwrap();
    assert!(matches!(
        r0,
        ReceiveOutcome::Pending {
            acknowledgement: Some(_)
        }
    ));
    let r1 = receiver
        .receive(serde_json::to_value(&envelopes[1]).unwrap())
        .unwrap();
    assert!(matches!(
        r1,
        ReceiveOutcome::Pending {
            acknowledgement: Some(_)
        }
    ));
    let r2 = receiver
        .receive(serde_json::to_value(&envelopes[2]).unwrap())
        .unwrap();
    assert_eq!(
        r2,
        ReceiveOutcome::Complete {
            message: payload.clone(),
            acknowledgement: codex_shell::chunked_message::ChunkAcknowledgement {
                transfer_id: "xfer-1".to_owned(),
                sequence: 2,
            },
        }
    );

    // Passthrough & trusted origin
    let plain = json!({ "type": "ping" });
    assert_eq!(
        receiver.receive(plain.clone()).unwrap(),
        ReceiveOutcome::Passthrough { message: plain }
    );
    assert!(is_trusted_message_origin(
        "http://127.0.0.1",
        "http://127.0.0.1"
    ));
    assert!(is_trusted_message_origin("anything", "null"));
    assert!(!is_trusted_message_origin("https://a", "https://b"));

    // Unmatched container end error
    let mut asm = codex_shell::chunked_message::ChunkAssembler::new();
    assert_eq!(
        asm.consume(&[StreamToken::ContainerEnd]),
        Err(ChunkError::UnmatchedContainerEnd)
    );
}

#[test]
fn bridge_startup_bus_logger_focus_and_prewarmer_match_source() {
    let mut startup = StartupState::new();
    startup.mark_desktop_starting();
    assert!(startup.is_blocking_paint());
    assert!(startup.reach(StartupPhase::FirstContentVisible));
    assert!(!startup.is_blocking_paint());
    assert!(!startup.reach(StartupPhase::HostReady));
    assert!(startup.has_reached(StartupPhase::RendererReady));
    startup.record_desktop_frame_chunk("542424");
    assert_eq!(startup.desktop_frame_chunk_ids(), vec!["542424".to_owned()]);

    let mut bus = MessageBus::new();
    assert_eq!(
        bus.route_message(
            json!({"type": "mcp-response", "id": 1}),
            MessageSource::Window
        ),
        None
    );
    assert_eq!(
        bus.route_message(
            json!({"type": "personal-workspace-access-blocked", "n": 1}),
            MessageSource::Window
        ),
        None
    );
    assert_eq!(
        bus.route_message(
            json!({"type": "personal-workspace-access-blocked", "n": 2}),
            MessageSource::Window
        ),
        None
    );
    assert_eq!(bus.buffered_len("personal-workspace-access-blocked"), 1);
    assert_eq!(bus.subscribe("mcp-response").len(), 1);
    assert_eq!(
        bus.subscribe("personal-workspace-access-blocked")[0]["n"],
        2
    );

    assert!(matches!(
        route_view_message(&json!({"type": "open-config-toml"})),
        HostAction::OpenConfigToml
    ));
    assert!(matches!(
        route_view_message(&json!({"type": "view-focused"})),
        HostAction::HandledSilently { .. }
    ));
    assert!(matches!(
        route_view_message(&json!({"type": "custom-msg"})),
        HostAction::ForwardToElectronBridge { .. }
    ));

    let mut logger = BufferedLogger::default();
    for i in 0..(MAX_BUFFERED_LOG_MESSAGES + 5) {
        logger.log(i as u64, LogLevel::Info, "msg", LogTags::default());
    }
    let flushed = logger.flush();
    assert_eq!(flushed.len(), MAX_BUFFERED_LOG_MESSAGES + 1);
    assert_eq!(flushed.last().unwrap().message, DROPPED_LOG_WARNING);

    let sanitized = sanitize_error(
        &"X".repeat(120),
        "boom",
        Some("trace"),
        Some("CODE"),
        &vec![
            SanitizedIssue {
                code: "c".to_owned(),
                path: vec!["p".to_owned(); 12]
            };
            8
        ],
        None,
    );
    assert_eq!(sanitized.error_name.len(), 80);
    assert_eq!(sanitized.error_issues.len(), 5);
    assert_eq!(sanitized.error_issues[0].path.len(), 8);

    let mut focus = FocusTracker::new();
    focus.update(VisibilityState::Visible, WindowFocus::Focused, 100.0, false);
    assert_eq!(
        *focus.status(),
        FocusStatus::Focused {
            at_ms: 100.0,
            already_focused: true
        }
    );
    focus.update(VisibilityState::Hidden, WindowFocus::Blurred, 200.0, true);
    assert_eq!(*focus.status(), FocusStatus::Interrupted);

    assert_eq!(
        resolve_initial_route(Some(" /code-review "), "?initialRoute=/plugins"),
        Some("/code-review".to_owned())
    );
    assert_eq!(
        resolve_initial_route(None, "?initialRoute=%2Fplugins"),
        Some("/plugins".to_owned())
    );

    let samples = graphics_prewarmer_samples();
    assert_eq!(samples.len(), 14);
    assert_eq!(samples[0].clip, WarmupClipMode::None);
    assert_eq!(samples[0].opacity, WarmupOpacityMode::Child);
    assert_eq!(samples[13].clip, WarmupClipMode::Fractional);
    assert_eq!(samples[13].opacity, WarmupOpacityMode::Parent);
}

#[test]
fn domain_modules_match_446058_logic() {
    assert_eq!(ACCENT_COLORS.len(), 11);
    assert_eq!(THEMES.len(), 29);
    assert_eq!(resolve_theme("proof", Some(ThemeVariant::Dark)).id, "codex");
    assert_eq!(
        resolve_theme("proof", Some(ThemeVariant::Light)).id,
        "proof"
    );
    assert_eq!(resolve_accent("missing"), "neutral");
    assert!(list_themes(Some(ThemeVariant::Light)).len() < THEMES.len());

    assert!(is_json_rpc_error_code(-32602));
    assert!(!is_json_rpc_error_code(200));
    assert_eq!(
        classify_app_server_error(
            "failed to load configuration: bad in `features.guardianv3.enabled`"
        ),
        Some("invalid_config_guardian")
    );
    assert_eq!(
        classify_app_server_error("Connection for host ID abc not found"),
        Some("remote_unavailable")
    );
    let attrs = app_server_error_attributes(-32001, "auth failed");
    assert_eq!(attrs["app_server.failure_reason"], "unauthorized");

    let link = parse_thread_deep_link(
        "codex://threads/01984de2-8f74-7c91-a3b2-5c5e937cf318?view=review&diffFilter=last-turn&path=src/lib.rs",
        false,
    )
    .unwrap();
    assert!(link.open_review);
    assert_eq!(link.review_path.as_deref(), Some("src/lib.rs"));

    assert_eq!(SUPPORTED_APP_SERVER_METHODS.len(), 44);
    assert_eq!(normalize_service_tier(Some("priority")), Some("fast"));
    assert_eq!(default_in_memory_config().len(), 29);
    assert!(ReleaseChannel::Nightly.supports_flight_recorder());
    assert!(!ReleaseChannel::Prod.is_internal());
    assert_eq!(normalize_shell_name("git-bash.exe"), Some("bash"));
    assert!(is_valid_data_image_uri("data:image/png;base64,AAAA"));
    assert!(!is_valid_data_image_uri("data:image/svg+xml;base64,AAAA"));

    let hb = parse_heartbeat("<heartbeat><automation_id>a1</automation_id><current_time_iso>2026-12-27T00:00:00Z</current_time_iso><instructions>Check</instructions></heartbeat>").unwrap();
    assert_eq!(hb.automation_id.as_deref(), Some("a1"));
    assert_eq!(
        rewrite_visualize_directives("hi \u{E200}visualize\u{E202}my-chart.html\u{E201}!"),
        "hi ::codex-inline-vis{file=\"my-chart.html\"}!"
    );
    assert!(is_kebab_html_filename("sales-chart-2026.html"));
    assert!(!is_kebab_html_filename("BadName.html"));
    assert_eq!(truncate_with_ellipsis("hello world", 7), "hello\u{2026}");
    assert!(is_safe_single_segment("report.json"));
    assert!(!is_safe_single_segment("../secret"));
    assert!(is_sha256_hex(&"a".repeat(64)));
    assert!(is_windows_path(r"C:\Users\demo"));
    let mut labels = BTreeMap::new();
    labels.insert("/work/proj".to_owned(), "My Project".to_owned());
    assert_eq!(workspace_label("/work/proj", &labels), "My Project");
}

#[test]
fn orbit_runtime_playlist_host_and_real_data_archive_parse() {
    assert_eq!(ActivityKind::ALL.len(), 66);

    let threaded = RuntimeSelection::select(
        CrossOriginIsolation::Isolated,
        SharedArrayBufferSupport::Available,
    );
    assert_eq!(
        threaded.resolve_path("orbit-characters.wasm"),
        "../runtime/orbit-characters.wasm"
    );
    let single = RuntimeSelection::select(
        CrossOriginIsolation::NotIsolated,
        SharedArrayBufferSupport::Unavailable,
    );
    assert_eq!(
        single.resolve_path("orbit-characters.wasm"),
        "../runtime/single-thread/orbit-characters.wasm"
    );
    assert_eq!(
        single.resolve_path("orbit-characters.data"),
        "../runtime/orbit-characters.data"
    );

    let mut rgba = vec![0u8; 4 * 4 * 4];
    rgba[(4 + 1) * 4 + 3] = 255;
    rgba[(2 * 4 + 2) * 4 + 3] = 255;
    let bounds = compute_alpha_bounds(&rgba, 4, 4, 8).unwrap();
    let fit = fit_neutral(bounds, 4, 4).unwrap();
    let (px, py) = point_in_canvas(0.5, 0.5, fit);
    assert!((0.0..=1.0).contains(&px) && (0.0..=1.0).contains(&py));

    let mut playlist = NuxPlaylistState::new();
    playlist.configure(NuxPlaylistConfig {
        active: true,
        motion_active: true,
        reduced_motion: false,
    });
    let c0 = playlist.tick(0.0, true, ReactionResult::Busy);
    assert_eq!(c0, vec![PlaylistCommand::PlaySignature]);
    let c1 = playlist.tick(200.0, true, ReactionResult::Accepted);
    assert!(matches!(
        c1.last(),
        Some(PlaylistCommand::StartActivity {
            phase: NuxPhase::Working,
            ..
        })
    ));

    let mut host = OrbitFrameHost::new();
    assert!(host.receive(
        &json!({
            "type": "orbit-character",
            "ownerId": "owner-1",
            "presentation": "editor",
            "active": true,
            "reducedMotion": false,
            "state": [1, 2, 3],
            "requestReady": true
        }),
        PresentationMode::Avatar
    ));
    assert!(!host.receive(
        &json!({ "type": "orbit-character-dispose", "ownerId": "other" }),
        PresentationMode::Avatar
    ));
    assert!(host.receive(
        &json!({ "type": "orbit-character-dispose", "ownerId": "owner-1" }),
        PresentationMode::Avatar
    ));
    assert!(host.disposed);

    let dir = shell_dir();
    if !dir.is_dir() {
        return;
    }
    let data_bytes = fs::read(dir.join(
        "assets/webview/assets/orbit-character-0c00b3b7469cd4fd/runtime/orbit-characters.data",
    ))
    .unwrap();
    let archive = parse_orbit_data_archive(&data_bytes).unwrap();
    assert!(
        archive
            .header_entries
            .contains(&"orbit_matte.filamat".to_owned())
    );
    assert!(!archive.zlib_blocks.is_empty());
    assert!(archive.trailing_png_end_marker);
}

#[test]
fn css_bundle_and_rspack_entry_inspection_match_real_assets() {
    assert_eq!(
        classify_asset("assets/webview/assets/348410.4edb6f9e22.js"),
        AssetCategory::CodexShellEntry
    );
    assert_eq!(ShellPageId::ALL.len(), 11);

    let dir = shell_dir();
    if !dir.is_dir() {
        return;
    }
    let css = fs::read_to_string(dir.join("assets/webview/assets/c1686baad7bb.css")).unwrap();
    let summary = inspect_css_bundle(&css);
    assert_eq!(summary.layers.len(), 5);
    assert_eq!(summary.keyframes.len(), 18);
    assert!(summary.custom_property_count >= 2000);

    let entry = fs::read_to_string(dir.join("assets/webview/assets/348410.4edb6f9e22.js")).unwrap();
    let chunks = count_rspack_async_chunks(&entry);
    assert_eq!(chunks.js_chunks, 9333);
    assert_eq!(chunks.css_chunks, 1589);
    assert_eq!(chunks.total, 10_922);
}
