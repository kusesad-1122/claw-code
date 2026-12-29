//! Application state hub bridging per-agent persistent `AcpClient` instances,
//! multi-session background cache (switching sessions never interrupts active turns),
//! local Antigravity metadata, `codex_shell` runtime primitives, and SSE clients.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use codex_shell::bridge::{BufferedLogger, LogLevel, LogTags, StartupPhase, StartupState};
use codex_shell::chunked_message::encode_chunked_message;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::acp_client::{
    AcpClient, AcpEvent, ConfigOption, DataStore, ImageAttachment, ModeOption, PermissionRequest,
    SessionSummary, SlashCommandItem,
};
use crate::local_data::{
    AppPrefs, DesktopMetadata, LiveTranscriptEntry, QuotaCache, cli_account_watch_stamp,
    current_rss_mb, delete_conversation, discover_cli_agents, external_db_watch_stamp, home_dir,
    load_desktop_metadata, load_external_sessions_state, load_live_transcript, load_quota_cache,
    load_session_agent_name, load_session_last_model, probe_agy_version,
    read_current_cli_account_email, transcript_watch_stamp,
};

pub const UNRESTRICTED_MODE_ID: &str = "unrestricted";
type FileStamp = (u64, Option<SystemTime>);
type DbPairStamp = (FileStamp, FileStamp);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolCallInfo {
    pub id: String,
    pub title: String,
    pub tool_kind: String,
    pub status: String,
    pub summary: String,
    pub output: String,
    pub file_path: Option<String>,
    pub added_lines: usize,
    pub removed_lines: usize,
    pub started_at_ms: u64,
    pub finished_at_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChatEntryKind {
    User,
    Assistant { streaming: bool },
    Thought,
    Tool(Box<ToolCallInfo>),
    Notice { is_error: bool },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatEntry {
    pub id: u64,
    pub kind: ChatEntryKind,
    pub text: String,
    pub attachments: Vec<ImageAttachment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectGroup {
    pub cwd: String,
    pub name: String,
    pub sessions: Vec<SessionSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StateSnapshot {
    pub connected: bool,
    pub connecting: bool,
    pub server_version: String,
    pub agy_bin: String,
    pub status_message: String,
    pub status_is_error: bool,
    pub startup_phase: String,
    pub cwd: String,
    pub session_id: String,
    pub session_title: String,
    pub prefs: AppPrefs,
    pub account_email: String,
    pub pinned_sessions: Vec<SessionSummary>,
    pub project_groups: Vec<ProjectGroup>,
    pub recent_sessions: Vec<SessionSummary>,
    pub archived_sessions: Vec<SessionSummary>,
    pub config_options: Vec<ConfigOption>,
    pub effective_modes: Vec<ModeOption>,
    pub current_mode_id: String,
    pub current_agent: String,
    pub available_agents: Vec<String>,
    pub agent_locked: bool,
    pub slash_commands: Vec<SlashCommandItem>,
    pub entries: Vec<ChatEntry>,
    pub busy: bool,
    pub external_busy: bool,
    pub busy_session_ids: Vec<String>,
    pub turn_started_at_ms: Option<u64>,
    pub context_used: u64,
    pub context_size: u64,
    pub last_tokens: u64,
    pub active_permission: Option<PermissionRequest>,
    pub quota: Option<QuotaCache>,
    pub rss_mb: f64,
    pub shell_dir_present: bool,
    pub log_count: usize,
}

#[derive(Debug, Clone)]
struct CachedSession {
    session_id: String,
    agent_id: String,
    session_title: String,
    cwd: String,
    config_options: Vec<ConfigOption>,
    server_modes: Vec<ModeOption>,
    current_mode_id: String,
    slash_commands: Vec<SlashCommandItem>,
    next_entry_id: u64,
    entries: Vec<ChatEntry>,
    busy: bool,
    turn_started_at_ms: Option<u64>,
    context_used: u64,
    context_size: u64,
    last_tokens: u64,
    active_permission: Option<PermissionRequest>,
    is_history_replay: bool,
}

struct PendingOpenSession {
    session_id: String,
    cwd: String,
    load_seq: u64,
    use_resume: bool,
}

struct HubInner {
    agy_bin: PathBuf,
    shell_dir: PathBuf,
    prefs: AppPrefs,
    cwd: String,
    connected: bool,
    connecting: bool,
    server_version: String,
    status_message: String,
    status_is_error: bool,
    startup: StartupState,
    logger: BufferedLogger,
    active_gens: BTreeMap<String, u64>,
    initialized_agents: BTreeSet<String>,
    backend_skip_permissions: bool,
    pending_reload_session: Option<String>,
    pending_mode_after_open: Option<String>,
    pending_new_session_agent: Option<String>,
    pending_open_for_agent: BTreeMap<String, PendingOpenSession>,
    is_history_replay: bool,
    session_load_ok: bool,
    active_load_seq: u64,
    /// `(session_id, cwd, used_resume)` for one automatic fallback if initial load/resume fails.
    load_retry_target: Option<(String, String, bool)>,

    active_agent: String,
    available_agents: Vec<String>,
    session_agents: BTreeMap<String, String>,
    session_cache: BTreeMap<String, CachedSession>,
    external_running_sids: BTreeSet<String>,
    external_transcript_stamps: BTreeMap<String, FileStamp>,
    pending_effort_after_model: BTreeMap<String, String>,

    session_id: String,
    session_title: String,
    sessions: Vec<SessionSummary>,
    desktop_meta: DesktopMetadata,
    config_options: Vec<ConfigOption>,
    server_modes: Vec<ModeOption>,
    current_mode_id: String,
    slash_commands: Vec<SlashCommandItem>,

    next_entry_id: u64,
    entries: Vec<ChatEntry>,
    busy: bool,
    turn_started_at_ms: Option<u64>,
    context_used: u64,
    context_size: u64,
    last_tokens: u64,
    active_permission: Option<PermissionRequest>,
    quota: Option<QuotaCache>,

    event_bus: Arc<EventBus>,
    last_broadcast_ms: u64,
}

/// Zero-leak O(1) coalescing SSE broadcaster keeping only the latest serialized frame.
pub struct EventBus {
    inner: Mutex<(u64, Option<String>)>,
    cv: Condvar,
}

impl EventBus {
    fn new() -> Self {
        Self {
            inner: Mutex::new((0, None)),
            cv: Condvar::new(),
        }
    }

    pub fn current_seq(&self) -> u64 {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).0
    }

    pub fn publish(&self, frame: String) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.0 = guard.0.wrapping_add(1);
        guard.1 = Some(frame);
        self.cv.notify_all();
    }

    pub fn wait_next(&self, seen_seq: u64, timeout: Duration) -> Option<(u64, String)> {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let (guard, _) = self
            .cv
            .wait_timeout_while(guard, timeout, |s| s.0 == seen_seq)
            .unwrap_or_else(|e| e.into_inner());
        if guard.0 != seen_seq {
            guard.1.clone().map(|f| (guard.0, f))
        } else {
            None
        }
    }
}

#[derive(Clone)]
pub struct AppHub {
    inner: Arc<Mutex<HubInner>>,
    clients: Arc<Mutex<BTreeMap<String, AcpClient>>>,
}

impl AppHub {
    #[must_use]
    pub fn new(agy_bin: PathBuf, shell_dir: PathBuf, store_override: Option<DataStore>) -> Self {
        let mut prefs = AppPrefs::load();
        if let Some(store) = store_override {
            prefs.store = store;
        }
        let current_mode_id = prefs.mode.clone();
        let backend_skip_permissions = prefs.mode == UNRESTRICTED_MODE_ID;
        let desktop_meta = load_desktop_metadata(prefs.store);
        let quota = load_quota_cache();
        let server_version = probe_agy_version(&agy_bin).unwrap_or_else(|| "0.1.357".to_owned());
        let available_agents = discover_cli_agents(&agy_bin);
        // Always start new sessions on the main agent (`""`); sub-agents are bound per session.
        let active_agent = String::new();
        let cwd = std::env::current_dir()
            .ok()
            .filter(|p| p.parent().is_some())
            .unwrap_or_else(home_dir)
            .to_string_lossy()
            .into_owned();
        let mut startup = StartupState::new();
        startup.mark_desktop_starting();
        let mut logger = BufferedLogger::default();
        logger.log(
            now_ms(),
            LogLevel::Info,
            "Claw Code native GUI bootstrap started",
            LogTags::default(),
        );

        let inner = Arc::new(Mutex::new(HubInner {
            agy_bin,
            shell_dir,
            prefs,
            cwd,
            connected: false,
            connecting: false,
            server_version,
            status_message: "准备就绪".to_owned(),
            status_is_error: false,
            startup,
            logger,
            active_gens: BTreeMap::new(),
            initialized_agents: BTreeSet::new(),
            backend_skip_permissions,
            pending_reload_session: None,
            pending_mode_after_open: None,
            pending_new_session_agent: None,
            pending_open_for_agent: BTreeMap::new(),
            is_history_replay: false,
            session_load_ok: false,
            active_load_seq: 0,
            load_retry_target: None,
            active_agent,
            available_agents,
            session_agents: BTreeMap::new(),
            session_cache: BTreeMap::new(),
            external_running_sids: BTreeSet::new(),
            external_transcript_stamps: BTreeMap::new(),
            pending_effort_after_model: BTreeMap::new(),
            session_id: String::new(),
            session_title: String::new(),
            sessions: Vec::new(),
            desktop_meta,
            config_options: Vec::new(),
            server_modes: Vec::new(),
            current_mode_id,
            slash_commands: Vec::new(),
            next_entry_id: 1,
            entries: Vec::new(),
            busy: false,
            turn_started_at_ms: None,
            context_used: 0,
            context_size: 0,
            last_tokens: 0,
            active_permission: None,
            quota,
            event_bus: Arc::new(EventBus::new()),
            last_broadcast_ms: 0,
        }));

        // Lightweight mtime-only watcher to auto-sync CLI account switches into the UI.
        let weak_inner = Arc::downgrade(&inner);
        let _ = thread::Builder::new()
            .name("agy-account-watch".to_owned())
            .spawn(move || {
                let mut last_stamp = cli_account_watch_stamp();
                loop {
                    thread::sleep(Duration::from_millis(2500));
                    let Some(arc) = weak_inner.upgrade() else {
                        break;
                    };
                    let cur_stamp = cli_account_watch_stamp();
                    if cur_stamp == last_stamp {
                        continue;
                    }
                    last_stamp = cur_stamp;
                    let next_email = read_current_cli_account_email().unwrap_or_default();
                    if next_email.is_empty() {
                        continue;
                    }
                    let mut g = arc.lock().unwrap_or_else(|e| e.into_inner());
                    if g.desktop_meta.account_email != next_email {
                        g.desktop_meta.account_email = next_email;
                        let snap = build_snapshot(&g);
                        broadcast_locked(&g, "state", &snap);
                    }
                }
            });

        // Lightweight watcher syncing live external Desktop/CLI sessions (`conversation_summaries.db`
        // + active `transcript.jsonl`) with stat-only fast path (~0% idle CPU).
        let weak_sync = Arc::downgrade(&inner);
        let _ =
            thread::Builder::new()
                .name("agy-live-sync".to_owned())
                .spawn(move || {
                    let mut last_db_stamp: Option<DbPairStamp> = None;
                    let mut last_store: Option<DataStore> = None;
                    let mut tick: u64 = 0;
                    loop {
                        let Some(arc) = weak_sync.upgrade() else {
                            break;
                        };
                        let (
                            store,
                            active_sid,
                            local_busy,
                            is_replay,
                            was_ext_running,
                            prev_tr_stamp,
                        ) = {
                            let g = arc.lock().unwrap_or_else(|e| e.into_inner());
                            let sid = g.session_id.clone();
                            let was_ext = !sid.is_empty() && g.external_running_sids.contains(&sid);
                            let prev = g.external_transcript_stamps.get(&sid).copied();
                            (
                                g.prefs.store,
                                sid,
                                g.busy,
                                g.is_history_replay,
                                was_ext,
                                prev,
                            )
                        };

                        let db_stamp = external_db_watch_stamp(store);
                        let db_changed = last_store != Some(store)
                            || last_db_stamp != Some(db_stamp)
                            || tick.is_multiple_of(5);
                        tick = tick.wrapping_add(1);
                        let mut should_broadcast = false;
                        let mut ext_rows = None;
                        if db_changed {
                            last_store = Some(store);
                            last_db_stamp = Some(db_stamp);
                            ext_rows = Some(load_external_sessions_state(store));
                        }

                        let mut running_now = was_ext_running;
                        let mut stopped_externally = false;
                        if let Some(rows) = ext_rows {
                            let mut g = arc.lock().unwrap_or_else(|e| e.into_inner());
                            let next_running: BTreeSet<String> = rows
                                .iter()
                                .filter(|r| r.running)
                                .map(|r| r.session_id.clone())
                                .collect();
                            if next_running != g.external_running_sids {
                                stopped_externally = !active_sid.is_empty()
                                    && g.external_running_sids.contains(&active_sid)
                                    && !next_running.contains(&active_sid);
                                g.external_running_sids = next_running;
                                should_broadcast = true;
                            }
                            running_now = !active_sid.is_empty()
                                && g.external_running_sids.contains(&active_sid);
                            for meta in rows {
                                g.desktop_meta
                                    .agent_names_by_session
                                    .insert(meta.session_id.clone(), meta.agent_name);
                                if let Some(existing) = g
                                    .sessions
                                    .iter_mut()
                                    .find(|s| s.session_id == meta.session_id)
                                {
                                    if !meta.updated_at.is_empty()
                                        && meta.updated_at > existing.updated_at
                                    {
                                        existing.updated_at = meta.updated_at;
                                        should_broadcast = true;
                                    }
                                    if existing.title.is_empty() && !meta.title.is_empty() {
                                        existing.title = meta.title;
                                        should_broadcast = true;
                                    }
                                } else if !meta.title.is_empty() || meta.running {
                                    g.sessions.push(SessionSummary {
                                        session_id: meta.session_id,
                                        cwd: meta.cwd,
                                        title: meta.title,
                                        updated_at: meta.updated_at,
                                    });
                                    should_broadcast = true;
                                }
                            }
                            if should_broadcast {
                                let snap = build_snapshot(&g);
                                broadcast_locked(&g, "state", &snap);
                            }
                        }

                        // Tail `transcript.jsonl` for the active viewed session when not streaming locally.
                        if !active_sid.is_empty() && !local_busy && !is_replay {
                            let cur_stamp = transcript_watch_stamp(store, &active_sid);
                            let has_file = cur_stamp.0 > 0;
                            let changed = prev_tr_stamp.is_some_and(|p| p != cur_stamp);
                            let need_initial_live =
                                prev_tr_stamp.is_none() && has_file && running_now;
                            let need_sync = has_file
                                && (need_initial_live
                                    || changed
                                    || (stopped_externally && prev_tr_stamp != Some(cur_stamp)));
                            if need_sync {
                                if let Some((live_items, _)) =
                                    load_live_transcript(store, &active_sid)
                                {
                                    let mapped = map_live_transcript_entries(live_items);
                                    let mut g = arc.lock().unwrap_or_else(|e| e.into_inner());
                                    if g.session_id == active_sid && !g.busy && !g.is_history_replay
                                    {
                                        let next_id = mapped
                                            .iter()
                                            .map(|e| e.id)
                                            .max()
                                            .unwrap_or(0)
                                            .saturating_add(1);
                                        g.entries = mapped;
                                        g.next_entry_id = g.next_entry_id.max(next_id);
                                        g.external_transcript_stamps
                                            .insert(active_sid.clone(), cur_stamp);
                                        let snap = build_snapshot(&g);
                                        broadcast_locked(&g, "state", &snap);
                                    }
                                }
                            } else if prev_tr_stamp.is_none() && has_file {
                                let mut g = arc.lock().unwrap_or_else(|e| e.into_inner());
                                g.external_transcript_stamps
                                    .entry(active_sid.clone())
                                    .or_insert(cur_stamp);
                            }
                        }

                        thread::sleep(Duration::from_millis(900));
                    }
                });

        Self {
            inner,
            clients: Arc::new(Mutex::new(BTreeMap::new())),
        }
    }

    pub fn agy_bin(&self) -> PathBuf {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .agy_bin
            .clone()
    }

    pub fn shell_dir(&self) -> PathBuf {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .shell_dir
            .clone()
    }

    pub fn current_cwd(&self) -> String {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .cwd
            .clone()
    }

    fn client_for_agent(&self, agent_id: &str) -> Option<AcpClient> {
        self.clients
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(agent_id)
            .cloned()
    }

    fn client_for_session(&self, session_id: &str) -> Option<AcpClient> {
        let agent = {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.session_agents
                .get(session_id)
                .cloned()
                .unwrap_or_else(|| g.active_agent.clone())
        };
        let clients = self.clients.lock().unwrap_or_else(|e| e.into_inner());
        clients
            .get(&agent)
            .or_else(|| clients.get(""))
            .or_else(|| clients.values().next())
            .cloned()
    }

    fn ensure_agent_client(&self, agent_id: &str) -> Result<AcpClient, String> {
        if let Some(existing) = self.client_for_agent(agent_id) {
            return Ok(existing);
        }
        let (agy_bin, store, sandbox, skip_perm) = {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            (
                g.agy_bin.clone(),
                g.prefs.store,
                g.prefs.sandbox,
                g.backend_skip_permissions,
            )
        };
        let client = AcpClient::new();
        let event_hub = self.clone();
        let agent_owned = agent_id.to_owned();
        let gen_id = client.start(
            &agy_bin,
            store,
            sandbox,
            skip_perm,
            agent_id,
            Arc::new(move |generation, event| {
                event_hub.handle_acp_event(&agent_owned, generation, event);
            }),
        )?;
        self.clients
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(agent_id.to_owned(), client.clone());
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.active_gens.insert(agent_id.to_owned(), gen_id);
        Ok(client)
    }

    fn stop_all_clients(&self) {
        let old: Vec<AcpClient> = {
            let mut m = self.clients.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut *m).into_values().collect()
        };
        for c in old {
            c.stop();
        }
    }

    pub fn export_session_markdown(&self) -> (String, String) {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let raw_title = if g.session_title.trim().is_empty() {
            "agylite-session"
        } else {
            g.session_title.trim()
        };
        let safe_name: String = raw_title
            .chars()
            .map(|c| {
                if c.is_alphanumeric()
                    || matches!(c, '-' | '_')
                    || ('\u{4e00}'..='\u{9fff}').contains(&c)
                {
                    c
                } else {
                    '-'
                }
            })
            .take(48)
            .collect();
        let stem = safe_name.trim_matches('-');
        let stem = if stem.is_empty() {
            "agylite-session"
        } else {
            stem
        };
        let filename = format!("{stem}.md");
        let mut out = format!("# {raw_title}\n\n");
        if !g.session_id.is_empty() {
            out.push_str(&format!("- Session ID: `{}`\n", g.session_id));
        }
        if !g.cwd.is_empty() {
            out.push_str(&format!("- CWD: `{}`\n", g.cwd));
        }
        out.push('\n');
        for e in &g.entries {
            match &e.kind {
                ChatEntryKind::User => {
                    out.push_str("## 用户\n\n");
                    out.push_str(&e.text);
                    out.push_str("\n\n");
                }
                ChatEntryKind::Assistant { .. } => {
                    out.push_str("## 助手\n\n");
                    out.push_str(&e.text);
                    out.push_str("\n\n");
                }
                ChatEntryKind::Thought => {
                    out.push_str("> 思考：");
                    out.push_str(&e.text.replace('\n', "\n> "));
                    out.push_str("\n\n");
                }
                ChatEntryKind::Tool(info) => {
                    out.push_str(&format!(
                        "- 工具 `{}` ({}) — {} (+{} -{})",
                        info.title,
                        info.tool_kind,
                        info.status,
                        info.added_lines,
                        info.removed_lines
                    ));
                    if let Some(ref fp) = info.file_path {
                        out.push_str(&format!(" `{fp}`"));
                    }
                    out.push('\n');
                }
                ChatEntryKind::Notice { is_error } => {
                    let prefix = if *is_error { "错误" } else { "提示" };
                    out.push_str(&format!("*{prefix}：{}*\n\n", e.text));
                }
            }
        }
        (filename, out)
    }

    pub fn current_model_and_effort(&self) -> (String, String) {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let model = g
            .config_options
            .iter()
            .find(|c| c.id == "model" || c.category == "model")
            .map(|c| c.current_value.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| g.prefs.base_model.clone());
        let effort = g
            .config_options
            .iter()
            .find(|c| c.id == "thought_level" || c.category == "thought_level")
            .map(|c| c.current_value.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| g.prefs.thought_level.clone());
        (model, effort)
    }

    pub fn update_quota(&self, cache: QuotaCache) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.quota = Some(cache);
        let snap = build_snapshot(&g);
        broadcast_locked(&g, "state", &snap);
    }

    pub fn set_cwd(&self, raw_cwd: &str) -> Result<String, String> {
        let trimmed = raw_cwd.trim();
        let next = if trimmed.is_empty() {
            home_dir().to_string_lossy().into_owned()
        } else {
            let p = PathBuf::from(trimmed);
            if !p.is_dir() {
                return Err(format!("目录不存在：{trimmed}"));
            }
            p.to_string_lossy().into_owned()
        };
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.cwd.clone_from(&next);
        let snap = build_snapshot(&g);
        broadcast_locked(&g, "state", &snap);
        Ok(next)
    }

    pub fn event_bus(&self) -> Arc<EventBus> {
        Arc::clone(
            &self
                .inner
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .event_bus,
        )
    }

    pub fn snapshot(&self) -> StateSnapshot {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        build_snapshot(&g)
    }

    pub fn snapshot_chunked(&self) -> Value {
        let snap = self.snapshot();
        let val = serde_json::to_value(&snap).unwrap_or(Value::Null);
        let envelopes = encode_chunked_message("agylite-state", &val, 512);
        json!({ "envelopes": envelopes })
    }

    /// Starts (or restarts) the persistent `agy acp --stdio` backend for the active agent.
    pub fn start_backend(&self) -> Result<(), String> {
        self.stop_all_clients();
        let (store, agent_id) = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.connecting = true;
            g.connected = false;
            g.busy = false;
            g.turn_started_at_ms = None;
            g.session_cache.clear();
            g.session_agents.clear();
            g.active_gens.clear();
            g.initialized_agents.clear();
            g.pending_open_for_agent.clear();
            g.active_load_seq = g.active_load_seq.wrapping_add(1);
            g.session_load_ok = false;
            g.is_history_replay = false;
            g.load_retry_target = None;
            g.backend_skip_permissions = g.prefs.mode == UNRESTRICTED_MODE_ID;
            g.status_message = "正在连接 claw 后端…".to_owned();
            g.status_is_error = false;
            g.startup.reach(StartupPhase::HostReady);
            let snap = build_snapshot(&g);
            broadcast_locked(&g, "state", &snap);
            (g.prefs.store, g.active_agent.clone())
        };

        let meta_hub = self.clone();
        thread::spawn(move || {
            let meta = load_desktop_metadata(store);
            let mut g = meta_hub.inner.lock().unwrap_or_else(|e| e.into_inner());
            if g.prefs.store == store {
                g.desktop_meta = meta;
                let snap = build_snapshot(&g);
                broadcast_locked(&g, "state", &snap);
            }
        });

        let _ = self.ensure_agent_client(&agent_id)?;
        Ok(())
    }

    pub fn shutdown(&self) {
        self.stop_all_clients();
    }

    pub fn toggle_store(&self) -> Result<(), String> {
        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.prefs.store = g.prefs.store.toggled();
            let _ = g.prefs.save();
            g.sessions.clear();
            g.entries.clear();
            g.session_id.clear();
            g.session_title.clear();
            g.pending_reload_session = None;
            g.session_cache.clear();
            g.session_agents.clear();
        }
        self.start_backend()
    }

    /// Creates a brand-new session WITHOUT closing or interrupting any running background session.
    pub fn new_session(&self, directory: Option<&str>) -> Result<(), String> {
        let (target_agent, cwd, need_start, client_ready) = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            sync_active_to_cache(&mut g);
            if let Some(dir) = directory
                && Path::new(dir).is_dir()
            {
                g.cwd = dir.to_owned();
            }
            // Brand-new chats always default to the main agent (`""`); users opt into a sub-agent
            // per chat before sending the first message.
            let target_agent = String::new();
            g.active_agent.clear();
            g.session_id.clear();
            g.entries.clear();
            g.session_title.clear();
            g.busy = false;
            g.turn_started_at_ms = None;
            g.context_used = 0;
            g.last_tokens = 0;
            g.active_permission = None;
            g.active_load_seq = g.active_load_seq.wrapping_add(1);
            g.session_load_ok = false;
            g.is_history_replay = false;
            g.load_retry_target = None;
            g.status_message = "正在新建对话…".to_owned();
            let has_client = self
                .clients
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains_key(&target_agent);
            let client_ready = has_client && g.initialized_agents.contains(&target_agent);
            if !client_ready {
                g.pending_new_session_agent = Some(target_agent.clone());
            }
            let snap = build_snapshot(&g);
            broadcast_locked(&g, "state", &snap);
            (target_agent, g.cwd.clone(), !has_client, client_ready)
        };
        if need_start {
            let _ = self.ensure_agent_client(&target_agent)?;
            Ok(())
        } else if client_ready && let Some(client) = self.client_for_agent(&target_agent) {
            client.new_session(&cwd)
        } else {
            Ok(())
        }
    }

    /// Switches to `session_id` WITHOUT closing/interrupting the outgoing session.
    /// Restores instantaneously from `session_cache` if the session is already open or running;
    /// otherwise binds to the session's true recorded `agent_name` (from `conversation_summaries.db`),
    /// hydrates untruncated local `transcript_full.jsonl` immediately (if present), and attaches the
    /// matching per-agent ACP client with a monotonic `load_seq`.
    pub fn open_session(&self, session_id: &str) -> Result<(), String> {
        let (
            client_agent,
            target_cwd,
            hit_cache,
            load_seq,
            use_resume,
            hydrate_store,
            need_start,
            client_ready,
        ) = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if g.session_id == session_id
                && (g.is_history_replay || (g.session_load_ok && (!g.entries.is_empty() || g.busy)))
            {
                return Ok(());
            }
            sync_active_to_cache(&mut g);
            if let Some(cached) = g.session_cache.remove(session_id) {
                g.active_load_seq = g.active_load_seq.wrapping_add(1);
                g.load_retry_target = None;
                apply_cached_to_active(&mut g, cached);
                g.session_load_ok = true;
                g.status_message = if g.busy {
                    "正在执行…".to_owned()
                } else {
                    "已切回会话".to_owned()
                };
                g.status_is_error = false;
                let snap = build_snapshot(&g);
                broadcast_locked(&g, "state", &snap);
                (
                    String::new(),
                    String::new(),
                    true,
                    0,
                    false,
                    None,
                    false,
                    false,
                )
            } else {
                let Some(summary) = g
                    .sessions
                    .iter()
                    .find(|s| s.session_id == session_id)
                    .cloned()
                else {
                    return Err("未找到指定会话".to_owned());
                };
                let target_cwd = if !summary.cwd.is_empty() && Path::new(&summary.cwd).is_dir() {
                    summary.cwd.clone()
                } else {
                    g.cwd.clone()
                };
                let session_agent = resolve_session_agent(
                    &g.desktop_meta.agent_names_by_session,
                    &g.session_agents,
                    session_id,
                    || load_session_agent_name(g.prefs.store, session_id),
                );
                let client_agent = if session_agent.is_empty()
                    || g.available_agents.iter().any(|a| a == &session_agent)
                {
                    session_agent.clone()
                } else {
                    String::new()
                };
                g.active_load_seq = g.active_load_seq.wrapping_add(1);
                let seq = g.active_load_seq;
                let store = g.prefs.store;
                let has_local_transcript = transcript_watch_stamp(store, session_id).0 > 0;
                g.session_cache.remove(session_id);
                g.active_agent = session_agent;
                g.session_agents
                    .insert(session_id.to_owned(), client_agent.clone());
                g.session_id = session_id.to_owned();
                g.cwd = target_cwd.clone();
                g.entries.clear();
                g.busy = false;
                g.turn_started_at_ms = None;
                g.active_permission = None;
                g.session_title = display_title(&summary.title);
                g.session_load_ok = false;
                g.is_history_replay = true;
                g.load_retry_target = Some((
                    session_id.to_owned(),
                    target_cwd.clone(),
                    has_local_transcript,
                ));
                g.status_message = format!("正在加载：{}…", g.session_title);
                g.status_is_error = false;
                // Optimistically preview this session's pinned model/effort while ACP attaches.
                if let Some(pinned_m) = g.prefs.session_models.get(session_id).cloned()
                    && let Some(mc) = g
                        .config_options
                        .iter_mut()
                        .find(|c| c.id == "model" || c.category == "model")
                    && mc.options.iter().any(|o| o.value == pinned_m)
                {
                    mc.current_value = pinned_m;
                }
                if let Some(pinned_e) = g.prefs.session_efforts.get(session_id).cloned()
                    && let Some(tc) = g
                        .config_options
                        .iter_mut()
                        .find(|c| c.id == "thought_level" || c.category == "thought_level")
                    && tc.options.iter().any(|o| o.value == pinned_e)
                {
                    tc.current_value = pinned_e;
                }
                let has_client = self
                    .clients
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .contains_key(&client_agent);
                let client_ready = has_client && g.initialized_agents.contains(&client_agent);
                if !client_ready {
                    g.pending_open_for_agent.insert(
                        client_agent.clone(),
                        PendingOpenSession {
                            session_id: session_id.to_owned(),
                            cwd: target_cwd.clone(),
                            load_seq: seq,
                            use_resume: has_local_transcript,
                        },
                    );
                }
                let snap = build_snapshot(&g);
                broadcast_locked(&g, "state", &snap);
                (
                    client_agent,
                    target_cwd,
                    false,
                    seq,
                    has_local_transcript,
                    has_local_transcript.then_some(store),
                    !has_client,
                    client_ready,
                )
            }
        };
        if hit_cache {
            return Ok(());
        }
        if let Some(store) = hydrate_store {
            let hub = self.clone();
            let sid = session_id.to_owned();
            thread::spawn(move || {
                let stamp = transcript_watch_stamp(store, &sid);
                if let Some((live_items, _)) = load_live_transcript(store, &sid) {
                    let mapped = map_live_transcript_entries(live_items);
                    let mut g = hub.inner.lock().unwrap_or_else(|e| e.into_inner());
                    if g.active_load_seq == load_seq && g.session_id == sid {
                        let next_id = mapped
                            .iter()
                            .map(|e| e.id)
                            .max()
                            .unwrap_or(0)
                            .saturating_add(1);
                        g.entries = mapped;
                        g.next_entry_id = g.next_entry_id.max(next_id);
                        if stamp.0 > 0 {
                            g.external_transcript_stamps.insert(sid, stamp);
                        }
                        let snap = build_snapshot(&g);
                        broadcast_locked(&g, "state", &snap);
                    }
                }
            });
        }
        if need_start {
            let _ = self.ensure_agent_client(&client_agent)?;
            return Ok(());
        }
        if !client_ready {
            return Ok(());
        }
        let client = self
            .client_for_agent(&client_agent)
            .ok_or_else(|| "claw acp 尚未连接".to_owned())?;
        if use_resume {
            client.resume_session(session_id, &target_cwd, load_seq)
        } else {
            client.load_session(session_id, &target_cwd, load_seq)
        }
    }

    /// Switches the active CLI agent for the CURRENT unlocked new chat (e.g. `""` = `主智能体`,
    /// `"pojia"` = `pojia`). Strictly refused once the current session has started talking,
    /// and never forces other sessions or future new chats onto the same sub-agent.
    #[allow(dead_code)]
    pub fn select_agent(&self, agent_id: &str) -> Result<(), String> {
        let normalized = if agent_id == "main" {
            ""
        } else {
            agent_id.trim()
        };
        let (cwd, need_start, client_ready) = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if is_agent_locked(&g.entries) || g.is_history_replay {
                return Err("对话开始后无法切换智能体，请新建会话切换".to_owned());
            }
            if !normalized.is_empty() && !g.available_agents.iter().any(|a| a == normalized) {
                return Err(format!("未找到智能体：{normalized}"));
            }
            if g.active_agent == normalized && !g.session_id.is_empty() {
                let snap = build_snapshot(&g);
                broadcast_locked(&g, "state", &snap);
                return Ok(());
            }
            sync_active_to_cache(&mut g);
            g.active_agent = normalized.to_owned();
            g.session_id.clear();
            g.entries.clear();
            g.session_title.clear();
            g.busy = false;
            g.turn_started_at_ms = None;
            g.context_used = 0;
            g.last_tokens = 0;
            g.active_permission = None;
            g.active_load_seq = g.active_load_seq.wrapping_add(1);
            g.session_load_ok = false;
            g.is_history_replay = false;
            g.load_retry_target = None;
            let label = if normalized.is_empty() {
                "主智能体"
            } else {
                normalized
            };
            g.status_message = format!("正在切换智能体：{label}…");
            g.status_is_error = false;
            let has_client = self
                .clients
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains_key(normalized);
            let client_ready = has_client && g.initialized_agents.contains(normalized);
            if !client_ready {
                g.pending_new_session_agent = Some(normalized.to_owned());
            }
            let snap = build_snapshot(&g);
            broadcast_locked(&g, "state", &snap);
            (g.cwd.clone(), !has_client, client_ready)
        };
        if need_start {
            let _ = self.ensure_agent_client(normalized)?;
            Ok(())
        } else if client_ready && let Some(client) = self.client_for_agent(normalized) {
            client.new_session(&cwd)
        } else {
            Ok(())
        }
    }

    pub fn send_prompt(&self, text: &str, images: &[ImageAttachment]) -> Result<(), String> {
        let sid = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if g.busy {
                return Err("当前轮次仍在执行中".to_owned());
            }
            if g.session_id.is_empty() {
                return Err("会话尚未就绪，请稍候".to_owned());
            }
            if !g.session_load_ok && g.is_history_replay {
                return Err("会话正在连接后端，请稍候…".to_owned());
            }
            let trimmed = text.trim();
            if trimmed.is_empty() && images.is_empty() {
                return Err("消息不能为空".to_owned());
            }
            let id = g.next_entry_id;
            g.next_entry_id += 1;
            g.entries.push(ChatEntry {
                id,
                kind: ChatEntryKind::User,
                text: trimmed.to_owned(),
                attachments: images.to_vec(),
            });
            g.busy = true;
            g.turn_started_at_ms = Some(now_ms());
            g.status_message = "正在执行…".to_owned();
            g.status_is_error = false;
            let snap = build_snapshot(&g);
            broadcast_locked(&g, "state", &snap);
            g.session_id.clone()
        };
        let client = self
            .client_for_session(&sid)
            .ok_or_else(|| "claw acp 尚未连接".to_owned())?;
        client.send_prompt(&sid, text, images)
    }

    pub fn cancel_turn(&self) -> Result<(), String> {
        let sid = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.status_message = "正在停止…".to_owned();
            let snap = build_snapshot(&g);
            broadcast_locked(&g, "state", &snap);
            g.session_id.clone()
        };
        if sid.is_empty() {
            return Ok(());
        }
        let Some(client) = self.client_for_session(&sid) else {
            return Ok(());
        };
        client.cancel(&sid)
    }

    pub fn select_config(&self, config_id: &str, value: &str) -> Result<(), String> {
        let sid = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let cur_sid = g.session_id.clone();
            let is_new_empty = g.entries.is_empty();
            match config_id {
                "model" => {
                    if !cur_sid.is_empty() {
                        g.prefs
                            .session_models
                            .insert(cur_sid.clone(), value.to_owned());
                    }
                    if is_new_empty {
                        g.prefs.base_model = value.to_owned();
                    }
                }
                "thought_level" => {
                    if !cur_sid.is_empty() {
                        g.prefs
                            .session_efforts
                            .insert(cur_sid.clone(), value.to_owned());
                    }
                    if is_new_empty {
                        g.prefs.thought_level = value.to_owned();
                    }
                }
                _ => {}
            }
            let _ = g.prefs.save();
            g.status_message = format!("已更新 {config_id}：{value}");
            let snap = build_snapshot(&g);
            broadcast_locked(&g, "state", &snap);
            g.session_id.clone()
        };
        if sid.is_empty() {
            return Ok(());
        }
        let Some(client) = self.client_for_session(&sid) else {
            return Ok(());
        };
        client.set_config_option(&sid, config_id, value)
    }

    pub fn select_mode(&self, mode_id: &str) -> Result<(), String> {
        let (restart, sid) = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.prefs.mode = mode_id.to_owned();
            let _ = g.prefs.save();
            g.current_mode_id = mode_id.to_owned();
            let want_skip = mode_id == UNRESTRICTED_MODE_ID;
            if want_skip != g.backend_skip_permissions {
                let any_busy = g.busy || g.session_cache.values().any(|s| s.busy);
                if any_busy {
                    g.status_message = format!("已设为 {mode_id}（所有运行轮次结束后切换后端）");
                    let snap = build_snapshot(&g);
                    broadcast_locked(&g, "state", &snap);
                    return Ok(());
                }
                if !g.session_id.is_empty() && !g.entries.is_empty() {
                    g.pending_reload_session = Some(g.session_id.clone());
                }
                g.pending_mode_after_open = (!want_skip).then(|| mode_id.to_owned());
                (true, String::new())
            } else {
                g.status_message = format!("已切换模式：{mode_id}");
                let snap = build_snapshot(&g);
                broadcast_locked(&g, "state", &snap);
                (
                    false,
                    if want_skip {
                        String::new()
                    } else {
                        g.session_id.clone()
                    },
                )
            }
        };
        if restart {
            self.start_backend()
        } else if !sid.is_empty() {
            let Some(client) = self.client_for_session(&sid) else {
                return Ok(());
            };
            client.set_mode(&sid, mode_id)
        } else {
            Ok(())
        }
    }

    pub fn update_prefs(&self, patch: &Value) -> Result<(), String> {
        let mut restart = false;
        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(v) = patch.get("sandbox").and_then(Value::as_bool)
                && v != g.prefs.sandbox
            {
                g.prefs.sandbox = v;
                if !g.session_id.is_empty() && !g.entries.is_empty() {
                    g.pending_reload_session = Some(g.session_id.clone());
                }
                restart = true;
            }
            if let Some(v) = patch.get("fontSize").and_then(Value::as_f64) {
                g.prefs.font_size = v.clamp(11.0, 20.0);
            }
            if let Some(v) = patch.get("enableAnimations").and_then(Value::as_bool) {
                g.prefs.enable_animations = v;
            }
            if let Some(v) = patch.get("pinnedExpanded").and_then(Value::as_bool) {
                g.prefs.pinned_expanded = v;
            }
            if let Some(v) = patch.get("recentExpanded").and_then(Value::as_bool) {
                g.prefs.recent_expanded = v;
            }
            if let Some(v) = patch.get("showArchived").and_then(Value::as_bool) {
                g.prefs.show_archived = v;
            }
            if let Some(v) = patch.get("theme").and_then(Value::as_str) {
                g.prefs.theme = v.to_owned();
            }
            if let Some(v) = patch.get("themeVariant").and_then(Value::as_str)
                && matches!(v, "light" | "dark")
            {
                g.prefs.theme_variant = v.to_owned();
            }
            if let Some(v) = patch.get("accent").and_then(Value::as_str) {
                g.prefs.accent = v.to_owned();
            }
            let _ = g.prefs.save();
            let snap = build_snapshot(&g);
            broadcast_locked(&g, "state", &snap);
        }
        if restart {
            self.start_backend()?;
        }
        Ok(())
    }

    pub fn toggle_pin(&self, session_id: &str) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let currently_pinned = is_pinned(&g, session_id);
        if currently_pinned {
            g.prefs.pinned_ids.retain(|id| id != session_id);
            if g.desktop_meta.pinned_set.contains(session_id)
                && !g.prefs.unpinned_ids.iter().any(|id| id == session_id)
            {
                g.prefs.unpinned_ids.push(session_id.to_owned());
            }
        } else {
            g.prefs.unpinned_ids.retain(|id| id != session_id);
            if !g.prefs.pinned_ids.iter().any(|id| id == session_id) {
                g.prefs.pinned_ids.insert(0, session_id.to_owned());
            }
        }
        let _ = g.prefs.save();
        let snap = build_snapshot(&g);
        broadcast_locked(&g, "state", &snap);
    }

    pub fn toggle_archive(&self, session_id: &str) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let currently_archived = is_archived(&g, session_id);
        if currently_archived {
            g.prefs.archived_ids.retain(|id| id != session_id);
            if g.desktop_meta.archived_set.contains(session_id)
                && !g.prefs.unarchived_ids.iter().any(|id| id == session_id)
            {
                g.prefs.unarchived_ids.push(session_id.to_owned());
            }
        } else {
            g.prefs.unarchived_ids.retain(|id| id != session_id);
            if !g.prefs.archived_ids.iter().any(|id| id == session_id) {
                g.prefs.archived_ids.insert(0, session_id.to_owned());
            }
        }
        let _ = g.prefs.save();
        let snap = build_snapshot(&g);
        broadcast_locked(&g, "state", &snap);
    }

    pub fn delete_session(&self, session_id: &str) {
        let (agy_bin, need_new) = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if !g.prefs.deleted_ids.iter().any(|id| id == session_id) {
                g.prefs.deleted_ids.push(session_id.to_owned());
                let _ = g.prefs.save();
            }
            g.sessions.retain(|s| s.session_id != session_id);
            g.session_cache.remove(session_id);
            g.session_agents.remove(session_id);
            let need_new = g.session_id == session_id;
            let snap = build_snapshot(&g);
            broadcast_locked(&g, "state", &snap);
            (g.agy_bin.clone(), need_new)
        };
        if need_new {
            let _ = self.new_session(None);
        }
        let sid = session_id.to_owned();
        let hub = self.clone();
        thread::spawn(move || {
            let msg = match delete_conversation(&agy_bin, &sid) {
                Ok(()) => "已删除会话".to_owned(),
                Err(err) => err,
            };
            let mut g = hub.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.status_message = msg;
            let snap = build_snapshot(&g);
            broadcast_locked(&g, "state", &snap);
        });
    }

    pub fn answer_permission(&self, option_id: Option<&str>) -> Result<(), String> {
        let req = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let req = g.active_permission.take();
            let snap = build_snapshot(&g);
            broadcast_locked(&g, "state", &snap);
            req
        };
        let Some(req) = req else {
            return Ok(());
        };
        let client = self
            .client_for_session(&req.session_id)
            .ok_or_else(|| "agy acp 尚未连接".to_owned())?;
        client.respond_permission(req.rpc_id, option_id)
    }

    fn handle_acp_event(&self, agent_id: &str, generation: u64, event: AcpEvent) {
        let mut post_list = false;
        let mut post_open_new: Option<String> = None;
        let mut post_load: Option<(String, String, u64)> = None;
        let mut post_resume: Option<(String, String, u64)> = None;
        let mut post_configs: Vec<(String, String, String)> = Vec::new();
        let mut post_mode: Option<(String, String)> = None;
        let mut post_perm: Option<(String, Value, Option<String>)> = None;
        let mut restart_after_turn = false;
        let mut reload_store: Option<DataStore> = None;

        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let g = &mut *g;
            if let Some(&expected) = g.active_gens.get(agent_id)
                && expected != generation
            {
                return;
            }
            let is_stream_chunk = matches!(
                &event,
                AcpEvent::AgentText { .. }
                    | AcpEvent::AgentThought { .. }
                    | AcpEvent::ToolUpdate { .. }
            );
            let is_user_chunk = matches!(&event, AcpEvent::UserText { .. });
            let mut force_emit = false;
            let mut suppress_emit = false;

            match event {
                AcpEvent::Initialized { version } => {
                    g.server_version = version.clone();
                    g.initialized_agents.insert(agent_id.to_owned());
                    g.connecting = false;
                    g.connected = true;
                    g.startup.reach(StartupPhase::WindowCreated);
                    g.startup.reach(StartupPhase::RendererReady);
                    g.logger.log(
                        now_ms(),
                        LogLevel::Info,
                        &format!("claw acp initialized ({agent_id}): {version}"),
                        LogTags::default(),
                    );
                    post_list = g.sessions.is_empty() || agent_id == g.active_agent;
                    if let Some(pending) = g.pending_open_for_agent.remove(agent_id) {
                        if pending.load_seq == g.active_load_seq
                            && pending.session_id == g.session_id
                        {
                            if pending.use_resume {
                                post_resume =
                                    Some((pending.session_id, pending.cwd, pending.load_seq));
                            } else {
                                post_load =
                                    Some((pending.session_id, pending.cwd, pending.load_seq));
                            }
                        }
                    } else if agent_id == g.active_agent
                        && let Some(reload_sid) = g.pending_reload_session.take()
                    {
                        g.active_load_seq = g.active_load_seq.wrapping_add(1);
                        let seq = g.active_load_seq;
                        let use_resume = transcript_watch_stamp(g.prefs.store, &reload_sid).0 > 0;
                        g.session_id = reload_sid.clone();
                        g.entries.clear();
                        g.session_load_ok = false;
                        g.is_history_replay = true;
                        g.load_retry_target = Some((reload_sid.clone(), g.cwd.clone(), use_resume));
                        if use_resume {
                            post_resume = Some((reload_sid, g.cwd.clone(), seq));
                        } else {
                            post_load = Some((reload_sid, g.cwd.clone(), seq));
                        }
                    } else if g
                        .pending_new_session_agent
                        .as_deref()
                        .is_some_and(|a| a == agent_id)
                        || (g.session_id.is_empty() && agent_id == g.active_agent)
                    {
                        g.pending_new_session_agent = None;
                        post_open_new = Some(g.cwd.clone());
                    }
                    force_emit = true;
                }
                AcpEvent::SessionList(list) => {
                    g.sessions = list;
                    reload_store = Some(g.prefs.store);
                    force_emit = true;
                }
                AcpEvent::SessionOpened {
                    session_id,
                    config_options,
                    modes,
                    current_mode,
                    from_history,
                    load_seq,
                } => {
                    if !session_id.is_empty() && !from_history {
                        g.session_agents
                            .insert(session_id.clone(), agent_id.to_owned());
                        g.desktop_meta
                            .agent_names_by_session
                            .insert(session_id.clone(), agent_id.to_owned());
                    }
                    // For history loads (`session/load` / `session/resume`), ONLY adopt when
                    // both `session_id` AND `load_seq` match the active request — never let a
                    // stale in-flight load hijack `g.session_id`, `g.config_options`, or poison
                    // `session_cache` under the wrong session ID!
                    let adopt_active = should_adopt_session_opened(
                        agent_id,
                        &g.active_agent,
                        &g.session_id,
                        &session_id,
                        from_history,
                        g.active_load_seq,
                        load_seq,
                    );
                    if adopt_active {
                        g.session_id = session_id.clone();
                        if from_history
                            && let Some(sum) =
                                g.sessions.iter().find(|s| s.session_id == session_id)
                            && !sum.title.is_empty()
                        {
                            g.session_title = display_title(&sum.title);
                        }
                        g.config_options = config_options;
                        g.server_modes = modes;
                        g.session_load_ok = true;
                        g.is_history_replay = false;
                        g.load_retry_target = None;
                        if from_history {
                            let store = g.prefs.store;
                            let stamp = transcript_watch_stamp(store, &session_id);
                            if stamp.0 > 0 {
                                let already_fresh = g
                                    .external_transcript_stamps
                                    .get(&session_id)
                                    .is_some_and(|s| *s == stamp)
                                    && !g.entries.is_empty();
                                if !already_fresh
                                    && let Some((live_items, _)) =
                                        load_live_transcript(store, &session_id)
                                {
                                    let mapped = map_live_transcript_entries(live_items);
                                    let next_id = mapped
                                        .iter()
                                        .map(|e| e.id)
                                        .max()
                                        .unwrap_or(0)
                                        .saturating_add(1);
                                    g.entries = mapped;
                                    g.next_entry_id = g.next_entry_id.max(next_id);
                                    g.external_transcript_stamps
                                        .insert(session_id.clone(), stamp);
                                }
                            }
                        }
                        g.startup.reach(StartupPhase::FirstContentVisible);
                        g.startup.reach(StartupPhase::BackgroundReady);

                        // Preserve each existing session's pinned model & thought level;
                        // NEVER overwrite an existing session with global new-chat defaults!
                        let (desired_model, desired_effort) = if from_history {
                            let pinned_m = g.prefs.session_models.get(&session_id).cloned();
                            let pinned_e = g.prefs.session_efforts.get(&session_id).cloned();
                            if pinned_m.is_some() || pinned_e.is_some() {
                                (pinned_m.unwrap_or_default(), pinned_e.unwrap_or_default())
                            } else if let Some((tm, te)) =
                                load_session_last_model(g.prefs.store, &session_id)
                            {
                                (tm, te)
                            } else {
                                (String::new(), String::new())
                            }
                        } else {
                            (g.prefs.base_model.clone(), g.prefs.thought_level.clone())
                        };

                        let model_changing = !desired_model.is_empty()
                            && g.config_options
                                .iter()
                                .find(|c| c.id == "model" || c.category == "model")
                                .is_some_and(|mc| {
                                    mc.current_value != desired_model
                                        && mc.options.iter().any(|o| o.value == desired_model)
                                });
                        if model_changing {
                            post_configs.push((
                                session_id.clone(),
                                "model".to_owned(),
                                desired_model.clone(),
                            ));
                            if !desired_effort.is_empty() {
                                g.pending_effort_after_model
                                    .insert(session_id.clone(), desired_effort.clone());
                            }
                        } else if !desired_effort.is_empty()
                            && let Some(tc) = g
                                .config_options
                                .iter()
                                .find(|c| c.id == "thought_level" || c.category == "thought_level")
                            && tc.current_value != desired_effort
                            && tc.options.iter().any(|o| o.value == desired_effort)
                        {
                            post_configs.push((
                                session_id.clone(),
                                "thought_level".to_owned(),
                                desired_effort,
                            ));
                        }

                        if g.prefs.mode == UNRESTRICTED_MODE_ID {
                            g.current_mode_id = UNRESTRICTED_MODE_ID.to_owned();
                        } else if let Some(target) = g.pending_mode_after_open.take() {
                            g.current_mode_id = target.clone();
                            post_mode = Some((session_id.clone(), target));
                        } else {
                            g.current_mode_id = current_mode;
                        }
                        g.status_message = if from_history {
                            "已加载历史对话".to_owned()
                        } else if !agent_id.is_empty() {
                            format!("已就绪 · 智能体 {agent_id}")
                        } else if g.prefs.mode == UNRESTRICTED_MODE_ID {
                            "已就绪 · 无限制模式".to_owned()
                        } else {
                            "已就绪".to_owned()
                        };
                        g.status_is_error = false;
                        post_list = true;
                        force_emit = true;
                    } else if from_history
                        && !session_id.is_empty()
                        && let Some(cs) = g.session_cache.get_mut(&session_id)
                    {
                        cs.config_options = config_options;
                        cs.server_modes = modes;
                        cs.is_history_replay = false;
                    }
                }
                AcpEvent::ConfigUpdated {
                    session_id,
                    options,
                } => {
                    if let Some(pending_eff) = g.pending_effort_after_model.remove(&session_id)
                        && let Some(tc) = options
                            .iter()
                            .find(|c| c.id == "thought_level" || c.category == "thought_level")
                        && tc.current_value != pending_eff
                        && tc.options.iter().any(|o| o.value == pending_eff)
                    {
                        post_configs.push((
                            session_id.clone(),
                            "thought_level".to_owned(),
                            pending_eff,
                        ));
                    }
                    if is_active_target(&g.session_id, &session_id) {
                        g.config_options = options;
                        force_emit = true;
                    } else if let Some(cs) = g.session_cache.get_mut(&session_id) {
                        cs.config_options = options;
                    }
                }
                AcpEvent::AgentText { session_id, text } => {
                    if is_active_target(&g.session_id, &session_id) {
                        append_assistant_chunk(
                            &mut g.entries,
                            &mut g.next_entry_id,
                            text,
                            g.is_history_replay,
                        );
                    } else if let Some(cs) = g.session_cache.get_mut(&session_id) {
                        append_assistant_chunk(
                            &mut cs.entries,
                            &mut cs.next_entry_id,
                            text,
                            cs.is_history_replay,
                        );
                    }
                }
                AcpEvent::AgentThought { session_id, text } => {
                    if is_active_target(&g.session_id, &session_id) {
                        append_thought_chunk(&mut g.entries, &mut g.next_entry_id, text);
                    } else if let Some(cs) = g.session_cache.get_mut(&session_id) {
                        append_thought_chunk(&mut cs.entries, &mut cs.next_entry_id, text);
                    }
                }
                AcpEvent::UserText { session_id, text } => {
                    if is_active_target(&g.session_id, &session_id) {
                        append_user_chunk(
                            &mut g.entries,
                            &mut g.next_entry_id,
                            text,
                            g.is_history_replay,
                        );
                    } else if let Some(cs) = g.session_cache.get_mut(&session_id) {
                        append_user_chunk(
                            &mut cs.entries,
                            &mut cs.next_entry_id,
                            text,
                            cs.is_history_replay,
                        );
                    }
                }
                AcpEvent::ToolUpdate {
                    session_id,
                    id,
                    title,
                    kind,
                    status,
                    summary,
                    output,
                    file_path,
                    added_lines,
                    removed_lines,
                } => {
                    let target = if is_active_target(&g.session_id, &session_id) {
                        Some((&mut g.entries, &mut g.next_entry_id))
                    } else {
                        g.session_cache
                            .get_mut(&session_id)
                            .map(|cs| (&mut cs.entries, &mut cs.next_entry_id))
                    };
                    if let Some((entries, next_id)) = target {
                        apply_tool_update(
                            entries,
                            next_id,
                            id,
                            title,
                            kind,
                            status,
                            summary,
                            output,
                            file_path,
                            added_lines,
                            removed_lines,
                        );
                    }
                }
                AcpEvent::PromptFinished {
                    session_id,
                    stop_reason,
                    total_tokens,
                } => {
                    force_emit = true;
                    if is_active_target(&g.session_id, &session_id) {
                        g.busy = false;
                        g.turn_started_at_ms = None;
                        g.last_tokens = total_tokens;
                        finalize_turn_entries(&mut g.entries);
                        let any_busy = g.session_cache.values().any(|s| s.busy);
                        if !any_busy
                            && (g.prefs.mode == UNRESTRICTED_MODE_ID) != g.backend_skip_permissions
                        {
                            g.pending_reload_session = Some(g.session_id.clone());
                            restart_after_turn = true;
                        } else {
                            g.status_message = match stop_reason.as_str() {
                                "cancelled" => "已停止".to_owned(),
                                "max_tokens" => "已达输出上限".to_owned(),
                                _ => "已完成".to_owned(),
                            };
                            post_list = true;
                        }
                    } else if let Some(cs) = g.session_cache.get_mut(&session_id) {
                        cs.busy = false;
                        cs.turn_started_at_ms = None;
                        cs.last_tokens = total_tokens;
                        finalize_turn_entries(&mut cs.entries);
                        post_list = true;
                    }
                }
                AcpEvent::ModeChanged { session_id, mode } => {
                    if g.prefs.mode != UNRESTRICTED_MODE_ID {
                        if is_active_target(&g.session_id, &session_id) {
                            g.current_mode_id = mode;
                        } else if let Some(cs) = g.session_cache.get_mut(&session_id) {
                            cs.current_mode_id = mode;
                        }
                    }
                }
                AcpEvent::CommandsUpdated {
                    session_id,
                    commands,
                } => {
                    if is_active_target(&g.session_id, &session_id) {
                        g.slash_commands = commands;
                    } else if let Some(cs) = g.session_cache.get_mut(&session_id) {
                        cs.slash_commands = commands;
                    }
                }
                AcpEvent::UsageUpdate {
                    session_id,
                    used,
                    size,
                } => {
                    if is_active_target(&g.session_id, &session_id) {
                        g.context_used = used;
                        g.context_size = size;
                    } else if let Some(cs) = g.session_cache.get_mut(&session_id) {
                        cs.context_used = used;
                        cs.context_size = size;
                    }
                }
                AcpEvent::TitleUpdated { session_id, title } => {
                    if is_active_target(&g.session_id, &session_id) {
                        g.session_title = title.clone();
                    } else if let Some(cs) = g.session_cache.get_mut(&session_id) {
                        cs.session_title = title.clone();
                    }
                    if let Some(s) = g.sessions.iter_mut().find(|s| s.session_id == session_id) {
                        s.title = title;
                    }
                }
                AcpEvent::PermissionRequest(req) => {
                    if g.prefs.mode == UNRESTRICTED_MODE_ID {
                        let chosen = req
                            .options
                            .iter()
                            .find(|o| o.kind == "allow_always")
                            .or_else(|| req.options.iter().find(|o| o.kind == "allow_once"))
                            .or_else(|| req.options.first())
                            .map(|o| o.option_id.clone());
                        post_perm = Some((req.session_id, req.rpc_id, chosen));
                    } else if is_active_target(&g.session_id, &req.session_id) {
                        g.active_permission = Some(req);
                        force_emit = true;
                    } else if let Some(cs) = g.session_cache.get_mut(&req.session_id) {
                        cs.active_permission = Some(req);
                        force_emit = true;
                    }
                }
                AcpEvent::Error {
                    session_id,
                    context,
                    message,
                    is_load_failed,
                    load_seq,
                } => {
                    if is_load_failed {
                        // Silently drop stale errors (e.g. "Session ... was closed while loading")
                        // belonging to an earlier superseded `load_seq` or a different session.
                        if !should_handle_load_error(
                            &g.session_id,
                            &session_id,
                            g.active_load_seq,
                            load_seq,
                        ) {
                            suppress_emit = true;
                        } else if g
                            .load_retry_target
                            .as_ref()
                            .is_some_and(|(sid, _, _)| sid == &session_id && sid == &g.session_id)
                            && let Some((sid, cwd, used_resume)) = g.load_retry_target.take()
                        {
                            g.active_load_seq = g.active_load_seq.wrapping_add(1);
                            let retry_seq = g.active_load_seq;
                            if used_resume {
                                post_load = Some((sid, cwd, retry_seq));
                            } else {
                                post_resume = Some((sid, cwd, retry_seq));
                            }
                            suppress_emit = true;
                        } else {
                            force_emit = true;
                            g.is_history_replay = false;
                            g.session_load_ok = false;
                            g.busy = false;
                            g.turn_started_at_ms = None;
                            g.status_message = format!("{context} 失败：{message}");
                            g.status_is_error = true;
                            let eid = g.next_entry_id;
                            g.next_entry_id += 1;
                            g.entries.push(ChatEntry {
                                id: eid,
                                kind: ChatEntryKind::Notice { is_error: true },
                                text: format!("{context} 失败：{message}"),
                                attachments: Vec::new(),
                            });
                        }
                    } else if is_active_target(&g.session_id, &session_id) {
                        force_emit = true;
                        g.busy = false;
                        g.turn_started_at_ms = None;
                        g.status_message = format!("{context} 失败：{message}");
                        g.status_is_error = true;
                        let eid = g.next_entry_id;
                        g.next_entry_id += 1;
                        g.entries.push(ChatEntry {
                            id: eid,
                            kind: ChatEntryKind::Notice { is_error: true },
                            text: format!("{context} 失败：{message}"),
                            attachments: Vec::new(),
                        });
                    } else if let Some(cs) = g.session_cache.get_mut(&session_id) {
                        force_emit = true;
                        cs.busy = false;
                        cs.turn_started_at_ms = None;
                        let eid = cs.next_entry_id;
                        cs.next_entry_id += 1;
                        cs.entries.push(ChatEntry {
                            id: eid,
                            kind: ChatEntryKind::Notice { is_error: true },
                            text: format!("{context} 失败：{message}"),
                            attachments: Vec::new(),
                        });
                    }
                }
                AcpEvent::Exited => {
                    g.initialized_agents.remove(agent_id);
                    g.pending_open_for_agent.remove(agent_id);
                    if !g.connecting && agent_id == g.active_agent {
                        g.busy = false;
                        g.connected = false;
                        g.status_message = "后端已断开".to_owned();
                        g.status_is_error = true;
                        force_emit = true;
                    }
                    for cs in g.session_cache.values_mut() {
                        if cs.agent_id == agent_id {
                            cs.busy = false;
                        }
                    }
                }
            }
            let now = now_ms();
            let should_emit = if suppress_emit {
                false
            } else if force_emit {
                true
            } else if is_stream_chunk {
                !g.is_history_replay && now.saturating_sub(g.last_broadcast_ms) >= 50
            } else if is_user_chunk {
                !g.is_history_replay
            } else {
                true
            };
            if should_emit {
                g.last_broadcast_ms = now;
                let snap = build_snapshot(g);
                broadcast_locked(g, "state", &snap);
            }
        }

        let target_client = self.client_for_agent(agent_id);
        if let Some((psid, rpc_id, opt_id)) = post_perm
            && let Some(c) = self
                .client_for_session(&psid)
                .or_else(|| target_client.clone())
        {
            let _ = c.respond_permission(rpc_id, opt_id.as_deref());
        }
        if post_list && let Some(c) = target_client.as_ref() {
            let _ = c.list_sessions();
        }
        if let Some(cwd) = post_open_new
            && let Some(c) = target_client.as_ref()
        {
            let _ = c.new_session(&cwd);
        }
        if let Some((sid, cwd, seq)) = post_load
            && let Some(c) = target_client.as_ref()
        {
            let _ = c.load_session(&sid, &cwd, seq);
        }
        if let Some((sid, cwd, seq)) = post_resume
            && let Some(c) = target_client.as_ref()
        {
            let _ = c.resume_session(&sid, &cwd, seq);
        }
        for (sid, cid, val) in post_configs {
            if let Some(c) = target_client.as_ref() {
                let _ = c.set_config_option(&sid, &cid, &val);
            }
        }
        if let Some((sid, mode)) = post_mode
            && let Some(c) = target_client.as_ref()
        {
            let _ = c.set_mode(&sid, &mode);
        }
        if restart_after_turn {
            let _ = self.start_backend();
        }
        if let Some(store) = reload_store {
            let hub = self.clone();
            thread::spawn(move || {
                let meta = load_desktop_metadata(store);
                let mut g = hub.inner.lock().unwrap_or_else(|e| e.into_inner());
                if g.prefs.store == store {
                    g.desktop_meta = meta;
                    let snap = build_snapshot(&g);
                    broadcast_locked(&g, "state", &snap);
                }
            });
        }
    }
}

fn is_active_target(active_sid: &str, event_sid: &str) -> bool {
    !active_sid.is_empty() && !event_sid.is_empty() && event_sid == active_sid
}

fn should_adopt_session_opened(
    agent_id: &str,
    active_agent: &str,
    active_sid: &str,
    opened_sid: &str,
    from_history: bool,
    active_load_seq: u64,
    event_load_seq: u64,
) -> bool {
    if opened_sid.is_empty() {
        return false;
    }
    if from_history {
        active_sid == opened_sid && event_load_seq == active_load_seq
    } else {
        agent_id == active_agent && (active_sid.is_empty() || active_sid == opened_sid)
    }
}

fn resolve_session_agent<F>(
    db_agents: &BTreeMap<String, String>,
    session_agents: &BTreeMap<String, String>,
    session_id: &str,
    fallback_lookup: F,
) -> String
where
    F: FnOnce() -> Option<String>,
{
    if let Some(a) = db_agents.get(session_id) {
        return a.clone();
    }
    if let Some(a) = session_agents.get(session_id) {
        return a.clone();
    }
    fallback_lookup().unwrap_or_default()
}

fn should_handle_load_error(
    active_sid: &str,
    event_sid: &str,
    active_load_seq: u64,
    event_load_seq: u64,
) -> bool {
    !active_sid.is_empty()
        && !event_sid.is_empty()
        && active_sid == event_sid
        && event_load_seq == active_load_seq
}

fn is_agent_locked(entries: &[ChatEntry]) -> bool {
    entries.iter().any(|e| {
        matches!(
            e.kind,
            ChatEntryKind::User | ChatEntryKind::Assistant { .. } | ChatEntryKind::Tool(_)
        )
    })
}

fn sync_active_to_cache(g: &mut HubInner) {
    if g.session_id.is_empty() || g.is_history_replay || !g.session_load_ok {
        return;
    }
    let has_data = !g.entries.is_empty() || g.busy;
    if !has_data {
        return;
    }
    let sid = g.session_id.clone();
    g.session_cache.insert(
        sid.clone(),
        CachedSession {
            session_id: sid,
            agent_id: g.active_agent.clone(),
            session_title: g.session_title.clone(),
            cwd: g.cwd.clone(),
            config_options: g.config_options.clone(),
            server_modes: g.server_modes.clone(),
            current_mode_id: g.current_mode_id.clone(),
            slash_commands: g.slash_commands.clone(),
            next_entry_id: g.next_entry_id,
            entries: g.entries.clone(),
            busy: g.busy,
            turn_started_at_ms: g.turn_started_at_ms,
            context_used: g.context_used,
            context_size: g.context_size,
            last_tokens: g.last_tokens,
            active_permission: g.active_permission.clone(),
            is_history_replay: g.is_history_replay,
        },
    );
}

fn apply_cached_to_active(g: &mut HubInner, cs: CachedSession) {
    g.session_id = cs.session_id;
    g.active_agent = cs.agent_id;
    g.session_title = cs.session_title;
    g.cwd = cs.cwd;
    g.config_options = cs.config_options;
    g.server_modes = cs.server_modes;
    g.current_mode_id = cs.current_mode_id;
    g.slash_commands = cs.slash_commands;
    g.next_entry_id = cs.next_entry_id;
    g.entries = cs.entries;
    g.busy = cs.busy;
    g.turn_started_at_ms = cs.turn_started_at_ms;
    g.context_used = cs.context_used;
    g.context_size = cs.context_size;
    g.last_tokens = cs.last_tokens;
    g.active_permission = cs.active_permission;
    g.is_history_replay = cs.is_history_replay;
}

fn append_assistant_chunk(
    entries: &mut Vec<ChatEntry>,
    next_id: &mut u64,
    chunk: String,
    is_replay: bool,
) {
    let merge = entries.last().is_some_and(
        |e| matches!(e.kind, ChatEntryKind::Assistant { streaming } if streaming || is_replay),
    );
    if merge {
        if let Some(last) = entries.last_mut() {
            last.text.push_str(&chunk);
        }
    } else {
        let id = *next_id;
        *next_id += 1;
        entries.push(ChatEntry {
            id,
            kind: ChatEntryKind::Assistant {
                streaming: !is_replay,
            },
            text: chunk,
            attachments: Vec::new(),
        });
    }
}

fn append_thought_chunk(entries: &mut Vec<ChatEntry>, next_id: &mut u64, chunk: String) {
    let merge = entries
        .last()
        .is_some_and(|e| matches!(e.kind, ChatEntryKind::Thought));
    if merge {
        if let Some(last) = entries.last_mut() {
            last.text.push_str(&chunk);
        }
    } else {
        let id = *next_id;
        *next_id += 1;
        entries.push(ChatEntry {
            id,
            kind: ChatEntryKind::Thought,
            text: chunk,
            attachments: Vec::new(),
        });
    }
}

fn append_user_chunk(
    entries: &mut Vec<ChatEntry>,
    next_id: &mut u64,
    chunk: String,
    is_replay: bool,
) {
    let merge = is_replay
        && entries
            .last()
            .is_some_and(|e| matches!(e.kind, ChatEntryKind::User));
    if merge {
        if let Some(last) = entries.last_mut() {
            last.text.push_str(&chunk);
        }
    } else {
        let id = *next_id;
        *next_id += 1;
        entries.push(ChatEntry {
            id,
            kind: ChatEntryKind::User,
            text: chunk,
            attachments: Vec::new(),
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_tool_update(
    entries: &mut Vec<ChatEntry>,
    next_id: &mut u64,
    id: String,
    title: Option<String>,
    kind: Option<String>,
    status: Option<String>,
    summary: Option<String>,
    output: Option<String>,
    file_path: Option<String>,
    added_lines: usize,
    removed_lines: usize,
) {
    if let Some(entry) = entries
        .iter_mut()
        .rev()
        .find(|e| matches!(&e.kind, ChatEntryKind::Tool(info) if info.id == id))
    {
        if let ChatEntryKind::Tool(info) = &mut entry.kind {
            if let Some(t) = title {
                info.title = t;
            }
            if let Some(k) = kind {
                info.tool_kind = k;
            }
            if let Some(s) = status {
                info.status = s;
            }
            if let Some(sum) = summary {
                info.summary = sum;
            }
            if let Some(out) = output {
                info.output = out;
            }
            if let Some(fp) = file_path {
                info.file_path = Some(fp);
            }
            if added_lines > 0 {
                info.added_lines = added_lines;
            }
            if removed_lines > 0 {
                info.removed_lines = removed_lines;
            }
            if info.finished_at_ms.is_none()
                && matches!(info.status.as_str(), "completed" | "failed" | "cancelled")
            {
                info.finished_at_ms = Some(now_ms());
            }
        }
    } else {
        let st = status.unwrap_or_else(|| "in_progress".to_owned());
        let finished_at_ms =
            matches!(st.as_str(), "completed" | "failed" | "cancelled").then(now_ms);
        let eid = *next_id;
        *next_id += 1;
        entries.push(ChatEntry {
            id: eid,
            kind: ChatEntryKind::Tool(Box::new(ToolCallInfo {
                id,
                title: title.unwrap_or_else(|| "执行工具".to_owned()),
                tool_kind: kind.unwrap_or_else(|| "other".to_owned()),
                status: st,
                summary: summary.unwrap_or_default(),
                output: output.unwrap_or_default(),
                file_path,
                added_lines,
                removed_lines,
                started_at_ms: now_ms(),
                finished_at_ms,
            })),
            text: String::new(),
            attachments: Vec::new(),
        });
    }
}

fn finalize_turn_entries(entries: &mut [ChatEntry]) {
    let ts = now_ms();
    for entry in entries {
        match &mut entry.kind {
            ChatEntryKind::Assistant { streaming } if *streaming => {
                *streaming = false;
            }
            ChatEntryKind::Tool(info)
                if info.finished_at_ms.is_none()
                    && matches!(info.status.as_str(), "pending" | "in_progress" | "") =>
            {
                info.status = "completed".to_owned();
                info.finished_at_ms = Some(ts);
            }
            _ => {}
        }
    }
}

fn is_pinned(g: &HubInner, id: &str) -> bool {
    if g.prefs.unpinned_ids.iter().any(|x| x == id) {
        return false;
    }
    if g.prefs.pinned_ids.iter().any(|x| x == id) {
        return true;
    }
    g.desktop_meta.pinned_set.contains(id)
}

fn is_archived(g: &HubInner, id: &str) -> bool {
    if g.prefs.unarchived_ids.iter().any(|x| x == id) {
        return false;
    }
    if g.prefs.archived_ids.iter().any(|x| x == id) {
        return true;
    }
    g.desktop_meta.archived_set.contains(id)
}

fn is_real_project(g: &HubInner, s: &SessionSummary, home: &str) -> bool {
    let trimmed = s.cwd.trim();
    if trimmed.is_empty() || trimmed == home || trimmed == "/tmp" || trimmed == "/" {
        return false;
    }
    if g.desktop_meta
        .project_ids_by_session
        .get(&s.session_id)
        .is_some_and(|pid| pid == "outside-of-project")
    {
        return false;
    }
    true
}

fn display_title(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        "未命名对话".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn build_snapshot(g: &HubInner) -> StateSnapshot {
    let home = home_dir().to_string_lossy().into_owned();
    let deleted: BTreeSet<&str> = g.prefs.deleted_ids.iter().map(String::as_str).collect();
    let visible: Vec<&SessionSummary> = g
        .sessions
        .iter()
        .filter(|s| !deleted.contains(s.session_id.as_str()))
        .collect();

    let mut order_map: BTreeMap<&str, usize> = BTreeMap::new();
    for (idx, id) in g
        .prefs
        .pinned_ids
        .iter()
        .chain(g.desktop_meta.pinned_order.iter())
        .enumerate()
    {
        order_map.entry(id.as_str()).or_insert(idx);
    }

    let mut pinned_sessions: Vec<SessionSummary> = visible
        .iter()
        .filter(|s| is_pinned(g, &s.session_id) && !is_archived(g, &s.session_id))
        .map(|s| (*s).clone())
        .collect();
    pinned_sessions.sort_by_key(|s| {
        order_map
            .get(s.session_id.as_str())
            .copied()
            .unwrap_or(usize::MAX)
    });

    let mut project_map: BTreeMap<String, Vec<SessionSummary>> = BTreeMap::new();
    let mut recent_sessions = Vec::new();
    let mut archived_sessions = Vec::new();

    for s in visible {
        if is_archived(g, &s.session_id) {
            archived_sessions.push(s.clone());
        } else if is_pinned(g, &s.session_id) {
            continue;
        } else if is_real_project(g, s, &home) {
            project_map
                .entry(s.cwd.clone())
                .or_default()
                .push(s.clone());
        } else {
            recent_sessions.push(s.clone());
        }
    }

    let mut project_groups: Vec<ProjectGroup> = project_map
        .into_iter()
        .map(|(cwd, mut sessions)| {
            sessions.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
            let name = Path::new(&cwd)
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|n| !n.is_empty())
                .unwrap_or(&cwd)
                .to_owned();
            ProjectGroup {
                cwd,
                name,
                sessions,
            }
        })
        .collect();
    project_groups.sort_by(|a, b| {
        let ta = a.sessions.first().map_or("", |s| s.updated_at.as_str());
        let tb = b.sessions.first().map_or("", |s| s.updated_at.as_str());
        tb.cmp(ta)
    });
    recent_sessions.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    archived_sessions.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));

    let mut effective_modes = if g.server_modes.is_empty() {
        vec![
            ModeOption {
                id: "default".to_owned(),
                description: String::new(),
            },
            ModeOption {
                id: "accept-edits".to_owned(),
                description: String::new(),
            },
            ModeOption {
                id: "auto".to_owned(),
                description: String::new(),
            },
            ModeOption {
                id: "plan".to_owned(),
                description: String::new(),
            },
        ]
    } else {
        g.server_modes.clone()
    };
    if !effective_modes.iter().any(|m| m.id == UNRESTRICTED_MODE_ID) {
        effective_modes.push(ModeOption {
            id: UNRESTRICTED_MODE_ID.to_owned(),
            description: String::new(),
        });
    }

    let mut busy_session_ids: Vec<String> = g
        .session_cache
        .values()
        .filter(|cs| cs.busy)
        .map(|cs| cs.session_id.clone())
        .collect();
    if g.busy && !g.session_id.is_empty() && !busy_session_ids.contains(&g.session_id) {
        busy_session_ids.push(g.session_id.clone());
    }
    for sid in &g.external_running_sids {
        if !busy_session_ids.contains(sid) {
            busy_session_ids.push(sid.clone());
        }
    }
    let external_busy =
        !g.busy && !g.session_id.is_empty() && g.external_running_sids.contains(&g.session_id);

    StateSnapshot {
        connected: g.connected,
        connecting: g.connecting,
        server_version: g.server_version.clone(),
        agy_bin: g.agy_bin.to_string_lossy().into_owned(),
        status_message: g.status_message.clone(),
        status_is_error: g.status_is_error,
        startup_phase: g.startup.phase().as_str().to_owned(),
        cwd: g.cwd.clone(),
        session_id: g.session_id.clone(),
        session_title: g.session_title.clone(),
        prefs: g.prefs.clone(),
        account_email: if g.desktop_meta.account_email.trim().is_empty() {
            std::env::var("USER")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "user".to_owned())
        } else {
            g.desktop_meta.account_email.clone()
        },
        pinned_sessions,
        project_groups,
        recent_sessions,
        archived_sessions,
        config_options: g.config_options.clone(),
        effective_modes,
        current_mode_id: g.current_mode_id.clone(),
        current_agent: g.active_agent.clone(),
        available_agents: g.available_agents.clone(),
        agent_locked: is_agent_locked(&g.entries) || external_busy || g.is_history_replay,
        slash_commands: g.slash_commands.clone(),
        entries: g.entries.clone(),
        busy: g.busy,
        external_busy,
        busy_session_ids,
        turn_started_at_ms: g.turn_started_at_ms,
        context_used: g.context_used,
        context_size: g.context_size,
        last_tokens: g.last_tokens,
        active_permission: g.active_permission.clone(),
        quota: g.quota.clone(),
        rss_mb: current_rss_mb(),
        shell_dir_present: g.shell_dir.is_dir(),
        log_count: g.logger.len(),
    }
}

fn map_live_transcript_entries(items: Vec<LiveTranscriptEntry>) -> Vec<ChatEntry> {
    let now = now_ms();
    items
        .into_iter()
        .map(|item| match item {
            LiveTranscriptEntry::User { id, text } => ChatEntry {
                id,
                kind: ChatEntryKind::User,
                text,
                attachments: Vec::new(),
            },
            LiveTranscriptEntry::Assistant {
                id,
                text,
                streaming,
            } => ChatEntry {
                id,
                kind: ChatEntryKind::Assistant { streaming },
                text,
                attachments: Vec::new(),
            },
            LiveTranscriptEntry::Thought { id, text } => ChatEntry {
                id,
                kind: ChatEntryKind::Thought,
                text,
                attachments: Vec::new(),
            },
            LiveTranscriptEntry::Tool {
                id,
                call_id,
                title,
                tool_kind,
                status,
                summary,
                output,
                file_path,
                added_lines,
                removed_lines,
            } => {
                let finished_at_ms = (status != "in_progress").then_some(now);
                ChatEntry {
                    id,
                    kind: ChatEntryKind::Tool(Box::new(ToolCallInfo {
                        id: call_id,
                        title,
                        tool_kind,
                        status,
                        summary,
                        output,
                        file_path,
                        added_lines,
                        removed_lines,
                        started_at_ms: now,
                        finished_at_ms,
                    })),
                    text: String::new(),
                    attachments: Vec::new(),
                }
            }
            LiveTranscriptEntry::Notice { id, text, is_error } => ChatEntry {
                id,
                kind: ChatEntryKind::Notice { is_error },
                text,
                attachments: Vec::new(),
            },
        })
        .collect()
}

fn broadcast_locked<T: Serialize>(g: &HubInner, event_name: &str, payload: &T) {
    let Ok(json_text) = serde_json::to_string(payload) else {
        return;
    };
    let frame = format!("event: {event_name}\ndata: {json_text}\n\n");
    g.event_bus.publish(frame);
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use super::{CachedSession, ChatEntry, ChatEntryKind, apply_cached_to_active, is_agent_locked};
    use crate::acp_client::ImageAttachment;

    #[test]
    fn agent_lock_triggers_only_after_conversation_starts() {
        assert!(!is_agent_locked(&[]));
        let notice_only = vec![ChatEntry {
            id: 1,
            kind: ChatEntryKind::Notice { is_error: false },
            text: "ready".to_owned(),
            attachments: Vec::new(),
        }];
        assert!(!is_agent_locked(&notice_only));
        let with_user = vec![ChatEntry {
            id: 2,
            kind: ChatEntryKind::User,
            text: "hi".to_owned(),
            attachments: Vec::<ImageAttachment>::new(),
        }];
        assert!(is_agent_locked(&with_user));
    }

    #[test]
    fn cached_session_preserves_busy_flag_type() {
        let cs = CachedSession {
            session_id: "s1".to_owned(),
            agent_id: "pojia".to_owned(),
            session_title: "t".to_owned(),
            cwd: "/tmp".to_owned(),
            config_options: Vec::new(),
            server_modes: Vec::new(),
            current_mode_id: "auto".to_owned(),
            slash_commands: Vec::new(),
            next_entry_id: 2,
            entries: Vec::new(),
            busy: true,
            turn_started_at_ms: Some(123),
            context_used: 10,
            context_size: 100,
            last_tokens: 5,
            active_permission: None,
            is_history_replay: false,
        };
        assert!(cs.busy);
        assert_eq!(cs.agent_id, "pojia");
        let _ = apply_cached_to_active;
    }

    #[test]
    fn live_transcript_parser_pairs_tools_and_tracks_running() {
        let jsonl = concat!(
            r#"{"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","status":"DONE","content":"<USER_REQUEST>\nhello\n</USER_REQUEST>\n<ADDITIONAL_METADATA>x</ADDITIONAL_METADATA>"}"#,
            "\n",
            r#"{"step_index":1,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","thinking":"plan","tool_calls":[{"name":"write_file","args":{"Path":"\"/tmp/a.rs\"","Content":"\"fn a() {}\nfn b() {}\""}}]}"#,
            "\n",
            r#"{"step_index":2,"source":"MODEL","type":"GENERIC","status":"RUNNING","content":"running..."}"#,
            "\n",
            r#"{"step_index":3,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","content":"working on it"}"#,
            "\n",
        );
        let (items, running) = crate::local_data::parse_live_transcript_jsonl(jsonl);
        assert!(running);
        let mapped = super::map_live_transcript_entries(items);
        assert_eq!(mapped.len(), 4);
        assert!(matches!(mapped[0].kind, ChatEntryKind::User) && mapped[0].text == "hello");
        assert!(matches!(mapped[1].kind, ChatEntryKind::Thought) && mapped[1].text == "plan");
        match &mapped[2].kind {
            ChatEntryKind::Tool(t) => {
                assert_eq!(t.tool_kind, "edit");
                assert_eq!(t.status, "in_progress");
                assert_eq!(t.file_path.as_deref(), Some("/tmp/a.rs"));
                assert_eq!(t.added_lines, 2);
            }
            other => panic!("expected tool entry, got {other:?}"),
        }
        assert!(
            matches!(
                mapped[3].kind,
                ChatEntryKind::Assistant { streaming: false }
            ) && mapped[3].text == "working on it"
        );
        assert_eq!(
            crate::local_data::split_transcript_model_and_effort("gemini-helium-xhigh"),
            ("gemini-helium".to_owned(), "xhigh".to_owned())
        );
        assert_eq!(
            crate::local_data::split_transcript_model_and_effort("orchestrator-neon"),
            ("orchestrator-neon".to_owned(), String::new())
        );
    }

    #[test]
    fn stale_history_load_never_hijacks_active_session() {
        assert!(!super::should_adopt_session_opened(
            "pojia", "pojia", "sid-b", "sid-a", true, 3, 3
        ));
        assert!(!super::should_adopt_session_opened(
            "pojia", "pojia", "sid-b", "sid-b", true, 3, 1
        ));
        assert!(!super::should_adopt_session_opened(
            "pojia", "pojia", "sid-b", "", true, 3, 3
        ));
        assert!(super::should_adopt_session_opened(
            "pojia", "pojia", "sid-b", "sid-b", true, 3, 3
        ));
        assert!(super::should_adopt_session_opened(
            "pojia", "pojia", "", "sid-new", false, 3, 0
        ));
        // Late "was closed while loading" error from superseded load_seq=1 on the SAME sid-a
        // must be silently ignored once load_seq=3 is active.
        assert!(!super::should_handle_load_error("sid-a", "sid-a", 3, 1));
        assert!(!super::should_handle_load_error("sid-a", "sid-b", 3, 3));
        assert!(!super::should_handle_load_error("sid-a", "", 3, 3));
        assert!(super::should_handle_load_error("sid-a", "sid-a", 3, 3));
        assert!(!super::is_active_target("sid-b", ""));
        assert!(!super::is_active_target("sid-b", "sid-a"));
        assert!(super::is_active_target("sid-b", "sid-b"));
    }

    #[test]
    fn session_agent_resolves_per_session_never_bleeding_active_agent() {
        let mut db = std::collections::BTreeMap::new();
        db.insert("sid-main".to_owned(), String::new());
        db.insert("sid-pojia".to_owned(), "pojia".to_owned());
        let mut mem = std::collections::BTreeMap::new();
        mem.insert("sid-fresh".to_owned(), "pojia".to_owned());

        assert_eq!(
            super::resolve_session_agent(&db, &mem, "sid-main", || Some("pojia".to_owned())),
            ""
        );
        assert_eq!(
            super::resolve_session_agent(&db, &mem, "sid-pojia", || None),
            "pojia"
        );
        assert_eq!(
            super::resolve_session_agent(&db, &mem, "sid-fresh", || None),
            "pojia"
        );
        assert_eq!(
            super::resolve_session_agent(&db, &mem, "sid-unknown", || None),
            ""
        );
    }
}
