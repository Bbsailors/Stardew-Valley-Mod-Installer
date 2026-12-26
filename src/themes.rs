//! Stardew Valley esintili 4 mevsimsel tema.

use eframe::egui::Color32;

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub key: &'static str,
    pub sky_top: Color32,
    pub sky_bottom: Color32,
    pub hill_back: Color32,
    pub hill_front: Color32,
    pub celestial: Color32,
    pub celestial_alt: Color32,
    pub motif: &'static str,
    pub bg: Color32,
    pub surface: Color32,
    pub surface_alt: Color32,
    pub surface_hover: Color32,
    pub border: Color32,
    pub wood: Color32,
    pub accent: Color32,
    pub accent_dim: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub green: Color32,
    pub blue: Color32,
    pub danger: Color32,
    pub log_bg: Color32,
    pub log_info: Color32,
    pub log_success: Color32,
    pub log_warning: Color32,
    pub log_error: Color32,
    pub dark_mode: bool,
}

impl Theme {
    pub fn pill_colors(&self, status_key: &str) -> (Color32, Color32) {
        let hex = match (self.key, status_key) {
            ("bahar", "UP_TO_DATE") => ("#D9ECD2", "#2D5A22"),
            ("bahar", "UPDATE_AVAILABLE") => ("#FCE5BF", "#7D480A"),
            ("bahar", "QUEUED" | "NEW_MOD") => ("#E9DCF7", "#523273"),
            ("bahar", "CHECKING" | "DOWNLOADING" | "INSTALLING") => ("#D4EAF0", "#225766"),
            ("bahar", "UPDATED" | "INSTALLED") => ("#CDECD2", "#1F5A29"),
            ("bahar", "ERROR" | "PARSE_ERROR") => ("#FAD7D4", "#82251F"),
            ("bahar", "DISABLED") => ("#E3E5DA", "#858173"),
            ("bahar", _) => ("#E3E5DA", "#4A483D"),

            ("sonbahar", "UP_TO_DATE") => ("#3F4E2B", "#D8EBB9"),
            ("sonbahar", "UPDATE_AVAILABLE") => ("#7A431C", "#FFE1B5"),
            ("sonbahar", "QUEUED" | "NEW_MOD") => ("#5C3449", "#F7DCEB"),
            ("sonbahar", "CHECKING" | "DOWNLOADING" | "INSTALLING") => ("#5E3C2F", "#FCE2D2"),
            ("sonbahar", "UPDATED" | "INSTALLED") => ("#3B5229", "#D1F0BA"),
            ("sonbahar", "ERROR" | "PARSE_ERROR") => ("#6E2A28", "#FCCFCA"),
            ("sonbahar", "DISABLED") => ("#302623", "#8A786C"),
            ("sonbahar", _) => ("#453732", "#E6D5C8"),

            ("kis", "UP_TO_DATE") => ("#284D46", "#C4EDE4"),
            ("kis", "UPDATE_AVAILABLE") => ("#634D28", "#FCE6B8"),
            ("kis", "QUEUED" | "NEW_MOD") => ("#423E66", "#E2E0FA"),
            ("kis", "CHECKING" | "DOWNLOADING" | "INSTALLING") => ("#2B526E", "#D6EDFC"),
            ("kis", "UPDATED" | "INSTALLED") => ("#245249", "#BFF0E6"),
            ("kis", "ERROR" | "PARSE_ERROR") => ("#612D32", "#FAD0D4"),
            ("kis", "DISABLED") => ("#232C36", "#768796"),
            ("kis", _) => ("#324252", "#D7E3ED"),

            (_, "UP_TO_DATE") => ("#344D2D", "#C8E6BA"),
            (_, "UPDATE_AVAILABLE") => ("#6B4420", "#FCE3B6"),
            (_, "QUEUED" | "NEW_MOD") => ("#4F3D63", "#E8DCF7"),
            (_, "CHECKING" | "DOWNLOADING" | "INSTALLING") => ("#2F545E", "#D6F0F5"),
            (_, "UPDATED" | "INSTALLED") => ("#2F5733", "#C9F0CC"),
            (_, "ERROR" | "PARSE_ERROR") => ("#632E2B", "#F9D0CD"),
            (_, "DISABLED") => ("#2A2E27", "#7D7B6E"),
            (_, _) => ("#394134", "#D8D2C0"),
        };
        (c(hex.0), c(hex.1))
    }
}

const fn c(s: &str) -> Color32 {
    let b = s.as_bytes();
    let r = hex_byte(b[1], b[2]);
    let g = hex_byte(b[3], b[4]);
    let bl = hex_byte(b[5], b[6]);
    Color32::from_rgb(r, g, bl)
}

const fn hex_nibble(ch: u8) -> u8 {
    match ch {
        b'0'..=b'9' => ch - b'0',
        b'a'..=b'f' => ch - b'a' + 10,
        b'A'..=b'F' => ch - b'A' + 10,
        _ => 0,
    }
}

const fn hex_byte(hi: u8, lo: u8) -> u8 {
    (hex_nibble(hi) << 4) | hex_nibble(lo)
}

pub const THEME_ORDER: &[&str] = &["gece", "bahar", "sonbahar", "kis"];

pub const THEME_GECE: Theme = Theme {
    key: "gece",
    sky_top: c("#162328"),
    sky_bottom: c("#262D22"),
    hill_back: c("#1F281E"),
    hill_front: c("#1B201A"),
    celestial: c("#E6B55C"),
    celestial_alt: c("#C9D6D5"),
    motif: "stars",
    bg: c("#1B201A"),
    surface: c("#252B22"),
    surface_alt: c("#2C3328"),
    surface_hover: c("#343D2F"),
    border: c("#3E4736"),
    wood: c("#5C4630"),
    accent: c("#E6B55C"),
    accent_dim: c("#B88F45"),
    text: c("#F2EBD9"),
    text_muted: c("#A3A08C"),
    green: c("#5D8A48"),
    blue: c("#3F6F7A"),
    danger: c("#9B443E"),
    log_bg: c("#141813"),
    log_info: c("#9FC4C9"),
    log_success: c("#A6D48F"),
    log_warning: c("#F2C879"),
    log_error: c("#E89A94"),
    dark_mode: true,
};

pub const THEME_BAHAR: Theme = Theme {
    key: "bahar",
    sky_top: c("#A9D3DF"),
    sky_bottom: c("#DCEDD2"),
    hill_back: c("#9DBD88"),
    hill_front: c("#ECEFE4"),
    celestial: c("#F2C14E"),
    celestial_alt: c("#FFFBF0"),
    motif: "day",
    bg: c("#ECEFE4"),
    surface: c("#F8F6EE"),
    surface_alt: c("#FFFFFF"),
    surface_hover: c("#EFF2E7"),
    border: c("#CFCBB8"),
    wood: c("#8C6A47"),
    accent: c("#C48224"),
    accent_dim: c("#D6A34E"),
    text: c("#2C2920"),
    text_muted: c("#6E6A59"),
    green: c("#4E803B"),
    blue: c("#3B7A8C"),
    danger: c("#B34A42"),
    log_bg: c("#E4E7DA"),
    log_info: c("#2D6270"),
    log_success: c("#346625"),
    log_warning: c("#9C6114"),
    log_error: c("#9E332B"),
    dark_mode: false,
};

pub const THEME_SONBAHAR: Theme = Theme {
    key: "sonbahar",
    sky_top: c("#362028"),
    sky_bottom: c("#2E221D"),
    hill_back: c("#291D19"),
    hill_front: c("#221917"),
    celestial: c("#EB9A49"),
    celestial_alt: c("#C95944"),
    motif: "autumn",
    bg: c("#221917"),
    surface: c("#2D221F"),
    surface_alt: c("#362925"),
    surface_hover: c("#42322D"),
    border: c("#523E35"),
    wood: c("#7A4832"),
    accent: c("#EB9A49"),
    accent_dim: c("#BA7634"),
    text: c("#F7EADC"),
    text_muted: c("#B59E8E"),
    green: c("#6D8743"),
    blue: c("#8F5143"),
    danger: c("#A83E3A"),
    log_bg: c("#181210"),
    log_info: c("#D9B491"),
    log_success: c("#B3CF82"),
    log_warning: c("#F2B86B"),
    log_error: c("#F0948E"),
    dark_mode: true,
};

pub const THEME_KIS: Theme = Theme {
    key: "kis",
    sky_top: c("#111C2B"),
    sky_bottom: c("#22303D"),
    hill_back: c("#1B2836"),
    hill_front: c("#17202B"),
    celestial: c("#E6C07B"),
    celestial_alt: c("#DCEEF7"),
    motif: "snow",
    bg: c("#17202B"),
    surface: c("#202B38"),
    surface_alt: c("#273444"),
    surface_hover: c("#314154"),
    border: c("#384B61"),
    wood: c("#594C3F"),
    accent: c("#8FC7DE"),
    accent_dim: c("#5B8DA3"),
    text: c("#EBF2F7"),
    text_muted: c("#95A7B8"),
    green: c("#4B8070"),
    blue: c("#3B698C"),
    danger: c("#9E484B"),
    log_bg: c("#111820"),
    log_info: c("#9BD0E6"),
    log_success: c("#9CD6BE"),
    log_warning: c("#F0CD86"),
    log_error: c("#F0A1A5"),
    dark_mode: true,
};

pub fn get_theme(key: &str) -> &'static Theme {
    match key {
        "bahar" => &THEME_BAHAR,
        "sonbahar" => &THEME_SONBAHAR,
        "kis" => &THEME_KIS,
        _ => &THEME_GECE,
    }
}

pub fn next_theme_key(current: &str) -> &'static str {
    let idx = THEME_ORDER.iter().position(|&k| k == current).unwrap_or(0);
    THEME_ORDER[(idx + 1) % THEME_ORDER.len()]
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let r = (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8;
    let g = (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8;
    let bl = (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8;
    Color32::from_rgb(r, g, bl)
}
