//! Orbit character iframe pages (`frame.html`, `nux-avatar.html`) and companion stylesheets.

use crate::templates::csp::CSP_ORBIT_FRAME;

/// Exact CSS stylesheet for `frame.html` (410 bytes).
pub const FRAME_CSS: &str = r#"html,
body,
canvas {
  width: 100%;
  height: 100%;
  margin: 0;
  overflow: hidden;
  user-select: none;
}
canvas {
  display: block;
  opacity: 0;
  transform-origin: top left;
  touch-action: none;
  cursor: grab;
}
canvas.ready {
  opacity: 1;
}
canvas:active {
  cursor: grabbing;
}

canvas[hidden] {
  display: none;
}

canvas.resize-preview {
  position: absolute;
  inset: 0;
  pointer-events: none;
}
"#;

/// Exact CSS stylesheet for `nux-avatar.html` (309 bytes).
pub const NUX_AVATAR_CSS: &str = r#"html,
body {
  width: 100%;
  height: 100%;
  margin: 0;
  overflow: hidden;
  background: transparent;
  color-scheme: light dark;
}
canvas {
  position: absolute;
  inset: 0;
  display: block;
  width: 100%;
  height: 100%;
  transform-origin: top left;
  opacity: 0;
}
canvas[data-ready] {
  opacity: 1;
}
"#;

/// Renders the exact 593-byte `orbit-character-.../frame.html` template.
#[must_use]
pub fn render_frame_html() -> String {
    format!(
        r#"<!doctype html>
<html>
  <head>
    <meta charset="utf-8" />
    <meta
      http-equiv="Content-Security-Policy"
      content="{CSP_ORBIT_FRAME}"
    />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <link rel="license" href="THIRD_PARTY_NOTICES.txt" />
    <link rel="stylesheet" href="frame.css" />
    <script type="module" src="frame.mjs"></script>
  </head>
  <body>
    <canvas id="character" aria-hidden="true"></canvas>
  </body>
</html>
"#
    )
}

/// Exact raw bytes for `frame.html` (593 bytes).
#[must_use]
pub fn render_frame_html_bytes() -> Vec<u8> {
    render_frame_html().into_bytes()
}

/// Renders the exact 1,046-byte `orbit-character-.../nux-avatar.html` template.
#[must_use]
pub fn render_nux_avatar_html() -> String {
    format!(
        r#"<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <meta name="color-scheme" content="light dark" />
    <title>Alfred Dot animation</title>
    <meta
      http-equiv="Content-Security-Policy"
      content="{CSP_ORBIT_FRAME}"
    />
    <link rel="stylesheet" href="./nux-avatar.css" />
    <script type="module" src="./nux-avatar.mjs"></script>
    <link rel="modulepreload" href="./runtime.mjs" />
    <link rel="modulepreload" href="./nux-playlist.mjs" />
    <link rel="modulepreload" href="./avatar-framing.mjs" />
    <link rel="modulepreload" href="../runtime/orbit-enums.mjs" />
    <link
      rel="preload"
      as="fetch"
      href="../runtime/orbit-characters.data"
      crossorigin="anonymous"
    />
  </head>
  <body>
    <canvas id="alfred" width="256" height="256" aria-hidden="true"></canvas>
  </body>
</html>
"#
    )
}

/// Exact raw bytes for `nux-avatar.html` (1,046 bytes).
#[must_use]
pub fn render_nux_avatar_html_bytes() -> Vec<u8> {
    render_nux_avatar_html().into_bytes()
}
