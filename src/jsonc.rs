//! Yorum satırlarını (// ve /* */), UTF-8 BOM'u ve trailing comma hatalarını tolere eden JSON ayrıştırıcı.

use serde_json::Value;
use std::fs;
use std::path::Path;

pub fn strip_json_comments(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let mut in_string = false;
    let mut escape = false;

    while i < chars.len() {
        let ch = chars[i];
        if in_string {
            out.push(ch);
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }

        if ch == '"' {
            in_string = true;
            out.push(ch);
            i += 1;
            continue;
        }

        if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            i += 2;
            while i < chars.len() && chars[i] != '\n' && chars[i] != '\r' {
                i += 1;
            }
            continue;
        }

        if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                if chars[i] == '\n' {
                    out.push('\n');
                }
                i += 1;
            }
            i = (i + 2).min(chars.len());
            continue;
        }

        out.push(ch);
        i += 1;
    }

    out
}

pub fn remove_trailing_commas(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let mut in_string = false;
    let mut escape = false;

    while i < chars.len() {
        let ch = chars[i];
        if in_string {
            out.push(ch);
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }

        if ch == '"' {
            in_string = true;
            out.push(ch);
            i += 1;
            continue;
        }

        if ch == ',' {
            let mut j = i + 1;
            while j < chars.len() && matches!(chars[j], ' ' | '\t' | '\r' | '\n') {
                j += 1;
            }
            if j < chars.len() && matches!(chars[j], '}' | ']') {
                i += 1;
                continue;
            }
        }

        out.push(ch);
        i += 1;
    }

    out
}

pub fn parse_jsonc(text: &str) -> Result<Value, String> {
    let no_bom = text.trim_start_matches('\u{feff}');
    let no_comments = strip_json_comments(no_bom);
    let cleaned = remove_trailing_commas(&no_comments);
    serde_json::from_str(&cleaned).map_err(|e| format!("JSON ayrıştırma hatası: {e}"))
}

pub fn load_jsonc_file(path: &Path) -> Result<Value, String> {
    let bytes = fs::read(path).map_err(|e| format!("Dosya okunamadı: {e}"))?;
    let text = String::from_utf8_lossy(&bytes);
    parse_jsonc(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_comments_bom_and_trailing_commas() {
        let raw = "\u{feff}{\n// comment\n\"Name\": \"Ornek Mod\", /* block */\n\"Description\": \"https://nexusmods.com // not comment\",\n\"UpdateKeys\": [\"Nexus:1915\",],\n}";
        let v = parse_jsonc(raw).unwrap();
        assert_eq!(v["Name"], "Ornek Mod");
        assert_eq!(v["Description"], "https://nexusmods.com // not comment");
        assert_eq!(v["UpdateKeys"][0], "Nexus:1915");
    }

    #[test]
    fn handles_escaped_quotes() {
        let raw = r#"{ "Name": "Mod \"Test\"", "UpdateKeys": ["Nexus:42",], }"#;
        let v = parse_jsonc(raw).unwrap();
        assert_eq!(v["Name"], "Mod \"Test\"");
    }
}
