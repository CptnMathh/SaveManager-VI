// Tests d'intégration : les saves ne se perdent jamais, la save active est
// reconnue par son contenu, une seule opération à la fois.

use save_manager::config::Config;
use save_manager::saves::{
    self, ArchiveOutcome, Archived, Engine, LiveStatus, OpLock, Plan, SaveError, Snapshot, Step,
};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

// ───────────────────────────── outils de test ──────────────────────────

fn sandbox(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "savemanager-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_tree(dir: &Path, files: &[(&str, &[u8])]) {
    for (rel, data) in files {
        let p = dir.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, data).unwrap();
    }
}

fn read_tree(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in fs::read_dir(&d).unwrap().flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                let rel = p
                    .strip_prefix(dir)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push((rel, fs::read(&p).unwrap()));
            }
        }
    }
    out.sort();
    out
}

fn files_of(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in fs::read_dir(&d).unwrap().flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push(p);
            }
        }
    }
    out
}

fn set_mtime(dir: &Path, t: SystemTime) {
    for p in files_of(dir) {
        let f = fs::OpenOptions::new().write(true).open(&p).unwrap();
        f.set_modified(t).unwrap();
    }
}

/// Le joueur a joué : les fichiers sont réécrits, plus récents.
fn play(live: &Path, rel: &str, data: &[u8]) {
    write_tree(live, &[(rel, data)]);
    set_mtime(live, SystemTime::now() + Duration::from_secs(120));
}

/// Un environnement comme chez le joueur : <root>/7952987A/saves (actif).
fn setup() -> (PathBuf, saves::Layout) {
    let root = sandbox("t");
    let live = root.join("7952987A").join("saves");
    fs::create_dir_all(&live).unwrap();
    let cfg = Config {
        live_dir: live.to_string_lossy().into_owned(),
        ..Config::default()
    };
    let layout = cfg.layout().unwrap();
    layout.ensure_dirs().unwrap();
    (root, layout)
}

fn make_zip(path: &Path, entries: &[(&str, &[u8])]) {
    let file = fs::File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, data) in entries {
        zip.start_file(*name, options).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn snap(e: &mut Engine, l: &saves::Layout) -> Snapshot {
    e.snapshot(l, &mut |_, _| {})
}

fn status(e: &mut Engine, l: &saves::Layout) -> LiveStatus {
    snap(e, l).live.status
}

fn load(
    e: &mut Engine,
    l: &saves::Layout,
    zip: &Path,
) -> Result<saves::LoadOutcome, SaveError> {
    e.load(l, zip, &mut |_, _| {})
}

fn jason(l: &saves::Layout) -> PathBuf {
    let p = l.saves.join("Jason.zip");
    make_zip(
        &p,
        &[
            ("0009/user/Player~aa/v193/data.bin", &[1, 2, 3, 250]),
            ("0009/user/SARC0001/v11/x.sav", b"jason-progress"),
        ],
    );
    p
}

fn jordanne(l: &saves::Layout) -> PathBuf {
    let p = l.saves.join("Jordanne.zip");
    make_zip(
        &p,
        &[
            ("0009/user/Player~bb/v1/data.bin", b"jordanne"),
            ("0009/user/SARC0001/v11/x.sav", b"jordanne-progress"),
        ],
    );
    p
}

fn fp_zip(p: &Path) -> String {
    saves::zip_fingerprint(p, "saves", &mut |_| {}).unwrap().0
}

fn fp_dir(p: &Path) -> String {
    saves::dir_fingerprint(p, &mut |_| {}).unwrap()
}

// ───────────────────────── identifier la save active ───────────────────

#[test]
fn unknown_save_is_archived_under_its_last_modified_date_then_renamed() {
    let (_root, layout) = setup();
    let mut e = Engine::new();
    write_tree(&layout.live, &[("0009/user/p/d.bin", b"mine-v1")]);
    set_mtime(&layout.live, SystemTime::now() - Duration::from_secs(3600));

    // Aucune save connue : « inconnue », avec un nom par défaut daté.
    let LiveStatus::Unknown { suggested } = status(&mut e, &layout) else {
        panic!("attendu : save inconnue");
    };
    assert!(suggested.starts_with("Save 20"), "{suggested}");

    // Archivée sous ce nom.
    let out = e.archive(&layout, &mut |_, _| {}).unwrap();
    let ArchiveOutcome::New(name) = out else {
        panic!("attendu : New");
    };
    assert_eq!(name, suggested);
    assert!(layout.saves.join(format!("{name}.zip")).is_file());
    assert_eq!(status(&mut e, &layout), LiveStatus::Saved(name.clone()));

    // Renommée « 100% » : elle reste la save active, sous son nouveau nom.
    let path = layout.saves.join(format!("{name}.zip"));
    e.rename(&layout, &path, "100%", &mut |_, _| {}).unwrap();
    assert_eq!(
        status(&mut e, &layout),
        LiveStatus::Saved("100%".to_string())
    );
}

#[test]
fn archiving_the_active_save_uses_its_name_and_keeps_the_old_version() {
    let (_root, layout) = setup();
    let mut e = Engine::new();
    write_tree(&layout.live, &[("0009/user/p/d.bin", b"v1")]);
    let first = match e.archive(&layout, &mut |_, _| {}).unwrap() {
        ArchiveOutcome::New(n) => n,
        other => panic!("{other:?}"),
    };
    let path = layout.saves.join(format!("{first}.zip"));
    e.rename(&layout, &path, "100%", &mut |_, _| {}).unwrap();
    let v1_fp = fp_zip(&layout.saves.join("100%.zip"));

    // Le joueur joue : la save active est « 100% », modifiée.
    play(&layout.live, "0009/user/p/d.bin", b"v2");
    assert_eq!(
        status(&mut e, &layout),
        LiveStatus::Modified("100%".to_string())
    );

    // Archiver : même nom, et la version précédente est rangée, intacte.
    let out = e.archive(&layout, &mut |_, _| {}).unwrap();
    assert_eq!(
        out,
        ArchiveOutcome::Archived {
            name: "100%".into(),
            replaced: true
        }
    );
    assert_eq!(names(&layout.saves), vec!["100%.zip"]);
    assert_ne!(fp_zip(&layout.saves.join("100%.zip")), v1_fp);
    let history = names(&layout.current);
    assert_eq!(history.len(), 1, "{history:?}");
    assert!(history[0].starts_with("100% ["), "{history:?}");
    assert_eq!(fp_zip(&layout.current.join(&history[0])), v1_fp);
    assert_eq!(
        status(&mut e, &layout),
        LiveStatus::Saved("100%".to_string())
    );
}

#[test]
fn loading_a_save_makes_it_the_active_one() {
    let (_root, layout) = setup();
    let mut e = Engine::new();
    let j = jason(&layout);
    jordanne(&layout);
    assert_eq!(status(&mut e, &layout), LiveStatus::Empty);

    let out = load(&mut e, &layout, &j).unwrap();
    assert_eq!(out.loaded, "Jason");
    assert_eq!(out.archived, Archived::Nothing);
    assert_eq!(status(&mut e, &layout), LiveStatus::Saved("Jason".into()));
    assert_eq!(fp_dir(&layout.live), fp_zip(&j));

    // Jason est déjà archivée : charger Jordanne ne crée aucun zip.
    let out = load(&mut e, &layout, &layout.saves.join("Jordanne.zip")).unwrap();
    assert_eq!(out.archived, Archived::AlreadyStored("Jason".into()));
    assert_eq!(
        status(&mut e, &layout),
        LiveStatus::Saved("Jordanne".into())
    );
    assert_eq!(names(&layout.saves), vec!["Jason.zip", "Jordanne.zip"]);
    // L'ancien dossier actif est gardé, tel quel, dans Current.
    let kept = names(&layout.current);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(kept[0].starts_with("Jason ["));
    assert_eq!(fp_dir(&layout.current.join(&kept[0])), fp_zip(&j));
}

#[test]
fn progress_is_saved_under_the_active_name_when_switching() {
    let (_root, layout) = setup();
    let mut e = Engine::new();
    let j = jason(&layout);
    jordanne(&layout);
    let original = fp_zip(&j);
    load(&mut e, &layout, &j).unwrap();
    play(&layout.live, "0009/user/SARC0001/v11/x.sav", b"jason-level-50");
    assert_eq!(status(&mut e, &layout), LiveStatus::Modified("Jason".into()));
    let played = fp_dir(&layout.live);

    let out = load(&mut e, &layout, &layout.saves.join("Jordanne.zip")).unwrap();
    assert_eq!(out.archived, Archived::Updated("Jason".into()));

    // Jason.zip contient maintenant la progression ; l'ancienne version
    // est dans Current, intacte.
    assert_eq!(fp_zip(&layout.saves.join("Jason.zip")), played);
    let old: Vec<String> = names(&layout.current)
        .into_iter()
        .filter(|n| n.ends_with(".zip"))
        .collect();
    assert_eq!(old.len(), 1, "{old:?}");
    assert_eq!(fp_zip(&layout.current.join(&old[0])), original);

    // Retour à Jason : on retrouve la progression, octet pour octet.
    load(&mut e, &layout, &layout.saves.join("Jason.zip")).unwrap();
    assert_eq!(fp_dir(&layout.live), played);
}

#[test]
fn reloading_the_save_being_played_keeps_the_progress_aside() {
    let (_root, layout) = setup();
    let mut e = Engine::new();
    let j = jason(&layout);
    let original = fp_zip(&j);
    load(&mut e, &layout, &j).unwrap();
    play(&layout.live, "0009/user/SARC0001/v11/x.sav", b"oops-cheated");
    let played = fp_dir(&layout.live);

    let out = load(&mut e, &layout, &j).unwrap();
    let Archived::ProgressKept(kept) = out.archived else {
        panic!("attendu : ProgressKept, eu {:?}", out.archived);
    };
    // Jason.zip n'a pas bougé ; la progression est dans Current.
    assert_eq!(fp_zip(&j), original);
    assert_eq!(fp_zip(&layout.current.join(format!("{kept}.zip"))), played);
    assert_eq!(fp_dir(&layout.live), original);
    assert_eq!(status(&mut e, &layout), LiveStatus::Saved("Jason".into()));
}

#[test]
fn loading_the_active_save_again_changes_nothing() {
    let (_root, layout) = setup();
    let mut e = Engine::new();
    let j = jason(&layout);
    load(&mut e, &layout, &j).unwrap();
    let before = (names(&layout.current), fp_dir(&layout.live));
    let out = load(&mut e, &layout, &j).unwrap();
    assert_eq!(out.archived, Archived::AlreadyActive);
    assert_eq!((names(&layout.current), fp_dir(&layout.live)), before);
}

#[test]
fn a_known_save_copied_by_hand_is_recognized() {
    let (_root, layout) = setup();
    let mut e = Engine::new();
    let j = jason(&layout);
    let o = jordanne(&layout);
    load(&mut e, &layout, &j).unwrap();

    // Le joueur remplace le dossier à la main par le contenu de Jordanne.
    for p in fs::read_dir(&layout.live).unwrap().flatten() {
        let _ = fs::remove_dir_all(p.path());
    }
    saves::extract_zip(&o, &layout.live, "saves", &mut |_| {}).unwrap();
    assert_eq!(
        status(&mut e, &layout),
        LiveStatus::Saved("Jordanne".into())
    );

    // Si elle joue dessus, c'est bien Jordanne qui est modifiée.
    play(&layout.live, "0009/user/SARC0001/v11/x.sav", b"more");
    assert_eq!(
        status(&mut e, &layout),
        LiveStatus::Modified("Jordanne".into())
    );
}

#[test]
fn an_unknown_save_copied_by_hand_is_kept_under_a_default_name() {
    let (_root, layout) = setup();
    let mut e = Engine::new();
    let j = jason(&layout);
    let o = jordanne(&layout);
    load(&mut e, &layout, &j).unwrap();

    // Le joueur copie à la main une save qu'on ne connaît pas (fichiers
    // plus anciens que le dernier chargement).
    for p in fs::read_dir(&layout.live).unwrap().flatten() {
        let _ = fs::remove_dir_all(p.path());
    }
    write_tree(&layout.live, &[("0009/user/Player~zz/v1/data.bin", b"stranger")]);
    set_mtime(&layout.live, SystemTime::now() - Duration::from_secs(86_400));
    let stranger = fp_dir(&layout.live);
    let LiveStatus::Unknown { suggested } = status(&mut e, &layout) else {
        panic!("attendu : save inconnue");
    };

    // On charge Jordanne : l'inconnue est archivée sous son nom par défaut.
    let out = load(&mut e, &layout, &o).unwrap();
    assert_eq!(out.archived, Archived::New(suggested.clone()));
    assert_eq!(
        fp_zip(&layout.saves.join(format!("{suggested}.zip"))),
        stranger
    );
    // Et Jason n'a pas été touchée.
    assert_eq!(fp_zip(&j), fp_zip(&layout.saves.join("Jason.zip")));
    assert!(names(&layout.saves).contains(&"Jason.zip".to_string()));
}

#[test]
fn an_old_version_is_recognized_and_needs_no_new_archive() {
    let (_root, layout) = setup();
    let mut e = Engine::new();
    let j = jason(&layout);
    jordanne(&layout);
    let original = fp_zip(&j);
    load(&mut e, &layout, &j).unwrap();
    play(&layout.live, "0009/user/SARC0001/v11/x.sav", b"v2");
    load(&mut e, &layout, &layout.saves.join("Jordanne.zip")).unwrap();

    // L'ancienne version de Jason est dans Current : on la recharge.
    let old = names(&layout.current)
        .into_iter()
        .find(|n| n.ends_with(".zip"))
        .unwrap();
    load(&mut e, &layout, &layout.current.join(&old)).unwrap();
    assert_eq!(fp_dir(&layout.live), original);
    assert_eq!(status(&mut e, &layout), LiveStatus::OldVersion("Jason".into()));

    // La quitter ne crée rien de nouveau : elle est déjà gardée.
    let before = names(&layout.saves);
    let out = load(&mut e, &layout, &layout.saves.join("Jordanne.zip")).unwrap();
    assert_eq!(out.archived, Archived::AlreadyStored("Jason".into()));
    assert_eq!(names(&layout.saves), before);
}

#[test]
fn archive_says_so_when_the_active_save_is_already_archived() {
    let (_root, layout) = setup();
    let mut e = Engine::new();
    assert!(matches!(
        e.archive(&layout, &mut |_, _| {}),
        Err(SaveError::LiveEmpty)
    ));
    load(&mut e, &layout, &jason(&layout)).unwrap();
    assert_eq!(
        e.archive(&layout, &mut |_, _| {}).unwrap(),
        ArchiveOutcome::AlreadySaved("Jason".into())
    );
    assert_eq!(names(&layout.saves), vec!["Jason.zip"]);
}

#[test]
fn two_unknown_saves_with_the_same_date_never_overwrite_each_other() {
    let (_root, layout) = setup();
    let mut e = Engine::new();
    let stamp = SystemTime::now() - Duration::from_secs(5000);
    write_tree(&layout.live, &[("a/b.bin", b"one")]);
    set_mtime(&layout.live, stamp);
    let first = match e.archive(&layout, &mut |_, _| {}).unwrap() {
        ArchiveOutcome::New(n) => n,
        o => panic!("{o:?}"),
    };
    // Une autre save inconnue, modifiée exactement à la même date.
    for p in fs::read_dir(&layout.live).unwrap().flatten() {
        let _ = fs::remove_dir_all(p.path());
    }
    write_tree(&layout.live, &[("a/b.bin", b"two")]);
    set_mtime(&layout.live, stamp);
    let second = match e.archive(&layout, &mut |_, _| {}).unwrap() {
        ArchiveOutcome::New(n) => n,
        o => panic!("{o:?}"),
    };
    assert_ne!(first, second);
    assert_eq!(names(&layout.saves).len(), 2);
}

// ─────────────────────────── jamais rien de perdu ──────────────────────

#[test]
fn nothing_is_ever_lost_across_many_switches() {
    let (_root, layout) = setup();
    let mut e = Engine::new();
    let slots = ["Jason", "Jordanne", "100%", "Cheated Save"];
    for (i, s) in slots.iter().enumerate() {
        make_zip(
            &layout.saves.join(format!("{s}.zip")),
            &[
                ("0009/user/p/data.bin", format!("{s}-base").as_bytes()),
                ("0009/user/p/n.sav", &[i as u8; 64]),
            ],
        );
    }
    // Tous les états qu'a eus le dossier actif au cours du scénario.
    let mut seen: Vec<String> = Vec::new();
    let order = [0, 1, 2, 3, 1, 0, 3, 2, 2, 0, 1, 3, 0];
    for (step, &i) in order.iter().enumerate() {
        let zip = layout.saves.join(format!("{}.zip", slots[i]));
        load(&mut e, &layout, &zip).unwrap();
        seen.push(fp_dir(&layout.live));
        // Une fois sur deux, le joueur joue.
        if step % 2 == 0 {
            play(
                &layout.live,
                "0009/user/p/n.sav",
                format!("progress-{step}").as_bytes(),
            );
            seen.push(fp_dir(&layout.live));
        }
    }
    // Chaque état doit exister quelque part : zip de Saves, zip ou dossier
    // de Current, ou dossier actif.
    let mut kept: Vec<String> = vec![fp_dir(&layout.live)];
    for dir in [&layout.saves, &layout.current] {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let p = entry.path();
            if p.extension().is_some_and(|x| x == "zip") {
                kept.push(fp_zip(&p));
            } else if p.is_dir() {
                kept.push(fp_dir(&p));
            }
        }
    }
    for fp in &seen {
        assert!(kept.contains(fp), "un état de la save a été perdu");
    }
    // Hormis le journal, l'état et le verrou : rien d'autre dans SaveManager.
    let extra: Vec<String> = names(&layout.manager)
        .into_iter()
        .filter(|n| !["Current", "Saves", "journal.log", "state.json", ".lock"].contains(&n.as_str()))
        .collect();
    assert!(extra.is_empty(), "{extra:?}");
}

#[test]
fn a_corrupted_zip_is_refused_before_anything_changes() {
    let (_root, layout) = setup();
    let mut e = Engine::new();
    write_tree(&layout.live, &[("0009/a.bin", b"precious")]);
    let before = read_tree(&layout.live);

    let bad = layout.saves.join("bad.zip");
    fs::write(&bad, b"this is not a zip").unwrap();
    let err = load(&mut e, &layout, &bad).unwrap_err();
    assert!(matches!(err, SaveError::ZipInvalid(_)), "{err:?}");

    // Un zip dont le contenu a été altéré (CRC faux).
    let tampered = layout.saves.join("tampered.zip");
    make_zip(&tampered, &[("0009/b.bin", b"AAAAAAAAAAAAAAAA")]);
    let mut bytes = fs::read(&tampered).unwrap();
    let pos = bytes.windows(4).position(|w| w == b"AAAA").unwrap();
    bytes[pos] = b'B';
    fs::write(&tampered, bytes).unwrap();
    let err = load(&mut e, &layout, &tampered).unwrap_err();
    assert!(matches!(err, SaveError::ZipInvalid(_)), "{err:?}");

    assert_eq!(read_tree(&layout.live), before);
    assert!(names(&layout.current).is_empty());
    assert!(names(&layout.manager).iter().all(|n| !n.starts_with(".staging")));
}

#[test]
fn a_zip_rooted_under_saves_is_normalized() {
    let (_root, layout) = setup();
    let mut e = Engine::new();
    let zip = layout.saves.join("hand-made.zip");
    make_zip(&zip, &[("saves/0009/user/a.bin", b"x"), ("saves/0009/b.bin", b"y")]);
    load(&mut e, &layout, &zip).unwrap();
    let tree: Vec<String> = read_tree(&layout.live).into_iter().map(|t| t.0).collect();
    assert_eq!(tree, vec!["0009/b.bin", "0009/user/a.bin"]);
}

#[test]
fn zip_slip_entries_are_ignored() {
    let (root, layout) = setup();
    let mut e = Engine::new();
    let zip = layout.saves.join("evil.zip");
    make_zip(&zip, &[("../../escaped.txt", b"gotcha"), ("ok/a.bin", b"fine")]);
    load(&mut e, &layout, &zip).unwrap();
    assert!(!root.join("escaped.txt").exists());
    assert!(!layout.manager.join("escaped.txt").exists());
    assert!(layout.live.join("ok/a.bin").is_file());
}

#[test]
fn a_zip_outside_the_library_is_refused() {
    let (root, layout) = setup();
    let mut e = Engine::new();
    let zip = root.join("elsewhere.zip");
    make_zip(&zip, &[("a.bin", b"x")]);
    assert!(matches!(
        load(&mut e, &layout, &zip),
        Err(SaveError::NotInLibrary)
    ));
}

#[test]
fn interrupted_leftovers_are_reported_and_never_touched() {
    let (_root, layout) = setup();
    let mut e = Engine::new();
    let leftover = layout.manager.join(".staging-2026-01-01 00-00-00");
    write_tree(&leftover, &[("0009/precious.bin", b"half-done")]);
    assert_eq!(snap(&mut e, &layout).leftovers, vec![leftover.clone()]);
    load(&mut e, &layout, &jason(&layout)).unwrap();
    assert!(leftover.join("0009/precious.bin").is_file());
}

// ───────────────────────── une action à la fois ────────────────────────

#[test]
fn a_second_instance_is_refused_while_one_is_working() {
    let (_root, layout) = setup();
    let mut e = Engine::new();
    let j = jason(&layout);
    let lock = OpLock::acquire(&layout).unwrap();
    assert!(matches!(load(&mut e, &layout, &j), Err(SaveError::Busy)));
    assert!(matches!(
        e.archive(&layout, &mut |_, _| {}),
        Err(SaveError::Busy)
    ));
    assert!(matches!(
        e.rename(&layout, &j, "x", &mut |_, _| {}),
        Err(SaveError::Busy)
    ));
    assert!(matches!(
        e.import(&layout, &j, &mut |_, _| {}),
        Err(SaveError::Busy)
    ));
    // Rien n'a bougé.
    assert!(j.is_file());
    assert!(read_tree(&layout.live).is_empty());
    // Une fois le verrou relâché, tout refonctionne.
    drop(lock);
    load(&mut e, &layout, &j).unwrap();
}

#[test]
fn the_lock_is_released_after_every_operation_even_a_failed_one() {
    let (_root, layout) = setup();
    let mut e = Engine::new();
    let bad = layout.saves.join("bad.zip");
    fs::write(&bad, b"nope").unwrap();
    assert!(load(&mut e, &layout, &bad).is_err());
    assert!(OpLock::acquire(&layout).is_ok());
}

#[test]
fn progress_never_goes_backwards_and_reaches_the_end() {
    let (_root, layout) = setup();
    let mut e = Engine::new();
    write_tree(&layout.live, &[("0009/a.bin", &[7u8; 5000])]);
    let j = jason(&layout);
    let mut seen: Vec<f32> = Vec::new();
    e.load(&layout, &j, &mut |step: Step, frac: f32| {
        seen.push(saves::overall(Plan::Load, step, frac));
    })
    .unwrap();
    assert!(seen.len() > 5);
    assert!(
        seen.windows(2).all(|w| w[1] + 1e-4 >= w[0]),
        "la progression recule : {seen:?}"
    );
    assert!(*seen.last().unwrap() > 0.9, "{seen:?}");
}

// ───────────────────────── renommer, importer, dossier ─────────────────

#[test]
fn rename_keeps_the_zip_and_never_overwrites() {
    let (_root, layout) = setup();
    let mut e = Engine::new();
    let j = jason(&layout);
    let o = jordanne(&layout);
    let fp = fp_zip(&j);

    assert_eq!(
        e.rename(&layout, &j, "Jason 100%", &mut |_, _| {}).unwrap(),
        "Jason 100%.zip"
    );
    assert_eq!(fp_zip(&layout.saves.join("Jason 100%.zip")), fp);
    // Un nom déjà pris est refusé : rien n'est écrasé.
    let before = fp_zip(&o);
    assert!(matches!(
        e.rename(&layout, &layout.saves.join("Jason 100%.zip"), "Jordanne", &mut |_, _| {}),
        Err(SaveError::RenameExists(_))
    ));
    assert_eq!(fp_zip(&o), before);
    // Les noms interdits sous Windows sont refusés.
    for bad in ["", "   ", "a/b", "a\\b", "a:b", "a*b", "a?b", "a\"b", "a<b", "a|b", "CON", "nul.zip", "COM1"] {
        assert!(
            matches!(
                e.rename(&layout, &layout.saves.join("Jason 100%.zip"), bad, &mut |_, _| {}),
                Err(SaveError::RenameInvalid)
            ),
            "{bad:?} aurait dû être refusé"
        );
    }
    // Un changement de casse seul est permis.
    e.rename(&layout, &layout.saves.join("Jason 100%.zip"), "JASON 100%", &mut |_, _| {})
        .unwrap();
    assert!(names(&layout.saves).contains(&"JASON 100%.zip".to_string()));
}

#[test]
fn renaming_the_active_save_keeps_it_active_and_history_cannot_be_renamed() {
    let (_root, layout) = setup();
    let mut e = Engine::new();
    let j = jason(&layout);
    jordanne(&layout);
    load(&mut e, &layout, &j).unwrap();
    e.rename(&layout, &j, "Papa", &mut |_, _| {}).unwrap();
    assert_eq!(status(&mut e, &layout), LiveStatus::Saved("Papa".into()));
    // Elle est modifiée : toujours « Papa ».
    play(&layout.live, "0009/user/SARC0001/v11/x.sav", b"z");
    assert_eq!(status(&mut e, &layout), LiveStatus::Modified("Papa".into()));
    // Une ancienne version (dans Current) ne se renomme pas.
    load(&mut e, &layout, &layout.saves.join("Jordanne.zip")).unwrap();
    let old = layout
        .current
        .join(names(&layout.current).into_iter().find(|n| n.ends_with(".zip")).unwrap());
    assert!(matches!(
        e.rename(&layout, &old, "autre", &mut |_, _| {}),
        Err(SaveError::NotInLibrary)
    ));
}

#[test]
fn import_copies_without_overwriting_and_refuses_bad_zips() {
    let (root, layout) = setup();
    let mut e = Engine::new();
    let src = root.join("friend.zip");
    make_zip(&src, &[("0009/a.bin", b"1")]);
    assert_eq!(e.import(&layout, &src, &mut |_, _| {}).unwrap(), "friend.zip");
    assert_eq!(e.import(&layout, &src, &mut |_, _| {}).unwrap(), "friend (2).zip");
    assert!(src.is_file(), "l'original reste en place");
    assert_eq!(fp_zip(&layout.saves.join("friend.zip")), fp_zip(&src));

    let junk = root.join("junk.zip");
    fs::write(&junk, b"not a zip").unwrap();
    assert!(matches!(
        e.import(&layout, &junk, &mut |_, _| {}),
        Err(SaveError::ZipInvalid(_))
    ));
    assert!(names(&layout.saves).iter().all(|n| !n.starts_with('.')));
}

#[test]
fn a_huge_folder_is_refused_as_a_save_folder() {
    let root = sandbox("big");
    let live = root.join("many");
    fs::create_dir_all(&live).unwrap();
    for i in 0..(saves::MAX_LIVE_FILES + 5) {
        fs::write(live.join(format!("f{i}")), b"x").unwrap();
    }
    assert!(matches!(
        saves::check_live_folder(&live),
        Err(SaveError::TooBig)
    ));
    assert!(saves::check_live_folder(&root.join("missing")).is_err());
    // Et le moteur n'y touche pas.
    let cfg = Config {
        live_dir: live.to_string_lossy().into_owned(),
        ..Config::default()
    };
    let layout = cfg.layout().unwrap();
    layout.ensure_dirs().unwrap();
    let mut e = Engine::new();
    let zip = layout.saves.join("a.zip");
    make_zip(&zip, &[("a.bin", b"x")]);
    assert!(matches!(load(&mut e, &layout, &zip), Err(SaveError::TooBig)));
    assert_eq!(fs::read_dir(&live).unwrap().count() as u64, saves::MAX_LIVE_FILES + 5);
}

#[test]
fn slot_names_are_read_back_from_old_version_files() {
    assert_eq!(saves::slot_of("Jason [2026-12-20 01-02-03]"), "Jason");
    assert_eq!(saves::slot_of("Jason [2026-12-20 01-02-03-2]"), "Jason");
    assert_eq!(saves::slot_of("Run [any%] [2026-12-20 01-02-03]"), "Run [any%]");
    assert_eq!(saves::slot_of("Run [any%]"), "Run [any%]");
    assert_eq!(saves::slot_of("Jason"), "Jason");
    assert_eq!(saves::slot_of("[2026-12-20 01-02-03]"), "[2026-12-20 01-02-03]");
}

// ───────────────── zips faits depuis n'importe quel dossier ─────────────

const CORE: [(&str, &[u8]); 2] = [
    ("0009/user/Player~aa/v193/data.bin", &[1, 2, 3, 250]),
    ("0009/user/SARC0001/v11/x.sav", b"jason-progress"),
];

/// Les mêmes saves, zippées depuis des dossiers différents.
type Entries = Vec<(String, Vec<u8>)>;

fn layouts() -> Vec<(&'static str, Entries)> {
    let with = |prefix: &str, sep: &str| -> Entries {
        CORE.iter()
            .map(|(n, d)| {
                let name = format!("{prefix}{n}").replace('/', sep);
                (name, d.to_vec())
            })
            .collect()
    };
    let siblings = |base: &str| -> Entries {
        vec![
            (format!("{base}menu_style.ini"), b"style = classic".to_vec()),
            (
                format!("{base}storage/settings/settings.xml"),
                b"<xml/>".to_vec(),
            ),
        ]
    };
    let mut out = vec![
        ("contenu seul", with("", "/")),
        ("saves/", with("saves/", "/")),
        ("SAVES/ majuscules", with("SAVES/", "/")),
        ("backslash, contenu seul", with("", "\\")),
        ("backslash, saves\\", with("saves/", "\\")),
    ];
    let mut v = with("7952987A/saves/", "/");
    v.extend(siblings("7952987A/"));
    out.push(("dossier 7952987A", v));
    let mut v = with("data/7952987A/saves/", "/");
    v.extend(siblings("data/7952987A/"));
    out.push(("dossier data", v));
    let mut v = with("Data/7952987A/saves/", "/");
    v.extend(siblings("Data/7952987A/"));
    out.push(("dossier Data majuscule", v));
    let mut v = with("Game/data/7952987A/saves/", "/");
    v.extend(siblings("Game/data/7952987A/"));
    out.push(("racine du jeu", v));
    let mut v = with("saves/", "/");
    v.push(("__MACOSX/saves/._x".into(), b"junk".to_vec()));
    v.push(("saves/.DS_Store".into(), b"junk".to_vec()));
    out.push(("fichiers parasites macOS", v));
    out
}

fn make_zip_owned(path: &Path, entries: &[(String, Vec<u8>)]) {
    let refs: Vec<(&str, &[u8])> = entries
        .iter()
        .map(|(n, d)| (n.as_str(), d.as_slice()))
        .collect();
    make_zip(path, &refs);
}

#[test]
fn a_zip_made_from_any_folder_gives_the_same_save() {
    let (_root, layout) = setup();
    let reference = sandbox("ref");
    write_tree(&reference, &CORE);
    let expected = fp_dir(&reference);
    for (label, entries) in layouts() {
        let z = layout.saves.join("t.zip");
        make_zip_owned(&z, &entries);
        assert_eq!(fp_zip(&z), expected, "empreinte différente : {label}");
        let _ = fs::remove_file(&z);
    }
}

#[test]
fn loading_a_zip_from_any_folder_puts_only_the_saves_in_place() {
    for (label, entries) in layouts() {
        let (_root, layout) = setup();
        let z = layout.saves.join("Test.zip");
        make_zip_owned(&z, &entries);
        let mut e = Engine::new();
        load(&mut e, &layout, &z).unwrap_or_else(|err| panic!("{label} : {err:?}"));
        let got = read_tree(&layout.live);
        let mut expected: Vec<(String, Vec<u8>)> = CORE
            .iter()
            .map(|(n, d)| (n.to_string(), d.to_vec()))
            .collect();
        expected.sort();
        assert_eq!(got, expected, "contenu du dossier du jeu : {label}");
        assert_eq!(
            status(&mut e, &layout),
            LiveStatus::Saved("Test".into()),
            "{label}"
        );
        // Le zip d'origine n'a pas bougé.
        assert!(z.is_file(), "{label}");
    }
}

#[test]
fn archiving_then_reloading_is_a_perfect_round_trip() {
    let (_root, layout) = setup();
    write_tree(&layout.live, &CORE);
    let mut e = Engine::new();
    let a = e.archive(&layout, &mut |_, _| {}).unwrap();
    assert!(matches!(a, ArchiveOutcome::New(_)), "{a:?}");
    let zip = snap(&mut e, &layout).saves[0].path.clone();
    assert_eq!(fp_zip(&zip), fp_dir(&layout.live));
}

#[test]
fn entries_that_escape_the_folder_are_never_extracted() {
    let (root, layout) = setup();
    let z = layout.saves.join("Evil.zip");
    make_zip(
        &z,
        &[
            ("0009/ok.bin", b"ok"),
            ("..\\evil1.txt", b"x"),
            ("../evil2.txt", b"x"),
            ("/abs/evil3.txt", b"x"),
            ("C:/evil4.txt", b"x"),
            ("C:\\evil5.txt", b"x"),
            ("0009/../../evil6.txt", b"x"),
        ],
    );
    let mut e = Engine::new();
    load(&mut e, &layout, &z).unwrap();
    // Rien n'a été écrit hors du dossier du jeu. (Un « /abs/x » est lu comme
    // un chemin relatif : il reste donc dans le dossier.)
    for p in files_of(&root) {
        if p.to_string_lossy().contains("evil") {
            assert!(
                p.starts_with(&layout.live),
                "{} est sorti du dossier",
                p.display()
            );
        }
    }
    let got: Vec<String> = read_tree(&layout.live).into_iter().map(|(n, _)| n).collect();
    assert_eq!(got, vec!["0009/ok.bin", "abs/evil3.txt"]);
}

#[test]
fn zips_that_cannot_be_a_save_are_refused_without_touching_anything() {
    let (_root, layout) = setup();
    write_tree(&layout.live, &CORE);
    let before = read_tree(&layout.live);
    let mut e = Engine::new();
    // Zip vide, zip avec seulement des dossiers, fichier qui n'est pas un zip.
    let empty = layout.saves.join("Empty.zip");
    make_zip(&empty, &[]);
    let only_dirs = layout.saves.join("Dirs.zip");
    {
        let f = fs::File::create(&only_dirs).unwrap();
        let mut z = zip::ZipWriter::new(f);
        z.add_directory("saves/", zip::write::SimpleFileOptions::default())
            .unwrap();
        z.finish().unwrap();
    }
    let fake = layout.saves.join("Fake.zip");
    fs::write(&fake, b"this is not a zip").unwrap();
    let truncated = layout.saves.join("Cut.zip");
    make_zip(&truncated, &[("0009/a.bin", &[7u8; 5000])]);
    let bytes = fs::read(&truncated).unwrap();
    fs::write(&truncated, &bytes[..bytes.len() / 2]).unwrap();
    for z in [&empty, &only_dirs, &fake, &truncated] {
        assert!(load(&mut e, &layout, z).is_err(), "{}", z.display());
        assert_eq!(read_tree(&layout.live), before, "{}", z.display());
    }
    // Et rien d'autre n'a été créé dans le dossier du gestionnaire.
    assert_eq!(
        names(&layout.manager),
        vec![".lock", "Current", "Saves", "journal.log", "state.json"]
            .into_iter()
            .filter(|n| layout.manager.join(n).exists())
            .map(String::from)
            .collect::<Vec<_>>()
    );
    assert!(names(&layout.current).is_empty());
}

#[test]
fn zip_names_with_odd_characters_survive() {
    let (_root, layout) = setup();
    let z = layout.saves.join("Odd.zip");
    make_zip(
        &z,
        &[
            ("0009/user/Joueur é à ü #1/data (1).bin", b"a"),
            ("0009/user/日本語/x.sav", b"b"),
            ("0009/a b/c d.txt", b"c"),
        ],
    );
    let mut e = Engine::new();
    load(&mut e, &layout, &z).unwrap();
    assert_eq!(status(&mut e, &layout), LiveStatus::Saved("Odd".into()));
    assert_eq!(read_tree(&layout.live).len(), 3);
}

/// L'histoire d'un couple : chacun joue sa save, change de save en
/// lançant le gestionnaire, et retrouve exactement sa progression.
#[test]
fn two_players_and_a_cheat_save_each_get_their_progress_back() {
    let (_root, layout) = setup();
    let mut e = Engine::new();
    let sav = "0009/user/SARC0001/v11/x.sav";
    let math = layout.saves.join("Math.zip");
    make_zip(&math, &[("0009/user/Player~aa/v1/data.bin", b"start"), (sav, b"math-0")]);
    let jordanne = layout.saves.join("Jordanne.zip");
    make_zip(&jordanne, &[("0009/user/Player~bb/v1/data.bin", b"start"), (sav, b"jordanne-0")]);
    let cheat = layout.saves.join("Cheat.zip");
    make_zip(&cheat, &[("0009/user/Player~cc/v1/data.bin", b"start"), (sav, b"cheat-0")]);

    // Math joue cinq jours.
    load(&mut e, &layout, &math).unwrap();
    play(&layout.live, sav, b"math-5-days");
    let math_played = fp_dir(&layout.live);

    // Sa conjointe choisit « Jordanne » : Math est mis de côté tout seul.
    let out = load(&mut e, &layout, &jordanne).unwrap();
    assert_eq!(out.archived, Archived::Updated("Math".into()));
    assert_eq!(fp_zip(&math), math_played);
    play(&layout.live, sav, b"jordanne-3-weeks");
    let jordanne_played = fp_dir(&layout.live);

    // Retour à « Math » : Jordanne est mise de côté, Math est comme il l'a laissé.
    let out = load(&mut e, &layout, &math).unwrap();
    assert_eq!(out.archived, Archived::Updated("Jordanne".into()));
    assert_eq!(fp_dir(&layout.live), math_played);
    assert_eq!(fp_zip(&jordanne), jordanne_played);

    // Un petit tour par « Cheat », puis retour à Math.
    play(&layout.live, sav, b"math-6-days");
    let math_more = fp_dir(&layout.live);
    let out = load(&mut e, &layout, &cheat).unwrap();
    assert_eq!(out.archived, Archived::Updated("Math".into()));
    play(&layout.live, sav, b"cheat-money");
    load(&mut e, &layout, &math).unwrap();
    assert_eq!(fp_dir(&layout.live), math_more);
    assert_eq!(status(&mut e, &layout), LiveStatus::Saved("Math".into()));

    // Et Jordanne n'a pas bougé.
    load(&mut e, &layout, &jordanne).unwrap();
    assert_eq!(fp_dir(&layout.live), jordanne_played);

    // Toutes les saves sont toujours là, aucune en double.
    let zips: Vec<String> = names(&layout.saves);
    assert_eq!(zips, vec!["Cheat.zip", "Jordanne.zip", "Math.zip"]);
}

#[test]
fn loading_the_save_that_is_already_active_extracts_nothing() {
    let (_root, layout) = setup();
    let mut e = Engine::new();
    let j = jason(&layout);
    load(&mut e, &layout, &j).unwrap();
    let before = read_tree(&layout.live);
    let mut steps = Vec::new();
    let out = e
        .load(&layout, &j, &mut |s, _| steps.push(s))
        .unwrap();
    assert_eq!(out.archived, Archived::AlreadyActive);
    assert!(!steps.contains(&Step::Extract), "{steps:?}");
    assert_eq!(read_tree(&layout.live), before);
    assert_eq!(names(&layout.current), Vec::<String>::new());
}

#[test]
fn zip_extension_is_removed_once_and_in_any_case() {
    assert_eq!(saves::strip_zip("Jason.zip"), "Jason");
    assert_eq!(saves::strip_zip("Jason.ZIP"), "Jason");
    assert_eq!(saves::strip_zip("a.zip.zip"), "a.zip");
    assert_eq!(saves::strip_zip("zip"), "zip");
    assert_eq!(saves::strip_zip("é.zip"), "é");
    assert_eq!(saves::strip_zip("日本"), "日本");
}

/// Le joueur glisse un .zip dans le dossier Saves avec l'Explorateur :
/// l'app doit le voir au prochain scan, et il doit se charger.
#[test]
fn a_zip_dropped_by_hand_in_saves_is_scanned_and_works() {
    let (_root, layout) = setup();
    let mut e = Engine::new();
    assert!(snap(&mut e, &layout).saves.is_empty());

    // Zips posés à la main : noms variés, extension en majuscules, zip
    // fait depuis le dossier 7952987A, et des fichiers qui ne sont pas des saves.
    make_zip(&layout.saves.join("Mathieu 100%.zip"), &CORE);
    let mut from_game_folder: Entries = CORE
        .iter()
        .map(|(n, d)| (format!("7952987A/saves/{n}"), d.to_vec()))
        .collect();
    from_game_folder.push(("7952987A/menu_style.ini".into(), b"style".to_vec()));
    make_zip_owned(&layout.saves.join("Copie Jordanne.ZIP"), &from_game_folder);
    fs::write(layout.saves.join("notes.txt"), b"hello").unwrap();
    fs::write(layout.saves.join("Brouillon.zip.part"), b"x").unwrap();
    fs::create_dir_all(layout.saves.join("Sous-dossier")).unwrap();
    make_zip(&layout.saves.join("Sous-dossier").join("Ignorée.zip"), &CORE);

    let s = snap(&mut e, &layout);
    let found: Vec<&str> = s.saves.iter().map(|z| z.name.as_str()).collect();
    assert_eq!(found, vec!["Copie Jordanne.ZIP", "Mathieu 100%.zip"]);
    assert!(s.saves.iter().all(|z| z.fingerprint.is_some() && z.entries == Some(2)));
    // Même contenu, deux zips : ce sont bien les mêmes saves.
    assert_eq!(s.saves[0].fingerprint, s.saves[1].fingerprint);

    // Ils se chargent, et le gestionnaire sait laquelle est active.
    let z = s.saves[1].path.clone();
    load(&mut e, &layout, &z).unwrap();
    assert!(matches!(status(&mut e, &layout), LiveStatus::Saved(_)));
    let z = snap(&mut e, &layout).saves[0].path.clone();
    load(&mut e, &layout, &z).unwrap();
    assert_eq!(read_tree(&layout.live).len(), 2);
}

/// Un zip en cours de copie (incomplet) est signalé, puis accepté dès
/// que la copie est terminée, sans relancer l'app.
#[test]
fn a_zip_still_being_copied_becomes_valid_when_the_copy_ends() {
    let (_root, layout) = setup();
    let mut e = Engine::new();
    let full = layout.saves.join("Full.zip");
    make_zip(&full, &[("0009/a.bin", &[9u8; 20_000])]);
    let bytes = fs::read(&full).unwrap();
    fs::remove_file(&full).unwrap();

    let target = layout.saves.join("Nouvelle.zip");
    fs::write(&target, &bytes[..bytes.len() / 3]).unwrap();
    let z = snap(&mut e, &layout).saves[0].clone();
    assert!(z.fingerprint.is_none() && z.entries.is_none());
    assert!(load(&mut e, &layout, &z.path).is_err());

    fs::write(&target, &bytes).unwrap();
    let z = snap(&mut e, &layout).saves[0].clone();
    assert!(z.fingerprint.is_some() && z.entries == Some(1));
    load(&mut e, &layout, &z.path).unwrap();
}
