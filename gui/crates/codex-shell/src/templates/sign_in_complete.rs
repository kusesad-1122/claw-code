//! Minimal sign-in completion page (`pages/embedded/embedded-266580266.html`).

/// Completion message displayed after OAuth login finishes.
pub const MESSAGE: &str = "Sign-in complete. You may close this window.";

/// Renders the exact 123-byte embedded completion document.
#[must_use]
pub fn render_raw() -> String {
    format!(
        "<!doctype html><html><body><p>{MESSAGE}</p><script>window.close()</script></body></html>"
    )
}

/// Exact UTF-8 source bytes (123 bytes).
#[must_use]
pub fn render_raw_bytes() -> Vec<u8> {
    render_raw().into_bytes()
}
