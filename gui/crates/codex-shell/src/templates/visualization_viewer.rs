//! Visualization viewer templates (`embedded-269207170.html` and `embedded-269207744.html`).
//!
//! Both templates extracted from `CodexCLI.app/Contents/MacOS/codex` are Rust
//! `core::fmt` encoded format strings containing non-UTF-8 opcode bytes:
//! - `0xC0 <len>`: sequential placeholder followed by a literal slice of `<len>` bytes
//! - `0xC8 <arg_u16_le> <len>`: positional argument `<arg>` followed by a literal slice of `<len>` bytes

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::templates::csp::escape_html;

/// Shared document head prefix (222 bytes) for both embedded visualization templates.
pub const SHARED_HEAD_PREFIX: &str = concat!(
    r#"<!doctype html><html lang="en"><head><meta charset="utf-8">"#,
    r#"<meta name="viewport" content="width=device-width,initial-scale=1">"#,
    r#"<meta name="referrer" content="no-referrer">"#,
    r#"<meta http-equiv="Content-Security-Policy" content=""#,
);

/// Default visualization viewer CSP for locally rendered CLI visualizations.
pub const DEFAULT_VIEWER_CSP: &str = "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src data: blob:; font-src data:;";

/// Errors encountered while decoding a Rust `core::fmt` encoded template.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum FmtTemplateError {
    #[error("truncated opcode at offset {offset}")]
    TruncatedOpcode { offset: usize },
    #[error("truncated literal segment of length {expected} at offset {offset}")]
    TruncatedLiteral { offset: usize, expected: usize },
    #[error("unsupported format opcode 0x{opcode:02x} at offset {offset}")]
    UnsupportedOpcode { offset: usize, opcode: u8 },
}

/// One decoded piece of a `core::fmt` binary template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FmtPiece {
    /// Literal UTF-8 bytes copied directly into the output.
    Literal(Vec<u8>),
    /// Sequential placeholder (`{}`).
    NextArg,
    /// Positional placeholder (`{index}`).
    PositionalArg(u16),
}

/// Decodes a byte slice containing Rust `core::fmt` sequential (`0xC0`) and
/// positional (`0xC8`) literal-length opcodes.
///
/// # Errors
/// Returns [`FmtTemplateError`] if an opcode or its following literal slice is truncated
/// or uses an unrecognized opcode byte >= `0xC0`.
pub fn decode_core_fmt_template(bytes: &[u8]) -> Result<Vec<FmtPiece>, FmtTemplateError> {
    let mut pieces = Vec::new();
    let mut literal_start = 0usize;
    let mut i = 0usize;

    while i < bytes.len() {
        let byte = bytes[i];
        if byte < 0xC0 {
            i += 1;
            continue;
        }
        if i > literal_start {
            pieces.push(FmtPiece::Literal(bytes[literal_start..i].to_vec()));
        }
        match byte {
            0xC0 => {
                let len = *bytes
                    .get(i + 1)
                    .ok_or(FmtTemplateError::TruncatedOpcode { offset: i })?
                    as usize;
                pieces.push(FmtPiece::NextArg);
                let start = i + 2;
                let end = start + len;
                if end > bytes.len() {
                    return Err(FmtTemplateError::TruncatedLiteral {
                        offset: start,
                        expected: len,
                    });
                }
                pieces.push(FmtPiece::Literal(bytes[start..end].to_vec()));
                i = end;
                literal_start = end;
            }
            0xC8 => {
                let lo = *bytes
                    .get(i + 1)
                    .ok_or(FmtTemplateError::TruncatedOpcode { offset: i })?;
                let hi = *bytes
                    .get(i + 2)
                    .ok_or(FmtTemplateError::TruncatedOpcode { offset: i })?;
                let len = *bytes
                    .get(i + 3)
                    .ok_or(FmtTemplateError::TruncatedOpcode { offset: i })?
                    as usize;
                pieces.push(FmtPiece::PositionalArg(u16::from_le_bytes([lo, hi])));
                let start = i + 4;
                let end = start + len;
                if end > bytes.len() {
                    return Err(FmtTemplateError::TruncatedLiteral {
                        offset: start,
                        expected: len,
                    });
                }
                pieces.push(FmtPiece::Literal(bytes[start..end].to_vec()));
                i = end;
                literal_start = end;
            }
            opcode => {
                return Err(FmtTemplateError::UnsupportedOpcode { offset: i, opcode });
            }
        }
    }
    if literal_start < bytes.len() {
        pieces.push(FmtPiece::Literal(bytes[literal_start..].to_vec()));
    }
    Ok(pieces)
}

/// Encodes [`FmtPiece`] items back into the exact binary `core::fmt` template format.
///
/// # Errors
/// Returns [`FmtTemplateError::TruncatedLiteral`] if a literal following a placeholder exceeds
/// 255 bytes (which cannot fit in the single-byte length field).
pub fn encode_core_fmt_template(pieces: &[FmtPiece]) -> Result<Vec<u8>, FmtTemplateError> {
    let mut out = Vec::new();
    let mut iter = pieces.iter().peekable();
    while let Some(piece) = iter.next() {
        match piece {
            FmtPiece::Literal(bytes) => out.extend_from_slice(bytes),
            FmtPiece::NextArg => {
                let lit = match iter.next() {
                    Some(FmtPiece::Literal(bytes)) => bytes.as_slice(),
                    Some(_) | None => &[],
                };
                let len =
                    u8::try_from(lit.len()).map_err(|_| FmtTemplateError::TruncatedLiteral {
                        offset: out.len(),
                        expected: lit.len(),
                    })?;
                out.push(0xC0);
                out.push(len);
                out.extend_from_slice(lit);
            }
            FmtPiece::PositionalArg(index) => {
                let lit = match iter.next() {
                    Some(FmtPiece::Literal(bytes)) => bytes.as_slice(),
                    Some(_) | None => &[],
                };
                let len =
                    u8::try_from(lit.len()).map_err(|_| FmtTemplateError::TruncatedLiteral {
                        offset: out.len(),
                        expected: lit.len(),
                    })?;
                let [lo, hi] = index.to_le_bytes();
                out.push(0xC8);
                out.push(lo);
                out.push(hi);
                out.push(len);
                out.extend_from_slice(lit);
            }
        }
    }
    Ok(out)
}

/// Reconstructs the exact 310-byte raw `core::fmt` template for `embedded-269207170.html`.
#[must_use]
pub fn render_inline_raw_bytes() -> Vec<u8> {
    let pieces = [
        FmtPiece::Literal(SHARED_HEAD_PREFIX.as_bytes().to_vec()),
        FmtPiece::NextArg,
        FmtPiece::Literal(br#""><title>"#.to_vec()),
        FmtPiece::NextArg,
        FmtPiece::Literal(b"</title><style>".to_vec()),
        FmtPiece::NextArg,
        FmtPiece::Literal(b"\nhtml>body{padding:0}</style></head><body>".to_vec()),
        FmtPiece::NextArg,
        FmtPiece::Literal(b"</body></html>".to_vec()),
    ];
    encode_core_fmt_template(&pieces).unwrap_or_default()
}

/// Reconstructs the exact 384-byte raw `core::fmt` template for `embedded-269207744.html`.
#[must_use]
pub fn render_iframe_raw_bytes() -> Vec<u8> {
    let pieces = [
        FmtPiece::Literal(SHARED_HEAD_PREFIX.as_bytes().to_vec()),
        FmtPiece::NextArg,
        FmtPiece::Literal(br#""><title>"#.to_vec()),
        FmtPiece::NextArg,
        FmtPiece::Literal(b"</title><style>".to_vec()),
        FmtPiece::NextArg,
        FmtPiece::Literal(
            br#"</style></head><body><iframe sandbox="allow-scripts" referrerpolicy="no-referrer" title=""#
                .to_vec(),
        ),
        FmtPiece::PositionalArg(1),
        FmtPiece::Literal(br#"" srcdoc=""#.to_vec()),
        FmtPiece::PositionalArg(3),
        FmtPiece::Literal(br#""></iframe></body></html>"#.to_vec()),
    ];
    encode_core_fmt_template(&pieces).unwrap_or_default()
}

/// Renders the inline visualization viewer (`embedded-269207170.html`) with live parameters.
///
/// `csp` and `title` are HTML-escaped; `style` and `body` are inserted verbatim for trusted
/// local visualization payloads.
#[must_use]
pub fn render_inline_viewer(csp: &str, title: &str, style: &str, body: &str) -> String {
    let escaped_csp = escape_html(csp);
    let escaped_title = escape_html(title);
    format!(
        "{SHARED_HEAD_PREFIX}{escaped_csp}\"><title>{escaped_title}</title><style>{style}\nhtml>body{{padding:0}}</style></head><body>{body}</body></html>"
    )
}

/// Renders the sandboxed iframe visualization viewer (`embedded-269207744.html`) with live
/// parameters, reusing `title` for both `<title>` and `<iframe title="...">` exactly like
/// the original positional `0xC8 0x01 0x00` placeholder.
#[must_use]
pub fn render_sandboxed_iframe_viewer(
    csp: &str,
    title: &str,
    style: &str,
    iframe_srcdoc: &str,
) -> String {
    let escaped_csp = escape_html(csp);
    let escaped_title = escape_html(title);
    let escaped_srcdoc = escape_html(iframe_srcdoc);
    format!(
        "{SHARED_HEAD_PREFIX}{escaped_csp}\"><title>{escaped_title}</title><style>{style}</style></head><body><iframe sandbox=\"allow-scripts\" referrerpolicy=\"no-referrer\" title=\"{escaped_title}\" srcdoc=\"{escaped_srcdoc}\"></iframe></body></html>"
    )
}
