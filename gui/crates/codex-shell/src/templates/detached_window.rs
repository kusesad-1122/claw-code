//! Detached window shell (`pages/webview/detached-window.html`).

use crate::templates::csp::{CSP_ELECTRON_WEBVIEW, render_module_scripts};

/// Ordered list of all 10 ES module bootstrap chunks loaded by `detached-window.html`.
pub const BOOTSTRAP_MODULES: [&str; 10] = [
    "/assets/883398.ea23aa2318.js",
    "/assets/203305.48655869ec.js",
    "/assets/717566.ddae900901.js",
    "/assets/340765.f03a2a2256.js",
    "/assets/958602.f88d2249a1.js",
    "/assets/947346.6e0f8b39b5.js",
    "/assets/311944.49a4b2a07b.js",
    "/assets/662761.e099227582.js",
    "/assets/158624.0c6b1a38da.js",
    "/assets/357055.81e18e2f01.js",
];

const HEAD_BEFORE_CSP: &str = r#"<!doctype html>
<html lang="en" data-build="<!-- PROD_BUILD_TAG_HERE -->">
  <head>
    <meta name="referrer" content="origin" />
    <!-- PROD_BASE_TAG_HERE -->
    <meta http-equiv="Content-Security-Policy" content=""#;
const HEAD_BETWEEN_CSP_AND_STYLE: &str = r#"">
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>ChatGPT</title>
    "#;
pub const STYLESHEET_BLOCK: &str = r#"<style>
      /* Dependency CSS can load before app.css, so establish Tailwind's layer order here. */
      @layer properties, theme, base, components, utilities;

      html,
      body {
        margin: 0;
        width: 100%;
        height: 100%;
        background: transparent;
      }

      body {
        outline: none;
      }

      #root {
        width: 100%;
        height: 100%;
      }
    </style>"#;
const BODY_BEFORE_SCRIPTS: &str = r#"
  </head>
  <body tabindex="0">
    <div id="root"></div>
    
  "#;
const TAIL: &str = r#"</body>
</html>
"#;

/// Renders the exact 3,591-byte `pages/webview/detached-window.html` document.
#[must_use]
pub fn render_raw() -> String {
    let scripts = render_module_scripts(&BOOTSTRAP_MODULES);
    format!(
        "{HEAD_BEFORE_CSP}{CSP_ELECTRON_WEBVIEW}{HEAD_BETWEEN_CSP_AND_STYLE}{STYLESHEET_BLOCK}{BODY_BEFORE_SCRIPTS}{scripts}{TAIL}"
    )
}

/// Exact raw bytes for `pages/webview/detached-window.html` (3,591 bytes).
#[must_use]
pub fn render_raw_bytes() -> Vec<u8> {
    render_raw().into_bytes()
}
