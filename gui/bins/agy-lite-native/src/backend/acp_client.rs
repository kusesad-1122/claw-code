//! Persistent stdio JSON-RPC 2.0 client for Antigravity CLI (`agy acp --stdio`).
//!
//! Direct Rust port of `AcpClient.swift` from AgyLite.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Session storage backend mirroring `DataStore` in AgyLite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DataStore {
    Desktop,
    Cli,
}

impl DataStore {
    #[expect(dead_code, reason = "retained for CLI store compatibility")]
    #[must_use]
    pub const fn app_data_dir(self) -> &'static str {
        match self {
            Self::Desktop => "antigravity",
            Self::Cli => "antigravity-cli",
        }
    }

    #[expect(dead_code, reason = "retained for CLI store compatibility")]
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Desktop => "桌面端",
            Self::Cli => "CLI",
        }
    }

    #[must_use]
    pub const fn toggled(self) -> Self {
        match self {
            Self::Desktop => Self::Cli,
            Self::Cli => Self::Desktop,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummary {
    pub session_id: String,
    pub cwd: String,
    pub title: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigChoice {
    pub value: String,
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigOption {
    pub id: String,
    pub category: String,
    pub current_value: String,
    pub options: Vec<ConfigChoice>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModeOption {
    pub id: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionOption {
    pub option_id: String,
    pub name: String,
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionRequest {
    pub rpc_id: Value,
    #[serde(default)]
    pub session_id: String,
    pub title: String,
    pub kind: String,
    pub summary: String,
    pub options: Vec<PermissionOption>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlashCommandItem {
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageAttachment {
    pub name: String,
    pub mime_type: String,
    pub data_base64: String,
}

/// Normalized ACP backend event stream delivered to `AppHub`.
#[derive(Debug, Clone)]
pub enum AcpEvent {
    Initialized {
        version: String,
    },
    SessionList(Vec<SessionSummary>),
    SessionOpened {
        session_id: String,
        config_options: Vec<ConfigOption>,
        modes: Vec<ModeOption>,
        current_mode: String,
        from_history: bool,
        load_seq: u64,
    },
    ConfigUpdated {
        session_id: String,
        options: Vec<ConfigOption>,
    },
    PromptFinished {
        session_id: String,
        stop_reason: String,
        total_tokens: u64,
    },
    AgentText {
        session_id: String,
        text: String,
    },
    AgentThought {
        session_id: String,
        text: String,
    },
    UserText {
        session_id: String,
        text: String,
    },
    ToolUpdate {
        session_id: String,
        id: String,
        title: Option<String>,
        kind: Option<String>,
        status: Option<String>,
        summary: Option<String>,
        output: Option<String>,
        file_path: Option<String>,
        added_lines: usize,
        removed_lines: usize,
    },
    ModeChanged {
        session_id: String,
        mode: String,
    },
    CommandsUpdated {
        session_id: String,
        commands: Vec<SlashCommandItem>,
    },
    UsageUpdate {
        session_id: String,
        used: u64,
        size: u64,
    },
    TitleUpdated {
        session_id: String,
        title: String,
    },
    PermissionRequest(PermissionRequest),
    Error {
        session_id: String,
        context: String,
        message: String,
        is_load_failed: bool,
        load_seq: u64,
    },
    Exited,
}

struct AcpInner {
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    next_id: u64,
    pending: HashMap<u64, (String, String, u64)>,
    generation: u64,
}

/// Thread-safe persistent wrapper around a single `agy acp --stdio` child process.
#[derive(Clone)]
pub struct AcpClient {
    inner: Arc<Mutex<AcpInner>>,
}

impl Default for AcpClient {
    fn default() -> Self {
        Self::new()
    }
}

impl AcpClient {
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(AcpInner {
                child: None,
                stdin: None,
                next_id: 1,
                pending: HashMap::new(),
                generation: 0,
            })),
        }
    }

    /// Stops any existing child process and starts a fresh `claw acp --stdio` instance.
    pub fn start(
        &self,
        agy_bin: &Path,
        _store: DataStore,
        sandbox: bool,
        skip_permissions: bool,
        _agent: &str,
        on_event: Arc<dyn Fn(u64, AcpEvent) + Send + Sync>,
    ) -> Result<u64, String> {
        self.stop();
        let mut cmd = Command::new(agy_bin);
        cmd.arg("acp").arg("--stdio");
        if sandbox {
            cmd.arg("--sandbox");
        }
        if skip_permissions {
            cmd.arg("--dangerously-skip-permissions");
        }
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|err| format!("启动 claw acp 失败 ({}): {err}", agy_bin.display()))?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "claw acp stdin 不可用".to_owned())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "claw acp stdout 不可用".to_owned())?;
        let stderr = child.stderr.take();

        let generation = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.generation += 1;
            let generation = guard.generation;
            guard.child = Some(child);
            guard.stdin = Some(stdin);
            guard.pending.clear();
            generation
        };

        let inner_ref = Arc::clone(&self.inner);
        let events_ref = Arc::clone(&on_event);
        thread::spawn(move || {
            let mut reader = BufReader::with_capacity(64 * 1024, stdout);
            let mut line = String::new();
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        let trimmed = line.trim();
                        if !trimmed.is_empty() {
                            handle_acp_line(trimmed, generation, &inner_ref, &*events_ref);
                        }
                    }
                }
            }
            events_ref(generation, AcpEvent::Exited);
        });

        if let Some(err_pipe) = stderr {
            thread::spawn(move || {
                let mut reader = BufReader::new(err_pipe);
                let mut buf = String::new();
                while reader.read_line(&mut buf).unwrap_or(0) > 0 {
                    buf.clear();
                }
            });
        }

        self.send_request(
            "initialize",
            "",
            "initialize",
            json!({
                "protocolVersion": 1,
                "clientCapabilities": {
                    "fs": { "readTextFile": false, "writeTextFile": false },
                    "terminal": false
                },
                "clientInfo": { "name": "ClawCode-GUI", "version": "0.1.357" }
            }),
        )?;

        Ok(generation)
    }

    pub fn stop(&self) {
        let child = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.generation += 1;
            guard.stdin = None;
            guard.pending.clear();
            guard.child.take()
        };
        if let Some(mut proc) = child {
            let _ = proc.kill();
            let _ = proc.wait();
        }
    }

    pub fn list_sessions(&self) -> Result<(), String> {
        self.send_request("list", "", "session/list", json!({}))
    }

    pub fn new_session(&self, cwd: &str) -> Result<(), String> {
        self.send_request(
            "new",
            "",
            "session/new",
            json!({ "cwd": cwd, "mcpServers": [] }),
        )
    }

    pub fn load_session(&self, session_id: &str, cwd: &str, load_seq: u64) -> Result<(), String> {
        self.send_request_with_seq(
            "load",
            session_id,
            load_seq,
            "session/load",
            json!({ "sessionId": session_id, "cwd": cwd, "mcpServers": [] }),
        )
    }

    pub fn resume_session(&self, session_id: &str, cwd: &str, load_seq: u64) -> Result<(), String> {
        self.send_request_with_seq(
            "resume",
            session_id,
            load_seq,
            "session/resume",
            json!({ "sessionId": session_id, "cwd": cwd, "mcpServers": [] }),
        )
    }

    pub fn send_prompt(
        &self,
        session_id: &str,
        text: &str,
        images: &[ImageAttachment],
    ) -> Result<(), String> {
        let mut content = Vec::new();
        for img in images {
            let raw_b64 = img
                .data_base64
                .split_once(',')
                .map_or(img.data_base64.as_str(), |(_, rest)| rest);
            if !raw_b64.is_empty() {
                content.push(json!({
                    "type": "image",
                    "mimeType": img.mime_type,
                    "data": raw_b64,
                }));
            }
        }
        let body_text = if text.trim().is_empty() && !images.is_empty() {
            "请查看并分析这些图片。"
        } else {
            text
        };
        if !body_text.is_empty() {
            content.push(json!({ "type": "text", "text": body_text }));
        }
        self.send_request(
            "prompt",
            session_id,
            "session/prompt",
            json!({
                "sessionId": session_id,
                "prompt": content,
            }),
        )
    }

    pub fn cancel(&self, session_id: &str) -> Result<(), String> {
        self.send_request(
            "cancel",
            session_id,
            "session/cancel",
            json!({ "sessionId": session_id }),
        )
    }

    pub fn set_config_option(
        &self,
        session_id: &str,
        config_id: &str,
        value: &str,
    ) -> Result<(), String> {
        self.send_request(
            "set_config",
            session_id,
            "session/set_config_option",
            json!({
                "sessionId": session_id,
                "configId": config_id,
                "value": value,
            }),
        )
    }

    pub fn set_mode(&self, session_id: &str, mode_id: &str) -> Result<(), String> {
        self.send_request(
            "set_mode",
            session_id,
            "session/set_mode",
            json!({
                "sessionId": session_id,
                "modeId": mode_id,
            }),
        )
    }

    pub fn respond_permission(&self, rpc_id: Value, option_id: Option<&str>) -> Result<(), String> {
        let outcome = match option_id {
            Some(opt) => json!({ "outcome": "selected", "optionId": opt }),
            None => json!({ "outcome": "cancelled" }),
        };
        self.write_json(&json!({
            "jsonrpc": "2.0",
            "id": rpc_id,
            "result": { "outcome": outcome },
        }))
    }

    fn send_request(
        &self,
        kind: &str,
        session_id: &str,
        method: &str,
        params: Value,
    ) -> Result<(), String> {
        self.send_request_with_seq(kind, session_id, 0, method, params)
    }

    fn send_request_with_seq(
        &self,
        kind: &str,
        session_id: &str,
        load_seq: u64,
        method: &str,
        params: Value,
    ) -> Result<(), String> {
        let id = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let id = guard.next_id;
            guard.next_id += 1;
            guard
                .pending
                .insert(id, (kind.to_owned(), session_id.to_owned(), load_seq));
            id
        };
        self.write_json(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        }))
    }

    fn write_json(&self, value: &Value) -> Result<(), String> {
        let mut bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
        bytes.push(b'\n');
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(stdin) = guard.stdin.as_mut() else {
            return Err("claw acp 尚未连接".to_owned());
        };
        stdin
            .write_all(&bytes)
            .and_then(|()| stdin.flush())
            .map_err(|e| format!("写入 claw acp 失败: {e}"))
    }
}

fn handle_acp_line(
    line: &str,
    generation: u64,
    inner: &Arc<Mutex<AcpInner>>,
    on_event: &(dyn Fn(u64, AcpEvent) + Send + Sync),
) {
    let Ok(msg) = serde_json::from_str::<Value>(line) else {
        return;
    };

    if let Some(method) = msg.get("method").and_then(Value::as_str) {
        if let Some(rpc_id) = msg.get("id").cloned() {
            if method == "session/request_permission" {
                let params = msg.get("params").cloned().unwrap_or(Value::Null);
                on_event(
                    generation,
                    AcpEvent::PermissionRequest(parse_permission_request(rpc_id, &params)),
                );
            } else {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": rpc_id,
                    "error": { "code": -32601, "message": format!("unsupported: {method}") }
                });
                if let Ok(mut bytes) = serde_json::to_vec(&err_resp) {
                    bytes.push(b'\n');
                    let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(stdin) = guard.stdin.as_mut() {
                        let _ = stdin.write_all(&bytes).and_then(|()| stdin.flush());
                    }
                }
            }
        } else if method == "session/update"
            && let Some(params) = msg.get("params")
        {
            handle_session_update(generation, params, on_event);
        }
        return;
    }

    let Some(id) = msg.get("id").and_then(Value::as_u64) else {
        return;
    };
    let (kind, req_sid, load_seq) = {
        let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.generation != generation {
            return;
        }
        let Some(triple) = guard.pending.remove(&id) else {
            return;
        };
        triple
    };

    if let Some(err) = msg.get("error") {
        let message = err
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("未知错误")
            .to_owned();
        let is_load_failed = matches!(kind.as_str(), "load" | "resume");
        on_event(
            generation,
            AcpEvent::Error {
                session_id: req_sid,
                is_load_failed,
                context: kind,
                message,
                load_seq,
            },
        );
        return;
    }

    let result = msg.get("result").cloned().unwrap_or(Value::Null);
    match kind.as_str() {
        "initialize" => {
            let version = result
                .get("agentInfo")
                .and_then(|a| a.get("version"))
                .and_then(Value::as_str)
                .unwrap_or("1.6.4")
                .to_owned();
            on_event(generation, AcpEvent::Initialized { version });
        }
        "list" => {
            let list = result
                .get("sessions")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|item| {
                            let session_id = item.get("sessionId")?.as_str()?.to_owned();
                            Some(SessionSummary {
                                session_id,
                                cwd: item
                                    .get("cwd")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_owned(),
                                title: item
                                    .get("title")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_owned(),
                                updated_at: item
                                    .get("updatedAt")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_owned(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            on_event(generation, AcpEvent::SessionList(list));
        }
        "new" | "load" | "resume" => {
            let session_id = result
                .get("sessionId")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or(req_sid.as_str())
                .to_owned();
            let config_options = result
                .get("configOptions")
                .and_then(Value::as_array)
                .map(|a| parse_config_options(a))
                .unwrap_or_default();
            let modes_obj = result.get("modes");
            let current_mode = modes_obj
                .and_then(|m| m.get("currentModeId"))
                .and_then(Value::as_str)
                .unwrap_or("auto")
                .to_owned();
            let modes = modes_obj
                .and_then(|m| m.get("availableModes"))
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|m| {
                            Some(ModeOption {
                                id: m.get("id")?.as_str()?.to_owned(),
                                description: m
                                    .get("description")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_owned(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            on_event(
                generation,
                AcpEvent::SessionOpened {
                    session_id,
                    config_options,
                    modes,
                    current_mode,
                    from_history: matches!(kind.as_str(), "load" | "resume"),
                    load_seq,
                },
            );
        }
        "set_config" => {
            if let Some(arr) = result.get("configOptions").and_then(Value::as_array) {
                on_event(
                    generation,
                    AcpEvent::ConfigUpdated {
                        session_id: req_sid,
                        options: parse_config_options(arr),
                    },
                );
            }
        }
        "prompt" => {
            let stop_reason = result
                .get("stopReason")
                .and_then(Value::as_str)
                .unwrap_or("end_turn")
                .to_owned();
            let total_tokens = result
                .get("usage")
                .and_then(|u| u.get("totalTokens"))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            on_event(
                generation,
                AcpEvent::PromptFinished {
                    session_id: req_sid,
                    stop_reason,
                    total_tokens,
                },
            );
        }
        _ => {}
    }
}

fn parse_config_options(raw: &[Value]) -> Vec<ConfigOption> {
    raw.iter()
        .filter_map(|item| {
            let id = item.get("id")?.as_str()?.to_owned();
            let options = item
                .get("options")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|c| {
                            let value = c.get("value")?.as_str()?.to_owned();
                            let name = c
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or(&value)
                                .to_owned();
                            Some(ConfigChoice {
                                value,
                                name,
                                description: c
                                    .get("description")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_owned(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            Some(ConfigOption {
                category: item
                    .get("category")
                    .and_then(Value::as_str)
                    .unwrap_or(&id)
                    .to_owned(),
                current_value: item
                    .get("currentValue")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                id,
                options,
            })
        })
        .collect()
}

fn handle_session_update(
    generation: u64,
    params: &Value,
    on_event: &(dyn Fn(u64, AcpEvent) + Send + Sync),
) {
    let sid = params
        .get("sessionId")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let Some(upd) = params.get("update") else {
        return;
    };
    let Some(kind) = upd.get("sessionUpdate").and_then(Value::as_str) else {
        return;
    };
    match kind {
        "agent_message_chunk" => {
            if let Some(text) = extract_text(upd.get("content")) {
                on_event(
                    generation,
                    AcpEvent::AgentText {
                        session_id: sid,
                        text,
                    },
                );
            }
        }
        "agent_thought_chunk" => {
            if let Some(text) = extract_text(upd.get("content")) {
                on_event(
                    generation,
                    AcpEvent::AgentThought {
                        session_id: sid,
                        text,
                    },
                );
            }
        }
        "user_message_chunk" => {
            if let Some(text) = extract_text(upd.get("content")) {
                on_event(
                    generation,
                    AcpEvent::UserText {
                        session_id: sid,
                        text,
                    },
                );
            }
        }
        "tool_call" | "tool_call_update" => {
            let id = upd
                .get("toolCallId")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_owned();
            let (file_path, added_lines, removed_lines, diff_output) = extract_diff_meta(upd);
            on_event(
                generation,
                AcpEvent::ToolUpdate {
                    session_id: sid,
                    id,
                    title: upd.get("title").and_then(Value::as_str).map(str::to_owned),
                    kind: upd.get("kind").and_then(Value::as_str).map(str::to_owned),
                    status: upd.get("status").and_then(Value::as_str).map(str::to_owned),
                    summary: extract_summary(upd),
                    output: diff_output.or_else(|| extract_tool_output(upd)),
                    file_path,
                    added_lines,
                    removed_lines,
                },
            );
        }
        "config_option_update" => {
            if let Some(arr) = upd.get("configOptions").and_then(Value::as_array) {
                on_event(
                    generation,
                    AcpEvent::ConfigUpdated {
                        session_id: sid,
                        options: parse_config_options(arr),
                    },
                );
            }
        }
        "current_mode_update" => {
            if let Some(m) = upd.get("currentModeId").and_then(Value::as_str) {
                on_event(
                    generation,
                    AcpEvent::ModeChanged {
                        session_id: sid,
                        mode: m.to_owned(),
                    },
                );
            }
        }
        "available_commands_update" => {
            let list = upd
                .get("availableCommands")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|c| {
                            Some(SlashCommandItem {
                                name: c.get("name")?.as_str()?.to_owned(),
                                description: c
                                    .get("description")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_owned(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            on_event(
                generation,
                AcpEvent::CommandsUpdated {
                    session_id: sid,
                    commands: list,
                },
            );
        }
        "usage_update" => {
            let used = upd.get("used").and_then(Value::as_u64).unwrap_or(0);
            let size = upd.get("size").and_then(Value::as_u64).unwrap_or(0);
            on_event(
                generation,
                AcpEvent::UsageUpdate {
                    session_id: sid,
                    used,
                    size,
                },
            );
        }
        "session_info_update" => {
            if let Some(title) = upd.get("title").and_then(Value::as_str)
                && !title.is_empty()
            {
                on_event(
                    generation,
                    AcpEvent::TitleUpdated {
                        session_id: sid,
                        title: title.to_owned(),
                    },
                );
            }
        }
        _ => {}
    }
}

fn parse_permission_request(rpc_id: Value, params: &Value) -> PermissionRequest {
    let session_id = params
        .get("sessionId")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let tc = params.get("toolCall");
    let title = tc
        .and_then(|t| t.get("title"))
        .and_then(Value::as_str)
        .unwrap_or("执行敏感操作")
        .to_owned();
    let kind = tc
        .and_then(|t| t.get("kind"))
        .and_then(Value::as_str)
        .unwrap_or("other")
        .to_owned();
    let summary = tc.and_then(extract_summary).unwrap_or_default();
    let options = params
        .get("options")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|o| {
                    Some(PermissionOption {
                        option_id: o.get("optionId")?.as_str()?.to_owned(),
                        name: o
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned(),
                        kind: o
                            .get("kind")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    PermissionRequest {
        rpc_id,
        session_id,
        title,
        kind,
        summary,
        options,
    }
}

fn extract_text(content: Option<&Value>) -> Option<String> {
    let val = content?;
    if let Some(s) = val.get("text").and_then(Value::as_str) {
        return Some(s.to_owned());
    }
    if let Some(arr) = val.as_array() {
        let joined: String = arr
            .iter()
            .filter_map(|item| item.get("text").and_then(Value::as_str))
            .collect();
        return (!joined.is_empty()).then_some(joined);
    }
    None
}

fn extract_summary(obj: &Value) -> Option<String> {
    if let Some(raw) = obj.get("rawInput") {
        for key in [
            "CommandLine",
            "command",
            "AbsolutePath",
            "Path",
            "path",
            "file_path",
            "Query",
            "query",
            "url",
        ] {
            if let Some(s) = raw.get(key).and_then(Value::as_str) {
                let single_line = if matches!(key, "CommandLine" | "command") {
                    s.lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty())
                        .collect::<Vec<_>>()
                        .join(" ")
                } else {
                    s.lines().next().map(str::trim).unwrap_or("").to_owned()
                };
                if !single_line.is_empty() {
                    return Some(single_line.chars().take(480).collect());
                }
            }
        }
    }
    obj.get("locations")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(|loc| loc.get("path"))
        .and_then(Value::as_str)
        .map(str::to_owned)
}

fn extract_diff_meta(obj: &Value) -> (Option<String>, usize, usize, Option<String>) {
    let Some(arr) = obj.get("content").and_then(Value::as_array) else {
        return (None, 0, 0, None);
    };
    for item in arr {
        if item.get("type").and_then(Value::as_str) != Some("diff") {
            continue;
        }
        let path = item.get("path").and_then(Value::as_str).map(str::to_owned);
        let old_text = item.get("oldText").and_then(Value::as_str).unwrap_or("");
        let new_text = item.get("newText").and_then(Value::as_str).unwrap_or("");
        let old_lines: Vec<&str> = if old_text.is_empty() {
            Vec::new()
        } else {
            old_text.split('\n').collect()
        };
        let new_lines: Vec<&str> = if new_text.is_empty() {
            Vec::new()
        } else {
            new_text.split('\n').collect()
        };
        let old_set: BTreeSet<&str> = old_lines.iter().copied().collect();
        let new_set: BTreeSet<&str> = new_lines.iter().copied().collect();
        let added = new_lines.iter().filter(|l| !old_set.contains(*l)).count();
        let removed = old_lines.iter().filter(|l| !new_set.contains(*l)).count();
        let preview_lines: Vec<&str> = new_lines.iter().copied().take(120).collect();
        let preview = format!(
            "文件：{}\n+{added} -{removed}\n\n{}",
            path.as_deref().unwrap_or(""),
            preview_lines.join("\n")
        );
        return (path, added, removed, Some(preview));
    }
    (None, 0, 0, None)
}

fn extract_tool_output(obj: &Value) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(arr) = obj.get("content").and_then(Value::as_array) {
        for item in arr {
            let t = item.get("type").and_then(Value::as_str).unwrap_or("");
            if t == "content"
                && let Some(txt) = extract_text(item.get("content"))
            {
                parts.push(txt);
            } else if t == "diff" {
                let p = item.get("path").and_then(Value::as_str).unwrap_or("");
                let lines = item
                    .get("newText")
                    .and_then(Value::as_str)
                    .map_or(0, |s| s.split('\n').count());
                parts.push(format!("改动文件：{p}（{lines} 行）"));
            } else if let Some(txt) = item.get("text").and_then(Value::as_str) {
                parts.push(txt.to_owned());
            }
        }
    }
    if parts.is_empty()
        && let Some(raw) = obj.get("rawOutput")
    {
        if let Some(s) = raw.as_str() {
            parts.push(s.to_owned());
        } else if let Some(s) = raw.get("output").and_then(Value::as_str) {
            parts.push(s.to_owned());
        }
    }
    (!parts.is_empty()).then(|| parts.join("\n"))
}

/// Encodes an image file path into a base64 data URI preview when under 4 MiB.
#[must_use]
pub fn read_image_data_uri(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if meta.len() > 4 * 1024 * 1024 {
        return None;
    }
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        _ => return None,
    };
    let bytes = fs::read(path).ok()?;
    Some(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
}

/// Resolves the `claw` binary path, checking explicit path, bundled sibling,
/// workspace `../rust/target/{release,debug}/claw`, `PATH`, and `~/.cargo/bin/claw`.
#[must_use]
pub fn resolve_agy_binary(requested: &Path) -> PathBuf {
    if requested.components().count() > 1 && requested.is_file() {
        return requested.to_path_buf();
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        for candidate in [
            dir.join("claw"),
            dir.join("../../../../rust/target/release/claw"),
            dir.join("../../../../rust/target/debug/claw"),
            dir.join("../../../rust/target/release/claw"),
            dir.join("../../../rust/target/debug/claw"),
        ] {
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    for rel in [
        "../rust/target/release/claw",
        "../rust/target/debug/claw",
        "rust/target/release/claw",
        "rust/target/debug/claw",
    ] {
        let p = PathBuf::from(rel);
        if p.is_file() {
            return p;
        }
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(requested);
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        let cargo_bin = PathBuf::from(home).join(".cargo/bin/claw");
        if cargo_bin.is_file() {
            return cargo_bin;
        }
    }
    requested.to_path_buf()
}
