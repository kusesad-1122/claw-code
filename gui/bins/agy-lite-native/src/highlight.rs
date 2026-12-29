//! Zero-dependency pure-Rust syntax highlighter producing `egui::text::LayoutJob`
//! matching Antigravity Desktop's dark/light editor palette.

use egui::text::LayoutJob;
use egui::{Color32, FontFamily, FontId, TextFormat};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyntaxLang {
    Rust,
    Python,
    JsTs,
    Json,
    Toml,
    Markdown,
    Shell,
    CLike,
    Plain,
}

#[must_use]
pub fn detect_lang(path: &str) -> SyntaxLang {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "rs" => SyntaxLang::Rust,
        "py" | "pyi" => SyntaxLang::Python,
        "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" => SyntaxLang::JsTs,
        "json" | "jsonc" => SyntaxLang::Json,
        "toml" | "yaml" | "yml" => SyntaxLang::Toml,
        "md" | "markdown" => SyntaxLang::Markdown,
        "sh" | "zsh" | "bash" => SyntaxLang::Shell,
        "c" | "h" | "cc" | "cpp" | "hpp" | "go" | "swift" | "java" | "kt" => SyntaxLang::CLike,
        _ => SyntaxLang::Plain,
    }
}

struct SyntaxPalette {
    plain: Color32,
    keyword: Color32,
    string: Color32,
    comment: Color32,
    number: Color32,
    type_name: Color32,
    attr: Color32,
}

impl SyntaxPalette {
    fn for_mode(dark: bool) -> Self {
        if dark {
            Self {
                plain: Color32::from_rgb(0xE4, 0xE4, 0xE7),
                keyword: Color32::from_rgb(0xC6, 0x78, 0xDD),
                string: Color32::from_rgb(0x98, 0xC3, 0x79),
                comment: Color32::from_rgb(0x6E, 0x76, 0x81),
                number: Color32::from_rgb(0xD1, 0x9A, 0x66),
                type_name: Color32::from_rgb(0xE5, 0xC0, 0x7B),
                attr: Color32::from_rgb(0x61, 0xAF, 0xEF),
            }
        } else {
            Self {
                plain: Color32::from_rgb(0x1F, 0x23, 0x28),
                keyword: Color32::from_rgb(0x82, 0x50, 0xDF),
                string: Color32::from_rgb(0x11, 0x63, 0x29),
                comment: Color32::from_rgb(0x6E, 0x77, 0x81),
                number: Color32::from_rgb(0x95, 0x38, 0x00),
                type_name: Color32::from_rgb(0x05, 0x50, 0xAE),
                attr: Color32::from_rgb(0x09, 0x69, 0xDA),
            }
        }
    }
}

fn is_keyword(lang: SyntaxLang, word: &str) -> bool {
    match lang {
        SyntaxLang::Rust => matches!(
            word,
            "fn" | "let"
                | "mut"
                | "const"
                | "static"
                | "pub"
                | "crate"
                | "super"
                | "self"
                | "Self"
                | "mod"
                | "use"
                | "struct"
                | "enum"
                | "impl"
                | "trait"
                | "for"
                | "in"
                | "while"
                | "loop"
                | "if"
                | "else"
                | "match"
                | "return"
                | "break"
                | "continue"
                | "async"
                | "await"
                | "move"
                | "where"
                | "type"
                | "as"
                | "ref"
                | "unsafe"
                | "extern"
                | "dyn"
                | "true"
                | "false"
        ),
        SyntaxLang::Python => matches!(
            word,
            "def"
                | "class"
                | "import"
                | "from"
                | "as"
                | "return"
                | "if"
                | "elif"
                | "else"
                | "for"
                | "while"
                | "break"
                | "continue"
                | "pass"
                | "with"
                | "try"
                | "except"
                | "finally"
                | "raise"
                | "yield"
                | "lambda"
                | "and"
                | "or"
                | "not"
                | "in"
                | "is"
                | "True"
                | "False"
                | "None"
                | "async"
                | "await"
        ),
        SyntaxLang::JsTs => matches!(
            word,
            "function"
                | "const"
                | "let"
                | "var"
                | "return"
                | "if"
                | "else"
                | "for"
                | "while"
                | "switch"
                | "case"
                | "break"
                | "continue"
                | "try"
                | "catch"
                | "finally"
                | "throw"
                | "import"
                | "export"
                | "default"
                | "from"
                | "class"
                | "extends"
                | "new"
                | "this"
                | "async"
                | "await"
                | "typeof"
                | "instanceof"
                | "true"
                | "false"
                | "null"
                | "undefined"
                | "interface"
                | "type"
        ),
        SyntaxLang::Json => matches!(word, "true" | "false" | "null"),
        SyntaxLang::Toml => matches!(word, "true" | "false"),
        SyntaxLang::Shell => matches!(
            word,
            "if" | "then"
                | "else"
                | "elif"
                | "fi"
                | "for"
                | "do"
                | "done"
                | "while"
                | "case"
                | "esac"
                | "in"
                | "function"
                | "return"
                | "exit"
                | "export"
                | "local"
                | "set"
        ),
        SyntaxLang::CLike => matches!(
            word,
            "if" | "else"
                | "for"
                | "while"
                | "do"
                | "switch"
                | "case"
                | "break"
                | "continue"
                | "return"
                | "struct"
                | "enum"
                | "class"
                | "fn"
                | "func"
                | "var"
                | "let"
                | "const"
                | "static"
                | "extern"
                | "typedef"
                | "sizeof"
                | "true"
                | "false"
                | "nil"
                | "null"
                | "void"
                | "int"
                | "char"
                | "float"
                | "double"
                | "bool"
                | "unsigned"
        ),
        SyntaxLang::Markdown | SyntaxLang::Plain => false,
    }
}

fn push_seg(job: &mut LayoutJob, text: &str, size: f32, color: Color32, italic: bool) {
    if text.is_empty() {
        return;
    }
    let fmt = TextFormat {
        font_id: FontId::new(size, FontFamily::Monospace),
        color,
        italics: italic,
        ..Default::default()
    };
    job.append(text, 0.0, fmt);
}

#[must_use]
pub fn highlight_line(line: &str, lang: SyntaxLang, size: f32, dark: bool) -> LayoutJob {
    let sp = SyntaxPalette::for_mode(dark);
    let mut job = LayoutJob::default();
    if line.is_empty() {
        push_seg(&mut job, " ", size, sp.plain, false);
        return job;
    }
    if lang == SyntaxLang::Plain {
        push_seg(&mut job, line, size, sp.plain, false);
        return job;
    }
    if lang == SyntaxLang::Markdown {
        let trim = line.trim_start();
        if trim.starts_with('#') {
            push_seg(&mut job, line, size, sp.attr, false);
        } else if trim.starts_with('>') {
            push_seg(&mut job, line, size, sp.comment, true);
        } else if trim.starts_with("```") {
            push_seg(&mut job, line, size, sp.keyword, false);
        } else if trim.starts_with("- ") || trim.starts_with("* ") {
            let lead = line.len() - trim.len();
            let (indent, rest) = line.split_at(lead);
            if !indent.is_empty() {
                push_seg(&mut job, indent, size, sp.plain, false);
            }
            let (marker, body) = rest.split_at(2);
            push_seg(&mut job, marker, size, sp.keyword, false);
            push_seg(&mut job, body, size, sp.plain, false);
        } else {
            push_seg(&mut job, line, size, sp.plain, false);
        }
        return job;
    }

    let trimmed = line.trim_start();
    if (matches!(lang, SyntaxLang::Rust)
        && (trimmed.starts_with("#[") || trimmed.starts_with("#![")))
        || (matches!(lang, SyntaxLang::Python) && trimmed.starts_with('@'))
    {
        push_seg(&mut job, line, size, sp.attr, false);
        return job;
    }
    if matches!(lang, SyntaxLang::Toml) && trimmed.starts_with('[') && trimmed.ends_with(']') {
        push_seg(&mut job, line, size, sp.attr, false);
        return job;
    }

    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        // Line comments
        if matches!(
            lang,
            SyntaxLang::Rust | SyntaxLang::JsTs | SyntaxLang::CLike | SyntaxLang::Json
        ) && b == b'/'
            && i + 1 < bytes.len()
            && bytes[i + 1] == b'/'
        {
            push_seg(&mut job, &line[i..], size, sp.comment, true);
            break;
        }
        if matches!(
            lang,
            SyntaxLang::Python | SyntaxLang::Shell | SyntaxLang::Toml
        ) && b == b'#'
        {
            push_seg(&mut job, &line[i..], size, sp.comment, true);
            break;
        }
        // String / char literals
        if b == b'"' || b == b'\'' {
            let quote = b;
            let start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            // Guard UTF-8 slice boundaries by scanning forward if needed
            let end = line.ceil_char_boundary(i);
            push_seg(&mut job, &line[start..end], size, sp.string, false);
            i = end;
            continue;
        }
        // Numbers
        if b.is_ascii_digit() {
            let start = i;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'_')
            {
                i += 1;
            }
            push_seg(&mut job, &line[start..i], size, sp.number, false);
            continue;
        }
        // Identifiers / keywords / types / macros
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &line[start..i];
            if is_keyword(lang, word) {
                push_seg(&mut job, word, size, sp.keyword, false);
            } else if i < bytes.len() && bytes[i] == b'!' && lang == SyntaxLang::Rust {
                push_seg(&mut job, &line[start..=i], size, sp.attr, false);
                i += 1;
            } else if word.as_bytes().first().is_some_and(u8::is_ascii_uppercase) {
                push_seg(&mut job, word, size, sp.type_name, false);
            } else {
                push_seg(&mut job, word, size, sp.plain, false);
            }
            continue;
        }
        // Multi-byte UTF-8 or punctuation
        let step = line[i..].chars().next().map_or(1, char::len_utf8);
        push_seg(&mut job, &line[i..i + step], size, sp.plain, false);
        i += step;
    }
    job
}
