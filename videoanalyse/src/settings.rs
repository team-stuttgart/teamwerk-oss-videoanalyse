//! Settings of TeamWERK-VideoAnalyse: TeamWERK server and e-mail (never the password or a token; with
//! "stay signed in" hb keeps the refresh token in the system keychain), games folder, further
//! folders, last opened game. Stored as JSON in the user's config folder.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Settings {
    #[serde(default)]
    pub server: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub folder: Option<PathBuf>,
    #[serde(default)]
    pub extra_folders: Vec<PathBuf>,
    #[serde(default)]
    pub last: Option<PathBuf>,
    /// "stay signed in" (change remember-login); unset means yes
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remember: Option<bool>,
    /// games moved from the first to the second folder, their paths not yet rewritten
    /// (change videoanalyse-name; cleared once `hb relocate` succeeded)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relocate: Option<(PathBuf, PathBuf)>,
}

/// Folder of the games below the home folder, and its name before the rename.
pub const GAMES_ROOT: &str = "TeamWERK";
pub const OLD_GAMES_ROOT: &str = "SpielWERK";

/// The user's home folder (`%USERPROFILE%` on Windows, which has no `HOME`).
pub fn home() -> PathBuf {
    let k = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(k).map(PathBuf::from).unwrap_or_default()
}

/// The folder of the app in the system's config folder: `~/Library/Application
/// Support/TeamWERK-VideoAnalyse` (macOS), `%APPDATA%\TeamWERK-VideoAnalyse` (Windows), else
/// `$XDG_CONFIG_HOME/teamwerk-videoanalyse` or `~/.config/teamwerk-videoanalyse`. old: the folder
/// before the rename (`SpielWERK`, `spielwerk`).
pub fn config_dir(old: bool) -> PathBuf {
    let home = home();
    let (base, name) = if cfg!(windows) {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData").join("Roaming"));
        (base, if old { "SpielWERK" } else { "TeamWERK-VideoAnalyse" })
    } else if cfg!(target_os = "macos") {
        (
            home.join("Library/Application Support"),
            if old { "SpielWERK" } else { "TeamWERK-VideoAnalyse" },
        )
    } else {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"));
        (base, if old { "spielwerk" } else { "teamwerk-videoanalyse" })
    };
    base.join(name)
}

/// `settings.json` in `config_dir`; `SPIELWERK_SETTINGS` overrides the path (tests, scripts).
pub fn path() -> PathBuf {
    if let Some(p) = std::env::var_os("SPIELWERK_SETTINGS") {
        return PathBuf::from(p);
    }
    config_dir(false).join("settings.json")
}

impl Settings {
    /// Stay signed in at TeamWERK (default yes).
    pub fn remember(&self) -> bool {
        self.remember.unwrap_or(true)
    }

    pub fn load(p: &Path) -> Settings {
        std::fs::read_to_string(p)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, p: &Path) -> Result<(), String> {
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        let txt = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp = p.with_extension("json.tmp");
        std::fs::write(&tmp, txt + "\n").map_err(|e| format!("{}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, p).map_err(|e| format!("{}: {e}", p.display()))
    }

    /// The games folder (default `~/TeamWERK/spiele`).
    pub fn games_folder(&self) -> PathBuf {
        self.folder
            .clone()
            .unwrap_or_else(|| home().join(GAMES_ROOT).join("spiele"))
    }

    /// Paths below `from` now lie below `to` (the games folder moved).
    pub fn move_paths(&mut self, from: &Path, to: &Path) {
        let mv = |p: &Path| match p.strip_prefix(from) {
            Ok(rest) => to.join(rest),
            Err(_) => p.to_path_buf(),
        };
        self.folder = self.folder.as_deref().map(mv);
        self.last = self.last.as_deref().map(mv);
        let mut extra: Vec<PathBuf> = Vec::new();
        for f in self.extra_folders.iter().map(|f| mv(f)) {
            if !extra.contains(&f) {
                extra.push(f);
            }
        }
        self.extra_folders = extra;
    }

    /// All folders to search for games.
    pub fn folders(&self) -> Vec<PathBuf> {
        let mut v = vec![self.games_folder()];
        for f in &self.extra_folders {
            if !v.contains(f) {
                v.push(f.clone());
            }
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_without_password() {
        let dir = std::env::temp_dir().join(format!("spielwerk-settings-{}", std::process::id()));
        let p = dir.join("sub/settings.json");
        let s = Settings {
            server: "https://tw.example.org".into(),
            email: "trainer@example.org".into(),
            folder: Some(dir.join("spiele")),
            extra_folders: vec![dir.join("runs")],
            last: None,
            remember: Some(true),
            relocate: None,
        };
        s.save(&p).unwrap();
        let txt = std::fs::read_to_string(&p).unwrap();
        assert!(!txt.contains("password") && !txt.contains("token"));
        assert_eq!(Settings::load(&p), s);
        assert_eq!(s.folders().len(), 2);
        assert_eq!(Settings::load(&dir.join("fehlt.json")), Settings::default());
        assert!(Settings::default().remember());
        let mut m = Settings {
            folder: Some("/h/SpielWERK/spiele".into()),
            extra_folders: vec!["/h/SpielWERK/spiele".into(), "/h/TeamWERK/spiele".into(), "/x".into()],
            last: Some("/h/SpielWERK/spiele/a".into()),
            ..Default::default()
        };
        m.move_paths(Path::new("/h/SpielWERK"), Path::new("/h/TeamWERK"));
        assert_eq!(m.folder, Some("/h/TeamWERK/spiele".into()));
        assert_eq!(
            m.extra_folders,
            vec![PathBuf::from("/h/TeamWERK/spiele"), PathBuf::from("/x")]
        );
        assert_eq!(m.last, Some("/h/TeamWERK/spiele/a".into()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
