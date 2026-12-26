//! Ekstra araçlar: SMAPI kontrolü, oyunu başlatma, mod aç/kapat, yedek geri yükleme, mod paketi JSON.

use crate::installer::remove_tree_force;
use crate::jsonc::load_jsonc_file;
use crate::models::ModEntry;
use crate::scanner::{read_manifest, scan_mods_folder};
use chrono::{Local, NaiveDateTime};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

#[derive(Debug, Clone)]
pub struct SmapiInfo {
    pub installed: bool,
    pub version: String,
    pub game_dir: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct BackupInfo {
    pub path: PathBuf,
    pub mod_name: String,
    pub timestamp_label: String,
    pub size_mb: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackModItem {
    pub nexus_id: u64,
    pub name: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ModPackFile {
    format: String,
    version: u32,
    created_at: String,
    mods: Vec<PackModItem>,
}

pub fn game_dir_from_mods(mods_dir: &str) -> Option<PathBuf> {
    if mods_dir.trim().is_empty() {
        return None;
    }
    let p = Path::new(mods_dir);
    let parent = p.parent()?;
    parent.is_dir().then(|| parent.to_path_buf())
}

pub fn detect_smapi_info(mods_dir: &str) -> SmapiInfo {
    let Some(game_dir) = game_dir_from_mods(mods_dir) else {
        return SmapiInfo {
            installed: false,
            version: String::new(),
            game_dir: None,
        };
    };

    let has_smapi = game_dir.join("StardewModdingAPI").is_file()
        || game_dir.join("StardewModdingAPI.exe").is_file();
    if !has_smapi {
        return SmapiInfo {
            installed: false,
            version: String::new(),
            game_dir: Some(game_dir),
        };
    }

    let mut version = String::new();
    for builtin in ["ConsoleCommands", "SaveBackup"] {
        let manifest = game_dir.join("Mods").join(builtin).join("manifest.json");
        if manifest.is_file() {
            if let Ok(val) = load_jsonc_file(&manifest) {
                if let Some(v) = val.get("Version").and_then(|x| x.as_str()) {
                    if !v.trim().is_empty() {
                        version = v.trim().to_string();
                        break;
                    }
                }
            }
        }
    }

    SmapiInfo {
        installed: true,
        version,
        game_dir: Some(game_dir),
    }
}

pub fn launch_stardew_game(mods_dir: &str) -> Result<String, String> {
    let game_dir =
        game_dir_from_mods(mods_dir).ok_or_else(|| "Stardew Valley klasörü bulunamadı.".to_string())?;

    let smapi_candidates = [
        game_dir.join("StardewModdingAPI"),
        game_dir.join("StardewModdingAPI.exe"),
    ];
    let vanilla_candidates = [
        game_dir.join("StardewValley"),
        game_dir.join("Stardew Valley"),
        game_dir.join("Stardew Valley.exe"),
    ];

    if let Some(target) = smapi_candidates.into_iter().find(|p| p.is_file()) {
        Command::new(&target)
            .current_dir(&game_dir)
            .spawn()
            .map_err(|e| format!("Oyun başlatılamadı: {e}"))?;
        return Ok("SMAPI ile Stardew Valley başlatılıyor...".to_string());
    }

    if let Some(target) = vanilla_candidates.into_iter().find(|p| p.is_file()) {
        Command::new(&target)
            .current_dir(&game_dir)
            .spawn()
            .map_err(|e| format!("Oyun başlatılamadı: {e}"))?;
        return Ok("SMAPI bulunamadı; normal Stardew Valley başlatılıyor...".to_string());
    }

    Err(format!("Oyun dosyası bulunamadı: {}", game_dir.display()))
}

pub fn set_mod_enabled(entry: &mut ModEntry, enabled: bool) -> Result<String, String> {
    if entry.local_mods.is_empty() {
        return Err("Mod henüz yerelde kurulu değil.".to_string());
    }
    for m in &mut entry.local_mods {
        let folder = m.folder_path.clone();
        if !folder.exists() {
            continue;
        }
        let parent = folder
            .parent()
            .ok_or_else(|| "Üst klasör bulunamadı.".to_string())?;
        let name = folder
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| "Geçersiz klasör adı.".to_string())?;
        let new_path = if enabled && name.starts_with('.') {
            parent.join(name.trim_start_matches('.'))
        } else if !enabled && !name.starts_with('.') {
            parent.join(format!(".{name}"))
        } else {
            m.enabled = enabled;
            continue;
        };
        if new_path.exists() {
            return Err(format!("Hedef klasör zaten var: {}", new_path.display()));
        }
        fs::rename(&folder, &new_path).map_err(|e| format!("Klasör yeniden adlandırılamadı: {e}"))?;
        let manifest_name = m
            .manifest_path
            .file_name()
            .map(|n| n.to_os_string())
            .unwrap_or_else(|| "manifest.json".into());
        m.folder_path = new_path.clone();
        m.manifest_path = new_path.join(manifest_name);
        m.enabled = enabled;
    }
    entry.enabled = enabled;
    Ok(if enabled {
        format!("{} etkinleştirildi.", entry.display_name)
    } else {
        format!("{} devre dışı bırakıldı.", entry.display_name)
    })
}

fn dir_size_bytes(path: &Path) -> u64 {
    let mut total = 0u64;
    if let Ok(rd) = fs::read_dir(path) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                total += dir_size_bytes(&p);
            } else if let Ok(meta) = p.metadata() {
                total += meta.len();
            }
        }
    }
    total
}

pub fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    let rd = fs::read_dir(src).map_err(|e| e.to_string())?;
    for entry in rd.flatten() {
        let sp = entry.path();
        let dp = dst.join(entry.file_name());
        if sp.is_dir() {
            copy_dir_recursive(&sp, &dp)?;
        } else {
            fs::copy(&sp, &dp).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub fn list_backups(backups_dir: &str) -> Vec<BackupInfo> {
    static TS_RE: OnceLock<Regex> = OnceLock::new();
    let re = TS_RE.get_or_init(|| Regex::new(r"^(\d{8}_\d{6})_(.+)$").unwrap());

    let root = Path::new(backups_dir);
    if !root.is_dir() {
        return Vec::new();
    }
    let Ok(rd) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    paths.sort_by(|a, b| b.file_name().cmp(&a.file_name()));

    paths
        .into_iter()
        .map(|p| {
            let fname = p.file_name().and_then(|n| n.to_str()).unwrap_or("backup");
            let (mod_name, ts_label) = if let Some(caps) = re.captures(fname) {
                let raw_ts = &caps[1];
                let lbl = NaiveDateTime::parse_from_str(raw_ts, "%Y%m%d_%H%M%S")
                    .map(|dt| dt.format("%d.%m.%Y %H:%M").to_string())
                    .unwrap_or_else(|_| raw_ts.to_string());
                (caps[2].to_string(), lbl)
            } else {
                (fname.to_string(), "-".to_string())
            };
            let size_mb = dir_size_bytes(&p) as f64 / (1024.0 * 1024.0);
            BackupInfo {
                path: p,
                mod_name,
                timestamp_label: ts_label,
                size_mb,
            }
        })
        .collect()
}

pub fn restore_backup(backup: &BackupInfo, mods_dir: &str) -> Result<String, String> {
    let mods_root = Path::new(mods_dir);
    if !backup.path.is_dir() {
        return Err("Yedek klasörü bulunamadı.".to_string());
    }
    if !mods_root.is_dir() {
        return Err("Mods klasörü bulunamadı.".to_string());
    }

    let mut target: Option<PathBuf> = None;
    let manifest = backup.path.join("manifest.json");
    if manifest.is_file() {
        let bm = read_manifest(&manifest, backup.path.parent().unwrap_or(mods_root));
        let uid = bm.unique_id.trim().to_lowercase();
        if !uid.is_empty() {
            if let Ok(local_mods) = scan_mods_folder(mods_root, true) {
                if let Some(found) = local_mods
                    .into_iter()
                    .find(|m| m.unique_id.trim().eq_ignore_ascii_case(&uid))
                {
                    target = Some(found.folder_path);
                }
            }
        }
    }

    let dst = target.unwrap_or_else(|| mods_root.join(&backup.mod_name));
    if dst.exists() {
        remove_tree_force(&dst);
    }
    copy_dir_recursive(&backup.path, &dst)?;
    Ok(format!(
        "Yedek geri yüklendi: {}",
        dst.file_name().unwrap_or_default().to_string_lossy()
    ))
}

pub fn delete_backup(backup: &BackupInfo) -> Result<(), String> {
    remove_tree_force(&backup.path);
    if backup.path.exists() {
        Err("Yedek silinemedi.".to_string())
    } else {
        Ok(())
    }
}

pub fn export_mod_pack(entries: &[ModEntry], output_path: &Path) -> Result<usize, String> {
    let mods: Vec<PackModItem> = entries
        .iter()
        .filter_map(|e| {
            e.nexus_id.map(|id| PackModItem {
                nexus_id: id,
                name: e.display_name.clone(),
                version: if e.local_version.is_empty() {
                    e.remote_version.clone()
                } else {
                    e.local_version.clone()
                },
            })
        })
        .collect();
    let count = mods.len();
    let file = ModPackFile {
        format: "stardew-mod-updater-pack".to_string(),
        version: 1,
        created_at: Local::now().format("%Y-%m-%d %H:%M").to_string(),
        mods,
    };
    let json = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    fs::write(output_path, json).map_err(|e| e.to_string())?;
    Ok(count)
}

pub fn import_mod_pack(input_path: &Path) -> Result<Vec<PackModItem>, String> {
    let raw = fs::read_to_string(input_path).map_err(|e| e.to_string())?;
    let trimmed = raw.trim_start_matches('\u{feff}');
    if let Ok(pack) = serde_json::from_str::<ModPackFile>(trimmed) {
        return Ok(pack.mods.into_iter().filter(|m| m.nexus_id > 0).collect());
    }
    let val: serde_json::Value = serde_json::from_str(trimmed).map_err(|e| e.to_string())?;
    let arr = val
        .get("mods")
        .and_then(|v| v.as_array())
        .or_else(|| val.as_array())
        .ok_or_else(|| "Geçersiz mod paketi formatı.".to_string())?;
    let mut out = Vec::new();
    for item in arr {
        if let Some(id) = item
            .get("nexus_id")
            .or_else(|| item.get("id"))
            .and_then(|v| v.as_u64())
        {
            if id > 0 {
                out.push(PackModItem {
                    nexus_id: id,
                    name: item
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&format!("Nexus Mod #{id}"))
                        .to_string(),
                    version: item
                        .get("version")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                });
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanner::build_mod_entries;
    use tempfile::tempdir;

    #[test]
    fn toggle_and_backup_restore() {
        let tmp = tempdir().unwrap();
        let mods = tmp.path().join("Mods");
        let baks = tmp.path().join("backups");
        let mdir = mods.join("CoolMod");
        let bdir = baks.join("20261226_210000_CoolMod");
        fs::create_dir_all(&mdir).unwrap();
        fs::create_dir_all(&bdir).unwrap();
        fs::write(
            mdir.join("manifest.json"),
            r#"{"Name":"CoolMod","Version":"2.0.0","UniqueID":"A.Cool","UpdateKeys":["Nexus:55"]}"#,
        )
        .unwrap();
        fs::write(
            bdir.join("manifest.json"),
            r#"{"Name":"CoolMod","Version":"1.0.0","UniqueID":"A.Cool"}"#,
        )
        .unwrap();

        let mut entries = build_mod_entries(scan_mods_folder(&mods, true).unwrap());
        set_mod_enabled(&mut entries[0], false).unwrap();
        assert!(mods.join(".CoolMod").is_dir());
        set_mod_enabled(&mut entries[0], true).unwrap();
        assert!(mods.join("CoolMod").is_dir());

        let listed = list_backups(&baks.to_string_lossy());
        assert_eq!(listed.len(), 1);
        restore_backup(&listed[0], &mods.to_string_lossy()).unwrap();
        let text = fs::read_to_string(mods.join("CoolMod/manifest.json")).unwrap();
        assert!(text.contains("1.0.0"));
    }
}
