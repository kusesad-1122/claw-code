//! Webview runtime bridge, logger, startup milestones, focus tracker, feature detection,
//! and graphics prewarmer plan.
//!
//! Direct Rust port of `iQ1J`, `KFsS`, `H5tQ`, `PG5n`, `Rhz8`, `Aio9`, `etMU`, `uEJK`,
//! `zb3Q`, `yvTz`, `lGfs`, `Z4s1`, `bhab` from `348410.4edb6f9e22.js` / `357055.81e18e2f01.js`
//! and `29767.4eb257760a.js` (`graphics-prewarmer`).

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Message types buffered before a subscriber registers (`iQ1J.n`).
pub const BUFFERED_MESSAGE_TYPES: [&str; 3] = [
    "mcp-request-delivery",
    "mcp-response",
    "personal-workspace-access-blocked",
];

/// Host-forwarded DOM event name emitted by `KFsS.F.postMessage`.
pub const MESSAGE_FROM_VIEW_EVENT: &str = "codex-message-from-view";

/// Default ring-buffer capacity matching `H5tQ.maxBufferSize`.
pub const MAX_BUFFERED_LOG_MESSAGES: usize = 500;

/// Exact warning emitted once when the buffered logger overflows.
pub const DROPPED_LOG_WARNING: &str =
    "Dropped buffered log message after maxBufferSize was reached";

/// Maximum sanitized error field lengths matching `PG5n`.
pub const MAX_ERROR_NAME_LEN: usize = 80;
pub const MAX_ERROR_MESSAGE_LEN: usize = 16_000;
pub const MAX_ERROR_STACK_LEN: usize = 32_000;
pub const MAX_ERROR_ISSUES: usize = 5;
pub const MAX_ERROR_ISSUE_PATH: usize = 8;
pub const MAX_ERROR_CAUSE_DEPTH: usize = 3;

/// Ordered startup milestone phases matching `yvTz.P`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupPhase {
    Bootstrap,
    HostReady,
    WindowCreated,
    RendererReady,
    FirstContentVisible,
    BackgroundReady,
}

impl StartupPhase {
    /// Canonical ordered list of all 6 startup phases.
    pub const ALL: [Self; 6] = [
        Self::Bootstrap,
        Self::HostReady,
        Self::WindowCreated,
        Self::RendererReady,
        Self::FirstContentVisible,
        Self::BackgroundReady,
    ];

    /// Wire string representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Bootstrap => "bootstrap",
            Self::HostReady => "host_ready",
            Self::WindowCreated => "window_created",
            Self::RendererReady => "renderer_ready",
            Self::FirstContentVisible => "first_content_visible",
            Self::BackgroundReady => "background_ready",
        }
    }
}

/// Monotonic startup phase tracker matching `yvTz.W` + `zb3Q`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupState {
    phase: StartupPhase,
    desktop_starting: bool,
    disposed: bool,
    desktop_frame_chunk_ids: BTreeSet<String>,
}

impl Default for StartupState {
    fn default() -> Self {
        Self::new()
    }
}

impl StartupState {
    /// Initializes startup state at [`StartupPhase::Bootstrap`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            phase: StartupPhase::Bootstrap,
            desktop_starting: false,
            disposed: false,
            desktop_frame_chunk_ids: BTreeSet::new(),
        }
    }

    /// Returns the current highest reached startup phase.
    #[must_use]
    pub const fn phase(&self) -> StartupPhase {
        self.phase
    }

    /// Marks the desktop handoff flag (`zb3Q.c`).
    pub fn mark_desktop_starting(&mut self) {
        self.desktop_starting = true;
    }

    /// Returns `true` while desktop startup chrome should block paint (`zb3Q.D`).
    #[must_use]
    pub const fn is_blocking_paint(&self) -> bool {
        self.desktop_starting && (self.phase as u8) < (StartupPhase::FirstContentVisible as u8)
    }

    /// Returns `true` when `target` is at or before the current phase (`yvTz.hasReached`).
    #[must_use]
    pub const fn has_reached(&self, target: StartupPhase) -> bool {
        (self.phase as u8) >= (target as u8)
    }

    /// Advances the phase monotonically unless disposed (`yvTz.reach`).
    /// Returns `true` when the phase advanced.
    pub fn reach(&mut self, target: StartupPhase) -> bool {
        if self.disposed || self.has_reached(target) {
            return false;
        }
        self.phase = target;
        true
    }

    /// Records a loaded desktop frame chunk ID (`uEJK.d`).
    pub fn record_desktop_frame_chunk(&mut self, chunk_id: impl Into<String>) {
        self.desktop_frame_chunk_ids.insert(chunk_id.into());
    }

    /// Returns recorded desktop frame chunk IDs in deterministic sorted order.
    #[must_use]
    pub fn desktop_frame_chunk_ids(&self) -> Vec<String> {
        self.desktop_frame_chunk_ids.iter().cloned().collect()
    }

    /// Disposes the tracker, preventing further phase transitions.
    pub fn dispose(&mut self) {
        self.disposed = true;
    }
}

/// Host message routing decision emitted by `KFsS.F.postMessage`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "kebab-case")]
pub enum HostAction {
    OpenInBrowser { payload: Value },
    OpenInMainWindow { payload: Value },
    ShowSettings { payload: Value },
    ShowDiff,
    OpenConfigToml,
    HandledSilently { message_type: String },
    ForwardToElectronBridge { message: Value },
}

/// Classifies an outgoing view-to-host message exactly like `KFsS.F.postMessage`.
#[must_use]
pub fn route_view_message(message: &Value) -> HostAction {
    let msg_type = message.get("type").and_then(Value::as_str).unwrap_or("");
    let stripped = strip_type_field(message);
    match msg_type {
        "open-in-browser" => HostAction::OpenInBrowser { payload: stripped },
        "open-in-main-window" => HostAction::OpenInMainWindow { payload: stripped },
        "show-settings" => HostAction::ShowSettings { payload: stripped },
        "show-diff" => HostAction::ShowDiff,
        "open-config-toml" => HostAction::OpenConfigToml,
        "view-focused" | "show-plan-summary" | "update-diff-if-open" => {
            HostAction::HandledSilently {
                message_type: msg_type.to_owned(),
            }
        }
        _ => HostAction::ForwardToElectronBridge {
            message: message.clone(),
        },
    }
}

fn strip_type_field(value: &Value) -> Value {
    let Some(obj) = value.as_object() else {
        return value.clone();
    };
    let mut copy = Map::new();
    for (k, v) in obj {
        if k != "type" {
            copy.insert(k.clone(), v.clone());
        }
    }
    Value::Object(copy)
}

/// Source of an incoming host message passed to [`MessageBus::route_message`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageSource {
    Window,
    HostDispatch,
}

/// Buffered host-to-view message bus matching `iQ1J.Q`.
#[derive(Debug, Default)]
pub struct MessageBus {
    buffered: HashMap<String, Vec<Value>>,
    delivered_counts: BTreeMap<String, usize>,
    subscribers: BTreeSet<String>,
}

impl MessageBus {
    /// Creates a new empty message bus.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers interest in `message_type` and flushes any buffered messages in FIFO order.
    pub fn subscribe(&mut self, message_type: &str) -> Vec<Value> {
        self.subscribers.insert(message_type.to_owned());
        let flushed = self.buffered.remove(message_type).unwrap_or_default();
        if !flushed.is_empty() {
            *self
                .delivered_counts
                .entry(message_type.to_owned())
                .or_insert(0) += flushed.len();
        }
        flushed
    }

    /// Removes subscriber interest for `message_type`.
    pub fn unsubscribe(&mut self, message_type: &str) {
        self.subscribers.remove(message_type);
    }

    /// Routes an incoming message: buffers priority or already-buffered types when unsubscribed.
    /// Returns `Some(message)` when immediately deliverable, or `None` when buffered.
    pub fn route_message(&mut self, message: Value, source: MessageSource) -> Option<Value> {
        let msg_type = message
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let should_buffer = BUFFERED_MESSAGE_TYPES.contains(&msg_type.as_str())
            || (source == MessageSource::Window && self.buffered.contains_key(&msg_type));
        if should_buffer && !self.subscribers.contains(&msg_type) {
            if msg_type == "personal-workspace-access-blocked" {
                // Matching iQ1J: keep only the latest blocked notice.
                self.buffered.insert(msg_type, vec![message]);
            } else {
                self.buffered.entry(msg_type).or_default().push(message);
            }
            return None;
        }
        if self.subscribers.contains(&msg_type) {
            *self.delivered_counts.entry(msg_type).or_insert(0) += 1;
            return Some(message);
        }
        None
    }

    /// Number of currently buffered messages for `message_type`.
    #[must_use]
    pub fn buffered_len(&self, message_type: &str) -> usize {
        self.buffered.get(message_type).map_or(0, Vec::len)
    }

    /// Clears subscribers, buffers, and delivery counters (`iQ1J.reset`).
    pub fn reset(&mut self) {
        self.buffered.clear();
        self.delivered_counts.clear();
        self.subscribers.clear();
    }
}

/// Structured log severity matching `Rhz8`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Warning,
    Error,
}

/// Structured error issue sanitized by `PG5n`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SanitizedIssue {
    pub code: String,
    pub path: Vec<String>,
}

/// Sanitized error payload matching `PG5n.x`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SanitizedError {
    pub error_name: String,
    pub error_message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_stack: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub error_issues: Vec<SanitizedIssue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_cause: Option<Box<SanitizedError>>,
}

/// Truncates a string to at most `max_chars` Unicode scalar values.
fn truncate_chars(input: &str, max_chars: usize) -> String {
    input.chars().take(max_chars).collect()
}

/// Sanitizes an error object matching `PG5n.x` bounds and cause-chain depth limit (`<= 3`).
#[must_use]
pub fn sanitize_error(
    name: &str,
    message: &str,
    stack: Option<&str>,
    code: Option<&str>,
    issues: &[SanitizedIssue],
    cause: Option<SanitizedError>,
) -> SanitizedError {
    sanitize_error_depth(name, message, stack, code, issues, cause, 0)
}

fn sanitize_error_depth(
    name: &str,
    message: &str,
    stack: Option<&str>,
    code: Option<&str>,
    issues: &[SanitizedIssue],
    cause: Option<SanitizedError>,
    depth: usize,
) -> SanitizedError {
    let sanitized_issues = issues
        .iter()
        .take(MAX_ERROR_ISSUES)
        .map(|issue| SanitizedIssue {
            code: truncate_chars(&issue.code, MAX_ERROR_NAME_LEN),
            path: issue
                .path
                .iter()
                .take(MAX_ERROR_ISSUE_PATH)
                .map(|seg| truncate_chars(seg, MAX_ERROR_NAME_LEN))
                .collect(),
        })
        .collect();
    let error_cause = if depth < MAX_ERROR_CAUSE_DEPTH {
        cause.map(|c| {
            Box::new(sanitize_error_depth(
                &c.error_name,
                &c.error_message,
                c.error_stack.as_deref(),
                c.error_code.as_deref(),
                &c.error_issues,
                c.error_cause.map(|inner| *inner),
                depth + 1,
            ))
        })
    } else {
        None
    };
    SanitizedError {
        error_name: truncate_chars(name, MAX_ERROR_NAME_LEN),
        error_message: truncate_chars(message, MAX_ERROR_MESSAGE_LEN),
        error_stack: stack.map(|s| truncate_chars(s, MAX_ERROR_STACK_LEN)),
        error_code: code.map(|c| truncate_chars(c, MAX_ERROR_NAME_LEN)),
        error_issues: sanitized_issues,
        error_cause,
    }
}

/// Safe/sensitive tag container matching `H5tQ`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LogTags {
    #[serde(default)]
    pub safe: BTreeMap<String, Value>,
    #[serde(default)]
    pub sensitive: BTreeMap<String, Value>,
}

/// One buffered log entry matching `H5tQ`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LogEntry {
    pub timestamp_ms: u64,
    pub level: LogLevel,
    pub message: String,
    pub tags: LogTags,
}

/// 500-entry startup log buffer matching `H5tQ`.
#[derive(Debug)]
pub struct BufferedLogger {
    buffer: VecDeque<LogEntry>,
    max_buffer_size: usize,
    logged_dropped_warning: bool,
}

impl Default for BufferedLogger {
    fn default() -> Self {
        Self::new(MAX_BUFFERED_LOG_MESSAGES)
    }
}

impl BufferedLogger {
    /// Creates a new logger with the given maximum buffer size.
    #[must_use]
    pub fn new(max_buffer_size: usize) -> Self {
        Self {
            buffer: VecDeque::new(),
            max_buffer_size,
            logged_dropped_warning: false,
        }
    }

    /// Pushes one structured log message, recording the overflow warning once when full.
    pub fn log(&mut self, timestamp_ms: u64, level: LogLevel, message: &str, tags: LogTags) {
        if self.buffer.len() >= self.max_buffer_size {
            if !self.logged_dropped_warning {
                self.logged_dropped_warning = true;
                self.buffer.push_back(LogEntry {
                    timestamp_ms,
                    level: LogLevel::Warning,
                    message: DROPPED_LOG_WARNING.to_owned(),
                    tags: LogTags::default(),
                });
            }
            return;
        }
        self.buffer.push_back(LogEntry {
            timestamp_ms,
            level,
            message: message.to_owned(),
            tags,
        });
    }

    /// Drains all buffered log entries in FIFO order.
    pub fn flush(&mut self) -> Vec<LogEntry> {
        self.logged_dropped_warning = false;
        self.buffer.drain(..).collect()
    }

    /// Number of currently buffered entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.buffer.len()
    }

    /// Returns `true` when the buffer holds no entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.buffer.is_empty()
    }
}

/// Document visibility state for [`FocusTracker`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisibilityState {
    Visible,
    Hidden,
}

/// Window focus state for [`FocusTracker`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowFocus {
    Focused,
    Blurred,
}

/// Startup focus state matching `lGfs`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FocusStatus {
    Unseen,
    Focused { at_ms: f64, already_focused: bool },
    Interrupted,
}

/// Tracks whether the window remained focused and visible from launch (`lGfs`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FocusTracker {
    status: FocusStatus,
}

impl Default for FocusTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl FocusTracker {
    /// Creates a new tracker in [`FocusStatus::Unseen`].
    #[must_use]
    pub const fn new() -> Self {
        Self {
            status: FocusStatus::Unseen,
        }
    }

    /// Updates focus tracking using the exact `lGfs` transition rules.
    pub fn update(
        &mut self,
        visibility: VisibilityState,
        focus: WindowFocus,
        timestamp_ms: f64,
        from_event: bool,
    ) -> &FocusStatus {
        if self.status != FocusStatus::Interrupted
            && visibility == VisibilityState::Visible
            && focus == WindowFocus::Focused
        {
            if self.status == FocusStatus::Unseen {
                self.status = FocusStatus::Focused {
                    at_ms: timestamp_ms,
                    already_focused: !from_event,
                };
            }
        } else if self.status != FocusStatus::Unseen {
            self.status = FocusStatus::Interrupted;
        }
        &self.status
    }

    /// Current status snapshot.
    #[must_use]
    pub const fn status(&self) -> &FocusStatus {
        &self.status
    }
}

/// Feature support state matching `Z4s1.c`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum FeatureSupport {
    Unknown = 0,
    Native = 1,
    Polyfilled = 2,
    Unsupported = 3,
    Partial = 4,
}

/// Detected platform capability snapshot matching `bhab.K`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebPlatformCapabilities {
    pub popover: FeatureSupport,
    pub interest_invokers: FeatureSupport,
    pub anchor_positioning: FeatureSupport,
}

impl Default for WebPlatformCapabilities {
    fn default() -> Self {
        Self {
            popover: FeatureSupport::Unknown,
            interest_invokers: FeatureSupport::Unknown,
            anchor_positioning: FeatureSupport::Unknown,
        }
    }
}

/// Resolves initial route from `<meta name="initial-route">` or `?initialRoute=` (`etMU`).
#[must_use]
pub fn resolve_initial_route(meta_content: Option<&str>, query: &str) -> Option<String> {
    if let Some(trimmed) = meta_content.map(str::trim).filter(|s| !s.is_empty()) {
        return Some(trimmed.to_owned());
    }
    let q = query.strip_prefix('?').unwrap_or(query);
    for (k, v) in url::form_urlencoded::parse(q.as_bytes()) {
        if k == "initialRoute" {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_owned());
            }
        }
    }
    None
}

/// Clip modes warmed by `graphics-prewarmer` (`29767.4eb257760a.js`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WarmupClipMode {
    None,
    Rounded,
    Fractional,
}

/// Opacity compositing modes warmed by `graphics-prewarmer` (`29767.4eb257760a.js`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WarmupOpacityMode {
    Child,
    Parent,
    Gpu,
    Layer,
    Full,
}

/// One compositing sample in the `29767` graphics prewarmer matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrewarmerSample {
    pub index: usize,
    pub clip: WarmupClipMode,
    pub opacity: WarmupOpacityMode,
    pub css_class: &'static str,
}

/// 2×2 PNG data URI used by `29767.4eb257760a.js` to prime image compositing layers.
pub const PREWARMER_SAMPLE_PNG_DATA_URI: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAEUlEQVR42mNgYGD4z4AE/gMADwMB/+56SD4AAAAASUVORK5CYII=";

/// Masked color emoji sample rendered inside `ModelPickerTriggerEffortLabel-xGzgW7`.
pub const PREWARMER_MASKED_TEXT_SAMPLE: &str = "\u{1F438}\u{26A1}";

/// Builds the exact 14-sample compositing matrix matching `29767.4eb257760a.js`.
#[must_use]
pub fn graphics_prewarmer_samples() -> Vec<PrewarmerSample> {
    let groups: [(WarmupClipMode, &[WarmupOpacityMode]); 3] = [
        (
            WarmupClipMode::None,
            &[
                WarmupOpacityMode::Child,
                WarmupOpacityMode::Parent,
                WarmupOpacityMode::Gpu,
                WarmupOpacityMode::Layer,
                WarmupOpacityMode::Full,
            ],
        ),
        (
            WarmupClipMode::Rounded,
            &[
                WarmupOpacityMode::Child,
                WarmupOpacityMode::Parent,
                WarmupOpacityMode::Gpu,
                WarmupOpacityMode::Layer,
                WarmupOpacityMode::Full,
            ],
        ),
        (
            WarmupClipMode::Fractional,
            &[
                WarmupOpacityMode::Gpu,
                WarmupOpacityMode::Layer,
                WarmupOpacityMode::Child,
                WarmupOpacityMode::Parent,
            ],
        ),
    ];
    let mut out = Vec::with_capacity(14);
    for (clip, modes) in groups {
        for &opacity in modes {
            let css_class = match opacity {
                WarmupOpacityMode::Child => "opacity-50",
                WarmupOpacityMode::Parent => "opacity-50",
                WarmupOpacityMode::Gpu => "transform-gpu opacity-50",
                WarmupOpacityMode::Layer => "will-change-opacity opacity-50",
                WarmupOpacityMode::Full => "rotate-5 bg-cover",
            };
            out.push(PrewarmerSample {
                index: out.len(),
                clip,
                opacity,
                css_class,
            });
        }
    }
    out
}
