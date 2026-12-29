//! Extended extracted schema helpers for Claw Code Settings:
//! - Custom `[permissions.<id>]` profiles (files, network, credentials, workspace_roots)
//! - Core `features.*` flags catalog (32 extracted flags synced to `~/.claw/settings.json`)
//! - Rich `[mcp_servers.*]` CRUD (command/args/url, timeouts, bearer env var, tools, required)
//! - `[marketplaces.*]` config, local manifest discovery (`marketplace.json`), and safe background Git sync
//! - `config.toml` live renderer from current `CodexSettingsPrefs` + extended config
//! - Diagnostic bundle exporter (`~/Downloads/claw-diagnostics.json`)
//!
//! Zero `unsafe`, zero `.unwrap()`/`.expect()`, never touches `~/.codex/` or exposes secrets.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::codex_settings_data::{load_json_object, save_json_object};
use crate::local_data::home_dir;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PermissionProfile {
    pub id: String,
    pub files_access: String, // "read" | "write" | "none"
    pub workspace_roots: Vec<String>,
    pub network_access: String, // "allow" | "deny"
    pub network_domains: Vec<String>,
    pub unix_sockets: Vec<String>,
    pub allow_local_binding: bool,
    pub mitm: bool,
    pub credentials_policy: String, // "deny" | "ask" | "allow"
}

impl Default for PermissionProfile {
    fn default() -> Self {
        Self {
            id: "workspace-default".to_owned(),
            files_access: "write".to_owned(),
            workspace_roots: Vec::new(),
            network_access: "deny".to_owned(),
            network_domains: Vec::new(),
            unix_sockets: Vec::new(),
            allow_local_binding: false,
            mitm: false,
            credentials_policy: "ask".to_owned(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MarketplaceConfig {
    pub name: String,
    pub source: String, // owner/repo[@ref], https://..., ssh://..., or local path
    pub git_ref: String,
    pub sparse: String,
    pub enabled: bool,
}

impl Default for MarketplaceConfig {
    fn default() -> Self {
        Self {
            name: String::new(),
            source: String::new(),
            git_ref: String::new(),
            sparse: String::new(),
            enabled: true,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct DiscoveredMarketplacePlugin {
    pub marketplace: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ExtendedMcpServer {
    pub source: String,
    pub file_path: String,
    pub name: String,
    pub command: String,
    pub args: String,
    pub url: String,
    pub bearer_token_env_var: String,
    pub oauth_resource: String,
    pub startup_timeout_sec: u32,
    pub tool_timeout_sec: u32,
    pub enabled: bool,
    pub required: bool,
    pub enabled_tools: String,
    pub disabled_tools: String,
}

impl Default for ExtendedMcpServer {
    fn default() -> Self {
        Self {
            source: "用户配置".to_owned(),
            file_path: String::new(),
            name: String::new(),
            command: String::new(),
            args: String::new(),
            url: String::new(),
            bearer_token_env_var: String::new(),
            oauth_resource: String::new(),
            startup_timeout_sec: 30,
            tool_timeout_sec: 120,
            enabled: true,
            required: false,
            enabled_tools: String::new(),
            disabled_tools: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FeatureFlagDef {
    pub key: &'static str,
    pub category: &'static str,
    pub label: &'static str,
    pub desc: &'static str,
    pub default_on: bool,
}

/// Core feature flags extracted from `codex features list`.
pub const FEATURE_FLAGS: &[FeatureFlagDef] = &[
    // 智能体
    FeatureFlagDef {
        key: "multi_agent",
        category: "智能体",
        label: "multi_agent",
        desc: "启用多智能体协同调度能力",
        default_on: false,
    },
    FeatureFlagDef {
        key: "multi_agent_v2",
        category: "智能体",
        label: "multi_agent_v2",
        desc: "启用第二代多智能体编排协议",
        default_on: false,
    },
    FeatureFlagDef {
        key: "auto_review",
        category: "智能体",
        label: "auto_review",
        desc: "启用自动审批与风险审查策略",
        default_on: false,
    },
    FeatureFlagDef {
        key: "guardian_v2",
        category: "智能体",
        label: "guardian_v2",
        desc: "启用 Guardian v2 安全子智能体",
        default_on: false,
    },
    FeatureFlagDef {
        key: "guardian_v3",
        category: "智能体",
        label: "guardian_v3",
        desc: "启用 Guardian v3 安全策略引擎",
        default_on: false,
    },
    FeatureFlagDef {
        key: "goals",
        category: "智能体",
        label: "goals",
        desc: "启用长周期目标追踪与子目标拆解",
        default_on: false,
    },
    FeatureFlagDef {
        key: "memories",
        category: "智能体",
        label: "memories",
        desc: "允许跨会话记忆提取与召回",
        default_on: false,
    },
    FeatureFlagDef {
        key: "sleep_tool",
        category: "智能体",
        label: "sleep_tool",
        desc: "开放异步等待/休眠工具",
        default_on: false,
    },
    FeatureFlagDef {
        key: "current_time_reminder",
        category: "智能体",
        label: "current_time_reminder",
        desc: "在系统上下文注入当前时间戳提醒",
        default_on: true,
    },
    // 集成
    FeatureFlagDef {
        key: "apps",
        category: "集成",
        label: "apps",
        desc: "启用本地与远端应用连接器",
        default_on: true,
    },
    FeatureFlagDef {
        key: "plugins",
        category: "集成",
        label: "plugins",
        desc: "启用插件加载与目录管理",
        default_on: true,
    },
    FeatureFlagDef {
        key: "plugin_sharing",
        category: "集成",
        label: "plugin_sharing",
        desc: "启用插件共享导出与签名校验",
        default_on: false,
    },
    FeatureFlagDef {
        key: "hooks",
        category: "集成",
        label: "hooks",
        desc: "启用 Pre/Post/Session 生命周期钩子",
        default_on: true,
    },
    FeatureFlagDef {
        key: "browser_use",
        category: "集成",
        label: "browser_use",
        desc: "启用浏览器自动化工具集",
        default_on: false,
    },
    FeatureFlagDef {
        key: "in_app_browser",
        category: "集成",
        label: "in_app_browser",
        desc: "启用内嵌浏览器面板",
        default_on: false,
    },
    FeatureFlagDef {
        key: "computer_use",
        category: "集成",
        label: "computer_use",
        desc: "启用 macOS Control 桌面自动化插件",
        default_on: true,
    },
    FeatureFlagDef {
        key: "in_app_voice",
        category: "集成",
        label: "in_app_voice",
        desc: "启用应用内语音通话界面",
        default_on: false,
    },
    FeatureFlagDef {
        key: "in_app_dictation",
        category: "集成",
        label: "in_app_dictation",
        desc: "启用应用内听写输入",
        default_on: false,
    },
    FeatureFlagDef {
        key: "web_search",
        category: "集成",
        label: "web_search",
        desc: "启用网页搜索工具接口",
        default_on: false,
    },
    FeatureFlagDef {
        key: "pets",
        category: "集成",
        label: "pets",
        desc: "启用迷你界面与桌面智能伙伴",
        default_on: true,
    },
    FeatureFlagDef {
        key: "code_mode",
        category: "集成",
        label: "code_mode",
        desc: "启用代码模式结构化工作流",
        default_on: true,
    },
    FeatureFlagDef {
        key: "code_mode_host",
        category: "集成",
        label: "code_mode_host",
        desc: "启用 Code Mode 宿主进程桥接",
        default_on: false,
    },
    // 性能与网络
    FeatureFlagDef {
        key: "fast_mode",
        category: "性能",
        label: "fast_mode",
        desc: "允许切换到快速响应服务档位",
        default_on: false,
    },
    FeatureFlagDef {
        key: "ultrafast_mode",
        category: "性能",
        label: "ultrafast_mode",
        desc: "允许切换到超快响应服务档位",
        default_on: false,
    },
    FeatureFlagDef {
        key: "async_compaction",
        category: "性能",
        label: "async_compaction",
        desc: "后台异步压缩长对话上下文",
        default_on: true,
    },
    FeatureFlagDef {
        key: "token_budget",
        category: "性能",
        label: "token_budget",
        desc: "启用单轮与会话 Token 预算控制",
        default_on: false,
    },
    FeatureFlagDef {
        key: "rollout_budget",
        category: "性能",
        label: "rollout_budget",
        desc: "启用执行步数与工具调用预算限制",
        default_on: false,
    },
    FeatureFlagDef {
        key: "network_proxy",
        category: "性能",
        label: "network_proxy",
        desc: "通过受控本地网络代理转发请求",
        default_on: false,
    },
    FeatureFlagDef {
        key: "respect_system_proxy",
        category: "性能",
        label: "respect_system_proxy",
        desc: "遵循 macOS 系统 HTTP/HTTPS/SOCKS 代理",
        default_on: true,
    },
    // 遥测与调试
    FeatureFlagDef {
        key: "rollout_trace",
        category: "遥测",
        label: "rollout_trace",
        desc: "记录工具调用与会话回放追踪日志",
        default_on: false,
    },
    FeatureFlagDef {
        key: "otel",
        category: "遥测",
        label: "otel",
        desc: "启用 OpenTelemetry 指标与链路导出",
        default_on: false,
    },
    FeatureFlagDef {
        key: "statsig_gates",
        category: "遥测",
        label: "statsig_gates",
        desc: "启用特性灰度门控接口（默认本地关闭）",
        default_on: false,
    },
];

pub const FEATURE_CATEGORIES: &[&str] = &["全部", "已开启", "智能体", "集成", "性能", "遥测"];

/// Extra `config.toml` / `settings.json` fields synced cleanly in `Config`, `Permissions`, `Accessibility`, `Debug`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ExtendedConfigPrefs {
    // Agent / Permissions
    pub approvals_reviewer: String, // user | auto_review | guardian_subagent
    pub sandbox_mode: String,       // read-only | workspace-write | danger-full-access
    pub allow_network_access: bool,
    pub writable_roots: Vec<String>,
    pub default_permissions: String,
    pub permission_profiles: Vec<PermissionProfile>,

    // Model / Context / Reasoning
    pub review_model: String,
    pub model_context_window: u32,
    pub auto_compact_limit: u32,
    pub auto_compact_scope: String,
    pub post_turn_compact_pct: u32,
    pub plan_mode_reasoning_effort: String,
    pub service_tier: String,
    pub personality: String,
    pub hide_agent_reasoning: bool,
    pub show_raw_agent_reasoning: bool,
    pub model_catalog_json: String,

    // Instructions / Limits / Shell
    pub project_doc_max_bytes: u32,
    pub project_doc_fallbacks: String,
    pub tool_output_token_limit: u32,
    pub background_terminal_max_timeout: u32,
    pub thread_unload_delay_secs: u32,
    pub allow_login_shell: bool,
    pub shell_env_policy: String,
    pub include_permissions_inst: bool,
    pub include_apps_inst: bool,
    pub include_collab_inst: bool,
    pub include_env_context: bool,
    pub include_env_time: bool,
    pub compact_prompt: String,
    pub allow_symlinked_home: bool,
    pub check_update_on_startup: bool,
    pub suppress_unstable_warning: bool,
    pub ghost_snapshot: bool,
    pub sqlite_home: String,
    pub log_dir: String,
    pub file_opener: String,

    // Accessibility
    pub a11y_focus_ring: bool,
    pub a11y_screen_reader_hints: bool,
    pub a11y_monospace_diff: bool,

    // Telemetry / Debug ([analytics], [feedback], [otel.*])
    pub analytics_enabled: bool,
    pub feedback_enabled: bool,
    pub otel_endpoint: String,
    pub otel_exporter: String,
    pub rollout_trace_enabled: bool,

    // Feature flags map (synced to `~/.claw/settings.json` -> `features`)
    pub features: BTreeMap<String, bool>,

    // User-configured plugin marketplaces (never mutates `~/.codex/`)
    pub marketplaces: Vec<MarketplaceConfig>,
}

impl Default for ExtendedConfigPrefs {
    fn default() -> Self {
        let mut features = BTreeMap::new();
        for f in FEATURE_FLAGS {
            features.insert(f.key.to_owned(), f.default_on);
        }
        Self {
            approvals_reviewer: "user".to_owned(),
            sandbox_mode: "workspace-write".to_owned(),
            allow_network_access: false,
            writable_roots: Vec::new(),
            default_permissions: "workspace-default".to_owned(),
            permission_profiles: vec![PermissionProfile::default()],

            review_model: String::new(),
            model_context_window: 200_000,
            auto_compact_limit: 160_000,
            auto_compact_scope: "turn".to_owned(),
            post_turn_compact_pct: 80,
            plan_mode_reasoning_effort: "high".to_owned(),
            service_tier: "standard".to_owned(),
            personality: "pragmatic".to_owned(),
            hide_agent_reasoning: false,
            show_raw_agent_reasoning: false,
            model_catalog_json: String::new(),

            project_doc_max_bytes: 65_536,
            project_doc_fallbacks: "CLAW.md, CLAUDE.md, AGENTS.md".to_owned(),
            tool_output_token_limit: 32_768,
            background_terminal_max_timeout: 600,
            thread_unload_delay_secs: 900,
            allow_login_shell: true,
            shell_env_policy: "inherit".to_owned(),
            include_permissions_inst: true,
            include_apps_inst: true,
            include_collab_inst: true,
            include_env_context: true,
            include_env_time: true,
            compact_prompt: String::new(),
            allow_symlinked_home: false,
            check_update_on_startup: true,
            suppress_unstable_warning: false,
            ghost_snapshot: true,
            sqlite_home: String::new(),
            log_dir: home_dir().join(".claw/logs").display().to_string(),
            file_opener: "finder".to_owned(),

            a11y_focus_ring: true,
            a11y_screen_reader_hints: false,
            a11y_monospace_diff: true,

            analytics_enabled: false,
            feedback_enabled: false,
            otel_endpoint: String::new(),
            otel_exporter: "none".to_owned(),
            rollout_trace_enabled: false,

            features,
            marketplaces: Vec::new(),
        }
    }
}

pub fn sync_features_to_settings(features: &BTreeMap<String, bool>) -> Result<(), String> {
    let path = home_dir().join(".claw/settings.json");
    let mut obj = load_json_object(&path);
    let mut fmap = serde_json::Map::new();
    for (k, v) in features {
        fmap.insert(k.clone(), Value::Bool(*v));
    }
    obj.insert("features".to_owned(), Value::Object(fmap));
    save_json_object(&path, &obj)
}

pub fn sync_permissions_to_settings(
    default_profile: &str,
    profiles: &[PermissionProfile],
) -> Result<(), String> {
    let path = home_dir().join(".claw/settings.json");
    let mut obj = load_json_object(&path);
    obj.insert(
        "default_permissions".to_owned(),
        Value::String(default_profile.to_owned()),
    );
    let mut pmap = serde_json::Map::new();
    for p in profiles {
        pmap.insert(
            p.id.clone(),
            serde_json::json!({
                "files": p.files_access,
                "workspace_roots": p.workspace_roots,
                "network": {
                    "access": p.network_access,
                    "domains": p.network_domains,
                    "unix_sockets": p.unix_sockets,
                    "allow_local_binding": p.allow_local_binding,
                    "mitm": p.mitm,
                },
                "credentials": p.credentials_policy,
            }),
        );
    }
    obj.insert("permissions".to_owned(), Value::Object(pmap));
    save_json_object(&path, &obj)
}

pub fn sync_marketplaces_to_settings(markets: &[MarketplaceConfig]) -> Result<(), String> {
    let path = home_dir().join(".claw/settings.json");
    let mut obj = load_json_object(&path);
    let mut mmap = serde_json::Map::new();
    for m in markets {
        if m.name.trim().is_empty() {
            continue;
        }
        mmap.insert(
            m.name.clone(),
            serde_json::json!({
                "source": m.source,
                "ref": m.git_ref,
                "sparse": m.sparse,
                "enabled": m.enabled,
            }),
        );
    }
    obj.insert("marketplaces".to_owned(), Value::Object(mmap));
    save_json_object(&path, &obj)
}

fn read_ext_mcp_from_file(source: &str, path: &Path, out: &mut Vec<ExtendedMcpServer>) {
    let obj = load_json_object(path);
    let Some(servers) = obj.get("mcpServers").and_then(Value::as_object) else {
        return;
    };
    for (name, val) in servers {
        let args = val
            .get("args")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        let join_csv = |key: &str| {
            val.get(key)
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default()
        };
        out.push(ExtendedMcpServer {
            source: source.to_owned(),
            file_path: path.display().to_string(),
            name: name.clone(),
            command: val
                .get("command")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            args,
            url: val
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            bearer_token_env_var: val
                .get("bearer_token_env_var")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            oauth_resource: val
                .get("oauth_resource")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            startup_timeout_sec: val
                .get("startup_timeout_sec")
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(30),
            tool_timeout_sec: val
                .get("tool_timeout_sec")
                .or_else(|| val.get("timeoutSeconds"))
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(120),
            enabled: val.get("enabled").and_then(Value::as_bool).unwrap_or(true),
            required: val
                .get("required")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            enabled_tools: join_csv("enabled_tools"),
            disabled_tools: join_csv("disabled_tools"),
        });
    }
}

#[must_use]
pub fn scan_extended_mcp_servers(cwd: &str) -> Vec<ExtendedMcpServer> {
    let mut out = Vec::new();
    let user_cfg = home_dir().join(".claw/settings.json");
    read_ext_mcp_from_file("用户配置", &user_cfg, &mut out);
    if !cwd.is_empty() {
        let proj_cfg = Path::new(cwd).join(".claw/settings.json");
        if proj_cfg != user_cfg {
            read_ext_mcp_from_file("项目配置", &proj_cfg, &mut out);
        }
    }
    out
}

pub fn upsert_extended_mcp_server(srv: &ExtendedMcpServer) -> Result<(), String> {
    let name = srv.name.trim();
    if name.is_empty() {
        return Err("MCP 名称不能为空".to_owned());
    }
    let path = if srv.file_path.trim().is_empty() {
        home_dir().join(".claw/settings.json")
    } else {
        PathBuf::from(srv.file_path.trim())
    };
    let mut obj = load_json_object(&path);
    let servers = obj
        .entry("mcpServers".to_owned())
        .or_insert_with(|| Value::Object(serde_json::Map::new()));
    let Some(smap) = servers.as_object_mut() else {
        return Err("settings.json 的 mcpServers 字段不是对象".to_owned());
    };
    let split_csv = |s: &str| -> Vec<String> {
        s.split(',')
            .map(|x| x.trim().to_owned())
            .filter(|x| !x.is_empty())
            .collect()
    };
    let mut entry = serde_json::Map::new();
    if !srv.url.trim().is_empty() {
        entry.insert("url".to_owned(), Value::String(srv.url.trim().to_owned()));
    } else {
        let cmd = srv.command.trim();
        if cmd.is_empty() {
            return Err("需填写 Command 或 URL".to_owned());
        }
        entry.insert("command".to_owned(), Value::String(cmd.to_owned()));
        let args: Vec<&str> = srv.args.split_whitespace().collect();
        entry.insert("args".to_owned(), serde_json::json!(args));
    }
    if !srv.bearer_token_env_var.trim().is_empty() {
        entry.insert(
            "bearer_token_env_var".to_owned(),
            Value::String(srv.bearer_token_env_var.trim().to_owned()),
        );
    }
    if !srv.oauth_resource.trim().is_empty() {
        entry.insert(
            "oauth_resource".to_owned(),
            Value::String(srv.oauth_resource.trim().to_owned()),
        );
    }
    entry.insert(
        "startup_timeout_sec".to_owned(),
        Value::from(srv.startup_timeout_sec),
    );
    entry.insert(
        "tool_timeout_sec".to_owned(),
        Value::from(srv.tool_timeout_sec),
    );
    entry.insert("enabled".to_owned(), Value::Bool(srv.enabled));
    entry.insert("required".to_owned(), Value::Bool(srv.required));
    let et = split_csv(&srv.enabled_tools);
    if !et.is_empty() {
        entry.insert("enabled_tools".to_owned(), serde_json::json!(et));
    }
    let dt = split_csv(&srv.disabled_tools);
    if !dt.is_empty() {
        entry.insert("disabled_tools".to_owned(), serde_json::json!(dt));
    }
    smap.insert(name.to_owned(), Value::Object(entry));
    save_json_object(&path, &obj)
}

fn scan_marketplace_dir(
    market_name: &str,
    root: &Path,
    out: &mut Vec<DiscoveredMarketplacePlugin>,
) {
    let manifest = root.join(".agents/plugins/marketplace.json");
    if manifest.is_file()
        && let Ok(bytes) = fs::read(&manifest)
        && let Ok(val) = serde_json::from_slice::<Value>(&bytes)
        && let Some(arr) = val.get("plugins").and_then(Value::as_array)
    {
        for p in arr {
            let name = p
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            if name.is_empty() {
                continue;
            }
            out.push(DiscoveredMarketplacePlugin {
                marketplace: market_name.to_owned(),
                name,
                description: p
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                version: p
                    .get("version")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                path: root.display().to_string(),
            });
        }
        return;
    }
    // Fallback: inspect direct subdirectories for `plugin.json`
    let Ok(rd) = fs::read_dir(root) else {
        return;
    };
    for ent in rd.flatten() {
        let p = ent.path();
        if !p.is_dir() {
            continue;
        }
        let pj = p.join("plugin.json");
        if pj.is_file()
            && let Ok(bytes) = fs::read(&pj)
            && let Ok(val) = serde_json::from_slice::<Value>(&bytes)
        {
            let name = val
                .get("displayName")
                .or_else(|| val.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            if !name.is_empty() {
                out.push(DiscoveredMarketplacePlugin {
                    marketplace: market_name.to_owned(),
                    name,
                    description: val
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                    version: val
                        .get("version")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                    path: p.display().to_string(),
                });
            }
        }
    }
}

/// Scans only Claw Code's own `~/.claw/marketplaces/` plus user-configured local market paths.
#[must_use]
pub fn scan_local_marketplace_plugins(
    markets: &[MarketplaceConfig],
) -> Vec<DiscoveredMarketplacePlugin> {
    let mut out = Vec::new();
    let base = home_dir().join(".claw/marketplaces");
    if let Ok(rd) = fs::read_dir(&base) {
        for ent in rd.flatten() {
            let p = ent.path();
            if p.is_dir() {
                let mname = ent.file_name().to_string_lossy().into_owned();
                scan_marketplace_dir(&mname, &p, &mut out);
            }
        }
    }
    for m in markets {
        if !m.enabled {
            continue;
        }
        let cand = Path::new(m.source.trim());
        if cand.is_dir() {
            scan_marketplace_dir(&m.name, cand, &mut out);
        }
    }
    out
}

/// Syncs a user-configured marketplace into `~/.claw/marketplaces/<name>` using Git (`--depth 1`).
pub fn sync_marketplace_repo(m: &MarketplaceConfig) -> Result<String, String> {
    let name = m.name.trim();
    let src = m.source.trim();
    if name.is_empty() || src.is_empty() {
        return Err("市场名称与来源不能为空".to_owned());
    }
    if Path::new(src).is_dir() {
        return Ok(format!("本地目录就绪：{src}"));
    }
    let url = if src.starts_with("http://")
        || src.starts_with("https://")
        || src.starts_with("git@")
        || src.starts_with("ssh://")
    {
        src.to_owned()
    } else if src.contains('/') && !src.contains(' ') {
        let bare = src.split('@').next().unwrap_or(src);
        format!("https://github.com/{bare}.git")
    } else {
        return Err("不支持的市场来源格式（需 owner/repo、Git URL 或本地目录）".to_owned());
    };
    let root = home_dir().join(".claw/marketplaces");
    fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let dest = root.join(name.replace(['/', '\\', ' '], "-"));
    let out = if dest.join(".git").is_dir() {
        Command::new("git")
            .args(["pull", "--ff-only"])
            .current_dir(&dest)
            .output()
            .map_err(|e| e.to_string())?
    } else {
        let mut cmd = Command::new("git");
        cmd.args(["clone", "--depth", "1"]);
        if !m.git_ref.trim().is_empty() {
            cmd.args(["--branch", m.git_ref.trim()]);
        }
        cmd.arg(&url).arg(&dest);
        cmd.output().map_err(|e| e.to_string())?
    };
    if out.status.success() {
        Ok(format!("已同步 {}", dest.display()))
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
    }
}

/// Generates a clean TOML representation equivalent to extracted Codex `config.toml` keys.
#[must_use]
pub fn render_config_toml(
    ext: &ExtendedConfigPrefs,
    approval_policy: &str,
    web_search: &str,
    reasoning_summary: &str,
    verbosity: &str,
) -> String {
    let mut s = String::new();
    s.push_str("# Claw Code 等效 config.toml（由当前 GUI 配置实时生成）\n");
    s.push_str(&format!("approval_policy = \"{approval_policy}\"\n"));
    s.push_str(&format!(
        "approvals_reviewer = \"{}\"\n",
        ext.approvals_reviewer
    ));
    s.push_str(&format!("sandbox_mode = \"{}\"\n", ext.sandbox_mode));
    s.push_str(&format!(
        "default_permissions = \"{}\"\n",
        ext.default_permissions
    ));
    s.push_str(&format!("web_search = \"{web_search}\"\n"));
    if !ext.review_model.trim().is_empty() {
        s.push_str(&format!("review_model = \"{}\"\n", ext.review_model.trim()));
    }
    s.push_str(&format!(
        "model_context_window = {}\n",
        ext.model_context_window
    ));
    s.push_str(&format!(
        "model_auto_compact_token_limit = {}\n",
        ext.auto_compact_limit
    ));
    s.push_str(&format!(
        "model_auto_compact_token_limit_scope = \"{}\"\n",
        ext.auto_compact_scope
    ));
    s.push_str(&format!(
        "model_post_turn_compact_threshold_percent = {}\n",
        ext.post_turn_compact_pct
    ));
    s.push_str(&format!(
        "plan_mode_reasoning_effort = \"{}\"\n",
        ext.plan_mode_reasoning_effort
    ));
    s.push_str(&format!(
        "model_reasoning_summary = \"{reasoning_summary}\"\n"
    ));
    s.push_str(&format!("model_verbosity = \"{verbosity}\"\n"));
    s.push_str(&format!("service_tier = \"{}\"\n", ext.service_tier));
    s.push_str(&format!("personality = \"{}\"\n", ext.personality));
    s.push_str(&format!(
        "hide_agent_reasoning = {}\n",
        ext.hide_agent_reasoning
    ));
    s.push_str(&format!(
        "show_raw_agent_reasoning = {}\n",
        ext.show_raw_agent_reasoning
    ));
    s.push_str(&format!(
        "project_doc_max_bytes = {}\n",
        ext.project_doc_max_bytes
    ));
    s.push_str(&format!(
        "tool_output_token_limit = {}\n",
        ext.tool_output_token_limit
    ));
    s.push_str(&format!(
        "background_terminal_max_timeout = {}\n",
        ext.background_terminal_max_timeout
    ));
    s.push_str(&format!(
        "thread_unload_delay_secs = {}\n",
        ext.thread_unload_delay_secs
    ));
    s.push_str(&format!("allow_login_shell = {}\n", ext.allow_login_shell));
    s.push_str(&format!(
        "check_for_update_on_startup = {}\n",
        ext.check_update_on_startup
    ));
    s.push_str(&format!(
        "suppress_unstable_features_warning = {}\n",
        ext.suppress_unstable_warning
    ));
    s.push_str(&format!("ghost_snapshot = {}\n", ext.ghost_snapshot));
    s.push_str(&format!("file_opener = \"{}\"\n", ext.file_opener));
    if !ext.log_dir.trim().is_empty() {
        s.push_str(&format!("log_dir = \"{}\"\n", ext.log_dir.trim()));
    }
    s.push_str("\n[sandbox_workspace_write]\n");
    s.push_str(&format!("network_access = {}\n", ext.allow_network_access));
    let roots_toml: Vec<String> = ext
        .writable_roots
        .iter()
        .map(|r| format!("\"{r}\""))
        .collect();
    s.push_str(&format!("writable_roots = [{}]\n", roots_toml.join(", ")));

    s.push_str("\n[shell_environment_policy]\n");
    s.push_str(&format!("inherit = \"{}\"\n", ext.shell_env_policy));

    s.push_str("\n[analytics]\n");
    s.push_str(&format!("enabled = {}\n", ext.analytics_enabled));
    s.push_str("\n[feedback]\n");
    s.push_str(&format!("enabled = {}\n", ext.feedback_enabled));
    s.push_str("\n[otel]\n");
    s.push_str(&format!("exporter = \"{}\"\n", ext.otel_exporter));
    if !ext.otel_endpoint.trim().is_empty() {
        s.push_str(&format!("endpoint = \"{}\"\n", ext.otel_endpoint.trim()));
    }
    s.push_str("\n[features]\n");
    for (k, v) in &ext.features {
        s.push_str(&format!("{k} = {v}\n"));
    }
    for m in &ext.marketplaces {
        if m.name.trim().is_empty() {
            continue;
        }
        s.push_str(&format!("\n[marketplaces.{}]\n", m.name.trim()));
        s.push_str(&format!("source = \"{}\"\n", m.source.trim()));
        if !m.git_ref.trim().is_empty() {
            s.push_str(&format!("ref = \"{}\"\n", m.git_ref.trim()));
        }
        if !m.sparse.trim().is_empty() {
            s.push_str(&format!("sparse = \"{}\"\n", m.sparse.trim()));
        }
        s.push_str(&format!("enabled = {}\n", m.enabled));
    }
    s
}

pub struct DiagnosticsInput<'a> {
    pub server_version: &'a str,
    pub cwd: &'a str,
    pub rss_mb: f64,
    pub plugins_count: usize,
    pub skills_count: usize,
    pub hooks_count: usize,
    pub mcps_count: usize,
    pub ext: &'a ExtendedConfigPrefs,
}

pub fn export_diagnostics_bundle(input: &DiagnosticsInput<'_>) -> Result<PathBuf, String> {
    let mut obj = serde_json::Map::new();
    obj.insert(
        "server_version".to_owned(),
        Value::String(input.server_version.to_owned()),
    );
    obj.insert("cwd".to_owned(), Value::String(input.cwd.to_owned()));
    obj.insert("rss_mb".to_owned(), serde_json::json!(input.rss_mb));
    obj.insert("plugins_count".to_owned(), Value::from(input.plugins_count));
    obj.insert("skills_count".to_owned(), Value::from(input.skills_count));
    obj.insert("hooks_count".to_owned(), Value::from(input.hooks_count));
    obj.insert(
        "mcp_servers_count".to_owned(),
        Value::from(input.mcps_count),
    );
    obj.insert(
        "features_enabled_count".to_owned(),
        Value::from(input.ext.features.values().filter(|v| **v).count()),
    );
    obj.insert(
        "analytics_enabled".to_owned(),
        Value::Bool(input.ext.analytics_enabled),
    );
    obj.insert(
        "otel_exporter".to_owned(),
        Value::String(input.ext.otel_exporter.clone()),
    );
    obj.insert(
        "sandbox_mode".to_owned(),
        Value::String(input.ext.sandbox_mode.clone()),
    );
    let out = home_dir().join("Downloads/claw-diagnostics.json");
    save_json_object(&out, &obj)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feature_catalog_covers_core_extracted_flags() {
        assert!(FEATURE_FLAGS.len() >= 30);
        let keys: Vec<&str> = FEATURE_FLAGS.iter().map(|f| f.key).collect();
        for req in [
            "apps",
            "browser_use",
            "computer_use",
            "plugins",
            "hooks",
            "memories",
            "goals",
            "pets",
            "fast_mode",
            "ultrafast_mode",
            "multi_agent_v2",
            "network_proxy",
            "respect_system_proxy",
        ] {
            assert!(keys.contains(&req), "missing extracted flag {req}");
        }
    }

    #[test]
    fn renders_valid_toml_config_sections() {
        let ext = ExtendedConfigPrefs::default();
        let toml = render_config_toml(&ext, "on-request", "live", "auto", "medium");
        assert!(toml.contains("approval_policy = \"on-request\""));
        assert!(toml.contains("approvals_reviewer = \"user\""));
        assert!(toml.contains("sandbox_mode = \"workspace-write\""));
        assert!(toml.contains("[sandbox_workspace_write]"));
        assert!(toml.contains("[features]"));
        assert!(toml.contains("computer_use = true"));
    }

    #[test]
    fn extended_config_round_trips_serde() {
        let mut ext = ExtendedConfigPrefs::default();
        ext.marketplaces.push(MarketplaceConfig {
            name: "demo".to_owned(),
            source: "owner/repo".to_owned(),
            git_ref: "main".to_owned(),
            sparse: String::new(),
            enabled: true,
        });
        let raw = serde_json::to_string(&ext).ok();
        let back: Option<ExtendedConfigPrefs> = raw.and_then(|s| serde_json::from_str(&s).ok());
        assert!(back.is_some());
        if let Some(b) = back {
            assert_eq!(b.marketplaces.len(), 1);
            assert_eq!(b.marketplaces[0].name, "demo");
        }
    }
}
