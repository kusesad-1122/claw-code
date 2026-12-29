//! Graphics compositor prewarmer shell (`pages/webview/graphics-prewarmer.html`).

use crate::templates::csp::{CSP_ELECTRON_WEBVIEW, render_module_scripts};

/// Shared master CSS bundle linked by `graphics-prewarmer.html`.
pub const STYLESHEET_HREF: &str = "/assets/c1686baad7bb.css";

/// Ordered list of all 5 ES module bootstrap chunks loaded by `graphics-prewarmer.html`.
pub const BOOTSTRAP_MODULES: [&str; 5] = [
    "/assets/542424.688a397e46.js",
    "/assets/836878.07ecf5d7c8.js",
    "/assets/841797.adba466f78.js",
    "/assets/375946.c9359374cf.js",
    "/assets/29767.4eb257760a.js",
];

const HEAD_BEFORE_CSP: &str = r#"<!doctype html>
<html
  lang="en"
  class="electron-opaque"
  data-codex-window-type="electron"
  data-codex-os="darwin"
>
  <head>
    <meta charset="UTF-8" />
    <meta http-equiv="Content-Security-Policy" content=""#;
const HEAD_AFTER_CSP: &str = r#"">
    <style>
      @layer properties, theme, base, components, utilities;
    </style>
  <title>ChatGPT</title><meta name="viewport" content="width=device-width, initial-scale=1.0"><link href="/assets/c1686baad7bb.css" rel="stylesheet"></head>
  <body>
    
  "#;
const TAIL: &str = r#"</body>
</html>
"#;

/// Renders the exact 2,900-byte `pages/webview/graphics-prewarmer.html` document.
#[must_use]
pub fn render_raw() -> String {
    let scripts = render_module_scripts(&BOOTSTRAP_MODULES);
    format!("{HEAD_BEFORE_CSP}{CSP_ELECTRON_WEBVIEW}{HEAD_AFTER_CSP}{scripts}{TAIL}")
}

/// Exact raw bytes for `pages/webview/graphics-prewarmer.html` (2,900 bytes).
#[must_use]
pub fn render_raw_bytes() -> Vec<u8> {
    render_raw().into_bytes()
}
