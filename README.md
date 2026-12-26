<p align="center">
  <img src="assets/app.png" alt="Stardew Mod Updater" width="112" />
</p>

<h1 align="center">Stardew Mod Güncelleyici</h1>

<p align="center">
  <strong>Windows ve Linux için saf Rust (<code>eframe</code>/<code>egui</code>) ile yazılmış Stardew Valley mod güncelleyici ve yöneticisi.</strong><br/>
  Python, Node.js veya Playwright içermez. ~8 MB tek dosya olarak çalışır.
</p>

---

## Özellikler

- **4 Mevsimsel Stardew Teması:** Yıldız Gecesi, Bahar Çiftliği, Sonbahar Hasadı ve Kış Şöminesi.
- **Çift Dil (Türkçe / English):** `Ayarlar → Genel → Dil / Language` üzerinden anında geçiş.
- **Otomatik Tarayıcı Algılama:** Windows (`UserChoice` kayıt defteri) ve Linux (`xdg-settings` / `xdg-mime` + Flatpak yolları) üzerinden varsayılan Chromium tarayıcınızı (**Brave, Chrome, Edge, Chromium, Vivaldi, Opera**) otomatik algılar.
- **Anlık Nexus Mods GraphQL API:**
  - `Main Files` sürüm kontrolü (`modFiles`) tarayıcı açmadan milisaniyeler içinde yapılır.
  - **Keşfet** penceresinde arama, sıralama (*En Popüler, En Çok İndirilen, Son Güncellenen, En Yeni*) ve sayfalama.
  - **Zorunlu Gereksinimler (`Requirements`):** Örneğin *Stardew Valley Expanded* kurulurken eksik *Content Patcher*, *Farm Type Manager* ve *SMAPI* gereksinimlerini listeler; eksikleri seçip önce gereksinimleri sonra ana modu indirir.
  - **18+ İçerik Filtresi:** Varsayılan olarak yalnızca normal modlar gösterilir; Nexus hesabınızdaki yetişkin içerik tercihi salt-okunur kontrol edilebilir.
- **Ücretsiz Hesap İndirme Otomasyonu (Saf Rust CDP):**
  - `Nexus Giriş` doğrudan `https://users.nexusmods.com/auth/sign_in` sayfasını normal tarayıcınızda açar.
  - İndirmeler Chrome DevTools Protocol (WebSocket) ile gerçek tarayıcınız üzerinden `Manual Download` → varsa `Requirements` onayı → `Slow Download` adımlarını yürütür.
  - *Güvenlik notu:* Oturum açma veya insan doğrulaması (CAPTCHA/Turnstile) ekranları otomatik atlanmaz; açık tarayıcı penceresinde sizin tamamlamanızı bekler.
- **Güvenli Kurulum & Yedekleme:**
  - Saf Rust `.zip` (`zip`) ve `.7z` (`sevenz-rust`) çıkarma (sistemde 7-Zip/p7zip varsa `.rar` desteği) ve zip-slip koruması.
  - Güncellemeden önce tam yedek (`backups/`), `config.json`, `data/` ve ekstra dosyaları koruyup yeni sürüme geri yükleme.
- **Ekstra Araçlar:** **`Oyna`** (SMAPI veya vanilla başlatma), **`Açık`/`Kapalı`** anahtarı (`.KlasörAdı`), **SMAPI** sürüm kontrolü, tek tıkla yedek geri yükleme ve JSON mod paketi dışa/içe aktarma.

---

## İndirme

Hazır **Windows (`.exe`)** ve **Linux (ELF binary)** dosyalarını GitHub **Releases** sayfasından indirebilirsiniz.

## Kaynaktan Derleme

### Windows

```powershell
cargo test
cargo build --release
```

Çıktı: `target\release\StardewModUpdater.exe`

### Linux (Ubuntu / Debian / Mint)

```bash
sudo apt update && sudo apt install -y build-essential pkg-config libgtk-3-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev libssl-dev libfontconfig1-dev p7zip-full
cargo test
cargo build --release
```

Çıktı: `target/release/StardewModUpdater`

*(Fedora: `gcc gcc-c++ pkgconf-pkg-config gtk3-devel libxcb-devel libxkbcommon-devel openssl-devel fontconfig-devel p7zip p7zip-plugins` • Arch/SteamOS: `base-devel gtk3 libxkbcommon fontconfig p7zip`)*

---

## Gizlilik

Yerel ayarlarınız (`settings.json`), tarayıcı oturumunuz (`browser_profile/`), yedekleriniz (`backups/`) ve indirmeleriniz (`downloads/`) yalnızca kendi bilgisayarınızda tutulur ve `.gitignore` ile depodan hariç bırakılmıştır.

## Lisans

[MIT](LICENSE)

---

<details>
<summary><strong>English Summary</strong></summary>

A lightweight, cross-platform **pure Rust (`eframe`/`egui`)** Stardew Valley mod updater and manager for **Windows and Linux** — no Python, Node.js, or Playwright required.

- Instant update checks, Nexus catalog **Discover**, **18+ account preference filter**, and **missing Requirements** detection via Nexus Mods' public GraphQL API.
- Free-account downloads automated via Chrome DevTools Protocol (WebSocket) using your own installed browser (**Brave / Chrome / Edge / Chromium / Vivaldi / Opera**). Direct login opens `https://users.nexusmods.com/auth/sign_in`. Verification/CAPTCHA prompts pause cleanly for manual completion.
- Safe `.zip` / `.7z` extraction with zip-slip protection, full rollback backups, and `config.json` / `data/` preservation.
- 4 Stardew-inspired themes, live **TR / EN** language switching, **Play** button (SMAPI-aware), enable/disable toggle (`.FolderName`), SMAPI version check, and JSON mod pack export/import.

</details>
