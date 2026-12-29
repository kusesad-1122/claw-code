//! Local Antigravity data readers, prefs/quota persistence, plugin/skill scanners,
//! git diff workbench, file tree preview, bounded terminal runner, and RSS memory probe.

#[cfg(test)]
use std::collections::VecDeque;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::acp_client::{DataStore, read_image_data_uri};

const APPLE_EPOCH_OFFSET_SECS: f64 = 978_307_200.0;
const MAX_PREVIEW_BYTES: u64 = 512 * 1024;
const MAX_CMD_OUTPUT_BYTES: usize = 256 * 1024;

#[must_use]
pub fn home_dir() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

/// Shared AgyLite preferences file (`~/.gemini/antigravity-cli/agy-lite.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppPrefs {
    pub mode: String,
    pub base_model: String,
    pub thought_level: String,
    #[serde(default)]
    pub session_models: BTreeMap<String, String>,
    #[serde(default)]
    pub session_efforts: BTreeMap<String, String>,
    #[serde(default)]
    pub agent: String,
    pub store: DataStore,
    pub sandbox: bool,
    pub pinned_ids: Vec<String>,
    pub unpinned_ids: Vec<String>,
    pub archived_ids: Vec<String>,
    pub unarchived_ids: Vec<String>,
    pub deleted_ids: Vec<String>,
    pub font_size: f64,
    pub enable_animations: bool,
    pub pinned_expanded: bool,
    pub recent_expanded: bool,
    pub show_archived: bool,
    pub theme: String,
    #[serde(default = "default_theme_variant")]
    pub theme_variant: String,
    pub accent: String,
}

fn default_theme_variant() -> String {
    "light".to_owned()
}

impl Default for AppPrefs {
    fn default() -> Self {
        Self {
            mode: "unrestricted".to_owned(),
            base_model: String::new(),
            thought_level: String::new(),
            session_models: BTreeMap::new(),
            session_efforts: BTreeMap::new(),
            agent: String::new(),
            store: DataStore::Desktop,
            sandbox: false,
            pinned_ids: Vec::new(),
            unpinned_ids: Vec::new(),
            archived_ids: Vec::new(),
            unarchived_ids: Vec::new(),
            deleted_ids: Vec::new(),
            font_size: 13.5,
            enable_animations: true,
            pinned_expanded: true,
            recent_expanded: false,
            show_archived: false,
            theme: "codex".to_owned(),
            theme_variant: "light".to_owned(),
            accent: "blue".to_owned(),
        }
    }
}

impl AppPrefs {
    #[must_use]
    pub fn prefs_path() -> PathBuf {
        home_dir().join(".claw/gui-prefs.json")
    }

    #[must_use]
    pub fn load() -> Self {
        fs::read(Self::prefs_path())
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::prefs_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        fs::write(&path, json).map_err(|e| e.to_string())
    }
}

/// Read-only metadata merged from Antigravity desktop storage, `.pbtxt`, and SQLite DB.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopMetadata {
    pub account_email: String,
    pub pinned_order: Vec<String>,
    pub pinned_set: BTreeSet<String>,
    pub archived_set: BTreeSet<String>,
    pub project_ids_by_session: BTreeMap<String, String>,
    pub agent_names_by_session: BTreeMap<String, String>,
    pub projects_order: Vec<String>,
}

fn claw_session_index_path() -> PathBuf {
    home_dir().join(".claw/gui-sessions.json")
}

/// Returns `(sessions_index_mtime, settings_mtime)` without reading file contents.
#[must_use]
pub fn cli_account_watch_stamp() -> (Option<SystemTime>, Option<SystemTime>) {
    let idx_mtime = fs::metadata(claw_session_index_path())
        .and_then(|m| m.modified())
        .ok();
    let cfg_mtime = fs::metadata(home_dir().join(".claw/settings.json"))
        .and_then(|m| m.modified())
        .ok();
    (idx_mtime, cfg_mtime)
}

/// Reports the active Claw Code provider source label without exposing any secret values.
#[must_use]
pub fn read_current_cli_account_email() -> Option<String> {
    let has_non_empty = |key: &str| {
        std::env::var(key)
            .ok()
            .is_some_and(|v| !v.trim().is_empty())
    };
    let label = if has_non_empty("ANTHROPIC_API_KEY") || has_non_empty("ANTHROPIC_AUTH_TOKEN") {
        "Anthropic"
    } else if has_non_empty("OLLAMA_HOST") {
        "Ollama"
    } else if has_non_empty("OPENAI_BASE_URL") || has_non_empty("OPENAI_API_KEY") {
        "OpenAI Compatible"
    } else if has_non_empty("XAI_API_KEY") {
        "xAI"
    } else if has_non_empty("DASHSCOPE_API_KEY") {
        "DashScope"
    } else {
        "Claw Code"
    };
    Some(label.to_owned())
}

/// Loads pinned/archived session metadata from `~/.claw/gui-sessions.json` read-only.
#[must_use]
pub fn load_desktop_metadata(_store: DataStore) -> DesktopMetadata {
    let mut meta = DesktopMetadata::default();
    if let Some(label) = read_current_cli_account_email() {
        meta.account_email = label;
    }
    if let Ok(bytes) = fs::read(claw_session_index_path())
        && let Ok(root) = serde_json::from_slice::<Value>(&bytes)
        && let Some(arr) = root.get("sessions").and_then(Value::as_array)
    {
        for item in arr {
            let Some(sid) = item.get("sessionId").and_then(Value::as_str) else {
                continue;
            };
            if let Some(cwd) = item.get("cwd").and_then(Value::as_str) {
                meta.project_ids_by_session
                    .insert(sid.to_owned(), cwd.to_owned());
            }
            meta.agent_names_by_session
                .insert(sid.to_owned(), String::new());
            if item.get("pinned").and_then(Value::as_bool).unwrap_or(false) {
                meta.pinned_set.insert(sid.to_owned());
                if !meta.pinned_order.iter().any(|x| x == sid) {
                    meta.pinned_order.push(sid.to_owned());
                }
            }
            if item
                .get("archived")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                meta.archived_set.insert(sid.to_owned());
            }
        }
    }
    meta
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaBucket {
    pub id: String,
    pub label: String,
    pub fraction: f64,
    pub reset_time: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaGroup {
    pub name: String,
    pub buckets: Vec<QuotaBucket>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaCache {
    pub updated_at_unix: f64,
    pub groups: Vec<QuotaGroup>,
}

fn quota_cache_path() -> PathBuf {
    home_dir().join(".claw/gui-quota-cache.json")
}

/// Reads quota cache written by either Swift `AgyLite` (Apple epoch) or `agy-lite-rs`.
#[must_use]
pub fn load_quota_cache() -> Option<QuotaCache> {
    let bytes = fs::read(quota_cache_path()).ok()?;
    let val: Value = serde_json::from_slice(&bytes).ok()?;
    let raw_ts = val
        .get("updatedAtUnix")
        .or_else(|| val.get("updatedAt"))
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let updated_at_unix = if val.get("updatedAtUnix").is_some() {
        raw_ts
    } else if raw_ts > 0.0 && raw_ts < 1_500_000_000.0 {
        // Swift JSONEncoder encodes Date relative to 2001-01-01T00:00:00Z.
        raw_ts + APPLE_EPOCH_OFFSET_SECS
    } else {
        raw_ts
    };
    let groups = serde_json::from_value(val.get("groups")?.clone()).ok()?;
    Some(QuotaCache {
        updated_at_unix,
        groups,
    })
}

#[expect(dead_code, reason = "retained for shared quota cache schema")]
pub fn save_quota_cache(groups: &[QuotaGroup]) -> QuotaCache {
    let unix_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64());
    let cache = QuotaCache {
        updated_at_unix: unix_secs,
        groups: groups.to_vec(),
    };
    let path = quota_cache_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let payload = serde_json::json!({
        "updatedAt": (unix_secs - APPLE_EPOCH_OFFSET_SECS).max(0.0),
        "updatedAtUnix": unix_secs,
        "groups": groups,
    });
    if let Ok(bytes) = serde_json::to_vec(&payload) {
        let _ = fs::write(path, bytes);
    }
    cache
}

/// Claw Code bills via API usage rather than Antigravity subscription buckets.
pub fn fetch_quota(_agy_bin: &Path) -> Result<QuotaCache, String> {
    Err("Claw Code 按 API 用量计费，请在对话中使用 /cost 查看费用".to_owned())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginItem {
    pub name: String,
    pub display_name: String,
    pub description: String,
    pub enabled: bool,
    pub version: String,
    pub source: String,
    pub path: String,
    pub logo_path: Option<String>,
    pub logo_url: Option<String>,
    pub suggested_prompts: Vec<String>,
    pub homepage: String,
    pub skills: Vec<String>,
    pub rules: Vec<String>,
    pub mcp_servers: Vec<String>,
    pub hooks: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketplacePlugin {
    pub name: String,
    pub marketplace: String,
    pub marketplace_label: String,
    pub display_name: String,
    pub description: String,
    pub version: String,
    pub logo_url: Option<String>,
    pub suggested_prompts: Vec<String>,
    pub author: String,
    pub install_spec: String,
}

#[must_use]
pub fn fetch_plugins(claw_bin: &Path) -> Vec<PluginItem> {
    let Ok(out) = run_cli_with_timeout(
        claw_bin,
        &["plugins", "--output-format", "json"],
        Duration::from_secs(12),
    ) else {
        return Vec::new();
    };
    let Ok(root) = serde_json::from_str::<Value>(&out.stdout) else {
        return Vec::new();
    };
    let Some(arr) = root.get("plugins").and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|obj| {
            let name = obj
                .get("name")
                .or_else(|| obj.get("id"))
                .and_then(Value::as_str)?
                .to_owned();
            Some(PluginItem {
                display_name: name.clone(),
                name,
                description: obj
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                enabled: obj.get("enabled").and_then(Value::as_bool).unwrap_or(true),
                version: obj
                    .get("version")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                source: obj
                    .get("source")
                    .and_then(Value::as_str)
                    .unwrap_or("claw")
                    .to_owned(),
                path: obj
                    .get("path")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                logo_path: None,
                logo_url: None,
                suggested_prompts: Vec::new(),
                homepage: String::new(),
                skills: string_list(obj.get("skills")),
                rules: string_list(obj.get("rules")),
                mcp_servers: string_list(obj.get("mcpServers")),
                hooks: string_list(obj.get("hooks")),
            })
        })
        .collect()
}

#[must_use]
pub fn load_marketplace_plugins() -> Vec<MarketplacePlugin> {
    Vec::new()
}

pub fn set_plugin_enabled(claw_bin: &Path, name: &str, enabled: bool) -> Result<(), String> {
    let sub = if enabled { "enable" } else { "disable" };
    let out = run_cli_with_timeout(claw_bin, &["plugins", sub, name], Duration::from_secs(20))?;
    if out.success {
        Ok(())
    } else {
        Err(if out.stderr.trim().is_empty() {
            "切换插件状态失败".to_owned()
        } else {
            out.stderr.trim().to_owned()
        })
    }
}

pub fn install_plugin(claw_bin: &Path, spec: &str) -> Result<(), String> {
    let out = run_cli_with_timeout(
        claw_bin,
        &["plugins", "install", spec],
        Duration::from_secs(60),
    )?;
    if out.success {
        Ok(())
    } else {
        let msg = if out.stderr.trim().is_empty() {
            out.stdout.trim()
        } else {
            out.stderr.trim()
        };
        Err(if msg.is_empty() {
            "安装失败".to_owned()
        } else {
            msg.to_owned()
        })
    }
}

pub fn uninstall_plugin(claw_bin: &Path, name: &str) -> Result<(), String> {
    let out = run_cli_with_timeout(
        claw_bin,
        &["plugins", "uninstall", name],
        Duration::from_secs(30),
    )?;
    if out.success {
        Ok(())
    } else {
        Err(if out.stderr.trim().is_empty() {
            "卸载失败".to_owned()
        } else {
            out.stderr.trim().to_owned()
        })
    }
}

pub fn delete_conversation(_claw_bin: &Path, session_id: &str) -> Result<(), String> {
    let index_path = claw_session_index_path();
    let Ok(bytes) = fs::read(&index_path) else {
        return Ok(());
    };
    let Ok(mut root) = serde_json::from_slice::<Value>(&bytes) else {
        return Ok(());
    };
    if let Some(arr) = root.get_mut("sessions").and_then(Value::as_array_mut) {
        let mut target_path = None;
        arr.retain(|item| {
            let matches = item.get("sessionId").and_then(Value::as_str) == Some(session_id);
            if matches {
                target_path = item
                    .get("path")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from);
            }
            !matches
        });
        if let Some(path) = target_path
            && path.is_file()
        {
            let _ = fs::remove_file(path);
        }
        let encoded = serde_json::to_vec_pretty(&root).map_err(|e| e.to_string())?;
        fs::write(&index_path, encoded).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigAssetItem {
    pub title: String,
    pub subtitle: String,
    pub source: String,
    pub kind: String,
    pub path: String,
    pub preview_text: String,
}

/// Fast (<2ms) map from skill names & MCP server prefixes to their owning plugin's official logo.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillIconInfo {
    pub source: String,
    pub logo_path: Option<String>,
    pub logo_url: Option<String>,
}

#[must_use]
pub fn load_skill_icon_map() -> (
    BTreeMap<String, SkillIconInfo>,
    BTreeMap<String, SkillIconInfo>,
) {
    (BTreeMap::new(), BTreeMap::new())
}

/// Loads real Claw Code skills via `claw skills --output-format json` plus local rules/settings.
#[must_use]
pub fn load_claw_skills_and_assets(claw_bin: &Path, cwd: &Path) -> Vec<ConfigAssetItem> {
    let mut items = Vec::new();
    let mut cmd_ok = false;
    if let Ok(out) = run_cli_with_timeout(
        claw_bin,
        &[
            "--cwd",
            &cwd.to_string_lossy(),
            "skills",
            "--output-format",
            "json",
        ],
        Duration::from_secs(12),
    ) && out.success
        && let Ok(root) = serde_json::from_slice::<Value>(out.stdout.as_bytes())
        && let Some(arr) = root.get("skills").and_then(Value::as_array)
    {
        cmd_ok = true;
        for sk in arr {
            let Some(name) = sk.get("name").and_then(Value::as_str) else {
                continue;
            };
            let active = sk.get("active").and_then(Value::as_bool).unwrap_or(true);
            let desc = sk
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("Claw Code 技能");
            let source = sk
                .get("source")
                .and_then(|s| s.get("label"))
                .and_then(Value::as_str)
                .unwrap_or("Claw");
            let path = sk
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let skill_md = Path::new(&path).join("SKILL.md");
            let preview_text = fs::read_to_string(&skill_md)
                .unwrap_or_else(|_| desc.to_owned())
                .chars()
                .take(4000)
                .collect();
            let kind = if active { "技能" } else { "已覆盖" };
            items.push(ConfigAssetItem {
                title: name.to_owned(),
                subtitle: desc.to_owned(),
                source: source.to_owned(),
                kind: kind.to_owned(),
                path: if skill_md.is_file() {
                    skill_md.to_string_lossy().into_owned()
                } else {
                    path
                },
                preview_text,
            });
        }
    }

    if !cmd_ok {
        items.extend(load_skills_and_assets());
    } else {
        for file in ["CLAUDE.md", "CLAW.md", "AGENTS.md"] {
            let path = cwd.join(file);
            if path.is_file() {
                let raw = fs::read_to_string(&path).unwrap_or_default();
                items.push(ConfigAssetItem {
                    title: file.to_owned(),
                    subtitle: "项目指令文件".to_owned(),
                    source: "当前项目".to_owned(),
                    kind: "规则".to_owned(),
                    path: path.to_string_lossy().into_owned(),
                    preview_text: raw.chars().take(4000).collect(),
                });
            }
        }
        for (base, source) in [
            (home_dir().join(".claw"), "全局"),
            (cwd.join(".claw"), "当前项目"),
        ] {
            let settings = base.join("settings.json");
            if settings.is_file() {
                let raw = fs::read_to_string(&settings).unwrap_or_default();
                items.push(ConfigAssetItem {
                    title: "settings.json".to_owned(),
                    subtitle: "Claw Code 配置文件".to_owned(),
                    source: source.to_owned(),
                    kind: "配置".to_owned(),
                    path: settings.to_string_lossy().into_owned(),
                    preview_text: raw.chars().take(4000).collect(),
                });
            }
        }
    }
    items
}

#[must_use]
pub fn load_skills_and_assets() -> Vec<ConfigAssetItem> {
    let mut items = Vec::new();
    let home = home_dir();
    let mut roots = vec![(home.join(".claw"), "全局")];
    if let Ok(cwd) = std::env::current_dir()
        && cwd != home
    {
        roots.push((cwd.join(".claw"), "当前项目"));
        for file in ["CLAUDE.md", "CLAW.md", "AGENTS.md"] {
            let path = cwd.join(file);
            if path.is_file() {
                let raw = fs::read_to_string(&path).unwrap_or_default();
                items.push(ConfigAssetItem {
                    title: file.to_owned(),
                    subtitle: "项目指令文件".to_owned(),
                    source: "当前项目".to_owned(),
                    kind: "规则".to_owned(),
                    path: path.to_string_lossy().into_owned(),
                    preview_text: raw.chars().take(4000).collect(),
                });
            }
        }
    }

    for (base, source) in roots {
        let skills_dir = base.join("skills");
        if let Ok(entries) = fs::read_dir(&skills_dir) {
            let mut dirs: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_dir()
                        && !p
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or(".")
                            .starts_with('.')
                })
                .collect();
            dirs.sort();
            for dir in dirs {
                items.push(parse_skill_dir(&dir, source));
            }
        }
        let rules_dir = base.join("rules");
        if let Ok(entries) = fs::read_dir(&rules_dir) {
            let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
            files.sort();
            for path in files {
                if path.is_file() {
                    let raw = fs::read_to_string(&path).unwrap_or_default();
                    let title = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("rule")
                        .to_owned();
                    items.push(ConfigAssetItem {
                        title,
                        subtitle: "Claw Code 规则文件".to_owned(),
                        source: source.to_owned(),
                        kind: "规则".to_owned(),
                        path: path.to_string_lossy().into_owned(),
                        preview_text: raw.chars().take(4000).collect(),
                    });
                }
            }
        }
        let settings = base.join("settings.json");
        if settings.is_file() {
            let raw = fs::read_to_string(&settings).unwrap_or_default();
            items.push(ConfigAssetItem {
                title: "settings.json".to_owned(),
                subtitle: "Claw Code 配置文件".to_owned(),
                source: source.to_owned(),
                kind: "配置".to_owned(),
                path: settings.to_string_lossy().into_owned(),
                preview_text: raw.chars().take(4000).collect(),
            });
        }
    }
    items
}

fn parse_skill_dir(dir: &Path, source: &str) -> ConfigAssetItem {
    let skill_md = dir.join("SKILL.md");
    let raw = fs::read_to_string(&skill_md).unwrap_or_default();
    let mut title = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("skill")
        .to_owned();
    let mut desc_lines = Vec::new();
    let mut collecting = false;
    for line in raw.lines().take(25) {
        let t = line.trim();
        if t == "---" {
            if collecting {
                break;
            }
            continue;
        }
        if let Some(rest) = t.strip_prefix("name:") {
            let v = rest.trim().trim_matches(['"', '\'']);
            if !v.is_empty() {
                title = v.to_owned();
            }
            collecting = false;
        } else if let Some(rest) = t.strip_prefix("description:") {
            let v = rest.trim().trim_matches(['"', '\'', '>', '|']);
            if !v.is_empty() {
                desc_lines.push(v.to_owned());
            }
            collecting = true;
        } else if collecting && !t.is_empty() && !t.contains(':') {
            desc_lines.push(t.to_owned());
        } else if collecting && t.contains(':') {
            break;
        }
    }
    let subtitle = if desc_lines.is_empty() {
        "自定义技能".to_owned()
    } else {
        desc_lines
            .join(" ")
            .replace('`', "")
            .trim_start_matches("- ")
            .trim()
            .to_owned()
    };
    ConfigAssetItem {
        title,
        subtitle,
        source: source.to_owned(),
        kind: "技能".to_owned(),
        path: skill_md.to_string_lossy().into_owned(),
        preview_text: raw.chars().take(4000).collect(),
    }
}

pub fn run_side_ask(
    claw_bin: &Path,
    model: &str,
    _effort: &str,
    quote: &str,
    question: &str,
) -> Result<String, String> {
    let quoted: String = quote
        .lines()
        .map(|l| format!("> {l}"))
        .collect::<Vec<_>>()
        .join("\n");
    let prompt = format!(
        "请围绕以下选中内容简洁回答我的侧边提问（默认简体中文）：\n\n{quoted}\n\n问题：{question}"
    );
    let mut args = vec!["--output-format", "text"];
    if !model.is_empty() {
        args.push("--model");
        args.push(model);
    }
    args.push("prompt");
    args.push(&prompt);
    let out = run_cli_with_timeout(claw_bin, &args, Duration::from_secs(90))?;
    if out.success {
        Ok(out.stdout.trim().to_owned())
    } else {
        Err(if out.stderr.trim().is_empty() {
            "侧边提问失败".to_owned()
        } else {
            out.stderr.trim().to_owned()
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirEntryItem {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
}

#[must_use]
pub fn list_workspace_dir(dir: &Path, show_hidden: bool) -> Vec<DirEntryItem> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !show_hidden && name.starts_with('.') {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        items.push(DirEntryItem {
            name,
            path: entry.path().to_string_lossy().into_owned(),
            is_dir: meta.is_dir(),
            size: meta.len(),
        });
    }
    items.sort_by(|a, b| match (a.is_dir, b.is_dir) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
    });
    items.truncate(400);
    items
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilePreview {
    pub path: String,
    pub name: String,
    pub kind: String,
    pub content: String,
    pub line_count: usize,
    pub truncated: bool,
    pub size: u64,
}

pub fn read_workspace_file(path: &Path) -> Result<FilePreview, String> {
    if !path.is_file() {
        return Err("文件不存在".to_owned());
    }
    let meta = fs::metadata(path).map_err(|e| e.to_string())?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file")
        .to_owned();
    if let Some(uri) = read_image_data_uri(path) {
        return Ok(FilePreview {
            path: path.to_string_lossy().into_owned(),
            name,
            kind: "image".to_owned(),
            content: uri,
            line_count: 0,
            truncated: false,
            size: meta.len(),
        });
    }
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let truncated = meta.len() > MAX_PREVIEW_BYTES;
    let take_len = meta.len().min(MAX_PREVIEW_BYTES);
    let mut buf = Vec::with_capacity(take_len as usize);
    file.take(take_len)
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&buf).into_owned();
    let line_count = text.lines().count();
    Ok(FilePreview {
        path: path.to_string_lossy().into_owned(),
        name,
        kind: "text".to_owned(),
        content: text,
        line_count,
        truncated,
        size: meta.len(),
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitDiffFileItem {
    pub path: String,
    pub status: String,
    pub added: usize,
    pub removed: usize,
    pub diff: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitReviewReport {
    pub cwd: String,
    pub is_repo: bool,
    pub branch: String,
    pub status: String,
    pub diff: String,
    pub files: Vec<GitDiffFileItem>,
    pub total_added: usize,
    pub total_removed: usize,
}

#[must_use]
pub fn load_git_review(cwd: &Path) -> GitReviewReport {
    let status = Command::new("/usr/bin/git")
        .args([
            "-c",
            "core.quotepath=false",
            "status",
            "--short",
            "--branch",
        ])
        .current_dir(cwd)
        .output();
    let Ok(st) = status else {
        return GitReviewReport {
            cwd: cwd.to_string_lossy().into_owned(),
            is_repo: false,
            branch: String::new(),
            status: String::new(),
            diff: String::new(),
            files: Vec::new(),
            total_added: 0,
            total_removed: 0,
        };
    };
    if !st.status.success() {
        return GitReviewReport {
            cwd: cwd.to_string_lossy().into_owned(),
            is_repo: false,
            branch: String::new(),
            status: String::from_utf8_lossy(&st.stderr).trim().to_owned(),
            diff: String::new(),
            files: Vec::new(),
            total_added: 0,
            total_removed: 0,
        };
    }

    // Preserve leading spaces on porcelain lines (e.g. " M foo.rs").
    let status_text = String::from_utf8_lossy(&st.stdout).trim_end().to_owned();
    let mut branch = String::new();
    let mut file_status: BTreeMap<String, String> = BTreeMap::new();
    for line in status_text.lines() {
        if let Some(rest) = line.strip_prefix("## ") {
            branch = rest.split("...").next().unwrap_or(rest).trim().to_owned();
            continue;
        }
        if let (Some(code_raw), Some(raw_path)) = (line.get(..2), line.get(3..)) {
            let code = code_raw.trim();
            let raw_path = raw_path.trim();
            let path = raw_path
                .rsplit_once(" -> ")
                .map_or(raw_path, |(_, rhs)| rhs)
                .trim_matches('"');
            let mapped = if code.is_empty() { "M" } else { code };
            file_status.insert(path.to_owned(), mapped.to_owned());
        }
    }

    let mut numstat: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    if let Ok(ns) = Command::new("/usr/bin/git")
        .args(["diff", "--numstat", "HEAD"])
        .current_dir(cwd)
        .output()
    {
        for line in String::from_utf8_lossy(&ns.stdout).lines() {
            let mut cols = line.split('\t');
            if let (Some(a), Some(r), Some(p)) = (cols.next(), cols.next(), cols.next()) {
                let added = a.parse::<usize>().unwrap_or(0);
                let removed = r.parse::<usize>().unwrap_or(0);
                numstat.insert(p.to_owned(), (added, removed));
            }
        }
    }

    let diff = Command::new("/usr/bin/git")
        .args(["diff", "--no-color", "HEAD"])
        .current_dir(cwd)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .or_else(|| {
            Command::new("/usr/bin/git")
                .args(["diff", "--no-color"])
                .current_dir(cwd)
                .output()
                .ok()
        })
        .map(|o| {
            let s = String::from_utf8_lossy(&o.stdout);
            s.chars().take(160_000).collect::<String>()
        })
        .unwrap_or_default();

    let mut diff_by_file: BTreeMap<String, String> = BTreeMap::new();
    let mut current_file: Option<String> = None;
    for chunk in diff.split("diff --git ") {
        if chunk.trim().is_empty() {
            continue;
        }
        let full = format!("diff --git {chunk}");
        if let Some(first_line) = chunk.lines().next() {
            let target = first_line
                .rsplit_once(" b/")
                .map_or("", |(_, rhs)| rhs)
                .trim()
                .to_owned();
            if !target.is_empty() {
                current_file = Some(target.clone());
                diff_by_file.insert(target, full);
            }
        } else if let Some(ref key) = current_file {
            diff_by_file.entry(key.clone()).or_default().push_str(&full);
        }
    }

    let mut all_paths: BTreeSet<String> = BTreeSet::new();
    all_paths.extend(file_status.keys().cloned());
    all_paths.extend(numstat.keys().cloned());
    all_paths.extend(diff_by_file.keys().cloned());

    let mut total_added = 0usize;
    let mut total_removed = 0usize;
    let mut files = Vec::with_capacity(all_paths.len());
    for path in all_paths {
        let (added, removed) = numstat.get(&path).copied().unwrap_or((0, 0));
        total_added += added;
        total_removed += removed;
        let status_code = file_status
            .get(&path)
            .cloned()
            .unwrap_or_else(|| "M".to_owned());
        let file_diff = diff_by_file.remove(&path).unwrap_or_default();
        files.push(GitDiffFileItem {
            path,
            status: status_code,
            added,
            removed,
            diff: file_diff,
        });
    }

    GitReviewReport {
        cwd: cwd.to_string_lossy().into_owned(),
        is_repo: true,
        branch,
        status: status_text,
        diff,
        files,
        total_added,
        total_removed,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandResult {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
}

pub fn run_workspace_command(cwd: &Path, command_line: &str) -> CommandResult {
    let mut child = match Command::new("/bin/zsh")
        .args(["-lc", command_line])
        .current_dir(cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(err) => {
            return CommandResult {
                stdout: String::new(),
                stderr: err.to_string(),
                exit_code: None,
                timed_out: false,
            };
        }
    };
    let out_pipe = child.stdout.take();
    let err_pipe = child.stderr.take();
    let (tx, rx) = mpsc::channel();
    let out_h = thread::spawn(move || read_bounded(out_pipe));
    let err_h = thread::spawn(move || read_bounded(err_pipe));
    let wait_h = thread::spawn(move || {
        let code = child.wait().ok().and_then(|s| s.code());
        let _ = tx.send(code);
        child
    });
    match rx.recv_timeout(Duration::from_secs(20)) {
        Ok(code) => {
            let _ = wait_h.join();
            CommandResult {
                stdout: out_h.join().unwrap_or_default(),
                stderr: err_h.join().unwrap_or_default(),
                exit_code: code,
                timed_out: false,
            }
        }
        Err(_) => CommandResult {
            stdout: String::new(),
            stderr: "命令执行超时（20s）".to_owned(),
            exit_code: None,
            timed_out: true,
        },
    }
}

/// Measures current Rust process resident memory (RSS) in MiB without `unsafe`.
/// Cached for 1 second so rapid SSE updates never fork `/bin/ps` repeatedly.
#[must_use]
pub fn current_rss_mb() -> f64 {
    use std::sync::Mutex;
    use std::time::Instant;

    static RSS_CACHE: Mutex<Option<(Instant, f64)>> = Mutex::new(None);
    let now = Instant::now();
    if let Ok(guard) = RSS_CACHE.lock()
        && let Some((ts, val)) = *guard
        && now.duration_since(ts) < Duration::from_secs(1)
    {
        return val;
    }

    let pid = std::process::id().to_string();
    let mb = Command::new("/bin/ps")
        .args(["-o", "rss=", "-p", &pid])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.trim().parse::<f64>().ok())
        .map_or(0.0, |kb| kb / 1024.0);
    if let Ok(mut guard) = RSS_CACHE.lock() {
        *guard = Some((now, mb));
    }
    mb
}

#[must_use]
pub fn probe_agy_version(agy_bin: &Path) -> Option<String> {
    Command::new(agy_bin)
        .arg("--version")
        .output()
        .ok()
        .and_then(|o| {
            let s = String::from_utf8_lossy(&o.stdout).trim().to_owned();
            (!s.is_empty()).then_some(s)
        })
}

struct CliOut {
    success: bool,
    stdout: String,
    stderr: String,
}

fn run_cli_with_timeout(bin: &Path, args: &[&str], timeout: Duration) -> Result<CliOut, String> {
    let mut child = Command::new(bin)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("启动 {} 失败: {e}", bin.display()))?;
    let out_pipe = child.stdout.take();
    let err_pipe = child.stderr.take();
    let out_h = thread::spawn(move || read_bounded(out_pipe));
    let err_h = thread::spawn(move || read_bounded(err_pipe));

    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return Ok(CliOut {
                    success: status.success(),
                    stdout: out_h.join().unwrap_or_default(),
                    stderr: err_h.join().unwrap_or_default(),
                });
            }
            Ok(None) if started.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("命令超时（{}s）", timeout.as_secs()));
            }
            Ok(None) => thread::sleep(Duration::from_millis(40)),
            Err(e) => return Err(e.to_string()),
        }
    }
}

fn read_bounded(pipe: Option<impl Read>) -> String {
    let Some(r) = pipe else {
        return String::new();
    };
    let mut buf = Vec::new();
    let _ = r.take(MAX_CMD_OUTPUT_BYTES as u64).read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
}

fn string_list(val: Option<&Value>) -> Vec<String> {
    val.and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Claw Code runs a single main agent by default.
#[must_use]
pub fn discover_cli_agents(_claw_bin: &Path) -> Vec<String> {
    Vec::new()
}

/// Lightweight `(len, mtime)` stamp for a file; returns `(0, None)` if missing.
fn file_watch_stamp(path: &Path) -> (u64, Option<SystemTime>) {
    fs::metadata(path).map_or((0, None), |m| (m.len(), m.modified().ok()))
}

/// Watches `~/.claw/gui-sessions.json` for external session changes.
#[must_use]
pub fn external_db_watch_stamp(
    _store: DataStore,
) -> ((u64, Option<SystemTime>), (u64, Option<SystemTime>)) {
    let stamp = file_watch_stamp(&claw_session_index_path());
    (stamp, (0, None))
}

#[derive(Debug, Clone)]
pub struct ExternalSessionMeta {
    pub session_id: String,
    pub title: String,
    pub cwd: String,
    pub updated_at: String,
    pub running: bool,
    pub agent_name: String,
}

#[must_use]
pub fn load_session_agent_name(_store: DataStore, _session_id: &str) -> Option<String> {
    Some(String::new())
}

/// Reads top-level session metadata from `~/.claw/gui-sessions.json`.
#[must_use]
pub fn load_external_sessions_state(_store: DataStore) -> Vec<ExternalSessionMeta> {
    let Ok(bytes) = fs::read(claw_session_index_path()) else {
        return Vec::new();
    };
    let Ok(root) = serde_json::from_slice::<Value>(&bytes) else {
        return Vec::new();
    };
    let Some(arr) = root.get("sessions").and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let session_id = item.get("sessionId")?.as_str()?.to_owned();
            Some(ExternalSessionMeta {
                session_id,
                title: item
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                cwd: item
                    .get("cwd")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                updated_at: item
                    .get("updatedAt")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                running: false,
                agent_name: String::new(),
            })
        })
        .collect()
}

#[expect(dead_code, reason = "retained for compatibility helper")]
fn first_workspace_cwd(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let first = if trimmed.starts_with('[')
        && let Ok(arr) = serde_json::from_str::<Vec<String>>(trimmed)
    {
        arr.into_iter().next().unwrap_or_default()
    } else {
        trimmed.split([',', '\n']).next().unwrap_or("").to_owned()
    };
    let s = first.trim();
    if let Some(rest) = s.strip_prefix("file://") {
        rest.to_owned()
    } else {
        s.to_owned()
    }
}

#[expect(dead_code, reason = "retained for compatibility helper")]
fn normalize_sqlite_ts(raw: &str) -> String {
    let s = raw.trim();
    if s.is_empty() || s.contains('T') {
        return s.to_owned();
    }
    // Convert "2026-12-28 14:43:54.648562+00:00" -> "2026-12-28T14:43:54Z"
    let base = s.split(['.', '+']).next().unwrap_or(s);
    if base.len() >= 19 && base.as_bytes().get(10) == Some(&b' ') {
        format!("{}T{}Z", &base[..10], &base[11..19])
    } else {
        s.to_owned()
    }
}

#[expect(dead_code, reason = "retained for compatibility helper")]
#[must_use]
pub fn transcript_jsonl_path(store: DataStore, session_id: &str) -> PathBuf {
    let dir = home_dir()
        .join(".gemini")
        .join(store.app_data_dir())
        .join("brain")
        .join(session_id)
        .join(".system_generated")
        .join("logs");
    let full = dir.join("transcript_full.jsonl");
    if full.is_file() {
        full
    } else {
        dir.join("transcript.jsonl")
    }
}

#[cfg(test)]
#[must_use]
pub fn split_transcript_model_and_effort(raw: &str) -> (String, String) {
    let trimmed = raw.trim();
    for suffix in [
        "-xhigh", "-high", "-medium", "-low", "-minimal", "-none", "-off",
    ] {
        if let Some(base) = trimmed.strip_suffix(suffix)
            && !base.is_empty()
        {
            return (base.to_owned(), suffix[1..].to_owned());
        }
    }
    (trimmed.to_owned(), String::new())
}

/// Reads the persisted model for a Claw Code session from `~/.claw/gui-sessions.json`.
#[must_use]
pub fn load_session_last_model(_store: DataStore, session_id: &str) -> Option<(String, String)> {
    if session_id.is_empty() {
        return None;
    }
    let bytes = fs::read(claw_session_index_path()).ok()?;
    let root = serde_json::from_slice::<Value>(&bytes).ok()?;
    let arr = root.get("sessions")?.as_array()?;
    for item in arr {
        if item.get("sessionId").and_then(Value::as_str) == Some(session_id)
            && let Some(model) = item
                .get("model")
                .and_then(Value::as_str)
                .filter(|m| !m.trim().is_empty())
        {
            return Some((model.trim().to_owned(), String::new()));
        }
    }
    None
}

/// Claw Code replays full session history over `session/load` instead of an external transcript log.
#[must_use]
pub fn transcript_watch_stamp(_store: DataStore, _session_id: &str) -> (u64, Option<SystemTime>) {
    (0, None)
}

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "constructed in unit tests and mapped in state.rs")
)]
#[derive(Debug, Clone)]
pub enum LiveTranscriptEntry {
    User {
        id: u64,
        text: String,
    },
    Assistant {
        id: u64,
        text: String,
        streaming: bool,
    },
    Thought {
        id: u64,
        text: String,
    },
    Tool {
        id: u64,
        call_id: String,
        title: String,
        tool_kind: String,
        status: String,
        summary: String,
        output: String,
        file_path: Option<String>,
        added_lines: usize,
        removed_lines: usize,
    },
    Notice {
        id: u64,
        text: String,
        is_error: bool,
    },
}

#[cfg(test)]
const MAX_TRANSCRIPT_TOOL_OUTPUT_BYTES: usize = 8 * 1024;

/// Claw Code replays history directly via `claw acp --stdio` (`session/load`).
#[must_use]
pub fn load_live_transcript(
    _store: DataStore,
    _session_id: &str,
) -> Option<(Vec<LiveTranscriptEntry>, bool)> {
    None
}

#[cfg(test)]
fn unquote_transcript_arg(v: Option<&Value>) -> String {
    let Some(val) = v else {
        return String::new();
    };
    match val {
        Value::String(s) => {
            if s.starts_with('"')
                && s.ends_with('"')
                && let Ok(parsed) = serde_json::from_str::<String>(s)
            {
                return parsed;
            }
            s.clone()
        }
        other => other.to_string(),
    }
}

#[cfg(test)]
fn extract_user_request_text(raw: &str) -> String {
    let src = raw.trim();
    if let Some(start) = src.find("<USER_REQUEST>") {
        let rest = &src[start + "<USER_REQUEST>".len()..];
        let inner = rest
            .find("</USER_REQUEST>")
            .map_or(rest, |end| &rest[..end]);
        return inner.trim().to_owned();
    }
    if let Some(idx) = src.find("<ADDITIONAL_METADATA>") {
        return src[..idx].trim().to_owned();
    }
    src.to_owned()
}

#[cfg(test)]
fn count_lines_str(s: &str) -> usize {
    if s.is_empty() { 0 } else { s.lines().count() }
}

#[cfg(test)]
fn truncate_utf8_bytes(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_owned();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &s[..end])
}

#[cfg(test)]
#[must_use]
pub fn parse_live_transcript_jsonl(jsonl: &str) -> (Vec<LiveTranscriptEntry>, bool) {
    let mut out: Vec<LiveTranscriptEntry> = Vec::new();
    let mut pending_tools: VecDeque<usize> = VecDeque::new();
    let mut has_running = false;
    let mut ordinal: u64 = 0;

    for line in jsonl.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(obj) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let step_num = obj
            .get("step_index")
            .and_then(Value::as_u64)
            .unwrap_or(ordinal);
        ordinal = ordinal.saturating_add(1);
        let id_base = ordinal.saturating_mul(64).saturating_add(1);
        let source = obj.get("source").and_then(Value::as_str).unwrap_or("");
        let kind = obj.get("type").and_then(Value::as_str).unwrap_or("");
        let status = obj.get("status").and_then(Value::as_str).unwrap_or("");
        if status == "RUNNING" {
            has_running = true;
        }

        match (source, kind) {
            ("USER_EXPLICIT", "USER_INPUT") => {
                let raw = obj.get("content").and_then(Value::as_str).unwrap_or("");
                let cleaned = extract_user_request_text(raw);
                if !cleaned.is_empty() {
                    out.push(LiveTranscriptEntry::User {
                        id: id_base,
                        text: cleaned,
                    });
                }
            }
            ("MODEL", "PLANNER_RESPONSE") => {
                if let Some(thinking) = obj
                    .get("thinking")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    out.push(LiveTranscriptEntry::Thought {
                        id: id_base + 1,
                        text: thinking.to_owned(),
                    });
                }
                if let Some(content) = obj
                    .get("content")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    out.push(LiveTranscriptEntry::Assistant {
                        id: id_base + 2,
                        text: content.to_owned(),
                        streaming: status == "RUNNING",
                    });
                }
                if let Some(calls) = obj.get("tool_calls").and_then(Value::as_array) {
                    for (tidx, tc) in calls.iter().enumerate() {
                        let name = tc.get("name").and_then(Value::as_str).unwrap_or("tool");
                        let args = tc.get("args");
                        let path_val = unquote_transcript_arg(args.and_then(|a| a.get("Path")));
                        let cmd_val =
                            unquote_transcript_arg(args.and_then(|a| a.get("CommandLine")));
                        let sum_val =
                            unquote_transcript_arg(args.and_then(|a| a.get("toolSummary")));
                        let tool_kind = match name {
                            "read_file" | "view_file" | "list_dir" | "find_by_name"
                            | "grep_search" | "search_web" => "read",
                            "edit_file" | "write_file" => "edit",
                            "run_command" | "manage_task" => "execute",
                            _ => "other",
                        }
                        .to_owned();
                        let (added_lines, removed_lines) = match name {
                            "write_file" => {
                                let content =
                                    unquote_transcript_arg(args.and_then(|a| a.get("Content")));
                                (count_lines_str(&content), 0)
                            }
                            "edit_file" => {
                                let target =
                                    unquote_transcript_arg(args.and_then(|a| a.get("Target")));
                                let repl =
                                    unquote_transcript_arg(args.and_then(|a| a.get("Replacement")));
                                if !target.is_empty() || !repl.is_empty() {
                                    (count_lines_str(&repl), count_lines_str(&target))
                                } else if let Some(edits_val) = args.and_then(|a| a.get("Edits")) {
                                    let parsed_arr: Option<Vec<Value>> = match edits_val {
                                        Value::Array(arr) => Some(arr.clone()),
                                        Value::String(s) => serde_json::from_str::<Vec<Value>>(s)
                                            .ok()
                                            .or_else(|| {
                                                serde_json::from_str::<String>(s).ok().and_then(
                                                    |inner| {
                                                        serde_json::from_str::<Vec<Value>>(&inner)
                                                            .ok()
                                                    },
                                                )
                                            }),
                                        _ => None,
                                    };
                                    if let Some(arr) = parsed_arr {
                                        let mut add = 0usize;
                                        let mut rem = 0usize;
                                        for e in arr {
                                            add += count_lines_str(
                                                e.get("Replacement")
                                                    .and_then(Value::as_str)
                                                    .unwrap_or(""),
                                            );
                                            rem += count_lines_str(
                                                e.get("Target")
                                                    .and_then(Value::as_str)
                                                    .unwrap_or(""),
                                            );
                                        }
                                        (add, rem)
                                    } else {
                                        (0, 0)
                                    }
                                } else {
                                    (0, 0)
                                }
                            }
                            _ => (0, 0),
                        };
                        let file_path = (!path_val.is_empty()).then_some(path_val.clone());
                        let title = if !sum_val.is_empty() {
                            sum_val.clone()
                        } else if !path_val.is_empty() {
                            let base = Path::new(&path_val)
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or(&path_val);
                            format!("{name} {base}")
                        } else if !cmd_val.is_empty() {
                            truncate_utf8_bytes(&cmd_val, 140)
                        } else {
                            name.to_owned()
                        };
                        let summary = if !cmd_val.is_empty() {
                            cmd_val
                        } else if !path_val.is_empty() {
                            path_val
                        } else {
                            sum_val
                        };
                        let idx = out.len();
                        out.push(LiveTranscriptEntry::Tool {
                            id: id_base + 3 + (tidx as u64).min(56),
                            call_id: format!("tr-{step_num}-{tidx}"),
                            title,
                            tool_kind,
                            status: "in_progress".to_owned(),
                            summary,
                            output: String::new(),
                            file_path,
                            added_lines,
                            removed_lines,
                        });
                        pending_tools.push_back(idx);
                    }
                }
            }
            ("MODEL", "GENERIC") => {
                if let Some(tool_idx) = pending_tools.pop_front()
                    && let Some(LiveTranscriptEntry::Tool {
                        status: t_status,
                        output: t_output,
                        ..
                    }) = out.get_mut(tool_idx)
                {
                    let exit_code = obj.get("exit_code").and_then(Value::as_i64);
                    *t_status = if status == "RUNNING" {
                        "in_progress".to_owned()
                    } else if exit_code.is_some_and(|c| c != 0) {
                        "failed".to_owned()
                    } else {
                        "completed".to_owned()
                    };
                    if let Some(raw_out) = obj.get("content").and_then(Value::as_str) {
                        *t_output = truncate_utf8_bytes(raw_out, MAX_TRANSCRIPT_TOOL_OUTPUT_BYTES);
                    }
                }
            }
            ("SYSTEM_SDK", "ERROR_MESSAGE") => {
                let err_msg = obj
                    .get("error")
                    .or_else(|| obj.get("content"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if !err_msg.is_empty() {
                    out.push(LiveTranscriptEntry::Notice {
                        id: id_base,
                        text: err_msg.to_owned(),
                        is_error: true,
                    });
                }
            }
            _ => {}
        }
    }

    (out, has_running)
}
