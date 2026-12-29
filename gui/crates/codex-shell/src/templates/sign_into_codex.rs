//! OAuth sign-in callback page (`pages/embedded/sign-into-codex.html`).
//!
//! Note: the extracted source file carries `<title>Sign into Codex</title>` and body
//! heading `Signed in to Codex`; both strings are preserved verbatim for 1:1 fidelity.

use serde::{Deserialize, Serialize};
use url::Url;

/// Allowed OAuth issuer platform origins for `/org-setup` redirection.
pub const ALLOWED_PLATFORM_ORIGINS: [&str; 2] = [
    "https://platform.openai.com",
    "https://platform.api.openai.org",
];

/// Default platform origin when `platform_url` query parameter is absent.
pub const DEFAULT_PLATFORM_ORIGIN: &str = "https://platform.openai.com";

/// Initial countdown duration in seconds before `/org-setup` redirect.
pub const REDIRECT_COUNTDOWN_SECONDS: u8 = 3;

/// Inline SVG favicon data URI.
pub const FAVICON_DATA_URI: &str = r#"data:image/svg+xml,%3Csvg xmlns="http://www.w3.org/2000/svg" width="32" height="32" fill="none" viewBox="0 0 32 32"%3E%3Cpath stroke="%23000" stroke-linecap="round" stroke-width="2.484" d="M22.356 19.797H17.17M9.662 12.29l1.979 3.576a.511.511 0 0 1-.005.504l-1.974 3.409M30.758 16c0 8.15-6.607 14.758-14.758 14.758-8.15 0-14.758-6.607-14.758-14.758C1.242 7.85 7.85 1.242 16 1.242c8.15 0 14.758 6.608 14.758 14.758Z"/%3E%3C/svg%3E"#;

const HEAD_BEFORE_FAVICON: &str = r#"<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <title>Sign into Codex</title>
    <link
      rel="icon"
      href='"#;
const HEAD_BETWEEN_FAVICON_AND_STYLE: &str = r#"'
      type="image/svg+xml"
    />
    "#;
pub const STYLESHEET_BLOCK: &str = r#"<style>
      .container {
        margin: auto;
        height: 100%;
        display: flex;
        align-items: center;
        justify-content: center;
        position: relative;
        background: white;

        font-family:
          system-ui,
          -apple-system,
          BlinkMacSystemFont,
          "Segoe UI",
          Roboto,
          Oxygen,
          Ubuntu,
          Cantarell,
          "Open Sans",
          "Helvetica Neue",
          sans-serif;
      }
      .inner-container {
        width: 400px;
        flex-direction: column;
        justify-content: flex-start;
        align-items: center;
        gap: 20px;
        display: inline-flex;
      }
      .content {
        align-self: stretch;
        flex-direction: column;
        justify-content: flex-start;
        align-items: center;
        gap: 20px;
        display: flex;
        margin-top: 15vh;
      }
      .svg-wrapper {
        position: relative;
      }
      .title {
        text-align: center;
        color: var(--text-primary, #0d0d0d);
        font-size: 32px;
        font-weight: 400;
        line-height: 40px;
        word-wrap: break-word;
      }
      .setup-box {
        width: 600px;
        padding: 16px 20px;
        background: var(--bg-primary, white);
        box-shadow: 0px 4px 16px rgba(0, 0, 0, 0.05);
        border-radius: 16px;
        outline: 1px var(--border-default, rgba(13, 13, 13, 0.1)) solid;
        outline-offset: -1px;
        justify-content: flex-start;
        align-items: center;
        gap: 16px;
        display: inline-flex;
      }
      .setup-content {
        flex: 1 1 0;
        justify-content: flex-start;
        align-items: center;
        gap: 24px;
        display: flex;
      }
      .setup-text {
        flex: 1 1 0;
        flex-direction: column;
        justify-content: flex-start;
        align-items: flex-start;
        gap: 4px;
        display: inline-flex;
      }
      .setup-title {
        align-self: stretch;
        color: var(--text-primary, #0d0d0d);
        font-size: 14px;
        font-weight: 510;
        line-height: 20px;
        word-wrap: break-word;
      }
      .setup-description {
        align-self: stretch;
        color: var(--text-secondary, #5d5d5d);
        font-size: 14px;
        font-weight: 400;
        line-height: 20px;
        word-wrap: break-word;
      }
      .redirect-box {
        justify-content: flex-start;
        align-items: center;
        gap: 8px;
        display: flex;
      }
      .close-button,
      .redirect-button {
        height: 28px;
        padding: 8px 16px;
        background: var(--interactive-bg-primary-default, #0d0d0d);
        border-radius: 999px;
        justify-content: center;
        align-items: center;
        gap: 4px;
        display: flex;
      }
      .close-button,
      .redirect-text {
        color: var(--interactive-label-primary-default, white);
        font-size: 14px;
        font-weight: 510;
        line-height: 20px;
        word-wrap: break-word;
        text-decoration: none;
      }
      .logo {
        display: flex;
        align-items: center;
        justify-content: center;
        width: 4rem;
        height: 4rem;
        border-radius: 16px;
        border: 0.5px solid rgba(0, 0, 0, 0.1);
        box-shadow: rgba(0, 0, 0, 0.1) 0px 4px 16px 0px;
        box-sizing: border-box;
        background-color: rgb(255, 255, 255);
      }
    </style>"#;
const BODY_BEFORE_SCRIPT: &str = r##"
  </head>
  <body>
    <div class="container">
      <div class="inner-container">
        <div class="content">
          <div class="logo">
            <svg
              xmlns="http://www.w3.org/2000/svg"
              width="32"
              height="32"
              fill="none"
              viewBox="0 0 32 32"
            >
              <path
                stroke="#000"
                stroke-linecap="round"
                stroke-width="2.484"
                d="M22.356 19.797H17.17M9.662 12.29l1.979 3.576a.511.511 0 0 1-.005.504l-1.974 3.409M30.758 16c0 8.15-6.607 14.758-14.758 14.758-8.15 0-14.758-6.607-14.758-14.758C1.242 7.85 7.85 1.242 16 1.242c8.15 0 14.758 6.608 14.758 14.758Z"
              ></path>
            </svg>
          </div>
          <div class="title">Signed in to Codex</div>
        </div>
        <div class="close-box" style="display: none">
          <div class="setup-description">You may now close this page</div>
        </div>
        <div class="setup-box" style="display: none">
          <div class="setup-content">
            <div class="setup-text">
              <div class="setup-title">
                Finish setting up your API organization
              </div>
              <div class="setup-description">
                Add a payment method to use your organization.
              </div>
            </div>
            <div class="redirect-box">
              <div
                data-hasendicon="false"
                data-hasstarticon="false"
                data-ishovered="false"
                data-isinactive="false"
                data-ispressed="false"
                data-size="large"
                data-type="primary"
                class="redirect-button"
              >
                <div class="redirect-text">Redirecting in 3s...</div>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
    "##;
pub const SCRIPT_BLOCK: &str = r#"<script>
      (function () {
        const params = new URLSearchParams(window.location.search);
        const needsSetup = params.get("needs_setup") === "true";
        const platformUrl =
          params.get("platform_url") || "https://platform.openai.com";
        const orgId = params.get("org_id");
        const projectId = params.get("project_id");
        const planType = params.get("plan_type");
        const idToken = params.get("id_token");
        // Show different message and optional redirect when setup is required
        if (needsSetup) {
          // The login server selects one of these platform origins from the OAuth issuer.
          if (
            platformUrl !== "https://platform.openai.com" &&
            platformUrl !== "https://platform.api.openai.org"
          ) {
            return;
          }
          const setupBox = document.querySelector(".setup-box");
          setupBox.style.display = "flex";
          const redirectUrlObj = new URL("/org-setup", platformUrl);
          redirectUrlObj.searchParams.set("p", planType);
          redirectUrlObj.searchParams.set("t", idToken);
          redirectUrlObj.searchParams.set("with_org", orgId);
          redirectUrlObj.searchParams.set("project_id", projectId);
          const redirectUrl = redirectUrlObj.toString();
          const message = document.querySelector(".redirect-text");
          let countdown = 3;
          function tick() {
            message.textContent = "Redirecting in " + countdown + "s…";
            if (countdown === 0) {
              window.location.replace(redirectUrl);
            } else {
              countdown -= 1;
              setTimeout(tick, 1000);
            }
          }
          tick();
        } else {
          const closeBox = document.querySelector(".close-box");
          closeBox.style.display = "flex";
        }
      })();
    </script>"#;
const TAIL: &str = r#"
  </body>
</html>"#;

/// Query parameters parsed by `sign-into-codex.html`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignInCallbackParams {
    pub needs_setup: bool,
    pub platform_url: Option<String>,
    pub org_id: Option<String>,
    pub project_id: Option<String>,
    pub plan_type: Option<String>,
    pub id_token: Option<String>,
}

/// Resolved client-side view state for `sign-into-codex.html`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SignInCallbackState {
    /// Shows `.close-box` ("You may now close this page").
    ReadyToClose,
    /// `needs_setup=true` with a disallowed `platform_url`; script exits early without showing either box.
    RejectedPlatformOrigin { platform_url: String },
    /// Shows `.setup-box` and counts down from `3` to `0` before replacing location with `redirect_url`.
    RedirectToOrgSetup {
        redirect_url: String,
        countdown_seconds: u8,
    },
}

impl SignInCallbackParams {
    /// Parses callback parameters from a URL query string (with or without leading `?`).
    #[must_use]
    pub fn from_query(query: &str) -> Self {
        let trimmed = query.strip_prefix('?').unwrap_or(query);
        let mut params = Self::default();
        for (key, value) in url::form_urlencoded::parse(trimmed.as_bytes()) {
            match key.as_ref() {
                "needs_setup" => params.needs_setup = value == "true",
                "platform_url" if !value.is_empty() => {
                    params.platform_url = Some(value.into_owned())
                }
                "org_id" => params.org_id = Some(value.into_owned()),
                "project_id" => params.project_id = Some(value.into_owned()),
                "plan_type" => params.plan_type = Some(value.into_owned()),
                "id_token" => params.id_token = Some(value.into_owned()),
                _ => {}
            }
        }
        params
    }

    /// Resolves the page's display and redirect state using the exact allowlist check.
    #[must_use]
    pub fn resolve_state(&self) -> SignInCallbackState {
        if !self.needs_setup {
            return SignInCallbackState::ReadyToClose;
        }
        let platform_url = self
            .platform_url
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_PLATFORM_ORIGIN);
        if !ALLOWED_PLATFORM_ORIGINS.contains(&platform_url) {
            return SignInCallbackState::RejectedPlatformOrigin {
                platform_url: platform_url.to_owned(),
            };
        }
        let mut url = match Url::parse(&format!("{platform_url}/org-setup")) {
            Ok(url) => url,
            Err(_) => {
                return SignInCallbackState::RejectedPlatformOrigin {
                    platform_url: platform_url.to_owned(),
                };
            }
        };
        {
            let mut pairs = url.query_pairs_mut();
            pairs.append_pair("p", self.plan_type.as_deref().unwrap_or("null"));
            pairs.append_pair("t", self.id_token.as_deref().unwrap_or("null"));
            pairs.append_pair("with_org", self.org_id.as_deref().unwrap_or("null"));
            pairs.append_pair("project_id", self.project_id.as_deref().unwrap_or("null"));
        }
        SignInCallbackState::RedirectToOrgSetup {
            redirect_url: url.to_string(),
            countdown_seconds: REDIRECT_COUNTDOWN_SECONDS,
        }
    }
}

/// Formats the exact countdown message (note UTF-8 ellipsis `\u{2026}`).
#[must_use]
pub fn format_countdown_message(seconds: u8) -> String {
    format!("Redirecting in {seconds}s\u{2026}")
}

/// Renders the exact 7,910-byte `sign-into-codex.html` template.
#[must_use]
pub fn render_raw() -> String {
    format!(
        "{HEAD_BEFORE_FAVICON}{FAVICON_DATA_URI}{HEAD_BETWEEN_FAVICON_AND_STYLE}{STYLESHEET_BLOCK}{BODY_BEFORE_SCRIPT}{SCRIPT_BLOCK}{TAIL}"
    )
}

/// Exact raw bytes for `sign-into-codex.html` (7,910 bytes).
#[must_use]
pub fn render_raw_bytes() -> Vec<u8> {
    render_raw().into_bytes()
}
