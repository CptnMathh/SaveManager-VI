// SaveManager — gestionnaire de sauvegardes pour le portage de GTA 6.
//
// Principe fondateur : lors d'un changement de sauvegarde, rien ne se
// perd et rien n'est supprimé. Voir saves.rs pour la mécanique ; ce
// fichier ne contient que l'interface.
//
// Une seule action à la fois : tout ce qui touche au disque passe par un
// thread de fond, et l'interface refuse (en le disant) toute nouvelle
// action tant que la précédente n'est pas terminée.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod theme;

use eframe::egui::{self, Align, Color32, Layout as UiLayout, RichText};
use save_manager::config::{self, Config, SCALE_STEPS};
use save_manager::i18n::{self, ALL_LANGS, Key, Lang, fmt, tr};
use save_manager::saves::{
    self, ArchiveOutcome, Archived, Engine, Layout, LiveStatus, LoadOutcome, Origin, Plan,
    SaveError, Snapshot, Step, ZipInfo,
};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};
use theme::{BORDER, MUTED, ORANGE, PINK, RED, TEAL, TEXT, YELLOW};

// ───────────────────────────── le thread de fond ───────────────────────

/// Un travail confié au thread de fond : l'interface ne bloque jamais.
enum Job {
    Scan,
    Load { zip: PathBuf, slot: String },
    Archive,
    Import { src: PathBuf },
    Rename { path: PathBuf, text: String, old: String },
}

impl Job {
    fn plan(&self) -> Plan {
        match self {
            Job::Scan => Plan::Scan,
            Job::Load { .. } => Plan::Load,
            Job::Archive => Plan::Archive,
            Job::Import { .. } => Plan::Import,
            Job::Rename { .. } => Plan::Rename,
        }
    }
}

enum Outcome {
    Scanned,
    Loaded(LoadOutcome),
    Archived(ArchiveOutcome),
    Imported(String),
    Renamed(String),
}

struct Request {
    id: u64,
    job: Job,
    layout: Layout,
}

enum Msg {
    Progress {
        id: u64,
        step: Step,
        frac: f32,
    },
    Done {
        id: u64,
        result: Result<Outcome, SaveError>,
        snapshot: Option<Box<Snapshot>>,
    },
}

fn run_job(
    engine: &mut Engine,
    layout: &Layout,
    job: &Job,
    report: saves::Report,
) -> Result<Outcome, SaveError> {
    match job {
        Job::Scan => Ok(Outcome::Scanned),
        Job::Load { zip, .. } => engine.load(layout, zip, report).map(Outcome::Loaded),
        Job::Archive => engine.archive(layout, report).map(Outcome::Archived),
        Job::Import { src } => engine.import(layout, src, report).map(Outcome::Imported),
        Job::Rename { path, text, .. } => engine
            .rename(layout, path, text, report)
            .map(Outcome::Renamed),
    }
}

fn worker(rx: Receiver<Request>, tx: Sender<Msg>, ctx: egui::Context) {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    let mut engine = Engine::new();
    while let Ok(req) = rx.recv() {
        let id = req.id;
        // On n'envoie que les changements visibles : au plus 100 par étape.
        let mut last: (Option<Step>, i32) = (None, -1);
        let mut report = |step: Step, frac: f32| {
            let pct = (frac.clamp(0.0, 1.0) * 100.0) as i32;
            if last != (Some(step), pct) {
                last = (Some(step), pct);
                let _ = tx.send(Msg::Progress { id, step, frac });
                ctx.request_repaint();
            }
        };
        let (result, snapshot) = if matches!(req.job, Job::Scan) {
            let snap = catch_unwind(AssertUnwindSafe(|| {
                engine.snapshot(&req.layout, &mut report)
            }));
            match snap {
                Ok(s) => (Ok(Outcome::Scanned), Some(Box::new(s))),
                Err(_) => (Err(SaveError::Io("erreur interne".into())), None),
            }
        } else {
            let result = catch_unwind(AssertUnwindSafe(|| {
                run_job(&mut engine, &req.layout, &req.job, &mut report)
            }))
            .unwrap_or_else(|_| Err(SaveError::Io("erreur interne".into())));
            // Réussi ou non, le disque a pu changer : on relit tout.
            let snap = catch_unwind(AssertUnwindSafe(|| {
                engine.snapshot(&req.layout, &mut |_, _| {})
            }))
            .ok()
            .map(Box::new);
            (result, snap)
        };
        if tx
            .send(Msg::Done {
                id,
                result,
                snapshot,
            })
            .is_err()
        {
            return;
        }
        ctx.request_repaint();
    }
}

// ───────────────────────────── l'application ───────────────────────────

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Saves,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tone {
    Ok,
    Warn,
    Error,
}

/// Un renommage en cours : le fichier, le texte saisi, et vrai tant que
/// le champ n'a pas encore reçu le focus.
#[derive(Clone)]
struct Renaming {
    path: PathBuf,
    text: String,
    focus: bool,
}

/// L'action en cours (il n'y en a jamais qu'une).
struct Running {
    id: u64,
    /// « Chargement de « Jason » », dans la langue de l'interface.
    label: String,
    plan: Plan,
    step: Option<Step>,
    frac: f32,
    /// Analyse automatique : discrète, on ne l'affiche que si elle dure.
    silent: bool,
    started: Instant,
    /// Le champ de renommage à rouvrir si l'action échoue.
    restore: Option<Renaming>,
}

impl Running {
    fn visible(&self) -> bool {
        !self.silent || self.started.elapsed() > Duration::from_millis(400)
    }

    fn overall(&self) -> f32 {
        match self.step {
            Some(step) => saves::overall(self.plan, step, self.frac),
            None => 0.0,
        }
    }
}

/// Ce qu'une ligne de la liste demande à l'application.
enum RowAction {
    Load(ZipInfo),
    StartRename(ZipInfo),
    CommitRename(Renaming),
    CancelRename,
}

struct App {
    config: Config,
    lang: Lang,
    page: Page,
    snap: Option<Snapshot>,
    /// Le champ « dossier des saves » (appliqué par le bouton).
    form_live: String,
    status: Option<(Tone, String)>,
    running: Option<Running>,
    /// Une action demandée pendant une analyse automatique : lancée dès
    /// qu'elle est finie.
    queued: Option<Job>,
    next_id: u64,
    /// Progression affichée (lissée) de la barre.
    shown: f32,
    pending_load: Option<ZipInfo>,
    renaming: Option<Renaming>,
    /// La fenêtre a été fermée pendant une action : on ferme après.
    close_after: bool,
    window_fitted: bool,
    frames: u32,
    was_focused: bool,
    jobs: Sender<Request>,
    results: Receiver<Msg>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install_fonts(&cc.egui_ctx);
        theme::apply_style(&cc.egui_ctx);
        // Le zoom est géré par l'application (réglage + Ctrl +/-/0).
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);

        let (jobs_tx, jobs_rx) = channel::<Request>();
        let (msg_tx, msg_rx) = channel::<Msg>();
        let ctx = cc.egui_ctx.clone();
        std::thread::spawn(move || worker(jobs_rx, msg_tx, ctx));

        let config = config::load();
        cc.egui_ctx.set_zoom_factor(config.zoom());
        let mut app = Self {
            lang: Lang::resolve(&config.language),
            form_live: config.live_dir.clone(),
            config,
            page: Page::Saves,
            snap: None,
            status: None,
            running: None,
            queued: None,
            next_id: 1,
            shown: 0.0,
            pending_load: None,
            renaming: None,
            close_after: false,
            window_fitted: false,
            frames: 0,
            was_focused: true,
            jobs: jobs_tx,
            results: msg_rx,
        };
        // Premier lancement : propose le launcher détecté le plus récent.
        if app.form_live.is_empty()
            && let Some(guess) = config::best_guess_live()
        {
            app.form_live = guess.to_string_lossy().into_owned();
        }
        // Les dossiers SaveManager existent dès le lancement — mais
        // seulement si l'emplacement des saves existe (disque absent ≠
        // dossiers créés au hasard).
        if let Ok(layout) = app.config.layout()
            && layout.live.is_dir()
        {
            let _ = layout.ensure_dirs();
        }
        app.request(Job::Scan, false);
        app
    }

    fn layout(&self) -> Option<Layout> {
        self.config.layout().ok()
    }

    fn set_error(&mut self, e: &SaveError) {
        self.status = Some((Tone::Error, error_text(self.lang, e)));
    }

    fn persist(&mut self) {
        if let Err(e) = config::save(&self.config) {
            self.set_error(&SaveError::Io(e));
        }
    }

    fn live_status(&self) -> Option<&LiveStatus> {
        self.snap.as_ref().map(|s| &s.live.status)
    }

    fn job_label(&self, job: &Job) -> String {
        let lang = self.lang;
        match job {
            Job::Scan => tr(lang, Key::ActScan).into(),
            Job::Load { slot, .. } => fmt(lang, Key::ActLoad, &[slot]),
            Job::Archive => tr(lang, Key::ActArchive).into(),
            Job::Import { src } => {
                let n = src
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                fmt(lang, Key::ActImport, &[&n])
            }
            Job::Rename { old, .. } => fmt(lang, Key::ActRename, &[old]),
        }
    }

    /// Y a-t-il une action en cours que le joueur peut voir ?
    fn busy(&self) -> bool {
        self.running.is_some()
    }

    /// L'ordre d'une action : une seule à la fois. Si une autre est en
    /// cours, on le dit (sauf pour une analyse automatique) et on refuse.
    fn request(&mut self, job: Job, announce: bool) -> bool {
        let Some(layout) = self.layout() else {
            return false;
        };
        if let Some(r) = &self.running {
            if announce {
                if r.silent && !matches!(job, Job::Scan) {
                    // Analyse automatique de quelques instants : on attend.
                    self.queued = Some(job);
                } else {
                    self.status = Some((Tone::Warn, fmt(self.lang, Key::BusyWith, &[&r.label])));
                }
            }
            return false;
        }
        let id = self.next_id;
        self.next_id += 1;
        let restore = match &job {
            Job::Rename { path, text, .. } => Some(Renaming {
                path: path.clone(),
                text: text.clone(),
                focus: true,
            }),
            _ => None,
        };
        self.running = Some(Running {
            id,
            label: self.job_label(&job),
            plan: job.plan(),
            step: None,
            frac: 0.0,
            silent: !announce,
            started: Instant::now(),
            restore,
        });
        self.shown = 0.0;
        if announce {
            self.status = None;
        }
        if self.jobs.send(Request { id, job, layout }).is_err() {
            self.running = None;
            self.set_error(&SaveError::Io("thread de fond arrêté".into()));
            return false;
        }
        true
    }

    /// Change la langue tout de suite et la retient.
    fn set_language(&mut self, code: &str) {
        self.config.language = code.to_string();
        self.lang = Lang::resolve(code);
        self.persist();
    }

    /// Change l'échelle de l'interface tout de suite et la retient.
    /// 0 = automatique.
    fn set_scale(&mut self, ctx: &egui::Context, scale: f32) {
        self.config.ui_scale = scale;
        ctx.set_zoom_factor(self.config.zoom());
        self.persist();
    }

    /// Ctrl + / Ctrl - / Ctrl 0 : l'échelle suivante, précédente, ou auto.
    fn zoom_shortcuts(&mut self, ctx: &egui::Context) {
        let (plus, minus, reset) = ctx.input(|i| {
            let c = i.modifiers.command;
            (
                c && (i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals)),
                c && i.key_pressed(egui::Key::Minus),
                c && i.key_pressed(egui::Key::Num0),
            )
        });
        let current = self.config.zoom();
        if reset {
            self.set_scale(ctx, 0.0);
        } else if plus {
            if let Some(next) = SCALE_STEPS.iter().copied().find(|s| *s > current + 0.01) {
                self.set_scale(ctx, next);
            }
        } else if minus
            && let Some(prev) = SCALE_STEPS
                .iter()
                .copied()
                .rev()
                .find(|s| *s < current - 0.01)
        {
            self.set_scale(ctx, prev);
        }
    }

    /// Valide le dossier des saves saisi, crée SaveManager à côté et
    /// enregistre.
    fn apply_path(&mut self) -> Result<(), SaveError> {
        let candidate = Config {
            live_dir: self.form_live.trim().to_string(),
            ..self.config.clone()
        };
        let layout = candidate.layout()?;
        saves::check_live_folder(&layout.live)?;
        layout.ensure_dirs()?;
        config::save(&candidate).map_err(SaveError::Io)?;
        self.config = candidate;
        self.form_live = self.config.live_dir.clone();
        self.snap = None;
        self.request(Job::Scan, false);
        Ok(())
    }

    fn poll_worker(&mut self, ctx: &egui::Context) {
        loop {
            match self.results.try_recv() {
                Ok(Msg::Progress { id, step, frac }) => {
                    if let Some(r) = self.running.as_mut().filter(|r| r.id == id) {
                        r.step = Some(step);
                        r.frac = frac;
                    }
                }
                Ok(Msg::Done {
                    id,
                    result,
                    snapshot,
                }) => {
                    if self.running.as_ref().is_none_or(|r| r.id != id) {
                        continue;
                    }
                    let running = self.running.take().expect("running");
                    if let Some(s) = snapshot {
                        self.snap = Some(*s);
                    }
                    let lang = self.lang;
                    match result {
                        Ok(Outcome::Scanned) => {}
                        Ok(out) => self.status = Some((Tone::Ok, outcome_text(lang, &out))),
                        Err(e) => {
                            self.status = Some((Tone::Error, error_text(lang, &e)));
                            // Un renommage refusé : on garde le champ ouvert.
                            if let Some(r) = running.restore {
                                self.renaming = Some(r);
                            }
                        }
                    }
                    if self.close_after {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    } else if let Some(job) = self.queued.take() {
                        self.request(job, true);
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    if self.running.take().is_some() {
                        self.set_error(&SaveError::Io("thread de fond arrêté".into()));
                    }
                    break;
                }
            }
        }
    }

    // ───────────────────────────── widgets ─────────────────────────────

    fn caption(&self, ui: &mut egui::Ui, text: &str) {
        ui.label(theme::bold(text.to_uppercase(), 12.5).color(MUTED));
    }

    /// Le choix de langue : une pastille par langue, bien visible.
    fn language_picker(&mut self, ui: &mut egui::Ui) {
        let mut chosen: Option<String> = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
            if theme::chip(
                ui,
                tr(self.lang, Key::LangAuto),
                self.config.language == "auto",
            )
            .clicked()
            {
                chosen = Some("auto".into());
            }
            for l in ALL_LANGS {
                if theme::chip(ui, l.native_name(), self.config.language == l.code()).clicked() {
                    chosen = Some(l.code().into());
                }
            }
        });
        ui.label(
            RichText::new(fmt(
                self.lang,
                Key::LangHint,
                &[Lang::detect_system().native_name()],
            ))
            .size(13.0)
            .color(MUTED),
        );
        if let Some(code) = chosen {
            self.set_language(&code);
        }
    }

    /// Le champ du dossier des saves + « Parcourir ». Retourne vrai si un
    /// dossier vient d'être choisi dans la boîte de dialogue.
    fn path_field(&mut self, ui: &mut egui::Ui) -> bool {
        let mut picked = false;
        self.caption(ui, tr(self.lang, Key::LblSavePath));
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 130.0).max(120.0);
            ui.add(
                egui::TextEdit::singleline(&mut self.form_live)
                    .desired_width(width)
                    .margin(egui::Margin::symmetric(10, 8)),
            );
            if theme::outline_button(ui, tr(self.lang, Key::Browse), true).clicked() {
                let mut dialog = rfd::FileDialog::new();
                if Path::new(&self.form_live).is_dir() {
                    dialog = dialog.set_directory(&self.form_live);
                }
                if let Some(p) = dialog.pick_folder() {
                    self.form_live = p.to_string_lossy().into_owned();
                    picked = true;
                }
            }
        });
        ui.label(
            RichText::new(tr(self.lang, Key::HintSavePath))
                .size(13.0)
                .color(MUTED),
        );

        let detected = config::known_locations();
        if !detected.is_empty() {
            self.caption(ui, tr(self.lang, Key::Detected));
            ui.horizontal_wrapped(|ui| {
                for k in &detected {
                    let text = format!("{} — {}", k.launcher, k.path.display());
                    if theme::outline_button(ui, &text, true).clicked() {
                        self.form_live = k.path.to_string_lossy().into_owned();
                    }
                }
            });
        }
        picked
    }

    fn banner(&self, ui: &mut egui::Ui, color: Color32, text: &str) {
        egui::Frame::new()
            .fill(color.gamma_multiply(0.12))
            .stroke(egui::Stroke::new(1.0_f32, color.gamma_multiply(0.6)))
            .corner_radius(egui::CornerRadius::same(12))
            .inner_margin(egui::Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(text).size(15.0).color(color));
            });
    }

    fn status_banner(&self, ui: &mut egui::Ui) {
        let Some((tone, text)) = &self.status else {
            return;
        };
        let color = match tone {
            Tone::Ok => TEAL,
            Tone::Warn => YELLOW,
            Tone::Error => RED,
        };
        self.banner(ui, color, text);
    }

    /// Le texte discret de l'action en cours : « Chargement de « Jason » ·
    /// Extraction de la nouvelle save… 45 % ».
    fn progress_text(&self) -> Option<String> {
        let r = self.running.as_ref().filter(|r| r.visible())?;
        let step = match r.step {
            Some(Step::Scan) => Key::StepScan,
            Some(Step::Check) => Key::StepCheck,
            Some(Step::Lock) => Key::StepLock,
            Some(Step::Extract) => Key::StepExtract,
            Some(Step::Identify) => Key::StepIdentify,
            Some(Step::Archive) => Key::StepArchive,
            Some(Step::Copy) => Key::StepCopy,
            Some(Step::Swap) => Key::StepSwap,
            Some(Step::Rename) => Key::StepRename,
            Some(Step::Finish) => Key::StepFinish,
            None => Key::Working,
        };
        Some(format!(
            "{}  ·  {}  {:.0}%",
            r.label,
            tr(self.lang, step),
            (r.overall() * 100.0).min(100.0)
        ))
    }

    // ───────────────────────────── écrans ──────────────────────────────

    fn settings_page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let welcome = !self.config.is_complete();
        ui.add_space(2.0);
        if welcome {
            ui.label(theme::display(tr(self.lang, Key::WelcomeTitle), 34.0).color(Color32::WHITE));
            ui.label(
                RichText::new(tr(self.lang, Key::WelcomeIntro))
                    .size(16.0)
                    .color(MUTED),
            );
        } else {
            ui.label(theme::display(tr(self.lang, Key::SettingsTitle), 32.0).color(Color32::WHITE));
        }
        self.status_banner(ui);

        // 1. Langue — en premier, grande et claire.
        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(theme::display(tr(self.lang, Key::SecLanguage), 22.0).color(Color32::WHITE));
            ui.add_space(2.0);
            self.language_picker(ui);
        });

        // 2. Dossier des saves du jeu.
        let mut apply = false;
        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(theme::display(tr(self.lang, Key::SecGame), 22.0).color(Color32::WHITE));
            ui.add_space(2.0);
            let picked = self.path_field(ui);
            let changed = self.form_live.trim() != self.config.live_dir.trim();
            let can_apply = !self.form_live.trim().is_empty() && (welcome || changed);
            ui.add_space(4.0);
            let label = if welcome {
                tr(self.lang, Key::BtnStart)
            } else {
                tr(self.lang, Key::BtnSave)
            };
            if theme::primary_button_look(
                ui,
                label,
                theme::Look::of(can_apply, self.busy()),
            )
            .clicked()
                || (picked && !welcome)
            {
                apply = true;
            }

            // Les dossiers créés automatiquement (rien à régler).
            if let Some(l) = self.layout().filter(|_| !welcome) {
                ui.add_space(8.0);
                ui.separator();
                self.caption(ui, tr(self.lang, Key::LblManager));
                for (name, desc, path) in [
                    ("Saves", Key::FolderSavesDesc, &l.saves),
                    ("Current", Key::FolderCurrentDesc, &l.current),
                ] {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(theme::bold(name, 16.0).color(YELLOW));
                            ui.label(RichText::new(tr(self.lang, desc)).size(13.0).color(MUTED));
                            ui.label(
                                RichText::new(path.display().to_string())
                                    .monospace()
                                    .size(12.0)
                                    .color(TEAL),
                            );
                        });
                        ui.with_layout(UiLayout::right_to_left(Align::Center), |ui| {
                            if theme::outline_button(ui, tr(self.lang, Key::BtnOpen), true)
                                .clicked()
                            {
                                open_folder(path);
                            }
                        });
                    });
                }
            }
        });
        if apply {
            if let Some(r) = &self.running {
                // Changer de dossier en pleine opération la ferait travailler
                // sur deux dossiers à la fois : on attend.
                self.status = Some((Tone::Warn, fmt(self.lang, Key::BusyWith, &[&r.label])));
            } else {
                match self.apply_path() {
                    Ok(()) => {
                        self.status = if welcome {
                            None
                        } else {
                            Some((Tone::Ok, tr(self.lang, Key::SettingsSaved).into()))
                        };
                        if welcome {
                            self.page = Page::Saves;
                        }
                    }
                    Err(e) => self.set_error(&e),
                }
            }
        }

        // 3. Affichage : échelle de l'interface.
        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(theme::display(tr(self.lang, Key::SecDisplay), 22.0).color(Color32::WHITE));
            ui.add_space(2.0);
            let mut chosen: Option<f32> = None;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                let auto = self.config.ui_scale <= 0.0;
                if theme::chip(ui, tr(self.lang, Key::LangAuto), auto).clicked() {
                    chosen = Some(0.0);
                }
                for step in SCALE_STEPS {
                    let selected = !auto && (self.config.ui_scale - step).abs() < 0.01;
                    if theme::chip(ui, &format!("{:.0}%", step * 100.0), selected).clicked() {
                        chosen = Some(step);
                    }
                }
            });
            ui.label(
                RichText::new(tr(self.lang, Key::ScaleHint))
                    .size(13.0)
                    .color(MUTED),
            );
            if let Some(s) = chosen {
                self.set_scale(ctx, s);
            }
        });
    }

    /// La carte « save active » : quelle save le jeu lit en ce moment.
    fn active_card(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        let (files, bytes) = self
            .snap
            .as_ref()
            .map(|s| (s.live.files, s.live.bytes))
            .unwrap_or((0, 0));
        // (couleur du point, titre, pastille, description)
        type Badge = Option<(String, Color32)>;
        let (dot, title, badge, desc): (Color32, Option<String>, Badge, String) =
            match self.live_status() {
                None => (MUTED, None, None, "…".into()),
                Some(LiveStatus::Missing) => (RED, None, None, tr(lang, Key::ActiveMissing).into()),
                Some(LiveStatus::Empty) => (YELLOW, None, None, tr(lang, Key::ActiveEmpty).into()),
                Some(LiveStatus::TooBig) => (RED, None, None, tr(lang, Key::LiveTooBig).into()),
                Some(LiveStatus::Unreadable(_)) => {
                    (YELLOW, None, None, tr(lang, Key::LiveUnreadable).into())
                }
                Some(LiveStatus::Saved(n)) => (
                    TEAL,
                    Some(n.clone()),
                    None,
                    tr(lang, Key::LiveSavedInfo).into(),
                ),
                Some(LiveStatus::OldVersion(n)) => (
                    TEAL,
                    Some(n.clone()),
                    Some((tr(lang, Key::OriginCurrent).into(), ORANGE)),
                    fmt(lang, Key::LiveOldInfo, &[n]),
                ),
                Some(LiveStatus::Modified(n)) => (
                    YELLOW,
                    Some(n.clone()),
                    Some((tr(lang, Key::BadgeModified).into(), YELLOW)),
                    fmt(lang, Key::LiveModifiedInfo, &[n]),
                ),
                Some(LiveStatus::Unknown { suggested }) => (
                    ORANGE,
                    Some(tr(lang, Key::UnknownTitle).into()),
                    Some((tr(lang, Key::BadgeUnknown).into(), PINK)),
                    fmt(lang, Key::LiveUnknownInfo, &[suggested]),
                ),
            };

        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                ui.painter().circle_filled(rect.center(), 6.0, dot);
                ui.label(
                    theme::display(tr(lang, Key::ActiveSave).to_uppercase(), 16.0).color(MUTED),
                );
            });
            if title.is_some() || badge.is_some() {
                ui.horizontal_wrapped(|ui| {
                    if let Some(t) = &title {
                        ui.label(theme::display(t, 30.0).color(Color32::WHITE));
                    }
                    if let Some((text, color)) = &badge {
                        theme::badge(ui, text, *color);
                    }
                });
            }
            ui.label(RichText::new(desc).size(14.5).color(TEXT));
            ui.horizontal_wrapped(|ui| {
                if files > 0 {
                    ui.label(
                        RichText::new(fmt(
                            lang,
                            Key::FilesInfo,
                            &[&files.to_string(), &format_size(bytes)],
                        ))
                        .size(13.0)
                        .color(MUTED),
                    );
                }
                let exists = !matches!(self.live_status(), Some(LiveStatus::Missing));
                if theme::outline_button(ui, tr(lang, Key::BtnOpen), exists).clicked() {
                    open_folder(Path::new(&self.config.live_dir));
                }
            });
            // Le chemin a sa propre ligne : il peut être long et passer à la ligne.
            ui.add(
                egui::Label::new(
                    RichText::new(&self.config.live_dir)
                        .monospace()
                        .size(12.0)
                        .color(MUTED),
                )
                .wrap(),
            );
        });
    }

    /// Une ligne de la liste. `active` : (cette save est la save active,
    /// elle a été modifiée depuis).
    fn zip_row(
        &mut self,
        ui: &mut egui::Ui,
        z: &ZipInfo,
        active: Option<bool>,
    ) -> Option<RowAction> {
        let lang = self.lang;
        let dim = self.busy();
        let mut action: Option<RowAction> = None;
        let stem = z.name.trim_end_matches(".zip").to_string();
        let exact = active == Some(false);
        let editing_here = self.renaming.as_ref().is_some_and(|r| r.path == z.path);
        let mut renaming = self.renaming.take();
        // La save active se détache : liseré turquoise.
        let frame = if active.is_some() {
            theme::card_frame().stroke(egui::Stroke::new(1.5_f32, TEAL.gamma_multiply(0.75)))
        } else {
            theme::card_frame()
        };
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            if editing_here && let Some(r) = renaming.as_mut() {
                ui.horizontal_wrapped(|ui| {
                    let width = (ui.available_width() - 330.0).max(140.0);
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut r.text)
                            .desired_width(width)
                            .margin(egui::Margin::symmetric(10, 8)),
                    );
                    if r.focus {
                        resp.request_focus();
                        r.focus = false;
                    }
                    ui.label(RichText::new(".zip").color(MUTED));
                    let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
                    let ok = theme::primary_button_look(
                        ui,
                        &tr(lang, Key::BtnApply).to_uppercase(),
                        theme::Look::of(true, dim),
                    )
                    .clicked()
                        || enter;
                    let cancel =
                        theme::outline_button(ui, tr(lang, Key::BtnCancel), true).clicked()
                            || escape;
                    if ok {
                        action = Some(RowAction::CommitRename(r.clone()));
                    } else if cancel {
                        action = Some(RowAction::CancelRename);
                    }
                });
                return;
            }

            let narrow = ui.available_width() < 600.0;
            let readable = z.readable();
            let title = |ui: &mut egui::Ui| {
                ui.add(
                    egui::Label::new(theme::bold(&stem, 18.0).color(Color32::WHITE)).truncate(),
                );
                ui.label(RichText::new(zip_meta(z)).size(13.0).color(MUTED));
            };
            let mut actions = |ui: &mut egui::Ui, rtl: bool| {
                // En ligne de droite à gauche, l'ordre d'ajout est inversé.
                let mut items: Vec<u8> = vec![0, 1, 2, 3];
                if rtl {
                    items.reverse();
                }
                for item in items {
                    match item {
                        0 => {
                            let mut badges: Vec<(&str, Color32)> = Vec::new();
                            if z.origin == Origin::Current {
                                badges.push((tr(lang, Key::OriginCurrent), ORANGE));
                            }
                            if active.is_some() {
                                badges.push((tr(lang, Key::BadgeActive), TEAL));
                            }
                            if active == Some(true) {
                                badges.push((tr(lang, Key::BadgeModified), YELLOW));
                            }
                            if !readable {
                                badges.push((tr(lang, Key::InvalidZip), RED));
                            }
                            if rtl {
                                badges.reverse();
                            }
                            for (text, color) in badges {
                                theme::badge(ui, text, color);
                            }
                        }
                        1 => {
                            if z.origin == Origin::Saves
                                && theme::outline_button_look(
                                    ui,
                                    tr(lang, Key::BtnRename),
                                    theme::Look::of(true, dim),
                                )
                                .clicked()
                            {
                                action = Some(RowAction::StartRename(z.clone()));
                            }
                        }
                        2 => {}
                        _ => {
                            // La save déjà active et intacte n'a rien à charger.
                            if !exact
                                && theme::primary_button_look(
                                    ui,
                                    tr(lang, Key::BtnLoad),
                                    theme::Look::of(readable, dim),
                                )
                                .clicked()
                            {
                                action = Some(RowAction::Load(z.clone()));
                            }
                        }
                    }
                }
            };
            if narrow {
                title(ui);
                ui.horizontal_wrapped(|ui| actions(ui, false));
            } else {
                ui.horizontal(|ui| {
                    let left = (ui.available_width() - 330.0).max(140.0);
                    ui.allocate_ui_with_layout(
                        egui::vec2(left, 46.0),
                        UiLayout::top_down(Align::LEFT),
                        title,
                    );
                    ui.with_layout(UiLayout::right_to_left(Align::Center), |ui| {
                        actions(ui, true)
                    });
                });
            }
        });
        self.renaming = renaming;
        action
    }

    fn saves_page(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        let dim = self.busy();
        self.active_card(ui);

        // Une opération interrompue avant : on le dit, sans rien toucher.
        let leftover = self
            .snap
            .as_ref()
            .and_then(|s| s.leftovers.first().cloned());
        if let Some(p) = leftover {
            self.banner(
                ui,
                YELLOW,
                &fmt(lang, Key::LeftoverWarn, &[&p.display().to_string()]),
            );
        }

        // Actions.
        let status = self.live_status().cloned();
        let can_archive = matches!(
            status,
            Some(LiveStatus::Modified(_) | LiveStatus::Unknown { .. } | LiveStatus::OldVersion(_))
        );
        ui.horizontal_wrapped(|ui| {
            if theme::primary_button_look(
                ui,
                &tr(lang, Key::BtnBackupNow).to_uppercase(),
                theme::Look::of(can_archive, dim),
            )
            .clicked()
            {
                self.request(Job::Archive, true);
            }
            if theme::outline_button_look(ui, tr(lang, Key::BtnImport), theme::Look::of(true, dim))
                .clicked()
                && !self.refuse_if_busy()
                && let Some(p) = rfd::FileDialog::new()
                    .add_filter("zip", &["zip"])
                    .pick_file()
            {
                self.request(Job::Import { src: p }, true);
            }
            if theme::outline_button_look(
                ui,
                tr(lang, Key::BtnRefresh),
                theme::Look::of(true, dim),
            )
            .clicked()
            {
                self.request(Job::Scan, true);
            }
        });

        self.status_banner(ui);

        // Mes saves.
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(
                theme::display(tr(lang, Key::SectionList).to_uppercase(), 22.0)
                    .color(Color32::WHITE),
            );
            if let Some(layout) = self.layout() {
                if theme::outline_button(ui, "Saves", true).clicked() {
                    open_folder(&layout.saves);
                }
                if theme::outline_button(ui, "Current", true).clicked() {
                    open_folder(&layout.current);
                }
            }
        });

        let Some(snap) = self.snap.clone() else {
            return;
        };
        if snap.saves.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new(tr(lang, Key::ListEmpty)).color(MUTED));
        }
        let mut action: Option<RowAction> = None;
        for z in &snap.saves {
            let active = match &snap.live.status {
                LiveStatus::Saved(n) if *n == z.slot => Some(false),
                LiveStatus::Modified(n) if *n == z.slot => Some(true),
                _ => None,
            };
            if let Some(a) = self.zip_row(ui, z, active) {
                action = Some(a);
            }
        }

        // Anciennes versions : repliées, jamais supprimées.
        if !snap.history.is_empty() {
            ui.add_space(4.0);
            egui::CollapsingHeader::new(
                theme::display(
                    format!(
                        "{} ({})",
                        tr(lang, Key::SectionHistory).to_uppercase(),
                        snap.history.len()
                    ),
                    20.0,
                )
                .color(Color32::WHITE),
            )
            .default_open(false)
            .show(ui, |ui| {
                ui.label(
                    RichText::new(tr(lang, Key::HistoryHint))
                        .size(13.0)
                        .color(MUTED),
                );
                for z in &snap.history {
                    let active = match &snap.live.status {
                        LiveStatus::OldVersion(n) if *n == z.slot => Some(false),
                        _ => None,
                    };
                    if let Some(a) = self.zip_row(ui, z, active) {
                        action = Some(a);
                    }
                }
            });
        }

        match action {
            Some(RowAction::Load(z)) => {
                if !self.refuse_if_busy() {
                    self.pending_load = Some(z);
                }
            }
            Some(RowAction::StartRename(z)) => {
                if !self.refuse_if_busy() {
                    let stem = z.name.trim_end_matches(".zip").to_string();
                    self.renaming = Some(Renaming {
                        path: z.path,
                        text: stem,
                        focus: true,
                    });
                    self.status = None;
                }
            }
            Some(RowAction::CommitRename(r)) => {
                let old = r
                    .path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                // Le champ reste ouvert si l'action est refusée ou échoue.
                let job = Job::Rename {
                    path: r.path.clone(),
                    text: r.text.clone(),
                    old,
                };
                if self.request(job, true) {
                    self.renaming = None;
                } else {
                    self.renaming = Some(Renaming { focus: false, ..r });
                }
            }
            Some(RowAction::CancelRename) => self.renaming = None,
            None => {}
        }
    }

    /// Si une action est en cours, le dit au joueur et retourne vrai.
    fn refuse_if_busy(&mut self) -> bool {
        match &self.running {
            // Une analyse automatique de quelques instants ne compte pas :
            // l'action demandée attend simplement qu'elle soit finie.
            Some(r) if !r.silent => {
                self.status = Some((Tone::Warn, fmt(self.lang, Key::BusyWith, &[&r.label])));
                true
            }
            _ => false,
        }
    }

    /// Ce qui arrivera à la save active si on charge `z`.
    fn confirm_detail(&self, z: &ZipInfo) -> Option<String> {
        let lang = self.lang;
        match self.live_status()? {
            LiveStatus::Saved(_) => Some(tr(lang, Key::ConfirmSaved).into()),
            LiveStatus::OldVersion(_) => Some(tr(lang, Key::ConfirmOld).into()),
            LiveStatus::Modified(n) if *n == z.slot && z.origin == Origin::Saves => {
                Some(tr(lang, Key::ConfirmRevert).into())
            }
            LiveStatus::Modified(n) => Some(fmt(lang, Key::ConfirmModified, &[n])),
            LiveStatus::Unknown { suggested } => Some(fmt(lang, Key::ConfirmUnknown, &[suggested])),
            _ => None,
        }
    }

    fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(z) = self.pending_load.clone() else {
            return;
        };
        let detail = self.confirm_detail(&z);
        let slot = z.slot.clone();
        let mut close = false;
        let mut go = false;
        let modal = egui::Modal::new(egui::Id::new("confirm-load"))
            .frame(
                egui::Frame::new()
                    .fill(theme::PANEL)
                    .stroke(egui::Stroke::new(1.0_f32, BORDER))
                    .corner_radius(egui::CornerRadius::same(16))
                    .inner_margin(egui::Margin::same(22)),
            )
            .show(ctx, |ui| {
                ui.set_max_width(460.0);
                ui.label(
                    theme::display(tr(self.lang, Key::ConfirmTitle), 28.0).color(Color32::WHITE),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(fmt(self.lang, Key::ConfirmBody, &[&slot]))
                        .size(15.5)
                        .color(TEXT),
                );
                if let Some(d) = &detail {
                    ui.add_space(4.0);
                    ui.label(RichText::new(d).size(15.0).color(YELLOW));
                }
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    if theme::primary_button(ui, tr(self.lang, Key::BtnLoad), true).clicked() {
                        go = true;
                    }
                    if theme::outline_button(ui, tr(self.lang, Key::BtnCancel), true).clicked() {
                        close = true;
                    }
                });
            });
        if modal.should_close() {
            close = true;
        }
        if go {
            self.pending_load = None;
            // Si une action a démarré entre-temps, request() le dit.
            self.request(Job::Load { zip: z.path, slot }, true);
        } else if close {
            self.pending_load = None;
        }
    }
}

fn format_size(bytes: u64) -> String {
    if bytes < 1_048_576 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    }
}

fn zip_meta(z: &ZipInfo) -> String {
    let size = format_size(z.size);
    match z.modified {
        Some(t) => {
            let dt: chrono::DateTime<chrono::Local> = t.into();
            format!("{}  ·  {}", dt.format("%Y-%m-%d %H:%M"), size)
        }
        None => size,
    }
}

fn outcome_text(lang: Lang, out: &Outcome) -> String {
    match out {
        Outcome::Scanned => String::new(),
        Outcome::Loaded(o) => {
            let n = o.loaded.as_str();
            match &o.archived {
                Archived::Nothing => fmt(lang, Key::OkLoaded, &[n]),
                Archived::AlreadyStored(a) => fmt(lang, Key::OkLoadedStored, &[n, a]),
                Archived::Updated(a) => fmt(lang, Key::OkLoadedUpdated, &[n, a]),
                Archived::New(a) => fmt(lang, Key::OkLoadedNew, &[n, a]),
                Archived::ProgressKept(a) => fmt(lang, Key::OkLoadedKept, &[n, a]),
                Archived::AlreadyActive => fmt(lang, Key::OkAlreadyActive, &[n]),
            }
        }
        Outcome::Archived(a) => match a {
            ArchiveOutcome::AlreadySaved(n) => fmt(lang, Key::OkAlreadySaved, &[n]),
            ArchiveOutcome::Archived {
                name,
                replaced: true,
            } => fmt(lang, Key::OkArchivedReplaced, &[name]),
            ArchiveOutcome::Archived { name, .. } => fmt(lang, Key::OkBackup, &[name]),
            ArchiveOutcome::New(n) => fmt(lang, Key::OkArchivedNew, &[n]),
        },
        Outcome::Imported(n) => fmt(lang, Key::OkImport, &[n.trim_end_matches(".zip")]),
        Outcome::Renamed(n) => fmt(lang, Key::OkRenamed, &[n.trim_end_matches(".zip")]),
    }
}

fn error_text(lang: Lang, e: &SaveError) -> String {
    match e {
        SaveError::NeedPath => tr(lang, Key::ErrNeedPath).into(),
        SaveError::NoParent(p) => fmt(lang, Key::ErrNoParent, &[p]),
        SaveError::LiveMissing(p) => fmt(lang, Key::ErrLiveMissing, &[p]),
        SaveError::LiveEmpty => tr(lang, Key::ErrLiveEmpty).into(),
        SaveError::TooBig => tr(lang, Key::ErrTooBig).into(),
        SaveError::ZipInvalid(d) => fmt(lang, Key::ErrZipInvalid, &[d]),
        SaveError::NotInLibrary => tr(lang, Key::ErrNotInLibrary).into(),
        SaveError::RenameInvalid => tr(lang, Key::ErrRenameInvalid).into(),
        SaveError::RenameExists(n) => fmt(lang, Key::ErrRenameExists, &[n]),
        SaveError::GameRunning(n) => fmt(lang, Key::ErrGameRunning, &[&n.to_string()]),
        SaveError::Busy => tr(lang, Key::ErrBusyInstance).into(),
        SaveError::Backup(d) => fmt(lang, Key::ErrBackup, &[d]),
        SaveError::Extract(d) => fmt(lang, Key::ErrExtract, &[d]),
        SaveError::Swap(d) => fmt(lang, Key::ErrSwap, &[d]),
        SaveError::SwapCritical(p) => fmt(lang, Key::ErrSwapCritical, &[p]),
        SaveError::Io(d) => fmt(lang, Key::ErrIo, &[d]),
    }
}

fn open_folder(path: &Path) {
    #[cfg(windows)]
    let program = "explorer";
    #[cfg(not(windows))]
    let program = "xdg-open";
    let _ = std::process::Command::new(program).arg(path).spawn();
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker(ctx);
        self.zoom_shortcuts(ctx);

        // Fermer la fenêtre en pleine opération la couperait en deux :
        // on attend la fin, puis on ferme.
        if ctx.input(|i| i.viewport().close_requested()) && self.running.is_some() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.close_after = true;
            self.status = Some((Tone::Warn, tr(self.lang, Key::ClosePending).into()));
        }

        // Une fenêtre plus grande que l'écran (écran petit, zoom élevé)
        // est ramenée à 90 % de celui-ci, une seule fois. On attend que
        // le système ait donné la taille de l'écran et de la fenêtre.
        self.frames = self.frames.saturating_add(1);
        if !self.window_fitted && self.frames >= 4 {
            let info = ctx.input(|i| (i.viewport().monitor_size, i.viewport().inner_rect));
            if let (Some(monitor), Some(inner)) = info {
                self.window_fitted = true;
                let size = inner.size();
                let target = egui::vec2(size.x.min(monitor.x * 0.9), size.y.min(monitor.y * 0.85));
                if (target - size).length() > 1.0 {
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(target));
                }
            }
        }

        // Relit le disque quand la fenêtre reprend le focus : les zips
        // déposés (ou la partie jouée) pendant que l'outil était en
        // arrière-plan apparaissent.
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        if focused && !self.was_focused && self.config.is_complete() {
            self.request(Job::Scan, false);
        }
        self.was_focused = focused;

        // La barre de progression suit l'action en cours, en douceur.
        let target = self
            .running
            .as_ref()
            .filter(|r| r.visible())
            .map(|r| r.overall().max(0.03));
        match target {
            Some(t) => {
                self.shown += (t - self.shown) * 0.25;
                ctx.request_repaint_after(Duration::from_millis(16));
            }
            None => self.shown = 0.0,
        }

        // Fenêtre basse (petit écran, zoom élevé) : en-tête compact, pas de
        // pied de page, pour laisser la place au contenu.
        let compact = ctx.screen_rect().height() < 520.0;
        egui::TopBottomPanel::top("header")
            .exact_height(if compact { 56.0 } else { 112.0 })
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                theme::paint_header(ui, tr(self.lang, Key::Subtitle), compact)
            });

        let complete = self.config.is_complete();
        if complete {
            let progress_text = self.progress_text();
            egui::TopBottomPanel::top("tabs")
                .frame(
                    egui::Frame::new()
                        .fill(theme::PANEL)
                        .inner_margin(egui::Margin::symmetric(18, 4))
                        .stroke(egui::Stroke::new(1.0_f32, BORDER)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if theme::tab(ui, tr(self.lang, Key::TabSaves), self.page == Page::Saves)
                            .clicked()
                        {
                            self.page = Page::Saves;
                            self.status = None;
                        }
                        if theme::tab(
                            ui,
                            tr(self.lang, Key::TabSettings),
                            self.page == Page::Settings,
                        )
                        .clicked()
                        {
                            self.form_live = self.config.live_dir.clone();
                            self.page = Page::Settings;
                            self.status = None;
                        }
                        // L'action en cours, discrètement, à droite.
                        if let Some(text) = progress_text {
                            ui.with_layout(UiLayout::right_to_left(Align::Center), |ui| {
                                ui.add(
                                    egui::Label::new(RichText::new(text).size(13.0).color(MUTED))
                                        .truncate(),
                                );
                            });
                        }
                    });
                });
        }

        // La fine barre de chargement : invisible quand rien ne tourne.
        egui::TopBottomPanel::top("progress")
            .exact_height(3.0)
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                if self.running.as_ref().is_some_and(|r| r.visible()) {
                    theme::progress_strip(ui.painter(), rect, self.shown);
                } else {
                    ui.painter().rect_filled(rect, 0.0, theme::BG);
                }
            });

        if !compact {
            egui::TopBottomPanel::bottom("footer")
                .frame(
                    egui::Frame::new()
                        .fill(theme::PANEL)
                        .inner_margin(egui::Margin::symmetric(22, 8))
                        .stroke(egui::Stroke::new(1.0_f32, BORDER)),
                )
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new(tr(self.lang, Key::NeverDeleted))
                            .size(13.0)
                            .color(MUTED),
                    );
                });
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::BG)
                    .inner_margin(egui::Margin::symmetric(22, 14)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 12.0;
                        if !complete || self.page == Page::Settings {
                            self.settings_page(ui, ctx);
                        } else {
                            self.saves_page(ui);
                        }
                        ui.add_space(8.0);
                    });
            });

        self.confirm_dialog(ctx);
        if self.running.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }
}

fn main() -> eframe::Result<()> {
    let _ = i18n::ALL_KEYS; // la table des traductions est vérifiée par ses tests
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([900.0, 780.0])
            .with_min_inner_size([420.0, 400.0])
            .with_title("SaveManager — GTA VI")
            .with_icon(theme::window_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "SaveManager",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
