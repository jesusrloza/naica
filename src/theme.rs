//! Aspecto de la ventana: los colores de cada mineral, la letra Geist y los controles que ceden al pulsarlos. El fondo, el
//! vidrio y el símbolo están en `glass.rs`.
use crate::lang::tr;
use eframe::egui::{
    self, Button, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, IntoAtoms, Rect, Response, Stroke,
    StrokeKind, Ui, Widget, emath::TSTransform, layers::ShapeIdx, vec2,
};
use std::sync::Arc;

#[derive(Clone)]
pub struct Palette {
    pub dark: bool,
    pub background: Color32,
    pub surface: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub accent_soft: Color32,
    pub error: Color32,
    /// Sobre el vidrio: los botones y lo que va dentro de un panel.
    pub inset: Color32,
    /// Sobre el vidrio: donde se escribe y donde sale el resultado.
    pub field: Color32,
    pub blobs: [Color32; 3],
    pub crystal: [Color32; 2],
}

const fn hex(n: u32) -> Color32 {
    Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}

/// Blanco o negro transparente.
const fn veil(light: u8, alpha: u8) -> Color32 {
    Color32::from_rgba_premultiplied(light, light, light, alpha)
}

pub const LIGHT: Palette = Palette {
    dark: false,
    background: hex(0xE9EFF4),
    surface: hex(0xFFFFFF),
    border: veil(0, 36),
    text: hex(0x14181D),
    muted: hex(0x4A5059),
    accent: hex(0x1F6391),
    on_accent: hex(0xFFFFFF),
    accent_soft: hex(0xD6E8F5),
    error: hex(0xB42318),
    inset: veil(0, 14),
    field: veil(150, 150),
    blobs: [hex(0xA9D0EA), hex(0xF0D9BD), hex(0xC6DCF2)],
    crystal: [hex(0xCFE9FA), hex(0x2F7DB0)],
};

pub const DARK: Palette = Palette {
    dark: true,
    background: hex(0x090D14),
    surface: hex(0x141B26),
    border: veil(34, 34),
    text: hex(0xF3F5F8),
    muted: hex(0xB9BEC6),
    accent: hex(0xA9D3EE),
    on_accent: hex(0x0A1622),
    accent_soft: hex(0x1D3B54),
    error: hex(0xFBAEA4),
    inset: veil(20, 20),
    field: veil(0, 84),
    blobs: [hex(0x23588F), hex(0x5F8FB8), hex(0xB98F63)],
    crystal: [hex(0xF4FBFF), hex(0x6FB2DD)],
};

/// Obsidiana: vidrio volcánico negro con un brillo dorado.
pub const OBSIDIAN_LIGHT: Palette = Palette {
    dark: false,
    background: hex(0xECEBE8),
    surface: hex(0xFFFFFF),
    border: veil(0, 36),
    text: hex(0x17171A),
    muted: hex(0x4D4C48),
    accent: hex(0x6E5418),
    on_accent: hex(0xFFFFFF),
    accent_soft: hex(0xF1E7CF),
    error: hex(0xB42318),
    inset: veil(0, 14),
    field: veil(150, 150),
    blobs: [hex(0xD6D3CC), hex(0xE8D9B5), hex(0xC9CBD1)],
    crystal: [hex(0xF4EEDC), hex(0x8F7337)],
};

pub const OBSIDIAN_DARK: Palette = Palette {
    dark: true,
    background: hex(0x0A0A0B),
    surface: hex(0x161618),
    border: veil(34, 34),
    text: hex(0xF4F4F2),
    muted: hex(0xBDBBB5),
    accent: hex(0xE2C98F),
    on_accent: hex(0x1E1708),
    accent_soft: hex(0x3A3122),
    error: hex(0xFBAEA4),
    inset: veil(20, 20),
    field: veil(0, 84),
    blobs: [hex(0x3A3A40), hex(0x6B5A3A), hex(0x24262C)],
    crystal: [hex(0xF5F2EA), hex(0xB89B5E)],
};

/// Amatista: cuarzo violeta.
pub const AMETHYST_LIGHT: Palette = Palette {
    dark: false,
    background: hex(0xECEAF0),
    surface: hex(0xFFFFFF),
    border: veil(0, 36),
    text: hex(0x16141B),
    muted: hex(0x4D4957),
    accent: hex(0x5B3FA0),
    on_accent: hex(0xFFFFFF),
    accent_soft: hex(0xE6DEF7),
    error: hex(0xB42318),
    inset: veil(0, 14),
    field: veil(150, 150),
    blobs: [hex(0xCFC3EC), hex(0xBFDCD6), hex(0xDCD4E4)],
    crystal: [hex(0xEDE6FF), hex(0x6E55B8)],
};

pub const AMETHYST_DARK: Palette = Palette {
    dark: true,
    background: hex(0x0B0812),
    surface: hex(0x171320),
    border: veil(34, 34),
    text: hex(0xF4F3F6),
    muted: hex(0xBEBAC6),
    accent: hex(0xC8B6F2),
    on_accent: hex(0x160F24),
    accent_soft: hex(0x2E2545),
    error: hex(0xFBAEA4),
    inset: veil(20, 20),
    field: veil(0, 84),
    blobs: [hex(0x3B2A66), hex(0x1F4E4A), hex(0x6A5A7E)],
    crystal: [hex(0xF6F2FF), hex(0x9F86D6)],
};

/// Malaquita: verde con vetas.
pub const MALACHITE_LIGHT: Palette = Palette {
    dark: false,
    background: hex(0xE6F0EB),
    surface: hex(0xFFFFFF),
    border: veil(0, 36),
    text: hex(0x111A16),
    muted: hex(0x46544D),
    accent: hex(0x17694A),
    on_accent: hex(0xFFFFFF),
    accent_soft: hex(0xD2EEE1),
    error: hex(0xB42318),
    inset: veil(0, 14),
    field: veil(150, 150),
    blobs: [hex(0xB4DCC8), hex(0xD8E7B9), hex(0xC2E2D6)],
    crystal: [hex(0xD9F5E8), hex(0x2B8A63)],
};

pub const MALACHITE_DARK: Palette = Palette {
    dark: true,
    background: hex(0x07110D),
    surface: hex(0x10201A),
    border: veil(34, 34),
    text: hex(0xF1F6F3),
    muted: hex(0xB5C4BC),
    accent: hex(0x8FDCB4),
    on_accent: hex(0x06231A),
    accent_soft: hex(0x1B4535),
    error: hex(0xFBAEA4),
    inset: veil(20, 20),
    field: veil(0, 84),
    blobs: [hex(0x14543D), hex(0x2F8A67), hex(0x6E8F3A)],
    crystal: [hex(0xEFFFF7), hex(0x4FB88A)],
};

/// Ópalo de fuego: naranja cálido, como el de Querétaro.
pub const FIRE_OPAL_LIGHT: Palette = Palette {
    dark: false,
    background: hex(0xF5ECE6),
    surface: hex(0xFFFFFF),
    border: veil(0, 36),
    text: hex(0x1C1410),
    muted: hex(0x57483F),
    accent: hex(0x9E3F14),
    on_accent: hex(0xFFFFFF),
    accent_soft: hex(0xF8DDCB),
    error: hex(0xA3104A),
    inset: veil(0, 14),
    field: veil(150, 150),
    blobs: [hex(0xF2C9A8), hex(0xF5DDB0), hex(0xE8C2C8)],
    crystal: [hex(0xFCE7D6), hex(0xC2672F)],
};

pub const FIRE_OPAL_DARK: Palette = Palette {
    dark: true,
    background: hex(0x120A07),
    surface: hex(0x22150F),
    border: veil(34, 34),
    text: hex(0xF8F2EE),
    muted: hex(0xCDBDB4),
    accent: hex(0xF7B98A),
    on_accent: hex(0x2B1206),
    accent_soft: hex(0x4E2A18),
    error: hex(0xFBAFC8),
    inset: veil(20, 20),
    field: veil(0, 84),
    blobs: [hex(0x8A3A1A), hex(0xC9763A), hex(0x5A2A4A)],
    crystal: [hex(0xFFF3E8), hex(0xE08A4E)],
};

/// La piedra que da los colores.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Stone {
    #[default]
    Selenite,
    Obsidian,
    Amethyst,
    Malachite,
    FireOpal,
}

impl Stone {
    pub const ALL: [Stone; 5] = [Stone::Selenite, Stone::Obsidian, Stone::Amethyst, Stone::Malachite, Stone::FireOpal];

    pub fn name(self) -> &'static str {
        match self {
            Stone::Selenite => tr("Selenite", "Selenita"),
            Stone::Obsidian => tr("Obsidian", "Obsidiana"),
            Stone::Amethyst => tr("Amethyst", "Amatista"),
            Stone::Malachite => tr("Malachite", "Malaquita"),
            Stone::FireOpal => tr("Fire opal", "Ópalo de fuego"),
        }
    }

    /// Cómo se guarda en los ajustes.
    pub fn key(self) -> &'static str {
        match self {
            Stone::Selenite => "selenite",
            Stone::Obsidian => "obsidian",
            Stone::Amethyst => "amethyst",
            Stone::Malachite => "malachite",
            Stone::FireOpal => "fire-opal",
        }
    }

    pub fn palettes(self) -> [Palette; 2] {
        match self {
            Stone::Selenite => [LIGHT, DARK],
            Stone::Obsidian => [OBSIDIAN_LIGHT, OBSIDIAN_DARK],
            Stone::Amethyst => [AMETHYST_LIGHT, AMETHYST_DARK],
            Stone::Malachite => [MALACHITE_LIGHT, MALACHITE_DARK],
            Stone::FireOpal => [FIRE_OPAL_LIGHT, FIRE_OPAL_DARK],
        }
    }
}

/// Claro, oscuro o como el escritorio.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Mode {
    #[default]
    System,
    Light,
    Dark,
}

pub fn palette(ctx: &egui::Context, stone: Stone, mode: Mode) -> Palette {
    let dark = match mode {
        Mode::Light => false,
        Mode::Dark => true,
        Mode::System => system_dark(ctx),
    };
    let [light, dark_palette] = stone.palettes();
    if dark { dark_palette } else { light }
}

/// En Linux egui no sabe si el escritorio está en claro u oscuro; se lo preguntamos a GNOME.
#[cfg(target_os = "linux")]
fn system_dark(_: &egui::Context) -> bool {
    let output = std::process::Command::new("gsettings").args(["get", "org.gnome.desktop.interface", "color-scheme"]).output();
    output.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("prefer-dark"))
}

#[cfg(not(target_os = "linux"))]
fn system_dark(ctx: &egui::Context) -> bool {
    ctx.system_theme() == Some(egui::Theme::Dark)
}

pub fn icons(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("lucide".into()))
}

/// Un SVG dibujado con ese lado, en píxeles.
pub fn picture(svg: &[u8], side: u32) -> egui::ColorImage {
    let size = egui::SizeHint::Size { width: side, height: side, maintain_aspect_ratio: true };
    egui_extras::image::load_svg_bytes_with_size(svg, size, &Default::default()).expect("el SVG lo escribe la app")
}

pub fn app_icon() -> egui::IconData {
    let picture = picture(crate::glass::icon(&DARK, false).as_bytes(), 128);
    let [width, height] = picture.resolution().map(|side| side as u32);
    let rgba = picture.pixels().iter().flat_map(|pixel| pixel.to_srgba_unmultiplied()).collect();
    egui::IconData { rgba, width, height }
}

/// Si el sistema permite animaciones.
// shortcut: en Windows no se pregunta y nada se mueve, hasta que alguien lo pruebe allí.
fn lively() -> bool {
    let (program, words) = match std::env::consts::OS {
        "linux" => ("gsettings", ["get", "org.gnome.desktop.interface", "enable-animations"]),
        "macos" => ("defaults", ["read", "com.apple.universalaccess", "reduceMotion"]),
        _ => return false,
    };
    let output = std::process::Command::new(program).args(words).output();
    // Un escritorio que no es GNOME o un Mac que nunca lo ha tocado no contestan: ahí sí hay animaciones.
    !output.is_ok_and(|output| matches!(String::from_utf8_lossy(&output.stdout).trim(), "false" | "1"))
}

pub fn moves(ctx: &egui::Context) -> bool {
    ctx.global_style().animation_time > 0.0
}

/// Una letra del sistema que tenga los alfabetos de adorno (𝐀, 𝒜, Ⓐ, 🄰). Sin ella se ven cuadros, pero se copian bien.
fn symbols() -> Option<FontData> {
    #[cfg(target_os = "linux")]
    let (path, index) = {
        let wanted = ":charset=1d400 1d4d0 1d504 1d538 1d670 24b6 1f130 2800";
        let output = std::process::Command::new("fc-match").args(["-f", "%{index} %{file}", wanted]).output().ok()?;
        let found = String::from_utf8(output.stdout).ok()?;
        let (index, path) = found.split_once(' ')?;
        (path.to_owned(), index.parse().ok()?)
    };
    #[cfg(windows)]
    let (path, index) = (r"C:\Windows\Fonts\seguisym.ttf", 0);
    #[cfg(target_os = "macos")]
    let (path, index) = ("/System/Library/Fonts/Supplemental/STIXTwoMath.otf", 0);
    let mut font = FontData::from_owned(std::fs::read(path).ok()?);
    font.index = index;
    Some(font)
}

pub fn install(ctx: &egui::Context, p: &Palette) {
    let mut fonts = FontDefinitions::default();
    let geist = FontData::from_static(include_bytes!("../assets/Geist.ttf"));
    fonts.font_data.insert("geist".into(), Arc::new(geist));
    fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "geist".into());
    let lucide = FontData::from_static(lucide_icons::LUCIDE_FONT_BYTES);
    fonts.font_data.insert("lucide".into(), Arc::new(lucide));
    fonts.families.insert(FontFamily::Name("lucide".into()), vec!["lucide".into()]);
    if let Some(font) = symbols() {
        fonts.font_data.insert("symbols".into(), Arc::new(font));
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts.families.entry(family).or_default().push("symbols".into());
        }
    }
    ctx.set_fonts(fonts);

    ctx.set_theme(if p.dark { egui::Theme::Dark } else { egui::Theme::Light });
    ctx.data_mut(|data| data.insert_temp(egui::Id::unique("palette"), p.clone()));
    let lively = lively();
    ctx.all_styles_mut(|style| {
        if !lively {
            style.animation_time = 0.0;
        }
        style.spacing.button_padding = vec2(12.0, 6.0);
        style.spacing.interact_size.y = 32.0;
        let visuals = &mut style.visuals;
        visuals.override_text_color = Some(p.text);
        visuals.extreme_bg_color = p.field;
        visuals.faint_bg_color = p.inset;
        // Las pistas de los campos: egui las haría más tenues.
        visuals.weak_text_color = Some(p.muted);
        visuals.hyperlink_color = p.accent;
        visuals.panel_fill = p.surface;
        visuals.window_fill = p.surface;
        visuals.window_stroke = Stroke::new(1.0, p.border);
        visuals.window_corner_radius = CornerRadius::same(INNER);
        visuals.menu_corner_radius = CornerRadius::same(INNER);
        visuals.selection.bg_fill = p.accent_soft;
        visuals.selection.stroke = Stroke::new(2.0, p.accent);
        visuals.slider_trailing_fill = true;
        let widgets = &mut visuals.widgets;
        widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
        for (widget, fill, border) in [
            (&mut widgets.inactive, p.inset, p.border),
            (&mut widgets.hovered, p.accent_soft, p.accent),
            (&mut widgets.active, p.accent_soft, p.accent),
        ] {
            widget.weak_bg_fill = fill;
            widget.bg_fill = fill;
            widget.bg_stroke = Stroke::new(1.0, border);
            widget.corner_radius = CornerRadius::same(INNER);
            widget.expansion = 0.0;
        }
        // egui dibuja así también lo que tiene el foco del teclado.
        widgets.active.bg_stroke.width = 2.0;
    });
}

/// Las esquinas de lo que va dentro de un panel: el 60 % de las del panel.
pub const INNER: u8 = 12;

/// Un tamaño y el grosor de los títulos.
pub fn title(text: impl Into<String>, size: f32) -> egui::RichText {
    egui::RichText::new(text).size(size).variation(b"wght", 600.0)
}

/// Un control que cede al pulsarlo y vuelve con un pequeño rebote. Con el foco del teclado lleva un aro.
pub fn spring(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> Response) -> Response {
    let layer = ui.layer_id();
    let next = |ui: &Ui| ui.ctx().graphics(|all| all.get(layer).map_or(ShapeIdx(0), |list| list.next_idx()));
    let start = next(ui);
    let response = add(ui);
    if response.has_focus() {
        let ring = Stroke::new(2.0, ui.visuals().selection.stroke.color);
        ui.painter().rect_stroke(response.rect.expand(3.0), INNER + 3, ring, StrokeKind::Inside);
    }
    if !moves(ui.ctx()) {
        return response;
    }
    let id = response.id.with("spring");
    let (size, speed) = ui.data(|data| data.get_temp(id)).unwrap_or((1.0, 0.0));
    let goal = if response.is_pointer_button_down_on() { 0.93 } else { 1.0 };
    if (size, speed) == (goal, 0.0) {
        return response;
    }
    let (size, speed) = bounce(size, speed, goal, ui.input(|i| i.stable_dt));
    ui.data_mut(|data| data.insert_temp(id, (size, speed)));
    ui.ctx().request_repaint();
    let center = response.rect.center().to_vec2();
    let end = next(ui);
    let transform = TSTransform::new(center * (1.0 - size), size);
    ui.ctx().graphics_mut(|all| all.entry(layer).transform_range(start, end, transform));
    response
}

/// Un paso del muelle: el tamaño y la velocidad con que cambia.
fn bounce(mut size: f32, mut speed: f32, goal: f32, time: f32) -> (f32, f32) {
    let step = time.min(0.033) / 4.0;
    for _ in 0..4 {
        speed += ((goal - size) * 520.0 - speed * 20.0) * step;
        size += speed * step;
    }
    if (size - goal).abs() + speed.abs() * 0.01 < 0.0005 { (goal, 0.0) } else { (size, speed) }
}

/// La paleta instalada, para lo que se dibuja sin recibirla.
pub fn installed(ctx: &egui::Context) -> Palette {
    ctx.data(|data| data.get_temp(egui::Id::unique("palette"))).unwrap_or(DARK)
}

/// El título de lo que se elige o se escribe: más pequeño y apagado que las opciones.
pub fn caption(ui: &mut Ui, text: &str) -> Response {
    ui.label(egui::RichText::new(text).size(12.5).color(installed(ui.ctx()).muted))
}

/// Una «i» que explica al pasar el ratón; el lector de pantalla la lee como descripción de `of`.
pub fn help(ui: &mut Ui, of: &Response, text: &str) {
    let icon = egui::RichText::new(lucide_icons::Icon::Info.unicode()).font(icons(13.0)).color(installed(ui.ctx()).accent);
    let i = ui.add(egui::Label::new(icon).selectable(false).sense(egui::Sense::hover()));
    i.on_hover_cursor(egui::CursorIcon::Help).on_hover_text(text);
    ui.ctx().accesskit_node_builder(of.id, |node| node.set_description(text));
}

/// El título de un campo y, si su nombre no basta, su explicación.
pub fn caption_help(ui: &mut Ui, text: &str, help: Option<&str>) -> Response {
    let Some(about) = help else { return caption(ui, text) };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        // Un título no se escribe ni se copia: con el cursor de texto encima parecería un campo.
        let style = egui::RichText::new(text).size(12.5).color(installed(ui.ctx()).muted);
        let label =
            ui.add(egui::Label::new(style).selectable(false)).on_hover_cursor(egui::CursorIcon::Help).on_hover_text(about);
        self::help(ui, &label, about);
        label
    })
    .inner
}

/// Un grupo de opciones: su título y, juntas en una cápsula, las opciones. La elegida va en el color de acento.
pub fn choices<V: PartialEq + Clone, T: AsRef<str>>(ui: &mut Ui, label: &str, current: &mut V, options: &[(V, T)]) {
    let p = installed(ui.ctx());
    ui.horizontal(|ui| {
        if !label.is_empty() {
            caption(ui, label);
        }
        egui::Frame::new().fill(p.inset).corner_radius(INNER + 3).inner_margin(3).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (value, text) in options {
                    ui.tap_value(current, value.clone(), text.as_ref());
                }
            });
        });
    });
}

/// Los botones de egui, con muelle.
pub trait Springy {
    fn tap<'a>(&mut self, text: impl IntoAtoms<'a>) -> Response;
    fn tap_on(&mut self, enabled: bool, button: impl Widget) -> Response;
    fn tap_value<'a, V: PartialEq>(&mut self, current: &mut V, value: V, text: impl IntoAtoms<'a>) -> Response;
}

impl Springy for Ui {
    fn tap<'a>(&mut self, text: impl IntoAtoms<'a>) -> Response {
        self.tap_on(true, Button::new(text))
    }

    fn tap_on(&mut self, enabled: bool, button: impl Widget) -> Response {
        spring(self, |ui| ui.add_enabled(enabled, button))
    }

    fn tap_value<'a, V: PartialEq>(&mut self, current: &mut V, value: V, text: impl IntoAtoms<'a>) -> Response {
        let p = installed(self.ctx());
        let selected = *current == value;
        let mut response = spring(self, |ui| {
            ui.scope(|ui| {
                let button = Button::new(text).selected(selected).frame_when_inactive(selected);
                if selected {
                    ui.visuals_mut().override_text_color = Some(p.on_accent);
                    ui.add(button.fill(p.accent).stroke(Stroke::NONE))
                } else {
                    ui.add(button)
                }
            })
            .inner
        });
        if response.clicked() && !selected {
            *current = value;
            response.mark_changed();
        }
        response
    }
}

/// El hueco donde se sueltan los archivos.
pub fn card(painter: &egui::Painter, rect: Rect, p: &Palette) {
    painter.rect(rect, INNER, p.inset, Stroke::new(1.0, p.border), StrokeKind::Inside);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pressed_button_gives_way_and_bounces_back() {
        let mut state = (1.0, 0.0);
        (0..60).for_each(|_| state = bounce(state.0, state.1, 0.93, 1.0 / 60.0));
        assert_eq!(state, (0.93, 0.0));
        let back: Vec<f32> = (0..90)
            .map(|_| {
                state = bounce(state.0, state.1, 1.0, 1.0 / 60.0);
                state.0
            })
            .collect();
        assert!(back.iter().any(|&size| size > 1.002) && back.iter().all(|&size| size < 1.03));
        assert_eq!(state, (1.0, 0.0));
    }
}
