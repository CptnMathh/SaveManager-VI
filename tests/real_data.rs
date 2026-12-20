// Test sur une vraie save du joueur. Ignoré par défaut ; pour le lancer :
//
//   set SAVEMANAGER_REAL_SAVE=D:\chemin\vers\le\dossier\saves
//   cargo test --test real_data -- --ignored --nocapture
//
// Le dossier est COPIÉ dans un bac à sable temporaire : l'original n'est
// jamais touché.

use save_manager::config::Config;
use save_manager::saves::{self, Archived, Engine, LiveStatus};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        if src.is_dir() {
            copy_tree(&src, &dst);
        } else {
            fs::copy(&src, &dst).unwrap();
        }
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

#[test]
#[ignore]
fn real_save_survives_a_full_switch_cycle() {
    let Ok(real) = std::env::var("SAVEMANAGER_REAL_SAVE") else {
        println!("SAVEMANAGER_REAL_SAVE non défini : test ignoré");
        return;
    };
    let sandbox = std::env::temp_dir().join(format!("savemanager-real-{}", std::process::id()));
    let live = sandbox.join("7952987A").join("saves");
    copy_tree(&PathBuf::from(&real), &live);
    let original = read_tree(&live);
    println!("copie : {} fichiers", original.len());

    let cfg = Config {
        live_dir: live.to_string_lossy().into_owned(),
        ..Config::default()
    };
    let layout = cfg.layout().unwrap();
    layout.ensure_dirs().unwrap();
    let mut engine = Engine::new();

    // La save réelle n'est encore connue d'aucune archive.
    let snap = engine.snapshot(&layout, &mut |_, _| {});
    println!("état au départ : {:?}", snap.live.status);
    assert!(matches!(snap.live.status, LiveStatus::Unknown { .. }));

    // Un autre joueur : un zip fait d'une variante de la vraie save.
    let friend = layout.saves.join("Ami.zip");
    {
        let file = fs::File::create(&friend).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        for (i, (rel, data)) in original.iter().enumerate() {
            zip.start_file(rel.as_str(), options).unwrap();
            if i == 0 {
                zip.write_all(b"AUTRE JOUEUR").unwrap();
            } else {
                zip.write_all(data).unwrap();
            }
        }
        zip.finish().unwrap();
    }

    // Changement : la save réelle est archivée sous un nom par défaut.
    let out = engine.load(&layout, &friend, &mut |_, _| {}).unwrap();
    let Archived::New(kept) = out.archived else {
        panic!("attendu : la save réelle archivée, eu {:?}", out.archived);
    };
    println!("la vraie save a été archivée sous : {kept}");
    assert_eq!(
        fs::read(live.join(&original[0].0)).unwrap(),
        b"AUTRE JOUEUR"
    );

    // Retour à la save réelle.
    let back = layout.saves.join(format!("{kept}.zip"));
    engine.load(&layout, &back, &mut |_, _| {}).unwrap();
    assert_eq!(
        read_tree(&live),
        original,
        "la save réelle doit revenir identique"
    );
    println!(
        "OK : {} fichiers identiques octet par octet",
        original.len()
    );
    println!(
        "journal :\n{}",
        fs::read_to_string(&layout.journal).unwrap()
    );
    let _ = saves::latest_modified(&live); // l'API publique reste utilisable
    let _ = fs::remove_dir_all(&sandbox);
}
