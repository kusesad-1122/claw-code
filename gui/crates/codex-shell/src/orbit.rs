//! Orbit Character runtime enums, framing math, playlist state machine, iframe host protocol,
//! and `orbit-characters.data` container parser.
//!
//! Direct Rust port of:
//! - `runtime/orbit-enums.mjs`
//! - `dc076f1e58d59c4e/runtime.mjs`
//! - `dc076f1e58d59c4e/avatar-framing.mjs`
//! - `dc076f1e58d59c4e/nux-playlist.mjs`
//! - `dc076f1e58d59c4e/nux-avatar.mjs`
//! - `dc076f1e58d59c4e/frame.mjs`

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

/// Fallback subdirectory for single-thread WASM runtime (`runtime.mjs`).
pub const FALLBACK_DIRECTORY: &str = "single-thread";

/// Published runtime asset extensions (`runtime.mjs`).
pub const RUNTIME_EXTENSIONS: [&str; 3] = ["mjs", "wasm", "data"];

/// Maximum allowed serialized character state payload in `frame.mjs` (`65536` bytes).
pub const MAX_CHARACTER_STATE_BYTES: usize = 65_536;

/// Magic header for compressed payload blocks inside `orbit-characters.data`.
pub const ORB_ZLIB_MAGIC: &[u8; 8] = b"ORBZLIB1";

/// Stable appearance slot categories (`OrbitCharacters.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(i32)]
pub enum Category {
    Shape = 0,
    Color = 1,
    Eyes = 2,
    Eyewear = 3,
    Accessory = 4,
}

/// Legacy quality levels (`orbit-enums.mjs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(i32)]
pub enum Quality {
    Automatic = 0,
    Compact = 1,
    Balanced = 2,
    Detailed = 3,
}

/// Pointer input phase (`orbit-enums.mjs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(i32)]
pub enum PointerPhase {
    Down = 0,
    Move = 1,
    Up = 2,
    Cancel = 3,
}

/// Character reaction kind (`orbit-enums.mjs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(i32)]
pub enum ReactionKind {
    Wave = 1,
    Signature = 2,
}

/// Result of calling `character.playReaction` (`orbit-enums.mjs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(i32)]
pub enum ReactionResult {
    Accepted = 0,
    Busy = 1,
    Unsupported = 2,
    Unavailable = 3,
}

/// Activity command type (`orbit-enums.mjs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(i32)]
pub enum ActivityCommandType {
    Start = 1,
    Stop = 2,
    Restore = 3,
}

/// Complete catalog of all 59 Orbit `ActivityKind` discriminants (`orbit-enums.mjs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(i32)]
pub enum ActivityKind {
    None = 0,
    Working = 1,
    Searching = 2,
    Creating = 3,
    Payment = 4,
    Thinking = 5,
    NeedsInput = 6,
    Ready = 7,
    Paused = 8,
    Error = 9,
    Peek = 12,
    Float = 13,
    Shimmy = 15,
    DoubleTake = 16,
    LittleHop = 17,
    Wink = 18,
    Wave = 19,
    SquishAndStretch = 20,
    EyeSmile = 22,
    DoubleBlink = 23,
    LookAround = 25,
    SlowNod = 26,
    CuriousTilt = 27,
    LeanCloser = 31,
    Breathe = 32,
    Squint = 33,
    TraceATriangle = 53,
    EyesClosed = 55,
    OneEyeAtATime = 58,
    RockToRest = 78,
    TakeABow = 81,
    LookUpAndNod = 86,
    TurnToProfile = 89,
    LowSweep = 90,
    RaiseABrow = 91,
    SlowToOpen = 94,
    ChinDip = 198,
    KeyPress = 201,
    BankAtTheEdge = 209,
    LeanInToRead = 210,
    PerkLittleHop = 211,
    Unfold = 212,
    ComeCloser = 215,
    Backflip = 218,
    BlossieLookAround = 222,
    WatchOverhead = 223,
    ReadBelow = 224,
    Pirouette = 228,
    BarrelRoll = 229,
    LittleShiver = 230,
    DriftUp = 231,
    Throttled = 232,
    MeetingListen = 233,
    StudyFindTheMiddle = 1013,
    StudyFactorDown = 1034,
    StudyOddOneLeft = 1073,
    WorkCountThrough = 1130,
    WorkProofTwoColumns = 1131,
    WorkWorkTheEraser = 1138,
    WorkUnderline = 1139,
    PulseTwoTicksAndAHold = 1143,
    BusyTwoLaneDash = 1194,
    BusyAugerWalk = 1228,
    ThinkingInspecting = 1311,
    ThinkingConsideringTwoOptions = 1312,
    ThinkingDisagreeing = 1313,
}

impl ActivityKind {
    /// All 66 entries defined in `orbit-enums.mjs` (0..=1313).
    pub const ALL: [Self; 66] = [
        Self::None,
        Self::Working,
        Self::Searching,
        Self::Creating,
        Self::Payment,
        Self::Thinking,
        Self::NeedsInput,
        Self::Ready,
        Self::Paused,
        Self::Error,
        Self::Peek,
        Self::Float,
        Self::Shimmy,
        Self::DoubleTake,
        Self::LittleHop,
        Self::Wink,
        Self::Wave,
        Self::SquishAndStretch,
        Self::EyeSmile,
        Self::DoubleBlink,
        Self::LookAround,
        Self::SlowNod,
        Self::CuriousTilt,
        Self::LeanCloser,
        Self::Breathe,
        Self::Squint,
        Self::TraceATriangle,
        Self::EyesClosed,
        Self::OneEyeAtATime,
        Self::RockToRest,
        Self::TakeABow,
        Self::LookUpAndNod,
        Self::TurnToProfile,
        Self::LowSweep,
        Self::RaiseABrow,
        Self::SlowToOpen,
        Self::ChinDip,
        Self::KeyPress,
        Self::BankAtTheEdge,
        Self::LeanInToRead,
        Self::PerkLittleHop,
        Self::Unfold,
        Self::ComeCloser,
        Self::Backflip,
        Self::BlossieLookAround,
        Self::WatchOverhead,
        Self::ReadBelow,
        Self::Pirouette,
        Self::BarrelRoll,
        Self::LittleShiver,
        Self::DriftUp,
        Self::Throttled,
        Self::MeetingListen,
        Self::StudyFindTheMiddle,
        Self::StudyFactorDown,
        Self::StudyOddOneLeft,
        Self::WorkCountThrough,
        Self::WorkProofTwoColumns,
        Self::WorkWorkTheEraser,
        Self::WorkUnderline,
        Self::PulseTwoTicksAndAHold,
        Self::BusyTwoLaneDash,
        Self::BusyAugerWalk,
        Self::ThinkingInspecting,
        Self::ThinkingConsideringTwoOptions,
        Self::ThinkingDisagreeing,
    ];
}

/// Activity outcome enum (`orbit-enums.mjs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(i32)]
pub enum ActivityOutcome {
    Neutral = 0,
    ArtifactReady = 1,
    PaymentPaid = 2,
    InputReceived = 3,
    ThinkingResolved = 4,
}

/// Activity entry kind (`orbit-enums.mjs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(i32)]
pub enum ActivityEntry {
    Start = 0,
    Sustained = 1,
}

/// Activity apply result (`orbit-enums.mjs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(i32)]
pub enum ActivityApplyResult {
    Applied = 0,
    Unchanged = 1,
    IgnoredSequence = 2,
    IgnoredEpisode = 3,
    InvalidArgument = -1,
    WrongThread = -2,
    SequenceConflict = -3,
    EpisodeKindConflict = -4,
    RestoreAfterBinding = -5,
}

/// Cycle rest motion mode (`orbit-enums.mjs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(i32)]
pub enum CycleRestMotion {
    Standard = 0,
    GentleFloat = 1,
}

/// Cycle ordering mode (`orbit-enums.mjs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(i32)]
pub enum CycleOrder {
    Ordered = 0,
    Shuffled = 1,
}

/// Activity theme mode (`orbit-enums.mjs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(i32)]
pub enum ActivityTheme {
    Light = 0,
    Dark = 1,
}

/// Frame render outcome (`orbit-enums.mjs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(i32)]
pub enum RenderOutcome {
    NotCalled = 0,
    Inactive = 1,
    InvalidTime = 2,
    Idle = 3,
    Preparing = 4,
    NotAdmitted = 5,
    Submitted = 6,
    Failed = 7,
}

/// GPU/frame timing availability (`orbit-enums.mjs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(i32)]
pub enum TimingStatus {
    Unknown = 0,
    Unsupported = 1,
    Pending = 2,
    Available = 3,
}

/// Character data source (`orbit-enums.mjs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(i32)]
pub enum CharacterSource {
    None = 0,
    Compiled = 1,
    Bundled = 2,
    DiskCache = 3,
    Resident = 4,
}

/// Cross-origin isolation capability for `select_runtime`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrossOriginIsolation {
    Isolated,
    NotIsolated,
}

/// `SharedArrayBuffer` capability for `select_runtime`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SharedArrayBufferSupport {
    Available,
    Unavailable,
}

/// Resolved Orbit runtime path selector matching `runtime.mjs::selectRuntime`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeSelection {
    pub threaded: bool,
    pub directory: String,
}

impl RuntimeSelection {
    /// Selects threaded or `single-thread` runtime directory (`runtime.mjs`).
    #[must_use]
    pub fn select(
        isolation: CrossOriginIsolation,
        shared_array_buffer: SharedArrayBufferSupport,
    ) -> Self {
        let threaded = isolation == CrossOriginIsolation::Isolated
            && shared_array_buffer == SharedArrayBufferSupport::Available;
        let directory = if threaded {
            "../runtime/".to_owned()
        } else {
            format!("../runtime/{FALLBACK_DIRECTORY}/")
        };
        Self {
            threaded,
            directory,
        }
    }

    /// Resolves a runtime file relative path (`orbit-characters.data` is shared across runtimes).
    #[must_use]
    pub fn resolve_path(&self, file: &str) -> String {
        if file == "orbit-characters.data" {
            format!("../runtime/{file}")
        } else {
            format!("{}{file}", self.directory)
        }
    }
}

/// Tight bounding box of non-transparent pixels in a neutral RGBA frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlphaBounds {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
    pub width: u32,
    pub height: u32,
}

/// Computes pixel alpha bounding box for an RGBA buffer where alpha > `threshold`.
#[must_use]
pub fn compute_alpha_bounds(
    rgba: &[u8],
    width: u32,
    height: u32,
    threshold: u8,
) -> Option<AlphaBounds> {
    let mut left = width;
    let mut top = height;
    let mut right = 0u32;
    let mut bottom = 0u32;
    let mut found = false;
    for y in 0..height {
        for x in 0..width {
            let idx = ((y * width + x) as usize) * 4 + 3;
            let Some(&alpha) = rgba.get(idx) else {
                break;
            };
            if alpha > threshold {
                found = true;
                left = left.min(x);
                top = top.min(y);
                right = right.max(x + 1);
                bottom = bottom.max(y + 1);
            }
        }
    }
    found.then_some(AlphaBounds {
        left,
        top,
        right,
        bottom,
        width: right.saturating_sub(left),
        height: bottom.saturating_sub(top),
    })
}

/// Framing transform produced by `avatar-framing.mjs::fitNeutral`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NeutralFit {
    pub scale: f64,
    pub x: f64,
    pub y: f64,
}

/// Computes the exact half-size portrait transform inside a doubled renderer (`0.82 * 0.5`).
#[must_use]
pub fn fit_neutral(
    bounds: AlphaBounds,
    canvas_width: u32,
    canvas_height: u32,
) -> Option<NeutralFit> {
    if bounds.width == 0 || bounds.height == 0 || canvas_width == 0 || canvas_height == 0 {
        return None;
    }
    let w = f64::from(canvas_width);
    let h = f64::from(canvas_height);
    let scale = (w / f64::from(bounds.width)).min(h / f64::from(bounds.height)) * 0.82 * 0.5;
    let x = 0.5 - ((f64::from(bounds.left) + f64::from(bounds.right)) / (2.0 * w)) * scale;
    let y = 0.5 - ((f64::from(bounds.top) + f64::from(bounds.bottom)) / (2.0 * h)) * scale;
    Some(NeutralFit { scale, x, y })
}

/// Maps normalized viewport pointer coordinates into `[0.0, 1.0]` canvas coordinates.
#[must_use]
pub fn point_in_canvas(x: f64, y: f64, fit: NeutralFit) -> (f64, f64) {
    if fit.scale == 0.0 {
        return (0.0, 0.0);
    }
    let cx = ((0.25 + x * 0.5 - fit.x) / fit.scale).clamp(0.0, 1.0);
    let cy = ((0.25 + y * 0.5 - fit.y) / fit.scale).clamp(0.0, 1.0);
    (cx, cy)
}

/// Playlist phases matching `nux-playlist.mjs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NuxPhase {
    Signature,
    Working,
    Searching,
    Thinking,
}

impl NuxPhase {
    /// Activity cycle order matching `nux-playlist.mjs::activityCycle`.
    pub const ACTIVITY_CYCLE: [Self; 3] = [Self::Working, Self::Searching, Self::Thinking];

    /// Corresponding [`ActivityKind`] value (`nux-playlist.mjs::activityKinds`).
    #[must_use]
    pub const fn activity_kind(self) -> ActivityKind {
        match self {
            Self::Signature => ActivityKind::None,
            Self::Working => ActivityKind::Working,
            Self::Searching => ActivityKind::Searching,
            Self::Thinking => ActivityKind::Thinking,
        }
    }

    fn next_activity(self) -> Self {
        match self {
            Self::Working => Self::Searching,
            Self::Searching => Self::Thinking,
            Self::Thinking | Self::Signature => Self::Working,
        }
    }
}

/// Configuration for [`NuxPlaylistState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NuxPlaylistConfig {
    pub active: bool,
    pub motion_active: bool,
    pub reduced_motion: bool,
}

/// Commands emitted by [`NuxPlaylistState::tick`] for the backing renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlaylistCommand {
    PlaySignature,
    StartActivity {
        phase: NuxPhase,
        kind: ActivityKind,
        sequence: u64,
        episode: u64,
    },
    ProbeSignature,
}

/// Deterministic Rust port of `nux-playlist.mjs`'s two-stage playlist state machine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NuxPlaylistState {
    pub active: bool,
    pub motion_active: bool,
    pub reduced_motion: bool,
    pub ready: bool,
    pub phase: NuxPhase,
    pub started: bool,
    pub elapsed: f64,
    pub clock: f64,
    pub last_now_ms: Option<f64>,
    pub sequence: u64,
    pub episode: u64,
    pub next_probe: f64,
    pub restart_reaction: bool,
}

impl Default for NuxPlaylistState {
    fn default() -> Self {
        Self::new()
    }
}

impl NuxPlaylistState {
    /// Creates a new playlist in the idle `signature` phase.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            active: false,
            motion_active: false,
            reduced_motion: true,
            ready: false,
            phase: NuxPhase::Signature,
            started: false,
            elapsed: 0.0,
            clock: 0.0,
            last_now_ms: None,
            sequence: 0,
            episode: 0,
            next_probe: 0.0,
            restart_reaction: false,
        }
    }

    /// Applies `dot-avatar-config` matching `NuxPlaylist.configure`.
    pub fn configure(&mut self, config: NuxPlaylistConfig) {
        if self.active && !config.active {
            if self.started && self.phase == NuxPhase::Signature {
                self.restart_reaction = true;
            }
            self.last_now_ms = None;
        }
        self.active = config.active;
        self.motion_active = config.motion_active;
        self.reduced_motion = config.reduced_motion;
    }

    /// Advances the private visible-time clock (`delta <= 0.1s`) and returns any triggered commands.
    pub fn tick(
        &mut self,
        now_ms: f64,
        stages_ready: bool,
        signature_probe_result: ReactionResult,
    ) -> Vec<PlaylistCommand> {
        let mut commands = Vec::new();
        if !self.active {
            return commands;
        }
        let delta = self
            .last_now_ms
            .map_or(0.0, |prev| ((now_ms - prev) / 1000.0).clamp(0.0, 0.1));
        self.last_now_ms = Some(now_ms);
        self.clock += delta;

        if !self.ready && stages_ready {
            self.ready = true;
        }
        if !self.ready || !self.motion_active {
            return commands;
        }
        if !self.started || (self.reduced_motion && self.phase != NuxPhase::Working) {
            let target = if self.reduced_motion {
                NuxPhase::Working
            } else {
                NuxPhase::Signature
            };
            commands.push(self.start_phase(target));
        }
        if self.restart_reaction && !self.reduced_motion {
            commands.push(self.start_phase(self.phase));
        }
        if !self.reduced_motion {
            self.elapsed += delta;
        }
        let is_activity_stage = self.phase != NuxPhase::Signature;
        if !self.reduced_motion && is_activity_stage && self.elapsed >= 6.0 {
            let next = self.phase.next_activity();
            commands.push(self.start_phase(next));
        } else if !self.reduced_motion && !is_activity_stage && self.clock >= self.next_probe {
            self.next_probe = self.clock + 0.1;
            commands.push(PlaylistCommand::ProbeSignature);
            if signature_probe_result == ReactionResult::Accepted {
                commands.push(self.start_phase(NuxPhase::Working));
            }
        }
        commands
    }

    fn start_phase(&mut self, phase: NuxPhase) -> PlaylistCommand {
        self.phase = phase;
        self.elapsed = 0.0;
        self.next_probe = self.clock + 0.1;
        self.started = true;
        self.restart_reaction = false;
        if phase == NuxPhase::Signature {
            PlaylistCommand::PlaySignature
        } else {
            self.sequence += 1;
            self.episode += 1;
            PlaylistCommand::StartActivity {
                phase,
                kind: phase.activity_kind(),
                sequence: self.sequence,
                episode: self.episode,
            }
        }
    }
}

/// Presentation mode managed by `frame.mjs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PresentationMode {
    Avatar,
    Editor,
}

/// Active lease ownership record matching `frame.mjs::currentLease`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresentationLease {
    pub owner_id: Option<String>,
    pub mode: PresentationMode,
}

/// Disposal summary logged by `frame.mjs::dispose`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameDisposeSummary {
    pub presentations_disposed: usize,
    pub retained_characters_disposed: usize,
    pub disposal_errors: usize,
}

/// Host message state machine matching `frame.mjs`.
#[derive(Debug, Clone, Default)]
pub struct OrbitFrameHost {
    pub disposed: bool,
    pub current_lease: Option<PresentationLease>,
    presentations: BTreeMap<&'static str, bool>,
}

impl OrbitFrameHost {
    /// Creates a new undisposed frame host.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Processes a parent postMessage payload according to `frame.mjs::receive`.
    /// Returns `true` when the message acquired or matched the active lease.
    pub fn receive(&mut self, data: &Value, legacy_mode: PresentationMode) -> bool {
        if self.disposed {
            return false;
        }
        let msg_type = data.get("type").and_then(Value::as_str).unwrap_or("");
        if msg_type == "orbit-character-dispose" {
            let msg_owner = data.get("ownerId").and_then(Value::as_str);
            let cur_owner = self
                .current_lease
                .as_ref()
                .and_then(|l| l.owner_id.as_deref());
            if msg_owner == cur_owner {
                self.dispose();
                return true;
            }
            return false;
        }
        if msg_type == "orbit-character" {
            let owner_val = data.get("ownerId");
            let owned = matches!(owner_val, Some(Value::String(_)));
            if owner_val.is_some() && !owned {
                return false;
            }
            let owner_id = owner_val.and_then(Value::as_str).map(str::to_owned);
            if !owned
                && self
                    .current_lease
                    .as_ref()
                    .is_some_and(|l| l.owner_id.is_some())
            {
                return false;
            }
            let mode = if owned {
                match data.get("presentation").and_then(Value::as_str) {
                    Some("avatar") => PresentationMode::Avatar,
                    Some("editor") => PresentationMode::Editor,
                    _ => return false,
                }
            } else {
                legacy_mode
            };
            let lease_changed = self
                .current_lease
                .as_ref()
                .is_none_or(|cur| cur.owner_id != owner_id || cur.mode != mode);
            if lease_changed {
                let valid_active = data.get("active").and_then(Value::as_bool).is_some();
                let valid_rm = data.get("reducedMotion").and_then(Value::as_bool).is_some();
                let state_len = data
                    .get("state")
                    .and_then(Value::as_array)
                    .map(Vec::len)
                    .unwrap_or(usize::MAX);
                let ready_ok = !owned
                    || data
                        .get("requestReady")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                if !valid_active || !valid_rm || state_len > MAX_CHARACTER_STATE_BYTES || !ready_ok
                {
                    return false;
                }
                let mode_key = match mode {
                    PresentationMode::Avatar => "avatar",
                    PresentationMode::Editor => "editor",
                };
                self.presentations.insert(mode_key, true);
                self.current_lease = Some(PresentationLease { owner_id, mode });
            }
            return true;
        }
        false
    }

    /// Disposes all active presentations and clears lease ownership.
    pub fn dispose(&mut self) -> FrameDisposeSummary {
        if self.disposed {
            return FrameDisposeSummary {
                presentations_disposed: 0,
                retained_characters_disposed: 0,
                disposal_errors: 0,
            };
        }
        self.disposed = true;
        let count = self.presentations.len();
        self.presentations.clear();
        self.current_lease = None;
        FrameDisposeSummary {
            presentations_disposed: count,
            retained_characters_disposed: count,
            disposal_errors: 0,
        }
    }
}

/// Errors encountered while parsing `orbit-characters.data`.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum OrbitDataError {
    #[error("orbit-characters.data is missing header manifest entries before ORBZLIB1")]
    MissingHeader,
    #[error("truncated ORBZLIB1 chunk header at offset {offset}")]
    TruncatedChunkHeader { offset: usize },
}

/// Parsed summary of one `ORBZLIB1` block inside `orbit-characters.data`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrbZlibBlock {
    pub offset: usize,
    pub uncompressed_len: u64,
    pub has_zlib_header: bool,
}

/// Parsed header and chunk inventory of `orbit-characters.data`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrbitDataArchive {
    pub total_bytes: usize,
    pub header_entries: Vec<String>,
    pub zlib_blocks: Vec<OrbZlibBlock>,
    pub total_uncompressed_bytes: u64,
    pub trailing_png_end_marker: bool,
}

/// Parses header entries and scans all `ORBZLIB1` blocks in `orbit-characters.data`.
///
/// # Errors
/// Returns [`OrbitDataError`] if no `ORBZLIB1` marker is present or a block header is truncated.
pub fn parse_orbit_data_archive(bytes: &[u8]) -> Result<OrbitDataArchive, OrbitDataError> {
    let first_magic =
        memchr::memmem::find(bytes, ORB_ZLIB_MAGIC).ok_or(OrbitDataError::MissingHeader)?;
    let header_text = String::from_utf8_lossy(&bytes[..first_magic]);
    let header_entries = header_text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();

    let mut zlib_blocks = Vec::new();
    let mut total_uncompressed_bytes = 0u64;
    let mut cursor = first_magic;
    while let Some(rel) = memchr::memmem::find(&bytes[cursor..], ORB_ZLIB_MAGIC) {
        let offset = cursor + rel;
        let header_end = offset + ORB_ZLIB_MAGIC.len() + 8;
        if header_end + 2 > bytes.len() {
            return Err(OrbitDataError::TruncatedChunkHeader { offset });
        }
        let mut len_bytes = [0u8; 8];
        len_bytes.copy_from_slice(&bytes[offset + 8..header_end]);
        let uncompressed_len = u64::from_le_bytes(len_bytes);
        let has_zlib_header =
            bytes[header_end] == 0x78 && matches!(bytes[header_end + 1], 0x01 | 0x5E | 0x9C | 0xDA);
        if has_zlib_header {
            total_uncompressed_bytes = total_uncompressed_bytes.saturating_add(uncompressed_len);
            zlib_blocks.push(OrbZlibBlock {
                offset,
                uncompressed_len,
                has_zlib_header,
            });
        }
        cursor = offset + ORB_ZLIB_MAGIC.len();
    }

    let trailing_png_end_marker = bytes.ends_with(b"IEND\xaeB`\x82");

    Ok(OrbitDataArchive {
        total_bytes: bytes.len(),
        header_entries,
        zlib_blocks,
        total_uncompressed_bytes,
        trailing_png_end_marker,
    })
}
