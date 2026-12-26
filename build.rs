fn main() {
    #[cfg(target_os = "windows")]
    {
        if std::path::Path::new("assets/app.ico").exists() {
            let mut res = winres::WindowsResource::new();
            res.set_icon("assets/app.ico");
            res.set("ProductName", "Stardew Mod Güncelleyici");
            res.set("FileDescription", "Stardew Valley Mod Updater (Rust)");
            let _ = res.compile();
        }
    }
}
