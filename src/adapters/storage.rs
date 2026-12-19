//! Settings file location and atomic, owner-only writes (the file holds API keys).
use crate::core::config::Settings;
use std::{
    io::Write,
    path::{Path, PathBuf},
};

pub const APP_ID: &str = "app.brewdash.soda.upstream";
const FILE: &str = "settings.json";

pub struct Storage {
    path: PathBuf,
}

impl Storage {
    /// Where settings live. Never fails: a TV app runs in a jail where some folders are not
    /// writable, so this tries several and ends with a temporary folder rather than refusing
    /// to start.
    pub fn new(webos: bool) -> Self {
        if let Some(path) = std::env::var_os("BREWDASH_SETTINGS") {
            return Self { path: path.into() };
        }
        let mut candidates = Vec::new();
        if webos {
            candidates.push(PathBuf::from("/media/developer").join(APP_ID));
            candidates.push(PathBuf::from("/media/developer/temp").join(APP_ID));
            candidates.push(PathBuf::from("/media/internal").join(format!(".{APP_ID}")));
            // The app's own data folder inside its installation.
            if let Some(dir) = std::env::current_exe()
                .ok()
                .and_then(|e| e.parent().map(Path::to_path_buf))
            {
                candidates.push(dir.join("data"));
            }
        }
        if let Some(base) = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
            .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))
        {
            candidates.push(base.join("brewdash"));
        }
        candidates.push(std::env::temp_dir().join(APP_ID));
        let dir = choose(&candidates).unwrap_or_else(std::env::temp_dir);
        Self {
            path: dir.join(FILE),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> Settings {
        match std::fs::read(&self.path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                eprintln!("BrewDash: ignoring unreadable settings: {error}");
                Settings::default()
            }),
            Err(_) => Settings::default(),
        }
    }

    pub fn save(&self, settings: &Settings) -> Result<(), String> {
        let mut settings = settings.clone();
        settings.version = Settings::VERSION;
        let bytes = serde_json::to_vec_pretty(&settings).map_err(|e| e.to_string())?;
        let dir = self.path.parent().ok_or("Invalid settings path")?;
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let temp = self.path.with_extension("json.tmp");
        {
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create(true).truncate(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options.open(&temp).map_err(|e| e.to_string())?;
            file.write_all(&bytes).map_err(|e| e.to_string())?;
            file.sync_all().map_err(|e| e.to_string())?;
        }
        std::fs::rename(&temp, &self.path).map_err(|e| e.to_string())
    }
}

/// The first folder that already holds settings, else the first writable one.
fn choose(candidates: &[PathBuf]) -> Option<PathBuf> {
    if let Some(found) = candidates.iter().find(|d| d.join(FILE).is_file()) {
        return Some(found.clone());
    }
    candidates
        .iter()
        .find(|dir| {
            std::fs::create_dir_all(dir).is_ok() && {
                let probe = dir.join(".probe");
                let ok = std::fs::write(&probe, b"").is_ok();
                let _ = std::fs::remove_file(probe);
                ok
            }
        })
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_folders_it_cannot_write() {
        let base = std::env::temp_dir().join(format!("brewdash-choose-{}", std::process::id()));
        // A file where a folder should be: create_dir_all fails, as in a read-only jail.
        std::fs::create_dir_all(&base).unwrap();
        let blocked = base.join("blocked");
        std::fs::write(&blocked, b"").unwrap();
        let usable = base.join("usable");
        assert_eq!(
            choose(&[blocked.join("sub"), usable.clone()]),
            Some(usable.clone())
        );
        std::fs::write(usable.join(FILE), b"{}").unwrap();
        let later = base.join("later");
        assert_eq!(
            choose(&[later, usable.clone()]),
            Some(usable),
            "existing settings win"
        );
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn round_trips_settings_through_disk() {
        let dir = std::env::temp_dir().join(format!("brewdash-test-{}", std::process::id()));
        let storage = Storage {
            path: dir.join(FILE),
        };
        let mut settings = Settings::default();
        settings.radarr.host = "10.0.0.5".into();
        settings.radarr.api_key = "secret".into();
        storage.save(&settings).unwrap();
        let loaded = storage.load();
        assert_eq!(loaded.radarr.host, "10.0.0.5");
        assert_eq!(loaded.version, Settings::VERSION);
        let _ = std::fs::remove_dir_all(dir);
    }
}
