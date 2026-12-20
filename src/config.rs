// SaveManager — configuration persistante.
//
// Trois réglages seulement :
//   - `live_dir`  : le dossier des saves que le jeu lit (choisi par le joueur) ;
//   - `language`  : « auto » (langue du système) ou un code de langue ;
//   - `ui_scale`  : 0 = automatique (échelle de Windows), sinon un facteur
//                   de zoom (1.0 = 100 %).
//
// Le dossier SaveManager (avec ses deux sous-dossiers Saves et Current)
// n'est jamais configuré : il est créé à côté de `live_dir`.

use crate::saves::{Layout, SaveError};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Les facteurs de zoom proposés dans les options.
pub const SCALE_STEPS: [f32; 8] = [0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0];
pub const SCALE_MIN: f32 = 0.6;
pub const SCALE_MAX: f32 = 2.5;

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    /// Le dossier de sauvegarde actif du portage (celui que le jeu lit).
    pub live_dir: String,
    /// « auto » ou un code de langue (fr, en, es, de, it, pt, ru).
    pub language: String,
    /// 0 = automatique ; sinon le facteur de zoom de l'interface.
    pub ui_scale: f32,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            live_dir: String::new(),
            language: "auto".into(),
            ui_scale: 0.0,
        }
    }
}

impl Config {
    pub fn is_complete(&self) -> bool {
        !self.live_dir.trim().is_empty()
    }

    /// Le zoom à appliquer (1.0 en automatique : egui suit déjà l'échelle
    /// de Windows).
    pub fn zoom(&self) -> f32 {
        if self.ui_scale <= 0.0 {
            1.0
        } else {
            self.ui_scale.clamp(SCALE_MIN, SCALE_MAX)
        }
    }

    /// Tous les dossiers dérivés du dossier des saves. SaveManager est
    /// créé à côté : même parent, donc même volume, ce qui garantit que
    /// les déplacements sont de simples renommages.
    pub fn layout(&self) -> Result<Layout, SaveError> {
        let live = PathBuf::from(self.live_dir.trim());
        if self.live_dir.trim().is_empty() {
            return Err(SaveError::NeedPath);
        }
        let parent = live
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .ok_or_else(|| SaveError::NoParent(live.display().to_string()))?;
        let manager = parent.join("SaveManager");
        Ok(Layout {
            saves: manager.join("Saves"),
            current: manager.join("Current"),
            journal: manager.join("journal.log"),
            manager,
            live,
        })
    }
}

const FILE_NAME: &str = "SaveManager.json";

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
}

fn appdata_path() -> PathBuf {
    let base = std::env::var("APPDATA")
        .or_else(|_| std::env::var("XDG_CONFIG_HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    // Même emplacement que le prototype : son config.json reste lu.
    base.join("GTA6SaveManager").join("config.json")
}

fn dir_is_writable(dir: &Path) -> bool {
    let probe = dir.join(".savemanager-write-test");
    let ok = fs::write(&probe, b"").is_ok();
    // Le fichier de test est celui de l'outil : seul fichier qu'il retire.
    let _ = fs::remove_file(&probe);
    ok
}

/// Où lire / écrire la configuration : à côté de l'exe (version
/// portable) si possible, sinon dans le profil de l'utilisateur. Un
/// fichier déjà existant l'emporte.
pub fn config_path() -> PathBuf {
    let beside_exe = exe_dir().map(|d| d.join(FILE_NAME));
    let roaming = appdata_path();
    if let Some(p) = &beside_exe
        && p.is_file()
    {
        return p.clone();
    }
    if roaming.is_file() {
        return roaming;
    }
    match (exe_dir(), beside_exe) {
        (Some(dir), Some(p)) if dir_is_writable(&dir) => p,
        _ => roaming,
    }
}

pub fn load() -> Config {
    let path = config_path();
    let Ok(data) = fs::read_to_string(&path) else {
        return Config::default();
    };
    match serde_json::from_str(&data) {
        Ok(config) => config,
        Err(_) => {
            // Réglages illisibles : on en garde une copie avant de repartir
            // des valeurs par défaut.
            let _ = fs::copy(&path, path.with_extension("json.bad"));
            Config::default()
        }
    }
}

pub fn save(config: &Config) -> Result<(), String> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("config : {e}"))?;
    }
    let data = serde_json::to_string_pretty(config).map_err(|e| format!("config : {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, &data).map_err(|e| format!("config : {e}"))?;
    // rename remplace le fichier de configuration précédent (l'outil ne
    // supprime jamais de données du joueur : ceci n'en est pas).
    fs::rename(&tmp, &path).map_err(|e| format!("config : {e}"))?;
    Ok(())
}

/// Un emplacement de sauvegarde actif connu du portage, par launcher.
pub struct KnownLocation {
    pub launcher: &'static str,
    pub path: PathBuf,
}

/// Les emplacements actifs connus des launchers du portage qui existent
/// sur cette machine. Chacun stocke les saves du joueur sous
/// `data/7952987A/saves` — la détection épargne la saisie manuelle.
pub fn known_locations() -> Vec<KnownLocation> {
    let local = std::env::var("LOCALAPPDATA").map(PathBuf::from).ok();
    let roaming = std::env::var("APPDATA").map(PathBuf::from).ok();
    let candidates: [(&'static str, Option<PathBuf>); 3] = [
        ("darner", local.as_ref().map(|p| p.join("darner"))),
        ("victory", local.as_ref().map(|p| p.join("victory"))),
        ("vodka", roaming.as_ref().map(|p| p.join("app.skuza.vodka"))),
    ];
    candidates
        .into_iter()
        .filter_map(|(launcher, base)| {
            let path = base?.join("data").join("7952987A").join("saves");
            path.is_dir().then_some(KnownLocation { launcher, path })
        })
        .collect()
}

/// L'emplacement détecté le plus récemment écrit — le défaut le plus
/// probable au premier lancement.
pub fn best_guess_live() -> Option<PathBuf> {
    known_locations()
        .into_iter()
        .max_by_key(|k| {
            crate::saves::latest_modified(&k.path)
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0)
        })
        .map(|k| k.path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_puts_savemanager_next_to_the_saves() {
        let cfg = Config {
            live_dir: "/data/7952987A/saves".into(),
            ..Config::default()
        };
        let l = cfg.layout().unwrap();
        assert_eq!(l.manager, PathBuf::from("/data/7952987A/SaveManager"));
        assert_eq!(l.saves, PathBuf::from("/data/7952987A/SaveManager/Saves"));
        assert_eq!(
            l.current,
            PathBuf::from("/data/7952987A/SaveManager/Current")
        );
    }

    #[test]
    fn old_configs_still_load() {
        let cfg: Config = serde_json::from_str(
            r#"{"storage_dir":"/zips","library_dir":"/x","live_dir":"/a/b/saves"}"#,
        )
        .unwrap();
        assert_eq!(cfg.live_dir, "/a/b/saves");
        assert_eq!(cfg.language, "auto");
        assert_eq!(cfg.zoom(), 1.0);
    }

    #[test]
    fn zoom_is_clamped() {
        let mut cfg = Config::default();
        assert_eq!(cfg.zoom(), 1.0);
        cfg.ui_scale = 9.0;
        assert_eq!(cfg.zoom(), SCALE_MAX);
        cfg.ui_scale = 1.25;
        assert_eq!(cfg.zoom(), 1.25);
    }
}
