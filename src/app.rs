//! Sade, sıcak Stardew Valley temalı, çift dilli (TR/EN) eframe/egui masaüstü arayüzü.

use crate::browser::{detect_nexus_adult_preference, download_nexus_mod, open_login_browser};
use crate::config::{detect_browsers, AppConfig};
use crate::i18n::{status_label, theme_label, tr};
use crate::installer::install_mod_archive;
use crate::mod_tools::{
    delete_backup, detect_smapi_info, export_mod_pack, import_mod_pack, launch_stardew_game,
    list_backups, restore_backup, set_mod_enabled, BackupInfo, SmapiInfo,
};
use crate::models::{
    LogLevel, MissingRequirement, ModEntry, ModStatus, NexusModSummary, SmapiWarning,
};
use crate::nexus_api::{
    format_count, get_main_files, get_mod_by_id, get_mod_requirements, pick_best_main_file,
    search_mods,
};
use crate::scanner::{build_mod_entries, parse_nexus_mod_id, scan_mods_folder};
use crate::themes::{get_theme, lerp_color, next_theme_key, Theme, THEME_ORDER};
use crate::version::is_newer_version;
use chrono::Local;
use eframe::egui::{
    self, Align, Align2, Color32, FontData, FontDefinitions, FontFamily, Layout, Pos2, Rect,
    RichText, Rounding, Stroke, Vec2,
};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread;

enum WorkerMsg {
    Log(LogLevel, String),
    Progress(f32, String),
    ScanDone(Vec<ModEntry>),
    EntryUpdate {
        key: String,
        status: ModStatus,
        remote_version: Option<String>,
        remote_file: Option<crate::models::RemoteFileInfo>,
        local_version: Option<String>,
        display_name: Option<String>,
        message: String,
        selected: Option<bool>,
        is_new_mod: Option<bool>,
    },
    AddedMod(ModEntry),
    TaskFinished,
    SearchDone {
        token: u64,
        items: Vec<NexusModSummary>,
        total: u64,
        error: Option<String>,
    },
    ReqsChecked {
        selected_keys: Vec<String>,
        missing: Vec<MissingRequirement>,
        smapi_warn: Option<SmapiWarning>,
    },
    AdultChecked(Option<bool>),
    SmapiChecked {
        info: SmapiInfo,
        latest: String,
        has_update: bool,
    },
    PackImported(usize),
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum SettingsTab {
    General,
    Backups,
    Tools,
}

struct DiscoverState {
    open: bool,
    query: String,
    sort_idx: usize,
    offset: u32,
    total: u64,
    items: Vec<NexusModSummary>,
    loading: bool,
    error: Option<String>,
    token: u64,
}

impl Default for DiscoverState {
    fn default() -> Self {
        Self {
            open: false,
            query: String::new(),
            sort_idx: 0,
            offset: 0,
            total: 0,
            items: Vec::new(),
            loading: false,
            error: None,
            token: 0,
        }
    }
}

struct RequirementsModal {
    open: bool,
    target_keys: Vec<String>,
    missing: Vec<(bool, MissingRequirement)>,
    smapi_warn: Option<SmapiWarning>,
}

impl Default for RequirementsModal {
    fn default() -> Self {
        Self {
            open: false,
            target_keys: Vec::new(),
            missing: Vec::new(),
            smapi_warn: None,
        }
    }
}

struct ConfirmModal {
    open: bool,
    keys: Vec<String>,
}

pub struct StardewApp {
    config: AppConfig,
    entries: Vec<ModEntry>,
    smapi_info: SmapiInfo,
    browsers: BTreeMap<String, String>,
    new_mod_input: String,
    status_text: String,
    status_color: Option<Color32>,
    log_visible: bool,
    unread_alert: bool,
    logs: Vec<(String, LogLevel, String)>,
    busy: bool,
    progress: f32,
    show_progress: bool,
    cancel: Arc<AtomicBool>,
    tx: Sender<WorkerMsg>,
    rx: Receiver<WorkerMsg>,
    settings_open: bool,
    settings_tab: SettingsTab,
    extra_backup_text: String,
    backups_cache: Vec<BackupInfo>,
    adult_checking: bool,
    adult_note: Option<(Color32, String)>,
    smapi_checking: bool,
    smapi_status_note: Option<(Color32, String)>,
    discover: DiscoverState,
    reqs: RequirementsModal,
    confirm: ConfirmModal,
    last_title_lang: String,
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let candidates = [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    ];
    for p in candidates {
        if let Ok(bytes) = fs::read(p) {
            fonts
                .font_data
                .insert("sys_ui".to_owned(), FontData::from_owned(bytes));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "sys_ui".to_owned());
            break;
        }
    }
    ctx.set_fonts(fonts);
}

fn apply_visuals(ctx: &egui::Context, t: &Theme) {
    let mut vis = if t.dark_mode {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    vis.panel_fill = t.bg;
    vis.window_fill = t.surface;
    vis.extreme_bg_color = t.log_bg;
    vis.faint_bg_color = t.surface_alt;
    vis.widgets.noninteractive.bg_fill = t.surface;
    vis.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, t.border);
    vis.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, t.text);
    vis.widgets.inactive.bg_fill = t.surface_alt;
    vis.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, t.border);
    vis.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, t.text);
    vis.widgets.hovered.bg_fill = t.surface_hover;
    vis.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, t.accent_dim);
    vis.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, t.text);
    vis.widgets.active.bg_fill = t.wood;
    vis.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    vis.selection.bg_fill = t.green;
    vis.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    vis.window_rounding = Rounding::same(12.0);
    ctx.set_visuals(vis);
}

impl StardewApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_fonts(&cc.egui_ctx);
        let config = AppConfig::load();
        let theme = get_theme(&config.theme);
        apply_visuals(&cc.egui_ctx, theme);
        let (tx, rx) = channel();
        let smapi_info = detect_smapi_info(&config.mods_dir);
        let browsers = detect_browsers();
        let lang = config.language.clone();
        let extra_backup_text = config.extra_backup_items.join(", ");

        let mut app = Self {
            config,
            entries: Vec::new(),
            smapi_info,
            browsers,
            new_mod_input: String::new(),
            status_text: tr(&lang, "ready").to_string(),
            status_color: None,
            log_visible: false,
            unread_alert: false,
            logs: Vec::new(),
            busy: false,
            progress: 0.0,
            show_progress: false,
            cancel: Arc::new(AtomicBool::new(false)),
            tx,
            rx,
            settings_open: false,
            settings_tab: SettingsTab::General,
            extra_backup_text,
            backups_cache: Vec::new(),
            adult_checking: false,
            adult_note: None,
            smapi_checking: false,
            smapi_status_note: None,
            discover: DiscoverState::default(),
            reqs: RequirementsModal::default(),
            confirm: ConfirmModal {
                open: false,
                keys: Vec::new(),
            },
            last_title_lang: lang,
        };
        app.trigger_scan();
        app
    }

    fn lang(&self) -> &str {
        if self.config.language == "en" {
            "en"
        } else {
            "tr"
        }
    }

    fn theme(&self) -> &'static Theme {
        get_theme(&self.config.theme)
    }

    fn push_log(&mut self, level: LogLevel, msg: String) {
        let ts = Local::now().format("%H:%M:%S").to_string();
        let t = self.theme();
        self.status_color = Some(match level {
            LogLevel::Warning => t.log_warning,
            LogLevel::Error => t.log_error,
            LogLevel::Success => t.log_success,
            LogLevel::Info => t.text_muted,
        });
        let short = if msg.chars().count() > 92 {
            let s: String = msg.chars().take(89).collect();
            format!("{s}...")
        } else {
            msg.clone()
        };
        self.status_text = short;
        if matches!(level, LogLevel::Warning | LogLevel::Error) && !self.log_visible {
            self.unread_alert = true;
        }
        self.logs.push((ts, level, msg));
    }

    fn drain_messages(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                WorkerMsg::Log(lvl, txt) => self.push_log(lvl, txt),
                WorkerMsg::Progress(p, txt) => {
                    self.progress = p.clamp(0.0, 1.0);
                    self.status_text = txt;
                }
                WorkerMsg::ScanDone(scanned) => {
                    let pending_new: Vec<ModEntry> = self
                        .entries
                        .iter()
                        .filter(|e| e.is_new_mod && e.status != ModStatus::Installed)
                        .cloned()
                        .collect();
                    let existing_keys: HashSet<String> =
                        scanned.iter().map(|e| e.key.clone()).collect();
                    let mut merged = scanned;
                    for p in pending_new {
                        if !existing_keys.contains(&p.key) {
                            merged.insert(0, p);
                        }
                    }
                    self.entries = merged;
                    self.smapi_info = detect_smapi_info(&self.config.mods_dir);
                }
                WorkerMsg::EntryUpdate {
                    key,
                    status,
                    remote_version,
                    remote_file,
                    local_version,
                    display_name,
                    message,
                    selected,
                    is_new_mod,
                } => {
                    if let Some(e) = self.entries.iter_mut().find(|x| x.key == key) {
                        e.status = status;
                        if let Some(rv) = remote_version {
                            e.remote_version = rv;
                        }
                        if let Some(rf) = remote_file {
                            e.remote_file = Some(rf);
                        }
                        if let Some(lv) = local_version {
                            e.local_version = lv;
                        }
                        if let Some(dn) = display_name {
                            e.display_name = dn;
                        }
                        e.message = message;
                        if let Some(sel) = selected {
                            e.selected = sel;
                        }
                        if let Some(is_new) = is_new_mod {
                            e.is_new_mod = is_new;
                        }
                    }
                }
                WorkerMsg::AddedMod(new_entry) => {
                    if let Some(existing) =
                        self.entries.iter_mut().find(|x| x.key == new_entry.key)
                    {
                        existing.selected = true;
                        if existing.remote_version.is_empty() {
                            existing.remote_version = new_entry.remote_version;
                        }
                        if matches!(
                            existing.status,
                            ModStatus::Scanned | ModStatus::UpToDate | ModStatus::Error
                        ) {
                            existing.status = ModStatus::Queued;
                        }
                    } else {
                        self.entries.insert(0, new_entry);
                    }
                }
                WorkerMsg::TaskFinished => {
                    self.busy = false;
                    self.show_progress = false;
                    self.cancel.store(false, Ordering::Relaxed);
                    self.smapi_info = detect_smapi_info(&self.config.mods_dir);
                }
                WorkerMsg::SearchDone {
                    token,
                    items,
                    total,
                    error,
                } => {
                    if token == self.discover.token {
                        self.discover.loading = false;
                        self.discover.items = items;
                        self.discover.total = total;
                        self.discover.error = error;
                    }
                }
                WorkerMsg::ReqsChecked {
                    selected_keys,
                    missing,
                    smapi_warn,
                } => {
                    if missing.is_empty() && smapi_warn.is_none() {
                        self.confirm = ConfirmModal {
                            open: true,
                            keys: selected_keys,
                        };
                    } else {
                        self.reqs = RequirementsModal {
                            open: true,
                            target_keys: selected_keys,
                            missing: missing.into_iter().map(|m| (true, m)).collect(),
                            smapi_warn,
                        };
                    }
                }
                WorkerMsg::AdultChecked(res) => {
                    self.adult_checking = false;
                    let t = self.theme();
                    match res {
                        Some(enabled) => {
                            self.config.show_adult_content = enabled;
                            self.config.adult_content_verified_at =
                                Local::now().format("%Y-%m-%d %H:%M").to_string();
                            let _ = self.config.save();
                            let lbl = if enabled {
                                tr(self.lang(), "adult_on").to_string()
                            } else {
                                tr(self.lang(), "adult_off").to_string()
                            };
                            self.adult_note = Some((
                                if enabled { t.log_success } else { t.text_muted },
                                lbl,
                            ));
                        }
                        None => {
                            self.adult_note = Some((
                                t.log_warning,
                                if self.lang() == "en" {
                                    "Could not verify (sign in via Nexus Login first). 18+ stays hidden.".into()
                                } else {
                                    "Kontrol edilemedi (önce Nexus Giriş yapın). 18+ gizli kaldı.".into()
                                },
                            ));
                        }
                    }
                }
                WorkerMsg::SmapiChecked {
                    info,
                    latest,
                    has_update,
                } => {
                    self.smapi_checking = false;
                    self.smapi_info = info.clone();
                    let t = self.theme();
                    let note = if !info.installed {
                        (
                            t.log_warning,
                            if self.lang() == "en" {
                                format!("SMAPI not installed! Latest: {latest}")
                            } else {
                                format!("SMAPI kurulu değil! En güncel: {latest}")
                            },
                        )
                    } else if has_update {
                        (
                            t.accent,
                            format!("{} → {latest} (smapi.io)", info.version),
                        )
                    } else {
                        (
                            t.log_success,
                            format!("SMAPI {} (✓)", info.version),
                        )
                    };
                    self.smapi_status_note = Some(note);
                }
                WorkerMsg::PackImported(n) => {
                    self.push_log(
                        LogLevel::Success,
                        if self.lang() == "en" {
                            format!("{n} new mod(s) added to queue from pack.")
                        } else {
                            format!("Mod paketinden {n} yeni mod kuyruğa eklendi.")
                        },
                    );
                }
            }
        }
    }

    fn trigger_scan(&mut self) {
        let mods_dir = self.config.mods_dir.clone();
        let tx = self.tx.clone();
        if mods_dir.trim().is_empty() {
            self.push_log(LogLevel::Error, "Mods klasörü seçilmemiş.".into());
            return;
        }
        thread::spawn(move || {
            match scan_mods_folder(Path::new(&mods_dir), true) {
                Ok(local) => {
                    let count = local.len();
                    let entries = build_mod_entries(local);
                    let nexus_count = entries.iter().filter(|e| e.nexus_id.is_some()).count();
                    let _ = tx.send(WorkerMsg::ScanDone(entries));
                    let _ = tx.send(WorkerMsg::Log(
                        LogLevel::Success,
                        format!("Tarama tamamlandı: {count} klasör ({nexus_count} Nexus grubu)."),
                    ));
                }
                Err(e) => {
                    let _ = tx.send(WorkerMsg::Log(LogLevel::Error, e));
                }
            }
        });
    }

    fn trigger_check_updates(&mut self) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.show_progress = true;
        self.progress = 0.0;
        self.cancel.store(false, Ordering::Relaxed);

        let mods_dir = self.config.mods_dir.clone();
        let pending_new: Vec<ModEntry> = self
            .entries
            .iter()
            .filter(|e| e.is_new_mod && e.status != ModStatus::Installed)
            .cloned()
            .collect();
        let cancel = self.cancel.clone();
        let tx = self.tx.clone();

        thread::spawn(move || {
            let mut entries = scan_mods_folder(Path::new(&mods_dir), true)
                .map(build_mod_entries)
                .unwrap_or_default();
            let existing_keys: HashSet<String> = entries.iter().map(|e| e.key.clone()).collect();
            for p in pending_new {
                if !existing_keys.contains(&p.key) {
                    entries.insert(0, p);
                }
            }
            let _ = tx.send(WorkerMsg::ScanDone(entries.clone()));

            let targets: Vec<ModEntry> = entries
                .into_iter()
                .filter(|e| e.nexus_id.is_some())
                .collect();
            let total = targets.len();
            if total == 0 {
                let _ = tx.send(WorkerMsg::Log(
                    LogLevel::Warning,
                    "Kontrol edilecek Nexus bağlantılı mod yok.".into(),
                ));
                let _ = tx.send(WorkerMsg::TaskFinished);
                return;
            }

            let mut up_to_date = 0usize;
            let mut updates = 0usize;
            let mut errors = 0usize;

            for (i, entry) in targets.iter().enumerate() {
                if cancel.load(Ordering::Relaxed) {
                    let _ = tx.send(WorkerMsg::Log(
                        LogLevel::Warning,
                        "Kontrol iptal edildi.".into(),
                    ));
                    break;
                }
                let Some(nid) = entry.nexus_id else { continue };
                let _ = tx.send(WorkerMsg::Progress(
                    i as f32 / total as f32,
                    format!("({}/{total}) {}", i + 1, entry.display_name),
                ));
                let _ = tx.send(WorkerMsg::EntryUpdate {
                    key: entry.key.clone(),
                    status: ModStatus::Checking,
                    remote_version: None,
                    remote_file: None,
                    local_version: None,
                    display_name: None,
                    message: String::new(),
                    selected: None,
                    is_new_mod: None,
                });

                match get_main_files(nid) {
                    Ok(files) => {
                        let best = pick_best_main_file(
                            &files,
                            if entry.is_new_mod {
                                ""
                            } else {
                                &entry.display_name
                            },
                        );
                        if let Some(rf) = best {
                            if entry.is_new_mod {
                                let _ = tx.send(WorkerMsg::EntryUpdate {
                                    key: entry.key.clone(),
                                    status: ModStatus::Queued,
                                    remote_version: Some(rf.version.clone()),
                                    remote_file: Some(rf),
                                    local_version: None,
                                    display_name: None,
                                    message: String::new(),
                                    selected: Some(true),
                                    is_new_mod: None,
                                });
                            } else if is_newer_version(&rf.version, &entry.local_version) {
                                updates += 1;
                                let _ = tx.send(WorkerMsg::Log(
                                    LogLevel::Success,
                                    format!(
                                        "[GÜNCELLEME] {}: {} → {}",
                                        entry.display_name, entry.local_version, rf.version
                                    ),
                                ));
                                let _ = tx.send(WorkerMsg::EntryUpdate {
                                    key: entry.key.clone(),
                                    status: ModStatus::UpdateAvailable,
                                    remote_version: Some(rf.version.clone()),
                                    remote_file: Some(rf),
                                    local_version: None,
                                    display_name: None,
                                    message: String::new(),
                                    selected: Some(true),
                                    is_new_mod: None,
                                });
                            } else {
                                up_to_date += 1;
                                let _ = tx.send(WorkerMsg::EntryUpdate {
                                    key: entry.key.clone(),
                                    status: ModStatus::UpToDate,
                                    remote_version: Some(rf.version.clone()),
                                    remote_file: Some(rf),
                                    local_version: None,
                                    display_name: None,
                                    message: String::new(),
                                    selected: Some(false),
                                    is_new_mod: None,
                                });
                            }
                        } else {
                            errors += 1;
                            let _ = tx.send(WorkerMsg::EntryUpdate {
                                key: entry.key.clone(),
                                status: ModStatus::Error,
                                remote_version: None,
                                remote_file: None,
                                local_version: None,
                                display_name: None,
                                message: "Main File bulunamadı".into(),
                                selected: Some(false),
                                is_new_mod: None,
                            });
                        }
                    }
                    Err(err) => {
                        errors += 1;
                        let _ = tx.send(WorkerMsg::EntryUpdate {
                            key: entry.key.clone(),
                            status: ModStatus::Error,
                            remote_version: None,
                            remote_file: None,
                            local_version: None,
                            display_name: None,
                            message: err,
                            selected: Some(false),
                            is_new_mod: None,
                        });
                    }
                }
                let _ = tx.send(WorkerMsg::Progress(
                    (i + 1) as f32 / total as f32,
                    format!("({}/{total}) {}", i + 1, entry.display_name),
                ));
            }

            let _ = tx.send(WorkerMsg::Log(
                LogLevel::Info,
                format!("Kontrol bitti — Güncel: {up_to_date} | Güncelleme: {updates} | Hata: {errors}"),
            ));
            let _ = tx.send(WorkerMsg::TaskFinished);
        });
    }

    fn trigger_add_input(&mut self) {
        let raw = self.new_mod_input.trim().to_string();
        if raw.is_empty() {
            self.open_discover();
            return;
        }
        self.new_mod_input.clear();
        let Some(nid) = parse_nexus_mod_id(&raw) else {
            self.push_log(
                LogLevel::Error,
                format!("Geçersiz Nexus ID veya URL: '{raw}'"),
            );
            return;
        };
        let allow_adult = self.config.show_adult_content;
        let tx = self.tx.clone();
        self.push_log(LogLevel::Info, format!("Nexus #{nid} bilgisi alınıyor..."));
        thread::spawn(move || {
            match get_mod_by_id(nid) {
                Ok(Some(sum)) => {
                    if sum.adult_content && !allow_adult {
                        let _ = tx.send(WorkerMsg::Log(
                            LogLevel::Warning,
                            format!(
                                "{} (#{nid}) +18 olarak işaretli. Hesabınızda +18 izni doğrulanmadı.",
                                sum.name
                            ),
                        ));
                        return;
                    }
                    let entry = summary_to_entry(&sum);
                    let _ = tx.send(WorkerMsg::AddedMod(entry));
                    let _ = tx.send(WorkerMsg::Log(
                        LogLevel::Success,
                        format!("Kuyruğa eklendi: {} v{}", sum.name, sum.version),
                    ));
                }
                _ => {
                    let entry = ModEntry {
                        key: format!("nexus:{nid}"),
                        display_name: format!("Nexus Mod #{nid}"),
                        nexus_id: Some(nid),
                        local_mods: Vec::new(),
                        local_version: "-".into(),
                        remote_version: String::new(),
                        remote_file: None,
                        status: ModStatus::NewMod,
                        message: String::new(),
                        selected: true,
                        is_new_mod: true,
                        enabled: true,
                    };
                    let _ = tx.send(WorkerMsg::AddedMod(entry));
                }
            }
        });
    }

    fn trigger_install_with_req_check(&mut self, keys: Vec<String>) {
        if keys.is_empty() || self.busy {
            return;
        }
        let targets: Vec<ModEntry> = self
            .entries
            .iter()
            .filter(|e| keys.contains(&e.key) && e.nexus_id.is_some())
            .cloned()
            .collect();
        if targets.is_empty() {
            return;
        }
        let installed_ids: HashSet<u64> = self
            .entries
            .iter()
            .filter(|e| !e.is_new_mod)
            .filter_map(|e| e.nexus_id)
            .collect();
        let selected_ids: HashSet<u64> = targets.iter().filter_map(|e| e.nexus_id).collect();
        let smapi_installed = self.smapi_info.installed;
        let tx = self.tx.clone();
        self.status_text = if self.lang() == "en" {
            "Checking required mods...".into()
        } else {
            "Gerekli önkoşul modları kontrol ediliyor...".into()
        };

        thread::spawn(move || {
            let mut missing_map: BTreeMap<u64, MissingRequirement> = BTreeMap::new();
            let mut smapi_needed_by: Vec<String> = Vec::new();

            for entry in &targets {
                let Some(nid) = entry.nexus_id else { continue };
                if let Ok(reqs) = get_mod_requirements(nid) {
                    for r in reqs {
                        if r.is_smapi() {
                            if !smapi_installed && !smapi_needed_by.contains(&entry.display_name) {
                                smapi_needed_by.push(entry.display_name.clone());
                            }
                            continue;
                        }
                        if installed_ids.contains(&r.mod_id) || selected_ids.contains(&r.mod_id) {
                            continue;
                        }
                        missing_map
                            .entry(r.mod_id)
                            .and_modify(|m| {
                                if !m.needed_by.contains(&entry.display_name) {
                                    m.needed_by.push(entry.display_name.clone());
                                }
                            })
                            .or_insert_with(|| MissingRequirement {
                                summary: get_mod_by_id(r.mod_id).ok().flatten(),
                                requirement: r,
                                needed_by: vec![entry.display_name.clone()],
                            });
                    }
                }
            }

            let smapi_warn = if smapi_needed_by.is_empty() {
                None
            } else {
                Some(SmapiWarning {
                    needed_by: smapi_needed_by,
                })
            };

            let _ = tx.send(WorkerMsg::ReqsChecked {
                selected_keys: keys,
                missing: missing_map.into_values().collect(),
                smapi_warn,
            });
        });
    }

    fn start_install(&mut self, keys: Vec<String>) {
        if self.busy || keys.is_empty() {
            return;
        }
        let ordered: Vec<ModEntry> = keys
            .iter()
            .filter_map(|k| self.entries.iter().find(|e| &e.key == k && e.nexus_id.is_some()).cloned())
            .collect();
        if ordered.is_empty() {
            return;
        }

        self.busy = true;
        self.show_progress = true;
        self.progress = 0.0;
        self.cancel.store(false, Ordering::Relaxed);

        let cfg = self.config.clone();
        let cancel = self.cancel.clone();
        let tx = self.tx.clone();

        thread::spawn(move || {
            let total = ordered.len();
            for (i, entry) in ordered.iter().enumerate() {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let Some(nid) = entry.nexus_id else { continue };
                let _ = tx.send(WorkerMsg::Progress(
                    i as f32 / total as f32,
                    format!("({}/{total}) {}", i + 1, entry.display_name),
                ));
                let _ = tx.send(WorkerMsg::EntryUpdate {
                    key: entry.key.clone(),
                    status: ModStatus::Downloading,
                    remote_version: None,
                    remote_file: None,
                    local_version: None,
                    display_name: None,
                    message: String::new(),
                    selected: None,
                    is_new_mod: None,
                });

                let target_file = entry.remote_file.clone().or_else(|| {
                    get_main_files(nid)
                        .ok()
                        .and_then(|f| pick_best_main_file(&f, &entry.display_name))
                });

                let tx_dl = tx.clone();
                let dl = download_nexus_mod(
                    &cfg,
                    nid,
                    target_file.as_ref(),
                    cancel.clone(),
                    move |lvl, msg| {
                        let _ = tx_dl.send(WorkerMsg::Log(lvl, msg));
                    },
                );

                match dl {
                    Ok(archive) => {
                        let _ = tx.send(WorkerMsg::EntryUpdate {
                            key: entry.key.clone(),
                            status: ModStatus::Installing,
                            remote_version: None,
                            remote_file: None,
                            local_version: None,
                            display_name: None,
                            message: String::new(),
                            selected: None,
                            is_new_mod: None,
                        });
                        let tx_in = tx.clone();
                        let res = install_mod_archive(&archive, &cfg, move |lvl, msg| {
                            let _ = tx_in.send(WorkerMsg::Log(lvl, msg));
                        });
                        if res.success {
                            let new_status = if entry.is_new_mod && res.updated_mods.is_empty() {
                                ModStatus::Installed
                            } else {
                                ModStatus::Updated
                            };
                            let ver = target_file
                                .as_ref()
                                .map(|f| f.version.clone())
                                .filter(|v| !v.is_empty())
                                .or_else(|| {
                                    (!entry.remote_version.is_empty())
                                        .then(|| entry.remote_version.clone())
                                });
                            let _ = tx.send(WorkerMsg::EntryUpdate {
                                key: entry.key.clone(),
                                status: new_status,
                                remote_version: ver.clone(),
                                remote_file: None,
                                local_version: ver,
                                display_name: None,
                                message: res.message,
                                selected: Some(false),
                                is_new_mod: Some(false),
                            });
                        } else {
                            let _ = tx.send(WorkerMsg::EntryUpdate {
                                key: entry.key.clone(),
                                status: ModStatus::Error,
                                remote_version: None,
                                remote_file: None,
                                local_version: None,
                                display_name: None,
                                message: res.error.unwrap_or_else(|| "Kurulum hatası".into()),
                                selected: Some(false),
                                is_new_mod: None,
                            });
                        }
                    }
                    Err(err) => {
                        let _ = tx.send(WorkerMsg::Log(LogLevel::Error, err.clone()));
                        let _ = tx.send(WorkerMsg::EntryUpdate {
                            key: entry.key.clone(),
                            status: ModStatus::Error,
                            remote_version: None,
                            remote_file: None,
                            local_version: None,
                            display_name: None,
                            message: err,
                            selected: Some(false),
                            is_new_mod: None,
                        });
                    }
                }
                let _ = tx.send(WorkerMsg::Progress(
                    (i + 1) as f32 / total as f32,
                    format!("({}/{total}) {}", i + 1, entry.display_name),
                ));
            }
            let _ = tx.send(WorkerMsg::TaskFinished);
        });
    }

    fn trigger_login(&mut self) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.show_progress = false;
        self.cancel.store(false, Ordering::Relaxed);
        let cfg = self.config.clone();
        let cancel = self.cancel.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let tx2 = tx.clone();
            open_login_browser(&cfg, cancel, move |lvl, msg| {
                let _ = tx2.send(WorkerMsg::Log(lvl, msg));
            });
            let _ = tx.send(WorkerMsg::TaskFinished);
        });
    }

    fn open_discover(&mut self) {
        self.discover.open = true;
        if self.discover.items.is_empty() && !self.discover.loading {
            self.run_discover_search(true);
        }
    }

    fn run_discover_search(&mut self, reset_offset: bool) {
        if reset_offset {
            self.discover.offset = 0;
        }
        self.discover.token += 1;
        let token = self.discover.token;
        self.discover.loading = true;
        self.discover.error = None;
        let query = self.discover.query.clone();
        let sort = match self.discover.sort_idx {
            1 => "downloads",
            2 => "updatedAt",
            3 => "createdAt",
            _ => "endorsements",
        }
        .to_string();
        let offset = self.discover.offset;
        let hide_adult = !self.config.show_adult_content;
        let tx = self.tx.clone();

        thread::spawn(move || match search_mods(&query, &sort, 16, offset, hide_adult) {
            Ok((items, total)) => {
                let _ = tx.send(WorkerMsg::SearchDone {
                    token,
                    items,
                    total,
                    error: None,
                });
            }
            Err(e) => {
                let _ = tx.send(WorkerMsg::SearchDone {
                    token,
                    items: Vec::new(),
                    total: 0,
                    error: Some(e),
                });
            }
        });
    }

    fn selected_or_pending_keys(&self) -> Vec<String> {
        let sel: Vec<String> = self
            .entries
            .iter()
            .filter(|e| e.selected && e.nexus_id.is_some())
            .map(|e| e.key.clone())
            .collect();
        if !sel.is_empty() {
            return sel;
        }
        self.entries
            .iter()
            .filter(|e| {
                e.nexus_id.is_some()
                    && matches!(
                        e.status,
                        ModStatus::UpdateAvailable | ModStatus::Queued | ModStatus::NewMod
                    )
            })
            .map(|e| e.key.clone())
            .collect()
    }

    fn header_subtitle(&self) -> String {
        let lang = self.lang();
        let total = self.entries.len();
        let updates = self
            .entries
            .iter()
            .filter(|e| e.status == ModStatus::UpdateAvailable)
            .count();
        let queued = self
            .entries
            .iter()
            .filter(|e| matches!(e.status, ModStatus::Queued | ModStatus::NewMod))
            .count();
        let mut parts = Vec::new();
        if total == 0 {
            parts.push(tr(lang, "no_mods").to_string());
        } else {
            parts.push(if lang == "en" {
                format!("{total} mods")
            } else {
                format!("{total} mod")
            });
        }
        if updates > 0 {
            parts.push(if lang == "en" {
                format!("{updates} updates")
            } else {
                format!("{updates} güncelleme")
            });
        } else if queued > 0 {
            parts.push(if lang == "en" {
                format!("{queued} queued")
            } else {
                format!("{queued} kuyrukta")
            });
        }
        if self.smapi_info.installed {
            if self.smapi_info.version.is_empty() {
                parts.push("SMAPI".to_string());
            } else {
                parts.push(format!("SMAPI {}", self.smapi_info.version));
            }
        } else {
            parts.push(tr(lang, "smapi_missing").to_string());
        }
        parts.push(self.config.browser_short_name());
        parts.join("  •  ")
    }

    fn paint_header(&mut self, ui: &mut egui::Ui) {
        let t = self.theme();
        let lang = self.lang().to_string();
        let h = 92.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), egui::Sense::hover());
        let p = ui.painter_at(rect);

        // Gökyüzü gradyanı
        let steps = 26;
        for i in 0..steps {
            let y0 = rect.top() + h * (i as f32 / steps as f32);
            let y1 = rect.top() + h * ((i + 1) as f32 / steps as f32) + 1.0;
            let col = lerp_color(t.sky_top, t.sky_bottom, i as f32 / (steps - 1) as f32);
            p.rect_filled(Rect::from_min_max(Pos2::new(rect.left(), y0), Pos2::new(rect.right(), y1)), 0.0, col);
        }

        // Mevsimsel gökyüzü motifleri
        let dots = [
            (0.09, 18.0, 1.5),
            (0.18, 30.0, 1.1),
            (0.30, 15.0, 1.7),
            (0.41, 26.0, 1.1),
            (0.51, 13.0, 1.3),
            (0.60, 29.0, 1.6),
            (0.72, 18.0, 1.2),
            (0.83, 14.0, 1.3),
            (0.93, 24.0, 1.5),
        ];
        if t.motif == "day" {
            for (rx, y, cw) in [(0.34, 22.0, 38.0), (0.60, 17.0, 46.0), (0.81, 26.0, 34.0)] {
                let cx = rect.left() + rect.width() * rx;
                p.circle_filled(Pos2::new(cx, rect.top() + y), cw * 0.25, t.celestial_alt);
                p.circle_filled(Pos2::new(cx - cw * 0.18, rect.top() + y + 3.0), cw * 0.19, t.celestial_alt);
                p.circle_filled(Pos2::new(cx + cw * 0.18, rect.top() + y + 3.0), cw * 0.18, t.celestial_alt);
            }
        } else {
            for (idx, (rx, y, r)) in dots.iter().enumerate() {
                let col = if idx % 2 == 0 {
                    t.celestial
                } else {
                    t.celestial_alt
                };
                p.circle_filled(Pos2::new(rect.left() + rect.width() * rx, rect.top() + y), *r, col);
            }
        }

        // Yumuşak alt tepe şeridi
        p.rect_filled(
            Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 12.0), rect.max),
            0.0,
            t.hill_front,
        );
        p.line_segment(
            [Pos2::new(rect.left(), rect.bottom() - 1.0), Pos2::new(rect.right(), rect.bottom() - 1.0)],
            Stroke::new(1.0_f32, t.wood),
        );

        // Sol altın yıldız amblemi
        let cx = rect.left() + 34.0;
        let cy = rect.top() + 42.0;
        if t.motif == "day" {
            p.circle_filled(Pos2::new(cx, cy), 10.0, t.celestial);
        } else {
            let star = vec![
                Pos2::new(cx, cy - 11.0),
                Pos2::new(cx + 3.2, cy - 3.2),
                Pos2::new(cx + 11.0, cy),
                Pos2::new(cx + 3.2, cy + 3.2),
                Pos2::new(cx, cy + 11.0),
                Pos2::new(cx - 3.2, cy + 3.2),
                Pos2::new(cx - 11.0, cy),
                Pos2::new(cx - 3.2, cy - 3.2),
            ];
            p.add(egui::Shape::convex_polygon(star, t.celestial, Stroke::new(1.0_f32, t.celestial_alt)));
        }

        p.text(
            Pos2::new(rect.left() + 58.0, rect.top() + 33.0),
            Align2::LEFT_CENTER,
            tr(&lang, "app_title"),
            egui::FontId::proportional(23.0),
            t.text,
        );
        p.text(
            Pos2::new(rect.left() + 59.0, rect.top() + 59.0),
            Align2::LEFT_CENTER,
            self.header_subtitle(),
            egui::FontId::proportional(12.5),
            t.text_muted,
        );

        // Sağ header butonları
        let btn_rect = Rect::from_min_max(
            Pos2::new(rect.right() - 415.0, rect.top() + 26.0),
            Pos2::new(rect.right() - 16.0, rect.top() + 62.0),
        );
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(btn_rect), |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if styled_btn(ui, tr(&lang, "settings"), t.surface_alt, t.text, t.border, true).clicked() {
                    self.backups_cache = list_backups(&self.config.backups_dir);
                    self.settings_open = true;
                }
                if styled_btn(ui, tr(&lang, "login"), t.wood, Color32::WHITE, t.accent_dim, !self.busy).clicked() {
                    self.trigger_login();
                }
                let t_short = theme_label(&lang, t.key)
                    .split_whitespace()
                    .next()
                    .unwrap_or("Theme");
                let theme_btn_txt = format!("{}: {}", tr(&lang, "theme"), t_short);
                if styled_btn(ui, &theme_btn_txt, t.surface_alt, t.text, t.border, !self.busy).clicked() {
                    self.config.theme = next_theme_key(&self.config.theme).to_string();
                    let _ = self.config.save();
                    apply_visuals(ui.ctx(), self.theme());
                }
                if styled_btn(ui, tr(&lang, "play"), t.green, Color32::WHITE, t.green, true).clicked() {
                    match launch_stardew_game(&self.config.mods_dir) {
                        Ok(msg) => self.push_log(LogLevel::Success, msg),
                        Err(err) => self.push_log(LogLevel::Error, err),
                    }
                }
            });
        });
    }

    fn draw_discover_modal(&mut self, ctx: &egui::Context) {
        if !self.discover.open {
            return;
        }
        let t = self.theme();
        let lang = self.lang().to_string();
        let mut open = self.discover.open;
        let mut trigger_search = false;
        let mut to_add: Option<NexusModSummary> = None;
        let mut to_install: Option<NexusModSummary> = None;

        egui::Window::new(tr(&lang, "discover_title"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([790.0, 560.0])
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.discover.query)
                            .desired_width(ui.available_width() - 255.0)
                            .hint_text(tr(&lang, "placeholder_search")),
                    );
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        trigger_search = true;
                    }
                    let sorts = [
                        tr(&lang, "sort_popular"),
                        tr(&lang, "sort_downloads"),
                        tr(&lang, "sort_updated"),
                        tr(&lang, "sort_newest"),
                    ];
                    let prev_sort = self.discover.sort_idx;
                    egui::ComboBox::from_id_salt("discover_sort")
                        .selected_text(sorts[self.discover.sort_idx])
                        .show_ui(ui, |ui| {
                            for (idx, s) in sorts.iter().enumerate() {
                                ui.selectable_value(&mut self.discover.sort_idx, idx, *s);
                            }
                        });
                    if prev_sort != self.discover.sort_idx {
                        trigger_search = true;
                    }
                    if styled_btn(ui, tr(&lang, "search"), t.blue, Color32::WHITE, t.blue, !self.discover.loading).clicked() {
                        trigger_search = true;
                    }
                });

                ui.add_space(6.0);
                let items = self.discover.items.clone();
                egui::ScrollArea::vertical()
                    .max_height(430.0)
                    .show(ui, |ui| {
                        if self.discover.loading {
                            ui.centered_and_justified(|ui| {
                                ui.label(RichText::new("Nexus Mods...").color(t.text_muted));
                            });
                            return;
                        }
                        if let Some(ref err) = self.discover.error {
                            ui.label(RichText::new(err).color(t.log_error));
                            return;
                        }
                        for mod_item in &items {
                            egui::Frame::none()
                                .fill(t.surface_alt)
                                .stroke(Stroke::new(1.0_f32, t.border))
                                .rounding(Rounding::same(9.0))
                                .inner_margin(egui::Margin::same(10.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            ui.set_max_width(ui.available_width() - 210.0);
                                            ui.horizontal(|ui| {
                                                ui.label(RichText::new(&mod_item.name).strong().size(14.0).color(t.text));
                                                if mod_item.adult_content {
                                                    egui::Frame::none()
                                                        .fill(t.danger)
                                                        .rounding(Rounding::same(5.0))
                                                        .inner_margin(egui::Margin::symmetric(5.0, 1.0))
                                                        .show(ui, |ui| {
                                                            ui.label(RichText::new("18+").size(10.0).strong().color(Color32::WHITE));
                                                        });
                                                }
                                            });
                                            let meta = format!(
                                                "{}  •  v{}  •  {} ❤  •  {} ⬇",
                                                mod_item.author,
                                                mod_item.version,
                                                format_count(mod_item.endorsements),
                                                format_count(mod_item.downloads)
                                            );
                                            ui.label(RichText::new(meta).size(11.5).color(t.accent));
                                            if !mod_item.summary.is_empty() {
                                                let s: String = mod_item.summary.chars().take(105).collect();
                                                ui.label(RichText::new(s).size(11.5).color(t.text_muted));
                                            }
                                        });

                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            let existing = self
                                                .entries
                                                .iter()
                                                .find(|e| e.nexus_id == Some(mod_item.mod_id));
                                            if let Some(ex) = existing {
                                                if !ex.is_new_mod
                                                    && !matches!(ex.status, ModStatus::UpdateAvailable | ModStatus::Queued)
                                                {
                                                    let (bg, fg) = t.pill_colors("UP_TO_DATE");
                                                    pill(ui, tr(&lang, "installed_pill"), bg, fg);
                                                } else {
                                                    let (bg, fg) = t.pill_colors("QUEUED");
                                                    pill(ui, tr(&lang, "queued_pill"), bg, fg);
                                                }
                                            } else {
                                                if styled_btn(ui, tr(&lang, "install"), t.green, Color32::WHITE, t.green, true).clicked() {
                                                    to_install = Some(mod_item.clone());
                                                }
                                                if styled_btn(ui, tr(&lang, "add"), t.wood, Color32::WHITE, t.wood, true).clicked() {
                                                    to_add = Some(mod_item.clone());
                                                }
                                            }
                                            if ui.small_button(format!("#{}", mod_item.mod_id)).clicked() {
                                                let _ = webbrowser::open(&mod_item.files_url());
                                            }
                                        });
                                    });
                                });
                            ui.add_space(4.0);
                        }
                    });

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let adult_tag = tr(
                        &lang,
                        if self.config.show_adult_content {
                            "adult_badge_on"
                        } else {
                            "adult_badge_off"
                        },
                    );
                    let start = if self.discover.items.is_empty() {
                        0
                    } else {
                        self.discover.offset + 1
                    };
                    let end = self.discover.offset + self.discover.items.len() as u32;
                    ui.label(
                        RichText::new(format!(
                            "{start}–{end} / {}  •  {adult_tag}",
                            format_count(self.discover.total)
                        ))
                        .size(11.5)
                        .color(t.text_muted),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let can_next = (end as u64) < self.discover.total && !self.discover.loading;
                        if ui.add_enabled(can_next, egui::Button::new(tr(&lang, "next"))).clicked() {
                            self.discover.offset += 16;
                            self.run_discover_search(false);
                        }
                        let can_prev = self.discover.offset > 0 && !self.discover.loading;
                        if ui.add_enabled(can_prev, egui::Button::new(tr(&lang, "prev"))).clicked() {
                            self.discover.offset = self.discover.offset.saturating_sub(16);
                            self.run_discover_search(false);
                        }
                    });
                });
            });

        self.discover.open = open;
        if trigger_search {
            self.run_discover_search(true);
        }
        if let Some(m) = to_add {
            let entry = summary_to_entry(&m);
            let _ = self.tx.send(WorkerMsg::AddedMod(entry));
        }
        if let Some(m) = to_install {
            let entry = summary_to_entry(&m);
            let key = entry.key.clone();
            if !self.entries.iter().any(|e| e.key == key) {
                self.entries.insert(0, entry);
            }
            self.discover.open = false;
            self.trigger_install_with_req_check(vec![key]);
        }
    }

    fn draw_requirements_modal(&mut self, ctx: &egui::Context) {
        if !self.reqs.open {
            return;
        }
        let t = self.theme();
        let lang = self.lang().to_string();
        let mut close_only = false;
        let mut install_only = false;
        let mut install_with = false;

        egui::Window::new(tr(&lang, "req_title"))
            .collapsible(false)
            .resizable(false)
            .default_width(540.0)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(RichText::new(tr(&lang, "req_head")).size(16.0).strong().color(t.accent));
                ui.label(RichText::new(tr(&lang, "req_sub")).size(12.0).color(t.text_muted));
                ui.add_space(8.0);

                if let Some(ref sw) = self.reqs.smapi_warn {
                    egui::Frame::none()
                        .fill(if t.dark_mode { Color32::from_rgb(89, 58, 30) } else { Color32::from_rgb(252, 231, 195) })
                        .stroke(Stroke::new(1.0_f32, t.accent_dim))
                        .rounding(Rounding::same(8.0))
                        .inner_margin(egui::Margin::same(10.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(tr(&lang, "req_smapi_title")).strong().color(t.text));
                                    ui.label(RichText::new(format!("{} ({})", tr(&lang, "req_smapi_sub"), sw.needed_by.join(", "))).size(11.5).color(t.text_muted));
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if styled_btn(ui, "smapi.io", t.wood, Color32::WHITE, t.wood, true).clicked() {
                                        let _ = webbrowser::open("https://smapi.io/");
                                    }
                                });
                            });
                        });
                    ui.add_space(6.0);
                }

                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    for (checked, mr) in &mut self.reqs.missing {
                        egui::Frame::none()
                            .fill(t.surface_alt)
                            .stroke(Stroke::new(1.0_f32, t.border))
                            .rounding(Rounding::same(8.0))
                            .inner_margin(egui::Margin::same(8.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.checkbox(checked, "");
                                    ui.vertical(|ui| {
                                        let name = mr.summary.as_ref().map(|s| s.name.as_str()).unwrap_or(&mr.requirement.mod_name);
                                        let ver = mr.summary.as_ref().map(|s| format!(" v{}", s.version)).unwrap_or_default();
                                        ui.label(RichText::new(format!("{name}{ver}")).strong().color(t.text));
                                        let mut note = mr.needed_by.join(", ");
                                        if !mr.requirement.notes.is_empty() {
                                            note.push_str(&format!("  •  {}", mr.requirement.notes));
                                        }
                                        ui.label(RichText::new(note).size(11.0).color(t.text_muted));
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui.small_button(format!("#{}", mr.requirement.mod_id)).clicked() {
                                            let _ = webbrowser::open(&mr.requirement.files_url());
                                        }
                                    });
                                });
                            });
                        ui.add_space(4.0);
                    }
                });

                ui.add_space(10.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !self.reqs.missing.is_empty()
                        && styled_btn(ui, tr(&lang, "req_add_install"), t.green, Color32::WHITE, t.green, true).clicked()
                    {
                        install_with = true;
                    }
                    if styled_btn(ui, tr(&lang, "req_only_selected"), t.wood, Color32::WHITE, t.wood, true).clicked() {
                        install_only = true;
                    }
                    if ui.button(tr(&lang, "cancel")).clicked() {
                        close_only = true;
                    }
                });
            });

        if close_only {
            self.reqs.open = false;
        } else if install_only {
            let keys = self.reqs.target_keys.clone();
            self.reqs.open = false;
            self.start_install(keys);
        } else if install_with {
            let mut ordered_keys: Vec<String> = Vec::new();
            for (checked, mr) in &self.reqs.missing {
                if !*checked {
                    continue;
                }
                let entry = if let Some(ref s) = mr.summary {
                    summary_to_entry(s)
                } else {
                    ModEntry {
                        key: format!("nexus:{}", mr.requirement.mod_id),
                        display_name: mr.requirement.mod_name.clone(),
                        nexus_id: Some(mr.requirement.mod_id),
                        local_mods: Vec::new(),
                        local_version: "-".into(),
                        remote_version: String::new(),
                        remote_file: None,
                        status: ModStatus::NewMod,
                        message: String::new(),
                        selected: true,
                        is_new_mod: true,
                        enabled: true,
                    }
                };
                if !self.entries.iter().any(|e| e.key == entry.key) {
                    ordered_keys.push(entry.key.clone());
                    self.entries.insert(0, entry);
                } else {
                    ordered_keys.push(entry.key);
                }
            }
            for k in &self.reqs.target_keys {
                if !ordered_keys.contains(k) {
                    ordered_keys.push(k.clone());
                }
            }
            self.reqs.open = false;
            self.start_install(ordered_keys);
        }
    }

    fn draw_confirm_modal(&mut self, ctx: &egui::Context) {
        if !self.confirm.open {
            return;
        }
        let t = self.theme();
        let lang = self.lang().to_string();
        let mut go = false;
        let mut cancel = false;

        egui::Window::new(tr(&lang, "confirm_title"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                let n = self.confirm.keys.len();
                let b = self.config.browser_short_name();
                let body = if lang == "en" {
                    format!("{n} mod(s) will be downloaded and installed via {b}.\nconfig.json and data/ will be backed up and restored.")
                } else {
                    format!("{n} mod {b} üzerinden indirilip kurulacak.\nconfig.json ve data/ dosyalarınız otomatik yedeklenip geri yüklenecektir.")
                };
                ui.label(body);
                ui.add_space(10.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if styled_btn(ui, tr(&lang, "start"), t.green, Color32::WHITE, t.green, true).clicked() {
                        go = true;
                    }
                    if ui.button(tr(&lang, "cancel")).clicked() {
                        cancel = true;
                    }
                });
            });

        if cancel {
            self.confirm.open = false;
        } else if go {
            let keys = self.confirm.keys.clone();
            self.confirm.open = false;
            self.start_install(keys);
        }
    }

    fn draw_settings_modal(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }
        let t = self.theme();
        let lang = self.lang().to_string();
        let mut open = self.settings_open;
        let mut close_clicked = false;
        let mut save_and_close = false;
        let mut restore_target: Option<BackupInfo> = None;
        let mut delete_target: Option<BackupInfo> = None;

        egui::Window::new(tr(&lang, "settings"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_size([560.0, 480.0])
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.settings_tab, SettingsTab::General, tr(&lang, "tab_general"));
                    ui.selectable_value(&mut self.settings_tab, SettingsTab::Backups, tr(&lang, "tab_backups"));
                    ui.selectable_value(&mut self.settings_tab, SettingsTab::Tools, tr(&lang, "tab_tools"));
                });
                ui.separator();

                match self.settings_tab {
                    SettingsTab::General => {
                        // Dil
                        ui.label(RichText::new(tr(&lang, "lbl_language")).strong().color(t.accent));
                        egui::ComboBox::from_id_salt("lang_combo")
                            .selected_text(if self.config.language == "en" { "English" } else { "Türkçe" })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut self.config.language, "tr".into(), "Türkçe");
                                ui.selectable_value(&mut self.config.language, "en".into(), "English");
                            });
                        ui.add_space(8.0);

                        // Tema
                        ui.label(RichText::new(tr(&lang, "lbl_theme")).strong().color(t.accent));
                        let prev_theme = self.config.theme.clone();
                        egui::ComboBox::from_id_salt("theme_combo")
                            .selected_text(theme_label(&lang, &self.config.theme))
                            .show_ui(ui, |ui| {
                                for &k in THEME_ORDER {
                                    ui.selectable_value(&mut self.config.theme, k.into(), theme_label(&lang, k));
                                }
                            });
                        if prev_theme != self.config.theme {
                            apply_visuals(ctx, self.theme());
                        }
                        ui.add_space(8.0);

                        // Mod Klasörü
                        ui.label(RichText::new(tr(&lang, "lbl_mods_dir")).strong().color(t.accent));
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut self.config.mods_dir).desired_width(390.0));
                            if styled_btn(ui, tr(&lang, "browse"), t.wood, Color32::WHITE, t.wood, true).clicked() {
                                if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                    self.config.mods_dir = folder.to_string_lossy().to_string();
                                }
                            }
                        });
                        ui.add_space(8.0);

                        // Tarayıcı
                        ui.label(RichText::new(tr(&lang, "lbl_browser")).strong().color(t.accent));
                        let cur_b = self
                            .browsers
                            .iter()
                            .find(|(_, p)| *p == &self.config.browser_executable)
                            .map(|(n, _)| n.clone())
                            .unwrap_or_else(|| tr(&lang, "browser_auto").to_string());
                        egui::ComboBox::from_id_salt("browser_combo")
                            .selected_text(cur_b)
                            .show_ui(ui, |ui| {
                                for (n, p) in &self.browsers {
                                    ui.selectable_value(&mut self.config.browser_executable, p.clone(), n);
                                }
                                ui.selectable_value(&mut self.config.browser_executable, String::new(), tr(&lang, "browser_auto"));
                            });
                        ui.add_space(10.0);

                        // 18+ filtresi
                        ui.label(RichText::new(tr(&lang, "lbl_adult")).strong().color(t.accent));
                        if let Some((col, ref note)) = self.adult_note {
                            ui.label(RichText::new(note).color(col).size(12.0));
                        } else {
                            let lbl = if self.config.show_adult_content {
                                tr(&lang, "adult_on")
                            } else {
                                tr(&lang, "adult_off")
                            };
                            ui.label(RichText::new(lbl).color(t.text_muted).size(12.0));
                        }
                        if styled_btn(ui, tr(&lang, "btn_check_adult"), t.blue, Color32::WHITE, t.blue, !self.adult_checking).clicked() {
                            self.adult_checking = true;
                            let cfg = self.config.clone();
                            let cancel = self.cancel.clone();
                            let tx = self.tx.clone();
                            thread::spawn(move || {
                                let tx2 = tx.clone();
                                let res = detect_nexus_adult_preference(&cfg, cancel, move |l, m| {
                                    let _ = tx2.send(WorkerMsg::Log(l, m));
                                });
                                let _ = tx.send(WorkerMsg::AdultChecked(res));
                            });
                        }
                    }
                    SettingsTab::Backups => {
                        ui.checkbox(&mut self.config.backup_config_json, tr(&lang, "chk_backup_cfg"));
                        ui.checkbox(&mut self.config.backup_data_folder, tr(&lang, "chk_backup_data"));
                        ui.checkbox(&mut self.config.keep_full_backup, tr(&lang, "chk_full_backup"));
                        ui.checkbox(&mut self.config.delete_archive_after_install, tr(&lang, "chk_del_archive"));
                        ui.horizontal(|ui| {
                            ui.label(tr(&lang, "lbl_extra_backup"));
                            ui.add(egui::TextEdit::singleline(&mut self.extra_backup_text).hint_text("custom.json, presets"));
                        });
                        ui.add_space(8.0);
                        ui.label(RichText::new(tr(&lang, "lbl_backups")).strong().color(t.accent));
                        egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                            if self.backups_cache.is_empty() {
                                ui.label(RichText::new(tr(&lang, "no_backups")).color(t.text_muted));
                            }
                            for bk in &self.backups_cache {
                                egui::Frame::none()
                                    .fill(t.surface_alt)
                                    .rounding(Rounding::same(7.0))
                                    .inner_margin(egui::Margin::same(7.0))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.vertical(|ui| {
                                                ui.label(RichText::new(&bk.mod_name).strong().color(t.text));
                                                ui.label(RichText::new(format!("{}  •  {:.2} MB", bk.timestamp_label, bk.size_mb)).size(11.0).color(t.text_muted));
                                            });
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if styled_btn(ui, tr(&lang, "delete"), t.danger, Color32::WHITE, t.danger, true).clicked() {
                                                    delete_target = Some(bk.clone());
                                                }
                                                if styled_btn(ui, tr(&lang, "restore"), t.blue, Color32::WHITE, t.blue, true).clicked() {
                                                    restore_target = Some(bk.clone());
                                                }
                                            });
                                        });
                                    });
                                ui.add_space(3.0);
                            }
                        });
                    }
                    SettingsTab::Tools => {
                        ui.label(RichText::new(tr(&lang, "lbl_smapi")).strong().color(t.accent));
                        if let Some((col, ref note)) = self.smapi_status_note {
                            ui.label(RichText::new(note).color(col));
                        } else if self.smapi_info.installed {
                            ui.label(RichText::new(format!("SMAPI {}", self.smapi_info.version)).color(t.log_success));
                        } else {
                            ui.label(RichText::new(tr(&lang, "smapi_missing")).color(t.log_warning));
                        }
                        ui.horizontal(|ui| {
                            if styled_btn(ui, tr(&lang, "smapi_check"), t.blue, Color32::WHITE, t.blue, !self.smapi_checking).clicked() {
                                self.smapi_checking = true;
                                let mods_dir = self.config.mods_dir.clone();
                                let tx = self.tx.clone();
                                thread::spawn(move || {
                                    let info = detect_smapi_info(&mods_dir);
                                    let latest = get_mod_by_id(2400).ok().flatten().map(|s| s.version).unwrap_or_default();
                                    let has_update = info.installed && !info.version.is_empty() && !latest.is_empty() && is_newer_version(&latest, &info.version);
                                    let _ = tx.send(WorkerMsg::SmapiChecked { info, latest, has_update });
                                });
                            }
                            if styled_btn(ui, "smapi.io", t.wood, Color32::WHITE, t.wood, true).clicked() {
                                let _ = webbrowser::open("https://smapi.io/");
                            }
                        });

                        ui.add_space(16.0);
                        ui.label(RichText::new(tr(&lang, "lbl_pack")).strong().color(t.accent));
                        ui.horizontal(|ui| {
                            if styled_btn(ui, tr(&lang, "export"), t.green, Color32::WHITE, t.green, true).clicked() {
                                if let Some(path) = rfd::FileDialog::new()
                                    .set_file_name("stardew_mod_pack.json")
                                    .add_filter("JSON", &["json"])
                                    .save_file()
                                {
                                    match export_mod_pack(&self.entries, &path) {
                                        Ok(n) => self.push_log(LogLevel::Success, format!("{n} mod dışa aktarıldı.")),
                                        Err(e) => self.push_log(LogLevel::Error, e),
                                    }
                                }
                            }
                            if styled_btn(ui, tr(&lang, "import"), t.wood, Color32::WHITE, t.wood, true).clicked() {
                                if let Some(path) = rfd::FileDialog::new().add_filter("JSON", &["json"]).pick_file() {
                                    let allow_adult = self.config.show_adult_content;
                                    let existing_ids: HashSet<u64> = self.entries.iter().filter_map(|e| e.nexus_id).collect();
                                    let tx = self.tx.clone();
                                    thread::spawn(move || {
                                        if let Ok(items) = import_mod_pack(&path) {
                                            let mut added = 0;
                                            for it in items {
                                                if existing_ids.contains(&it.nexus_id) {
                                                    continue;
                                                }
                                                if let Ok(Some(sum)) = get_mod_by_id(it.nexus_id) {
                                                    if sum.adult_content && !allow_adult {
                                                        continue;
                                                    }
                                                    let _ = tx.send(WorkerMsg::AddedMod(summary_to_entry(&sum)));
                                                    added += 1;
                                                }
                                            }
                                            let _ = tx.send(WorkerMsg::PackImported(added));
                                        }
                                    });
                                }
                            }
                        });
                    }
                }

                ui.add_space(12.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if styled_btn(ui, tr(&lang, "save"), t.green, Color32::WHITE, t.green, true).clicked() {
                        save_and_close = true;
                    }
                    if ui.button(tr(&lang, "cancel")).clicked() {
                        close_clicked = true;
                    }
                });
            });

        if let Some(bk) = restore_target {
            match restore_backup(&bk, &self.config.mods_dir) {
                Ok(msg) => {
                    self.push_log(LogLevel::Success, msg);
                    self.trigger_scan();
                }
                Err(e) => self.push_log(LogLevel::Error, e),
            }
        }
        if let Some(bk) = delete_target {
            if delete_backup(&bk).is_ok() {
                self.backups_cache = list_backups(&self.config.backups_dir);
            }
        }
        if save_and_close {
            self.config.extra_backup_items = self
                .extra_backup_text
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            let _ = self.config.save();
            open = false;
            self.trigger_scan();
            self.push_log(LogLevel::Success, "Ayarlar kaydedildi.".into());
        }
        if close_clicked {
            open = false;
        }
        self.settings_open = open;
    }
}

impl eframe::App for StardewApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_messages();
        if self.busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
        }

        let lang = self.lang().to_string();
        if self.last_title_lang != lang {
            self.last_title_lang = lang.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(tr(&lang, "app_title").into()));
        }

        let t = self.theme();

        // Alt durum çubuğu & açılır günlük
        egui::TopBottomPanel::bottom("footer")
            .frame(egui::Frame::none().fill(t.bg).inner_margin(egui::Margin::symmetric(16.0, 8.0)))
            .show(ctx, |ui| {
                if self.log_visible {
                    egui::Frame::none()
                        .fill(t.log_bg)
                        .stroke(Stroke::new(1.0_f32, t.border))
                        .rounding(Rounding::same(8.0))
                        .inner_margin(egui::Margin::same(8.0))
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .max_height(120.0)
                                .stick_to_bottom(true)
                                .show(ui, |ui| {
                                    for (ts, lvl, msg) in &self.logs {
                                        let col = match lvl {
                                            LogLevel::Info => t.log_info,
                                            LogLevel::Success => t.log_success,
                                            LogLevel::Warning => t.log_warning,
                                            LogLevel::Error => t.log_error,
                                        };
                                        ui.label(RichText::new(format!("[{ts}] {msg}")).monospace().size(11.0).color(col));
                                    }
                                });
                        });
                    ui.add_space(6.0);
                }

                ui.horizontal(|ui| {
                    let s_col = self.status_color.unwrap_or(t.text_muted);
                    ui.label(RichText::new(&self.status_text).size(12.0).color(s_col));

                    if self.busy && self.show_progress {
                        ui.add_space(10.0);
                        ui.add(
                            egui::ProgressBar::new(self.progress)
                                .desired_width(180.0)
                                .fill(t.accent),
                        );
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let log_btn_txt = if self.log_visible {
                            tr(&lang, "hide")
                        } else if self.unread_alert {
                            "Günlük •"
                        } else {
                            tr(&lang, "log")
                        };
                        let log_txt_col = if self.unread_alert && !self.log_visible {
                            t.accent
                        } else {
                            t.text_muted
                        };
                        if styled_btn(ui, log_btn_txt, t.surface, log_txt_col, t.border, true).clicked() {
                            self.log_visible = !self.log_visible;
                            if self.log_visible {
                                self.unread_alert = false;
                            }
                        }
                        if self.busy
                            && styled_btn(ui, tr(&lang, "cancel"), t.danger, Color32::WHITE, t.danger, true).clicked()
                        {
                            self.cancel.store(true, Ordering::Relaxed);
                        }
                    });
                });
            });

        // Ana merkez panel
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(t.bg))
            .show(ctx, |ui| {
                self.paint_header(ui);

                // Tek ve sade kontrol satırı
                egui::Frame::none()
                    .inner_margin(egui::Margin::symmetric(16.0, 12.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if styled_btn(ui, tr(&lang, "check"), t.blue, Color32::WHITE, t.blue, !self.busy).clicked() {
                                self.trigger_check_updates();
                            }

                            let pending_keys = self.selected_or_pending_keys();
                            let count = pending_keys.len();
                            let has_new = pending_keys.iter().any(|k| {
                                self.entries.iter().find(|e| &e.key == k).map(|e| e.is_new_mod).unwrap_or(false)
                            });
                            let has_upd = pending_keys.iter().any(|k| {
                                self.entries.iter().find(|e| &e.key == k).map(|e| !e.is_new_mod).unwrap_or(false)
                            });
                            let upd_label = if count == 0 {
                                tr(&lang, "update").to_string()
                            } else if has_new && has_upd {
                                format!("{} ({count})", tr(&lang, "update_install"))
                            } else if has_new {
                                format!("{} ({count})", tr(&lang, "install"))
                            } else {
                                format!("{} ({count})", tr(&lang, "update"))
                            };
                            if styled_btn(
                                ui,
                                &upd_label,
                                if count > 0 { t.green } else { t.surface_alt },
                                if count > 0 { Color32::WHITE } else { t.text_muted },
                                if count > 0 { t.green } else { t.border },
                                count > 0 && !self.busy,
                            )
                            .clicked()
                            {
                                self.trigger_install_with_req_check(pending_keys);
                            }

                            ui.add_space(10.0);

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if styled_btn(ui, tr(&lang, "add"), t.wood, Color32::WHITE, t.wood, !self.busy).clicked() {
                                    self.trigger_add_input();
                                }
                                if styled_btn(ui, tr(&lang, "discover"), t.blue, Color32::WHITE, t.blue, true).clicked() {
                                    self.open_discover();
                                }
                                let resp = ui.add(
                                    egui::TextEdit::singleline(&mut self.new_mod_input)
                                        .desired_width(ui.available_width().max(120.0))
                                        .hint_text(tr(&lang, "placeholder_add")),
                                );
                                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                    self.trigger_add_input();
                                }
                            });
                        });

                        ui.add_space(10.0);

                        // Ferah mod kartları
                        egui::Frame::none()
                            .fill(t.surface)
                            .stroke(Stroke::new(1.0_f32, t.border))
                            .rounding(Rounding::same(12.0))
                            .inner_margin(egui::Margin::same(8.0))
                            .show(ui, |ui| {
                                egui::ScrollArea::vertical().show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    if self.entries.is_empty() {
                                        ui.add_space(50.0);
                                        ui.vertical_centered(|ui| {
                                            ui.label(RichText::new(tr(&lang, "no_mods_title")).size(16.0).strong().color(t.text));
                                            ui.label(RichText::new(tr(&lang, "no_mods_sub")).size(12.5).color(t.text_muted));
                                        });
                                        return;
                                    }

                                    let mut indices: Vec<usize> = (0..self.entries.len()).collect();
                                    indices.sort_by(|&a, &b| {
                                        self.entries[a]
                                            .status
                                            .sort_priority()
                                            .cmp(&self.entries[b].status.sort_priority())
                                            .then_with(|| {
                                                self.entries[a]
                                                    .display_name
                                                    .to_lowercase()
                                                    .cmp(&self.entries[b].display_name.to_lowercase())
                                            })
                                    });

                                    let mut toggle_idx: Option<usize> = None;

                                    for idx in indices {
                                        let entry = &mut self.entries[idx];
                                        let border_col = if entry.status == ModStatus::UpdateAvailable {
                                            t.accent_dim
                                        } else {
                                            t.border
                                        };
                                        egui::Frame::none()
                                            .fill(t.surface_alt)
                                            .stroke(Stroke::new(1.0_f32, border_col))
                                            .rounding(Rounding::same(10.0))
                                            .inner_margin(egui::Margin::symmetric(12.0, 9.0))
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.add_enabled(
                                                        entry.nexus_id.is_some(),
                                                        egui::Checkbox::new(&mut entry.selected, ""),
                                                    );
                                                    ui.vertical(|ui| {
                                                        ui.label(RichText::new(&entry.display_name).strong().size(13.5).color(t.text));
                                                        let (meta, mcol) = format_entry_meta(entry, &lang, t);
                                                        ui.label(RichText::new(meta).size(11.5).color(mcol));
                                                    });

                                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                        let (bg, fg) = t.pill_colors(entry.status.key());
                                                        pill(ui, status_label(&lang, entry.status.key()), bg, fg);
                                                        if let Some(nid) = entry.nexus_id {
                                                            if ui.small_button(format!("#{nid}")).clicked() {
                                                                if let Some(url) = entry.nexus_files_url() {
                                                                    let _ = webbrowser::open(&url);
                                                                }
                                                            }
                                                        }
                                                        if !entry.local_mods.is_empty() && !entry.is_new_mod {
                                                            let lbl = tr(&lang, if entry.enabled { "on" } else { "off" });
                                                            let bg_t = if entry.enabled { t.surface_hover } else { t.bg };
                                                            let fg_t = if entry.enabled { t.text } else { t.text_muted };
                                                            if styled_btn(ui, lbl, bg_t, fg_t, t.border, !self.busy).clicked() {
                                                                toggle_idx = Some(idx);
                                                            }
                                                        }
                                                    });
                                                });
                                            });
                                        ui.add_space(5.0);
                                    }

                                    if let Some(idx) = toggle_idx {
                                        let target = !self.entries[idx].enabled;
                                        match set_mod_enabled(&mut self.entries[idx], target) {
                                            Ok(msg) => {
                                                self.entries[idx].status = if target {
                                                    if self.entries[idx].nexus_id.is_some() {
                                                        ModStatus::Scanned
                                                    } else {
                                                        ModStatus::NoNexusId
                                                    }
                                                } else {
                                                    self.entries[idx].selected = false;
                                                    ModStatus::Disabled
                                                };
                                                self.push_log(LogLevel::Success, msg);
                                            }
                                            Err(err) => self.push_log(LogLevel::Error, err),
                                        }
                                    }

                                    if self.entries.iter().all(|e| e.nexus_id.is_none()) {
                                        ui.add_space(10.0);
                                        ui.vertical_centered(|ui| {
                                            ui.label(RichText::new(tr(&lang, "hint_add")).italics().size(11.5).color(t.text_muted));
                                        });
                                    }
                                });
                            });
                    });
            });

        self.draw_discover_modal(ctx);
        self.draw_requirements_modal(ctx);
        self.draw_confirm_modal(ctx);
        self.draw_settings_modal(ctx);
    }
}

fn format_entry_meta(entry: &ModEntry, lang: &str, t: &Theme) -> (String, Color32) {
    if matches!(entry.status, ModStatus::Error | ModStatus::ParseError) && !entry.message.is_empty() {
        return (entry.message.clone(), t.log_error);
    }
    if entry.status == ModStatus::UpdateAvailable && !entry.remote_version.is_empty() {
        return (format!("v{}  →  v{}", entry.local_version, entry.remote_version), t.accent);
    }
    if entry.status == ModStatus::NoNexusId {
        let ver = if entry.local_version.is_empty() {
            "-".to_string()
        } else {
            format!("v{}", entry.local_version)
        };
        return (format!("{ver}  •  {}", tr(lang, "no_nexus")), t.text_muted);
    }
    let mut parts = Vec::new();
    if entry.is_new_mod {
        if !entry.remote_version.is_empty() {
            parts.push(format!("v{}", entry.remote_version));
        }
        parts.push(tr(lang, "new_install").to_string());
    } else if !entry.local_version.is_empty() {
        parts.push(format!("v{}", entry.local_version));
    }
    if entry.is_pack() {
        parts.push(format!("{} sub", entry.local_mods.len()));
    }
    (parts.join("  •  "), t.text_muted)
}

fn summary_to_entry(s: &NexusModSummary) -> ModEntry {
    ModEntry {
        key: format!("nexus:{}", s.mod_id),
        display_name: s.name.clone(),
        nexus_id: Some(s.mod_id),
        local_mods: Vec::new(),
        local_version: "-".into(),
        remote_version: s.version.clone(),
        remote_file: None,
        status: ModStatus::NewMod,
        message: s.author.clone(),
        selected: true,
        is_new_mod: true,
        enabled: true,
    }
}

fn styled_btn(
    ui: &mut egui::Ui,
    text: &str,
    bg: Color32,
    fg: Color32,
    border: Color32,
    enabled: bool,
) -> egui::Response {
    let btn = egui::Button::new(RichText::new(text).color(fg).size(12.5))
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .rounding(Rounding::same(8.0))
        .min_size(Vec2::new(0.0, 28.0));
    ui.add_enabled(enabled, btn)
}

fn pill(ui: &mut egui::Ui, text: &str, bg: Color32, fg: Color32) {
    egui::Frame::none()
        .fill(bg)
        .rounding(Rounding::same(12.0))
        .inner_margin(egui::Margin::symmetric(10.0, 4.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).strong().color(fg));
        });
}
