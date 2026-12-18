//! Small, human-inspectable local state: reading preferences, recent files,
//! per-book progress and bookmarks. No book contents or credentials are stored.

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const STATE_VERSION: u32 = 1;
pub const DEFAULT_FONT_SIZE: f32 = 20.0;
pub const MIN_FONT_SIZE: f32 = 12.0;
pub const MAX_FONT_SIZE: f32 = 48.0;
pub const BUILTIN_FONT_LABEL: &str = "内置 Noto Sans SC";
pub const THEME_IDS: [&str; 6] = ["paper", "white", "green", "sepia", "gray", "dark"];

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Body text size in logical pixels.
    pub font_size: f32,
    /// One of [`THEME_IDS`].
    pub theme: String,
    /// [`BUILTIN_FONT_LABEL`] or a locally installed font family.
    pub font_family: String,
    pub toc_open: bool,
    /// Kept for reading state files written by v2.0.x. The v2.1 continuous
    /// reader always flows into the following chapter, so this flag is inert.
    pub auto_next: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            font_size: DEFAULT_FONT_SIZE,
            theme: "paper".to_string(),
            font_family: BUILTIN_FONT_LABEL.to_string(),
            toc_open: true,
            auto_next: true,
        }
    }
}

impl Settings {
    /// Values read from disk or from an older release are never trusted to be in range.
    pub fn sanitize(&mut self) {
        if !self.font_size.is_finite() {
            self.font_size = DEFAULT_FONT_SIZE;
        }
        self.font_size = self.font_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
        if !THEME_IDS.contains(&self.theme.as_str()) {
            self.theme = "paper".to_string();
        }
        if self.font_family.trim().is_empty() {
            self.font_family = BUILTIN_FONT_LABEL.to_string();
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RecentEntry {
    pub key: String,
    pub path: String,
    pub title: String,
    pub kind: String,
    pub last_opened: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    pub chapter: usize,
    /// Vertical scroll offset (logical pixels) inside the chapter.
    pub scroll: f32,
    pub updated_at: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Bookmark {
    pub chapter: usize,
    pub title: String,
    pub created_at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PersistedState {
    pub version: u32,
    pub settings: Settings,
    pub recent: Vec<RecentEntry>,
    pub progress: HashMap<String, Progress>,
    pub bookmarks: HashMap<String, Vec<Bookmark>>,
}

impl Default for PersistedState {
    fn default() -> Self {
        PersistedState {
            version: STATE_VERSION,
            settings: Settings::default(),
            recent: Vec::new(),
            progress: HashMap::new(),
            bookmarks: HashMap::new(),
        }
    }
}

pub struct StateStore {
    pub path: PathBuf,
    pub data: PersistedState,
}

impl StateStore {
    /// Load settings from the platform config directory. `DSH_READER_STATE_FILE`
    /// overrides the location (useful for portable runs and automated tests).
    pub fn load() -> StateStore {
        let path = state_path();
        let mut data = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<PersistedState>(&raw).ok())
            .unwrap_or_default();
        data.version = STATE_VERSION;
        data.settings.sanitize();
        data.recent.truncate(20);
        StateStore { path, data }
    }

    /// Write atomically (temp file + rename) so a crash cannot truncate the state.
    pub fn save(&self) -> Result<(), String> {
        let Some(parent) = self.path.parent() else {
            return Err("状态文件路径无效".to_string());
        };
        fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败: {}", e))?;
        let json = serde_json::to_string_pretty(&self.data).map_err(|e| e.to_string())?;
        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, json.as_bytes()).map_err(|e| format!("写入状态失败: {}", e))?;
        if let Err(first) = fs::rename(&tmp, &self.path) {
            // Windows may refuse to replace a file another process has open briefly.
            let _ = fs::remove_file(&self.path);
            fs::rename(&tmp, &self.path).map_err(|_| format!("保存状态失败: {}", first))?;
        }
        Ok(())
    }
}

pub fn state_path() -> PathBuf {
    if let Some(custom) = std::env::var_os("DSH_READER_STATE_FILE") {
        if !custom.is_empty() {
            return PathBuf::from(custom);
        }
    }
    if let Some(dirs) = ProjectDirs::from("io.github", "simon-sua", "dsh-reader") {
        return dirs.config_dir().join("state.json");
    }
    std::env::temp_dir().join("dsh-reader-state.json")
}

/// Stable key for per-book progress. Canonical paths keep the same book key
/// regardless of how the user spelled the path on the command line.
pub fn book_key(path: &Path) -> String {
    fs::canonicalize(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        let mut s = Settings::default();
        s.sanitize();
        assert_eq!(s.font_size, DEFAULT_FONT_SIZE);
        assert_eq!(s.theme, "paper");
        assert_eq!(s.font_family, BUILTIN_FONT_LABEL);
        assert!(s.toc_open && s.auto_next);
    }

    #[test]
    fn corrupt_settings_are_clamped() {
        let mut s = Settings {
            font_size: f32::NAN,
            theme: "neon".into(),
            font_family: "  ".into(),
            toc_open: true,
            auto_next: false,
        };
        s.sanitize();
        assert_eq!(s.font_size, DEFAULT_FONT_SIZE);
        assert_eq!(s.theme, "paper");
        assert_eq!(s.font_family, BUILTIN_FONT_LABEL);

        let mut s = Settings { font_size: 999.0, ..Settings::default() };
        s.sanitize();
        assert_eq!(s.font_size, MAX_FONT_SIZE);
        let mut s = Settings { font_size: -3.0, ..Settings::default() };
        s.sanitize();
        assert_eq!(s.font_size, MIN_FONT_SIZE);
    }

    #[test]
    fn older_partial_state_still_loads() {
        let raw = r#"{"version":0,"settings":{"font_size":26,"theme":"dark"},"recent":[],"progress":{"x":{"chapter":3,"scroll":120.0}}} "#;
        let mut state: PersistedState = serde_json::from_str(raw).expect("parse old state");
        state.settings.sanitize();
        assert_eq!(state.settings.font_size, 26.0);
        assert_eq!(state.settings.theme, "dark");
        assert!(state.settings.font_family.starts_with("内置"));
        assert!(state.settings.auto_next);
        assert_eq!(state.progress["x"].chapter, 3);
        assert!(state.bookmarks.is_empty());
    }
}
