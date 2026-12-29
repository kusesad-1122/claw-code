//! Static asset classifier, CSS bundle inspector (`c1686baad7bb.css`), and rspack
//! chunk-table parser (`348410.4edb6f9e22.js`).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

/// High-level origin classification for each static asset in `codex-frontend-shell/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AssetCategory {
    CodexShellEntry,
    CodexGraphicsPrewarmer,
    CodexSharedDomain,
    CodexRuntimeInit,
    StylesheetBundle,
    OrbitCharacterScript,
    OrbitCharacterStyle,
    OrbitCharacterData,
    ThirdPartyNotices,
    ReactRuntime,
    ZodValidation,
    VendorUtility,
}

/// Summary extracted from `c1686baad7bb.css` (Tailwind v4 layers, keyframes, tokens, CSS modules).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CssBundleSummary {
    pub bytes: usize,
    pub layers: Vec<String>,
    pub keyframes: Vec<String>,
    pub custom_property_count: usize,
    pub css_module_classes: Vec<String>,
}

/// Classifies a relative asset output path (`assets/webview/...`) by content role.
#[must_use]
pub fn classify_asset(relative_path: &str) -> AssetCategory {
    if relative_path.ends_with("348410.4edb6f9e22.js")
        || relative_path.ends_with("357055.81e18e2f01.js")
    {
        AssetCategory::CodexShellEntry
    } else if relative_path.ends_with("29767.4eb257760a.js") {
        AssetCategory::CodexGraphicsPrewarmer
    } else if relative_path.ends_with("446058.9c86ee8e7d.js") {
        AssetCategory::CodexSharedDomain
    } else if relative_path.ends_with("883398.ea23aa2318.js") {
        AssetCategory::CodexRuntimeInit
    } else if relative_path.ends_with("c1686baad7bb.css") {
        AssetCategory::StylesheetBundle
    } else if relative_path.ends_with("orbit-characters.data") {
        AssetCategory::OrbitCharacterData
    } else if relative_path.ends_with("THIRD_PARTY_NOTICES.txt") {
        AssetCategory::ThirdPartyNotices
    } else if relative_path.contains("orbit-character-") && relative_path.ends_with(".css") {
        AssetCategory::OrbitCharacterStyle
    } else if relative_path.contains("orbit-character-") && relative_path.ends_with(".mjs") {
        AssetCategory::OrbitCharacterScript
    } else if matches!(
        relative_path.rsplit('/').next(),
        Some(
            "542424.688a397e46.js"
                | "836878.07ecf5d7c8.js"
                | "841797.adba466f78.js"
                | "311944.49a4b2a07b.js"
                | "375946.c9359374cf.js"
        )
    ) {
        AssetCategory::ReactRuntime
    } else if matches!(
        relative_path.rsplit('/').next(),
        Some(
            "158624.0c6b1a38da.js"
                | "639359.03a6164522.js"
                | "662761.e099227582.js"
                | "717566.ddae900901.js"
                | "724965.2cb39a5541.js"
                | "947346.6e0f8b39b5.js"
                | "958602.f88d2249a1.js"
                | "977807.34de891029.js"
        )
    ) {
        AssetCategory::ZodValidation
    } else {
        AssetCategory::VendorUtility
    }
}

/// Parses Tailwind `@layer` declarations, `@keyframes`, CSS custom properties, and hashed
/// CSS-module class names from a CSS bundle.
#[must_use]
pub fn inspect_css_bundle(css: &str) -> CssBundleSummary {
    let mut layers = BTreeSet::new();
    let mut keyframes = BTreeSet::new();
    let mut vars = BTreeSet::new();
    let mut module_classes = BTreeSet::new();

    // Scan @layer and @keyframes.
    for (needle, target, is_layer) in [
        ("@layer ", &mut layers, true),
        ("@keyframes ", &mut keyframes, false),
    ] {
        let mut rest = css;
        while let Some(idx) = rest.find(needle) {
            let after = &rest[idx + needle.len()..];
            let end = after.find(['{', ';']).unwrap_or(after.len());
            let head = after[..end].trim();
            if is_layer {
                for part in head.split(',') {
                    let name = part.trim();
                    if !name.is_empty()
                        && name
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                    {
                        target.insert(name.to_owned());
                    }
                }
            } else if !head.is_empty()
                && head
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            {
                target.insert(head.to_owned());
            }
            rest = &after[end..];
        }
    }

    // Scan `--custom-property` names.
    let bytes = css.as_bytes();
    let mut i = 0usize;
    while i + 2 < bytes.len() {
        if bytes[i] == b'-' && bytes[i + 1] == b'-' && bytes[i + 2].is_ascii_alphabetic() {
            let start = i;
            i += 2;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'_')
            {
                i += 1;
            }
            if let Ok(name) = std::str::from_utf8(&bytes[start..i]) {
                vars.insert(name.to_owned());
            }
            continue;
        }
        if bytes[i] == b'.' && i + 8 < bytes.len() && bytes[i + 1].is_ascii_uppercase() {
            let start = i + 1;
            let mut j = start;
            while j < bytes.len()
                && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'-' || bytes[j] == b'_')
            {
                j += 1;
            }
            if let Ok(class_name) = std::str::from_utf8(&bytes[start..j])
                && let Some((prefix, hash)) = class_name.rsplit_once('-')
                && !prefix.is_empty()
                && hash.len() == 6
                && hash.bytes().all(|b| b.is_ascii_alphanumeric())
            {
                module_classes.insert(class_name.to_owned());
            }
            i = j;
            continue;
        }
        i += 1;
    }

    CssBundleSummary {
        bytes: css.len(),
        layers: layers.into_iter().collect(),
        keyframes: keyframes.into_iter().collect(),
        custom_property_count: vars.len(),
        css_module_classes: module_classes.into_iter().collect(),
    }
}

/// Counts of lazy JS and CSS chunk mappings in `348410.4edb6f9e22.js`'s rspack runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RspackChunkCounts {
    pub js_chunks: usize,
    pub css_chunks: usize,
    pub total: usize,
}

/// Counts async chunk-id -> hex-hash mappings inside `348410.4edb6f9e22.js`'s rspack runtime.
///
/// JS async chunk hashes are 10 lowercase hex chars; CSS async chunk hashes are 12.
#[must_use]
pub fn count_rspack_async_chunks(entry_js: &str) -> RspackChunkCounts {
    let bytes = entry_js.as_bytes();
    let mut js_chunks = 0usize;
    let mut css_chunks = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        let prev_is_word = i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
        if bytes[i].is_ascii_digit() && !prev_is_word {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            let digit_len = i - start;
            if (1..=7).contains(&digit_len)
                && bytes.get(i) == Some(&b':')
                && bytes.get(i + 1) == Some(&b'"')
            {
                let hstart = i + 2;
                let mut hend = hstart;
                while hend < bytes.len() && bytes[hend].is_ascii_hexdigit() {
                    hend += 1;
                }
                let hlen = hend - hstart;
                if bytes.get(hend) == Some(&b'"') {
                    if hlen == 10 {
                        js_chunks += 1;
                        i = hend + 1;
                        continue;
                    } else if hlen == 12 {
                        css_chunks += 1;
                        i = hend + 1;
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
    RspackChunkCounts {
        js_chunks,
        css_chunks,
        total: js_chunks + css_chunks,
    }
}

/// Maps file extension to exact HTTP `Content-Type` header.
#[must_use]
pub fn content_type_for_path(path: &str) -> &'static str {
    if path.ends_with(".html") {
        "text/html; charset=utf-8"
    } else if path.ends_with(".js") || path.ends_with(".mjs") {
        "text/javascript; charset=utf-8"
    } else if path.ends_with(".css") {
        "text/css; charset=utf-8"
    } else if path.ends_with(".json") {
        "application/json; charset=utf-8"
    } else if path.ends_with(".txt") {
        "text/plain; charset=utf-8"
    } else if path.ends_with(".wasm") {
        "application/wasm"
    } else if path.ends_with(".svg") {
        "image/svg+xml"
    } else if path.ends_with(".png") {
        "image/png"
    } else {
        "application/octet-stream"
    }
}
