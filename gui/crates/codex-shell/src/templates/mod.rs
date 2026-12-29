//! Typed Rust ports of all 11 HTML page templates extracted from Codex.

pub mod csp;
pub mod detached_window;
pub mod graphics_prewarmer;
pub mod orbit_pages;
pub mod sign_in_complete;
pub mod sign_in_error;
pub mod sign_into_codex;
pub mod signed_in_to_codex;
pub mod visualization_viewer;
pub mod webview_index;

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// Identifier for one of the 11 front-end shell page templates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ShellPageId {
    SignIntoCodex,
    SignedInToCodex,
    SignInComplete,
    SignInError,
    VisualizationInline,
    VisualizationIframe,
    OrbitFrame,
    OrbitNuxAvatar,
    DetachedWindow,
    GraphicsPrewarmer,
    WebviewIndex,
}

impl ShellPageId {
    /// All 11 page identifiers in manifest order.
    pub const ALL: [Self; 11] = [
        Self::SignIntoCodex,
        Self::SignedInToCodex,
        Self::SignInComplete,
        Self::SignInError,
        Self::VisualizationInline,
        Self::VisualizationIframe,
        Self::OrbitFrame,
        Self::OrbitNuxAvatar,
        Self::DetachedWindow,
        Self::GraphicsPrewarmer,
        Self::WebviewIndex,
    ];

    /// Relative template path inside `codex-frontend-shell/`.
    #[must_use]
    pub const fn manifest_path(self) -> &'static str {
        match self {
            Self::SignIntoCodex => "pages/embedded/sign-into-codex.html",
            Self::SignedInToCodex => "pages/embedded/signed-in-to-codex.html",
            Self::SignInComplete => "pages/embedded/embedded-266580266.html",
            Self::SignInError => "pages/embedded/codex-sign-in-error.html",
            Self::VisualizationInline => "pages/embedded/embedded-269207170.html",
            Self::VisualizationIframe => "pages/embedded/embedded-269207744.html",
            Self::OrbitFrame => {
                "pages/webview/assets/orbit-character-0c00b3b7469cd4fd/dc076f1e58d59c4e/frame.html"
            }
            Self::OrbitNuxAvatar => {
                "pages/webview/assets/orbit-character-0c00b3b7469cd4fd/dc076f1e58d59c4e/nux-avatar.html"
            }
            Self::DetachedWindow => "pages/webview/detached-window.html",
            Self::GraphicsPrewarmer => "pages/webview/graphics-prewarmer.html",
            Self::WebviewIndex => "pages/webview/index.html",
        }
    }

    /// Canonical HTTP route when served by `codex-shell serve`.
    #[must_use]
    pub const fn route(self) -> &'static str {
        match self {
            Self::SignIntoCodex => "/auth/sign-into-codex",
            Self::SignedInToCodex => "/auth/signed-in-to-codex",
            Self::SignInComplete => "/auth/complete",
            Self::SignInError => "/auth/error",
            Self::VisualizationInline => "/vis/inline",
            Self::VisualizationIframe => "/vis/iframe",
            Self::OrbitFrame => "/orbit/frame.html",
            Self::OrbitNuxAvatar => "/orbit/nux-avatar.html",
            Self::DetachedWindow => "/detached-window.html",
            Self::GraphicsPrewarmer => "/graphics-prewarmer.html",
            Self::WebviewIndex => "/index.html",
        }
    }

    /// Short CLI slug.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::SignIntoCodex => "sign-into-codex",
            Self::SignedInToCodex => "signed-in-to-codex",
            Self::SignInComplete => "sign-in-complete",
            Self::SignInError => "sign-in-error",
            Self::VisualizationInline => "vis-inline",
            Self::VisualizationIframe => "vis-iframe",
            Self::OrbitFrame => "orbit-frame",
            Self::OrbitNuxAvatar => "orbit-nux",
            Self::DetachedWindow => "detached",
            Self::GraphicsPrewarmer => "prewarmer",
            Self::WebviewIndex => "index",
        }
    }

    /// Renders the exact raw template bytes matching the extracted container byte-for-byte.
    #[must_use]
    pub fn render_raw_bytes(self) -> Vec<u8> {
        match self {
            Self::SignIntoCodex => sign_into_codex::render_raw_bytes(),
            Self::SignedInToCodex => signed_in_to_codex::render_raw_bytes(),
            Self::SignInComplete => sign_in_complete::render_raw_bytes(),
            Self::SignInError => sign_in_error::render_raw_bytes(),
            Self::VisualizationInline => visualization_viewer::render_inline_raw_bytes(),
            Self::VisualizationIframe => visualization_viewer::render_iframe_raw_bytes(),
            Self::OrbitFrame => orbit_pages::render_frame_html_bytes(),
            Self::OrbitNuxAvatar => orbit_pages::render_nux_avatar_html_bytes(),
            Self::DetachedWindow => detached_window::render_raw_bytes(),
            Self::GraphicsPrewarmer => graphics_prewarmer::render_raw_bytes(),
            Self::WebviewIndex => webview_index::render_raw_bytes(),
        }
    }
}

impl fmt::Display for ShellPageId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.slug())
    }
}

impl FromStr for ShellPageId {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "sign-into-codex" | "sign-in" => Ok(Self::SignIntoCodex),
            "signed-in-to-codex" | "signed-in" => Ok(Self::SignedInToCodex),
            "sign-in-complete" | "complete" | "embedded-266580266" => Ok(Self::SignInComplete),
            "sign-in-error" | "error" | "codex-sign-in-error" => Ok(Self::SignInError),
            "vis-inline" | "embedded-269207170" => Ok(Self::VisualizationInline),
            "vis-iframe" | "embedded-269207744" => Ok(Self::VisualizationIframe),
            "orbit-frame" | "frame" => Ok(Self::OrbitFrame),
            "orbit-nux" | "nux-avatar" | "nux" => Ok(Self::OrbitNuxAvatar),
            "detached" | "detached-window" => Ok(Self::DetachedWindow),
            "prewarmer" | "graphics-prewarmer" => Ok(Self::GraphicsPrewarmer),
            "index" | "webview" | "main" => Ok(Self::WebviewIndex),
            other => Err(format!("unknown shell page identifier: {other}")),
        }
    }
}
