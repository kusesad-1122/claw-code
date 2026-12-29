#![forbid(unsafe_code)]
//! Pure-Rust 1:1 translation of the extracted Codex front-end shell.
//!
//! Includes:
//! - All 11 HTML page templates with byte-for-byte raw rendering and typed dynamic builders
//! - `codex-host-chunked-message-v1` streaming token codec (`Awqt`, `bFN9`, `oLkc`)
//! - Message bus, host bridge, 500-entry buffered logger, error sanitizer, startup milestones,
//!   focus tracker, capability snapshot, and `graphics-prewarmer` sample matrix
//! - Codex shared domain modules from `446058.9c86ee8e7d.js` (themes, error classifier,
//!   deep links, app-server method allowlist, visualize rewriter, heartbeat, settings)
//! - Orbit character enums, runtime selector, framing math, NUX playlist state machine,
//!   frame lease host, and `orbit-characters.data` (`ORBZLIB1`) parser
//! - CSS bundle / JS chunk / rspack async chunk-map inspector
//! - Pinned SHA-256 inventory and byte-for-byte verifier for all 58 extracted files

pub mod assets;
pub mod bridge;
pub mod chunked_message;
pub mod domain;
pub mod manifest;
pub mod orbit;
pub mod templates;

pub use manifest::{
    ASSET_ENTRIES, MANIFEST_JSON, PAGE_ENTRIES, VerificationReport, verify_shell_dir,
};
pub use templates::ShellPageId;
