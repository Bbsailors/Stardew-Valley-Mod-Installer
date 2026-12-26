# Stardew Valley Mod Installer

Windows ve Linux için Rust (`eframe`/`egui`) ile yazdığım basit bir Stardew Valley mod güncelleyici ve mod yöneticisi. Python veya Playwright gerektirmiyor, tek dosya çalışıyor.

## Ne yapıyor?

- `Mods` klasöründeki `manifest.json` dosyalarını okuyor (yorum satırı ve fazladan virgül olsa da sorun çıkarmıyor).
- Nexus Mods üzerinden güncellemeleri kontrol ediyor, yeni mod aratıp ekliyor (Keşfet).
- Stardew Valley Expanded gibi modlarda eksik zorunlu modları (Content Patcher, FTM vb.) kurulumdan önce gösterip birlikte eklemeyi soruyor.
- Ücretsiz Nexus hesaplarında indirmeyi kendi tarayıcınız (Brave, Chrome, Edge, Chromium, Vivaldi, Opera) üzerinden yapıyor. `Manual Download` → varsa gereksinim onayı → `Slow Download` adımlarını takip ediyor. Giriş veya doğrulama (CAPTCHA) çıkarsa açık pencerede sizin yapmanızı bekliyor.
- `.zip` ve `.7z` arşivlerini açıyor (`.rar` için sistemde 7-Zip/p7zip varsa onu kullanıyor). Eski sürümü `backups/` altına yedekliyor, `config.json` ve `data/` dosyalarını koruyor.
- Modları `.KlasörAdı` ile açıp kapatabiliyorsunuz, 4 tema var (Yıldız Gecesi, Bahar Çiftliği, Sonbahar Hasadı, Kış Şöminesi), Türkçe / İngilizce dil seçeneği var.
- SMAPI kuruluysa `Oyna` butonu doğrudan SMAPI ile başlatıyor. İsterseniz mod listenizi JSON olarak dışa/içe aktarabiliyorsunuz.
- 18+ modlar varsayılan olarak gizli; ayarlardan Nexus hesabınızdaki tercihi kontrol ettirebilirsiniz.

## İndirme

Hazır Windows (`.exe`) ve Linux dosyaları [Releases](https://github.com/Bbsailors/Stardew-Valley-Mod-Installer/releases) kısmında.

İlk açılışta `Nexus Giriş` butonuna basıp normal tarayıcı penceresinde hesabınıza bir kez giriş yapmanız gerekiyor. Sonra pencereyi kapatınca oturum `browser_profile/` klasöründe kalıyor.

## Kendim derlemek istiyorum

### Windows

```powershell
cargo build --release
```

Çıktı: `target\release\StardewModUpdater.exe`

### Linux

Ubuntu / Debian:

```bash
sudo apt install -y build-essential pkg-config libgtk-3-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev libssl-dev libfontconfig1-dev p7zip-full
cargo build --release
```

Fedora:

```bash
sudo dnf install -y gcc gcc-c++ pkgconf-pkg-config gtk3-devel libxcb-devel libxkbcommon-devel openssl-devel fontconfig-devel p7zip p7zip-plugins
cargo build --release
```

Arch / SteamOS:

```bash
sudo pacman -S --needed base-devel gtk3 libxkbcommon fontconfig p7zip
cargo build --release
```

Çıktı: `target/release/StardewModUpdater`

## Not

`settings.json`, `browser_profile/`, `backups/` ve `downloads/` klasörleri sadece kendi bilgisayarınızda durur, depoya eklenmez.

## English

Simple Stardew Valley mod updater/installer written in Rust (`eframe`/`egui`) for Windows and Linux. No Python or Playwright needed.

- Scans `manifest.json` files (tolerates comments and trailing commas), checks updates via Nexus GraphQL, lets you search/add new mods, and lists missing requirements before installing.
- Automates free-tier Nexus downloads (`Manual Download` → requirements popup → `Slow Download`) in your own Chromium-based browser via CDP. If login or a CAPTCHA shows up, it waits for you to finish it manually.
- Extracts `.zip` / `.7z` (`.rar` via system 7-Zip/p7zip if installed), backs up old mods, and keeps your `config.json` and `data/` files.
- Includes 4 themes, TR/EN language switch, enable/disable toggle, SMAPI check + Play button, backup rollback, and JSON mod pack export/import.

Build with `cargo build --release` (or grab binaries from Releases).

## Lisans

[MIT](LICENSE)
