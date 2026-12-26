//! Kalıcı yapılandırma, klasör ve varsayılan tarayıcı algılama (Windows & Linux).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub fn app_root() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            return parent.to_path_buf();
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn settings_path() -> PathBuf {
    app_root().join("settings.json")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub mods_dir: String,
    pub browser_profile_dir: String,
    pub downloads_dir: String,
    pub backups_dir: String,
    pub browser_executable: String,
    pub theme: String,
    pub language: String,
    pub show_adult_content: bool,
    pub adult_content_verified_at: String,
    pub backup_config_json: bool,
    pub backup_data_folder: bool,
    pub keep_full_backup: bool,
    pub extra_backup_items: Vec<String>,
    pub delete_archive_after_install: bool,
    pub download_timeout_sec: u64,
    pub user_action_timeout_sec: u64,
}

impl Default for AppConfig {
    fn default() -> Self {
        let root = app_root();
        Self {
            mods_dir: detect_stardew_mods_dir(),
            browser_profile_dir: root.join("browser_profile").to_string_lossy().to_string(),
            downloads_dir: root.join("downloads").to_string_lossy().to_string(),
            backups_dir: root.join("backups").to_string_lossy().to_string(),
            browser_executable: detect_default_browser(),
            theme: "gece".to_string(),
            language: "tr".to_string(),
            show_adult_content: false,
            adult_content_verified_at: String::new(),
            backup_config_json: true,
            backup_data_folder: true,
            keep_full_backup: true,
            extra_backup_items: Vec::new(),
            delete_archive_after_install: true,
            download_timeout_sec: 600,
            user_action_timeout_sec: 300,
        }
    }
}

impl AppConfig {
    pub fn ensure_dirs(&self) {
        let _ = fs::create_dir_all(&self.browser_profile_dir);
        let _ = fs::create_dir_all(&self.downloads_dir);
        let _ = fs::create_dir_all(&self.backups_dir);
    }

    pub fn load() -> Self {
        let path = settings_path();
        if let Ok(raw) = fs::read_to_string(&path) {
            let trimmed = raw.trim_start_matches('\u{feff}');
            let raw_val: serde_json::Value =
                serde_json::from_str(trimmed).unwrap_or(serde_json::Value::Null);
            if let Ok(mut cfg) = serde_json::from_str::<AppConfig>(trimmed) {
                if cfg.mods_dir.trim().is_empty() {
                    cfg.mods_dir = detect_stardew_mods_dir();
                }
                if !raw_val
                    .as_object()
                    .map(|m| m.contains_key("browser_executable"))
                    .unwrap_or(false)
                {
                    cfg.browser_executable = detect_default_browser();
                }
                if cfg.language != "tr" && cfg.language != "en" {
                    cfg.language = "tr".to_string();
                }
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = settings_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(path, json).map_err(|e| e.to_string())
    }

    pub fn browser_short_name(&self) -> String {
        let exe = self.browser_executable.trim();
        if exe.is_empty() {
            return "Browser".to_string();
        }
        Path::new(exe)
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| {
                let clean = s.replace("-browser", "").replace("-stable", "");
                let mut chars = clean.chars();
                match chars.next() {
                    Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                    None => "Browser".to_string(),
                }
            })
            .unwrap_or_else(|| "Browser".to_string())
    }
}

#[cfg(target_os = "windows")]
pub fn detect_stardew_mods_dir() -> String {
    let rels = [
        r"Program Files (x86)\Steam\steamapps\common\Stardew Valley\Mods",
        r"Program Files\Steam\steamapps\common\Stardew Valley\Mods",
        r"SteamLibrary\steamapps\common\Stardew Valley\Mods",
        r"Steam\steamapps\common\Stardew Valley\Mods",
        r"GOG Games\Stardew Valley\Mods",
        r"Games\Stardew Valley\Mods",
        r"XboxGames\Stardew Valley\Content\Mods",
    ];
    for letter in b'C'..=b'Z' {
        let root = format!("{}:\\", letter as char);
        let root_path = Path::new(&root);
        if !root_path.exists() {
            continue;
        }
        for rel in rels {
            let cand = root_path.join(rel);
            if cand.is_dir() {
                return cand.to_string_lossy().to_string();
            }
        }
    }
    String::new()
}

#[cfg(not(target_os = "windows"))]
pub fn detect_stardew_mods_dir() -> String {
    let Some(base) = directories::BaseDirs::new() else {
        return String::new();
    };
    let home = base.home_dir();
    let candidates = [
        home.join(".local/share/Steam/steamapps/common/Stardew Valley/Mods"),
        home.join(".steam/steam/steamapps/common/Stardew Valley/Mods"),
        home.join(".steam/root/steamapps/common/Stardew Valley/Mods"),
        home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam/steamapps/common/Stardew Valley/Mods"),
        home.join("snap/steam/common/.local/share/Steam/steamapps/common/Stardew Valley/Mods"),
        home.join("GOG Games/Stardew Valley/game/Mods"),
        home.join("GOG Games/Stardew Valley/Mods"),
        home.join("Games/stardew-valley/Mods"),
        home.join("Games/Stardew Valley/Mods"),
    ];
    for cand in candidates {
        if cand.is_dir() {
            return cand.to_string_lossy().to_string();
        }
    }
    if let Ok(user) = std::env::var("USER") {
        let media = Path::new("/run/media").join(user);
        if let Ok(entries) = fs::read_dir(media) {
            for e in entries.flatten() {
                let c1 = e.path().join("steamapps/common/Stardew Valley/Mods");
                if c1.is_dir() {
                    return c1.to_string_lossy().to_string();
                }
                let c2 = e.path().join("SteamLibrary/steamapps/common/Stardew Valley/Mods");
                if c2.is_dir() {
                    return c2.to_string_lossy().to_string();
                }
            }
        }
    }
    String::new()
}

#[cfg(target_os = "windows")]
pub fn detect_browsers() -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let candidates: &[(&str, Vec<String>)] = &[
        (
            "Brave",
            vec![
                r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe".into(),
                r"C:\Program Files (x86)\BraveSoftware\Brave-Browser\Application\brave.exe".into(),
                format!(r"{local}\BraveSoftware\Brave-Browser\Application\brave.exe"),
            ],
        ),
        (
            "Chrome",
            vec![
                r"C:\Program Files\Google\Chrome\Application\chrome.exe".into(),
                r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe".into(),
                format!(r"{local}\Google\Chrome\Application\chrome.exe"),
            ],
        ),
        (
            "Edge",
            vec![
                r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe".into(),
                r"C:\Program Files\Microsoft\Edge\Application\msedge.exe".into(),
            ],
        ),
        (
            "Vivaldi",
            vec![
                format!(r"{local}\Vivaldi\Application\vivaldi.exe"),
                r"C:\Program Files\Vivaldi\Application\vivaldi.exe".into(),
            ],
        ),
        (
            "Opera",
            vec![
                format!(r"{local}\Programs\Opera\opera.exe"),
                format!(r"{local}\Programs\Opera GX\opera.exe"),
            ],
        ),
    ];

    for (name, paths) in candidates {
        for p in paths {
            if !p.is_empty() && Path::new(p).is_file() {
                found.insert((*name).to_string(), p.clone());
                break;
            }
        }
    }
    found
}

#[cfg(not(target_os = "windows"))]
fn which_in_path(bin: &str) -> Option<String> {
    let path_var = std::env::var("PATH").ok()?;
    for dir in path_var.split(':') {
        let cand = Path::new(dir).join(bin);
        if cand.is_file() {
            return Some(cand.to_string_lossy().to_string());
        }
    }
    None
}

#[cfg(not(target_os = "windows"))]
pub fn detect_browsers() -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    let home = directories::BaseDirs::new()
        .map(|b| b.home_dir().to_path_buf())
        .unwrap_or_default();

    let candidates: Vec<(&str, Vec<String>)> = vec![
        (
            "Brave",
            vec![
                "brave-browser".into(),
                "brave-browser-stable".into(),
                "brave".into(),
                "/usr/bin/brave-browser".into(),
                "/usr/bin/brave-browser-stable".into(),
                "/usr/bin/brave".into(),
                "/opt/brave.com/brave/brave".into(),
                "/snap/bin/brave".into(),
                "/var/lib/flatpak/exports/bin/com.brave.Browser".into(),
                home.join(".local/share/flatpak/exports/bin/com.brave.Browser")
                    .to_string_lossy()
                    .to_string(),
            ],
        ),
        (
            "Chrome",
            vec![
                "google-chrome".into(),
                "google-chrome-stable".into(),
                "/usr/bin/google-chrome".into(),
                "/opt/google/chrome/chrome".into(),
                "/var/lib/flatpak/exports/bin/com.google.Chrome".into(),
                home.join(".local/share/flatpak/exports/bin/com.google.Chrome")
                    .to_string_lossy()
                    .to_string(),
            ],
        ),
        (
            "Chromium",
            vec![
                "chromium".into(),
                "chromium-browser".into(),
                "/usr/bin/chromium".into(),
                "/usr/bin/chromium-browser".into(),
                "/snap/bin/chromium".into(),
                "/var/lib/flatpak/exports/bin/org.chromium.Chromium".into(),
                home.join(".local/share/flatpak/exports/bin/org.chromium.Chromium")
                    .to_string_lossy()
                    .to_string(),
            ],
        ),
        (
            "Edge",
            vec![
                "microsoft-edge".into(),
                "microsoft-edge-stable".into(),
                "/usr/bin/microsoft-edge".into(),
                "/var/lib/flatpak/exports/bin/com.microsoft.Edge".into(),
            ],
        ),
        (
            "Vivaldi",
            vec![
                "vivaldi".into(),
                "vivaldi-stable".into(),
                "/usr/bin/vivaldi".into(),
                "/var/lib/flatpak/exports/bin/com.vivaldi.Vivaldi".into(),
            ],
        ),
        (
            "Opera",
            vec!["opera".into(), "/usr/bin/opera".into(), "/snap/bin/opera".into()],
        ),
    ];

    for (name, entries) in candidates {
        for item in entries {
            if item.contains('/') {
                if Path::new(&item).is_file() {
                    found.insert(name.to_string(), item);
                    break;
                }
            } else if let Some(resolved) = which_in_path(&item) {
                found.insert(name.to_string(), resolved);
                break;
            }
        }
    }
    found
}

#[cfg(target_os = "windows")]
fn detect_os_default_browser_hint() -> Option<&'static str> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu
        .open_subkey(r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice")
        .ok()?;
    let prog_id: String = key.get_value("ProgId").ok()?;
    let lower = prog_id.to_lowercase();
    for (token, name) in [
        ("brave", "Brave"),
        ("chrome", "Chrome"),
        ("msedge", "Edge"),
        ("edge", "Edge"),
        ("vivaldi", "Vivaldi"),
        ("opera", "Opera"),
    ] {
        if lower.contains(token) {
            return Some(name);
        }
    }
    None
}

#[cfg(not(target_os = "windows"))]
fn detect_os_default_browser_hint() -> Option<&'static str> {
    use std::process::Command;
    for args in [
        &["xdg-settings", "get", "default-web-browser"][..],
        &["xdg-mime", "query", "default", "x-scheme-handler/https"][..],
    ] {
        if let Ok(out) = Command::new(args[0]).args(&args[1..]).output() {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout).to_lowercase();
                for (token, name) in [
                    ("brave", "Brave"),
                    ("chrome", "Chrome"),
                    ("chromium", "Chromium"),
                    ("edge", "Edge"),
                    ("vivaldi", "Vivaldi"),
                    ("opera", "Opera"),
                ] {
                    if text.contains(token) {
                        return Some(name);
                    }
                }
            }
        }
    }
    None
}

pub fn detect_default_browser() -> String {
    let browsers = detect_browsers();
    if let Some(hint) = detect_os_default_browser_hint() {
        if let Some(path) = browsers.get(hint) {
            return path.clone();
        }
    }
    for name in ["Brave", "Chrome", "Chromium", "Edge", "Vivaldi", "Opera"] {
        if let Some(path) = browsers.get(name) {
            return path.clone();
        }
    }
    String::new()
}
