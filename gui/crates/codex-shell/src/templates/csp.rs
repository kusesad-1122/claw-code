//! Content-Security-Policy definitions and structured parser for Codex shell pages.

use serde::{Deserialize, Serialize};

/// Exact CSP header embedded in `webview/index.html`, `detached-window.html`,
/// and `graphics-prewarmer.html`.
pub const CSP_ELECTRON_WEBVIEW: &str = concat!(
    "default-src 'none'; ",
    "img-src 'self' app: blob: data: https:; ",
    "child-src 'self' blob: codex-sandbox://*.web-sandbox.oaiusercontent.com codex-sandbox://web-sandbox.oaiusercontent.com https://*.web-sandbox.oaiusercontent.com https://web-sandbox.oaiusercontent.com; ",
    "frame-src 'self' blob: codex-sandbox://*.web-sandbox.oaiusercontent.com codex-sandbox://web-sandbox.oaiusercontent.com https://*.web-sandbox.oaiusercontent.com https://cdn.plaid.com https://cdn.platform.openai.com https://chatgpt.com/backend-api/sentinel/frame.html https://codepen.io https://docs.google.com/document/d/ https://docs.google.com/presentation/d/ https://docs.google.com/spreadsheets/d/ https://drive.google.com/file/d/ https://embed.apple-mapkit.com/v1/embed https://hooks.stripe.com https://inquiry.withpersona.com https://js.stripe.com https://mfe.prod.us-exp-api.experiancs.com https://mfe.uat.us-exp-api.experiancs.com https://openai.launchgiftcards.com https://player.vimeo.com/video/ https://web-sandbox.oaiusercontent.com https://www.google.com/maps https://www.google.com/maps/embed https://www.youtube.com; ",
    "worker-src 'self' blob:; ",
    "script-src 'self' 'sha256-Z2/iFzh9VMlVkEOar1f/oSHWwQk3ve1qk/C2WdsC4Xk=' 'wasm-unsafe-eval' https://cdn.plaid.com/link/v2/stable/link-initialize.js https://chatgpt.com/backend-api/sentinel/sdk.js https://chatgpt.com/sentinel/ https://js.stripe.com https://persistent.oaistatic.com/voice/silero-vad-v6/ort-wasm-simd-threaded.3101568d9c131ea89d4c693fbff3e0d0c3dcbcf1baa09fd871b86662a071bd1a.module.js; ",
    "style-src 'self' 'unsafe-inline'; ",
    "font-src 'self' data:; ",
    "media-src 'self' app: blob: data: https:; ",
    "connect-src 'self' app://fs/thread-images/ blob: https://ab.chatgpt.com https://api.mapbox.com https://api.stripe.com https://cdn.openai.com https://events.mapbox.com https://learn.chatgpt.com https://persistent.oaistatic.com https://production.plaid.com https://sandbox.plaid.com wss://*.api.openai.com/ws wss://*.api.openai.org/ws wss://chatgpt-staging.com/backend-api/pages/realtime-broker/ wss://chatgpt.com wss://ws.chatgpt-staging.com wss://ws.chatgpt.com;",
);

/// Exact CSP header embedded in Orbit character iframe documents (`frame.html`,
/// `nux-avatar.html`).
pub const CSP_ORBIT_FRAME: &str = "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; connect-src 'self'; worker-src 'self'; base-uri 'none'";

/// A single parsed directive from a Content-Security-Policy string.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CspDirective {
    pub name: String,
    pub sources: Vec<String>,
}

/// Parses a CSP header value into ordered directives.
#[must_use]
pub fn parse_csp(policy: &str) -> Vec<CspDirective> {
    policy
        .split(';')
        .filter_map(|raw| {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return None;
            }
            let mut parts = trimmed.split_whitespace();
            let name = parts.next()?.to_owned();
            let sources = parts.map(str::to_owned).collect();
            Some(CspDirective { name, sources })
        })
        .collect()
}

/// Escapes text for safe inclusion inside HTML element bodies and double-quoted attributes.
#[must_use]
pub fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Renders `<script type="module" src="..."></script>` tags in exact load order.
#[must_use]
pub fn render_module_scripts(scripts: &[&str]) -> String {
    let mut out = String::new();
    for src in scripts {
        out.push_str(r#"<script type="module" src=""#);
        out.push_str(src);
        out.push_str(r#""></script>"#);
    }
    out
}
