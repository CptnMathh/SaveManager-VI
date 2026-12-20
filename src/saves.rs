// SaveManager — la mécanique des sauvegardes.
//
// RÈGLE D'OR : RIEN NE SE PERD, RIEN NE SE SUPPRIME.
//
// ── Les dossiers ────────────────────────────────────────────────────────
//   SaveManager\Saves    les saves du joueur, un .zip par nom (« Jason »,
//                        « 100% »…) : toujours la DERNIÈRE version.
//   SaveManager\Current  tout ce qui a été remplacé : les anciennes
//                        versions (.zip) et les anciens dossiers actifs.
//
// ── La save active ──────────────────────────────────────────────────────
// Le jeu lit un dossier (`live`). On sait quelle save il contient en
// comparant son CONTENU (empreinte SHA-256 de chaque fichier) à celui des
// .zip connus :
//   Saved       identique à un .zip de Saves ;
//   OldVersion  identique à une ancienne version rangée dans Current ;
//   Modified    différent, mais des fichiers ont été écrits depuis le
//               dernier chargement : le joueur a joué dessus ;
//   Unknown     différent de tout et pas écrit depuis : une save qu'on ne
//               connaît pas (copiée à la main, par exemple).
// Un petit fichier `state.json` retient quelle save on a chargée en
// dernier, pour reconnaître « Modified ».
//
// ── Un changement de save ───────────────────────────────────────────────
//   1. l'archive à charger est lue en entier (CRC) ;
//   2. on refuse si le jeu tient des fichiers ouverts ;
//   3. elle est extraite dans un dossier temporaire et vérifiée
//      (empreinte identique à celle du .zip) ;
//   4. la save active est archivée AVANT tout changement, sous SON nom :
//        Modified  → le .zip du même nom est mis à jour ; l'ancienne
//                    version part dans Current, jamais écrasée ;
//        Unknown   → nouveau .zip « Save <date de dernière modif> » ;
//        Saved     → déjà archivée, rien à faire ;
//      le zip est relu et comparé octet par octet à la source ;
//   5. l'ancien contenu est DÉPLACÉ (renommage, pas de copie) dans
//      Current, puis le nouveau contenu prend sa place ; si une étape
//      échoue, tout est remis comme avant.
//
// Une seule opération à la fois : un verrou (`.lock`) protège aussi contre
// une seconde instance du programme.
//
// Le programme n'appelle jamais `remove_dir_all` sur des données du
// joueur. Les seuls retraits sont ceux de fichiers / dossiers qu'il vient
// lui-même de créer pour l'opération en cours (fichier .part, dossier
// temporaire .staging-…), ou de dossiers vides.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read, Seek, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Au-delà, le dossier choisi n'est sûrement pas un dossier de saves
/// (mauvais dossier : on refuse d'y toucher).
pub const MAX_LIVE_FILES: u64 = 10_000;
pub const MAX_LIVE_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// Tous les dossiers utilisés par l'outil.
#[derive(Clone, Debug)]
pub struct Layout {
    /// Le dossier des saves que lit le jeu.
    pub live: PathBuf,
    /// …\SaveManager, créé à côté de `live`.
    pub manager: PathBuf,
    /// manager\Saves : les saves du joueur (.zip, un par nom).
    pub saves: PathBuf,
    /// manager\Current : les anciennes versions et anciens dossiers actifs.
    pub current: PathBuf,
    /// manager\journal.log
    pub journal: PathBuf,
}

impl Layout {
    pub fn ensure_dirs(&self) -> Result<(), SaveError> {
        for dir in [&self.manager, &self.saves, &self.current] {
            fs::create_dir_all(dir)
                .map_err(|e| SaveError::Io(format!("{} : {e}", dir.display())))?;
        }
        Ok(())
    }

    pub fn state_path(&self) -> PathBuf {
        self.manager.join("state.json")
    }

    pub fn lock_path(&self) -> PathBuf {
        self.manager.join(".lock")
    }

    /// Le nom du dossier des saves du jeu (en général « saves »). Dans un
    /// .zip, c'est le repère qui dit où commence le vrai contenu.
    pub fn anchor(&self) -> String {
        self.live
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "saves".to_string())
    }
}

#[derive(Debug, Clone)]
pub enum SaveError {
    NeedPath,
    NoParent(String),
    LiveMissing(String),
    LiveEmpty,
    /// Le dossier choisi est énorme : ce n'est pas un dossier de saves.
    TooBig,
    ZipInvalid(String),
    /// Le .zip demandé n'est ni dans Saves ni dans Current.
    NotInLibrary,
    RenameInvalid,
    RenameExists(String),
    GameRunning(usize),
    /// Une autre instance de SaveManager travaille sur ces saves.
    Busy,
    Backup(String),
    Extract(String),
    Swap(String),
    /// Échec de la mise en place ET du retour arrière : le chemin donné
    /// contient l'ancienne save, intacte.
    SwapCritical(String),
    Io(String),
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

// ───────────────────────────── progression ─────────────────────────────

/// Les étapes d'une opération, pour l'affichage de la progression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Scan,
    Check,
    Lock,
    Extract,
    Identify,
    Archive,
    Copy,
    Swap,
    Rename,
    Finish,
}

/// Le genre d'opération : détermine le poids de chaque étape dans la
/// barre de progression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    Scan,
    Load,
    Archive,
    Import,
    Rename,
}

impl Plan {
    fn steps(self) -> &'static [(Step, f32)] {
        match self {
            Plan::Scan => &[(Step::Scan, 1.0)],
            Plan::Load => &[
                (Step::Check, 0.15),
                (Step::Lock, 0.02),
                (Step::Extract, 0.28),
                (Step::Identify, 0.08),
                (Step::Archive, 0.27),
                (Step::Swap, 0.12),
                (Step::Finish, 0.08),
            ],
            Plan::Archive => &[
                (Step::Lock, 0.03),
                (Step::Identify, 0.17),
                (Step::Archive, 0.70),
                (Step::Finish, 0.10),
            ],
            Plan::Import => &[(Step::Check, 0.35), (Step::Copy, 0.55), (Step::Finish, 0.10)],
            Plan::Rename => &[(Step::Rename, 1.0)],
        }
    }
}

/// L'avancement global (0..1) quand `step` est fini à `frac` (0..1).
pub fn overall(plan: Plan, step: Step, frac: f32) -> f32 {
    let mut acc = 0.0;
    for (s, w) in plan.steps() {
        if *s == step {
            return (acc + w * frac.clamp(0.0, 1.0)).min(1.0);
        }
        acc += w;
    }
    acc.min(1.0)
}

pub type Report<'a> = &'a mut dyn FnMut(Step, f32);

// ───────────────────────────── résultats ───────────────────────────────

/// Ce qui est arrivé à l'ancienne save active pendant un chargement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Archived {
    /// L'emplacement actif était vide.
    Nothing,
    /// Elle était déjà archivée sous ce nom : rien à faire.
    AlreadyStored(String),
    /// Elle a mis à jour la save de ce nom (l'ancienne version est dans
    /// Current).
    Updated(String),
    /// Save inconnue : archivée sous ce nom par défaut, à renommer.
    New(String),
    /// On a rechargé la save active : la progression est gardée dans
    /// Current sous ce nom.
    ProgressKept(String),
    /// La save demandée était déjà la save active : rien n'a changé.
    AlreadyActive,
}

#[derive(Clone, Debug)]
pub struct LoadOutcome {
    /// Le nom (de save) désormais actif.
    pub loaded: String,
    pub archived: Archived,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArchiveOutcome {
    /// Rien à faire : elle était déjà archivée sous ce nom.
    AlreadySaved(String),
    /// Archivée sous ce nom ; `replaced` est vrai si une version plus
    /// ancienne du même nom a été rangée dans Current.
    Archived { name: String, replaced: bool },
    /// Save inconnue archivée sous un nom par défaut.
    New(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Le dossier Saves.
    Saves,
    /// Le dossier Current : les anciennes versions.
    Current,
}

/// Une archive trouvée dans Saves ou Current.
#[derive(Clone, Debug)]
pub struct ZipInfo {
    pub name: String,
    /// Le nom de la save, sans « .zip » et sans l'horodatage des anciennes
    /// versions : « Jason », « 100% »…
    pub slot: String,
    pub path: PathBuf,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub origin: Origin,
    /// Nombre de fichiers si l'archive est lisible (et son contenu intact).
    pub entries: Option<usize>,
    /// Empreinte de son contenu.
    pub fingerprint: Option<String>,
}

impl ZipInfo {
    pub fn readable(&self) -> bool {
        self.entries.is_some()
    }
}

/// Ce que contient le dossier actif, par rapport aux saves connues.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LiveStatus {
    Missing,
    Empty,
    /// Dossier énorme : pas un dossier de saves.
    TooBig,
    /// Fichiers illisibles (le jeu les tient ouverts ?).
    Unreadable(String),
    /// Identique au .zip de Saves de ce nom.
    Saved(String),
    /// Identique à une ancienne version (dans Current) de cette save.
    OldVersion(String),
    /// Basée sur cette save, mais modifiée depuis (le joueur a joué).
    Modified(String),
    /// Ne correspond à aucune save connue ; nom proposé par défaut.
    Unknown { suggested: String },
}

#[derive(Clone, Debug)]
pub struct LiveInfo {
    pub status: LiveStatus,
    pub files: u64,
    pub bytes: u64,
    pub last_modified: Option<SystemTime>,
    /// Empreinte du contenu actuel (absente si vide ou illisible).
    pub fingerprint: Option<String>,
}

/// Tout ce que l'interface affiche, lu en une fois.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub saves: Vec<ZipInfo>,
    pub history: Vec<ZipInfo>,
    pub live: LiveInfo,
    /// Dossiers temporaires d'une opération interrompue (jamais touchés).
    pub leftovers: Vec<PathBuf>,
}

// ───────────────────────── empreintes de contenu ───────────────────────

fn hash_reader(r: &mut dyn Read) -> io::Result<[u8; 32]> {
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().into())
}

/// L'empreinte d'un ensemble de fichiers (chemin relatif → hash).
fn combine(items: &BTreeMap<String, [u8; 32]>) -> String {
    let mut hasher = Sha256::new();
    for (rel, digest) in items {
        hasher.update((rel.len() as u64).to_le_bytes());
        hasher.update(rel.as_bytes());
        hasher.update(digest);
    }
    format!("{:x}", hasher.finalize())
}

/// L'empreinte du contenu d'un dossier (les fichiers seulement).
pub fn dir_fingerprint(dir: &Path, report: &mut dyn FnMut(f32)) -> Result<String, String> {
    let (files, _) = list_tree(dir)?;
    let total = files.len().max(1) as f32;
    let mut items = BTreeMap::new();
    for (i, (rel, path)) in files.iter().enumerate() {
        let mut f = fs::File::open(path).map_err(|e| format!("{} : {e}", path.display()))?;
        let digest = hash_reader(&mut f).map_err(|e| format!("{} : {e}", path.display()))?;
        items.insert(rel.clone(), digest);
        report((i + 1) as f32 / total);
    }
    Ok(combine(&items))
}

fn rel_string(rel: &Path) -> String {
    rel.components()
        .filter_map(|c| match c {
            Component::Normal(n) => Some(n.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// L'empreinte du contenu d'un .zip, calculée comme celle d'un dossier
/// (donc comparable), après la même normalisation qu'à l'extraction. Lit
/// chaque entrée jusqu'au bout : le CRC est vérifié. Retourne aussi le
/// nombre de fichiers. Ne touche à rien.
pub fn zip_fingerprint(
    path: &Path,
    anchor: &str,
    report: &mut dyn FnMut(f32),
) -> Result<(String, usize), String> {
    let file = fs::File::open(path).map_err(|e| format!("{} : {e}", path.display()))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let plan = plan_zip(&mut archive, anchor)?;
    let total = plan.iter().filter(|e| !e.is_dir).count().max(1) as f32;
    let mut items = BTreeMap::new();
    for e in plan.iter().filter(|e| !e.is_dir) {
        let mut entry = archive
            .by_index(e.index)
            .map_err(|err| format!("entrée {} : {err}", e.index))?;
        let digest = hash_reader(&mut entry)
            .map_err(|err| format!("entrée « {} » corrompue : {err}", entry.name()))?;
        items.insert(rel_string(&e.rel), digest);
        report(items.len() as f32 / total);
    }
    Ok((combine(&items), items.len()))
}

/// Lit un .zip jusqu'au bout et compte ses fichiers (CRC vérifié).
pub fn inspect_zip(path: &Path, anchor: &str) -> Result<usize, String> {
    zip_fingerprint(path, anchor, &mut |_| {}).map(|(_, n)| n)
}

// ───────────────────────── scan & statistiques ─────────────────────────

/// Nombre de fichiers et taille totale d'un dossier (récursif).
pub fn dir_stats(dir: &Path) -> (u64, u64) {
    let (files, bytes, _) = dir_stats_capped(dir, u64::MAX);
    (files, bytes)
}

/// Comme `dir_stats`, mais s'arrête dès que `max_files` est dépassé ; le
/// troisième élément dit si c'est le cas.
pub fn dir_stats_capped(dir: &Path, max_files: u64) -> (u64, u64, bool) {
    let mut files = 0u64;
    let mut bytes = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.is_file() {
                files += 1;
                bytes += entry.metadata().map(|m| m.len()).unwrap_or(0);
                if files > max_files {
                    return (files, bytes, true);
                }
            }
        }
    }
    (files, bytes, false)
}

pub fn dir_has_files(dir: &Path) -> bool {
    dir_stats(dir).0 > 0
}

/// La date de modification la plus récente d'un fichier du dossier.
pub fn latest_modified(dir: &Path) -> Option<SystemTime> {
    let mut latest: Option<SystemTime> = None;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if let Ok(meta) = entry.metadata()
                && let Ok(t) = meta.modified()
                && latest.is_none_or(|l| t > l)
            {
                latest = Some(t);
            }
        }
    }
    latest
}

fn secs(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Vérifie qu'un dossier peut servir de dossier de saves : il existe et
/// il n'est pas énorme.
pub fn check_live_folder(path: &Path) -> Result<(), SaveError> {
    if !path.is_dir() {
        return Err(SaveError::LiveMissing(path.display().to_string()));
    }
    if dir_stats_capped(path, MAX_LIVE_FILES).2 || dir_stats(path).1 > MAX_LIVE_BYTES {
        return Err(SaveError::TooBig);
    }
    Ok(())
}

/// Les fichiers du dossier actif qu'on ne peut pas ouvrir en écriture :
/// le signe que le jeu tourne et les tient ouverts. (Les fichiers
/// simplement en lecture seule ne comptent pas.)
pub fn locked_files(live: &Path) -> Vec<PathBuf> {
    let mut locked = Vec::new();
    let mut stack = vec![live.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.is_file() {
                let readonly = entry
                    .metadata()
                    .map(|m| m.permissions().readonly())
                    .unwrap_or(false);
                if !readonly && fs::OpenOptions::new().write(true).open(&p).is_err() {
                    locked.push(p);
                }
            }
        }
    }
    locked
}

fn game_check(layout: &Layout) -> Result<(), SaveError> {
    if layout.live.is_dir() {
        let locked = locked_files(&layout.live);
        if !locked.is_empty() {
            return Err(SaveError::GameRunning(locked.len()));
        }
    }
    Ok(())
}

// ───────────────────────────── noms & journal ──────────────────────────

pub fn stamp() -> String {
    chrono::Local::now().format("%Y-%m-%d %H-%M-%S").to_string()
}

/// `YYYY-MM-DD HH-MM-SS` éventuellement suivi de `-n`.
fn is_stamp(s: &str) -> bool {
    let b = s.as_bytes();
    let pattern = b"dddd-dd-dd dd-dd-dd";
    if b.len() < pattern.len() {
        return false;
    }
    for (i, p) in pattern.iter().enumerate() {
        let ok = if *p == b'd' {
            b[i].is_ascii_digit()
        } else {
            b[i] == *p
        };
        if !ok {
            return false;
        }
    }
    let rest = &s[pattern.len()..];
    rest.is_empty()
        || (rest.len() > 1 && rest.starts_with('-') && rest[1..].bytes().all(|c| c.is_ascii_digit()))
}

/// Le nom de la save d'après le nom d'un fichier de Current :
/// « Jason [2026-12-20 01-02-03] » → « Jason ».
pub fn slot_of(stem: &str) -> String {
    if stem.ends_with(']')
        && let Some(pos) = stem.rfind(" [")
        && pos > 0
        && is_stamp(&stem[pos + 2..stem.len() - 1])
    {
        return stem[..pos].to_string();
    }
    stem.to_string()
}

/// `base [horodatage]`, ou `base [horodatage-2]`… si le nom est déjà pris
/// (avec `ext`, qui inclut le point, ou vide pour un dossier).
fn unique_label(dir: &Path, base: &str, stamp: &str, ext: &str) -> String {
    let first = format!("{base} [{stamp}]");
    if !dir.join(format!("{first}{ext}")).exists() {
        return first;
    }
    for n in 2..10_000 {
        let label = format!("{base} [{stamp}-{n}]");
        if !dir.join(format!("{label}{ext}")).exists() {
            return label;
        }
    }
    format!("{base} [{stamp}-{}]", std::process::id())
}

/// `base`, ou `base (2)`, `base (3)`… si le nom est déjà pris.
/// `ext` inclut le point (« .zip ») ou est vide.
fn unique_path(dir: &Path, base: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{base}{ext}"));
    if !first.exists() {
        return first;
    }
    for n in 2..10_000 {
        let p = dir.join(format!("{base} ({n}){ext}"));
        if !p.exists() {
            return p;
        }
    }
    dir.join(format!("{base} {}{ext}", std::process::id()))
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Le nom sans son extension « .zip » (une seule fois, majuscules ou non).
pub fn strip_zip(name: &str) -> String {
    match name.len().checked_sub(4) {
        Some(cut) if name.is_char_boundary(cut) && name[cut..].eq_ignore_ascii_case(".zip") => {
            name[..cut].to_string()
        }
        _ => name.to_string(),
    }
}

fn file_stem(p: &Path) -> String {
    p.file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub fn journal(layout: &Layout, message: &str) {
    if let Some(parent) = layout.journal.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut f) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&layout.journal)
    {
        let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        let _ = writeln!(f, "[{now}] {message}");
    }
}

// ───────────────────────────── le verrou ───────────────────────────────

/// Un seul programme à la fois modifie ces saves. Tenu pendant toute une
/// opération, relâché à sa fin — ou si le programme plante.
pub struct OpLock {
    _file: fs::File,
}

impl OpLock {
    pub fn acquire(layout: &Layout) -> Result<OpLock, SaveError> {
        fs::create_dir_all(&layout.manager)
            .map_err(|e| SaveError::Io(format!("{} : {e}", layout.manager.display())))?;
        let path = layout.lock_path();
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(false);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // Partage interdit : un second programme ne peut pas l'ouvrir.
            options.share_mode(0);
            match options.open(&path) {
                Ok(file) => Ok(OpLock { _file: file }),
                Err(e) if matches!(e.raw_os_error(), Some(32 | 33)) => Err(SaveError::Busy),
                Err(e) => Err(SaveError::Io(format!("{} : {e}", path.display()))),
            }
        }
        #[cfg(not(windows))]
        {
            let file = options
                .open(&path)
                .map_err(|e| SaveError::Io(format!("{} : {e}", path.display())))?;
            match file.try_lock() {
                Ok(()) => Ok(OpLock { _file: file }),
                Err(fs::TryLockError::WouldBlock) => Err(SaveError::Busy),
                Err(fs::TryLockError::Error(e)) => {
                    Err(SaveError::Io(format!("{} : {e}", path.display())))
                }
            }
        }
    }
}

// ───────────────────────────── l'état retenu ───────────────────────────

/// La dernière save qu'on sait être active, et la date (en secondes) du
/// fichier le plus récent à ce moment-là : un fichier plus récent signale
/// que le joueur a joué dessus.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ActiveRecord {
    pub name: String,
    pub baseline: u64,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct State {
    pub active: Option<ActiveRecord>,
}

fn load_state(layout: &Layout) -> State {
    fs::read_to_string(layout.state_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn store_state(layout: &Layout, state: &State) -> Result<(), SaveError> {
    let path = layout.state_path();
    let tmp = layout.manager.join(".state.json.tmp");
    let data = serde_json::to_string_pretty(state).map_err(|e| SaveError::Io(e.to_string()))?;
    fs::write(&tmp, data).map_err(|e| SaveError::Io(format!("{} : {e}", tmp.display())))?;
    // Ce fichier est celui de l'outil (un simple état) : le remplacer ne
    // supprime rien du joueur.
    fs::rename(&tmp, &path).map_err(|e| SaveError::Io(format!("{} : {e}", path.display())))
}

// ───────────────────────────── zip : écriture ──────────────────────────

fn list_tree(root: &Path) -> Result<(BTreeMap<String, PathBuf>, BTreeSet<String>), String> {
    let mut files = BTreeMap::new();
    let mut dirs = BTreeSet::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        let rd = fs::read_dir(&d).map_err(|e| format!("{} : {e}", d.display()))?;
        for entry in rd.flatten() {
            let p = entry.path();
            let rel = p
                .strip_prefix(root)
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .replace('\\', "/");
            if p.is_dir() {
                dirs.insert(rel);
                stack.push(p);
            } else if p.is_file() {
                files.insert(rel, p);
            }
        }
    }
    Ok((files, dirs))
}

/// Relit `zip_path` et le compare au contenu de `dir`, octet par octet :
/// aucune entrée en trop, aucune en moins, aucune différence.
fn verify_archive_matches(
    zip_path: &Path,
    dir: &Path,
    report: &mut dyn FnMut(f32),
) -> Result<(), String> {
    let (mut files, mut dirs) = list_tree(dir)?;
    let file = fs::File::open(zip_path).map_err(|e| format!("réouverture du zip : {e}"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("zip illisible : {e}"))?;
    let total = archive.len().max(1) as f32;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("entrée {i} : {e}"))?;
        let name = entry.name().trim_end_matches('/').to_string();
        if entry.is_dir() {
            dirs.remove(&name);
            continue;
        }
        let source = files
            .remove(&name)
            .ok_or_else(|| format!("entrée inattendue dans le zip : {name}"))?;
        let mut archived = Vec::with_capacity(entry.size() as usize);
        entry
            .read_to_end(&mut archived)
            .map_err(|e| format!("lecture de {name} dans le zip : {e}"))?;
        let original = fs::read(&source).map_err(|e| format!("{} : {e}", source.display()))?;
        if archived != original {
            return Err(format!("le contenu de {name} diffère de l'original"));
        }
        report((i + 1) as f32 / total);
    }
    if let Some(missing) = files.keys().next() {
        return Err(format!("fichier absent du zip : {missing}"));
    }
    if let Some(missing) = dirs.iter().next() {
        return Err(format!("dossier absent du zip : {missing}"));
    }
    Ok(())
}

/// Crée un fichier `.part` neuf dans `dir` : jamais un fichier existant.
fn create_part(dir: &Path, hint: &str) -> Result<(PathBuf, fs::File), String> {
    fs::create_dir_all(dir).map_err(|e| format!("{} : {e}", dir.display()))?;
    for n in 0..1000 {
        let name = if n == 0 {
            format!(".{hint}.part")
        } else {
            format!(".{hint}.{n}.part")
        };
        let path = dir.join(name);
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(f) => return Ok((path, f)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("{} : {e}", path.display())),
        }
    }
    Err(format!("{} : trop de fichiers temporaires", dir.display()))
}

/// Zippe le contenu de `src` (la racine du zip est le contenu du dossier)
/// dans un `.part` de `dest_dir`, relit et compare à la source octet par
/// octet. Retourne le chemin du `.part` vérifié ; l'appelant le renomme.
fn build_part(
    src: &Path,
    dest_dir: &Path,
    hint: &str,
    report: &mut dyn FnMut(f32),
) -> Result<PathBuf, String> {
    if !src.is_dir() {
        return Err(format!("dossier introuvable : {}", src.display()));
    }
    let (part, file) = create_part(dest_dir, hint)?;
    let result = (|| -> Result<(), String> {
        let (files, dirs) = list_tree(src)?;
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for d in &dirs {
            zip.add_directory(format!("{d}/"), options)
                .map_err(|e| format!("zip : {e}"))?;
        }
        let total = files.len().max(1) as f32;
        for (i, (rel, path)) in files.iter().enumerate() {
            let data = fs::read(path).map_err(|e| format!("{} : {e}", path.display()))?;
            zip.start_file(rel.as_str(), options)
                .map_err(|e| format!("zip : {e}"))?;
            zip.write_all(&data).map_err(|e| format!("zip : {e}"))?;
            report(0.5 * (i + 1) as f32 / total);
        }
        zip.finish().map_err(|e| format!("zip : {e}"))?;
        verify_archive_matches(&part, src, &mut |f| report(0.5 + 0.5 * f))
    })();
    if let Err(e) = result {
        // Le .part est un fichier incomplet que cet appel vient de créer.
        let _ = fs::remove_file(&part);
        return Err(e);
    }
    Ok(part)
}

// ───────────────────────────── zip : lecture ───────────────────────────

struct PlanEntry {
    index: usize,
    /// Chemin relatif sûr, une fois le contenu isolé.
    rel: PathBuf,
    is_dir: bool,
}

/// Nettoie le nom d'une entrée de zip : accepte « / » et « \\ » (les zips
/// faits sous Windows par certains outils), refuse tout ce qui sortirait du
/// dossier (« .. », chemin absolu, lecteur « C: »). `None` = à ignorer.
fn clean_entry_name(raw: &str) -> Option<Vec<String>> {
    if raw.contains('\0') {
        return None;
    }
    let unified = raw.replace('\\', "/");
    let mut parts: Vec<String> = Vec::new();
    for (i, c) in unified.split('/').enumerate() {
        match c {
            "" | "." => {}
            ".." => return None,
            c if i == 0 && c.len() == 2 && c.ends_with(':') => return None,
            c => parts.push(c.to_string()),
        }
    }
    (!parts.is_empty()).then_some(parts)
}

/// Les fichiers parasites que macOS ajoute aux zips : ce ne sont pas des saves.
fn is_zip_junk(parts: &[String]) -> bool {
    parts.iter().any(|c| c.eq_ignore_ascii_case("__MACOSX"))
        || parts
            .last()
            .is_some_and(|n| n.eq_ignore_ascii_case(".DS_Store"))
}

/// Les entrées d'un zip telles qu'on les extrait. Un zip peut avoir été
/// fait depuis n'importe quel dossier : le contenu du dossier des saves
/// (`anchor`, en général « saves ») est isolé :
///   - `0009/…`                       → tel quel ;
///   - `saves/0009/…`                 → on retire `saves/` ;
///   - `7952987A/saves/0009/…` ou `data/7952987A/saves/…` → idem ;
///   - dans ce dernier cas, les fichiers voisins (`menu_style.ini`,
///     `storage/…`) ne font pas partie des saves : ils ne sont pas extraits
///     (le zip d'origine reste intact dans Saves).
///
/// Le résultat ne dépend que du zip et de `anchor` : l'empreinte est stable.
fn plan_zip<R: Read + Seek>(
    archive: &mut zip::ZipArchive<R>,
    anchor: &str,
) -> Result<Vec<PlanEntry>, String> {
    struct Raw {
        index: usize,
        parts: Vec<String>,
        is_dir: bool,
    }
    let mut raw: Vec<Raw> = Vec::new();
    for i in 0..archive.len() {
        let entry = archive
            .by_index_raw(i)
            .map_err(|e| format!("entrée {i} : {e}"))?;
        // Zip-slip & co : une entrée qui sortirait du dossier est ignorée.
        let Some(parts) = clean_entry_name(entry.name()) else {
            continue;
        };
        if is_zip_junk(&parts) {
            continue;
        }
        raw.push(Raw {
            index: i,
            parts,
            is_dir: entry.is_dir() || entry.name().ends_with('/') || entry.name().ends_with('\\'),
        });
    }

    // Où se trouve le dossier des saves ? Le plus près possible de la racine,
    // en tête de chemin (4 niveaux au plus), avec du contenu en dessous.
    let anchor_at = |parts: &[String]| -> Option<usize> {
        parts
            .iter()
            .take(4)
            .take(parts.len().saturating_sub(1))
            .position(|c| c.to_lowercase() == anchor)
    };
    let first = raw
        .iter()
        .filter(|r| !r.is_dir)
        .filter_map(|r| anchor_at(&r.parts))
        .min();
    let kept: Vec<(usize, Vec<String>, bool)> = match first {
        Some(k) => {
            let prefix: Vec<String> = raw
                .iter()
                .find(|r| !r.is_dir && anchor_at(&r.parts) == Some(k))
                .map(|r| r.parts[..k].to_vec())
                .unwrap_or_default();
            raw.into_iter()
                .filter(|r| {
                    r.parts.len() > k + 1
                        && r.parts[..k] == prefix[..]
                        && r.parts[k].to_lowercase() == anchor
                })
                .map(|r| (r.index, r.parts[k + 1..].to_vec(), r.is_dir))
                .collect()
        }
        None => raw
            .into_iter()
            .map(|r| (r.index, r.parts, r.is_dir))
            .collect(),
    };

    // Un même chemin deux fois dans le zip : c'est le dernier qui compte,
    // comme à l'extraction. (Windows : majuscules et minuscules sont la même.)
    let key = |parts: &[String]| {
        let j = parts.join("/");
        if cfg!(windows) { j.to_lowercase() } else { j }
    };
    let mut last: HashMap<String, usize> = HashMap::new();
    for (n, (_, parts, is_dir)) in kept.iter().enumerate() {
        if !*is_dir {
            last.insert(key(parts), n);
        }
    }
    Ok(kept
        .into_iter()
        .enumerate()
        .filter(|(n, (_, parts, is_dir))| *is_dir || last.get(&key(parts)) == Some(n))
        .map(|(_, (index, parts, is_dir))| PlanEntry {
            index,
            rel: parts.iter().collect(),
            is_dir,
        })
        .collect())
}

/// Extrait `zip_path` dans `dest` (qui est créé). Retourne le nombre de
/// fichiers et d'octets écrits.
pub fn extract_zip(
    zip_path: &Path,
    dest: &Path,
    anchor: &str,
    report: &mut dyn FnMut(f32),
) -> Result<(u64, u64), String> {
    let file = fs::File::open(zip_path).map_err(|e| format!("{} : {e}", zip_path.display()))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let plan = plan_zip(&mut archive, anchor)?;
    fs::create_dir_all(dest).map_err(|e| format!("{} : {e}", dest.display()))?;
    let total = plan.len().max(1) as f32;
    let (mut files, mut bytes) = (0u64, 0u64);
    for (n, e) in plan.iter().enumerate() {
        let mut entry = archive
            .by_index(e.index)
            .map_err(|err| format!("entrée {} : {err}", e.index))?;
        let out = dest.join(&e.rel);
        if e.is_dir {
            fs::create_dir_all(&out).map_err(|err| format!("{} : {err}", out.display()))?;
        } else {
            if let Some(p) = out.parent() {
                fs::create_dir_all(p).map_err(|err| format!("{} : {err}", p.display()))?;
            }
            // Copie en flux : la taille annoncée par le zip n'est jamais
            // utilisée pour réserver de la mémoire.
            let mut dest_file =
                fs::File::create(&out).map_err(|err| format!("{} : {err}", out.display()))?;
            let n = io::copy(&mut entry, &mut dest_file)
                .map_err(|err| format!("écriture de {} : {err}", e.rel.display()))?;
            files += 1;
            bytes += n;
        }
        report((n + 1) as f32 / total);
    }
    Ok((files, bytes))
}

// ──────────────────────────── mise en place ────────────────────────────

/// Renomme avec quelques nouvelles tentatives : un antivirus ou
/// l'indexeur Windows tient parfois un fichier une fraction de seconde.
fn rename_retry(from: &Path, to: &Path) -> io::Result<()> {
    // Windows remplacerait en silence un fichier existant : jamais ici.
    if to.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} existe déjà", to.display()),
        ));
    }
    let mut last = None;
    for attempt in 0..5 {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) => {
                // Une cible déjà présente n'ira pas mieux en réessayant.
                if to.exists() {
                    return Err(e);
                }
                last = Some(e);
                if attempt < 4 {
                    std::thread::sleep(Duration::from_millis(150));
                }
            }
        }
    }
    Err(last.unwrap_or_else(|| io::Error::other("rename")))
}

/// Déplace (renomme) chaque enfant de `from` vers `to`. En cas d'échec,
/// retourne les noms déjà déplacés pour permettre le retour arrière.
fn move_children(from: &Path, to: &Path) -> Result<Vec<OsString>, (Vec<OsString>, String)> {
    let mut moved = Vec::new();
    let names: Vec<OsString> = match fs::read_dir(from) {
        Ok(rd) => rd.flatten().map(|e| e.file_name()).collect(),
        Err(e) => return Err((moved, format!("{} : {e}", from.display()))),
    };
    for name in names {
        let dest = to.join(&name);
        // Windows remplace un fichier existant en silence : on refuse.
        if dest.exists() {
            return Err((moved, format!("{} existe déjà", dest.display())));
        }
        if let Err(e) = rename_retry(&from.join(&name), &dest) {
            return Err((moved, format!("{} : {e}", name.to_string_lossy())));
        }
        moved.push(name);
    }
    Ok(moved)
}

/// Remet `names` de `from` vers `to`. Vrai si tout est revenu.
fn move_back(names: &[OsString], from: &Path, to: &Path) -> bool {
    let mut all_back = true;
    for n in names {
        // Tout est tenté, même après un échec : on remet le maximum.
        if rename_retry(&from.join(n), &to.join(n)).is_err() {
            all_back = false;
        }
    }
    all_back
}

/// Remplace le contenu de `live` par celui de `staging`. L'ancien contenu
/// est déplacé dans `originals`, jamais supprimé. Tout échec remet les
/// choses comme avant.
fn swap_in(live: &Path, staging: &Path, originals: &Path) -> Result<(), SaveError> {
    fs::create_dir_all(live).map_err(|e| SaveError::Swap(format!("{} : {e}", live.display())))?;
    fs::create_dir_all(originals)
        .map_err(|e| SaveError::Swap(format!("{} : {e}", originals.display())))?;

    // Phase A : l'ancien contenu est mis de côté.
    if let Err((moved, e)) = move_children(live, originals) {
        return Err(if move_back(&moved, originals, live) {
            SaveError::Swap(e)
        } else {
            SaveError::SwapCritical(originals.display().to_string())
        });
    }
    // Phase B : le nouveau contenu prend sa place.
    if let Err((moved, e)) = move_children(staging, live) {
        let new_back = move_back(&moved, live, staging);
        let old_back = move_children(originals, live).is_ok();
        return Err(if new_back && old_back {
            SaveError::Swap(e)
        } else {
            SaveError::SwapCritical(originals.display().to_string())
        });
    }
    // Nettoyage de dossiers VIDES uniquement (remove_dir échoue sinon).
    let _ = fs::remove_dir(staging);
    let _ = fs::remove_dir(originals);
    Ok(())
}

/// Supprime le dossier temporaire créé par cette opération — et rien
/// d'autre : il doit s'appeler `.staging-…` et se trouver directement
/// dans le dossier SaveManager.
fn discard_staging(layout: &Layout, staging: &Path) {
    let is_ours = staging.parent() == Some(layout.manager.as_path())
        && staging
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with(".staging-"));
    if is_ours {
        let _ = fs::remove_dir_all(staging);
    }
}

// ───────────────────────────── noms de saves ───────────────────────────

/// Les noms que Windows interdit, quelle que soit l'extension.
const RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Le nom d'archive que donnerait `input` : sans « .zip » final, sans
/// espaces de bord, valable sous Windows. `None` si inutilisable.
pub fn clean_zip_stem(input: &str) -> Option<String> {
    let mut stem = input.trim();
    if stem.len() >= 4 && stem[stem.len() - 4..].eq_ignore_ascii_case(".zip") {
        stem = stem[..stem.len() - 4].trim_end();
    }
    let stem = stem.trim_end_matches(['.', ' ']);
    let forbidden = |c: char| c.is_control() || "<>:\"/\\|?*".contains(c);
    if stem.is_empty() || stem.chars().any(forbidden) || stem.chars().count() > 100 {
        return None;
    }
    let upper = stem.split('.').next().unwrap_or("").to_ascii_uppercase();
    if RESERVED.contains(&upper.as_str()) {
        return None;
    }
    Some(stem.to_string())
}

/// Le nom proposé pour une save inconnue : la date de sa dernière
/// modification.
/// Retient le nom de la save active (sans rien changer d'autre).
fn remember_active(layout: &Layout, name: &str, last_modified: Option<SystemTime>) {
    let baseline = last_modified
        .map(secs)
        .unwrap_or_else(|| secs(SystemTime::now()));
    let _ = store_state(
        layout,
        &State {
            active: Some(ActiveRecord {
                name: name.to_string(),
                baseline,
            }),
        },
    );
}

fn default_name(last_modified: Option<SystemTime>) -> String {
    let dt: chrono::DateTime<chrono::Local> = last_modified
        .unwrap_or_else(SystemTime::now)
        .into();
    format!("Save {}", dt.format("%Y-%m-%d %H-%M-%S"))
}

// ─────────────────────────────── le moteur ─────────────────────────────

type CacheKey = (PathBuf, u64, u128);

#[derive(Clone)]
struct ZipScan {
    fingerprint: Option<String>,
    entries: Option<usize>,
}

/// Le moteur : toutes les opérations sur les saves. Il garde en mémoire
/// les empreintes des .zip déjà lus (clé : chemin, taille, date), pour que
/// l'analyse reste instantanée quand rien n'a changé.
#[derive(Default)]
pub struct Engine {
    cache: HashMap<CacheKey, ZipScan>,
    /// Le repère avec lequel le cache a été rempli (voir `Layout::anchor`).
    cache_anchor: String,
}

impl Engine {
    pub fn new() -> Self {
        Self::default()
    }

    fn zip_scan(
        &mut self,
        path: &Path,
        anchor: &str,
        size: u64,
        modified: Option<SystemTime>,
    ) -> ZipScan {
        if self.cache_anchor != anchor {
            self.cache.clear();
            self.cache_anchor = anchor.to_string();
        }
        let stamp = modified
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let key = (path.to_path_buf(), size, stamp);
        if let Some(hit) = self.cache.get(&key) {
            return hit.clone();
        }
        let scan = match zip_fingerprint(path, anchor, &mut |_| {}) {
            Ok((fp, n)) if n > 0 => ZipScan {
                fingerprint: Some(fp),
                entries: Some(n),
            },
            _ => ZipScan {
                fingerprint: None,
                entries: None,
            },
        };
        // Un seul exemplaire par chemin.
        self.cache.retain(|k, _| k.0 != path);
        self.cache.insert(key, scan.clone());
        scan
    }

    fn list_zips(
        &mut self,
        layout: &Layout,
        report: &mut dyn FnMut(f32),
    ) -> (Vec<ZipInfo>, Vec<ZipInfo>) {
        let mut found: Vec<(PathBuf, Origin, u64, Option<SystemTime>)> = Vec::new();
        for (dir, origin) in [
            (&layout.saves, Origin::Saves),
            (&layout.current, Origin::Current),
        ] {
            let Ok(rd) = fs::read_dir(dir) else { continue };
            for entry in rd.flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                let is_zip = path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
                if !path.is_file() || !is_zip || name.starts_with('.') {
                    continue;
                }
                let Ok(meta) = entry.metadata() else { continue };
                found.push((path, origin, meta.len(), meta.modified().ok()));
            }
        }
        let total = found.len().max(1) as f32;
        let (mut saves, mut history) = (Vec::new(), Vec::new());
        for (i, (path, origin, size, modified)) in found.into_iter().enumerate() {
            let scan = self.zip_scan(&path, &layout.anchor(), size, modified);
            let stem = file_stem(&path);
            let info = ZipInfo {
                name: file_name(&path),
                slot: match origin {
                    Origin::Saves => stem,
                    Origin::Current => slot_of(&stem),
                },
                path,
                size,
                modified,
                origin,
                entries: scan.entries,
                fingerprint: scan.fingerprint,
            };
            match origin {
                Origin::Saves => saves.push(info),
                Origin::Current => history.push(info),
            }
            report((i + 1) as f32 / total);
        }
        saves.sort_by_key(|z| z.name.to_lowercase());
        history.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.name.cmp(&b.name)));
        (saves, history)
    }

    /// Reconnaît le contenu du dossier actif.
    fn identify(
        &mut self,
        layout: &Layout,
        saves: &[ZipInfo],
        history: &[ZipInfo],
        state: &State,
        report: &mut dyn FnMut(f32),
    ) -> LiveInfo {
        let mk = |status, files, bytes, last| LiveInfo {
            status,
            files,
            bytes,
            last_modified: last,
            fingerprint: None,
        };
        let with_fp = |mut info: LiveInfo, fp: &str| {
            info.fingerprint = Some(fp.to_string());
            info
        };
        if !layout.live.is_dir() {
            return mk(LiveStatus::Missing, 0, 0, None);
        }
        let (files, bytes, over) = dir_stats_capped(&layout.live, MAX_LIVE_FILES);
        if over || bytes > MAX_LIVE_BYTES {
            return mk(LiveStatus::TooBig, files, bytes, None);
        }
        if files == 0 {
            return mk(LiveStatus::Empty, 0, 0, None);
        }
        let last = latest_modified(&layout.live);
        let fp = match dir_fingerprint(&layout.live, report) {
            Ok(fp) => fp,
            Err(e) => return mk(LiveStatus::Unreadable(e), files, bytes, last),
        };

        let same = |z: &&ZipInfo| z.fingerprint.as_deref() == Some(fp.as_str());
        let preferred = state.active.as_ref().map(|a| a.name.as_str());
        // 1. Identique à une save de Saves (celle qu'on croyait active en
        //    premier, si plusieurs sont identiques).
        let matches: Vec<&ZipInfo> = saves.iter().filter(same).collect();
        if let Some(z) = matches
            .iter()
            .find(|z| Some(z.slot.as_str()) == preferred)
            .or(matches.first())
        {
            return with_fp(mk(LiveStatus::Saved(z.slot.clone()), files, bytes, last), &fp);
        }
        // 2. Identique à une ancienne version.
        let old: Vec<&ZipInfo> = history.iter().filter(same).collect();
        if let Some(z) = old
            .iter()
            .find(|z| Some(z.slot.as_str()) == preferred)
            .or(old.first())
        {
            return with_fp(mk(LiveStatus::OldVersion(z.slot.clone()), files, bytes, last), &fp);
        }
        // 3. Différente : le joueur a-t-il joué dessus depuis le dernier
        //    chargement ?
        if let (Some(rec), Some(t)) = (&state.active, last)
            && secs(t) > rec.baseline
        {
            return with_fp(mk(LiveStatus::Modified(rec.name.clone()), files, bytes, last), &fp);
        }
        // 4. Aucune save connue.
        with_fp(
            mk(
                LiveStatus::Unknown {
                    suggested: default_name(last),
                },
                files,
                bytes,
                last,
            ),
            &fp,
        )
    }

    fn snapshot_inner(
        &mut self,
        layout: &Layout,
        report: &mut dyn FnMut(f32),
    ) -> (Snapshot, State) {
        let state = load_state(layout);
        let (saves, history) = self.list_zips(layout, &mut |f| report(f * 0.8));
        let live = self.identify(layout, &saves, &history, &state, &mut |f| {
            report(0.8 + f * 0.2)
        });
        let mut leftovers = Vec::new();
        if let Ok(rd) = fs::read_dir(&layout.manager) {
            for e in rd.flatten() {
                let p = e.path();
                if e.file_name().to_string_lossy().starts_with(".staging-")
                    && p.is_dir()
                    && dir_has_files(&p)
                {
                    leftovers.push(p);
                }
            }
        }
        (
            Snapshot {
                saves,
                history,
                live,
                leftovers,
            },
            state,
        )
    }

    /// Lit tout ce que l'interface affiche. Ne modifie aucune save ; retient
    /// seulement (si personne d'autre ne travaille) quelle save est active.
    pub fn snapshot(&mut self, layout: &Layout, report: Report) -> Snapshot {
        let (snap, state) = self.snapshot_inner(layout, &mut |f| report(Step::Scan, f));
        // Une save reconnue devient la save « de référence » : si le joueur
        // a copié une autre save à la main, on le sait au prochain passage.
        let recognized = match &snap.live.status {
            LiveStatus::Saved(n) | LiveStatus::OldVersion(n) => Some(n.clone()),
            _ => None,
        };
        if let (Some(name), Some(last)) = (recognized, snap.live.last_modified) {
            let wanted = ActiveRecord {
                name,
                baseline: secs(last),
            };
            if state.active.as_ref() != Some(&wanted)
                && layout.manager.is_dir()
                && let Ok(_lock) = OpLock::acquire(layout)
            {
                let _ = store_state(
                    layout,
                    &State {
                        active: Some(wanted),
                    },
                );
            }
        }
        snap
    }

    fn require_place(&self, layout: &Layout) -> Result<(), SaveError> {
        match layout.live.parent() {
            Some(p) if p.is_dir() => layout.ensure_dirs(),
            _ => Err(SaveError::LiveMissing(layout.live.display().to_string())),
        }
    }

    /// Archive le dossier actif sous le nom `name` dans Saves. Si une save
    /// de ce nom existe, elle est déplacée dans Current sous
    /// `name [horodatage].zip` — jamais écrasée. Retourne le nom de fichier
    /// créé et si une ancienne version a été rangée.
    fn archive_into_slot(
        &self,
        layout: &Layout,
        name: &str,
        stamp: &str,
        report: &mut dyn FnMut(f32),
    ) -> Result<(String, bool), SaveError> {
        let part = build_part(&layout.live, &layout.saves, &format!("{name}.zip"), report)
            .map_err(SaveError::Backup)?;
        let target = layout.saves.join(format!("{name}.zip"));
        let mut previous: Option<(PathBuf, PathBuf)> = None;
        if target.exists() {
            let label = unique_label(&layout.current, name, stamp, ".zip");
            let kept = layout.current.join(format!("{label}.zip"));
            if let Err(e) = rename_retry(&target, &kept) {
                // La save existante n'a pas bougé ; le .part est la copie
                // vérifiée qu'on vient de créer.
                let _ = fs::remove_file(&part);
                return Err(SaveError::Backup(format!("{} : {e}", target.display())));
            }
            previous = Some((target.clone(), kept));
        }
        if let Err(e) = rename_retry(&part, &target) {
            // Retour arrière : l'ancienne version reprend sa place.
            match &previous {
                Some((orig, kept)) => {
                    if rename_retry(kept, orig).is_ok() {
                        let _ = fs::remove_file(&part);
                    }
                }
                None => {
                    let _ = fs::remove_file(&part);
                }
            }
            return Err(SaveError::Backup(format!("{} : {e}", target.display())));
        }
        if let Some((_, kept)) = &previous {
            journal(
                layout,
                &format!(
                    "« {name} » mise à jour ; ancienne version gardée : {}",
                    file_name(kept)
                ),
            );
        }
        Ok((format!("{name}.zip"), previous.is_some()))
    }

    /// Archive le dossier actif sous un nouveau nom (jamais pris) dans
    /// `dir`. Retourne le nom de fichier créé.
    fn archive_new(
        &self,
        layout: &Layout,
        dir: &Path,
        base: &str,
        report: &mut dyn FnMut(f32),
    ) -> Result<String, SaveError> {
        let part =
            build_part(&layout.live, dir, &format!("{base}.zip"), report).map_err(SaveError::Backup)?;
        let target = unique_path(dir, base, ".zip");
        if let Err(e) = rename_retry(&part, &target) {
            let _ = fs::remove_file(&part);
            return Err(SaveError::Backup(format!("{} : {e}", target.display())));
        }
        Ok(file_name(&target))
    }

    /// Où se trouve ce .zip : dans Saves, dans Current, ou ailleurs.
    fn origin_of(layout: &Layout, zip: &Path) -> Option<Origin> {
        if !zip.is_file() {
            return None;
        }
        match zip.parent() {
            Some(p) if p == layout.saves => Some(Origin::Saves),
            Some(p) if p == layout.current => Some(Origin::Current),
            _ => None,
        }
    }

    /// Charge `zip` comme save active. Voir l'en-tête du fichier.
    pub fn load(
        &mut self,
        layout: &Layout,
        zip: &Path,
        report: Report,
    ) -> Result<LoadOutcome, SaveError> {
        let _lock = OpLock::acquire(layout)?;
        self.require_place(layout)?;
        let origin = Self::origin_of(layout, zip).ok_or(SaveError::NotInLibrary)?;
        let stem = file_stem(zip);
        let target_slot = match origin {
            Origin::Saves => stem.clone(),
            Origin::Current => slot_of(&stem),
        };

        // 1. L'archive à charger doit être saine.
        report(Step::Check, 0.0);
        let (target_fp, files) = zip_fingerprint(zip, &layout.anchor(), &mut |f| report(Step::Check, f))
            .map_err(SaveError::ZipInvalid)?;
        if files == 0 {
            return Err(SaveError::ZipInvalid("0".into()));
        }

        // 2. Le jeu ne doit pas tenir la save ouverte, et ce ne doit pas
        //    être le mauvais dossier.
        report(Step::Lock, 0.0);
        game_check(layout)?;
        if layout.live.is_dir() {
            check_live_folder(&layout.live)?;
        }
        let stamp = stamp();

        // 2 bis. Déjà la save active ? Alors inutile d'extraire quoi que ce soit.
        if layout.live.is_dir()
            && let Ok(fp) = dir_fingerprint(&layout.live, &mut |_| {})
            && fp == target_fp
        {
            remember_active(layout, &target_slot, latest_modified(&layout.live));
            return Ok(LoadOutcome {
                loaded: target_slot,
                archived: Archived::AlreadyActive,
            });
        }

        // 3. Extraction dans un dossier temporaire voisin, puis
        //    vérification : même empreinte que l'archive.
        report(Step::Extract, 0.0);
        let staging = unique_path(&layout.manager, &format!(".staging-{stamp}"), "");
        let extracted = extract_zip(zip, &staging, &layout.anchor(), &mut |f| {
            report(Step::Extract, f * 0.7)
        })
            .and_then(|(f, b)| {
                let (sf, sb) = dir_stats(&staging);
                if (sf, sb) == (f, b) {
                    Ok(())
                } else {
                    Err(format!(
                        "vérification : {sf} fichiers / {sb} octets au lieu de {f} / {b}"
                    ))
                }
            })
            .and_then(|()| dir_fingerprint(&staging, &mut |f| report(Step::Extract, 0.7 + f * 0.3)))
            .and_then(|fp| {
                if fp == target_fp {
                    Ok(())
                } else {
                    Err("vérification : le contenu extrait diffère de l'archive".to_string())
                }
            });
        if let Err(e) = extracted {
            discard_staging(layout, &staging);
            return Err(SaveError::Extract(e));
        }

        // 4. Que contient le dossier actif, maintenant ?
        report(Step::Identify, 0.0);
        let (snap, _) = self.snapshot_inner(layout, &mut |f| report(Step::Identify, f));
        let live = snap.live;
        let fail = |e: SaveError| {
            discard_staging(layout, &staging);
            Err(e)
        };
        match &live.status {
            LiveStatus::TooBig => return fail(SaveError::TooBig),
            LiveStatus::Unreadable(d) => return fail(SaveError::Io(d.clone())),
            _ => {}
        }
        if live.fingerprint.as_deref() == Some(target_fp.as_str()) {
            // C'est déjà la save active : rien à changer, on retient
            // seulement le nom choisi.
            discard_staging(layout, &staging);
            remember_active(layout, &target_slot, live.last_modified);
            return Ok(LoadOutcome {
                loaded: target_slot,
                archived: Archived::AlreadyActive,
            });
        }
        // Le jeu a pu démarrer pendant ce temps.
        if let Err(e) = game_check(layout) {
            return fail(e);
        }

        // 5. La save active est archivée AVANT tout changement.
        report(Step::Archive, 0.0);
        let mut arch = |f: f32| report(Step::Archive, f);
        let archived: Result<(Archived, String), SaveError> = match &live.status {
            LiveStatus::Missing | LiveStatus::Empty => Ok((Archived::Nothing, format!("Save {stamp}"))),
            LiveStatus::Saved(n) => Ok((Archived::AlreadyStored(n.clone()), n.clone())),
            LiveStatus::OldVersion(n) => Ok((Archived::AlreadyStored(n.clone()), n.clone())),
            LiveStatus::Modified(n) if *n == target_slot && origin == Origin::Saves => {
                // On recharge la save sur laquelle on jouait : la
                // progression est gardée à part, dans Current.
                let label = unique_label(&layout.current, n, &stamp, ".zip");
                self.archive_new(layout, &layout.current, &label, &mut arch)
                    .map(|name| (Archived::ProgressKept(strip_zip(&name)), n.clone()))
            }
            LiveStatus::Modified(n) => self
                .archive_into_slot(layout, n, &stamp, &mut arch)
                .map(|(name, _)| (Archived::Updated(strip_zip(&name)), n.clone())),
            LiveStatus::Unknown { suggested } => self
                .archive_new(layout, &layout.saves, suggested, &mut arch)
                .map(|name| {
                    let base = strip_zip(&name);
                    (Archived::New(base.clone()), base)
                }),
            LiveStatus::TooBig | LiveStatus::Unreadable(_) => unreachable!("traité plus haut"),
        };
        let (archived, raw_base) = match archived {
            Ok(v) => v,
            Err(e) => return fail(e),
        };

        // 6. Échange : l'ancien contenu est déplacé, jamais supprimé.
        report(Step::Swap, 0.0);
        let originals = layout
            .current
            .join(unique_label(&layout.current, &raw_base, &stamp, ""));
        if let Err(e) = swap_in(&layout.live, &staging, &originals) {
            if !matches!(e, SaveError::SwapCritical(_)) {
                discard_staging(layout, &staging);
            }
            journal(
                layout,
                &format!("ÉCHEC du chargement de {} : {e}", zip.display()),
            );
            return Err(e);
        }

        // 7. Vérification finale, puis on retient la save active.
        report(Step::Finish, 0.0);
        let after = dir_fingerprint(&layout.live, &mut |f| report(Step::Finish, f * 0.8));
        if !after.is_ok_and(|fp| fp == target_fp) {
            journal(
                layout,
                &format!(
                    "ALERTE : la save chargée ne correspond pas à {} ; l'ancienne est dans {}",
                    zip.display(),
                    originals.display()
                ),
            );
            return Err(SaveError::SwapCritical(originals.display().to_string()));
        }
        let baseline = latest_modified(&layout.live)
            .map(secs)
            .unwrap_or_else(|| secs(SystemTime::now()));
        let _ = store_state(
            layout,
            &State {
                active: Some(ActiveRecord {
                    name: target_slot.clone(),
                    baseline,
                }),
            },
        );
        journal(
            layout,
            &format!(
                "chargé « {target_slot} » ({}) ; ancienne save : {archived:?}",
                file_name(zip)
            ),
        );
        Ok(LoadOutcome {
            loaded: target_slot,
            archived,
        })
    }

    /// Archive la save active dans Saves, sous son nom, sans rien changer
    /// d'autre.
    pub fn archive(
        &mut self,
        layout: &Layout,
        report: Report,
    ) -> Result<ArchiveOutcome, SaveError> {
        let _lock = OpLock::acquire(layout)?;
        self.require_place(layout)?;
        report(Step::Lock, 0.0);
        if !layout.live.is_dir() {
            return Err(SaveError::LiveMissing(layout.live.display().to_string()));
        }
        game_check(layout)?;

        report(Step::Identify, 0.0);
        let (snap, _) = self.snapshot_inner(layout, &mut |f| report(Step::Identify, f));
        let stamp = stamp();
        let mut arch = |f: f32| report(Step::Archive, f);
        let (outcome, active) = match snap.live.status {
            LiveStatus::Missing => {
                return Err(SaveError::LiveMissing(layout.live.display().to_string()));
            }
            LiveStatus::Empty => return Err(SaveError::LiveEmpty),
            LiveStatus::TooBig => return Err(SaveError::TooBig),
            LiveStatus::Unreadable(d) => return Err(SaveError::Io(d)),
            LiveStatus::Saved(n) => return Ok(ArchiveOutcome::AlreadySaved(n)),
            LiveStatus::OldVersion(n) | LiveStatus::Modified(n) => {
                let (file, replaced) = self.archive_into_slot(layout, &n, &stamp, &mut arch)?;
                (
                    ArchiveOutcome::Archived {
                        name: strip_zip(&file),
                        replaced,
                    },
                    n,
                )
            }
            LiveStatus::Unknown { suggested } => {
                let file = self.archive_new(layout, &layout.saves, &suggested, &mut arch)?;
                let active = strip_zip(&file);
                (ArchiveOutcome::New(active.clone()), active)
            }
        };
        report(Step::Finish, 0.0);
        let baseline = latest_modified(&layout.live)
            .map(secs)
            .unwrap_or_else(|| secs(SystemTime::now()));
        let _ = store_state(
            layout,
            &State {
                active: Some(ActiveRecord {
                    name: active,
                    baseline,
                }),
            },
        );
        journal(layout, &format!("archivage : {outcome:?}"));
        Ok(outcome)
    }

    /// Copie un .zip choisi par le joueur dans Saves (l'original reste où
    /// il est). Retourne le nom dans Saves.
    pub fn import(
        &mut self,
        layout: &Layout,
        src: &Path,
        report: Report,
    ) -> Result<String, SaveError> {
        let _lock = OpLock::acquire(layout)?;
        self.require_place(layout)?;
        report(Step::Check, 0.0);
        let (fp, files) = zip_fingerprint(src, &layout.anchor(), &mut |f| report(Step::Check, f))
            .map_err(SaveError::ZipInvalid)?;
        if files == 0 {
            return Err(SaveError::ZipInvalid("0".into()));
        }
        if src.parent() == Some(layout.saves.as_path()) {
            return Ok(file_name(src));
        }
        report(Step::Copy, 0.0);
        let stem = clean_zip_stem(&file_stem(src)).unwrap_or_else(|| "save".into());
        let (part, file) =
            create_part(&layout.saves, &format!("{stem}.zip")).map_err(SaveError::Io)?;
        drop(file);
        let copied = fs::copy(src, &part)
            .map_err(|e| SaveError::Io(format!("{} : {e}", src.display())))
            .and_then(|_| {
                report(Step::Copy, 0.5);
                zip_fingerprint(&part, &layout.anchor(), &mut |f| {
                    report(Step::Copy, 0.5 + f * 0.5)
                })
                    .map_err(SaveError::ZipInvalid)
            })
            .and_then(|(copy_fp, _)| {
                if copy_fp == fp {
                    Ok(())
                } else {
                    Err(SaveError::Io("la copie diffère de l'original".into()))
                }
            });
        if let Err(e) = copied {
            let _ = fs::remove_file(&part); // la copie partielle que nous venons de créer
            return Err(e);
        }
        let target = unique_path(&layout.saves, &stem, ".zip");
        if let Err(e) = rename_retry(&part, &target) {
            let _ = fs::remove_file(&part);
            return Err(SaveError::Io(format!("{} : {e}", target.display())));
        }
        report(Step::Finish, 1.0);
        let name = file_name(&target);
        journal(layout, &format!("importé {} → {name}", src.display()));
        Ok(name)
    }

    /// Renomme une save de Saves. Ne remplace jamais un fichier existant.
    /// Retourne le nouveau nom de fichier.
    pub fn rename(
        &mut self,
        layout: &Layout,
        path: &Path,
        new_name: &str,
        report: Report,
    ) -> Result<String, SaveError> {
        let stem = clean_zip_stem(new_name).ok_or(SaveError::RenameInvalid)?;
        let _lock = OpLock::acquire(layout)?;
        report(Step::Rename, 0.0);
        if Self::origin_of(layout, path) != Some(Origin::Saves) {
            return Err(SaveError::NotInLibrary);
        }
        let new_file = format!("{stem}.zip");
        let target = layout.saves.join(&new_file);
        let old_name = file_name(path);
        if old_name == new_file {
            return Ok(new_file);
        }
        // Un simple changement de casse désigne le même fichier sous Windows :
        // c'est un renommage légitime, pas une collision.
        let same_file_other_case = old_name.eq_ignore_ascii_case(&new_file);
        if target.exists() && !same_file_other_case {
            return Err(SaveError::RenameExists(new_file));
        }
        fs::rename(path, &target).map_err(|e| SaveError::Io(format!("{new_file} : {e}")))?;
        // Si c'était la save active, elle garde son statut sous le nouveau nom.
        let mut state = load_state(layout);
        let old_stem = file_stem(path);
        if let Some(rec) = state.active.as_mut()
            && rec.name == old_stem
        {
            rec.name = stem.clone();
            let _ = store_state(layout, &state);
        }
        journal(layout, &format!("renommé {old_name} → {new_file}"));
        report(Step::Rename, 1.0);
        Ok(new_file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "sm-unit-{tag}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// Si une étape de la mise en place échoue, l'ancienne save revient
    /// exactement comme elle était et rien n'est perdu.
    #[test]
    fn a_failed_swap_puts_everything_back() {
        let root = tmp("swap");
        let (live, staging, originals) = (
            root.join("live"),
            root.join("staging"),
            root.join("originals"),
        );
        for n in ["a", "b", "c"] {
            fs::create_dir_all(live.join(n)).unwrap();
            fs::write(live.join(n).join("data"), format!("old-{n}")).unwrap();
        }
        fs::create_dir_all(staging.join("new")).unwrap();
        fs::write(staging.join("new").join("data"), "new").unwrap();
        // Un élément gêne : « b » existe déjà côté destination.
        fs::create_dir_all(originals.join("b")).unwrap();
        fs::write(originals.join("b").join("data"), "pre-existing").unwrap();

        let err = swap_in(&live, &staging, &originals).unwrap_err();
        assert!(matches!(err, SaveError::Swap(_)), "{err:?}");
        for n in ["a", "b", "c"] {
            assert_eq!(
                fs::read_to_string(live.join(n).join("data")).unwrap(),
                format!("old-{n}"),
                "« {n} » doit être revenu"
            );
        }
        assert_eq!(
            fs::read_to_string(originals.join("b").join("data")).unwrap(),
            "pre-existing"
        );
        assert!(staging.join("new").join("data").is_file());
        assert!(!live.join("new").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rename_never_replaces_an_existing_file() {
        let root = tmp("rename");
        fs::write(root.join("a"), "a").unwrap();
        fs::write(root.join("b"), "b").unwrap();
        assert!(rename_retry(&root.join("a"), &root.join("b")).is_err());
        assert_eq!(fs::read_to_string(root.join("a")).unwrap(), "a");
        assert_eq!(fs::read_to_string(root.join("b")).unwrap(), "b");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn fingerprints_ignore_zip_layout_but_not_content() {
        let root = tmp("fp");
        let dir = root.join("d");
        fs::create_dir_all(dir.join("x")).unwrap();
        fs::write(dir.join("x").join("f"), "hello").unwrap();
        fs::write(dir.join("g"), "world").unwrap();
        let zip = root.join("z.zip");
        let part = build_part(&dir, &root, "z.zip", &mut |_| {}).unwrap();
        fs::rename(&part, &zip).unwrap();
        let a = dir_fingerprint(&dir, &mut |_| {}).unwrap();
        let (b, n) = zip_fingerprint(&zip, "saves", &mut |_| {}).unwrap();
        assert_eq!((a.clone(), n), (b, 2));
        fs::write(dir.join("g"), "w0rld").unwrap();
        assert_ne!(a, dir_fingerprint(&dir, &mut |_| {}).unwrap());
        let _ = fs::remove_dir_all(&root);
    }
}
