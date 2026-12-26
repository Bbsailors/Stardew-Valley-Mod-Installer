//! Stardew Valley Mods klasörünü SMAPI kurallarıyla özyinelemeli tarayan modül.

use crate::jsonc::load_jsonc_file;
use crate::models::{LocalMod, ModEntry, ModStatus};
use crate::version::compare_versions;
use regex::Regex;
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub fn parse_nexus_mod_id(input: &str) -> Option<u64> {
    static URL_RE: OnceLock<Regex> = OnceLock::new();
    static KEY_RE: OnceLock<Regex> = OnceLock::new();

    let text = input.trim();
    if text.is_empty() {
        return None;
    }
    if let Ok(id) = text.parse::<u64>() {
        return (id > 0).then_some(id);
    }

    let url_re =
        URL_RE.get_or_init(|| Regex::new(r"(?i)nexusmods\.com/stardewvalley/mods/(\d+)").unwrap());
    if let Some(caps) = url_re.captures(text) {
        if let Ok(id) = caps[1].parse::<u64>() {
            return (id > 0).then_some(id);
        }
    }

    let key_re =
        KEY_RE.get_or_init(|| Regex::new(r"(?i)^\s*nexus\s*:\s*(\d+)(?:\s*@.*)?\s*$").unwrap());
    if let Some(caps) = key_re.captures(text) {
        if let Ok(id) = caps[1].parse::<u64>() {
            return (id > 0).then_some(id);
        }
    }

    None
}

fn get_ci<'a>(map: &'a serde_json::Map<String, Value>, target: &str) -> Option<&'a Value> {
    map.iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(target))
        .map(|(_, v)| v)
}

fn extract_nexus_id(keys: &[String]) -> Option<u64> {
    static KEY_RE: OnceLock<Regex> = OnceLock::new();
    let re =
        KEY_RE.get_or_init(|| Regex::new(r"(?i)^\s*nexus\s*:\s*(\d+)(?:\s*@.*)?\s*$").unwrap());
    for k in keys {
        if let Some(caps) = re.captures(k) {
            if let Ok(id) = caps[1].parse::<u64>() {
                if id > 0 {
                    return Some(id);
                }
            }
        }
    }
    None
}

fn find_manifest_in_dir(dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                if name.eq_ignore_ascii_case("manifest.json") {
                    return Some(path);
                }
            }
        }
    }
    None
}

pub fn read_manifest(manifest_path: &Path, mods_root: &Path) -> LocalMod {
    let folder = manifest_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| mods_root.to_path_buf());
    let fallback_name = folder
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Mod")
        .to_string();

    match load_jsonc_file(manifest_path) {
        Ok(Value::Object(map)) => {
            let name = get_ci(&map, "Name")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| fallback_name.clone());

            let version = get_ci(&map, "Version")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_string())
                .unwrap_or_default();

            let unique_id = get_ci(&map, "UniqueID")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_string())
                .unwrap_or_default();

            let update_keys: Vec<String> = match get_ci(&map, "UpdateKeys") {
                Some(Value::Array(arr)) => arr
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|s| s.trim().to_string())
                    .collect(),
                Some(Value::String(s)) if !s.trim().is_empty() => vec![s.trim().to_string()],
                _ => Vec::new(),
            };

            let nexus_id = extract_nexus_id(&update_keys);
            let is_content_pack = get_ci(&map, "ContentPackFor")
                .map(|v| !v.is_null())
                .unwrap_or(false);

            LocalMod {
                name,
                version,
                unique_id,
                folder_path: folder,
                manifest_path: manifest_path.to_path_buf(),
                mods_root: mods_root.to_path_buf(),
                nexus_id,
                is_content_pack,
                enabled: true,
                parse_error: None,
            }
        }
        Ok(_) => LocalMod {
            name: fallback_name,
            version: String::new(),
            unique_id: String::new(),
            folder_path: folder,
            manifest_path: manifest_path.to_path_buf(),
            mods_root: mods_root.to_path_buf(),
            nexus_id: None,
            is_content_pack: false,
            enabled: true,
            parse_error: Some("manifest.json geçerli bir JSON nesnesi değil.".to_string()),
        },
        Err(err) => LocalMod {
            name: fallback_name,
            version: String::new(),
            unique_id: String::new(),
            folder_path: folder,
            manifest_path: manifest_path.to_path_buf(),
            mods_root: mods_root.to_path_buf(),
            nexus_id: None,
            is_content_pack: false,
            enabled: true,
            parse_error: Some(err),
        },
    }
}

pub fn scan_mods_folder(mods_dir: &Path, include_disabled: bool) -> Result<Vec<LocalMod>, String> {
    if !mods_dir.is_dir() {
        return Err(format!("Mods klasörü bulunamadı: {}", mods_dir.display()));
    }
    let mut found = Vec::new();
    walk_dir(mods_dir, mods_dir, include_disabled, false, &mut found);
    Ok(found)
}

fn walk_dir(
    current: &Path,
    root: &Path,
    include_disabled: bool,
    parent_disabled: bool,
    found: &mut Vec<LocalMod>,
) {
    let Ok(rd) = fs::read_dir(current) else {
        return;
    };
    let mut children: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    children.sort_by(|a, b| {
        a.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase()
            .cmp(
                &b.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_lowercase(),
            )
    });

    for child in children {
        if !child.is_dir() {
            continue;
        }
        let name = child
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let is_dot = name.starts_with('.');
        if is_dot && !include_disabled {
            continue;
        }

        if let Some(manifest) = find_manifest_in_dir(&child) {
            let mut m = read_manifest(&manifest, root);
            m.enabled = !(parent_disabled || is_dot);
            found.push(m);
        } else if !is_dot {
            walk_dir(&child, root, include_disabled, parent_disabled, found);
        }
    }
}

fn pick_representative_version(mods: &[LocalMod]) -> String {
    let versions: Vec<&str> = mods
        .iter()
        .map(|m| m.version.as_str())
        .filter(|v| !v.is_empty())
        .collect();
    if versions.is_empty() {
        return String::new();
    }
    let code_vers: Vec<&str> = mods
        .iter()
        .filter(|m| !m.is_content_pack && !m.version.is_empty())
        .map(|m| m.version.as_str())
        .collect();
    let pool = if code_vers.is_empty() {
        &versions
    } else {
        &code_vers
    };
    let mut best = pool[0];
    for v in &pool[1..] {
        if compare_versions(v, best) == Ordering::Greater {
            best = v;
        }
    }
    best.to_string()
}

fn pick_pack_display_name(mods: &[LocalMod]) -> String {
    if mods.len() == 1 {
        return mods[0].name.clone();
    }
    let parents: HashSet<Option<&Path>> = mods.iter().map(|m| m.folder_path.parent()).collect();
    if parents.len() == 1 {
        if let Some(Some(parent)) = parents.into_iter().next() {
            if parent != mods[0].mods_root {
                return parent
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(&mods[0].name)
                    .to_string();
            }
        }
    }
    if let Some(code_mod) = mods.iter().find(|m| !m.is_content_pack) {
        return format!("{} (+{})", code_mod.name, mods.len() - 1);
    }
    format!("{} (+{})", mods[0].name, mods.len() - 1)
}

pub fn build_mod_entries(local_mods: Vec<LocalMod>) -> Vec<ModEntry> {
    let mut by_nexus: BTreeMap<u64, Vec<LocalMod>> = BTreeMap::new();
    let mut standalone: Vec<LocalMod> = Vec::new();

    for m in local_mods {
        if let Some(id) = m.nexus_id {
            by_nexus.entry(id).or_default().push(m);
        } else {
            standalone.push(m);
        }
    }

    let mut entries = Vec::new();

    for (nexus_id, mods) in by_nexus {
        let all_disabled = mods.iter().all(|m| !m.enabled);
        let display_name = pick_pack_display_name(&mods);
        let local_version = pick_representative_version(&mods);
        let msg = if all_disabled {
            "Devre dışı".to_string()
        } else if mods.len() > 1 {
            format!("{} alt mod", mods.len())
        } else {
            String::new()
        };
        entries.push(ModEntry {
            key: format!("nexus:{nexus_id}"),
            display_name,
            nexus_id: Some(nexus_id),
            local_mods: mods,
            local_version,
            remote_version: String::new(),
            remote_file: None,
            status: if all_disabled {
                ModStatus::Disabled
            } else {
                ModStatus::Scanned
            },
            message: msg,
            selected: false,
            is_new_mod: false,
            enabled: !all_disabled,
        });
    }

    for m in standalone {
        let status = if !m.enabled {
            ModStatus::Disabled
        } else if m.parse_error.is_some() {
            ModStatus::ParseError
        } else {
            ModStatus::NoNexusId
        };
        let message = if !m.enabled {
            "Devre dışı".to_string()
        } else {
            m.parse_error
                .clone()
                .unwrap_or_else(|| "UpdateKeys içinde Nexus ID bulunamadı".to_string())
        };
        let rel = m.relative_path().to_string_lossy().replace('\\', "/");
        entries.push(ModEntry {
            key: format!("local:{rel}"),
            display_name: m.name.clone(),
            nexus_id: None,
            local_version: m.version.clone(),
            remote_version: String::new(),
            remote_file: None,
            status,
            message,
            selected: false,
            is_new_mod: false,
            enabled: m.enabled,
            local_mods: vec![m],
        });
    }

    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn parses_nexus_ids() {
        assert_eq!(parse_nexus_mod_id("1915"), Some(1915));
        assert_eq!(
            parse_nexus_mod_id("https://www.nexusmods.com/stardewvalley/mods/1915?tab=files"),
            Some(1915)
        );
        assert_eq!(parse_nexus_mod_id("Nexus:1234"), Some(1234));
        assert_eq!(parse_nexus_mod_id("0"), None);
        assert_eq!(parse_nexus_mod_id("abc"), None);
    }

    #[test]
    fn scans_packs_and_disabled() {
        let tmp = tempdir().unwrap();
        let mods = tmp.path().join("Mods");
        let p_code = mods.join("MyPack").join("Code");
        let p_cp = mods.join("MyPack").join("[CP] Pack");
        let dis = mods.join(".OffMod");
        fs::create_dir_all(&p_code).unwrap();
        fs::create_dir_all(&p_cp).unwrap();
        fs::create_dir_all(&dis).unwrap();
        fs::write(
            p_code.join("manifest.json"),
            r#"{"Name":"Code","Version":"2.0.0","UniqueID":"A.Code","UpdateKeys":["Nexus:999",],}"#,
        )
        .unwrap();
        fs::write(
            p_cp.join("manifest.json"),
            r#"{"Name":"CP","Version":"2.0.0","UniqueID":"A.CP","ContentPackFor":{"UniqueID":"Pathoschild.ContentPatcher"},"UpdateKeys":["Nexus:999"]}"#,
        )
        .unwrap();
        fs::write(
            dis.join("manifest.json"),
            r#"{"Name":"Off","Version":"1.0.0","UniqueID":"A.Off"}"#,
        )
        .unwrap();

        assert_eq!(scan_mods_folder(&mods, false).unwrap().len(), 2);
        let all = scan_mods_folder(&mods, true).unwrap();
        assert_eq!(all.len(), 3);
        let entries = build_mod_entries(all);
        assert_eq!(entries.len(), 2);
        let pack = entries.iter().find(|e| e.nexus_id == Some(999)).unwrap();
        assert!(pack.is_pack());
        assert_eq!(pack.display_name, "MyPack");
    }
}
