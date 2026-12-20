// SaveManager — thème visuel « Vice City » : nuit violette, coucher de
// soleil rose / orange, néons, typographie condensée.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Mesh,
    Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2,
};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(11, 7, 20);
pub const PANEL: Color32 = Color32::from_rgb(21, 14, 38);
pub const CARD: Color32 = Color32::from_rgb(29, 19, 53);
pub const CARD_HOVER: Color32 = Color32::from_rgb(41, 27, 74);
pub const BORDER: Color32 = Color32::from_rgb(67, 41, 118);
pub const TEXT: Color32 = Color32::from_rgb(246, 240, 255);
pub const MUTED: Color32 = Color32::from_rgb(171, 156, 206);
pub const PINK: Color32 = Color32::from_rgb(255, 61, 139);
pub const ORANGE: Color32 = Color32::from_rgb(255, 138, 43);
pub const YELLOW: Color32 = Color32::from_rgb(255, 210, 63);
pub const TEAL: Color32 = Color32::from_rgb(45, 226, 230);
pub const RED: Color32 = Color32::from_rgb(255, 77, 94);

pub fn display_family() -> FontFamily {
    FontFamily::Name("Display".into())
}

pub fn bold_family() -> FontFamily {
    FontFamily::Name("Bold".into())
}

pub fn display(text: impl Into<String>, size: f32) -> egui::RichText {
    egui::RichText::new(text).font(FontId::new(size, display_family()))
}

pub fn bold(text: impl Into<String>, size: f32) -> egui::RichText {
    egui::RichText::new(text).font(FontId::new(size, bold_family()))
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let load = |bytes: &'static [u8]| Arc::new(FontData::from_static(bytes));
    fonts.font_data.insert(
        "anton".into(),
        load(include_bytes!("../assets/Anton-Regular.ttf")),
    );
    fonts.font_data.insert(
        "barlow".into(),
        load(include_bytes!("../assets/Barlow-Medium.ttf")),
    );
    fonts.font_data.insert(
        "barlow-semi".into(),
        load(include_bytes!("../assets/Barlow-SemiBold.ttf")),
    );

    // Fira Sans et Oswald ne servent que pour le cyrillique, que Barlow
    // et Anton n'ont pas.
    fonts.font_data.insert(
        "fira".into(),
        load(include_bytes!("../assets/FiraSans-Medium.ttf")),
    );
    fonts.font_data.insert(
        "fira-semi".into(),
        load(include_bytes!("../assets/FiraSans-SemiBold.ttf")),
    );
    fonts.font_data.insert(
        "oswald".into(),
        load(include_bytes!("../assets/Oswald.ttf")),
    );

    // Barlow devient la police de texte ; les polices par défaut restent
    // en dernier secours (symboles).
    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    proportional.insert(0, "fira".into());
    proportional.insert(0, "barlow".into());
    let defaults: Vec<String> = proportional
        .iter()
        .filter(|n| !["barlow", "fira"].contains(&n.as_str()))
        .cloned()
        .collect();

    let mut bold_list = vec!["barlow-semi".to_string(), "fira-semi".to_string()];
    bold_list.extend(defaults.iter().cloned());
    fonts.families.insert(bold_family(), bold_list);

    let mut display_list = vec!["anton".to_string(), "oswald".to_string()];
    display_list.extend(defaults);
    fonts.families.insert(display_family(), display_list);

    ctx.set_fonts(fonts);
}

pub fn apply_style(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.extreme_bg_color = Color32::from_rgb(15, 10, 29);
    v.faint_bg_color = CARD;
    v.window_corner_radius = CornerRadius::same(16);
    v.window_stroke = Stroke::new(1.0_f32, BORDER);
    v.window_shadow = egui::Shadow {
        offset: [0, 10],
        blur: 36,
        spread: 0,
        color: Color32::from_black_alpha(160),
    };
    v.selection.bg_fill = Color32::from_rgba_unmultiplied(255, 61, 139, 90);
    v.selection.stroke = Stroke::new(1.0_f32, PINK);
    v.hyperlink_color = TEAL;

    let radius = CornerRadius::same(10);
    v.widgets.noninteractive.bg_fill = CARD;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.noninteractive.corner_radius = radius;
    v.widgets.inactive.bg_fill = CARD;
    v.widgets.inactive.weak_bg_fill = CARD;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.inactive.corner_radius = radius;
    v.widgets.hovered.bg_fill = CARD_HOVER;
    v.widgets.hovered.weak_bg_fill = CARD_HOVER;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, PINK);
    v.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, Color32::WHITE);
    v.widgets.hovered.corner_radius = radius;
    v.widgets.active.bg_fill = CARD_HOVER;
    v.widgets.active.weak_bg_fill = CARD_HOVER;
    v.widgets.active.bg_stroke = Stroke::new(1.5_f32, ORANGE);
    v.widgets.active.fg_stroke = Stroke::new(1.5_f32, Color32::WHITE);
    v.widgets.active.corner_radius = radius;
    v.widgets.open.bg_fill = CARD_HOVER;
    v.widgets.open.weak_bg_fill = CARD_HOVER;
    v.widgets.open.corner_radius = radius;
    ctx.set_visuals(v);

    ctx.style_mut(|s| {
        s.spacing.item_spacing = vec2(10.0, 10.0);
        s.spacing.button_padding = vec2(14.0, 8.0);
        s.spacing.interact_size.y = 34.0;
        s.text_styles.insert(
            egui::TextStyle::Body,
            FontId::new(16.0, FontFamily::Proportional),
        );
        s.text_styles.insert(
            egui::TextStyle::Button,
            FontId::new(16.0, FontFamily::Proportional),
        );
        s.text_styles.insert(
            egui::TextStyle::Small,
            FontId::new(13.0, FontFamily::Proportional),
        );
    });
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

/// Dégradé à plusieurs arrêts, t de 0 à 1.
fn ramp(stops: &[(f32, Color32)], t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    for w in stops.windows(2) {
        let (t0, c0) = w[0];
        let (t1, c1) = w[1];
        if t <= t1 {
            return lerp_color(c0, c1, (t - t0) / (t1 - t0).max(f32::EPSILON));
        }
    }
    stops.last().map(|s| s.1).unwrap_or(Color32::BLACK)
}

/// Le ciel de l'en-tête : nuit violette → magenta → orange.
fn sky(t: f32) -> Color32 {
    ramp(
        &[
            (0.0, Color32::from_rgb(24, 8, 58)),
            (0.45, Color32::from_rgb(112, 20, 112)),
            (0.78, Color32::from_rgb(232, 52, 120)),
            (1.0, Color32::from_rgb(255, 140, 60)),
        ],
        t,
    )
}

fn vertical_gradient(painter: &Painter, rect: Rect, f: impl Fn(f32) -> Color32, steps: usize) {
    let mut mesh = Mesh::default();
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let y = rect.top() + rect.height() * t;
        let c = f(t);
        mesh.colored_vertex(pos2(rect.left(), y), c);
        mesh.colored_vertex(pos2(rect.right(), y), c);
    }
    for i in 0..steps as u32 {
        let k = i * 2;
        mesh.add_triangle(k, k + 1, k + 2);
        mesh.add_triangle(k + 1, k + 3, k + 2);
    }
    painter.add(Shape::mesh(mesh));
}

fn horizontal_gradient(painter: &Painter, rect: Rect, c0: Color32, c1: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), c0);
    mesh.colored_vertex(rect.right_top(), c1);
    mesh.colored_vertex(rect.right_bottom(), c1);
    mesh.colored_vertex(rect.left_bottom(), c0);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

/// Le soleil synthwave : disque dégradé jaune → rose, rayé par le bas.
fn sun(painter: &Painter, center: Pos2, r: f32, header: Rect) {
    let top = YELLOW;
    let bottom = Color32::from_rgb(255, 56, 140);
    let color_at = |y: f32| lerp_color(top, bottom, (y - (center.y - r)) / (2.0 * r));
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, color_at(center.y));
    let n = 72;
    for i in 0..=n {
        let a = std::f32::consts::TAU * i as f32 / n as f32;
        let p = pos2(center.x + r * a.cos(), center.y + r * a.sin());
        mesh.colored_vertex(p, color_at(p.y));
    }
    for i in 1..=n as u32 {
        mesh.add_triangle(0, i, i + 1);
    }
    painter.add(Shape::mesh(mesh));

    // Les bandes : fines en haut, épaisses en bas, de la couleur du ciel.
    let span = header.height();
    let sky_at = |y: f32| sky((y - header.top()) / span);
    for k in 0..6 {
        let y = center.y + r * (0.05 + 0.17 * k as f32);
        let h = 1.5 + 1.7 * k as f32;
        if y + h > center.y + r {
            break;
        }
        let rect = Rect::from_min_max(pos2(center.x - r - 1.0, y), pos2(center.x + r + 1.0, y + h));
        // Dégradé vertical du ciel sur la hauteur de la bande.
        let mut m = Mesh::default();
        m.colored_vertex(rect.left_top(), sky_at(rect.top()));
        m.colored_vertex(rect.right_top(), sky_at(rect.top()));
        m.colored_vertex(rect.right_bottom(), sky_at(rect.bottom()));
        m.colored_vertex(rect.left_bottom(), sky_at(rect.bottom()));
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        painter.add(Shape::mesh(m));
    }
}

/// L'en-tête : ciel, soleil, titre.
pub fn paint_header(ui: &mut Ui, subtitle: &str, compact: bool) {
    let rect = ui.max_rect();
    let painter = ui.painter_at(rect);
    vertical_gradient(&painter, rect, sky, 48);

    // Étroit : on garde le titre, le soleil disparaît.
    let wide = rect.width() >= 640.0 && !compact;
    if wide {
        let sun_center = pos2(rect.right() - 130.0, rect.bottom() - 34.0);
        sun(&painter, sun_center, 58.0, rect);
    }

    // Les grandes lignes d'horizon, fines, pour le côté néon.
    let horizon = rect.bottom() - 2.0;
    for i in 0..3 {
        let y = horizon - 5.0 * i as f32 * i as f32 - 1.0;
        painter.line_segment(
            [pos2(rect.left(), y), pos2(rect.right(), y)],
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 26)),
        );
    }

    // Titre : ombre portée rose puis texte blanc.
    let title_size = if compact {
        26.0
    } else if rect.width() >= 520.0 {
        46.0
    } else {
        34.0
    };
    let title_font = FontId::new(title_size, display_family());
    let origin = pos2(
        rect.left() + 28.0,
        rect.top() + if compact { 6.0 } else { 14.0 },
    );
    painter.text(
        origin + vec2(3.0, 3.0),
        Align2::LEFT_TOP,
        "SAVE MANAGER",
        title_font.clone(),
        Color32::from_rgba_unmultiplied(20, 4, 48, 200),
    );
    let title_rect = painter.text(
        origin,
        Align2::LEFT_TOP,
        "SAVE MANAGER",
        title_font,
        Color32::WHITE,
    );

    // Pastille « VI » à côté du titre.
    let badge = Rect::from_min_size(
        pos2(
            title_rect.right() + 12.0,
            title_rect.top() + if compact { 5.0 } else { 8.0 },
        ),
        vec2(
            if compact { 40.0 } else { 46.0 },
            if compact { 26.0 } else { 30.0 },
        ),
    );
    painter.rect_filled(badge, CornerRadius::same(8), Color32::from_rgb(20, 6, 44));
    painter.rect_stroke(
        badge,
        CornerRadius::same(8),
        Stroke::new(1.5_f32, YELLOW),
        StrokeKind::Inside,
    );
    painter.text(
        badge.center(),
        Align2::CENTER_CENTER,
        "VI",
        FontId::new(22.0, display_family()),
        YELLOW,
    );

    if !compact {
        painter.text(
            pos2(origin.x + 2.0, title_rect.bottom() + 2.0),
            Align2::LEFT_TOP,
            subtitle.to_uppercase(),
            FontId::new(14.0, bold_family()),
            Color32::from_rgba_unmultiplied(255, 236, 214, 230),
        );
    }

    // Filet néon en bas.
    let line = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 3.0), rect.right_bottom());
    horizontal_gradient(&painter, line, PINK, YELLOW);
}

fn pill_gradient(painter: &Painter, rect: Rect, c0: Color32, c1: Color32) {
    let r = rect.height() / 2.0;
    painter.circle_filled(pos2(rect.left() + r, rect.center().y), r, c0);
    painter.circle_filled(pos2(rect.right() - r, rect.center().y), r, c1);
    let mid = Rect::from_min_max(
        pos2(rect.left() + r, rect.top()),
        pos2(rect.right() - r, rect.bottom()),
    );
    horizontal_gradient(painter, mid, c0, c1);
}

/// L'aspect d'un bouton : normal, inactif (aucun clic), ou « atténué » —
/// il garde le clic (pour expliquer pourquoi rien ne se passe) mais a
/// l'air inactif : une action est en cours.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Normal,
    Disabled,
    Faded,
}

impl Look {
    pub fn of(enabled: bool, busy: bool) -> Look {
        if !enabled {
            Look::Disabled
        } else if busy {
            Look::Faded
        } else {
            Look::Normal
        }
    }
}

/// Le bouton principal : pilule dégradée rose → orange.
pub fn primary_button(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    primary_button_look(ui, text, Look::of(enabled, false))
}

pub fn primary_button_look(ui: &mut Ui, text: &str, look: Look) -> Response {
    let enabled = look == Look::Normal;
    let font = FontId::new(18.0, display_family());
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
    let size = vec2(galley.size().x + 40.0, 38.0);
    let sense = if look == Look::Disabled {
        Sense::hover()
    } else {
        Sense::click()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        let hot = enabled && resp.hovered();
        let (mut c0, mut c1) = (PINK, ORANGE);
        if hot {
            c0 = lerp_color(c0, Color32::WHITE, 0.18);
            c1 = lerp_color(c1, Color32::WHITE, 0.18);
        }
        if !enabled {
            c0 = Color32::from_rgb(70, 52, 96);
            c1 = c0;
        }
        if hot {
            // Halo néon.
            ui.painter().rect_filled(
                rect.expand(3.0),
                CornerRadius::same(22),
                Color32::from_rgba_unmultiplied(255, 61, 139, 40),
            );
        }
        pill_gradient(ui.painter(), rect, c0, c1);
        let text_color = if enabled { Color32::WHITE } else { MUTED };
        ui.painter().galley(
            pos2(
                rect.center().x - galley.size().x / 2.0,
                rect.center().y - galley.size().y / 2.0 + 1.0,
            ),
            galley,
            text_color,
        );
    }
    match look {
        Look::Normal => resp.on_hover_cursor(egui::CursorIcon::PointingHand),
        Look::Faded => resp.on_hover_cursor(egui::CursorIcon::Progress),
        Look::Disabled => resp,
    }
}

/// Le bouton secondaire : carte sombre, contour qui s'allume au survol.
pub fn outline_button(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    outline_button_look(ui, text, Look::of(enabled, false))
}

pub fn outline_button_look(ui: &mut Ui, text: &str, look: Look) -> Response {
    let enabled = look == Look::Normal;
    let font = FontId::new(15.0, bold_family());
    // PLACEHOLDER : la couleur est choisie plus bas, selon l'état.
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
    let size = vec2(galley.size().x + 30.0, 34.0);
    let sense = if look == Look::Disabled {
        Sense::hover()
    } else {
        Sense::click()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        let hot = enabled && resp.hovered();
        let fill = if hot { CARD_HOVER } else { CARD };
        let stroke = if hot { PINK } else { BORDER };
        ui.painter().rect(
            rect,
            CornerRadius::same(10),
            fill,
            Stroke::new(1.0_f32, stroke),
            StrokeKind::Inside,
        );
        let color = if enabled {
            TEXT
        } else {
            MUTED.gamma_multiply(0.6)
        };
        ui.painter().galley(
            pos2(
                rect.center().x - galley.size().x / 2.0,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            color,
        );
    }
    match look {
        Look::Normal => resp.on_hover_cursor(egui::CursorIcon::PointingHand),
        Look::Faded => resp.on_hover_cursor(egui::CursorIcon::Progress),
        Look::Disabled => resp,
    }
}

/// Un onglet : texte condensé, soulignement dégradé quand il est actif.
pub fn tab(ui: &mut Ui, text: &str, active: bool) -> Response {
    let font = FontId::new(20.0, display_family());
    let color = if active { Color32::WHITE } else { MUTED };
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_uppercase(), font, color);
    let size = vec2(galley.size().x + 28.0, 38.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hot = resp.hovered();
    let color = if active {
        Color32::WHITE
    } else if hot {
        TEXT
    } else {
        MUTED
    };
    ui.painter().galley(
        pos2(rect.center().x - galley.size().x / 2.0, rect.top() + 4.0),
        galley,
        color,
    );
    if active {
        let line = Rect::from_min_max(
            pos2(rect.left() + 10.0, rect.bottom() - 4.0),
            pos2(rect.right() - 10.0, rect.bottom() - 1.0),
        );
        horizontal_gradient(ui.painter(), line, PINK, ORANGE);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Une petite étiquette arrondie (origine d'une archive, par exemple).
pub fn badge(ui: &mut Ui, text: &str, color: Color32) {
    let galley =
        ui.painter()
            .layout_no_wrap(text.to_owned(), FontId::new(12.0, bold_family()), color);
    let (rect, _) = ui.allocate_exact_size(galley.size() + vec2(16.0, 8.0), Sense::hover());
    ui.painter().rect(
        rect,
        CornerRadius::same(20),
        color.gamma_multiply(0.14),
        Stroke::new(1.0_f32, color.gamma_multiply(0.7)),
        StrokeKind::Inside,
    );
    ui.painter().galley(
        pos2(
            rect.center().x - galley.size().x / 2.0,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        color,
    );
}

/// L'icône de la fenêtre (la même que celle de l'exe), 128 x 128 RGBA.
pub fn window_icon() -> egui::IconData {
    egui::IconData {
        rgba: include_bytes!("../assets/icon-128.rgba").to_vec(),
        width: 128,
        height: 128,
    }
}

/// Un choix à pastille (langue, échelle…) : dégradé quand il est actif.
pub fn chip(ui: &mut Ui, text: &str, selected: bool) -> Response {
    let font = FontId::new(15.5, bold_family());
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, TEXT);
    let size = vec2(galley.size().x.max(28.0) + 30.0, 36.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let hot = resp.hovered();
        if selected {
            pill_gradient(ui.painter(), rect, PINK, ORANGE);
        } else {
            let fill = if hot {
                CARD_HOVER
            } else {
                Color32::from_rgb(22, 14, 42)
            };
            let stroke = if hot { PINK } else { BORDER };
            ui.painter().rect(
                rect,
                CornerRadius::same(18),
                fill,
                Stroke::new(1.0_f32, stroke),
                StrokeKind::Inside,
            );
        }
        let color = if selected { Color32::WHITE } else { TEXT };
        ui.painter().galley(
            pos2(
                rect.center().x - galley.size().x / 2.0,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            color,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Un cadre « carte » sombre aux coins arrondis.
pub fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(egui::Margin::symmetric(18, 14))
}

/// Une fine barre de progression sur toute la largeur : piste discrète,
/// remplissage dégradé rose → orange. `frac` va de 0 à 1.
pub fn progress_strip(painter: &Painter, rect: Rect, frac: f32) {
    painter.rect_filled(rect, CornerRadius::ZERO, BORDER.gamma_multiply(0.55));
    let w = (rect.width() * frac.clamp(0.0, 1.0)).max(0.0);
    if w > 0.5 {
        let fill = Rect::from_min_size(rect.min, vec2(w, rect.height()));
        horizontal_gradient(painter, fill, PINK, ORANGE);
    }
}
