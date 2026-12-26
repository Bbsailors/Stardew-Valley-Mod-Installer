//! Saf Rust arşiv (.zip / .7z) çıkarma, config/data yedekleme ve güvenli mod kurulumu.

use crate::config::AppConfig;
use crate::models::{LocalMod, LogLevel};
use crate::mod_tools::copy_dir_recursive;
use crate::scanner::{read_manifest, scan_mods_folder};
use chrono::Local;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use tempfile::tempdir;

#[derive(Debug, Clone)]
pub struct InstallResult {
    pub success: bool,
    pub updated_mods: Vec<String>,
    pub installed_mods: Vec<String>,
    pub message: String,
    pub error: Option<String>,
}

fn safe_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').to_string();
    if trimmed.is_empty() {
        "mod".to_string()
    } else {
        trimmed
    }
}

pub fn remove_tree_force(path: &Path) {
    if !path.exists() {
        return;
    }
    clear_readonly_recursive(path);
    let _ = fs::remove_dir_all(path);
}

fn clear_readonly_recursive(path: &Path) {
    if let Ok(meta) = fs::symlink_metadata(path) {
        let mut perms = meta.permissions();
        if perms.readonly() {
            perms.set_readonly(false);
            let _ = fs::set_permissions(path, perms);
        }
        if meta.is_dir() {
            if let Ok(rd) = fs::read_dir(path) {
                for entry in rd.flatten() {
                    clear_readonly_recursive(&entry.path());
                }
            }
        }
    }
}

fn validate_safe_rel_path(raw: &str) -> Result<PathBuf, String> {
    let normalized = raw.replace('\\', "/");
    let path = Path::new(&normalized);
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("Güvensiz arşiv yolu engellendi: {raw}"));
            }
        }
    }
    Ok(out)
}

fn find_7z_cli() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        for p in [
            r"C:\Program Files\7-Zip\7z.exe",
            r"C:\Program Files (x86)\7-Zip\7z.exe",
        ] {
            let pb = PathBuf::from(p);
            if pb.is_file() {
                return Some(pb);
            }
        }
    }
    let path_var = std::env::var("PATH").unwrap_or_default();
    let sep = if cfg!(target_os = "windows") { ';' } else { ':' };
    let names: &[&str] = if cfg!(target_os = "windows") {
        &["7z.exe", "7za.exe"]
    } else {
        &["7z", "7za", "7zz"]
    };
    for dir in path_var.split(sep) {
        for n in names {
            let cand = Path::new(dir).join(n);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

pub fn extract_archive(archive_path: &Path, dest_dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;
    let ext = archive_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    match ext.as_str() {
        "zip" => {
            let file = File::open(archive_path).map_err(|e| e.to_string())?;
            let mut archive =
                zip::ZipArchive::new(file).map_err(|e| format!("ZIP açılamadı: {e}"))?;
            for i in 0..archive.len() {
                let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
                let rel = validate_safe_rel_path(entry.name())?;
                if rel.as_os_str().is_empty() {
                    continue;
                }
                let out_path = dest_dir.join(rel);
                if entry.is_dir() {
                    fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
                } else {
                    if let Some(parent) = out_path.parent() {
                        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
                    let mut outfile = File::create(&out_path).map_err(|e| e.to_string())?;
                    io::copy(&mut entry, &mut outfile).map_err(|e| e.to_string())?;
                }
            }
            Ok(())
        }
        "7z" => {
            // Saf Rust sevenz-rust ile dene, nadir yöntemlerde 7z CLI fallback
            match sevenz_rust::decompress_file(archive_path, dest_dir) {
                Ok(()) => Ok(()),
                Err(err) => {
                    if let Some(cli) = find_7z_cli() {
                        let status = Command::new(cli)
                            .args(["x", &archive_path.to_string_lossy(), &format!("-o{}", dest_dir.display()), "-y"])
                            .status()
                            .map_err(|e| e.to_string())?;
                        if status.success() {
                            return Ok(());
                        }
                    }
                    Err(format!("7Z açılamadı: {err}"))
                }
            }
        }
        "rar" => {
            if let Some(cli) = find_7z_cli() {
                let status = Command::new(cli)
                    .args(["x", &archive_path.to_string_lossy(), &format!("-o{}", dest_dir.display()), "-y"])
                    .status()
                    .map_err(|e| e.to_string())?;
                if status.success() {
                    return Ok(());
                }
                return Err("RAR arşivi çıkarılamadı.".to_string());
            }
            Err("RAR arşivleri için sistemde 7-Zip/p7zip kurulu olmalı.".to_string())
        }
        other => Err(format!("Desteklenmeyen arşiv uzantısı: .{other}")),
    }
}

fn discover_extracted_mods(extract_dir: &Path) -> Result<Vec<LocalMod>, String> {
    if let Ok(rd) = fs::read_dir(extract_dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() {
                if let Some(n) = p.file_name().and_then(|s| s.to_str()) {
                    if n.eq_ignore_ascii_case("manifest.json") {
                        return Ok(vec![read_manifest(&p, extract_dir)]);
                    }
                }
            }
        }
    }
    scan_mods_folder(extract_dir, false)
}

fn find_ci_child(parent: &Path, target: &str) -> Option<PathBuf> {
    let rd = fs::read_dir(parent).ok()?;
    for e in rd.flatten() {
        if let Some(name) = e.file_name().to_str() {
            if name.eq_ignore_ascii_case(target) {
                return Some(e.path());
            }
        }
    }
    None
}

fn backup_customizations(mod_folder: &Path, staging: &Path, cfg: &AppConfig) -> Vec<String> {
    let mut items: Vec<String> = Vec::new();
    if cfg.backup_config_json {
        items.push("config.json".to_string());
    }
    if cfg.backup_data_folder {
        items.push("data".to_string());
    }
    for extra in &cfg.extra_backup_items {
        let t = extra.trim();
        if !t.is_empty() && !items.iter().any(|x| x.eq_ignore_ascii_case(t)) {
            items.push(t.to_string());
        }
    }

    let _ = fs::create_dir_all(staging);
    let mut backed_up = Vec::new();

    for rel in items {
        let src = find_ci_child(mod_folder, &rel).or_else(|| {
            let cand = mod_folder.join(&rel);
            cand.exists().then_some(cand)
        });
        let Some(src_path) = src else { continue };
        let Ok(rel_path) = src_path.strip_prefix(mod_folder) else {
            continue;
        };
        let dst = staging.join(rel_path);
        if src_path.is_dir() {
            if copy_dir_recursive(&src_path, &dst).is_ok() {
                backed_up.push(rel_path.to_string_lossy().replace('\\', "/"));
            }
        } else {
            if let Some(parent) = dst.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if fs::copy(&src_path, &dst).is_ok() {
                backed_up.push(rel_path.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    backed_up
}

fn merge_restore_dir(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    let rd = fs::read_dir(src).map_err(|e| e.to_string())?;
    for entry in rd.flatten() {
        let sp = entry.path();
        let dp = dst.join(entry.file_name());
        if sp.is_dir() {
            merge_restore_dir(&sp, &dp)?;
        } else {
            fs::copy(&sp, &dp).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn restore_customizations(staging: &Path, target: &Path, items: &[String]) {
    for rel in items {
        let src = staging.join(rel);
        if !src.exists() {
            continue;
        }
        let dst = target.join(rel);
        if src.is_dir() {
            let _ = merge_restore_dir(&src, &dst);
        } else {
            if let Some(parent) = dst.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::copy(&src, &dst);
        }
    }
}

pub fn install_mod_archive<F>(archive_path: &Path, cfg: &AppConfig, mut log: F) -> InstallResult
where
    F: FnMut(LogLevel, String),
{
    let mods_root = Path::new(&cfg.mods_dir);
    if !mods_root.is_dir() {
        return InstallResult {
            success: false,
            updated_mods: Vec::new(),
            installed_mods: Vec::new(),
            message: String::new(),
            error: Some(format!("Mods klasörü bulunamadı: {}", mods_root.display())),
        };
    }
    if !archive_path.is_file() {
        return InstallResult {
            success: false,
            updated_mods: Vec::new(),
            installed_mods: Vec::new(),
            message: String::new(),
            error: Some(format!("Arşiv bulunamadı: {}", archive_path.display())),
        };
    }

    cfg.ensure_dirs();
    let ts = Local::now().format("%Y%m%d_%H%M%S").to_string();

    let Ok(temp) = tempdir() else {
        return InstallResult {
            success: false,
            updated_mods: Vec::new(),
            installed_mods: Vec::new(),
            message: String::new(),
            error: Some("Geçici klasör oluşturulamadı.".to_string()),
        };
    };
    let extract_dir = temp.path().join("extracted");
    let custom_dir = temp.path().join("custom");

    log(
        LogLevel::Info,
        format!(
            "Arşiv çıkarılıyor: {}",
            archive_path.file_name().unwrap_or_default().to_string_lossy()
        ),
    );
    if let Err(err) = extract_archive(archive_path, &extract_dir) {
        log(LogLevel::Error, err.clone());
        return InstallResult {
            success: false,
            updated_mods: Vec::new(),
            installed_mods: Vec::new(),
            message: String::new(),
            error: Some(err),
        };
    }

    let extracted_mods = match discover_extracted_mods(&extract_dir) {
        Ok(m) if !m.is_empty() => m,
        Ok(_) => {
            return InstallResult {
                success: false,
                updated_mods: Vec::new(),
                installed_mods: Vec::new(),
                message: String::new(),
                error: Some("Arşiv içinde manifest.json bulunamadı.".to_string()),
            };
        }
        Err(err) => {
            return InstallResult {
                success: false,
                updated_mods: Vec::new(),
                installed_mods: Vec::new(),
                message: String::new(),
                error: Some(err),
            };
        }
    };

    let existing = scan_mods_folder(mods_root, true).unwrap_or_default();
    let mut by_uid: HashMap<String, LocalMod> = HashMap::new();
    let mut by_folder: HashMap<String, LocalMod> = HashMap::new();
    for m in existing {
        let uid = m.unique_id.trim().to_lowercase();
        if !uid.is_empty() {
            by_uid.insert(uid, m.clone());
        }
        if let Some(fname) = m.folder_path.file_name().and_then(|s| s.to_str()) {
            by_folder.insert(fname.trim_start_matches('.').to_lowercase(), m);
        }
    }

    let mut updated_mods = Vec::new();
    let mut installed_mods = Vec::new();

    for (idx, new_mod) in extracted_mods.into_iter().enumerate() {
        let uid = new_mod.unique_id.trim().to_lowercase();
        let folder_name = if new_mod.folder_path == extract_dir {
            safe_name(&new_mod.name)
        } else {
            new_mod
                .folder_path
                .file_name()
                .and_then(|s| s.to_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| safe_name(&new_mod.name))
        };

        let old_opt = if !uid.is_empty() && by_uid.contains_key(&uid) {
            by_uid.get(&uid).cloned()
        } else {
            by_folder.get(&folder_name.to_lowercase()).cloned()
        };

        let target_path = if let Some(ref old) = old_opt {
            old.folder_path.clone()
        } else {
            let rel = new_mod.relative_path();
            if rel.components().count() > 1 {
                mods_root.join(rel)
            } else {
                mods_root.join(&folder_name)
            }
        };

        let staging = custom_dir.join(idx.to_string());
        let mut backed_up = Vec::new();

        if let Some(ref old) = old_opt {
            if old.folder_path.is_dir() {
                if cfg.keep_full_backup {
                    let b_name = old
                        .folder_path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&folder_name);
                    let b_dst = Path::new(&cfg.backups_dir)
                        .join(format!("{ts}_{}", safe_name(b_name)));
                    let _ = copy_dir_recursive(&old.folder_path, &b_dst);
                }
                backed_up = backup_customizations(&old.folder_path, &staging, cfg);
                if !backed_up.is_empty() {
                    log(
                        LogLevel::Info,
                        format!("Yedeklenen dosyalar ({}): {}", folder_name, backed_up.join(", ")),
                    );
                }
                remove_tree_force(&old.folder_path);
            }
        }

        if let Some(parent) = target_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if target_path.exists() {
            remove_tree_force(&target_path);
        }

        let copy_res = if new_mod.folder_path == extract_dir {
            copy_dir_recursive(&extract_dir, &target_path)
        } else {
            copy_dir_recursive(&new_mod.folder_path, &target_path)
        };
        if let Err(err) = copy_res {
            log(LogLevel::Error, format!("Kurulum kopyalama hatası: {err}"));
            return InstallResult {
                success: false,
                updated_mods,
                installed_mods,
                message: String::new(),
                error: Some(err),
            };
        }

        if !backed_up.is_empty() {
            restore_customizations(&staging, &target_path, &backed_up);
            log(
                LogLevel::Success,
                format!("Geri yüklendi ({}): {}", folder_name, backed_up.join(", ")),
            );
        }

        let label = format!("{} ({})", new_mod.name, new_mod.version);
        if old_opt.is_some() {
            updated_mods.push(label);
        } else {
            installed_mods.push(label);
        }
    }

    if cfg.delete_archive_after_install {
        let _ = fs::remove_file(archive_path);
    }

    let mut parts = Vec::new();
    if !updated_mods.is_empty() {
        parts.push(format!("Güncellenen: {}", updated_mods.join(", ")));
    }
    if !installed_mods.is_empty() {
        parts.push(format!("Kurulan: {}", installed_mods.join(", ")));
    }
    let summary = parts.join(" | ");
    log(LogLevel::Success, summary.clone());

    InstallResult {
        success: true,
        updated_mods,
        installed_mods,
        message: summary,
        error: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    #[test]
    fn zip_update_preserves_config_and_data() {
        let tmp = tempdir().unwrap();
        let root = tmp.path();
        let mods = root.join("Mods");
        let old = mods.join("MyMod");
        fs::create_dir_all(old.join("data")).unwrap();
        fs::write(
            old.join("manifest.json"),
            r#"{"Name":"MyMod","Version":"1.0.0","UniqueID":"A.MyMod"}"#,
        )
        .unwrap();
        fs::write(old.join("config.json"), r#"{"Key":"F5"}"#).unwrap();
        fs::write(old.join("data/state.json"), r#"{"ok":true}"#).unwrap();

        let archive = root.join("MyMod_2.0.zip");
        {
            let f = File::create(&archive).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = SimpleFileOptions::default();
            zw.start_file("MyMod/manifest.json", opts).unwrap();
            zw.write_all(br#"{"Name":"MyMod","Version":"2.0.0","UniqueID":"A.MyMod"}"#)
                .unwrap();
            zw.start_file("MyMod/config.json", opts).unwrap();
            zw.write_all(br#"{"Key":"DEFAULT"}"#).unwrap();
            zw.start_file("MyMod/data/new.json", opts).unwrap();
            zw.write_all(br#"{"v":2}"#).unwrap();
            zw.finish().unwrap();
        }

        let cfg = AppConfig {
            mods_dir: mods.to_string_lossy().to_string(),
            browser_profile_dir: root.join("profile").to_string_lossy().to_string(),
            downloads_dir: root.join("downloads").to_string_lossy().to_string(),
            backups_dir: root.join("backups").to_string_lossy().to_string(),
            delete_archive_after_install: false,
            ..Default::default()
        };

        let res = install_mod_archive(&archive, &cfg, |_, _| {});
        assert!(res.success, "{:?}", res.error);
        assert_eq!(fs::read_to_string(old.join("config.json")).unwrap(), r#"{"Key":"F5"}"#);
        assert_eq!(fs::read_to_string(old.join("data/state.json")).unwrap(), r#"{"ok":true}"#);
        assert_eq!(fs::read_to_string(old.join("data/new.json")).unwrap(), r#"{"v":2}"#);
    }

    #[test]
    fn rejects_zip_slip() {
        assert!(validate_safe_rel_path("../evil.txt").is_err());
        assert!(validate_safe_rel_path("/abs/evil.txt").is_err());
    }
}
