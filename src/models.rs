use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModStatus {
    Scanned,
    NoNexusId,
    Checking,
    UpToDate,
    UpdateAvailable,
    Queued,
    NewMod,
    Downloading,
    Installing,
    Updated,
    Installed,
    Error,
    ParseError,
    Disabled,
}

impl ModStatus {
    pub fn key(self) -> &'static str {
        match self {
            Self::Scanned => "SCANNED",
            Self::NoNexusId => "NO_NEXUS_ID",
            Self::Checking => "CHECKING",
            Self::UpToDate => "UP_TO_DATE",
            Self::UpdateAvailable => "UPDATE_AVAILABLE",
            Self::Queued => "QUEUED",
            Self::NewMod => "NEW_MOD",
            Self::Downloading => "DOWNLOADING",
            Self::Installing => "INSTALLING",
            Self::Updated => "UPDATED",
            Self::Installed => "INSTALLED",
            Self::Error => "ERROR",
            Self::ParseError => "PARSE_ERROR",
            Self::Disabled => "DISABLED",
        }
    }

    pub fn sort_priority(self) -> u8 {
        match self {
            Self::UpdateAvailable => 0,
            Self::Queued | Self::NewMod => 1,
            Self::Downloading | Self::Installing | Self::Checking => 2,
            Self::Error | Self::ParseError => 3,
            Self::Updated | Self::Installed => 4,
            Self::UpToDate => 5,
            Self::Scanned => 6,
            Self::NoNexusId => 7,
            Self::Disabled => 8,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LocalMod {
    pub name: String,
    pub version: String,
    pub unique_id: String,
    pub folder_path: PathBuf,
    pub manifest_path: PathBuf,
    pub mods_root: PathBuf,
    pub nexus_id: Option<u64>,
    pub is_content_pack: bool,
    pub enabled: bool,
    pub parse_error: Option<String>,
}

impl LocalMod {
    pub fn relative_path(&self) -> PathBuf {
        self.folder_path
            .strip_prefix(&self.mods_root)
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|_| {
                self.folder_path
                    .file_name()
                    .map(PathBuf::from)
                    .unwrap_or_default()
            })
    }
}

#[derive(Debug, Clone)]
pub struct RemoteFileInfo {
    pub file_id: Option<u64>,
    pub name: String,
    pub version: String,
    pub size_bytes: u64,
    pub date: i64,
}

#[derive(Debug, Clone)]
pub struct ModEntry {
    pub key: String,
    pub display_name: String,
    pub nexus_id: Option<u64>,
    pub local_mods: Vec<LocalMod>,
    pub local_version: String,
    pub remote_version: String,
    pub remote_file: Option<RemoteFileInfo>,
    pub status: ModStatus,
    pub message: String,
    pub selected: bool,
    pub is_new_mod: bool,
    pub enabled: bool,
}

impl ModEntry {
    pub fn nexus_files_url(&self) -> Option<String> {
        self.nexus_id
            .map(|id| format!("https://www.nexusmods.com/stardewvalley/mods/{id}?tab=files"))
    }

    pub fn is_pack(&self) -> bool {
        self.local_mods.len() > 1
    }
}

#[derive(Debug, Clone)]
pub struct NexusModSummary {
    pub mod_id: u64,
    pub name: String,
    pub version: String,
    pub summary: String,
    pub author: String,
    pub endorsements: u64,
    pub downloads: u64,
    pub adult_content: bool,
}

impl NexusModSummary {
    pub fn files_url(&self) -> String {
        format!(
            "https://www.nexusmods.com/stardewvalley/mods/{}?tab=files",
            self.mod_id
        )
    }
}

#[derive(Debug, Clone)]
pub struct NexusRequirement {
    pub mod_id: u64,
    pub mod_name: String,
    pub notes: String,
}

impl NexusRequirement {
    pub fn is_smapi(&self) -> bool {
        self.mod_id == 2400
    }

    pub fn files_url(&self) -> String {
        format!(
            "https://www.nexusmods.com/stardewvalley/mods/{}?tab=files",
            self.mod_id
        )
    }
}

#[derive(Debug, Clone)]
pub struct MissingRequirement {
    pub requirement: NexusRequirement,
    pub needed_by: Vec<String>,
    pub summary: Option<NexusModSummary>,
}

#[derive(Debug, Clone)]
pub struct SmapiWarning {
    pub needed_by: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Success,
    Warning,
    Error,
}
