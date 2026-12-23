//! Moving an installation from before the rename (change videoanalyse-name): the settings
//! folder `SpielWERK` becomes `TeamWERK-VideoAnalyse`, the games folder `~/SpielWERK` becomes
//! `~/TeamWERK`. Runs once at start, before the settings are read; `hb relocate` then rewrites
//! the paths inside the runs (Library::new).

use std::fs;
use std::path::{Path, PathBuf};

/// What moved.
#[derive(Debug, Default, PartialEq)]
pub struct Moved {
    /// the settings folder: files taken over
    pub config_files: usize,
    /// the games folder: from, to
    pub games: Option<(PathBuf, PathBuf)>,
}

/// Moves the files of `old_cfg` into `new_cfg` (those not there yet) and `old_games` to
/// `new_games` if that does not exist yet. Renames only: nothing is copied (videos are large;
/// on another drive the folder stays where it is).
pub fn run(old_cfg: &Path, new_cfg: &Path, old_games: &Path, new_games: &Path) -> Moved {
    let mut m = Moved::default();
    if let Ok(rd) = fs::read_dir(old_cfg) {
        let _ = fs::create_dir_all(new_cfg);
        for e in rd.flatten() {
            let to = new_cfg.join(e.file_name());
            if !to.exists() && fs::rename(e.path(), &to).is_ok() {
                m.config_files += 1;
            }
        }
        // only if empty now
        let _ = fs::remove_dir(old_cfg);
    }
    if old_games.is_dir() && !new_games.exists() && fs::rename(old_games, new_games).is_ok() {
        m.games = Some((old_games.to_path_buf(), new_games.to_path_buf()));
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_once_and_keeps_what_is_there() {
        let t = std::env::temp_dir().join(format!("va-migrate-{}", std::process::id()));
        let _ = fs::remove_dir_all(&t);
        let (oc, nc, og, ng) = (
            t.join("cfg/SpielWERK"),
            t.join("cfg/TeamWERK-VideoAnalyse"),
            t.join("SpielWERK"),
            t.join("TeamWERK"),
        );
        fs::create_dir_all(&oc).unwrap();
        fs::write(oc.join("settings.json"), "{}").unwrap();
        fs::write(oc.join("laufzeiten.json"), "alt").unwrap();
        // hb wrote new run times already: they stay
        fs::create_dir_all(&nc).unwrap();
        fs::write(nc.join("laufzeiten.json"), "neu").unwrap();
        fs::create_dir_all(og.join("spiele/a")).unwrap();
        let m = run(&oc, &nc, &og, &ng);
        assert_eq!(m.config_files, 1);
        assert_eq!(m.games, Some((og.clone(), ng.clone())));
        assert!(nc.join("settings.json").exists() && ng.join("spiele/a").is_dir() && !og.exists());
        assert_eq!(fs::read_to_string(nc.join("laufzeiten.json")).unwrap(), "neu");
        // the second start: nothing to do
        assert_eq!(run(&oc, &nc, &og, &ng), Moved::default());
        // both games folders exist: nothing moves
        fs::create_dir_all(og.join("spiele/b")).unwrap();
        assert_eq!(run(&oc, &nc, &og, &ng).games, None);
        assert!(og.join("spiele/b").is_dir());
        let _ = fs::remove_dir_all(&t);
    }
}
