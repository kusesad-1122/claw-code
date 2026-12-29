//! ACP v1 JSON-RPC 2.0 stdio server for `claw acp --stdio`.
//!
//! Bridges standard ACP clients (including the native Claw Code desktop GUI)
//! directly to `claw-code`'s `ConversationRuntime`, `api`, `tools`, `commands`,
//! `plugins`, and `.claw/sessions/` persistence. All protocol messages travel
//! on stdout as newline-delimited JSON-RPC 2.0; diagnostics go strictly to stderr.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use api::{model_family_identity_for, resolve_model_alias};
use commands::slash_command_specs;
use runtime::{
    load_system_prompt, ConfigLoader, ContentBlock, ConversationEvent, ConversationMessage,
    ConversationRuntime, MessageRole, PermissionMode, PermissionPromptDecision, PermissionPrompter,
    PermissionRequest, Session, SessionStore, TurnInterruptSignal, UsageTracker,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{
    build_runtime_plugin_state_with_loader, permission_policy, provider_config_from_runtime,
    resolve_repl_model, AnthropicRuntimeClient, CliToolExecutor, TerminalTail, DEFAULT_DATE,
};

const MAX_DIFF_SNAPSHOT_BYTES: u64 = 512 * 1024;
const MAX_TITLE_CHARS: usize = 60;
const ACP_PROTOCOL_VERSION: u64 = 1;
const ACP_MODEL_OPTIONS: &[(&str, &str, &str)] = &[
    ("opus", "Claude Opus 4.7", "Anthropic · 高能力推理"),
    ("sonnet", "Claude Sonnet 4.6", "Anthropic · 均衡默认"),
    ("haiku", "Claude Haiku 4.5", "Anthropic · 快速轻量"),
    ("gpt-5.4", "GPT-5.4", "OpenAI 兼容 · 旗舰"),
    ("gpt-4.1", "GPT-4.1", "OpenAI 兼容 · 1M 上下文"),
    ("gpt-4.1-mini", "GPT-4.1 Mini", "OpenAI 兼容 · 轻量"),
    ("grok-3", "Grok 3", "xAI"),
    ("grok-3-mini", "Grok 3 Mini", "xAI · 快速"),
    ("kimi", "Kimi K2.5", "DashScope OpenAI 兼容"),
    ("qwen-max", "Qwen Max", "DashScope OpenAI 兼容"),
    ("qwen-plus", "Qwen Plus", "DashScope OpenAI 兼容"),
];
const ACP_EFFORT_OPTIONS: &[(&str, &str, &str)] = &[
    ("default", "默认", "跟随模型默认推理策略"),
    ("low", "低", "低延迟、精简思考"),
    ("medium", "中", "均衡思考深度"),
    ("high", "高", "深度推理"),
];
const ACP_MODES: &[(&str, &str)] = &[
    (
        "default",
        "请求审查：默认只读基线，修改或执行敏感操作前先询问。",
    ),
    ("auto", "自动：工作区内可直接读写文件，高风险命令仍需确认。"),
    (
        "unrestricted",
        "极速：完全放行所有工具调用（danger-full-access）。",
    ),
];

/// Live streaming delta emitted from `AnthropicRuntimeClient::consume_stream`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamDelta {
    Text(String),
    Thinking(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GuiSessionRecord {
    session_id: String,
    cwd: String,
    #[serde(default)]
    path: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    updated_at: String,
    #[serde(default)]
    model: String,
    #[serde(default)]
    pinned: bool,
    #[serde(default)]
    archived: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct GuiSessionIndex {
    #[serde(default)]
    sessions: Vec<GuiSessionRecord>,
}

struct SessionState {
    cwd: PathBuf,
    path: PathBuf,
    session: Session,
    model: String,
    thought_level: String,
    mode_id: String,
    title: String,
}

struct ActiveTurn {
    interrupt: TurnInterruptSignal,
}

struct PendingPermission {
    tx: Sender<Option<String>>,
    interrupt: TurnInterruptSignal,
}

struct ServerShared {
    stdout: Mutex<io::Stdout>,
    next_rpc_id: AtomicU64,
    cwd_lock: Mutex<()>,
    default_model: String,
    default_mode_id: String,
    sandbox: bool,
    sessions: Mutex<BTreeMap<String, SessionState>>,
    active_turns: Mutex<BTreeMap<String, ActiveTurn>>,
    pending_permissions: Mutex<BTreeMap<u64, PendingPermission>>,
    index_lock: Mutex<()>,
}

impl ServerShared {
    fn write_json(&self, value: &Value) -> Result<(), String> {
        let mut bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
        bytes.push(b'\n');
        let mut out = self.stdout.lock().unwrap_or_else(|e| e.into_inner());
        out.write_all(&bytes)
            .and_then(|()| out.flush())
            .map_err(|e| format!("failed to write ACP stdout: {e}"))
    }

    fn send_result(&self, id: Value, result: Value) {
        if let Err(err) = self.write_json(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": result,
        })) {
            eprintln!("claw acp: {err}");
        }
    }

    fn send_error(&self, id: Value, code: i64, message: &str) {
        if let Err(err) = self.write_json(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": code, "message": message },
        })) {
            eprintln!("claw acp: {err}");
        }
    }

    fn send_update(&self, session_id: &str, update: Value) {
        if let Err(err) = self.write_json(&json!({
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": {
                "sessionId": session_id,
                "update": update,
            }
        })) {
            eprintln!("claw acp: {err}");
        }
    }

    fn request_permission(
        &self,
        session_id: &str,
        request: &PermissionRequest,
        interrupt: &TurnInterruptSignal,
    ) -> PermissionPromptDecision {
        let rpc_id = self.next_rpc_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel::<Option<String>>();
        {
            let mut pending = self
                .pending_permissions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            pending.insert(
                rpc_id,
                PendingPermission {
                    tx,
                    interrupt: interrupt.clone(),
                },
            );
        }

        let input_value: Value = serde_json::from_str(&request.input)
            .unwrap_or_else(|_| Value::String(request.input.clone()));
        let kind = tool_kind_for(&request.tool_name);
        let payload = json!({
            "jsonrpc": "2.0",
            "id": rpc_id,
            "method": "session/request_permission",
            "params": {
                "sessionId": session_id,
                "toolCall": {
                    "toolCallId": format!("perm-{rpc_id}"),
                    "title": format!("请求许可：{}", request.tool_name),
                    "kind": kind,
                    "status": "pending",
                    "rawInput": input_value,
                },
                "options": [
                    { "optionId": "allow_once", "name": "允许本次", "kind": "allow_once" },
                    { "optionId": "reject_once", "name": "拒绝", "kind": "reject_once" }
                ]
            }
        });
        if let Err(err) = self.write_json(&payload) {
            let mut pending = self
                .pending_permissions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            pending.remove(&rpc_id);
            return PermissionPromptDecision::Deny { reason: err };
        }

        let decision = wait_for_permission(rx, interrupt);
        {
            let mut pending = self
                .pending_permissions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            pending.remove(&rpc_id);
        }
        match decision.as_deref() {
            Some("allow_once" | "allow_always") => PermissionPromptDecision::Allow,
            _ => PermissionPromptDecision::Deny {
                reason: format!(
                    "tool '{}' denied in GUI permission prompt",
                    request.tool_name
                ),
            },
        }
    }

    fn record_session_index(&self, state: &SessionState) {
        let _guard = self.index_lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut index = load_gui_session_index();
        let updated_at = format_iso8601_utc(state.session.updated_at_ms);
        if let Some(existing) = index
            .sessions
            .iter_mut()
            .find(|item| item.session_id == state.session.session_id)
        {
            existing.cwd = state.cwd.display().to_string();
            existing.path = state.path.display().to_string();
            if !state.title.is_empty() {
                existing.title = state.title.clone();
            }
            existing.updated_at = updated_at;
            existing.model = state.model.clone();
        } else {
            index.sessions.push(GuiSessionRecord {
                session_id: state.session.session_id.clone(),
                cwd: state.cwd.display().to_string(),
                path: state.path.display().to_string(),
                title: state.title.clone(),
                updated_at,
                model: state.model.clone(),
                pinned: false,
                archived: false,
            });
        }
        if let Err(err) = save_gui_session_index(&index) {
            eprintln!("claw acp: failed to update session index: {err}");
        }
    }
}

fn wait_for_permission(
    rx: Receiver<Option<String>>,
    interrupt: &TurnInterruptSignal,
) -> Option<String> {
    loop {
        if interrupt.is_interrupted() {
            return None;
        }
        match rx.recv_timeout(Duration::from_millis(120)) {
            Ok(option) => return option,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => return None,
        }
    }
}

struct AcpPermissionPrompter {
    shared: Arc<ServerShared>,
    session_id: String,
    interrupt: TurnInterruptSignal,
}

impl PermissionPrompter for AcpPermissionPrompter {
    fn decide(&mut self, request: &PermissionRequest) -> PermissionPromptDecision {
        // In GUI `default` ("请求审查") mode, let pure read-only inspection run silently
        // and prompt the user for any mutating or shell/network action.
        if request.required_mode == PermissionMode::ReadOnly {
            return PermissionPromptDecision::Allow;
        }
        self.shared
            .request_permission(&self.session_id, request, &self.interrupt)
    }
}

struct CwdGuard<'a> {
    _lock: std::sync::MutexGuard<'a, ()>,
    previous: Option<PathBuf>,
}

impl<'a> CwdGuard<'a> {
    fn enter(lock: &'a Mutex<()>, target: &Path) -> Self {
        let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let previous = env::current_dir().ok();
        if target.is_dir() {
            let _ = env::set_current_dir(target);
        }
        Self {
            _lock: guard,
            previous,
        }
    }
}

impl Drop for CwdGuard<'_> {
    fn drop(&mut self) {
        if let Some(prev) = self.previous.take() {
            let _ = env::set_current_dir(prev);
        }
    }
}

/// Runs the blocking ACP v1 stdio JSON-RPC 2.0 server until stdin closes.
pub fn run_stdio_server(
    requested_model: String,
    initial_permission_mode: PermissionMode,
    sandbox: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let default_model =
        resolve_repl_model(requested_model).unwrap_or_else(|_| "claude-sonnet-4-6".to_string());
    let default_mode_id = mode_id_from_permission(initial_permission_mode).to_string();
    let shared = Arc::new(ServerShared {
        stdout: Mutex::new(io::stdout()),
        next_rpc_id: AtomicU64::new(100_000),
        cwd_lock: Mutex::new(()),
        default_model,
        default_mode_id,
        sandbox,
        sessions: Mutex::new(BTreeMap::new()),
        active_turns: Mutex::new(BTreeMap::new()),
        pending_permissions: Mutex::new(BTreeMap::new()),
        index_lock: Mutex::new(()),
    });

    let stdin = io::stdin();
    let mut reader = BufReader::with_capacity(64 * 1024, stdin.lock());
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    dispatch_line(&shared, trimmed);
                }
            }
            Err(err) => {
                eprintln!("claw acp: stdin read error: {err}");
                break;
            }
        }
    }
    Ok(())
}

fn dispatch_line(shared: &Arc<ServerShared>, line: &str) {
    let msg: Value = match serde_json::from_str(line) {
        Ok(value) => value,
        Err(err) => {
            shared.send_error(Value::Null, -32700, &format!("parse error: {err}"));
            return;
        }
    };

    // Handle responses to server-initiated requests (e.g. `session/request_permission`).
    if msg.get("method").is_none() {
        if let Some(id) = msg.get("id").and_then(Value::as_u64) {
            let option_id = msg
                .get("result")
                .and_then(|r| r.get("outcome"))
                .and_then(|o| {
                    if o.get("outcome").and_then(Value::as_str) == Some("selected") {
                        o.get("optionId")
                            .and_then(Value::as_str)
                            .map(ToOwned::to_owned)
                    } else {
                        None
                    }
                });
            let pending = shared
                .pending_permissions
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&id);
            if let Some(entry) = pending {
                let _ = entry.tx.send(option_id);
            }
        }
        return;
    }

    let id = msg.get("id").cloned().unwrap_or(Value::Null);
    let method = msg
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let params = msg.get("params").cloned().unwrap_or(Value::Null);

    match method {
        "initialize" => handle_initialize(shared, id),
        "session/list" => handle_session_list(shared, id),
        "session/new" => handle_session_new(shared, id, &params),
        "session/load" => handle_session_open(shared, id, &params, true),
        "session/resume" => handle_session_open(shared, id, &params, false),
        "session/prompt" => handle_session_prompt(Arc::clone(shared), id, params),
        "session/cancel" => handle_session_cancel(shared, id, &params),
        "session/set_config_option" => handle_set_config_option(shared, id, &params),
        "session/set_mode" => handle_set_mode(shared, id, &params),
        other => {
            if !id.is_null() {
                shared.send_error(id, -32601, &format!("method not found: {other}"));
            }
        }
    }
}

fn handle_initialize(shared: &Arc<ServerShared>, id: Value) {
    shared.send_result(
        id,
        json!({
            "protocolVersion": ACP_PROTOCOL_VERSION,
            "agentCapabilities": {
                "loadSession": true,
                "promptCapabilities": {
                    "image": false,
                    "audio": false,
                    "embeddedContext": true
                }
            },
            "agentInfo": {
                "name": "claw-code",
                "title": "Claw Code",
                "version": env!("CARGO_PKG_VERSION")
            }
        }),
    );
}

fn handle_session_list(shared: &Arc<ServerShared>, id: Value) {
    let mut by_id: BTreeMap<String, GuiSessionRecord> = BTreeMap::new();
    let index = load_gui_session_index();
    for rec in index.sessions {
        if !rec.path.is_empty() && !Path::new(&rec.path).is_file() {
            continue;
        }
        by_id.insert(rec.session_id.clone(), rec);
    }

    if let Ok(cwd) = env::current_dir() {
        if let Ok(store) = SessionStore::from_cwd(&cwd) {
            if let Ok(managed) = store.list_sessions() {
                for item in managed {
                    by_id
                        .entry(item.id.clone())
                        .or_insert_with(|| GuiSessionRecord {
                            session_id: item.id,
                            cwd: cwd.display().to_string(),
                            path: item.path.display().to_string(),
                            title: String::new(),
                            updated_at: format_iso8601_utc(item.updated_at_ms),
                            model: String::new(),
                            pinned: false,
                            archived: false,
                        });
                }
            }
        }
    }

    let mut sessions: Vec<GuiSessionRecord> = by_id.into_values().collect();
    sessions.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    let payload: Vec<Value> = sessions
        .into_iter()
        .map(|s| {
            json!({
                "sessionId": s.session_id,
                "cwd": s.cwd,
                "title": s.title,
                "updatedAt": s.updated_at,
            })
        })
        .collect();
    shared.send_result(id, json!({ "sessions": payload }));
}

fn handle_session_new(shared: &Arc<ServerShared>, id: Value, params: &Value) {
    let cwd = resolve_requested_cwd(params);
    let store = match SessionStore::from_cwd(&cwd) {
        Ok(s) => s,
        Err(err) => {
            shared.send_error(id, -32000, &format!("session store error: {err}"));
            return;
        }
    };
    let mut session = Session::new().with_workspace_root(&cwd);
    session.model = Some(shared.default_model.clone());
    let handle = store.create_handle(&session.session_id);
    session = session.with_persistence_path(&handle.path);
    if let Err(err) = session.save_to_path(&handle.path) {
        shared.send_error(id, -32000, &format!("failed to create session: {err}"));
        return;
    }
    let session_id = session.session_id.clone();
    let state = SessionState {
        cwd,
        path: handle.path,
        session,
        model: shared.default_model.clone(),
        thought_level: "default".to_string(),
        mode_id: shared.default_mode_id.clone(),
        title: String::new(),
    };
    shared.record_session_index(&state);
    let config_options = build_config_options(&state.model, &state.thought_level);
    let modes = build_modes_payload(&state.mode_id);
    shared
        .sessions
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(session_id.clone(), state);

    shared.send_result(
        id,
        json!({
            "sessionId": session_id,
            "configOptions": config_options,
            "modes": modes,
        }),
    );
    emit_available_commands(shared, &session_id);
}

fn handle_session_open(
    shared: &Arc<ServerShared>,
    id: Value,
    params: &Value,
    replay_history: bool,
) {
    let Some(session_id) = params
        .get("sessionId")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    else {
        shared.send_error(id, -32602, "missing sessionId");
        return;
    };

    let (cwd, path, index_title, index_model) = match resolve_session_location(session_id, params) {
        Some(loc) => loc,
        None => {
            shared.send_error(id, -32004, &format!("session not found: {session_id}"));
            return;
        }
    };

    let session = match Session::load_from_path(&path) {
        Ok(s) => s,
        Err(err) => {
            shared.send_error(id, -32000, &format!("failed to load session: {err}"));
            return;
        }
    };

    let title = if !index_title.is_empty() {
        index_title
    } else {
        derive_title_from_session(&session)
    };
    let model = session
        .model
        .clone()
        .filter(|m| !m.trim().is_empty())
        .or_else(|| (!index_model.is_empty()).then_some(index_model))
        .unwrap_or_else(|| shared.default_model.clone());
    let thought_level = "default".to_string();
    let mode_id = shared.default_mode_id.clone();

    if replay_history {
        replay_session_messages(shared, session_id, &session.messages);
    }

    let state = SessionState {
        cwd,
        path,
        session,
        model: model.clone(),
        thought_level: thought_level.clone(),
        mode_id: mode_id.clone(),
        title,
    };
    shared.record_session_index(&state);
    shared
        .sessions
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(session_id.to_string(), state);

    shared.send_result(
        id,
        json!({
            "sessionId": session_id,
            "configOptions": build_config_options(&model, &thought_level),
            "modes": build_modes_payload(&mode_id),
        }),
    );
    emit_available_commands(shared, session_id);
}

fn replay_session_messages(
    shared: &ServerShared,
    session_id: &str,
    messages: &[ConversationMessage],
) {
    for message in messages {
        match message.role {
            MessageRole::User => {
                for block in &message.blocks {
                    if let ContentBlock::Text { text } = block {
                        if !text.is_empty() {
                            shared.send_update(
                                session_id,
                                json!({
                                    "sessionUpdate": "user_message_chunk",
                                    "content": { "type": "text", "text": text }
                                }),
                            );
                        }
                    }
                }
            }
            MessageRole::Assistant => {
                for block in &message.blocks {
                    match block {
                        ContentBlock::Thinking { thinking, .. } if !thinking.is_empty() => {
                            shared.send_update(
                                session_id,
                                json!({
                                    "sessionUpdate": "agent_thought_chunk",
                                    "content": { "type": "text", "text": thinking }
                                }),
                            );
                        }
                        ContentBlock::Text { text } if !text.is_empty() => {
                            shared.send_update(
                                session_id,
                                json!({
                                    "sessionUpdate": "agent_message_chunk",
                                    "content": { "type": "text", "text": text }
                                }),
                            );
                        }
                        ContentBlock::ToolUse { id, name, input } => {
                            let raw_input: Value = serde_json::from_str(input)
                                .unwrap_or_else(|_| Value::String(input.clone()));
                            shared.send_update(
                                session_id,
                                json!({
                                    "sessionUpdate": "tool_call",
                                    "toolCallId": id,
                                    "title": name,
                                    "kind": tool_kind_for(name),
                                    "status": "in_progress",
                                    "rawInput": raw_input,
                                }),
                            );
                        }
                        _ => {}
                    }
                }
            }
            MessageRole::Tool => {
                for block in &message.blocks {
                    if let ContentBlock::ToolResult {
                        tool_use_id,
                        tool_name,
                        output,
                        is_error,
                    } = block
                    {
                        shared.send_update(
                            session_id,
                            json!({
                                "sessionUpdate": "tool_call_update",
                                "toolCallId": tool_use_id,
                                "title": tool_name,
                                "kind": tool_kind_for(tool_name),
                                "status": if *is_error { "failed" } else { "completed" },
                                "rawOutput": output,
                            }),
                        );
                    }
                }
            }
            MessageRole::System => {}
        }
    }
}

fn handle_session_prompt(shared: Arc<ServerShared>, id: Value, params: Value) {
    let Some(session_id) = params
        .get("sessionId")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
    else {
        shared.send_error(id, -32602, "missing sessionId");
        return;
    };

    let (prompt_text, image_count) = extract_prompt_content(&params);
    if prompt_text.trim().is_empty() && image_count == 0 {
        shared.send_error(id, -32602, "prompt cannot be empty");
        return;
    }

    let interrupt = TurnInterruptSignal::new();
    {
        let mut active = shared
            .active_turns
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if active.contains_key(&session_id) {
            shared.send_error(id, -32001, "turn already in progress for this session");
            return;
        }
        active.insert(
            session_id.clone(),
            ActiveTurn {
                interrupt: interrupt.clone(),
            },
        );
    }

    thread::spawn(move || {
        let effective_prompt = if image_count > 0 {
            shared.send_update(
                &session_id,
                json!({
                    "sessionUpdate": "agent_message_chunk",
                    "content": {
                        "type": "text",
                        "text": format!("> 注：当前 `claw acp --stdio` 暂不直接转发图片附件（收到 {image_count} 张），已继续处理文本内容。\n\n")
                    }
                }),
            );
            if prompt_text.trim().is_empty() {
                "请说明你无法直接看到图片附件，并等待用户以文字补充细节。".to_string()
            } else {
                prompt_text
            }
        } else {
            prompt_text
        };

        let result = run_prompt_turn(&shared, &session_id, &effective_prompt, &interrupt);
        shared
            .active_turns
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&session_id);

        match result {
            Ok((stop_reason, total_tokens)) => {
                shared.send_result(
                    id,
                    json!({
                        "stopReason": stop_reason,
                        "usage": { "totalTokens": total_tokens }
                    }),
                );
            }
            Err(err) => {
                shared.send_error(id, -32000, &err);
            }
        }
    });
}

fn run_prompt_turn(
    shared: &Arc<ServerShared>,
    session_id: &str,
    prompt_text: &str,
    interrupt: &TurnInterruptSignal,
) -> Result<(&'static str, u64), String> {
    let (cwd, path, mut session, model, thought_level, mode_id, existing_title) = {
        let sessions = shared.sessions.lock().unwrap_or_else(|e| e.into_inner());
        let Some(state) = sessions.get(session_id) else {
            return Err(format!("session not loaded: {session_id}"));
        };
        (
            state.cwd.clone(),
            state.path.clone(),
            state.session.clone(),
            state.model.clone(),
            state.thought_level.clone(),
            state.mode_id.clone(),
            state.title.clone(),
        )
    };

    if let Some(reply) = handle_local_slash_command(
        shared,
        session_id,
        prompt_text,
        &cwd,
        &mut session,
        &model,
        &mode_id,
    )? {
        shared.send_update(
            session_id,
            json!({
                "sessionUpdate": "agent_message_chunk",
                "content": { "type": "text", "text": reply }
            }),
        );
        let _ = session.save_to_path(&path);
        update_session_snapshot(shared, session_id, session, &existing_title, None);
        return Ok(("end_turn", 0));
    }

    let (system_prompt, runtime_plugin_state) = {
        let _cwd = CwdGuard::enter(&shared.cwd_lock, &cwd);
        let system_prompt = load_system_prompt(
            cwd.clone(),
            DEFAULT_DATE,
            env::consts::OS,
            "unknown",
            &model,
            api::model_family_identity_for(&model),
        )
        .map_err(|e| format!("failed to build system prompt: {e}"))?;
        let loader = ConfigLoader::default_for(&cwd);
        let runtime_config = loader
            .load()
            .map_err(|e| format!("failed to load config: {e}"))?;
        let state = build_runtime_plugin_state_with_loader(&cwd, &loader, &runtime_config)
            .map_err(|e| format!("failed to initialize plugins/tools: {e}"))?;
        (system_prompt, state)
    };

    if session.model.is_none() {
        session.model = Some(model.clone());
    }
    let perm_mode = permission_from_mode_id(&mode_id);
    let crate::RuntimePluginState {
        feature_config,
        max_output_tokens,
        tool_registry,
        plugin_registry,
        mcp_state,
    } = runtime_plugin_state;
    plugin_registry
        .initialize()
        .map_err(|e| format!("plugin init failed: {e}"))?;
    let policy = permission_policy(perm_mode, &feature_config, &tool_registry)?;
    let provider_config = provider_config_from_runtime(feature_config.provider())
        .map_err(|e| format!("provider config failed: {e}"))?;

    let mut client = AnthropicRuntimeClient::new(
        session_id,
        model.clone(),
        true,
        false,
        TerminalTail::new(),
        None,
        tool_registry.clone(),
        None,
        provider_config,
        max_output_tokens,
    )
    .map_err(|e| e.to_string())?;
    let effort_opt =
        (thought_level != "default" && !thought_level.is_empty()).then(|| thought_level.clone());
    client.set_reasoning_effort(effort_opt);
    client.set_turn_interrupt_signal(interrupt.clone());

    let shared_stream = Arc::clone(shared);
    let sid_stream = session_id.to_string();
    client.set_stream_callback(Arc::new(move |delta| match delta {
        StreamDelta::Text(text) => {
            shared_stream.send_update(
                &sid_stream,
                json!({
                    "sessionUpdate": "agent_message_chunk",
                    "content": { "type": "text", "text": text }
                }),
            );
        }
        StreamDelta::Thinking(text) => {
            shared_stream.send_update(
                &sid_stream,
                json!({
                    "sessionUpdate": "agent_thought_chunk",
                    "content": { "type": "text", "text": text }
                }),
            );
        }
    }));

    let tool_executor = AcpToolExecutor {
        inner: CliToolExecutor::new(None, false, TerminalTail::new(), tool_registry, mcp_state),
        shared: Arc::clone(shared),
        cwd: cwd.clone(),
        last_snapshots: BTreeMap::new(),
    };

    let diff_snapshots = Arc::new(Mutex::new(BTreeMap::<String, (PathBuf, String)>::new()));
    let shared_events = Arc::clone(shared);
    let sid_events = session_id.to_string();
    let cwd_events = cwd.clone();
    let snaps_events = Arc::clone(&diff_snapshots);
    let event_cb = Arc::new(move |event: ConversationEvent| match event {
        ConversationEvent::ToolUse {
            tool_use_id,
            tool_name,
            input,
        } => {
            let raw_input: Value =
                serde_json::from_str(&input).unwrap_or_else(|_| Value::String(input.clone()));
            if matches!(tool_name.as_str(), "edit_file" | "write_file") {
                if let Some(path_str) = raw_input.get("path").and_then(Value::as_str) {
                    let full_path = resolve_tool_path(&cwd_events, path_str);
                    let old_text = read_snapshot_text(&full_path).unwrap_or_default();
                    snaps_events
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .insert(tool_use_id.clone(), (full_path, old_text));
                }
            }
            shared_events.send_update(
                &sid_events,
                json!({
                    "sessionUpdate": "tool_call",
                    "toolCallId": tool_use_id,
                    "title": tool_name,
                    "kind": tool_kind_for(&tool_name),
                    "status": "in_progress",
                    "rawInput": raw_input,
                }),
            );
        }
        ConversationEvent::ToolResult {
            tool_use_id,
            tool_name,
            output,
            is_error,
        } => {
            let mut update = json!({
                "sessionUpdate": "tool_call_update",
                "toolCallId": tool_use_id,
                "title": tool_name,
                "kind": tool_kind_for(&tool_name),
                "status": if is_error { "failed" } else { "completed" },
                "rawOutput": output,
            });
            if !is_error {
                if let Some((full_path, old_text)) = snaps_events
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&tool_use_id)
                {
                    if let Some(new_text) = read_snapshot_text(&full_path) {
                        update["content"] = json!([{
                            "type": "diff",
                            "path": full_path.display().to_string(),
                            "oldText": old_text,
                            "newText": new_text,
                        }]);
                    }
                }
            }
            shared_events.send_update(&sid_events, update);
        }
        ConversationEvent::AgentBegin { .. } | ConversationEvent::AgentEnd { .. } => {}
    });

    let mut runtime = ConversationRuntime::new_with_features(
        session,
        client,
        tool_executor,
        policy,
        system_prompt,
        &feature_config,
    )
    .with_turn_interrupt_signal(interrupt.clone())
    .with_event_callback(event_cb);

    let mut prompter = AcpPermissionPrompter {
        shared: Arc::clone(shared),
        session_id: session_id.to_string(),
        interrupt: interrupt.clone(),
    };
    let summary = runtime
        .run_turn(prompt_text, Some(&mut prompter))
        .map_err(|e| e.to_string())?;
    let _ = plugin_registry.shutdown();

    let updated_session = runtime.session().clone();
    let _ = updated_session.save_to_path(&path);

    let tracker = UsageTracker::from_session(&updated_session);
    let cumulative = tracker.cumulative_usage();
    let used_tokens = u64::from(cumulative.input_tokens)
        + u64::from(cumulative.output_tokens)
        + u64::from(cumulative.cache_read_input_tokens)
        + u64::from(cumulative.cache_creation_input_tokens);
    let context_size = u64::from(context_window_for_model(&model));
    shared.send_update(
        session_id,
        json!({
            "sessionUpdate": "usage_update",
            "used": used_tokens,
            "size": context_size,
        }),
    );

    let new_title = if existing_title.is_empty() {
        let candidate = make_title_snippet(prompt_text);
        if !candidate.is_empty() {
            shared.send_update(
                session_id,
                json!({
                    "sessionUpdate": "session_info_update",
                    "title": candidate,
                }),
            );
            Some(candidate)
        } else {
            None
        }
    } else {
        None
    };

    update_session_snapshot(
        shared,
        session_id,
        updated_session,
        &existing_title,
        new_title,
    );

    let turn_tokens = u64::from(summary.usage.input_tokens)
        + u64::from(summary.usage.output_tokens)
        + u64::from(summary.usage.cache_read_input_tokens)
        + u64::from(summary.usage.cache_creation_input_tokens);
    let stop_reason = if summary.interrupted {
        "cancelled"
    } else {
        "end_turn"
    };
    Ok((stop_reason, turn_tokens))
}

fn update_session_snapshot(
    shared: &Arc<ServerShared>,
    session_id: &str,
    session: Session,
    existing_title: &str,
    new_title: Option<String>,
) {
    let maybe_copy = {
        let mut sessions = shared.sessions.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(state) = sessions.get_mut(session_id) {
            state.session = session;
            if let Some(title) = new_title {
                state.title = title;
            } else if state.title.is_empty() && !existing_title.is_empty() {
                state.title = existing_title.to_string();
            }
            Some(SessionState {
                cwd: state.cwd.clone(),
                path: state.path.clone(),
                session: state.session.clone(),
                model: state.model.clone(),
                thought_level: state.thought_level.clone(),
                mode_id: state.mode_id.clone(),
                title: state.title.clone(),
            })
        } else {
            None
        }
    };
    if let Some(copy) = maybe_copy {
        shared.record_session_index(&copy);
    }
}

struct AcpToolExecutor {
    inner: CliToolExecutor,
    shared: Arc<ServerShared>,
    cwd: PathBuf,
    last_snapshots: BTreeMap<String, String>,
}

impl runtime::ToolExecutor for AcpToolExecutor {
    fn execute(&mut self, tool_name: &str, input: &str) -> Result<String, runtime::ToolError> {
        let _cwd = CwdGuard::enter(&self.shared.cwd_lock, &self.cwd);
        let _ = &mut self.last_snapshots;
        self.inner.execute(tool_name, input)
    }
}

fn handle_local_slash_command(
    shared: &Arc<ServerShared>,
    session_id: &str,
    prompt_text: &str,
    cwd: &Path,
    session: &mut Session,
    model: &str,
    mode_id: &str,
) -> Result<Option<String>, String> {
    let trimmed = prompt_text.trim();
    if !trimmed.starts_with('/') {
        return Ok(None);
    }
    let mut parts = trimmed.split_whitespace();
    let cmd = parts.next().unwrap_or_default();
    let arg = parts.collect::<Vec<_>>().join(" ");
    match cmd {
        "/help" => {
            let mut lines = vec!["**Claw Code 可用斜杠命令（GUI 会话内直出）：**".to_string()];
            for spec in slash_command_specs().iter().take(24) {
                lines.push(format!("- `/{}` — {}", spec.name, spec.summary));
            }
            Ok(Some(lines.join("\n")))
        }
        "/status" => {
            let tracker = UsageTracker::from_session(session);
            let usage = tracker.cumulative_usage();
            let diag = api::provider_diagnostics_for_model(model);
            Ok(Some(format!(
                "**会话状态**\n- Session: `{session_id}`\n- 工作目录: `{}`\n- 模型: `{model}` ({})\n- 权限模式: `{mode_id}`\n- 累计 Token: input {} / output {}",
                cwd.display(),
                diag.resolved_model,
                usage.input_tokens,
                usage.output_tokens,
            )))
        }
        "/cost" | "/usage" | "/stats" => {
            let tracker = UsageTracker::from_session(session);
            let usage = tracker.cumulative_usage();
            let est = runtime::pricing_for_model(model).map_or_else(
                || usage.estimate_cost_usd(),
                |pricing| usage.estimate_cost_usd_with_pricing(pricing),
            );
            Ok(Some(format!(
                "**当前会话用量**\n- Input: {}\n- Output: {}\n- Cache Read: {}\n- Cache Creation: {}\n- 估算费用: {}",
                usage.input_tokens,
                usage.output_tokens,
                usage.cache_read_input_tokens,
                usage.cache_creation_input_tokens,
                runtime::format_usd(est.total_cost_usd()),
            )))
        }
        "/clear" => {
            session.messages.clear();
            Ok(Some("已清空当前会话上下文。".to_string()))
        }
        "/model" if !arg.trim().is_empty() => {
            let resolved = resolve_model_alias(arg.trim());
            session.model = Some(resolved.clone());
            let mut sessions = shared.sessions.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(state) = sessions.get_mut(session_id) {
                state.model = resolved.clone();
            }
            Ok(Some(format!("已切换模型为 `{resolved}`。")))
        }
        _ => Ok(None),
    }
}

fn handle_session_cancel(shared: &Arc<ServerShared>, id: Value, params: &Value) {
    let sid = params
        .get("sessionId")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if let Some(turn) = shared
        .active_turns
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(sid)
    {
        turn.interrupt.interrupt();
    }
    let pending_keys: Vec<u64> = shared
        .pending_permissions
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter(|(_, p)| p.interrupt.is_interrupted())
        .map(|(k, _)| *k)
        .collect();
    for key in pending_keys {
        if let Some(entry) = shared
            .pending_permissions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&key)
        {
            let _ = entry.tx.send(None);
        }
    }
    if !id.is_null() {
        shared.send_result(id, json!({}));
    }
}

fn handle_set_config_option(shared: &Arc<ServerShared>, id: Value, params: &Value) {
    let sid = params
        .get("sessionId")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let config_id = params
        .get("configId")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let value = params
        .get("value")
        .and_then(Value::as_str)
        .unwrap_or_default();

    let updated = {
        let mut sessions = shared.sessions.lock().unwrap_or_else(|e| e.into_inner());
        let Some(state) = sessions.get_mut(sid) else {
            shared.send_error(id, -32004, &format!("session not loaded: {sid}"));
            return;
        };
        match config_id {
            "model" => {
                if !value.trim().is_empty() {
                    state.model = value.trim().to_string();
                    state.session.model = Some(state.model.clone());
                }
            }
            "thought_level" => {
                state.thought_level = value.trim().to_string();
            }
            _ => {
                shared.send_error(id, -32602, &format!("unknown configId: {config_id}"));
                return;
            }
        }
        (
            build_config_options(&state.model, &state.thought_level),
            state.session.clone(),
            state.path.clone(),
        )
    };
    let _ = updated.1.save_to_path(&updated.2);
    shared.send_result(id, json!({ "configOptions": updated.0 }));
}

fn handle_set_mode(shared: &Arc<ServerShared>, id: Value, params: &Value) {
    let sid = params
        .get("sessionId")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let mode_id = params
        .get("modeId")
        .and_then(Value::as_str)
        .unwrap_or("default");
    let normalized = normalize_mode_id(mode_id);
    {
        let mut sessions = shared.sessions.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(state) = sessions.get_mut(sid) {
            state.mode_id = normalized.to_string();
        }
    }
    shared.send_update(
        sid,
        json!({
            "sessionUpdate": "current_mode_update",
            "currentModeId": normalized,
        }),
    );
    shared.send_result(id, json!({}));
}

fn emit_available_commands(shared: &ServerShared, session_id: &str) {
    let cmds: Vec<Value> = slash_command_specs()
        .iter()
        .map(|spec| {
            json!({
                "name": spec.name,
                "description": spec.summary,
            })
        })
        .collect();
    shared.send_update(
        session_id,
        json!({
            "sessionUpdate": "available_commands_update",
            "availableCommands": cmds,
        }),
    );
}

fn build_config_options(current_model: &str, current_effort: &str) -> Vec<Value> {
    let mut model_choices: Vec<Value> = Vec::new();
    let mut saw_current = false;
    for (value, name, desc) in ACP_MODEL_OPTIONS {
        if *value == current_model || resolve_model_alias(value) == current_model {
            saw_current = true;
        }
        model_choices.push(json!({
            "value": value,
            "name": name,
            "description": desc,
        }));
    }
    if !current_model.is_empty() && !saw_current {
        model_choices.insert(
            0,
            json!({
                "value": current_model,
                "name": current_model,
                "description": "当前配置的自定义模型",
            }),
        );
    }

    let current_model_choice = ACP_MODEL_OPTIONS
        .iter()
        .find(|(val, _, _)| *val == current_model || resolve_model_alias(val) == current_model)
        .map_or(current_model, |(val, _, _)| *val);

    let effort_choices: Vec<Value> = ACP_EFFORT_OPTIONS
        .iter()
        .map(|(value, name, desc)| {
            json!({
                "value": value,
                "name": name,
                "description": desc,
            })
        })
        .collect();

    vec![
        json!({
            "id": "model",
            "category": "model",
            "currentValue": current_model_choice,
            "options": model_choices,
        }),
        json!({
            "id": "thought_level",
            "category": "thought_level",
            "currentValue": if current_effort.is_empty() { "default" } else { current_effort },
            "options": effort_choices,
        }),
    ]
}

fn build_modes_payload(current_mode_id: &str) -> Value {
    let available: Vec<Value> = ACP_MODES
        .iter()
        .map(|(id, desc)| json!({ "id": id, "description": desc }))
        .collect();
    json!({
        "currentModeId": normalize_mode_id(current_mode_id),
        "availableModes": available,
    })
}

fn normalize_mode_id(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "unrestricted" | "danger-full-access" | "allow" => "unrestricted",
        "auto" | "workspace-write" | "accept-edits" => "auto",
        _ => "default",
    }
}

fn permission_from_mode_id(mode_id: &str) -> PermissionMode {
    match normalize_mode_id(mode_id) {
        "unrestricted" => PermissionMode::DangerFullAccess,
        "auto" => PermissionMode::WorkspaceWrite,
        _ => PermissionMode::Prompt,
    }
}

fn mode_id_from_permission(mode: PermissionMode) -> &'static str {
    match mode {
        PermissionMode::DangerFullAccess | PermissionMode::Allow => "unrestricted",
        PermissionMode::WorkspaceWrite => "auto",
        PermissionMode::Default | PermissionMode::ReadOnly | PermissionMode::Prompt => "default",
    }
}

fn tool_kind_for(tool_name: &str) -> &'static str {
    match tool_name {
        "read_file" | "ReadMcpResourceTool" | "ListMcpResourcesTool" => "read",
        "edit_file" | "write_file" | "notebook_edit" => "edit",
        "bash" => "execute",
        "glob_search" | "grep_search" | "ToolSearch" | "web_search" => "search",
        "web_fetch" => "fetch",
        _ => "other",
    }
}

fn extract_prompt_content(params: &Value) -> (String, usize) {
    let Some(arr) = params.get("prompt").and_then(Value::as_array) else {
        return (String::new(), 0);
    };
    let mut texts = Vec::new();
    let mut images = 0usize;
    for item in arr {
        match item.get("type").and_then(Value::as_str).unwrap_or("") {
            "text" => {
                if let Some(t) = item.get("text").and_then(Value::as_str) {
                    texts.push(t);
                }
            }
            "image" => images += 1,
            _ => {}
        }
    }
    (texts.join("\n"), images)
}

fn resolve_requested_cwd(params: &Value) -> PathBuf {
    if let Some(raw) = params.get("cwd").and_then(Value::as_str) {
        let p = PathBuf::from(raw);
        if p.is_dir() {
            return fs::canonicalize(&p).unwrap_or(p);
        }
    }
    env::current_dir().unwrap_or_else(|_| home_dir())
}

fn resolve_session_location(
    session_id: &str,
    params: &Value,
) -> Option<(PathBuf, PathBuf, String, String)> {
    let index = load_gui_session_index();
    if let Some(rec) = index
        .sessions
        .iter()
        .find(|item| item.session_id == session_id)
    {
        let p = PathBuf::from(&rec.path);
        if p.is_file() {
            let cwd = PathBuf::from(&rec.cwd);
            let valid_cwd = if cwd.is_dir() {
                cwd
            } else {
                resolve_requested_cwd(params)
            };
            return Some((valid_cwd, p, rec.title.clone(), rec.model.clone()));
        }
    }

    let cwd = resolve_requested_cwd(params);
    if let Ok(store) = SessionStore::from_cwd(&cwd) {
        if let Ok(p) = store.resolve_managed_path(session_id) {
            if p.is_file() {
                return Some((cwd, p, String::new(), String::new()));
            }
        }
    }
    None
}

fn derive_title_from_session(session: &Session) -> String {
    for msg in &session.messages {
        if msg.role == MessageRole::User {
            for block in &msg.blocks {
                if let ContentBlock::Text { text } = block {
                    let t = make_title_snippet(text);
                    if !t.is_empty() {
                        return t;
                    }
                }
            }
        }
    }
    String::new()
}

fn make_title_snippet(text: &str) -> String {
    let single = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");
    let chars: Vec<char> = single.chars().collect();
    if chars.len() > MAX_TITLE_CHARS {
        let mut out: String = chars.into_iter().take(MAX_TITLE_CHARS).collect();
        out.push('…');
        out
    } else {
        single.to_string()
    }
}

fn resolve_tool_path(cwd: &Path, raw: &str) -> PathBuf {
    let p = Path::new(raw);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        cwd.join(p)
    }
}

fn read_snapshot_text(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_DIFF_SNAPSHOT_BYTES {
        return None;
    }
    fs::read_to_string(path).ok()
}

fn context_window_for_model(model: &str) -> u32 {
    let resolved = resolve_model_alias(model);
    if resolved.starts_with("gpt-4.1") {
        1_047_576
    } else if resolved == "gpt-5.4" {
        1_000_000
    } else if resolved.starts_with("gpt-5.4") {
        400_000
    } else if resolved.starts_with("kimi") {
        256_000
    } else if resolved.starts_with("grok") || resolved.starts_with("qwen") {
        131_072
    } else {
        200_000
    }
}

fn home_dir() -> PathBuf {
    env::var_os("HOME").map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

fn gui_session_index_path() -> PathBuf {
    home_dir().join(".claw").join("gui-sessions.json")
}

fn load_gui_session_index() -> GuiSessionIndex {
    fs::read(gui_session_index_path())
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save_gui_session_index(index: &GuiSessionIndex) -> Result<(), String> {
    let path = gui_session_index_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("json.tmp");
    let data = serde_json::to_vec_pretty(index).map_err(|e| e.to_string())?;
    fs::write(&tmp, data).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

fn format_iso8601_utc(ms: u64) -> String {
    let secs = if ms > 0 {
        ms / 1000
    } else {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
    };
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}Z")
}

// Howard Hinnant's civil-from-days algorithm (public domain).
fn civil_from_days(z: i64) -> (i64, u64, u64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (year, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_modes_and_tool_kinds_consistently() {
        assert_eq!(normalize_mode_id("unrestricted"), "unrestricted");
        assert_eq!(normalize_mode_id("danger-full-access"), "unrestricted");
        assert_eq!(normalize_mode_id("workspace-write"), "auto");
        assert_eq!(normalize_mode_id("read-only"), "default");
        assert_eq!(
            permission_from_mode_id("unrestricted"),
            PermissionMode::DangerFullAccess
        );
        assert_eq!(
            permission_from_mode_id("auto"),
            PermissionMode::WorkspaceWrite
        );
        assert_eq!(permission_from_mode_id("default"), PermissionMode::Prompt);
        assert_eq!(tool_kind_for("read_file"), "read");
        assert_eq!(tool_kind_for("edit_file"), "edit");
        assert_eq!(tool_kind_for("write_file"), "edit");
        assert_eq!(tool_kind_for("bash"), "execute");
        assert_eq!(tool_kind_for("grep_search"), "search");
        assert_eq!(tool_kind_for("web_fetch"), "fetch");
    }

    #[test]
    fn formats_iso_timestamps_and_titles() {
        assert_eq!(
            format_iso8601_utc(1_700_000_000_000),
            "2023-11-14T22:13:20Z"
        );
        assert_eq!(
            make_title_snippet("\n  hello world  \nsecond"),
            "hello world"
        );
        let long = "a".repeat(80);
        let title = make_title_snippet(&long);
        assert_eq!(title.chars().count(), MAX_TITLE_CHARS + 1);
        assert!(title.ends_with('…'));
    }

    #[test]
    fn extracts_text_and_counts_images_in_prompt() {
        let params = json!({
            "prompt": [
                { "type": "image", "mimeType": "image/png", "data": "abc" },
                { "type": "text", "text": "hello" },
                { "type": "text", "text": "world" }
            ]
        });
        assert_eq!(
            extract_prompt_content(&params),
            ("hello\nworld".to_string(), 1)
        );
    }

    #[test]
    fn builds_config_options_including_custom_model() {
        let opts = build_config_options("ollama/qwen3:latest", "high");
        assert_eq!(opts.len(), 2);
        assert_eq!(opts[0]["id"], "model");
        assert_eq!(opts[0]["currentValue"], "ollama/qwen3:latest");
        assert_eq!(opts[1]["id"], "thought_level");
        assert_eq!(opts[1]["currentValue"], "high");
    }
}
