//! Data model, persistence (`~/.claw/codex-settings.json`), 143 captured shortcuts,
//! and live local Claw Code inspectors for the 32-page Codex-style Settings view.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::local_data::home_dir;

/// Exact 6 groups displayed in the Codex Settings left sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsGroup {
    Profile,
    Account,
    App,
    DataPrivacy,
    Integrations,
    Coding,
}

impl SettingsGroup {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Profile => "个人资料",
            Self::Account => "账户",
            Self::App => "应用",
            Self::DataPrivacy => "数据与隐私",
            Self::Integrations => "集成",
            Self::Coding => "编码",
        }
    }

    pub const ALL: [Self; 6] = [
        Self::Profile,
        Self::Account,
        Self::App,
        Self::DataPrivacy,
        Self::Integrations,
        Self::Coding,
    ];
}

/// All 32 Codex Settings pages in exact sidebar order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CodexSettingsTab {
    // 个人资料
    Profile,
    // 账户
    Account,
    ParentalControls,
    TrustedContacts,
    SafetyHealth,
    UsageBilling,
    // 应用
    General,
    Appearance,
    Accessibility,
    Notifications,
    Voice,
    Config,
    Permissions,
    Personalization,
    MiniCompanion,
    Shortcuts,
    Features,
    // 数据与隐私
    Import,
    ArchivedChats,
    Ads,
    DeviceStorage,
    DataControls,
    // 集成
    Plugins,
    McpServers,
    Passwords,
    ComputerControl,
    AppSnapshots,
    Browser,
    CloudComputer,
    // 编码
    Hooks,
    ModelProviders,
    Connections,
    CodeReview,
    Git,
    Environments,
    Worktrees,
    Debug,
}

impl CodexSettingsTab {
    #[must_use]
    pub fn from_slug(slug: &str) -> Option<Self> {
        Some(match slug.trim().to_ascii_lowercase().as_str() {
            "profile" => Self::Profile,
            "account" => Self::Account,
            "parental" => Self::ParentalControls,
            "trusted" => Self::TrustedContacts,
            "safety" => Self::SafetyHealth,
            "usage" => Self::UsageBilling,
            "general" => Self::General,
            "appearance" => Self::Appearance,
            "accessibility" | "a11y" => Self::Accessibility,
            "notifications" => Self::Notifications,
            "voice" => Self::Voice,
            "config" => Self::Config,
            "permissions" | "perms" => Self::Permissions,
            "personalization" => Self::Personalization,
            "mini" | "companion" => Self::MiniCompanion,
            "shortcuts" => Self::Shortcuts,
            "features" | "flags" => Self::Features,
            "import" => Self::Import,
            "archived" => Self::ArchivedChats,
            "ads" => Self::Ads,
            "storage" => Self::DeviceStorage,
            "data" => Self::DataControls,
            "plugins" => Self::Plugins,
            "mcp" => Self::McpServers,
            "passwords" => Self::Passwords,
            "control" | "computer" => Self::ComputerControl,
            "snapshots" => Self::AppSnapshots,
            "browser" => Self::Browser,
            "cloud" => Self::CloudComputer,
            "hooks" => Self::Hooks,
            "providers" | "models" => Self::ModelProviders,
            "connections" => Self::Connections,
            "review" => Self::CodeReview,
            "git" => Self::Git,
            "environments" | "env" => Self::Environments,
            "worktrees" => Self::Worktrees,
            "debug" | "analytics" | "otel" => Self::Debug,
            _ => return None,
        })
    }

    pub const ALL: [Self; 37] = [
        Self::Profile,
        Self::Account,
        Self::ParentalControls,
        Self::TrustedContacts,
        Self::SafetyHealth,
        Self::UsageBilling,
        Self::General,
        Self::Appearance,
        Self::Accessibility,
        Self::Notifications,
        Self::Voice,
        Self::Config,
        Self::Permissions,
        Self::Personalization,
        Self::MiniCompanion,
        Self::Shortcuts,
        Self::Features,
        Self::Import,
        Self::ArchivedChats,
        Self::Ads,
        Self::DeviceStorage,
        Self::DataControls,
        Self::Plugins,
        Self::McpServers,
        Self::Passwords,
        Self::ComputerControl,
        Self::AppSnapshots,
        Self::Browser,
        Self::CloudComputer,
        Self::Hooks,
        Self::ModelProviders,
        Self::Connections,
        Self::CodeReview,
        Self::Git,
        Self::Environments,
        Self::Worktrees,
        Self::Debug,
    ];

    #[must_use]
    pub const fn group(self) -> SettingsGroup {
        match self {
            Self::Profile => SettingsGroup::Profile,
            Self::Account
            | Self::ParentalControls
            | Self::TrustedContacts
            | Self::SafetyHealth
            | Self::UsageBilling => SettingsGroup::Account,
            Self::General
            | Self::Appearance
            | Self::Accessibility
            | Self::Notifications
            | Self::Voice
            | Self::Config
            | Self::Permissions
            | Self::Personalization
            | Self::MiniCompanion
            | Self::Shortcuts
            | Self::Features => SettingsGroup::App,
            Self::Import
            | Self::ArchivedChats
            | Self::Ads
            | Self::DeviceStorage
            | Self::DataControls => SettingsGroup::DataPrivacy,
            Self::Plugins
            | Self::McpServers
            | Self::Passwords
            | Self::ComputerControl
            | Self::AppSnapshots
            | Self::Browser
            | Self::CloudComputer => SettingsGroup::Integrations,
            Self::Hooks
            | Self::ModelProviders
            | Self::Connections
            | Self::CodeReview
            | Self::Git
            | Self::Environments
            | Self::Worktrees
            | Self::Debug => SettingsGroup::Coding,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Profile => "个人资料",
            Self::Account => "账户",
            Self::ParentalControls => "家长控制",
            Self::TrustedContacts => "受信任联系人",
            Self::SafetyHealth => "安全与健康",
            Self::UsageBilling => "使用情况和计费",
            Self::General => "常规",
            Self::Appearance => "外观",
            Self::Accessibility => "无障碍",
            Self::Notifications => "通知",
            Self::Voice => "语音",
            Self::Config => "配置",
            Self::Permissions => "权限配置",
            Self::Personalization => "个性化",
            Self::MiniCompanion => "迷你界面和智能伙伴",
            Self::Shortcuts => "键盘快捷键",
            Self::Features => "实验功能",
            Self::Import => "导入",
            Self::ArchivedChats => "已归档的聊天",
            Self::Ads => "广告设置",
            Self::DeviceStorage => "设备存储",
            Self::DataControls => "数据管理",
            Self::Plugins => "插件",
            Self::McpServers => "MCP 服务器",
            Self::Passwords => "密码",
            Self::ComputerControl => "电脑操控",
            Self::AppSnapshots => "应用快照",
            Self::Browser => "浏览器",
            Self::CloudComputer => "云电脑",
            Self::Hooks => "钩子",
            Self::ModelProviders => "模型提供商",
            Self::Connections => "连接",
            Self::CodeReview => "代码审查",
            Self::Git => "Git",
            Self::Environments => "环境",
            Self::Worktrees => "Worktrees",
            Self::Debug => "调试与日志",
        }
    }

    #[must_use]
    pub const fn keywords(self) -> &'static str {
        match self {
            Self::Profile => "profile token 个人 资料 作品 洞察",
            Self::Account => "account email plan 账户 邮箱 套餐 删除",
            Self::ParentalControls => "parental family 家长 家庭 保护",
            Self::TrustedContacts => "trusted contacts 联系人 安全",
            Self::SafetyHealth => "safety health 敏感 安全 健康",
            Self::UsageBilling => "usage billing quota token 使用 计费 限额",
            Self::General => "general permissions language 常规 权限 语言 启动 归档 编辑器",
            Self::Appearance => {
                "appearance theme color font dark light 外观 主题 颜色 字体 深色 浅色"
            }
            Self::Accessibility => {
                "accessibility a11y contrast motion focus 无障碍 对比度 动效 焦点"
            }
            Self::Notifications => "notifications sound push 通知 提示音 推送",
            Self::Voice => "voice mic dictation 语音 麦克风 听写 词典",
            Self::Config => "config toml json sandbox approval 配置 沙盒 审批 工具 模型",
            Self::Permissions => {
                "permissions profile files network credentials roots 权限 配置 网络 文件 凭据"
            }
            Self::Personalization => {
                "personalization memory agents.md claw.md 个性化 记忆 语气 自定义指令"
            }
            Self::MiniCompanion => "mini companion pet 迷你 智能伙伴",
            Self::Shortcuts => "shortcuts keybindings hotkey 键盘 快捷键",
            Self::Features => "features flags experimental apps hooks guardian 实验 功能 开关",
            Self::Import => "import sync migration 导入 同步",
            Self::ArchivedChats => "archived chats restore 归档 历史 聊天",
            Self::Ads => "ads privacy 广告 个性化",
            Self::DeviceStorage => "storage disk cleanup 设备 存储 磁盘 空间",
            Self::DataControls => "data controls export privacy 数据 管理 导出 共享",
            Self::Plugins => "plugins mcp skills marketplace 插件 技能 市场",
            Self::McpServers => "mcp servers oauth bearer timeout tools 服务器",
            Self::Passwords => "passwords vault 密码 管理",
            Self::ComputerControl => "computer control macos control skylight 电脑 操控",
            Self::AppSnapshots => "snapshots capture 应用 快照 截图",
            Self::Browser => "browser cdp url download 浏览器 下载 权限",
            Self::CloudComputer => "cloud computer cookie 云电脑",
            Self::Hooks => "hooks lifecycle settings.json 钩子",
            Self::ModelProviders => {
                "model providers gateway openai anthropic ollama 模型 提供商 网关"
            }
            Self::Connections => "connections ssh remote 连接 远程 设备",
            Self::CodeReview => "code review github pr 代码 审查",
            Self::Git => "git branch pr commit merge 分支 推送 合并",
            Self::Environments => "environments project 环境 项目",
            Self::Worktrees => "worktrees git 工作树 副本 清理",
            Self::Debug => "debug analytics feedback otel logs trace 调试 日志 遥测 诊断",
        }
    }

    #[must_use]
    pub fn matches(self, query: &str) -> bool {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return true;
        }
        self.label().to_ascii_lowercase().contains(&q)
            || self.keywords().to_ascii_lowercase().contains(&q)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomProviderEntry {
    pub name: String,
    pub base_url: String,
    pub kind: String,
    pub enabled: bool,
}

impl Default for CustomProviderEntry {
    fn default() -> Self {
        Self {
            name: String::new(),
            base_url: String::new(),
            kind: "OpenAI 兼容".to_owned(),
            enabled: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomCompanionEntry {
    pub id: String,
    pub name: String,
    pub desc: String,
    pub color: (u8, u8, u8),
}

impl Default for CustomCompanionEntry {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            desc: String::new(),
            color: (220, 68, 55),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SitePermEntry {
    pub pattern: String,
    pub browse: String,
    pub download: String,
    pub upload: String,
    pub cdp: String,
    pub site_tools: String,
}

impl Default for SitePermEntry {
    fn default() -> Self {
        Self {
            pattern: "默认".to_owned(),
            browse: "询问".to_owned(),
            download: "询问".to_owned(),
            upload: "询问".to_owned(),
            cdp: "拒绝".to_owned(),
            site_tools: "允许".to_owned(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CodexSettingsPrefs {
    // Profile & Account (generic local values — zero personal Codex secrets)
    pub display_name: String,
    pub username: String,
    pub builder_name: String,
    pub account_email_placeholder: String,
    pub sensitive_filter: bool,
    pub allow_usage_reset: bool,

    // General
    pub show_default_perm: bool,
    pub show_full_access: bool,
    pub non_project_folder: String,
    pub default_open_target: String,
    pub app_language: String,
    pub launch_screen: String,
    pub show_in_menubar: bool,
    pub default_full_view: bool,
    pub prevent_sleep: bool,
    pub auto_archive_after: String,
    pub compress_local_history: bool,
    pub enabled_reasoning_levels: String,
    pub plugins_enabled: bool,
    pub update_on_idle: bool,
    pub plain_text_editor: bool,
    pub show_context_usage: bool,
    pub send_key_mode: String,
    pub followup_mode: String,
    pub confetti: bool,
    pub audio_viz: bool,

    // Appearance (paired with live AppPrefs)
    pub high_contrast: String,
    pub code_theme: String,
    pub custom_bg_hex: String,
    pub custom_fg_hex: String,

    // Notifications
    pub turn_complete_notif: String,
    pub perm_notif: bool,
    pub question_notif: bool,
    pub dot_notif: bool,
    pub notif_sound: String,
    pub channel_codex: String,
    pub channel_tips: String,
    pub channel_tasks: String,
    pub channel_usage: String,
    pub channel_health: String,
    pub channel_replies: String,
    pub channel_group: String,
    pub channel_marketing: String,
    pub channel_library: String,
    pub channel_projects: String,

    // Voice
    pub voice_mic: String,
    pub voice_lang: String,
    pub voice_in_app_hotkey: String,
    pub voice_global_hotkey: String,
    pub voice_tap_hotkey: String,
    pub voice_live_transcript: bool,
    pub voice_pause_media: bool,
    pub voice_dict_words: Vec<String>,

    // Config
    pub config_scope_tab: String,
    pub config_file_scope: String,
    pub approval_policy: String,
    pub web_search_mode: String,
    pub verbosity_mode: String,
    pub reasoning_summary: String,
    pub workspace_tools_enabled: bool,

    // Personalization
    pub mem_app_enabled: bool,
    pub mem_codex_host: String,
    pub mem_codex_enabled: bool,
    pub mem_from_tools: bool,
    pub ref_writing_style: bool,
    pub style_tone: String,
    pub style_warmth: String,
    pub style_enthusiasm: String,
    pub style_emoji: String,
    pub style_visual: String,
    pub style_headings: String,
    pub custom_inst_global: String,
    pub custom_inst_cloud: String,
    pub misc_fast_answer: bool,
    pub misc_suggestions: bool,
    pub misc_recordings: bool,
    pub misc_web_search: bool,
    pub misc_voice: bool,
    pub misc_library_search: bool,
    pub misc_connector_search: bool,

    // Mini companion
    pub mini_hotkey: String,
    pub mini_companion_id: String,
    pub mini_custom_preset: String,

    // Shortcuts overrides (key = shortcut action title, value = bindings)
    pub shortcut_overrides: BTreeMap<String, Vec<String>>,

    // Data & Privacy
    pub import_auto_sync: bool,
    pub import_sync_scope: String,
    pub ads_personalization: bool,
    pub data_improve_model: bool,
    pub data_work_network: bool,

    // Integrations
    pub default_password_mgr: String,
    pub allowed_apps: Vec<String>,
    pub ctrl_chrome: bool,
    pub ctrl_excel: bool,
    pub ctrl_word: bool,
    pub ctrl_computer_use: bool,
    pub ctrl_lockscreen: bool,
    pub mc_background_only: bool,
    pub mc_virtual_cursor: bool,
    pub mc_indicator: bool,
    pub mc_fallback_click: bool,
    pub mc_enhanced_ax: bool,
    pub snapshot_behavior: String,
    pub snapshot_hotkey: String,
    pub snapshot_sound: bool,
    pub browser_enabled: bool,
    pub browser_local_url_open: String,
    pub browser_show_full_url: bool,
    pub browser_annot_shot: String,
    pub browser_gpc: bool,
    pub browser_download_dir: String,
    pub browser_ask_download: bool,
    pub browser_history_access: String,
    pub browser_site_tools_default: bool,
    pub browser_full_cdp: bool,
    pub browser_site_perms: Vec<SitePermEntry>,
    pub cloud_site_auth: String,
    pub cloud_email_otp: String,
    pub cloud_site_exceptions: Vec<String>,

    // Coding
    pub custom_providers: Vec<CustomProviderEntry>,
    pub conn_control_this_mac: bool,
    pub conn_control_others: bool,
    pub conn_ssh: bool,
    pub conn_allowed_devices: Vec<String>,
    pub review_git_provider: String,
    pub review_auto: bool,
    pub review_trigger: String,
    pub review_thorough: bool,
    pub git_branch_prefix: String,
    pub git_pr_merge_method: String,
    pub git_force_push: bool,
    pub git_draft_pr: bool,
    pub git_review_presentation: String,
    pub git_commit_instructions: String,
    pub git_pr_instructions: String,
    // Environments setup commands keyed by directory path
    pub env_configured_projects: Vec<String>,
    pub env_setup_commands: BTreeMap<String, String>,
    pub custom_companions: Vec<CustomCompanionEntry>,
    pub worktree_root: String,
    pub worktree_fetch_remote: bool,
    pub worktree_auto_delete: bool,
    pub worktree_keep_count: u32,
    pub worktree_ask_delete: bool,

    // Extracted config.toml / permissions / features / marketplaces / a11y / debug
    pub ext: crate::codex_settings_ext::ExtendedConfigPrefs,
}

impl Default for CodexSettingsPrefs {
    fn default() -> Self {
        let docs = home_dir().join("Documents/Claw");
        let downloads = home_dir().join("Downloads");
        Self {
            display_name: "Claw 用户".to_owned(),
            username: "@local".to_owned(),
            builder_name: "Claw Code".to_owned(),
            account_email_placeholder: "local@claw-code (未绑定云账户)".to_owned(),
            sensitive_filter: false,
            allow_usage_reset: false,

            show_default_perm: true,
            show_full_access: true,
            non_project_folder: docs.display().to_string(),
            default_open_target: "Finder".to_owned(),
            app_language: "简体中文".to_owned(),
            launch_screen: "新建对话".to_owned(),
            show_in_menubar: true,
            default_full_view: false,
            prevent_sleep: false,
            auto_archive_after: "永不".to_owned(),
            compress_local_history: true,
            enabled_reasoning_levels: "低、中、高".to_owned(),
            plugins_enabled: true,
            update_on_idle: false,
            plain_text_editor: false,
            show_context_usage: true,
            send_key_mode: "按 Enter".to_owned(),
            followup_mode: "排队".to_owned(),
            confetti: false,
            audio_viz: false,

            high_contrast: "系统".to_owned(),
            code_theme: "Claw".to_owned(),
            custom_bg_hex: "#FFFFFF".to_owned(),
            custom_fg_hex: "#1A1C1F".to_owned(),

            turn_complete_notif: "仅在未聚焦时".to_owned(),
            perm_notif: true,
            question_notif: true,
            dot_notif: false,
            notif_sound: "默认".to_owned(),
            channel_codex: "推送".to_owned(),
            channel_tips: "推送, 电子邮件".to_owned(),
            channel_tasks: "推送".to_owned(),
            channel_usage: "推送, 电子邮件".to_owned(),
            channel_health: "推送".to_owned(),
            channel_replies: "推送".to_owned(),
            channel_group: "推送".to_owned(),
            channel_marketing: "关闭".to_owned(),
            channel_library: "电子邮件".to_owned(),
            channel_projects: "电子邮件".to_owned(),

            voice_mic: "系统默认".to_owned(),
            voice_lang: "自动检测".to_owned(),
            voice_in_app_hotkey: "⇧⌘D".to_owned(),
            voice_global_hotkey: "未分配".to_owned(),
            voice_tap_hotkey: "未分配".to_owned(),
            voice_live_transcript: true,
            voice_pause_media: false,
            voice_dict_words: Vec::new(),

            config_scope_tab: "本地".to_owned(),
            config_file_scope: "用户配置".to_owned(),
            approval_policy: "按需请求审批".to_owned(),
            web_search_mode: "关闭".to_owned(),
            verbosity_mode: "模型默认".to_owned(),
            reasoning_summary: "自动".to_owned(),
            workspace_tools_enabled: true,

            mem_app_enabled: false,
            mem_codex_host: "本地主机".to_owned(),
            mem_codex_enabled: false,
            mem_from_tools: false,
            ref_writing_style: false,
            style_tone: "默认".to_owned(),
            style_warmth: "默认".to_owned(),
            style_enthusiasm: "默认".to_owned(),
            style_emoji: "默认".to_owned(),
            style_visual: "默认".to_owned(),
            style_headings: "默认".to_owned(),
            custom_inst_global: String::new(),
            custom_inst_cloud: String::new(),
            misc_fast_answer: false,
            misc_suggestions: false,
            misc_recordings: false,
            misc_web_search: false,
            misc_voice: false,
            misc_library_search: false,
            misc_connector_search: false,

            mini_hotkey: "未分配".to_owned(),
            mini_companion_id: "claw".to_owned(),
            mini_custom_preset: "自定义".to_owned(),

            shortcut_overrides: BTreeMap::new(),

            import_auto_sync: false,
            import_sync_scope: "自定义".to_owned(),
            ads_personalization: false,
            data_improve_model: false,
            data_work_network: false,

            default_password_mgr: "系统钥匙串".to_owned(),
            allowed_apps: vec!["TextEdit".to_owned(), "Preview".to_owned()],
            ctrl_chrome: false,
            ctrl_excel: false,
            ctrl_word: false,
            ctrl_computer_use: false,
            ctrl_lockscreen: false,
            mc_background_only: true,
            mc_virtual_cursor: true,
            mc_indicator: false,
            mc_fallback_click: true,
            mc_enhanced_ax: true,
            snapshot_behavior: "自动".to_owned(),
            snapshot_hotkey: "两个 Command 键".to_owned(),
            snapshot_sound: true,
            browser_enabled: false,
            browser_local_url_open: "默认浏览器".to_owned(),
            browser_show_full_url: true,
            browser_annot_shot: "始终包含".to_owned(),
            browser_gpc: true,
            browser_download_dir: downloads.display().to_string(),
            browser_ask_download: true,
            browser_history_access: "仅当前会话".to_owned(),
            browser_site_tools_default: false,
            browser_full_cdp: false,
            browser_site_perms: vec![SitePermEntry::default()],
            cloud_site_auth: "每次询问".to_owned(),
            cloud_email_otp: "每次询问".to_owned(),
            cloud_site_exceptions: Vec::new(),

            custom_providers: vec![CustomProviderEntry {
                name: "本地网关".to_owned(),
                base_url: "http://127.0.0.1:3425/v1".to_owned(),
                kind: "OpenAI 兼容".to_owned(),
                enabled: true,
            }],
            conn_control_this_mac: false,
            conn_control_others: false,
            conn_ssh: true,
            conn_allowed_devices: Vec::new(),
            review_git_provider: "GitHub".to_owned(),
            review_auto: false,
            review_trigger: "打开 PR 时".to_owned(),
            review_thorough: false,
            git_branch_prefix: "claw/".to_owned(),
            git_pr_merge_method: "合并".to_owned(),
            git_force_push: false,
            git_draft_pr: false,
            git_review_presentation: "内联".to_owned(),
            git_commit_instructions: String::new(),
            git_pr_instructions: String::new(),
            env_configured_projects: Vec::new(),
            env_setup_commands: BTreeMap::new(),
            custom_companions: Vec::new(),
            worktree_root: String::new(),
            worktree_fetch_remote: true,
            worktree_auto_delete: false,
            worktree_keep_count: 10,
            worktree_ask_delete: true,
            ext: crate::codex_settings_ext::ExtendedConfigPrefs::default(),
        }
    }
}

impl CodexSettingsPrefs {
    #[must_use]
    pub fn prefs_path() -> PathBuf {
        home_dir().join(".claw/codex-settings.json")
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

pub const SHORTCUT_CATEGORIES: &[&str] = &[
    "全部",
    "聊天",
    "语音",
    "助手",
    "导航",
    "浏览器",
    "文档",
    "编程",
    "其他",
];

#[derive(Debug, Clone, Copy)]
pub struct ShortcutDef {
    pub category: &'static str,
    pub title: &'static str,
    pub desc: &'static str,
    pub keys: &'static [&'static str],
}

/// Complete 143 shortcut entries extracted from Codex Settings.
pub const SHORTCUT_DEFAULTS: &[ShortcutDef] = &[
    // 聊天 (32)
    ShortcutDef {
        category: "聊天",
        title: "新聊天",
        desc: "开始新聊天",
        keys: &["⌘N", "⇧⌘O"],
    },
    ShortcutDef {
        category: "聊天",
        title: "新建临时聊天",
        desc: "开始聊天，此聊天不会显示在历史记录中",
        keys: &["⇧⌘N"],
    },
    ShortcutDef {
        category: "聊天",
        title: "新建独立聊天",
        desc: "在项目外开始新聊天",
        keys: &["⌥⌘O"],
    },
    ShortcutDef {
        category: "聊天",
        title: "打开侧边聊天",
        desc: "在侧边聊天中打开当前聊天",
        keys: &["⌥⌘S"],
    },
    ShortcutDef {
        category: "聊天",
        title: "创建聊天分支",
        desc: "基于当前聊天创建分支",
        keys: &[],
    },
    ShortcutDef {
        category: "聊天",
        title: "在后台发送消息",
        desc: "无需打开聊天即可发送当前编辑器中的消息",
        keys: &["⌘⏎"],
    },
    ShortcutDef {
        category: "聊天",
        title: "发送消息（自定义）",
        desc: "发送当前编辑器中的消息",
        keys: &[],
    },
    ShortcutDef {
        category: "聊天",
        title: "将提示词加入队列",
        desc: "将当前编辑器的提示词作为排队消息提交",
        keys: &[],
    },
    ShortcutDef {
        category: "聊天",
        title: "引导提示词",
        desc: "将当前编辑器的提示词作为引导消息提交",
        keys: &[],
    },
    ShortcutDef {
        category: "聊天",
        title: "附加文件和文件夹",
        desc: "将文件和文件夹附加到当前编辑器",
        keys: &["⌘U"],
    },
    ShortcutDef {
        category: "聊天",
        title: "添加照片",
        desc: "将照片添加到当前编辑器",
        keys: &[],
    },
    ShortcutDef {
        category: "聊天",
        title: "清除提示词",
        desc: "清除当前编辑器中的提示词",
        keys: &[],
    },
    ShortcutDef {
        category: "聊天",
        title: "复制为 Markdown",
        desc: "将当前聊天复制为 Markdown",
        keys: &[],
    },
    ShortcutDef {
        category: "聊天",
        title: "复制最后一个代码块",
        desc: "复制当前聊天中助手提供的最后一个代码块",
        keys: &["⇧⌘;"],
    },
    ShortcutDef {
        category: "聊天",
        title: "复制深层链接",
        desc: "复制当前聊天的深度链接",
        keys: &["⌥⌘L"],
    },
    ShortcutDef {
        category: "聊天",
        title: "重命名聊天",
        desc: "重命名当前聊天",
        keys: &["⌥⌘R"],
    },
    ShortcutDef {
        category: "聊天",
        title: "切换置顶状态",
        desc: "置顶或取消置顶当前聊天",
        keys: &["⌥⌘P"],
    },
    ShortcutDef {
        category: "聊天",
        title: "标记为未读",
        desc: "将当前聊天标记为未读",
        keys: &["⇧⌘U"],
    },
    ShortcutDef {
        category: "聊天",
        title: "全部标为已读",
        desc: "将所有聊天和定时任务更新标记为已读",
        keys: &["⇧Esc"],
    },
    ShortcutDef {
        category: "聊天",
        title: "归档聊天",
        desc: "归档当前聊天",
        keys: &["⇧⌘A"],
    },
    ShortcutDef {
        category: "聊天",
        title: "删除聊天",
        desc: "确认是否要删除当前聊天",
        keys: &[],
    },
    ShortcutDef {
        category: "聊天",
        title: "选择推理强度",
        desc: "打开编辑器中的模型推理强度设置",
        keys: &["⌃⇧M"],
    },
    ShortcutDef {
        category: "聊天",
        title: "循环切换推理强度",
        desc: "循环切换编辑器推理强度选项",
        keys: &[],
    },
    ShortcutDef {
        category: "聊天",
        title: "提高推理强度",
        desc: "提高当前编辑器推理强度",
        keys: &[],
    },
    ShortcutDef {
        category: "聊天",
        title: "降低推理强度",
        desc: "降低当前编辑器推理强度",
        keys: &[],
    },
    ShortcutDef {
        category: "聊天",
        title: "打开最近使用的模型",
        desc: "打开最近使用的模型、推理强度和速度配置组合",
        keys: &["⌃⌘M"],
    },
    ShortcutDef {
        category: "聊天",
        title: "循环切换速度",
        desc: "循环切换可用速度：标准、快速和超快",
        keys: &[],
    },
    ShortcutDef {
        category: "聊天",
        title: "切换计划模式",
        desc: "在当前编辑器中开启或关闭计划模式",
        keys: &[],
    },
    ShortcutDef {
        category: "聊天",
        title: "打开项目选择器",
        desc: "打开编辑器项目选择器",
        keys: &["⌥⇧⌘O"],
    },
    ShortcutDef {
        category: "聊天",
        title: "打开环境选择器",
        desc: "打开编辑框中的环境选择器",
        keys: &["⌥⇧⌘E"],
    },
    ShortcutDef {
        category: "聊天",
        title: "批准请求",
        desc: "批准当前请求",
        keys: &["⏎"],
    },
    ShortcutDef {
        category: "聊天",
        title: "拒绝请求",
        desc: "拒绝当前请求",
        keys: &["Esc"],
    },
    // 语音 (3)
    ShortcutDef {
        category: "语音",
        title: "全局按住听写",
        desc: "按住即可听写，松开结束。连按两次即可免提听写，再按一次结束。",
        keys: &[],
    },
    ShortcutDef {
        category: "语音",
        title: "全局点按听写",
        desc: "按一次开始，再按一次结束",
        keys: &[],
    },
    ShortcutDef {
        category: "语音",
        title: "切换聊天输入框内的语音输入状态",
        desc: "在聊天输入框中开始或停止语音输入",
        keys: &["⇧⌘D"],
    },
    // 助手 (2)
    ShortcutDef {
        category: "助手",
        title: "打开你的快捷助手",
        desc: "打开你与快捷助手的对话",
        keys: &["⌘."],
    },
    ShortcutDef {
        category: "助手",
        title: "重置快捷助手",
        desc: "确认重置你的快捷助手会话",
        keys: &[],
    },
    // 导航 (31)
    ShortcutDef {
        category: "导航",
        title: "显示/隐藏侧边栏",
        desc: "显示或隐藏侧边栏",
        keys: &["⇧⌘S", "⌘B"],
    },
    ShortcutDef {
        category: "导航",
        title: "打开命令菜单",
        desc: "打开命令菜单",
        keys: &["⌘K", "⇧⌘P"],
    },
    ShortcutDef {
        category: "导航",
        title: "返回",
        desc: "在导航历史记录中返回",
        keys: &["⌘[", "Mouse Back"],
    },
    ShortcutDef {
        category: "导航",
        title: "前进",
        desc: "在导航历史记录中前进",
        keys: &["⌘]", "Mouse Forward"],
    },
    ShortcutDef {
        category: "导航",
        title: "新建标签页",
        desc: "打开新标签页",
        keys: &["⌘T"],
    },
    ShortcutDef {
        category: "导航",
        title: "关闭标签页",
        desc: "关闭当前标签页",
        keys: &["⌘W"],
    },
    ShortcutDef {
        category: "导航",
        title: "关闭其他标签页",
        desc: "关闭除当前标签页外的所有标签页",
        keys: &["⌥⌘W"],
    },
    ShortcutDef {
        category: "导航",
        title: "下一个标签页",
        desc: "切换到下一个标签页",
        keys: &["⇧⌘]", "⌃Tab"],
    },
    ShortcutDef {
        category: "导航",
        title: "上一个标签页",
        desc: "切换到上一个标签页",
        keys: &["⇧⌘[", "⌃⇧Tab"],
    },
    ShortcutDef {
        category: "导航",
        title: "下一个侧边栏项目",
        desc: "切换到下一个侧边栏项目",
        keys: &["⌥⌘]", "⌥⌘→"],
    },
    ShortcutDef {
        category: "导航",
        title: "上一个侧边栏项目",
        desc: "切换到上一个侧边栏项目",
        keys: &["⌥⌘[", "⌥⌘←"],
    },
    ShortcutDef {
        category: "导航",
        title: "新建窗口",
        desc: "打开新窗口",
        keys: &[],
    },
    ShortcutDef {
        category: "导航",
        title: "关闭",
        desc: "关闭活动窗口",
        keys: &["⌘W"],
    },
    ShortcutDef {
        category: "导航",
        title: "在聊天和标签页之间切换",
        desc: "在完整视图下切换聊天与标签页，或在分屏视图下显示或隐藏标签页",
        keys: &["⌥⌘B"],
    },
    ShortcutDef {
        category: "导航",
        title: "聚焦主聊天输入框",
        desc: "将键盘焦点移至主聊天输入框",
        keys: &[],
    },
    ShortcutDef {
        category: "导航",
        title: "聚焦侧边聊天",
        desc: "将键盘焦点移至已打开的侧边聊天输入框",
        keys: &[],
    },
    ShortcutDef {
        category: "导航",
        title: "切换聊天焦点",
        desc: "在主聊天和已打开的侧边聊天之间切换键盘焦点",
        keys: &["⌃/"],
    },
    ShortcutDef {
        category: "导航",
        title: "在新窗口中打开",
        desc: "在新窗口中打开当前聊天",
        keys: &[],
    },
    ShortcutDef {
        category: "导航",
        title: "重新打开已关闭的面板标签页",
        desc: "重新打开最近关闭的面板标签页",
        keys: &["⇧⌘T"],
    },
    ShortcutDef {
        category: "导航",
        title: "完整视图",
        desc: "进入或退出完整视图",
        keys: &["⇧⌘F"],
    },
    ShortcutDef {
        category: "导航",
        title: "循环切换工作空间布局",
        desc: "从完整视图切换到分屏视图、隐藏标签页，或在聊天旁显示标签页",
        keys: &["⇧⌘B"],
    },
    ShortcutDef {
        category: "导航",
        title: "切换摘要面板固定状态",
        desc: "显示或隐藏已固定的摘要",
        keys: &[],
    },
    ShortcutDef {
        category: "导航",
        title: "下一个需关注的聊天",
        desc: "切换到下一个等待输入或有未读活动的聊天",
        keys: &["⌥⌘A"],
    },
    ShortcutDef {
        category: "导航",
        title: "切换活动视图",
        desc: "开启或关闭侧边栏活动视图",
        keys: &["⌥⌘U"],
    },
    ShortcutDef {
        category: "导航",
        title: "下一个最近查看的聊天",
        desc: "切换到下一个最近已查看的聊天",
        keys: &[],
    },
    ShortcutDef {
        category: "导航",
        title: "上一个最近查看的聊天",
        desc: "切换到上一个最近已查看的聊天",
        keys: &[],
    },
    ShortcutDef {
        category: "导航",
        title: "切换聊天…",
        desc: "搜索并切换到聊天",
        keys: &[],
    },
    ShortcutDef {
        category: "导航",
        title: "切换聊天（上一个）…",
        desc: "打开聊天选择器并反向循环切换聊天",
        keys: &[],
    },
    ShortcutDef {
        category: "导航",
        title: "切换到聊天",
        desc: "切换到聊天视图",
        keys: &[],
    },
    ShortcutDef {
        category: "导航",
        title: "切换到 Claw Code",
        desc: "切换到 Claw Code 视图",
        keys: &[],
    },
    ShortcutDef {
        category: "导航",
        title: "切换到工作",
        desc: "切换到工作视图",
        keys: &[],
    },
    // 浏览器 (7)
    ShortcutDef {
        category: "浏览器",
        title: "聚焦浏览器地址栏",
        desc: "聚焦应用内浏览器地址栏",
        keys: &["⌘L"],
    },
    ShortcutDef {
        category: "浏览器",
        title: "浏览器返回",
        desc: "在浏览器历史记录中返回上一页",
        keys: &["⌘←"],
    },
    ShortcutDef {
        category: "浏览器",
        title: "浏览器前进",
        desc: "在浏览器历史记录中前进",
        keys: &["⌘→"],
    },
    ShortcutDef {
        category: "浏览器",
        title: "重新加载浏览器页面",
        desc: "重新加载当前浏览器页面",
        keys: &["⌘R"],
    },
    ShortcutDef {
        category: "浏览器",
        title: "强制重新加载浏览器页面",
        desc: "强制重新加载当前浏览器页面",
        keys: &["⇧⌘R"],
    },
    ShortcutDef {
        category: "浏览器",
        title: "将页面加入书签",
        desc: "将当前浏览器页面保存为书签，或编辑其书签信息",
        keys: &["⌘D"],
    },
    ShortcutDef {
        category: "浏览器",
        title: "切换标注模式",
        desc: "在浏览器中进入或退出标注模式",
        keys: &["⇧⌘."],
    },
    // 文档 (20)
    ShortcutDef {
        category: "文档",
        title: "发送批注",
        desc: "发送当前聚焦的工件中的待处理批注",
        keys: &["⌘⏎"],
    },
    ShortcutDef {
        category: "文档",
        title: "将焦点移至内容控件",
        desc: "将键盘焦点从页面编辑器移至当前内容的控件",
        keys: &["⇧F10"],
    },
    ShortcutDef {
        category: "文档",
        title: "新建私密页面",
        desc: "创建新的私密页面",
        keys: &[],
    },
    ShortcutDef {
        category: "文档",
        title: "复制文档链接",
        desc: "将当前文档的链接复制到剪贴板",
        keys: &["⌘L"],
    },
    ShortcutDef {
        category: "文档",
        title: "项目符号列表",
        desc: "将所选页面文本设置为项目符号列表",
        keys: &["⌥⌘5", "⇧⌘8"],
    },
    ShortcutDef {
        category: "文档",
        title: "编号列表",
        desc: "将所选页面文本设置为编号列表",
        keys: &["⌥⌘4", "⇧⌘9"],
    },
    ShortcutDef {
        category: "文档",
        title: "核对清单",
        desc: "切换所选页面文本的核对清单格式",
        keys: &["⌥⌘6"],
    },
    ShortcutDef {
        category: "文档",
        title: "复制演示文稿中选中的对象",
        desc: "复制当前幻灯片上选中的对象",
        keys: &["⌘D"],
    },
    ShortcutDef {
        category: "文档",
        title: "工件：便签",
        desc: "在画布上放置便签",
        keys: &["N"],
    },
    ShortcutDef {
        category: "文档",
        title: "工件：箭头",
        desc: "在画布、幻灯片或电子表格中添加箭头",
        keys: &["A"],
    },
    ShortcutDef {
        category: "文档",
        title: "工件：矩形",
        desc: "在画布、幻灯片或电子表格中添加矩形",
        keys: &["R"],
    },
    ShortcutDef {
        category: "文档",
        title: "工件：平移",
        desc: "平移工件视图",
        keys: &["H"],
    },
    ShortcutDef {
        category: "文档",
        title: "工件：文本",
        desc: "在画布、幻灯片或电子表格中添加文本",
        keys: &["T"],
    },
    ShortcutDef {
        category: "文档",
        title: "工件：选择",
        desc: "选择并移动工件元素",
        keys: &["V"],
    },
    ShortcutDef {
        category: "文档",
        title: "工件：圆形",
        desc: "在画布、幻灯片或电子表格中添加圆形和椭圆形",
        keys: &["O"],
    },
    ShortcutDef {
        category: "文档",
        title: "工件：直线",
        desc: "在画布、幻灯片或电子表格中添加线条",
        keys: &["L"],
    },
    ShortcutDef {
        category: "文档",
        title: "画布：询问助手",
        desc: "在指针位置打开画布提示词框",
        keys: &["/", "⇧?"],
    },
    ShortcutDef {
        category: "文档",
        title: "添加或编辑工作表中的链接",
        desc: "在当前选中的电子表格单元格中添加或编辑链接",
        keys: &[],
    },
    ShortcutDef {
        category: "文档",
        title: "添加或编辑幻灯片链接",
        desc: "为当前选中的幻灯片内容添加或编辑链接",
        keys: &["⌘K"],
    },
    ShortcutDef {
        category: "文档",
        title: "添加页面评论",
        desc: "为选中的页面内容或光标所在位置的字词添加评论",
        keys: &["⌥⌘M"],
    },
    // 编程 (29)
    ShortcutDef {
        category: "编程",
        title: "打开终端",
        desc: "打开终端面板",
        keys: &["⌃`", "⌘J"],
    },
    ShortcutDef {
        category: "编程",
        title: "打开“变更”选项卡",
        desc: "切换到 Git 变更面板",
        keys: &["⌃⇧G"],
    },
    ShortcutDef {
        category: "编程",
        title: "显示/隐藏“变更”面板",
        desc: "在当前基于 Git 的聊天中显示或隐藏“变更”面板",
        keys: &[],
    },
    ShortcutDef {
        category: "编程",
        title: "搜索文件…",
        desc: "按名称快速检索项目文件",
        keys: &["⌘P"],
    },
    ShortcutDef {
        category: "编程",
        title: "显示/隐藏导航面板",
        desc: "显示或隐藏页面导航或代码查看器中的文件树",
        keys: &["⇧⌘E"],
    },
    ShortcutDef {
        category: "编程",
        title: "在文件导航中后退",
        desc: "返回上一个文件位置",
        keys: &["⌃-"],
    },
    ShortcutDef {
        category: "编程",
        title: "在文件导航中前进",
        desc: "返回下一个文件位置",
        keys: &["⌃⇧-"],
    },
    ShortcutDef {
        category: "编程",
        title: "转到定义",
        desc: "打开所选文件符号的定义",
        keys: &["F12"],
    },
    ShortcutDef {
        category: "编程",
        title: "查找引用",
        desc: "查找所选文件符号的引用",
        keys: &["⇧F12"],
    },
    ShortcutDef {
        category: "编程",
        title: "转到行",
        desc: "转到当前文件中的某一行",
        keys: &["⌘L"],
    },
    ShortcutDef {
        category: "编程",
        title: "提交或推送",
        desc: "打开提交或推送选项",
        keys: &[],
    },
    ShortcutDef {
        category: "编程",
        title: "创建分支",
        desc: "打开分支创建选项",
        keys: &[],
    },
    ShortcutDef {
        category: "编程",
        title: "创建草稿 PR",
        desc: "打开草稿 Pull Request 创建选项",
        keys: &[],
    },
    ShortcutDef {
        category: "编程",
        title: "创建 PR",
        desc: "打开 Pull Request 创建选项",
        keys: &[],
    },
    ShortcutDef {
        category: "编程",
        title: "在 GitHub 上打开 PR",
        desc: "打开与当前聊天关联的 Pull Request",
        keys: &[],
    },
    ShortcutDef {
        category: "编程",
        title: "合并 PR",
        desc: "打开 Pull Request 合并选项",
        keys: &[],
    },
    ShortcutDef {
        category: "编程",
        title: "在主机间循环切换",
        desc: "在此电脑和可用的远程电脑之间循环切换新聊天所用的主机",
        keys: &[],
    },
    ShortcutDef {
        category: "编程",
        title: "切换本地/工作树",
        desc: "在本地与新工作树之间切换当前编辑器",
        keys: &[],
    },
    ShortcutDef {
        category: "编程",
        title: "复制工作目录",
        desc: "复制当前聊天的工作目录",
        keys: &["⇧⌘C", "⌥⇧⌘C"],
    },
    ShortcutDef {
        category: "编程",
        title: "从 Prism 导入…",
        desc: "编辑并编译 Prism 项目的本地副本",
        keys: &[],
    },
    ShortcutDef {
        category: "编程",
        title: "环境操作 1",
        desc: "执行此快捷槽位中的环境操作",
        keys: &[],
    },
    ShortcutDef {
        category: "编程",
        title: "环境操作 2",
        desc: "执行此快捷槽位中的环境操作",
        keys: &[],
    },
    ShortcutDef {
        category: "编程",
        title: "环境操作 3",
        desc: "执行此快捷槽位中的环境操作",
        keys: &[],
    },
    ShortcutDef {
        category: "编程",
        title: "环境操作 4",
        desc: "执行此快捷槽位中的环境操作",
        keys: &[],
    },
    ShortcutDef {
        category: "编程",
        title: "环境操作 5",
        desc: "执行此快捷槽位中的环境操作",
        keys: &[],
    },
    ShortcutDef {
        category: "编程",
        title: "环境操作 6",
        desc: "执行此快捷槽位中的环境操作",
        keys: &[],
    },
    ShortcutDef {
        category: "编程",
        title: "环境操作 7",
        desc: "执行此快捷槽位中的环境操作",
        keys: &[],
    },
    ShortcutDef {
        category: "编程",
        title: "环境操作 8",
        desc: "执行此快捷槽位中的环境操作",
        keys: &[],
    },
    ShortcutDef {
        category: "编程",
        title: "环境操作 9",
        desc: "执行此快捷槽位中的环境操作",
        keys: &[],
    },
    // 其他 (19)
    ShortcutDef {
        category: "其他",
        title: "撤销上一步操作",
        desc: "撤销最近的应用操作",
        keys: &["⌘Z"],
    },
    ShortcutDef {
        category: "其他",
        title: "重做上一步操作",
        desc: "重做最近撤销的应用操作",
        keys: &["⇧⌘Z"],
    },
    ShortcutDef {
        category: "其他",
        title: "新建项目",
        desc: "创建项目",
        keys: &[],
    },
    ShortcutDef {
        category: "其他",
        title: "打开文件夹",
        desc: "将本地项目添加到应用",
        keys: &["⌘O"],
    },
    ShortcutDef {
        category: "其他",
        title: "前往技能",
        desc: "浏览已安装和推荐的技能",
        keys: &[],
    },
    ShortcutDef {
        category: "其他",
        title: "强制重新加载技能",
        desc: "刷新当前上下文的技能目录",
        keys: &[],
    },
    ShortcutDef {
        category: "其他",
        title: "打开控制窗口",
        desc: "打开语音聊天控制窗口",
        keys: &[],
    },
    ShortcutDef {
        category: "其他",
        title: "反馈",
        desc: "发送产品反馈",
        keys: &[],
    },
    ShortcutDef {
        category: "其他",
        title: "管理定时任务",
        desc: "打开定时任务列表",
        keys: &[],
    },
    ShortcutDef {
        category: "其他",
        title: "截取所选区域并添加到当前聊天",
        desc: "选择屏幕区域，并将截图附加到当前聊天，但不发送",
        keys: &["⌃⇧4"],
    },
    ShortcutDef {
        category: "其他",
        title: "截取所选区域并添加到新聊天",
        desc: "选择屏幕区域，并将截图附加到新聊天，但不发送",
        keys: &["⌃⌥⇧4"],
    },
    ShortcutDef {
        category: "其他",
        title: "开始跟踪记录",
        desc: "开始或停止跟踪记录",
        keys: &[],
    },
    ShortcutDef {
        category: "其他",
        title: "退出登录",
        desc: "退出当前登录状态",
        keys: &[],
    },
    ShortcutDef {
        category: "其他",
        title: "显示迷你界面",
        desc: "在任意位置显示迷你界面",
        keys: &[],
    },
    ShortcutDef {
        category: "其他",
        title: "设置",
        desc: "打开设置",
        keys: &["⌘,"],
    },
    ShortcutDef {
        category: "其他",
        title: "打开键盘快捷键设置",
        desc: "自定义键盘快捷键",
        keys: &[],
    },
    ShortcutDef {
        category: "其他",
        title: "显示键盘快捷键",
        desc: "打开键盘快捷键速查表",
        keys: &["⌘/"],
    },
    ShortcutDef {
        category: "其他",
        title: "从其他 AI 应用导入",
        desc: "导入其他应用配置和聊天",
        keys: &[],
    },
    ShortcutDef {
        category: "其他",
        title: "MCP",
        desc: "配置 MCP 服务器",
        keys: &[],
    },
];

#[derive(Debug, Clone, Copy)]
pub struct CompanionDef {
    pub id: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub color: (u8, u8, u8),
}

pub const COMPANIONS: &[CompanionDef] = &[
    CompanionDef {
        id: "none",
        name: "无",
        desc: "轻量级极简模式",
        color: (160, 160, 170),
    },
    CompanionDef {
        id: "claw",
        name: "Claw",
        desc: "经典红甲终端像素伙伴",
        color: (220, 53, 47),
    },
    CompanionDef {
        id: "dewey",
        name: "Dewey",
        desc: "适合专注开发的沉静伙伴",
        color: (99, 102, 241),
    },
    CompanionDef {
        id: "fireball",
        name: "Fireball",
        desc: "高频迭代的热情能量体",
        color: (239, 68, 68),
    },
    CompanionDef {
        id: "hoots",
        name: "Hoots",
        desc: "目光敏锐的夜间猫头鹰",
        color: (161, 98, 7),
    },
    CompanionDef {
        id: "rocky",
        name: "Rocky",
        desc: "面对巨型 diff 的稳重石块",
        color: (100, 116, 139),
    },
    CompanionDef {
        id: "seedy",
        name: "Seedy",
        desc: "孕育新想法的嫩绿幼芽",
        color: (22, 163, 74),
    },
    CompanionDef {
        id: "stacky",
        name: "Stacky",
        desc: "均衡堆叠的深度工作伙伴",
        color: (14, 165, 233),
    },
    CompanionDef {
        id: "bsod",
        name: "BSOD",
        desc: "迷你蓝屏小精灵",
        color: (29, 78, 216),
    },
    CompanionDef {
        id: "null",
        name: "Null Signal",
        desc: "来自虚空的安静信号",
        color: (39, 39, 42),
    },
];

#[derive(Debug, Clone, Default)]
pub struct StorageStats {
    pub total_bytes: u64,
    pub chats_bytes: u64,
    pub plugins_bytes: u64,
    pub other_bytes: u64,
    pub root_path: String,
    pub session_files: usize,
}

fn dir_size(path: &Path) -> (u64, usize) {
    let mut bytes = 0_u64;
    let mut count = 0_usize;
    let Ok(rd) = fs::read_dir(path) else {
        return (0, 0);
    };
    for ent in rd.flatten() {
        let p = ent.path();
        if let Ok(md) = ent.metadata() {
            if md.is_dir() {
                let (b, c) = dir_size(&p);
                bytes = bytes.saturating_add(b);
                count = count.saturating_add(c);
            } else {
                bytes = bytes.saturating_add(md.len());
                count = count.saturating_add(1);
            }
        }
    }
    (bytes, count)
}

#[must_use]
pub fn scan_claw_storage() -> StorageStats {
    let root = home_dir().join(".claw");
    let (chats_bytes, session_files) = dir_size(&root.join("sessions"));
    let (plugins_bytes, _) = dir_size(&root.join("plugins"));
    let (total_bytes, _) = dir_size(&root);
    let other_bytes = total_bytes.saturating_sub(chats_bytes.saturating_add(plugins_bytes));
    StorageStats {
        total_bytes,
        chats_bytes,
        plugins_bytes,
        other_bytes,
        root_path: root.display().to_string(),
        session_files,
    }
}

#[must_use]
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if bytes == 0 {
        "0 字节".to_owned()
    } else if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} 字节")
    }
}

#[derive(Debug, Clone)]
pub struct DiscoveredHook {
    pub source: String,
    pub path: String,
    pub event: String,
    pub command: String,
}

fn read_hooks_from_file(source: &str, path: &Path, out: &mut Vec<DiscoveredHook>) {
    let Ok(bytes) = fs::read(path) else {
        return;
    };
    let Ok(val) = serde_json::from_slice::<Value>(&bytes) else {
        return;
    };
    let Some(hooks) = val.get("hooks").and_then(Value::as_object) else {
        return;
    };
    for (event, entry) in hooks {
        let mut pushed = false;
        if let Some(arr) = entry.as_array() {
            for item in arr {
                let cmd = item
                    .as_str()
                    .or_else(|| item.get("command").and_then(Value::as_str))
                    .map(str::to_owned);
                if let Some(c) = cmd {
                    out.push(DiscoveredHook {
                        source: source.to_owned(),
                        path: path.display().to_string(),
                        event: event.clone(),
                        command: c,
                    });
                    pushed = true;
                }
            }
        }
        if !pushed {
            out.push(DiscoveredHook {
                source: source.to_owned(),
                path: path.display().to_string(),
                event: event.clone(),
                command: entry.to_string(),
            });
        }
    }
}

#[must_use]
pub fn scan_claw_hooks(cwd: &str) -> Vec<DiscoveredHook> {
    let mut out = Vec::new();
    let user_cfg = home_dir().join(".claw/settings.json");
    read_hooks_from_file("用户配置", &user_cfg, &mut out);
    if !cwd.is_empty() {
        let proj_cfg = Path::new(cwd).join(".claw/settings.json");
        if proj_cfg != user_cfg {
            read_hooks_from_file("项目配置", &proj_cfg, &mut out);
        }
    }
    out
}

#[derive(Debug, Clone)]
pub struct ProviderEnvStatus {
    pub name: &'static str,
    pub subtitle: &'static str,
    pub configured: bool,
    pub detail: String,
}

/// Checks only presence (never secret values) of known provider env vars.
#[must_use]
pub fn detect_provider_envs() -> Vec<ProviderEnvStatus> {
    let present = |k: &str| std::env::var(k).ok().is_some_and(|v| !v.trim().is_empty());
    let non_secret = |k: &str| {
        std::env::var(k)
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_default()
    };
    vec![
        ProviderEnvStatus {
            name: "Anthropic",
            subtitle: "内置提供商 · ANTHROPIC_API_KEY",
            configured: present("ANTHROPIC_API_KEY"),
            detail: if present("ANTHROPIC_API_KEY") {
                "环境变量已配置".to_owned()
            } else {
                "未设置".to_owned()
            },
        },
        ProviderEnvStatus {
            name: "OpenAI",
            subtitle: "内置提供商 · OPENAI_API_KEY",
            configured: present("OPENAI_API_KEY"),
            detail: {
                let base = non_secret("OPENAI_BASE_URL");
                if present("OPENAI_API_KEY") && !base.is_empty() {
                    format!("已配置 · {base}")
                } else if present("OPENAI_API_KEY") {
                    "环境变量已配置".to_owned()
                } else if !base.is_empty() {
                    base
                } else {
                    "未设置".to_owned()
                }
            },
        },
        ProviderEnvStatus {
            name: "Ollama",
            subtitle: "本地模型 · OLLAMA_HOST",
            configured: present("OLLAMA_HOST"),
            detail: if present("OLLAMA_HOST") {
                non_secret("OLLAMA_HOST")
            } else {
                "默认 http://127.0.0.1:11434".to_owned()
            },
        },
        ProviderEnvStatus {
            name: "xAI / Grok",
            subtitle: "兼容提供商 · XAI_API_KEY",
            configured: present("XAI_API_KEY"),
            detail: if present("XAI_API_KEY") {
                "环境变量已配置".to_owned()
            } else {
                "未设置".to_owned()
            },
        },
        ProviderEnvStatus {
            name: "DashScope / Qwen",
            subtitle: "兼容提供商 · DASHSCOPE_API_KEY",
            configured: present("DASHSCOPE_API_KEY"),
            detail: if present("DASHSCOPE_API_KEY") {
                "环境变量已配置".to_owned()
            } else {
                "未设置".to_owned()
            },
        },
    ]
}

#[derive(Debug, Clone)]
pub struct WorktreeEntry {
    pub path: String,
    pub branch: String,
    pub head: String,
}

#[must_use]
pub fn list_git_worktrees(cwd: &str) -> Vec<WorktreeEntry> {
    if cwd.is_empty() || !Path::new(cwd).is_dir() {
        return Vec::new();
    }
    let Ok(out) = Command::new("git")
        .args(["worktree", "list", "--porcelain"])
        .current_dir(cwd)
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut list = Vec::new();
    let mut cur_path = String::new();
    let mut cur_branch = String::new();
    let mut cur_head = String::new();
    let flush = |p: &mut String, b: &mut String, h: &mut String, out: &mut Vec<WorktreeEntry>| {
        if !p.is_empty() {
            out.push(WorktreeEntry {
                path: std::mem::take(p),
                branch: std::mem::take(b),
                head: std::mem::take(h),
            });
        }
    };
    for line in text.lines() {
        if line.is_empty() {
            flush(&mut cur_path, &mut cur_branch, &mut cur_head, &mut list);
        } else if let Some(rest) = line.strip_prefix("worktree ") {
            cur_path = rest.to_owned();
        } else if let Some(rest) = line.strip_prefix("HEAD ") {
            cur_head = rest.chars().take(7).collect();
        } else if let Some(rest) = line.strip_prefix("branch ") {
            cur_branch = rest.strip_prefix("refs/heads/").unwrap_or(rest).to_owned();
        }
    }
    flush(&mut cur_path, &mut cur_branch, &mut cur_head, &mut list);
    list
}

#[must_use]
pub fn parse_hex_rgb(s: &str) -> Option<(u8, u8, u8)> {
    let clean = s.trim().trim_start_matches('#');
    if clean.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&clean[0..2], 16).ok()?;
    let g = u8::from_str_radix(&clean[2..4], 16).ok()?;
    let b = u8::from_str_radix(&clean[4..6], 16).ok()?;
    Some((r, g, b))
}

#[must_use]
pub fn load_json_object(path: &Path) -> serde_json::Map<String, Value> {
    fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

pub fn save_json_object(path: &Path, obj: &serde_json::Map<String, Value>) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let bytes =
        serde_json::to_vec_pretty(&Value::Object(obj.clone())).map_err(|e| e.to_string())?;
    fs::write(path, bytes).map_err(|e| e.to_string())
}

pub fn upsert_claw_hook(path: &Path, event: &str, command: &str) -> Result<(), String> {
    let ev = event.trim();
    let cmd = command.trim();
    if ev.is_empty() || cmd.is_empty() {
        return Err("事件名与命令不能为空".to_owned());
    }
    let mut obj = load_json_object(path);
    let hooks = obj
        .entry("hooks".to_owned())
        .or_insert_with(|| Value::Object(serde_json::Map::new()));
    let Some(hmap) = hooks.as_object_mut() else {
        return Err("settings.json 的 hooks 字段不是对象".to_owned());
    };
    let arr = hmap
        .entry(ev.to_owned())
        .or_insert_with(|| Value::Array(Vec::new()));
    if let Some(list) = arr.as_array_mut() {
        list.push(serde_json::json!({ "command": cmd }));
    } else {
        *arr = Value::Array(vec![serde_json::json!({ "command": cmd })]);
    }
    save_json_object(path, &obj)
}

pub fn remove_claw_hook(path: &Path, event: &str, command: &str) -> Result<(), String> {
    let mut obj = load_json_object(path);
    if let Some(hmap) = obj.get_mut("hooks").and_then(Value::as_object_mut)
        && let Some(list) = hmap.get_mut(event).and_then(Value::as_array_mut)
    {
        list.retain(|item| {
            let c = item
                .as_str()
                .or_else(|| item.get("command").and_then(Value::as_str))
                .unwrap_or("");
            c != command
        });
        if list.is_empty() {
            hmap.remove(event);
        }
    }
    save_json_object(path, &obj)
}

#[derive(Debug, Clone)]
pub struct DiscoveredMcpServer {
    pub source: String,
    pub path: String,
    pub name: String,
    pub command: String,
}

fn read_mcp_from_file(source: &str, path: &Path, out: &mut Vec<DiscoveredMcpServer>) {
    let obj = load_json_object(path);
    let Some(servers) = obj.get("mcpServers").and_then(Value::as_object) else {
        return;
    };
    for (name, val) in servers {
        let cmd = val
            .get("command")
            .and_then(Value::as_str)
            .or_else(|| val.get("url").and_then(Value::as_str))
            .unwrap_or("")
            .to_owned();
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
        let full = if args.is_empty() {
            cmd
        } else {
            format!("{cmd} {args}")
        };
        out.push(DiscoveredMcpServer {
            source: source.to_owned(),
            path: path.display().to_string(),
            name: name.clone(),
            command: full,
        });
    }
}

#[must_use]
pub fn scan_claw_mcp_servers(cwd: &str) -> Vec<DiscoveredMcpServer> {
    let mut out = Vec::new();
    let user_cfg = home_dir().join(".claw/settings.json");
    read_mcp_from_file("用户配置", &user_cfg, &mut out);
    if !cwd.is_empty() {
        let proj_cfg = Path::new(cwd).join(".claw/settings.json");
        if proj_cfg != user_cfg {
            read_mcp_from_file("项目配置", &proj_cfg, &mut out);
        }
    }
    out
}

pub fn upsert_claw_mcp_server(path: &Path, name: &str, command_line: &str) -> Result<(), String> {
    let n = name.trim();
    let mut parts = command_line.split_whitespace();
    let Some(cmd) = parts.next() else {
        return Err("命令或 URL 不能为空".to_owned());
    };
    if n.is_empty() {
        return Err("MCP 名称不能为空".to_owned());
    }
    let args: Vec<&str> = parts.collect();
    let mut obj = load_json_object(path);
    let entry = obj
        .entry("mcpServers".to_owned())
        .or_insert_with(|| Value::Object(serde_json::Map::new()));
    let Some(smap) = entry.as_object_mut() else {
        return Err("mcpServers 字段不是对象".to_owned());
    };
    if cmd.starts_with("http://") || cmd.starts_with("https://") {
        smap.insert(n.to_owned(), serde_json::json!({ "url": cmd }));
    } else {
        smap.insert(
            n.to_owned(),
            serde_json::json!({ "command": cmd, "args": args }),
        );
    }
    save_json_object(path, &obj)
}

pub fn remove_claw_mcp_server(path: &Path, name: &str) -> Result<(), String> {
    let mut obj = load_json_object(path);
    if let Some(smap) = obj.get_mut("mcpServers").and_then(Value::as_object_mut) {
        smap.remove(name);
    }
    save_json_object(path, &obj)
}

/// Bounded 2-second HTTP health probe against `<base_url>/models` (never sends secrets).
pub fn probe_provider_health(base_url: &str) -> Result<String, String> {
    let clean = base_url.trim().trim_end_matches('/');
    if !(clean.starts_with("http://") || clean.starts_with("https://")) {
        return Err("无效 URL".to_owned());
    }
    let target = if clean.ends_with("/models") {
        clean.to_owned()
    } else {
        format!("{clean}/models")
    };
    let out = Command::new("/usr/bin/curl")
        .args([
            "-sS",
            "-m",
            "2",
            "-o",
            "/dev/null",
            "-w",
            "%{http_code}",
            &target,
        ])
        .output()
        .map_err(|e| e.to_string())?;
    let code = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if out.status.success() && code != "000" {
        Ok(format!("可达 · HTTP {code}"))
    } else {
        Err("离线 / 连接超时".to_owned())
    }
}

pub fn create_git_worktree(cwd: &str, root_dir: &str, branch: &str) -> Result<String, String> {
    let br = branch.trim();
    if cwd.is_empty() || !Path::new(cwd).is_dir() {
        return Err("当前工作目录无效".to_owned());
    }
    if br.is_empty() {
        return Err("分支名不能为空".to_owned());
    }
    let base = if root_dir.trim().is_empty() {
        home_dir().join(".claw/worktrees")
    } else {
        PathBuf::from(root_dir.trim())
    };
    fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    let safe_dir = br.replace(['/', ' ', '\\'], "-");
    let wt_path = base.join(safe_dir);
    let out = Command::new("git")
        .args(["worktree", "add", "-b", br])
        .arg(&wt_path)
        .current_dir(cwd)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(wt_path.display().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
    }
}

pub fn remove_git_worktree(cwd: &str, wt_path: &str) -> Result<(), String> {
    let out = Command::new("git")
        .args(["worktree", "remove", wt_path])
        .current_dir(cwd)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
    }
}

#[must_use]
pub fn detect_git_repo_info(cwd: &str) -> (String, String) {
    if cwd.is_empty() || !Path::new(cwd).is_dir() {
        return (String::new(), String::new());
    }
    let branch = Command::new("git")
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .current_dir(cwd)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let remote = Command::new("git")
        .args(["remote", "get-url", "origin"])
        .current_dir(cwd)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    (branch, remote)
}

pub fn export_claw_backup() -> Result<PathBuf, String> {
    let root = home_dir().join(".claw");
    let mut bundle = serde_json::Map::new();
    for file in [
        "gui-prefs.json",
        "gui-sessions.json",
        "codex-settings.json",
        "settings.json",
    ] {
        let p = root.join(file);
        if let Ok(bytes) = fs::read(&p)
            && let Ok(val) = serde_json::from_slice::<Value>(&bytes)
        {
            bundle.insert(file.to_owned(), val);
        }
    }
    let out_path = home_dir().join("Downloads/claw-backup.json");
    save_json_object(&out_path, &bundle)?;
    Ok(out_path)
}

#[must_use]
pub fn read_agents_md(cwd: &str) -> (PathBuf, String) {
    let agents = Path::new(cwd).join("AGENTS.md");
    let claw = Path::new(cwd).join("CLAW.md");
    let claude = Path::new(cwd).join("CLAUDE.md");
    let path = if agents.is_file() {
        agents
    } else if claw.is_file() {
        claw
    } else if claude.is_file() {
        claude
    } else {
        agents
    };
    let text = fs::read_to_string(&path).unwrap_or_default();
    (path, text)
}

pub fn write_agents_md(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(path, content).map_err(|e| e.to_string())
}

#[derive(Debug, Clone, Default)]
pub struct MacosControlAppProfile {
    pub name: String,
    pub bundle_id: String,
    pub hits: u64,
    pub needs_enhanced_ax: bool,
    pub recommended_max_depth: u64,
}

#[derive(Debug, Clone, Default)]
pub struct MacosControlStatus {
    pub plugin_dir: PathBuf,
    pub driver_path: PathBuf,
    pub memory_path: PathBuf,
    pub version: String,
    pub driver_installed: bool,
    pub mcp_registered: bool,
    pub apps_count: usize,
    pub profiles_count: usize,
    pub elements_count: usize,
    pub workflows_count: usize,
    pub remembered_apps: Vec<MacosControlAppProfile>,
}

/// Inspects the installed `antigravity-macos-control` plugin, its `~/.claw/settings.json`
/// MCP registration, and non-sensitive stats/app profiles from `memory.json` (never reads typed text/URLs).
#[must_use]
pub fn scan_macos_control_status() -> MacosControlStatus {
    let home = home_dir();
    let plugin_dir = home.join(".gemini/config/plugins/antigravity-macos-control");
    let driver_path = plugin_dir.join("bin/antigravity-macos-driver");
    let memory_path =
        home.join("Library/Application Support/antigravity-macos-control/memory.json");
    let version = fs::read(plugin_dir.join("plugin.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v.get("version").and_then(Value::as_str).map(str::to_owned))
        .unwrap_or_else(|| "未检测".to_owned());
    let driver_installed = driver_path.is_file();
    let cfg = load_json_object(&home.join(".claw/settings.json"));
    let mcp_registered = cfg
        .get("mcpServers")
        .and_then(Value::as_object)
        .is_some_and(|m| m.contains_key("control"));

    let mut apps_count = 0_usize;
    let mut profiles_count = 0_usize;
    let mut elements_count = 0_usize;
    let mut workflows_count = 0_usize;
    let mut by_bundle: BTreeMap<String, MacosControlAppProfile> = BTreeMap::new();

    if let Ok(bytes) = fs::read(&memory_path)
        && let Ok(val) = serde_json::from_slice::<Value>(&bytes)
    {
        if let Some(apps) = val.get("apps").and_then(Value::as_object) {
            apps_count = apps.len();
            for item in apps.values() {
                let Some(bid) = item.get("bundle_id").and_then(Value::as_str) else {
                    continue;
                };
                let name = item
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or(bid)
                    .to_owned();
                let hits = item.get("hits").and_then(Value::as_u64).unwrap_or(0);
                let entry =
                    by_bundle
                        .entry(bid.to_owned())
                        .or_insert_with(|| MacosControlAppProfile {
                            name,
                            bundle_id: bid.to_owned(),
                            hits: 0,
                            needs_enhanced_ax: false,
                            recommended_max_depth: 0,
                        });
                entry.hits = entry.hits.max(hits);
            }
        }
        if let Some(profs) = val.get("profiles").and_then(Value::as_object) {
            profiles_count = profs.len();
            for (bid, p) in profs {
                let entry =
                    by_bundle
                        .entry(bid.clone())
                        .or_insert_with(|| MacosControlAppProfile {
                            name: p
                                .get("app")
                                .and_then(Value::as_str)
                                .unwrap_or(bid)
                                .to_owned(),
                            bundle_id: bid.clone(),
                            hits: 0,
                            needs_enhanced_ax: false,
                            recommended_max_depth: 0,
                        });
                entry.needs_enhanced_ax = p
                    .get("needs_enhanced_ax")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                entry.recommended_max_depth = p
                    .get("recommended_max_depth")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
            }
        }
        if let Some(els) = val.get("elements").and_then(Value::as_object) {
            elements_count = els.len();
        } else if let Some(els) = val.get("elements").and_then(Value::as_array) {
            elements_count = els.len();
        }
        if let Some(wfs) = val.get("workflows").and_then(Value::as_array) {
            workflows_count = wfs.len();
        } else if let Some(wfs) = val.get("workflows").and_then(Value::as_object) {
            workflows_count = wfs.len();
        }
    }

    let mut remembered_apps: Vec<MacosControlAppProfile> = by_bundle.into_values().collect();
    remembered_apps.sort_by(|a, b| b.hits.cmp(&a.hits).then_with(|| a.name.cmp(&b.name)));
    remembered_apps.truncate(12);

    MacosControlStatus {
        plugin_dir,
        driver_path,
        memory_path,
        version,
        driver_installed,
        mcp_registered,
        apps_count,
        profiles_count,
        elements_count,
        workflows_count,
        remembered_apps,
    }
}

pub fn set_macos_control_mcp_enabled(enabled: bool) -> Result<(), String> {
    let home = home_dir();
    let cfg_path = home.join(".claw/settings.json");
    let server_path =
        home.join(".gemini/config/plugins/antigravity-macos-control/server/mcp-server.mjs");
    if enabled {
        if !server_path.is_file() {
            return Err("未找到 antigravity-macos-control/server/mcp-server.mjs".to_owned());
        }
        let mut obj = load_json_object(&cfg_path);
        let servers = obj
            .entry("mcpServers".to_owned())
            .or_insert_with(|| Value::Object(serde_json::Map::new()));
        let Some(smap) = servers.as_object_mut() else {
            return Err("settings.json 的 mcpServers 字段不是对象".to_owned());
        };
        smap.insert(
            "control".to_owned(),
            serde_json::json!({
                "command": "node",
                "args": [server_path.display().to_string()],
                "timeoutSeconds": 60
            }),
        );
        save_json_object(&cfg_path, &obj)
    } else {
        remove_claw_mcp_server(&cfg_path, "control")
    }
}

pub fn run_macos_control_doctor() -> Result<String, String> {
    let plugin_dir = home_dir().join(".gemini/config/plugins/antigravity-macos-control");
    let script = plugin_dir.join("scripts/doctor.mjs");
    if !script.is_file() {
        return Err("未找到 scripts/doctor.mjs".to_owned());
    }
    let out = Command::new("node")
        .arg(&script)
        .current_dir(&plugin_dir)
        .output()
        .map_err(|e| e.to_string())?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let summary = stdout
        .lines()
        .filter(|l| !l.trim().is_empty())
        .take(6)
        .collect::<Vec<_>>()
        .join(" | ");
    if out.status.success() {
        Ok(if summary.is_empty() {
            "驱动与权限检测通过".to_owned()
        } else {
            summary
        })
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        let msg = if summary.is_empty() {
            err.trim().to_owned()
        } else {
            summary
        };
        Err(if msg.is_empty() {
            "诊断失败".to_owned()
        } else {
            msg
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_all_37_codex_settings_tabs_and_6_groups() {
        assert_eq!(CodexSettingsTab::ALL.len(), 37);
        assert_eq!(SettingsGroup::ALL.len(), 6);
        assert!(SHORTCUT_DEFAULTS.len() >= 140);
        for g in SettingsGroup::ALL {
            assert!(
                CodexSettingsTab::ALL.iter().any(|t| t.group() == g),
                "group {g:?} must have at least one tab"
            );
        }
    }

    #[test]
    fn search_matches_chinese_and_english_keywords() {
        assert!(CodexSettingsTab::Appearance.matches("外观"));
        assert!(CodexSettingsTab::Appearance.matches("theme"));
        assert!(CodexSettingsTab::ModelProviders.matches("ollama"));
        assert!(CodexSettingsTab::Worktrees.matches("git"));
        assert!(!CodexSettingsTab::Ads.matches("ollama"));
    }

    #[test]
    fn prefs_round_trip_serde_json() {
        let mut p = CodexSettingsPrefs {
            git_branch_prefix: "feat/".to_owned(),
            worktree_keep_count: 6,
            ..CodexSettingsPrefs::default()
        };
        p.shortcut_overrides
            .insert("新聊天".to_owned(), vec!["⌘N".to_owned()]);
        let raw = serde_json::to_string(&p).ok();
        let back: Option<CodexSettingsPrefs> = raw.and_then(|s| serde_json::from_str(&s).ok());
        assert!(back.is_some());
        if let Some(b) = back {
            assert_eq!(b.git_branch_prefix, "feat/");
            assert_eq!(b.worktree_keep_count, 6);
            assert_eq!(
                b.shortcut_overrides.get("新聊天").map(Vec::as_slice),
                Some(&["⌘N".to_owned()][..])
            );
        }
    }
}
