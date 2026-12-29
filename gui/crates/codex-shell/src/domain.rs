//! Core Codex webview domain logic ported from `446058.9c86ee8e7d.js`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use url::Url;

/// All 11 appearance accent colors (`O89C.W`).
pub const ACCENT_COLORS: [&str; 11] = [
    "blue", "cyan", "green", "lime", "magenta", "neutral", "orange", "pink", "purple", "slate",
    "yellow",
];

/// Storage key for appearance accents (`O89C.l`).
pub const APPEARANCE_ACCENTS_KEY: &str = "appearance-accents";

/// Theme variant polarity (`O89C`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeVariant {
    Dark,
    Light,
}

/// One theme entry from `O89C.M`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ThemeDefinition {
    pub id: &'static str,
    pub label: &'static str,
    pub variants: &'static [ThemeVariant],
}

/// Complete catalog of all 29 Codex themes (`O89C.R` / `O89C.M`).
pub const THEMES: [ThemeDefinition; 29] = [
    ThemeDefinition {
        id: "ayu",
        label: "Ayu",
        variants: &[ThemeVariant::Dark],
    },
    ThemeDefinition {
        id: "catppuccin",
        label: "Catppuccin",
        variants: &[ThemeVariant::Dark, ThemeVariant::Light],
    },
    ThemeDefinition {
        id: "absolutely",
        label: "Absolutely",
        variants: &[ThemeVariant::Dark, ThemeVariant::Light],
    },
    ThemeDefinition {
        id: "codex",
        label: "Codex",
        variants: &[ThemeVariant::Dark, ThemeVariant::Light],
    },
    ThemeDefinition {
        id: "dracula",
        label: "Dracula",
        variants: &[ThemeVariant::Dark],
    },
    ThemeDefinition {
        id: "everforest",
        label: "Everforest",
        variants: &[ThemeVariant::Dark, ThemeVariant::Light],
    },
    ThemeDefinition {
        id: "github",
        label: "GitHub",
        variants: &[ThemeVariant::Dark, ThemeVariant::Light],
    },
    ThemeDefinition {
        id: "gruvbox",
        label: "Gruvbox",
        variants: &[ThemeVariant::Dark, ThemeVariant::Light],
    },
    ThemeDefinition {
        id: "linear",
        label: "Linear",
        variants: &[ThemeVariant::Dark, ThemeVariant::Light],
    },
    ThemeDefinition {
        id: "lobster",
        label: "Lobster",
        variants: &[ThemeVariant::Dark],
    },
    ThemeDefinition {
        id: "material",
        label: "Material",
        variants: &[ThemeVariant::Dark],
    },
    ThemeDefinition {
        id: "matrix",
        label: "Matrix",
        variants: &[ThemeVariant::Dark],
    },
    ThemeDefinition {
        id: "monokai",
        label: "Monokai",
        variants: &[ThemeVariant::Dark],
    },
    ThemeDefinition {
        id: "night-owl",
        label: "Night Owl",
        variants: &[ThemeVariant::Dark],
    },
    ThemeDefinition {
        id: "nord",
        label: "Nord",
        variants: &[ThemeVariant::Dark],
    },
    ThemeDefinition {
        id: "notion",
        label: "Notion",
        variants: &[ThemeVariant::Dark, ThemeVariant::Light],
    },
    ThemeDefinition {
        id: "og",
        label: "OG",
        variants: &[ThemeVariant::Dark],
    },
    ThemeDefinition {
        id: "oscurange",
        label: "Oscurange",
        variants: &[ThemeVariant::Dark],
    },
    ThemeDefinition {
        id: "one",
        label: "One",
        variants: &[ThemeVariant::Dark, ThemeVariant::Light],
    },
    ThemeDefinition {
        id: "proof",
        label: "Proof",
        variants: &[ThemeVariant::Light],
    },
    ThemeDefinition {
        id: "raycast",
        label: "Raycast",
        variants: &[ThemeVariant::Dark, ThemeVariant::Light],
    },
    ThemeDefinition {
        id: "rose-pine",
        label: "Rose Pine",
        variants: &[ThemeVariant::Dark, ThemeVariant::Light],
    },
    ThemeDefinition {
        id: "sentry",
        label: "Sentry",
        variants: &[ThemeVariant::Dark],
    },
    ThemeDefinition {
        id: "solarized",
        label: "Solarized",
        variants: &[ThemeVariant::Dark, ThemeVariant::Light],
    },
    ThemeDefinition {
        id: "tokyo-night",
        label: "Tokyo Night",
        variants: &[ThemeVariant::Dark],
    },
    ThemeDefinition {
        id: "temple",
        label: "Temple",
        variants: &[ThemeVariant::Dark],
    },
    ThemeDefinition {
        id: "vercel",
        label: "Vercel",
        variants: &[ThemeVariant::Dark, ThemeVariant::Light],
    },
    ThemeDefinition {
        id: "vscode-plus",
        label: "VS Code Plus",
        variants: &[ThemeVariant::Dark, ThemeVariant::Light],
    },
    ThemeDefinition {
        id: "xcode",
        label: "Xcode",
        variants: &[ThemeVariant::Dark, ThemeVariant::Light],
    },
];

/// Resolves a theme by ID and optional polarity, falling back to `codex` (`O89C.a`).
#[must_use]
pub fn resolve_theme(theme_id: &str, variant: Option<ThemeVariant>) -> &'static ThemeDefinition {
    THEMES
        .iter()
        .find(|t| t.id == theme_id && variant.is_none_or(|v| t.variants.contains(&v)))
        .or_else(|| THEMES.iter().find(|t| t.id == "codex"))
        .unwrap_or(&THEMES[3])
}

/// Resolves an accent color, falling back to `"neutral"` (`O89C.d`).
#[must_use]
pub fn resolve_accent(accent: &str) -> &'static str {
    ACCENT_COLORS
        .iter()
        .copied()
        .find(|candidate| *candidate == accent)
        .unwrap_or("neutral")
}

/// Returns themes compatible with `variant`, sorted case-insensitively by label (`O89C.P`).
#[must_use]
pub fn list_themes(variant: Option<ThemeVariant>) -> Vec<&'static ThemeDefinition> {
    let mut list: Vec<&'static ThemeDefinition> = THEMES
        .iter()
        .filter(|t| variant.is_none_or(|v| t.variants.contains(&v)))
        .collect();
    list.sort_by_key(|t| t.label.to_ascii_lowercase());
    list
}

/// Returns `true` when `code` is a JSON-RPC server/protocol error (`rHOC.R`).
#[must_use]
pub const fn is_json_rpc_error_code(code: i64) -> bool {
    code == -32700 || (code >= -32603 && code <= -32600) || (code >= -32099 && code <= -32000)
}

/// Classifies an app-server error message into Codex's canonical `failure_reason` (`rHOC.i`).
#[must_use]
pub fn classify_app_server_error(message: &str) -> Option<&'static str> {
    if message.contains("Connection for host ID") && message.contains(" not found") {
        return Some("remote_unavailable");
    }
    const LITERAL_RULES: [(&str, &str); 21] = [
        ("expected active turn id", "active_turn_mismatch"),
        (
            "Configuration was modified since last read",
            "config_modified",
        ),
        ("os error 28", "disk_full"),
        ("os error 112", "disk_full"),
        ("no goal exists", "goal_not_found"),
        ("Invalid configuration:", "invalid_config"),
        ("expected any valid TOML value", "invalid_config"),
        (
            "AbsolutePathBuf deserialized without a base path",
            "invalid_config",
        ),
        ("failed to load configuration:", "invalid_config"),
        ("no active turn to", "no_active_turn"),
        ("Codex app-server is not available", "remote_unavailable"),
        (
            "thread rollback requires persisted thread history",
            "rollback_history_missing",
        ),
        ("rollback already in progress", "rollback_in_progress"),
        ("no rollout found for thread id", "rollout_not_found"),
        ("failed to resolve rollout path", "rollout_not_found"),
        (" is archived", "thread_archived"),
        ("thread not found:", "thread_not_found"),
        (
            "Client specified an invalid argument: unknown thread:",
            "thread_not_found",
        ),
        (
            "Cannot rollback while a turn is in progress",
            "turn_in_progress",
        ),
        ("Unauthorized", "unauthorized"),
        ("auth failed", "unauthorized"),
    ];
    // Guardian config rules run before generic `failed to load configuration:` just like `rHOC`.
    if message.starts_with("failed to load configuration: ")
        && (message.contains("\n`features.guardianv2")
            || message.contains("\n`features.guardianv3")
            || message.contains("\n`auto_review")
            || message.contains("in `features.guardianv2")
            || message.contains("in `features.guardianv3")
            || message.contains("in `auto_review")
            || message.contains("Guardian v2 ")
            || message.contains("features.guardianv3.")
            || message.contains("elastic section ")
            || message.contains("sync_elastic_sections ")
            || message.contains("async_elastic_sections ")
            || message.contains("min_total_section_tokens ")
            || message.contains("max_total_section_tokens ")
            || message.contains("max_section_entry_tokens "))
    {
        return Some("invalid_config_guardian");
    }
    LITERAL_RULES
        .iter()
        .find(|(needle, _)| message.contains(needle))
        .map(|(_, reason)| *reason)
}

/// Builds telemetry attributes for an app-server JSON-RPC error (`rHOC.S`).
#[must_use]
pub fn app_server_error_attributes(code: i64, message: &str) -> BTreeMap<String, Value> {
    let mut attrs = BTreeMap::new();
    if is_json_rpc_error_code(code) {
        attrs.insert("app_server.error_code".to_owned(), Value::from(code));
        if let Some(reason) = classify_app_server_error(message) {
            attrs.insert("app_server.failure_reason".to_owned(), Value::from(reason));
        }
    }
    attrs
}

/// Review diff filter parsed from `codex://threads/<uuid>?view=review&diffFilter=...` (`qDkW`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReviewDiffFilter {
    Branch,
    LastTurn,
}

/// Parsed `codex://threads/<uuid>` deep link (`qDkW.F`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadDeepLink {
    pub conversation_id: String,
    pub open_review: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_diff_filter: Option<ReviewDiffFilter>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_path: Option<String>,
}

/// Route constants from `qDkW`.
pub const ROUTE_GLOBAL_DICTATION: &str = "/global-dictation";
pub const ROUTE_GLOBAL_DICTATION_SETUP: &str = "/global-dictation/setup";
pub const ROUTE_CODE_REVIEW: &str = "/code-review";
pub const ROUTE_SHARE: &str = "/share";
pub const ROUTE_PLUGINS: &str = "/plugins";
pub const ROUTE_MCP_APP: &str = "/mcp-app";
pub const ROUTE_SETTINGS_PLUGINS: &str = "/settings/plugins";
pub const ROUTE_SKILLS_MANAGE: &str = "/skills/manage";
pub const ROUTE_LOCAL: &str = "/local";
pub const ROUTE_REMOTE: &str = "/remote";

/// Parses a `codex://threads/<uuid>` deep link matching `qDkW.F`.
#[must_use]
pub fn parse_thread_deep_link(input: &str, allow_extra_segments: bool) -> Option<ThreadDeepLink> {
    let url = Url::parse(input).ok()?;
    if url.scheme() != "codex" || url.host_str() != Some("threads") {
        return None;
    }
    let mut segments = url.path().split('/').filter(|s| !s.is_empty());
    let conversation_id = segments.next()?;
    let has_extra = segments.next().is_some();
    if has_extra && !allow_extra_segments {
        return None;
    }
    if !is_uuid(conversation_id) {
        return None;
    }
    let mut view = None;
    let mut diff_filter = None;
    let mut review_path = None;
    for (k, v) in url.query_pairs() {
        match k.as_ref() {
            "view" if v == "review" => view = Some("review"),
            "diffFilter" if v == "branch" => diff_filter = Some(ReviewDiffFilter::Branch),
            "diffFilter" if v == "last-turn" => diff_filter = Some(ReviewDiffFilter::LastTurn),
            "path" if !v.is_empty() => review_path = Some(v.into_owned()),
            _ => {}
        }
    }
    if view != Some("review") {
        return Some(ThreadDeepLink {
            conversation_id: conversation_id.to_owned(),
            open_review: false,
            review_diff_filter: None,
            review_path: None,
        });
    }
    match diff_filter {
        None => Some(ThreadDeepLink {
            conversation_id: conversation_id.to_owned(),
            open_review: true,
            review_diff_filter: None,
            review_path: None,
        }),
        Some(filter) => Some(ThreadDeepLink {
            conversation_id: conversation_id.to_owned(),
            open_review: true,
            review_diff_filter: Some(filter),
            review_path,
        }),
    }
}

fn is_uuid(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 36 {
        return false;
    }
    for (i, &ch) in b.iter().enumerate() {
        if matches!(i, 8 | 13 | 18 | 23) {
            if ch != b'-' {
                return false;
            }
        } else if !ch.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

/// Exact list of all 44 supported app-server JSON-RPC methods from `tOOY.s`.
pub const SUPPORTED_APP_SERVER_METHODS: [&str; 44] = [
    "app/installed",
    "config/batchWrite",
    "config/read",
    "configRequirements/read",
    "command/exec",
    "environment/info",
    "model/list",
    "permissionProfile/list",
    "thread/archive",
    "thread/approveGuardianDeniedAction",
    "thread/goal/get",
    "thread/goal/set",
    "thread/goal/clear",
    "thread/list",
    "thread/metadata/update",
    "thread/name/set",
    "thread/read",
    "thread/queue/add",
    "thread/queue/list",
    "thread/queue/update",
    "thread/queue/delete",
    "thread/queue/reorder",
    "thread/realtime/appendAudio",
    "thread/realtime/appendSpeech",
    "thread/realtime/appendText",
    "thread/realtime/listVoices",
    "thread/realtime/start",
    "thread/realtime/stop",
    "thread/resume",
    "thread/revert",
    "thread/settings/update",
    "thread/start",
    "thread/startAeon",
    "thread/stop",
    "thread/items/list",
    "thread/inject_items",
    "thread/turns/list",
    "thread/unarchive",
    "thread/unsubscribe",
    "turn/addUserMessage",
    "turn/interrupt",
    "turn/settings/update",
    "turn/start",
    "turn/steer",
];

/// Normalizes a `serviceTier` value matching `tOOY.send` (`"priority"` -> `"fast"`).
#[must_use]
pub fn normalize_service_tier(tier: Option<&str>) -> Option<&'static str> {
    match tier {
        Some("priority" | "fast") => Some("fast"),
        Some("flex") => Some("flex"),
        Some("ultrafast") => Some("ultrafast"),
        _ => None,
    }
}

/// All 29 default keys of `tOOY`'s in-memory Codex config snapshot.
#[must_use]
pub fn default_in_memory_config() -> Map<String, Value> {
    let mut m = Map::new();
    for key in [
        "model",
        "review_model",
        "model_context_window",
        "model_auto_compact_token_limit",
        "model_auto_compact_token_limit_scope",
        "model_provider",
        "approval_policy",
        "approvals_reviewer",
        "sandbox_mode",
        "sandbox_workspace_write",
        "forced_chatgpt_workspace_id",
        "forced_login_method",
        "web_search",
        "client_search_provider",
        "tools",
        "profile",
        "instructions",
        "developer_instructions",
        "compact_prompt",
        "model_reasoning_effort",
        "model_reasoning_summary",
        "model_verbosity",
        "service_tier",
        "analytics",
        "apps",
        "browser_use",
        "computer_use",
        "desktop",
    ] {
        m.insert(key.to_owned(), Value::Null);
    }
    m.insert("profiles".to_owned(), Value::Object(Map::new()));
    m
}

/// Release channel enum matching `vENW.x`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReleaseChannel {
    Dev,
    Agent,
    Nightly,
    InternalAlpha,
    PublicBeta,
    Prod,
}

impl ReleaseChannel {
    /// Returns `true` for internal channels (`dev`, `agent`, `nightly`, `internal-alpha`).
    #[must_use]
    pub const fn is_internal(self) -> bool {
        matches!(
            self,
            Self::Dev | Self::Agent | Self::Nightly | Self::InternalAlpha
        )
    }

    /// Returns `true` when Flight Recorder is enabled (`nightly` or `dev`).
    #[must_use]
    pub const fn supports_flight_recorder(self) -> bool {
        matches!(self, Self::Nightly | Self::Dev)
    }

    /// Returns `true` when React Scan is enabled (`dev`, `agent`, `nightly`).
    #[must_use]
    pub const fn supports_react_scan(self) -> bool {
        matches!(self, Self::Dev | Self::Agent | Self::Nightly)
    }
}

/// Shell executable normalizer matching `DgzO.d`.
#[must_use]
pub fn normalize_shell_name(executable: &str) -> Option<&'static str> {
    match executable {
        "bash" | "bash.exe" | "git-bash.exe" => Some("bash"),
        "cmd" | "cmd.exe" => Some("cmd"),
        "powershell" | "powershell.exe" | "pwsh" | "pwsh.exe" => Some("powershell"),
        "sh" | "sh.exe" => Some("sh"),
        "zsh" | "zsh.exe" => Some("zsh"),
        _ => None,
    }
}

/// Git commit author constant (`PotF.C`).
pub const GIT_AUTHOR_CODEX: &str = "Codex <noreply@openai.com>";

/// Canonical error text when git is unavailable (`PotF.o`).
pub const GIT_UNAVAILABLE_MESSAGE: &str = "Git is unavailable";

/// Supported image attachment extensions (`L7BT.h`).
pub const SUPPORTED_IMAGE_EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];

/// Validates a base64 `data:image/...` URI matching `ccIW.G` (`<= 16,384` bytes).
#[must_use]
pub fn is_valid_data_image_uri(uri: &str) -> bool {
    if uri.len() > 16_384 {
        return false;
    }
    let Some(rest) = uri.strip_prefix("data:image/") else {
        return false;
    };
    let Some((mime_and_enc, payload)) = rest.split_once(',') else {
        return false;
    };
    let Some(mime) = mime_and_enc.strip_suffix(";base64") else {
        return false;
    };
    if !matches!(
        mime,
        "avif" | "bmp" | "gif" | "jpeg" | "png" | "webp" | "x-icon" | "vnd.microsoft.icon"
    ) {
        return false;
    }
    !payload.is_empty()
        && payload.len() % 4 == 0
        && payload
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'=')
}

/// Parsed `<heartbeat>` automation payload (`lTRt.t`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeartbeatPayload {
    pub automation_id: Option<String>,
    pub current_time_iso: String,
    pub instructions: String,
}

/// Parses a `<heartbeat>...</heartbeat>` envelope matching `lTRt.t`.
#[must_use]
pub fn parse_heartbeat(input: &str) -> Option<HeartbeatPayload> {
    let trimmed = input.trim();
    if !trimmed.starts_with("<heartbeat>") || !trimmed.ends_with("</heartbeat>") {
        return None;
    }
    let current_time_iso = extract_xml_tag(trimmed, "current_time_iso")?;
    let instructions = extract_xml_tag(trimmed, "instructions")?;
    let automation_id = extract_xml_tag(trimmed, "automation_id");
    Some(HeartbeatPayload {
        automation_id,
        current_time_iso,
        instructions,
    })
}

fn extract_xml_tag(haystack: &str, tag: &str) -> Option<String> {
    let lower = haystack.to_ascii_lowercase();
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = lower.find(&open)? + open.len();
    let end = lower[start..].find(&close)? + start;
    Some(haystack[start..end].trim().to_owned())
}

/// Rewrites `\u{E200}visualize\u{E202}...\u{E201}` tokens into `::codex-inline-vis{...}`
/// or `::codex-live-vis{...}` directives matching `NrZa.Z`.
#[must_use]
pub fn rewrite_visualize_directives(input: &str) -> String {
    const PREFIX: &str = "\u{E200}visualize\u{E202}";
    const END: char = '\u{E201}';
    if !input.contains(PREFIX) {
        return input.to_owned();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find(PREFIX) {
        out.push_str(&rest[..pos]);
        let after_prefix = &rest[pos + PREFIX.len()..];
        let Some(end_pos) = after_prefix.find(END) else {
            out.push_str(&rest[pos..]);
            return out;
        };
        let raw_payload = &after_prefix[..end_pos];
        let full_token = &rest[pos..pos + PREFIX.len() + end_pos + END.len_utf8()];
        out.push_str(&format_visualize_directive(raw_payload, full_token));
        rest = &after_prefix[end_pos + END.len_utf8()..];
    }
    out.push_str(rest);
    out
}

fn format_visualize_directive(raw_payload: &str, original: &str) -> String {
    let parsed: Value = if raw_payload.starts_with('{') {
        match serde_json::from_str(raw_payload) {
            Ok(v) => v,
            Err(_) => return original.to_owned(),
        }
    } else {
        serde_json::json!({ "path": raw_payload })
    };
    let is_live = parsed.get("type").and_then(Value::as_str) == Some("live");
    let tag = if is_live {
        "codex-live-vis"
    } else {
        "codex-inline-vis"
    };
    let Some(path_val) = parsed.get("path") else {
        return original.to_owned();
    };
    if path_val.is_null() {
        return if is_live {
            format!("::{tag}{{}}")
        } else {
            original.to_owned()
        };
    }
    let Some(path) = path_val.as_str() else {
        return original.to_owned();
    };
    let normalized = path.replace('\\', "/");
    let basename = normalized.rsplit('/').next().unwrap_or(&normalized);
    if normalized.split('/').any(|seg| seg == "..")
        || path.contains(['"', '\n', '\r'])
        || !is_kebab_html_filename(basename)
    {
        return original.to_owned();
    }
    let attr_key = if path.starts_with('/') || path.contains('/') || path.contains('\\') {
        "path"
    } else {
        "file"
    };
    let title_attr = parsed
        .get("title")
        .and_then(Value::as_str)
        .filter(|t| !t.contains(['"', '\n', '\r']))
        .map_or_else(String::new, |t| format!(r#" title="{t}""#));
    let mode_attr = if !is_live && parsed.get("mode").and_then(Value::as_str) == Some("wide") {
        r#" mode="wide""#
    } else {
        ""
    };
    format!("::{tag}{{{attr_key}=\"{path}\"{title_attr}{mode_attr}}}")
}

/// Validates kebab-case visualization HTML filename matching `C1NV.k`.
#[must_use]
pub fn is_kebab_html_filename(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".html") else {
        return false;
    };
    !stem.is_empty()
        && !stem.starts_with('-')
        && !stem.ends_with('-')
        && !stem.contains("--")
        && stem
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Constants from `h5C1`, `kVpL`, `D4oR`, and `O0y2`.
pub const THREAD_TAB_ROUTES_PREFIX: &str = "thread-tab-routes-v1:";
pub const CHATGPT_MIGRATION_KEY: &str = "chatgpt-migration-announcement-completed-v1";
pub const MY_REQUEST_HEADER: &str = "## My request:";
pub const PAGE_COMMENT_OPEN: &str = "<page-comment-context>\n";
pub const PAGE_COMMENT_CLOSE: &str = "\n</page-comment-context>\n";
pub const RESPONSE_ANNOTATIONS_HEADER: &str = "# Response annotations:";

/// One typed setting schema entry ported from `dSQO`, `SIVm`, `yBts`, `bBPO`, `l7a0`, `W64F`, `bEZL`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SettingSchemaEntry {
    pub key: &'static str,
    pub agent_access: &'static str,
    pub default_json: &'static str,
    pub description: &'static str,
}

/// Subset of canonical Codex shell setting descriptors extracted from `446058.9c86ee8e7d.js`.
pub const SETTING_SCHEMAS: [SettingSchemaEntry; 14] = [
    SettingSchemaEntry {
        key: "conversationDetailMode",
        agent_access: "read-write",
        default_json: "\"STEPS_COMMANDS\"",
        description: "How much turn detail Codex shows",
    },
    SettingSchemaEntry {
        key: "realtimeVoiceScreenContextEnabled",
        agent_access: "hidden",
        default_json: "true",
        description: "Whether realtime voice can inspect the foreground app when the user refers to screen content",
    },
    SettingSchemaEntry {
        key: "pagesFontSize",
        agent_access: "read-write",
        default_json: "15",
        description: "Base font size for Page text",
    },
    SettingSchemaEntry {
        key: "pagesFullWidth",
        agent_access: "read-write",
        default_json: "false",
        description: "Display Pages using the full available width for this viewer",
    },
    SettingSchemaEntry {
        key: "pagesSmartPunctuationEnabled",
        agent_access: "read-write",
        default_json: "true",
        description: "Automatically convert quotes, dashes, ellipses, arrows, and math symbols while typing in Pages",
    },
    SettingSchemaEntry {
        key: "git-branch-prefix",
        agent_access: "read-write",
        default_json: "\"codex/\"",
        description: "Prefix for branches Codex creates",
    },
    SettingSchemaEntry {
        key: "git-always-force-push",
        agent_access: "read-write",
        default_json: "false",
        description: "Whether Codex always force-pushes branches",
    },
    SettingSchemaEntry {
        key: "git-create-pull-request-as-draft",
        agent_access: "read-write",
        default_json: "true",
        description: "Whether Codex creates pull requests as drafts",
    },
    SettingSchemaEntry {
        key: "git-pull-request-merge-method",
        agent_access: "read-write",
        default_json: "\"merge\"",
        description: "Preferred pull request merge method",
    },
    SettingSchemaEntry {
        key: "git-pr-poll-interval-seconds",
        agent_access: "read-write",
        default_json: "15",
        description: "Minimum interval in seconds for automatic pull request refreshes (15–300).",
    },
    SettingSchemaEntry {
        key: "git-review-mode",
        agent_access: "read-write",
        default_json: "\"full\"",
        description: "Whether Git Review uses all sources or only recorded Last Turn changes",
    },
    SettingSchemaEntry {
        key: "worktree-auto-cleanup-enabled",
        agent_access: "read-write",
        default_json: "true",
        description: "Whether Codex automatically cleans up old worktrees",
    },
    SettingSchemaEntry {
        key: "worktree-keep-count",
        agent_access: "read-write",
        default_json: "15",
        description: "How many recent worktrees Codex keeps",
    },
    SettingSchemaEntry {
        key: "sidebarShowYourDotInRecents",
        agent_access: "hidden",
        default_json: "true",
        description: "Whether Priority includes chats created by your dot",
    },
];

/// Truncates a title string matching `LUAp.f` (adds `…` when trimmed).
#[must_use]
pub fn truncate_with_ellipsis(input: &str, max_chars: usize) -> String {
    let chars: Vec<char> = input.chars().collect();
    if chars.len() <= max_chars {
        return input.to_owned();
    }
    let prefix: String = chars
        .into_iter()
        .take(max_chars.saturating_sub(1))
        .collect();
    format!("{}\u{2026}", prefix.trim_end())
}

/// Checks single-segment path safety matching `cxqn.O`.
#[must_use]
pub fn is_safe_single_segment(segment: &str) -> bool {
    let trimmed = segment.trim();
    !trimmed.is_empty()
        && trimmed != "."
        && trimmed != ".."
        && !trimmed.contains('/')
        && !trimmed.contains('\\')
}

/// Checks 64-char SHA-256 hex digest matching `cxqn.b`.
#[must_use]
pub fn is_sha256_hex(value: &str) -> bool {
    let trimmed = value.trim();
    trimmed.len() == 64 && trimmed.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Returns `true` when `path` is a Windows drive or UNC path (`EAjC.N`).
#[must_use]
pub fn is_windows_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    (bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/'))
        || path.starts_with("\\\\")
        || path.starts_with("//")
}

/// Extracts workspace folder display label matching `O0y2.t`.
#[must_use]
pub fn workspace_label(root: &str, labels: &BTreeMap<String, String>) -> String {
    if let Some(custom) = labels.get(root).map(|s| s.trim()).filter(|s| !s.is_empty()) {
        return custom.to_owned();
    }
    root.split(['/', '\\'])
        .rfind(|s| !s.is_empty())
        .unwrap_or(root)
        .to_owned()
}
