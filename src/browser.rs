//! Saf Rust tarayıcı kontrolcüsü: doğrudan giriş ve CDP (WebSocket) ile ücretsiz indirme otomasyonu.
//! Python, Node.js veya Playwright içermez.

use crate::config::{detect_default_browser, AppConfig};
use crate::models::{LogLevel, RemoteFileInfo};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{connect, Message, WebSocket};

const NEXUS_SIGN_IN_URL: &str = "https://users.nexusmods.com/auth/sign_in";

fn resolve_browser(cfg: &AppConfig) -> Option<PathBuf> {
    let exe = cfg.browser_executable.trim();
    if !exe.is_empty() && Path::new(exe).is_file() {
        return Some(PathBuf::from(exe));
    }
    let fallback = detect_default_browser();
    if !fallback.is_empty() && Path::new(&fallback).is_file() {
        return Some(PathBuf::from(fallback));
    }
    None
}

fn free_local_port() -> Result<u16, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    Ok(port)
}

/// Kullanıcının gerçek tarayıcısını doğrudan Nexus Mods giriş sayfasına açar (otomasyon yok).
pub fn open_login_browser<F>(cfg: &AppConfig, cancel: Arc<AtomicBool>, mut log: F)
where
    F: FnMut(LogLevel, String),
{
    cfg.ensure_dirs();
    let Some(bin) = resolve_browser(cfg) else {
        log(
            LogLevel::Error,
            "Kurulu Chromium tabanlı tarayıcı (Brave/Chrome/Edge/Vivaldi) bulunamadı.".to_string(),
        );
        return;
    };

    let bname = bin
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Tarayıcı");
    if bname.to_lowercase().contains("brave") {
        log(
            LogLevel::Info,
            "Not: Doğrulama takılırsa Brave kalkan simgesinden bu site için korumayı kapatın."
                .to_string(),
        );
    }
    log(
        LogLevel::Info,
        format!("{bname} açıldı — Nexus hesabınıza giriş yapıp pencereyi kapatın."),
    );

    let profile = Path::new(&cfg.browser_profile_dir)
        .canonicalize()
        .unwrap_or_else(|_| PathBuf::from(&cfg.browser_profile_dir));

    let Ok(mut child) = Command::new(&bin)
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg(NEXUS_SIGN_IN_URL)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        log(LogLevel::Error, format!("{bname} başlatılamadı."));
        return;
    };

    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            break;
        }
        match child.try_wait() {
            Ok(Some(_)) | Err(_) => break,
            Ok(None) => thread::sleep(Duration::from_millis(500)),
        }
    }

    log(
        LogLevel::Success,
        "Tarayıcı kapatıldı, oturum profili kaydedildi.".to_string(),
    );
}

struct CdpSession {
    child: Child,
    ws: WebSocket<MaybeTlsStream<TcpStream>>,
    next_id: u64,
}

impl CdpSession {
    fn launch(cfg: &AppConfig, start_url: &str) -> Result<Self, String> {
        cfg.ensure_dirs();
        let bin = resolve_browser(cfg).ok_or_else(|| {
            "Kurulu Chromium tabanlı tarayıcı (Brave/Chrome/Edge/Vivaldi) bulunamadı.".to_string()
        })?;
        let port = free_local_port()?;
        let profile = Path::new(&cfg.browser_profile_dir)
            .canonicalize()
            .unwrap_or_else(|_| PathBuf::from(&cfg.browser_profile_dir));

        let child = Command::new(&bin)
            .arg(format!("--user-data-dir={}", profile.display()))
            .arg(format!("--remote-debugging-port={port}"))
            .arg("--no-first-run")
            .arg("--no-default-browser-check")
            .arg("--start-maximized")
            .arg(start_url)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Tarayıcı başlatılamadı: {e}"))?;

        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(3))
            .build();
        let list_url = format!("http://127.0.0.1:{port}/json/list");

        let deadline = Instant::now() + Duration::from_secs(20);
        let mut ws_url: Option<String> = None;

        while Instant::now() < deadline {
            if let Ok(resp) = agent.get(&list_url).call() {
                if let Ok(val) = resp.into_json::<Value>() {
                    if let Some(arr) = val.as_array() {
                        for target in arr {
                            let t_type = target.get("type").and_then(Value::as_str).unwrap_or("");
                            if t_type == "page" {
                                if let Some(u) = target
                                    .get("webSocketDebuggerUrl")
                                    .and_then(Value::as_str)
                                {
                                    ws_url = Some(u.to_string());
                                    break;
                                }
                            }
                        }
                    }
                }
            }
            if ws_url.is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(300));
        }

        let Some(target_ws) = ws_url else {
            let mut c = child;
            let _ = c.kill();
            return Err(
                "Tarayıcı bağlantı portu açılamadı. Açık aynı profilli tarayıcı penceresini kapatıp tekrar deneyin."
                    .to_string(),
            );
        };

        let (ws, _) =
            connect(target_ws.as_str()).map_err(|e| format!("CDP WebSocket hatası: {e}"))?;

        let mut session = Self {
            child,
            ws,
            next_id: 1,
        };
        let _ = session.send("Page.enable", json!({}));
        let dl_dir = Path::new(&cfg.downloads_dir)
            .canonicalize()
            .unwrap_or_else(|_| PathBuf::from(&cfg.downloads_dir));
        let _ = session.send(
            "Page.setDownloadBehavior",
            json!({
                "behavior": "allow",
                "downloadPath": dl_dir.to_string_lossy()
            }),
        );
        Ok(session)
    }

    fn send(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.next_id;
        self.next_id += 1;
        let payload = json!({ "id": id, "method": method, "params": params }).to_string();
        self.ws
            .send(Message::Text(payload))
            .map_err(|e| format!("CDP gönderim hatası: {e}"))?;

        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            match self.ws.read() {
                Ok(Message::Text(txt)) => {
                    if let Ok(val) = serde_json::from_str::<Value>(&txt) {
                        if val.get("id").and_then(Value::as_u64) == Some(id) {
                            if let Some(err) = val.get("error") {
                                return Err(format!("CDP hata: {err}"));
                            }
                            return Ok(val.get("result").cloned().unwrap_or(Value::Null));
                        }
                    }
                }
                Ok(Message::Ping(p)) => {
                    let _ = self.ws.send(Message::Pong(p));
                }
                Ok(_) => {}
                Err(e) => return Err(format!("CDP okuma hatası: {e}")),
            }
        }
        Err("CDP yanıt zaman aşımı".to_string())
    }

    fn eval(&mut self, expression: &str) -> Result<Value, String> {
        let res = self.send(
            "Runtime.evaluate",
            json!({
                "expression": expression,
                "returnByValue": true,
                "awaitPromise": true
            }),
        )?;
        Ok(res
            .pointer("/result/value")
            .cloned()
            .unwrap_or(Value::Null))
    }

    fn goto(&mut self, url: &str) -> Result<(), String> {
        let _ = self.send("Page.navigate", json!({ "url": url }))?;
        Ok(())
    }

    fn close(mut self) {
        let _ = self.send("Browser.close", json!({}));
        let _ = self.ws.close(None);
        thread::sleep(Duration::from_millis(300));
        let _ = self.child.kill();
    }
}

fn snapshot_archives(dir: &Path) -> HashSet<PathBuf> {
    let mut set = HashSet::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() {
                set.insert(p);
            }
        }
    }
    set
}

fn is_archive_file(p: &Path) -> bool {
    matches!(
        p.extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_lowercase())
            .as_deref(),
        Some("zip" | "7z" | "rar")
    )
}

fn is_partial_download(p: &Path) -> bool {
    matches!(
        p.extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_lowercase())
            .as_deref(),
        Some("crdownload" | "part" | "tmp")
    )
}

/// Giriş yapılmış Nexus hesabındaki +18 içerik tercihini salt-okunur kontrol eder.
pub fn detect_nexus_adult_preference<F>(
    cfg: &AppConfig,
    cancel: Arc<AtomicBool>,
    mut log: F,
) -> Option<bool>
where
    F: FnMut(LogLevel, String),
{
    let urls = [
        "https://next.nexusmods.com/settings/content-blocking",
        "https://www.nexusmods.com/users/myaccount?tab=content",
    ];
    let mut session = match CdpSession::launch(cfg, urls[0]) {
        Ok(s) => s,
        Err(e) => {
            log(LogLevel::Warning, e);
            return None;
        }
    };

    let js = r#"(() => {
        const url = (location.href || "").toLowerCase();
        if (url.includes("users.nexusmods.com") || url.includes("/auth/sign_in")) return { login: true };
        const txt = (document.body ? document.body.innerText : "").toLowerCase();
        if (txt.includes("you must be logged in") || txt.includes("sign in to view")) return { login: true };
        const els = Array.from(document.querySelectorAll("label,h2,h3,h4,p,div,span"));
        for (const el of els) {
            const t = (el.innerText || "").replace(/\s+/g," ").trim().toLowerCase();
            if (t !== "adult content" && !t.includes("show adult content")) continue;
            let c = el.closest("section,fieldset,li,tr,div");
            for (let d = 0; d < 4 && c; d++) {
                const cb = c.querySelector('input[type="checkbox"]');
                if (cb) return { found: true, enabled: !!cb.checked };
                const sw = c.querySelector('[role="switch"]');
                if (sw) {
                    const a = sw.getAttribute("aria-checked");
                    if (a === "true" || a === "false") return { found: true, enabled: a === "true" };
                }
                c = c.parentElement;
            }
        }
        return { found: false };
    })()"#;

    let mut result = None;
    for (idx, url) in urls.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if idx > 0 {
            let _ = session.goto(url);
        }
        thread::sleep(Duration::from_secs(3));
        if let Ok(val) = session.eval(js) {
            if val.get("login").and_then(Value::as_bool) == Some(true) {
                log(
                    LogLevel::Warning,
                    "Nexus oturumu açık değil; şimdilik yalnızca normal modlar gösteriliyor."
                        .to_string(),
                );
                break;
            }
            if val.get("found").and_then(Value::as_bool) == Some(true) {
                let enabled = val.get("enabled").and_then(Value::as_bool).unwrap_or(false);
                log(
                    if enabled {
                        LogLevel::Success
                    } else {
                        LogLevel::Info
                    },
                    if enabled {
                        "Nexus hesabınızda +18 içerikler açık olarak algılandı.".to_string()
                    } else {
                        "Nexus hesabınızda +18 içerikler kapalı — yalnızca normal modlar gösterilecek."
                            .to_string()
                    },
                );
                result = Some(enabled);
                break;
            }
        }
    }

    session.close();
    result
}

/// Ücretsiz Nexus Mods indirme akışı: Manual Download -> Requirements onay -> Slow Download.
pub fn download_nexus_mod<F>(
    cfg: &AppConfig,
    nexus_id: u64,
    target_file: Option<&RemoteFileInfo>,
    cancel: Arc<AtomicBool>,
    mut log: F,
) -> Result<PathBuf, String>
where
    F: FnMut(LogLevel, String),
{
    let dl_dir = PathBuf::from(&cfg.downloads_dir);
    let _ = fs::create_dir_all(&dl_dir);
    let before = snapshot_archives(&dl_dir);

    let start_url = format!("https://www.nexusmods.com/stardewvalley/mods/{nexus_id}?tab=files");
    log(LogLevel::Info, format!("Mod sayfası açılıyor: {start_url}"));

    let mut session = CdpSession::launch(cfg, &start_url)?;
    let target_file_id = target_file.and_then(|f| f.file_id).unwrap_or(0);

    let state_js = r#"(() => {
        const url = (location.href || "").toLowerCase();
        const title = (document.title || "").toLowerCase();
        const text = (document.body ? document.body.innerText : "").slice(0, 2500).toLowerCase();
        const verify = title.includes("just a moment") || title.includes("attention required") ||
            !!document.querySelector('iframe[src*="challenges.cloudflare.com"], #cf-turnstile, .cf-turnstile');
        const login = url.includes("users.nexusmods.com") || url.includes("/auth/sign_in") ||
            text.includes("you need to be logged in to download") || text.includes("please log in or register");
        const hasSlow = !!document.querySelector('#slowDownloadButton');
        const hasMain = !!document.querySelector('#file-container-main-files');
        return { url, verify, login, hasSlow, hasMain };
    })()"#;

    let click_manual_js = format!(
        r#"(() => {{
            const wantedId = "{target_file_id}";
            let dt = null;
            if (wantedId !== "0") {{
                dt = document.querySelector('#file-container-main-files dt.file-expander-header[data-id="' + wantedId + '"]');
            }}
            if (!dt) {{
                dt = document.querySelector('#file-container-main-files dt.file-expander-header');
            }}
            if (dt) {{
                dt.scrollIntoView({{ block: 'center' }});
                const dd = dt.nextElementSibling;
                if (!dd || dd.offsetParent === null) {{
                    dt.click();
                    return "expanded";
                }}
                const btn = dd.querySelector('a[href*="file_id="][href*="nmm=0"], a.btn[href*="download"], a[href*="file_id="]');
                if (btn) {{
                    btn.click();
                    return "clicked_manual";
                }}
            }}
            const any = Array.from(document.querySelectorAll('a, button')).find(el => (el.innerText || "").toLowerCase().includes("manual download"));
            if (any) {{ any.click(); return "clicked_manual"; }}
            return "not_found";
        }})()"#
    );

    let click_req_or_slow_js = r#"(() => {
        // Requirements popup
        const popups = document.querySelectorAll('#popup-requirements, .mfp-content, [role="dialog"]');
        for (const p of popups) {
            if (!p.offsetParent) continue;
            const txt = (p.innerText || "").toLowerCase();
            if (txt.includes("additional files required") || txt.includes("mod requirements") || txt.includes("requires the following")) {
                const btn = Array.from(p.querySelectorAll('a, button')).find(el => (el.innerText || "").toLowerCase().includes("download"));
                if (btn) { btn.click(); return "confirmed_req"; }
            }
        }
        // Slow Download button
        const slow = document.querySelector('#slowDownloadButton') ||
            Array.from(document.querySelectorAll('button, a')).find(el => (el.innerText || "").toLowerCase().includes("slow download"));
        if (slow && slow.offsetParent !== null) {
            slow.scrollIntoView({ block: 'center' });
            slow.click();
            return "clicked_slow";
        }
        return "waiting";
    })()"#;

    let deadline = Instant::now() + Duration::from_secs(cfg.download_timeout_sec.max(120));
    let mut warned_verify = false;
    let mut warned_login = false;
    let mut manual_clicked = false;
    let mut slow_clicked = false;
    let mut last_size: Option<(PathBuf, u64, Instant)> = None;

    let result = loop {
        if cancel.load(Ordering::Relaxed) {
            break Err("İndirme kullanıcı tarafından iptal edildi.".to_string());
        }
        if Instant::now() > deadline {
            break Err("İndirme zaman aşımına uğradı.".to_string());
        }

        // 1) İndirme klasöründe yeni tamamlanmış arşiv var mı kontrol et
        let current = snapshot_archives(&dl_dir);
        let has_partial = current.iter().any(|p| !before.contains(p) && is_partial_download(p));
        if !has_partial {
            if let Some(new_arc) = current
                .iter()
                .find(|p| !before.contains(*p) && is_archive_file(p))
                .cloned()
            {
                let size = fs::metadata(&new_arc).map(|m| m.len()).unwrap_or(0);
                if size > 0 {
                    match &last_size {
                        Some((p, prev, since)) if p == &new_arc && *prev == size => {
                            if since.elapsed() >= Duration::from_secs(2) {
                                let mb = size as f64 / (1024.0 * 1024.0);
                                log(
                                    LogLevel::Success,
                                    format!(
                                        "İndirme tamamlandı: {} ({mb:.2} MB)",
                                        new_arc.file_name().unwrap_or_default().to_string_lossy()
                                    ),
                                );
                                break Ok(new_arc);
                            }
                        }
                        _ => {
                            last_size = Some((new_arc, size, Instant::now()));
                        }
                    }
                }
            }
        }

        // 2) Sayfa durumunu denetle
        if let Ok(state) = session.eval(state_js) {
            let verify = state.get("verify").and_then(Value::as_bool).unwrap_or(false);
            let login = state.get("login").and_then(Value::as_bool).unwrap_or(false);
            let has_main = state.get("hasMain").and_then(Value::as_bool).unwrap_or(false);
            let has_slow = state.get("hasSlow").and_then(Value::as_bool).unwrap_or(false);

            if verify {
                if !warned_verify {
                    log(
                        LogLevel::Warning,
                        "Tarayıcıda insan doğrulaması görünüyor. Lütfen açık pencerede tamamlayın; sonra otomatik devam eder."
                            .to_string(),
                    );
                    warned_verify = true;
                }
                thread::sleep(Duration::from_millis(1200));
                continue;
            }
            if login {
                if !warned_login {
                    log(
                        LogLevel::Warning,
                        "İndirme için açık tarayıcı penceresinde Nexus hesabınıza giriş yapın."
                            .to_string(),
                    );
                    warned_login = true;
                }
                thread::sleep(Duration::from_millis(1200));
                continue;
            }

            if !manual_clicked && has_main && !has_slow {
                if let Ok(val) = session.eval(&click_manual_js) {
                    match val.as_str().unwrap_or("") {
                        "clicked_manual" => {
                            log(LogLevel::Info, "'Manual Download' tıklandı.".to_string());
                            manual_clicked = true;
                        }
                        "expanded" => {
                            thread::sleep(Duration::from_millis(700));
                            continue;
                        }
                        _ => {}
                    }
                }
            } else if !slow_clicked {
                if let Ok(val) = session.eval(click_req_or_slow_js) {
                    match val.as_str().unwrap_or("") {
                        "confirmed_req" => {
                            log(
                                LogLevel::Warning,
                                "Requirements penceresi onaylandı, devam ediliyor...".to_string(),
                            );
                        }
                        "clicked_slow" => {
                            log(
                                LogLevel::Info,
                                "'Slow Download' tıklandı — indirme bekleniyor...".to_string(),
                            );
                            slow_clicked = true;
                        }
                        _ => {}
                    }
                }
            }
        }

        thread::sleep(Duration::from_millis(700));
    };

    session.close();
    result
}
