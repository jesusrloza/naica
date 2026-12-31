//! Ventana: buscador arriba, paneles a la izquierda y la herramienta elegida a la derecha.
use crate::bench::{Bench, SMOOTH, color_image};
use crate::clock::Clocks;
use crate::config::Config;
use crate::editor::Editor;
use crate::files::{self, Line};
use crate::forms::{self, Answer, Form};
use crate::glass::Scene;
use crate::lang::{self, tr};
use crate::record::Recorder;
use crate::settings::field;
use crate::sound::{self, Player};
use crate::theme::{self, Mode, Palette, Springy, Stone};
use crate::tools::{self, Format, Kind, Op, Options, Panel, Resize, SortBy, Tool};
use crate::views::View;
use crate::{config, data, draw, office, settings, studio, text};
use eframe::egui::{
    self, Align, Align2, Button, Color32, ComboBox, DragValue, FontId, Frame, Image, Key, Label, Layout, Margin, Modifiers, Rect,
    Response, RichText, Role, ScrollArea, Sense, Slider, Stroke, TextEdit, TextureHandle, TextureOptions, Ui, WidgetInfo, pos2,
    vec2,
};
use lucide_icons::Icon;
use std::collections::{BTreeSet, HashMap};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

/// Más texto que esto haría lenta la ventana: se trabaja con él, pero no se muestra entero.
const SHOWN: usize = 200_000;
/// Páginas que se dibujan de un documento.
const PREVIEW: usize = 10;
const LARGEST: u64 = 200_000_000;

struct Job {
    lines: Receiver<Line>,
    stop: Arc<AtomicBool>,
}

struct Window {
    palette: Palette,
    config: Config,
    /// Se están mirando los ajustes en vez de una herramienta.
    settings: bool,
    scene: Scene,
    logo: Option<TextureHandle>,
    query: String,
    op: Op,
    options: Options,
    /// Los de los otros paneles: lo que se busca en uno no debe aparecer en otro.
    others: HashMap<Panel, Options>,
    files: Vec<PathBuf>,
    job: Option<Job>,
    lines: Vec<Line>,
    input: String,
    /// Un archivo que no cabe en el cuadro de texto o que no es texto; sustituye a `input`.
    loaded: Option<(String, Vec<u8>)>,
    output: Result<Vec<u8>, String>,
    /// Con qué se calculó `output`.
    computed: Option<(Op, Options)>,
    /// Cómo se dibuja `output`.
    view: View,
    /// Las columnas del CSV de la entrada, para elegirlas.
    columns: Vec<String>,
    /// Las teclas que se han pulsado en la prueba del teclado.
    keys: BTreeSet<String>,
    last_key: String,
    /// Lo escrito en cada formulario.
    forms: HashMap<Op, Vec<String>>,
    answer: Option<Result<Answer, String>>,
    /// Con qué se calculó `answer`, y para qué ancho se dibujó.
    asked: Option<(Op, Vec<String>, u32)>,
    /// Una respuesta que tarda: claves y cifrado.
    waiting: Option<Receiver<Result<Answer, String>>>,
    /// `answer`, dibujada.
    pictures: Vec<TextureHandle>,
    bench: Bench,
    /// Dónde se guardó la página que se está probando.
    page: Option<PathBuf>,
    /// Lo que se está editando no se pierde al mirar otra herramienta.
    editors: HashMap<Op, Editor>,
    /// Se ha pedido cerrar con algo sin guardar.
    closing: bool,
    clocks: Clocks,
    recorder: Recorder,
    player: Player,
    /// Con qué se hizo lo que suena.
    played: Vec<String>,
    notice: Option<String>,
    /// Hay que desplazar la barra lateral hasta el panel elegido.
    reveal: bool,
    /// Se acaba de cambiar de herramienta.
    leaving: bool,
}

pub fn run(files: Vec<PathBuf>, config: Config) -> Result<(), Box<dyn Error>> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("naica")
            .with_icon(theme::app_icon())
            .with_inner_size([1040.0, 720.0])
            .with_min_inner_size([760.0, 520.0]),
        // En X11 GNOME pone su propia barra de título, y en Wayland winit no recibe los archivos que se sueltan.
        #[cfg(target_os = "linux")]
        event_loop_builder: Some(Box::new(|builder| {
            winit::platform::x11::EventLoopBuilderExtX11::with_x11(builder);
        })),
        ..Default::default()
    };
    let create = |cc: &eframe::CreationContext| -> Result<Box<dyn eframe::App>, _> {
        let palette = theme::palette(&cc.egui_ctx, config.stone, config.mode);
        theme::install(&cc.egui_ctx, &palette);
        egui_extras::install_image_loaders(&cc.egui_ctx);
        // La categoría de la herramienta del principio se abre.
        let mut window = Window { config, reveal: true, ..Window::new(palette) };
        window.receive(&cc.egui_ctx, files);
        Ok(Box::new(window))
    };
    Ok(eframe::run_native("naica", options, Box::new(create))?)
}

/// El panel que abre un archivo soltado, según su extensión.
fn op_for(path: &Path) -> Op {
    let extension = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    match extension.as_str() {
        "pdf" => Op::Merge,
        "zip" => Op::ZipExtract,
        "age" => Op::DecryptFile,
        "json" => Op::JsonFormat,
        "txt" | "log" => Op::Stats,
        "md" => Op::MarkdownPreview,
        "tex" => Op::Latex,
        "csv" | "tsv" => Op::CsvTable,
        "sql" => Op::SqlFormat,
        "yaml" | "yml" => Op::YamlFormat,
        "xml" => Op::XmlFormat,
        "html" | "htm" => Op::HtmlFormat,
        "css" => Op::CssFormat,
        "svg" => Op::SvgOptimize,
        "ttf" | "otf" | "ttc" => Op::FontInspect,
        other if office::LETTERS.contains(&other) => Op::WordToPdf,
        other if office::SLIDES.contains(&other) => Op::SlidesToPdf,
        other if office::SHEETS.contains(&other) => Op::SheetToPdf,
        other if crate::media::VIDEOS.contains(&other) => Op::VideoInspect,
        other if crate::media::SOUNDS.contains(&other) => Op::AudioInspect,
        other if crate::images::EXTENSIONS.contains(&other) => Op::Convert,
        _ if path.is_dir() => Op::ZipCreate,
        _ => Op::FileHash,
    }
}

fn accepts(op: Op, path: &Path) -> bool {
    let extensions = op.extensions();
    let extension = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    if path.is_dir() { op.takes_folders() } else { extensions.is_empty() || extensions.contains(&extension.as_str()) }
}

fn open(path: &Path) {
    let program = match std::env::consts::OS {
        "windows" => "explorer",
        "macos" => "open",
        _ => "xdg-open",
    };
    if let Ok(mut child) = std::process::Command::new(program).arg(path).spawn() {
        // Hay que esperarlo para que no quede como proceso zombi.
        std::thread::spawn(move || child.wait());
    }
}

fn icon_button(ui: &mut Ui, icon: Icon, label: &str) -> Response {
    let button = Button::new(RichText::new(icon.unicode()).font(theme::icons(15.0))).min_size(vec2(30.0, 30.0));
    let response = ui.tap_on(true, button);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    response.on_hover_text(label)
}

/// Con más herramientas que estas, las pestañas de un panel no se leen de un vistazo.
const TABS: usize = 5;
/// Lo mínimo que se le deja a la herramienta con el menú al lado.
const BESIDE_MENU: f32 = 440.0;
/// Y si además pone los ajustes a un lado y el resultado al otro.
const BESIDE_MENU_AND_RESULT: f32 = 600.0;

/// Lo que hay entre el nombre de una pestaña y su borde.
const TAB_PADDING: f32 = 14.0;

fn title_width(ui: &Ui, text: &str, size: f32) -> f32 {
    let text = egui::WidgetText::from(theme::title(text, size));
    text.into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body).size().x
}

fn tab_width(ui: &Ui, tool: &Tool) -> f32 {
    (title_width(ui, tool.name(), 14.0) + 2.0 * TAB_PADDING).ceil()
}

/// Los ajustes con que empieza un panel.
fn starting(panel: Panel) -> Options {
    let format = if panel == Panel::Heic { Format::Jpg } else { Format::Same };
    Options { count: if panel == Panel::Sql { 10 } else { 1 }, format, ..Default::default() }
}

/// Los ajustes a un lado y el resultado al otro.
fn beside(op: Op) -> bool {
    let panels = matches!(op.panel(), Panel::Qr | Panel::Papers | Panel::Css | Panel::Backgrounds | Panel::Posts);
    let panels = panels || op.panel() == Panel::PdfMake || matches!(op, Op::Latex | Op::Playground);
    panels || matches!(op, Op::PaletteMaker | Op::TypeScale | Op::Placeholder | Op::CodeImage | Op::TextFavicon)
}

/// Lo que se dibuja para una pantalla sale a su medida; lo demás, a mil puntos o más.
fn least(op: Op) -> f32 {
    if matches!(op.panel(), Panel::Backgrounds | Panel::Posts) || op == Op::Placeholder { 1.0 } else { 1000.0 }
}

fn compares(op: Op) -> bool {
    matches!(op, Op::Diff | Op::JsonDiff)
}

impl Window {
    fn new(palette: Palette) -> Self {
        Window {
            palette,
            config: Config::default(),
            settings: false,
            scene: Scene::default(),
            logo: None,
            query: String::new(),
            op: Op::Convert,
            options: Options::default(),
            files: Vec::new(),
            job: None,
            lines: Vec::new(),
            input: String::new(),
            loaded: None,
            output: Ok(Vec::new()),
            computed: None,
            others: HashMap::new(),
            view: View::Text,
            columns: Vec::new(),
            keys: BTreeSet::new(),
            last_key: String::new(),
            forms: HashMap::new(),
            answer: None,
            asked: None,
            waiting: None,
            pictures: Vec::new(),
            bench: Bench::default(),
            page: None,
            editors: HashMap::new(),
            closing: false,
            clocks: Clocks::default(),
            recorder: Recorder::default(),
            player: Player::default(),
            played: Vec::new(),
            notice: None,
            reveal: false,
            leaving: false,
        }
    }

    fn choose(&mut self, op: Op) {
        self.settings = false;
        if op == self.op {
            return;
        }
        // Lo generado de otra herramienta no es resultado de esta.
        if op.kind() != self.op.kind() || matches!(op.kind(), Kind::Generator | Kind::Form | Kind::Picture) {
            self.output = Ok(Vec::new());
        }
        let (from, to) = (self.op.panel(), op.panel());
        if from != to {
            let folder = self.options.folder.clone();
            let new = Options { folder, ..self.others.remove(&to).unwrap_or_else(|| starting(to)) };
            self.reveal = true;
            self.others.insert(from, std::mem::replace(&mut self.options, new));
        }
        self.op = op;
        self.view = View::Text;
        self.computed = None;
        (self.answer, self.asked, self.waiting) = (None, None, None);
        office::STOP.store(true, Relaxed);
        self.bench.clear();
        self.player.stop();
        self.leaving = true;
        self.notice = None;
        self.files.retain(|path| accepts(op, path));
        if self.job.is_none() {
            self.lines.clear();
        }
    }

    fn open_tool(&mut self, tool: &Tool) {
        self.choose(tool.op);
        tool.preset(&mut self.options);
        if !tool.choices().is_empty() {
            let values = self.forms.entry(forms::key(tool.op)).or_insert_with(|| forms::defaults(tool.op));
            tool.choices().iter().for_each(|(i, value)| values[*i] = (*value).into());
        }
        self.query.clear();
    }

    /// Archivos soltados, elegidos o pasados al abrir. Si la herramienta actual no los admite, cambia a una que sí.
    fn receive(&mut self, ctx: &egui::Context, paths: Vec<PathBuf>) {
        let Some(first) = paths.first() else { return };
        let fits = match self.op.kind() {
            Kind::Files | Kind::Picture | Kind::Editor => paths.iter().any(|path| accepts(self.op, path)),
            Kind::Text => {
                !first.is_dir() && matches!(op_for(first).kind(), Kind::Text)
                    || matches!(self.op, Op::Base64Encode | Op::HexEncode | Op::Hash | Op::Diff)
            }
            Kind::Form if self.op.panel() == Panel::PdfMake => op_for(first).kind() == Kind::Text,
            Kind::Form if self.op == Op::Playground => op_for(first) == Op::HtmlFormat,
            Kind::Computer | Kind::Generator | Kind::Keyboard | Kind::Form | Kind::Clock | Kind::Record | Kind::Sound => false,
        };
        if !fits {
            self.choose(op_for(first));
        }
        self.query.clear();
        self.notice = None;
        if self.op.kind() == Kind::Editor {
            let (op, fit): (Op, Vec<_>) = (self.op, paths.into_iter().filter(|path| accepts(self.op, path)).collect());
            self.editors.entry(op).or_insert_with(|| Editor::new(op)).open(ctx, &fit);
            return;
        }
        if self.op.kind() == Kind::Form {
            // El texto de un archivo, para pasarlo a PDF.
            match std::fs::read_to_string(first) {
                Ok(text) if text.len() <= SHOWN => {
                    let op = self.op;
                    self.forms.entry(op).or_insert_with(|| forms::defaults(op))[0] = text;
                }
                _ => {
                    self.notice = Some(format!(
                        "{}: {}",
                        tr("Too large, or not text", "Demasiado grande, o no es texto"),
                        files::name(first)
                    ))
                }
            }
            return;
        }
        if self.op.kind() == Kind::Text {
            // Al comparar, el segundo archivo va al segundo cuadro.
            paths.iter().take(if compares(self.op) { 2 } else { 1 }).for_each(|path| self.load(path));
            return;
        }
        for path in paths {
            if !accepts(self.op, &path) {
                self.notice =
                    Some(format!("{}: {}", tr("Not for this tool", "No sirve para esta herramienta"), files::name(&path)));
            } else if !self.files.contains(&path) {
                self.files.push(path);
            }
        }
    }

    fn load(&mut self, path: &Path) {
        let too_large = || {
            std::io::Error::other(tr(
                "too large to edit; use File hash or ZIP",
                "demasiado grande; usa el hash de archivos o ZIP",
            ))
        };
        let read = path.metadata().and_then(|about| if about.len() > LARGEST { Err(too_large()) } else { std::fs::read(path) });
        self.computed = None;
        if compares(self.op) && !(self.input.is_empty() && self.loaded.is_none()) {
            match read.map(String::from_utf8) {
                Ok(Ok(text)) if text.len() <= SHOWN => self.options.second = text,
                _ => {
                    self.notice = Some(format!(
                        "{}: {}",
                        tr("Too large, or not text", "Demasiado grande, o no es texto"),
                        files::name(path)
                    ))
                }
            }
            return;
        }
        match read.map(String::from_utf8) {
            Ok(Ok(text)) if text.len() <= SHOWN => {
                self.input = text;
                self.loaded = None;
            }
            Ok(Ok(text)) => self.loaded = Some((files::name(path), text.into_bytes())),
            Ok(Err(e)) => self.loaded = Some((files::name(path), e.into_bytes())),
            Err(e) => self.notice = Some(format!("{}: {e}", files::name(path))),
        }
    }

    fn start(&mut self, ctx: &egui::Context) {
        self.options.form = self.forms.get(&self.op).cloned().unwrap_or_else(|| forms::defaults(self.op));
        let (sender, lines) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        self.lines.clear();
        self.job = Some(Job { lines, stop: stop.clone() });
        let (op, inputs, options, ctx) = (self.op, self.files.clone(), self.options.clone(), ctx.clone());
        std::thread::spawn(move || {
            let report = |line| {
                let _ = sender.send(line);
                ctx.request_repaint();
            };
            // Un archivo dañado puede hacer fallar a una biblioteca; que no parezca que todo salió bien.
            let work = std::panic::AssertUnwindSafe(|| files::run(op, &inputs, &options, &stop, &report));
            if std::panic::catch_unwind(work).is_err() {
                let text = tr("Unexpected error with one of the files", "Error inesperado con uno de los archivos").into();
                report(Line { ok: false, text, saved: None });
            }
            drop(sender);
            ctx.request_repaint();
        });
    }

    fn progress(&mut self) {
        let Some(job) = &self.job else { return };
        loop {
            match job.lines.try_recv() {
                Ok(line) => self.lines.push(line),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => break,
            }
        }
        self.job = None;
    }

    fn header(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            let side = (36.0 * ui.pixels_per_point()).round() as u32;
            if self.logo.as_ref().is_none_or(|logo| logo.resolution()[0] != side as usize) {
                let picture = theme::picture(crate::glass::icon(&self.palette, false).as_bytes(), side);
                self.logo = Some(ui.ctx().load_texture("logo", picture, Default::default()));
            }
            if let Some(logo) = &self.logo {
                ui.add(Image::new((logo.id(), vec2(36.0, 36.0))));
            }
            ui.label(theme::title("naica", 21.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let color = if self.settings { self.palette.accent } else { self.palette.muted };
                let gear =
                    Button::new(RichText::new(Icon::Settings.unicode()).font(theme::icons(18.0)).color(color)).frame(false);
                let gear = ui.tap_on(true, gear).on_hover_text(tr("Settings", "Ajustes"));
                gear.widget_info(|| WidgetInfo::selected(Role::Button, true, self.settings, tr("Settings", "Ajustes")));
                if gear.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.settings = !self.settings;
                    self.query.clear();
                }
                ui.add_space(4.0);
                self.languages(ui);
                ui.add_space(12.0);
                // A la vista en cualquier herramienta: nadie debe olvidar que está grabando.
                if let Some(time) = self.recorder.time() {
                    let text =
                        RichText::new(format!("{} {time}", tr("Stop recording", "Dejar de grabar"))).color(self.palette.error);
                    if ui.tap(text).clicked() {
                        self.recorder.stop(ui.ctx());
                    }
                }
                let count = tools::count();
                let hint = if lang::spanish() {
                    format!("Busca entre {count} herramientas (Ctrl+K)")
                } else {
                    format!("Search {count} tools (Ctrl+K)")
                };
                let width = (ui.available_width() - 24.0).min(420.0);
                let edit =
                    TextEdit::singleline(&mut self.query).hint_text(hint).desired_width(width).margin(Margin::symmetric(12, 9));
                let search = ui.add(edit);
                search.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, tr("Search tools", "Buscar herramientas")));
                if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K)) {
                    search.request_focus();
                }
                if search.lost_focus()
                    && ui.input(|i| i.key_pressed(Key::Enter))
                    && !self.query.trim().is_empty()
                    && let Some(tool) = tools::search(&self.query).first()
                {
                    self.open_tool(tool);
                }
                if ui.input(|i| i.key_pressed(Key::Escape)) {
                    self.query.clear();
                }
            });
        });
    }

    fn languages(&mut self, ui: &mut Ui) {
        // De derecha a izquierda.
        for (spanish, name) in [(true, "Español"), (false, "English")] {
            let chosen = lang::spanish() == spanish;
            let color = if chosen { self.palette.accent } else { self.palette.muted };
            let button = ui.tap_on(true, Button::new(RichText::new(name).size(13.0).color(color)).frame(false));
            button.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, chosen, name));
            if button.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.config.spanish = spanish;
                self.store(ui.ctx());
            }
        }
    }

    /// Aplica los ajustes y los guarda.
    fn store(&mut self, ctx: &egui::Context) {
        lang::set(self.config.spanish);
        (self.computed, self.asked) = (None, None);
        let palette = theme::palette(ctx, self.config.stone, self.config.mode);
        if palette.accent != self.palette.accent {
            theme::install(ctx, &palette);
            (self.palette, self.logo) = (palette, None);
        }
        self.notice = config::save(&self.config).err().map(|e| e.to_string());
    }

    fn preferences(&mut self, ui: &mut Ui) {
        ui.label(theme::title(tr("Settings", "Ajustes"), 21.0));
        ui.add_space(6.0);
        let before = self.config.clone();
        let c = &mut self.config;
        egui::Grid::new("settings").num_columns(2).spacing(vec2(18.0, 14.0)).show(ui, |ui| {
            theme::caption(ui, tr("Colors", "Colores"));
            let stones: Vec<_> = Stone::ALL.iter().map(|&stone| (stone, stone.name())).collect();
            theme::choices(ui, "", &mut c.stone, &stones);
            ui.end_row();
            theme::caption(ui, tr("Light or dark", "Claro u oscuro"));
            let modes = [
                (Mode::System, tr("Like the desktop", "Como el escritorio")),
                (Mode::Light, tr("Light", "Claro")),
                (Mode::Dark, tr("Dark", "Oscuro")),
            ];
            theme::choices(ui, "", &mut c.mode, &modes);
            ui.end_row();
            theme::caption(ui, tr("Language", "Idioma"));
            theme::choices(ui, "", &mut c.spanish, &[(false, "English"), (true, "Español")]);
            ui.end_row();
        });
        if self.config != before {
            self.store(ui.ctx());
        }
        if let Some(notice) = &self.notice {
            ui.label(RichText::new(notice).color(self.palette.error));
        }
    }

    /// Las categorías, que se abren y se cierran, con sus herramientas debajo.
    fn sidebar(&mut self, ui: &mut Ui) {
        let reveal = self.reveal;
        let group = |panel: Panel| Panel::ALL.iter().find(|row| row.0 == panel).map(|row| row.2).expect("están todos");
        if reveal {
            // Al llegar a una herramienta, su categoría se abre.
            let open = self.config.open.get_or_insert_with(Vec::new);
            let current = group(self.op.panel());
            if !open.iter().any(|name| name == current) {
                open.push(current.into());
            }
        }
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let text = RichText::new(tr("Collapse all", "Contraer todo")).size(12.5).color(self.palette.accent);
                let button = ui.tap_on(true, Button::new(text).frame(false));
                if button.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.config.open = Some(Vec::new());
                    self.notice = config::save(&self.config).err().map(|e| e.to_string());
                }
            });
        });
        let mut last = "";
        let mut first = true;
        for (_, _, english, spanish, ..) in Panel::ALL {
            if english == last {
                continue;
            }
            last = english;
            let panels: Vec<_> = Panel::ALL.iter().filter(|row| row.2 == english).collect();
            let count: usize = panels.iter().map(|row| tools::of(row.0).len()).sum();
            let open = self.config.open.as_ref().is_some_and(|open| open.iter().any(|name| name == english));
            if !std::mem::take(&mut first) {
                let x = ui.max_rect().x_range().shrink(5.0);
                ui.painter().hline(x, ui.cursor().top() - 2.0, Stroke::new(1.0, self.palette.border));
            }
            if self.category(ui, tools::group_icon(english), tr(english, spanish), count, open) {
                let list = self.config.open.get_or_insert_with(Vec::new);
                if open {
                    list.retain(|name| name != english);
                } else {
                    list.push(english.into());
                }
                self.notice = config::save(&self.config).err().map(|e| e.to_string());
            }
            if !open {
                continue;
            }
            // Las herramientas, sangradas, con una guía a la altura del centro del icono de la categoría.
            let left = ui.max_rect().left();
            let rows = ui.horizontal(|ui| {
                ui.add_space(22.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (panel, icon, ..) in panels {
                        let selected = self.query.trim().is_empty() && !self.settings && self.op.panel() == *panel;
                        if self.row(ui, Some(*icon), panel.title(), "", selected, true) {
                            self.query.clear();
                            self.settings = false;
                            if self.op.panel() != *panel {
                                self.choose(tools::of(*panel)[0].op);
                            }
                        }
                    }
                });
            });
            let y = rows.response.rect.y_range().shrink(4.0);
            ui.painter().vline(left + 25.0, y, Stroke::new(1.0, self.palette.accent.gamma_multiply(0.3)));
            ui.add_space(6.0);
        }
        if reveal {
            self.reveal = false;
        }
    }

    /// El encabezado de una categoría: más alto, con el icono en una baldosa y una flecha que dice si está abierta.
    fn category(&self, ui: &mut Ui, icon: Icon, name: &str, count: usize, open: bool) -> bool {
        let p = &self.palette;
        let response = theme::spring(ui, |ui| {
            let (whole, response) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
            let rect = whole.shrink2(vec2(5.0, 2.0));
            if response.hovered() {
                ui.painter().rect_filled(rect, theme::INNER, p.inset);
            }
            let y = rect.center().y;
            let tile = Rect::from_center_size(pos2(rect.left() + 20.0, y), vec2(30.0, 30.0));
            ui.painter().rect_filled(tile, 9, p.accent_soft);
            ui.painter().text(
                tile.center() + vec2(0.0, 1.0),
                Align2::CENTER_CENTER,
                icon.unicode(),
                theme::icons(17.0),
                p.accent,
            );
            let chevron = if open { Icon::ChevronDown } else { Icon::ChevronRight };
            ui.painter().text(
                pos2(rect.right() - 12.0, y + 1.0),
                Align2::CENTER_CENTER,
                chevron.unicode(),
                theme::icons(15.0),
                p.muted,
            );
            let number = ui.painter().layout_no_wrap(count.to_string(), FontId::proportional(12.0), p.muted);
            let pill = Rect::from_min_size(
                pos2(rect.right() - 28.0 - number.size().x - 14.0, y - 10.0),
                vec2(number.size().x + 14.0, 20.0),
            );
            ui.painter().rect_filled(pill, 10, p.inset);
            ui.painter().galley(pill.center() - number.size() / 2.0, number, p.muted);
            let title = egui::WidgetText::from(theme::title(name, 15.0).color(p.text));
            let width = pill.left() - rect.left() - 50.0;
            let title = title.into_galley(ui, Some(egui::TextWrapMode::Truncate), width, egui::TextStyle::Body);
            ui.painter().galley(pos2(rect.left() + 44.0, y - title.size().y / 2.0), title, p.text);
            Response { rect, ..response }
        });
        let label = format!("{name}, {count}");
        response.widget_info(|| WidgetInfo::labeled(Role::DisclosureTriangle, true, &label));
        ui.ctx().accesskit_node_builder(response.id, |node| node.set_expanded(open));
        response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }

    /// Una línea con su icono, para elegir. La elegida va en el color de acento. `detail`, apagado a la derecha: dónde
    /// está. `nested`: una herramienta dentro de su categoría, más baja y con el icono más pequeño. Sin icono es una opción
    /// del menú de un panel: la elegida va más suave, para no competir con la de la barra lateral.
    fn row(&self, ui: &mut Ui, icon: Option<Icon>, name: &str, detail: &str, selected: bool, nested: bool) -> bool {
        let p = &self.palette;
        let (height, icon_size, text_size) = if nested { (34.0, 14.0, 13.5) } else { (38.0, 17.0, 14.5) };
        let response = theme::spring(ui, |ui| {
            // El hueco de los lados es para el aro del foco.
            let (whole, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
            let rect = whole.shrink2(vec2(5.0, 2.0));
            let strong = selected && icon.is_some();
            if selected {
                ui.painter().rect_filled(rect, theme::INNER, if strong { p.accent } else { p.accent_soft });
            } else if response.hovered() {
                ui.painter().rect_filled(rect, theme::INNER, p.inset);
            }
            let (faint, ink) = if strong { (p.on_accent, p.on_accent) } else { (p.muted, p.text) };
            let y = rect.center().y;
            let gap = if let Some(icon) = icon {
                let (at, gap) = if nested { (rect.left() + 15.0, 30.0) } else { (rect.left() + 20.0, 38.0) };
                let at = pos2(at, y + 1.5);
                ui.painter().text(at, Align2::CENTER_CENTER, icon.unicode(), theme::icons(icon_size), faint);
                gap
            } else {
                if selected {
                    let bar = Rect::from_center_size(pos2(rect.left() + 5.5, y), vec2(3.0, 16.0));
                    ui.painter().rect_filled(bar, 2, p.accent);
                }
                14.0
            };
            let mut room = rect.width() - gap - 8.0;
            if !detail.is_empty() {
                let detail = ui.painter().layout_no_wrap(detail.to_owned(), FontId::proportional(12.5), faint);
                room -= detail.size().x + 16.0;
                ui.painter().galley(pos2(rect.right() - 10.0 - detail.size().x, y - detail.size().y / 2.0), detail, faint);
            }
            let name = if selected { theme::title(name, text_size) } else { RichText::new(name).size(text_size) };
            let name = egui::WidgetText::from(name.color(ink));
            let name = name.into_galley(ui, Some(egui::TextWrapMode::Truncate), room.max(40.0), egui::TextStyle::Body);
            ui.painter().galley(pos2(rect.left() + gap, y - name.size().y / 2.0), name, ink);
            Response { rect, ..response }
        });
        let label = if detail.is_empty() { name.to_owned() } else { format!("{name}, {detail}") };
        response.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, &label));
        // Con el tabulador, la que recibe el foco tiene que verse.
        if selected && self.reveal || response.gained_focus() {
            response.scroll_to_me(None);
        }
        response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }

    fn results(&mut self, ui: &mut Ui) {
        let found = tools::search(&self.query);
        if found.is_empty() {
            ui.label(RichText::new(tr("Nothing with that name", "Nada con ese nombre")).color(self.palette.muted));
        }
        for tool in found {
            let icon = Panel::ALL.iter().find(|row| row.0 == tool.panel).map(|row| row.1).expect("están todos");
            // Un atajo dice qué herramienta abre: «Contador de palabras» es «Contar y analizar».
            let main = tools::name(tool.op);
            let detail = if main == tool.name() { tool.panel.path() } else { format!("{main} · {}", tool.panel.path()) };
            if self.row(ui, Some(icon), tool.name(), &detail, false, false) {
                self.open_tool(tool);
            }
        }
    }

    /// La herramienta y el menú de su panel: pestañas si hay pocas y una lista al lado si hay muchas. Lo que no cabe, en un
    /// desplegable.
    fn page(&mut self, ui: &mut Ui) {
        let panel = self.op.panel();
        let tools = tools::of(panel);
        let title = theme::title(panel.title(), 21.0);
        let longest = tools.iter().map(|tool| title_width(ui, tool.name(), 13.5));
        // Los márgenes de `row`: 5 a cada lado, 14 antes del nombre y 8 después.
        let width = (longest.fold(0.0, f32::max) + 34.0).ceil().clamp(150.0, 250.0);
        let many = tools.len() > TABS;
        // Por panel y no por herramienta: si no, el menú cambiaría de sitio al elegir.
        let least = if tools.iter().any(|tool| beside(tool.op)) { BESIDE_MENU_AND_RESULT } else { BESIDE_MENU };
        if !many || ui.available_width() - width - 24.0 < least {
            ScrollArea::vertical().id_salt("tool").auto_shrink(false).show(ui, |ui| {
                ui.label(title);
                // Las pestañas, los 2 entre una y otra y los 3 de margen a cada lado.
                let tabs = tools.iter().map(|tool| tab_width(ui, tool) + 2.0).sum::<f32>() + 4.0;
                if many || tabs > ui.available_width() {
                    self.dropdown(ui, &tools, width);
                } else if tools.len() > 1 {
                    self.chips(ui, &tools);
                }
                self.tool(ui);
            });
            return;
        }
        ui.label(title);
        let whole = ui.available_rect_before_wrap();
        let menu = Rect::from_min_size(whole.min, vec2(width, whole.height()));
        let body = Rect::from_min_max(pos2(menu.right() + 24.0, whole.top()), whole.max);
        ui.painter().vline(menu.right() + 12.0, whole.y_range(), Stroke::new(1.0, self.palette.border));
        // Cada lado con su barra: al bajar por un resultado largo, el menú sigue a la vista.
        ui.scope_builder(egui::UiBuilder::new().max_rect(menu), |ui| {
            let area = ScrollArea::vertical().id_salt(("menu", panel)).auto_shrink(false);
            area.show(ui, |ui| self.menu(ui, &tools));
        });
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            ScrollArea::vertical().id_salt("tool").auto_shrink(false).show(ui, |ui| self.tool(ui));
        });
    }

    /// Las herramientas de un panel, una por línea.
    fn menu(&mut self, ui: &mut Ui, tools: &[&'static Tool]) {
        ui.spacing_mut().item_spacing.y = 0.0;
        let id = ui.scope_id().with("shown");
        // Si se llega desde la búsqueda, la elegida puede quedar fuera de la vista.
        let moved = ui.data(|data| data.get_temp(id)) != Some(self.op);
        ui.data_mut(|data| data.insert_temp(id, self.op));
        for tool in tools {
            let selected = tool.op == self.op;
            let top = ui.cursor().top();
            let clicked = self.row(ui, None, tool.name(), "", selected, true);
            if selected && moved {
                ui.scroll_to_rect(Rect::from_x_y_ranges(ui.max_rect().x_range(), top..=ui.cursor().top()), None);
            }
            if clicked {
                self.choose(tool.op);
            }
        }
    }

    fn dropdown(&mut self, ui: &mut Ui, tools: &[&'static Tool], width: f32) {
        ui.horizontal(|ui| {
            let label = theme::caption(ui, tr("Tool", "Herramienta")).id;
            let shown = tools.iter().find(|tool| tool.op == self.op).map_or("", |tool| tool.name());
            let combo = ComboBox::from_id_salt(("menu", self.op.panel())).selected_text(theme::title(shown, 14.0));
            let combo = combo.width(width + 24.0).height(380.0).show_ui(ui, |ui| self.menu(ui, tools));
            combo.response.labelled_by(label);
        });
        ui.add_space(6.0);
    }

    /// Pestañas: una sola cápsula, y la elegida marcada como en la barra lateral.
    fn chips(&mut self, ui: &mut Ui, tools: &[&'static Tool]) {
        let p = self.palette.clone();
        Frame::new().fill(p.inset).corner_radius(theme::INNER + 3).inner_margin(3).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.spacing_mut().button_padding = vec2(TAB_PADDING, 4.0);
                let widgets = &mut ui.visuals_mut().widgets;
                for widget in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.active] {
                    widget.weak_bg_fill = p.inset;
                    widget.bg_stroke = Stroke::NONE;
                }
                for tool in tools {
                    let selected = tool.op == self.op;
                    // El ancho es siempre el de la negrita: al elegir, los nombres no se mueven.
                    let size = vec2(tab_width(ui, tool), 34.0);
                    let button = if selected {
                        Button::new(theme::title(tool.name(), 14.0).color(p.on_accent)).fill(p.accent)
                    } else {
                        // Con `frame(false)` egui no aplica `button_padding`: el marco se queda y solo se deja de pintar.
                        Button::new(RichText::new(tool.name()).size(14.0)).frame_when_inactive(false)
                    };
                    let response = ui.tap_on(true, button.min_size(size));
                    response.widget_info(|| WidgetInfo::selected(Role::Tab, true, selected, tool.name()));
                    if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.choose(tool.op);
                    }
                }
            });
        });
        ui.add_space(4.0);
    }

    fn options(&mut self, ui: &mut Ui) {
        let o = &mut self.options;
        let op = self.op;
        ui.horizontal_wrapped(|ui| match op {
            Op::Convert | Op::Modern => {
                let formats =
                    [(Format::Same, tr("Same", "El mismo")), (Format::Jpg, "JPG"), (Format::Png, "PNG"), (Format::WebP, "WebP")];
                let formats = if op == Op::Convert { &formats[..] } else { &formats[1..] };
                theme::choices(ui, tr("Format", "Formato"), &mut o.format, formats);
                ui.add_space(12.0);
                if o.format != Format::Png {
                    let label = theme::caption(ui, tr("Quality", "Calidad"));
                    ui.add(Slider::new(&mut o.quality, 10..=100)).labelled_by(label.id);
                }
            }
            Op::Extract | Op::Delete | Op::Duplicate => field(ui, tr("Pages", "Páginas"), &mut o.pages, "1-3, 5, 8-", 240.0),
            Op::Reorder => field(
                ui,
                tr("New order; the rest go last", "Orden nuevo; las demás van al final"),
                &mut o.pages,
                "3, 1, 2",
                240.0,
            ),
            Op::Split => {
                field(ui, tr("One PDF for each range", "Un PDF por cada rango"), &mut o.pages, "1-3, 4-6", 200.0);
                if o.pages.trim().is_empty() {
                    let label = theme::caption(ui, tr("or every", "o cada"));
                    ui.add(DragValue::new(&mut o.every).range(1..=10_000).suffix(tr(" pages", " páginas"))).labelled_by(label.id);
                }
            }
            Op::Rotate => {
                let angles =
                    [(90, tr("Right", "Derecha")), (180, tr("Half turn", "Media vuelta")), (270, tr("Left", "Izquierda"))];
                theme::choices(ui, tr("Turn", "Girar"), &mut o.angle, &angles);
                field(ui, tr("Pages", "Páginas"), &mut o.pages, tr("all", "todas"), 200.0);
            }
            Op::OddEven => {
                theme::choices(
                    ui,
                    tr("Keep", "Quedarse con"),
                    &mut o.even,
                    &[(false, tr("Odd", "Impares")), (true, tr("Even", "Pares"))],
                );
            }
            Op::Interleave => {
                ui.checkbox(
                    &mut o.backwards,
                    tr("The backs were scanned from last to first", "Los reversos se escanearon del último al primero"),
                );
            }
            Op::JsonFormat | Op::JsonSort => settings::indent(ui, o),
            Op::Hash => field(ui, tr("HMAC key", "Clave HMAC"), &mut o.key, tr("optional", "opcional"), 240.0),
            Op::FileHash => field(ui, tr("Expected hash", "Hash esperado"), &mut o.expected, tr("optional", "opcional"), 420.0),
            Op::Uuid => {
                let kinds = [(false, tr("v4 random", "v4 al azar")), (true, tr("v7 ordered by date", "v7 ordenados por fecha"))];
                theme::choices(ui, tr("Version", "Versión"), &mut o.v7, &kinds);
                let label = theme::caption(ui, tr("How many", "Cuántos"));
                ui.add(DragValue::new(&mut o.count).range(1..=1000)).labelled_by(label.id);
            }
            Op::NanoId => {
                let label = theme::caption(ui, tr("How many", "Cuántos"));
                ui.add(DragValue::new(&mut o.count).range(1..=1000)).labelled_by(label.id);
                let label = theme::caption(ui, tr("Length", "Largo"));
                ui.add(DragValue::new(&mut o.length).range(1..=256)).labelled_by(label.id);
                field(ui, tr("Characters", "Caracteres"), &mut o.alphabet, "", 300.0);
            }
            Op::Sort => {
                let ways = [
                    (SortBy::Alphabet, tr("Alphabetical", "Alfabético")),
                    (SortBy::Natural, tr("Numbers in order", "Números en orden")),
                    (SortBy::Length, tr("By length", "Por largo")),
                ];
                theme::choices(ui, tr("Order", "Orden"), &mut o.sort_by, &ways);
                ui.checkbox(&mut o.descending, tr("Descending", "Descendente"));
            }
            Op::Clean | Op::Dedupe => {
                ui.checkbox(&mut o.ignore_case, tr("Ignore case", "Ignorar mayúsculas"));
            }
            Op::Numbers => {
                theme::choices(ui, "", &mut o.remove, &[(false, tr("Add", "Poner")), (true, tr("Remove", "Quitar"))]);
            }
            Op::Replace => {
                field(ui, tr("Find", "Buscar"), &mut o.find, "", 180.0);
                field(ui, tr("Replace with", "Reemplazar por"), &mut o.replace, "", 180.0);
                ui.checkbox(&mut o.ignore_case, tr("Ignore case", "Ignorar mayúsculas"));
                ui.checkbox(&mut o.regex, tr("Regular expression", "Expresión regular"));
            }
            Op::ZipExtract | Op::ZipList => {
                field(ui, tr("Only names with", "Solo nombres con"), &mut o.filter, tr("all", "todos"), 200.0);
            }
            Op::Rename => {
                field(ui, tr("New name", "Nombre nuevo"), &mut o.pattern, "{name}-{n}", 160.0);
                field(ui, tr("Find", "Buscar"), &mut o.find, "", 120.0);
                field(ui, tr("Replace with", "Reemplazar por"), &mut o.replace, "", 120.0);
            }
            _ => settings::show(ui, op, o, &self.columns, &self.palette),
        });
        if matches!(op, Op::Convert | Op::Modern) {
            ui.horizontal_wrapped(|ui| {
                let before = match o.resize {
                    Resize::No => 0,
                    Resize::Percent(_) => 1,
                    Resize::Fit(..) => 2,
                };
                let mut kind = before;
                let kinds = [
                    (0, tr("Unchanged", "Sin cambios")),
                    (1, tr("Percentage", "Porcentaje")),
                    (2, tr("Fit inside", "Encajar en")),
                ];
                theme::choices(ui, tr("Size", "Tamaño"), &mut kind, &kinds);
                if kind != before {
                    o.resize = [Resize::No, Resize::Percent(50), Resize::Fit(1920, 1920)][kind];
                }
                match &mut o.resize {
                    Resize::No => {}
                    Resize::Percent(percent) => {
                        ui.add(DragValue::new(percent).range(1..=400).suffix(" %"));
                    }
                    Resize::Fit(width, height) => {
                        ui.add(DragValue::new(width).range(1..=20_000)).on_hover_text(tr("Width", "Ancho"));
                        ui.label("×");
                        ui.add(DragValue::new(height).range(1..=20_000).suffix(" px")).on_hover_text(tr("Height", "Alto"));
                    }
                }
            });
        }
    }

    fn pick(&mut self, ctx: &egui::Context, folder: bool) {
        let dialog = files::dialog(self.op.extensions());
        let paths = if folder { dialog.pick_folder().map(|path| vec![path]) } else { dialog.pick_files() };
        self.receive(ctx, paths.unwrap_or_default());
    }

    fn files_body(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.tap(tr("Add files…", "Añadir archivos…")).clicked() {
                self.pick(ui.ctx(), false);
            }
            if self.op.takes_folders() && ui.tap(tr("Add folder…", "Añadir carpeta…")).clicked() {
                self.pick(ui.ctx(), true);
            }
            if !self.files.is_empty() && ui.tap(tr("Clear list", "Vaciar lista")).clicked() {
                self.files.clear();
            }
        });
        if self.files.is_empty() {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 120.0), Sense::hover());
            theme::card(ui.painter(), rect, &self.palette);
            let hint = tr("Drop your files here", "Suelta aquí tus archivos");
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, hint, FontId::proportional(16.0), self.palette.muted);
        } else {
            self.list(ui);
        }
        let mut values = self.forms.remove(&self.op).unwrap_or_else(|| forms::defaults(self.op));
        if self.op.kind() == Kind::Files {
            settings::form(ui, self.op, &mut values, false);
        }
        self.forms.insert(self.op, values);
        if !(self.op.kind() == Kind::Picture && self.op.only_shows()) {
            self.actions(ui);
        }
        self.report(ui);
        if self.op.kind() == Kind::Picture {
            self.bench(ui);
        }
    }

    fn bench(&mut self, ui: &mut Ui) {
        let op = self.op;
        let mut values = self.forms.remove(&op).unwrap_or_else(|| forms::defaults(op));
        if self.bench.update(ui.ctx(), op, &values, &self.files) {
            self.output = match self.bench.answer.as_deref() {
                Some(Ok(Answer::Text(text, _))) => Ok(text.clone().into_bytes()),
                _ => Ok(Vec::new()),
            };
        }
        let mut bench = std::mem::take(&mut self.bench);
        let mut results = |ui: &mut Ui, values: &mut [String]| {
            match bench.answer.as_deref() {
                // Todavía no se ha marcado nada: es una indicación, no un fallo.
                Some(Err(e)) if op.has_areas() && values[0].trim().is_empty() => {
                    ui.label(RichText::new(e).color(self.palette.muted));
                }
                Some(Err(e)) => drop(ui.label(RichText::new(e).color(self.palette.error))),
                Some(Ok(Answer::Rows(rows))) => self.rows(ui, rows),
                // Partir las líneas rompería el dibujo: la letra se encoge hasta que caben.
                Some(Ok(Answer::Text(text, _))) if op == Op::AsciiArt => {
                    if self.primary(ui, tr("Copy", "Copiar"), true) {
                        ui.ctx().copy_text(text.clone());
                    }
                    let longest = text.lines().map(str::len).max().unwrap_or(1).max(1);
                    let size = (ui.available_width() / longest as f32 / 0.61).min(13.0);
                    let text = RichText::new(text).monospace().size(size).line_height(Some(size * 1.2));
                    ui.add(Label::new(text).extend());
                }
                Some(Ok(Answer::Text(..))) => {
                    let height = (ui.available_height() - 60.0).max(280.0);
                    self.output_box(ui, height);
                }
                _ => {}
            }
            bench.show(ui, op, values, &self.palette);
        };
        if op == Op::PdfOrganize {
            settings::form(ui, op, &mut values, false);
            results(ui, &mut values);
        } else if forms::fields(op).is_empty() {
            results(ui, &mut values);
        } else {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(230.0);
                    settings::form(ui, op, &mut values, true);
                });
                ui.add_space(8.0);
                ui.vertical(|ui| results(ui, &mut values));
            });
        }
        self.bench = bench;
        self.forms.insert(op, values);
    }

    fn list(&mut self, ui: &mut Ui) {
        let mut change = None;
        let total = self.files.len();
        let ordered = self.op.uses_all() || matches!(self.op, Op::Merge | Op::Interleave | Op::Rename);
        // La que se ve en la mesa, si no se usan todas.
        let choose = self.op.kind() == Kind::Picture && !self.op.uses_all() && total > 1;
        self.panel_frame().show(ui, |ui| {
            let height = 34.0;
            ScrollArea::vertical()
                .id_salt("files")
                .max_height(if self.op.kind() == Kind::Picture { 110.0 } else { 200.0 })
                .show_rows(ui, height, total, |ui, rows| {
                    for i in rows {
                        let path = &self.files[i];
                        ui.horizontal(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if icon_button(ui, Icon::X, tr("Remove from the list", "Quitar de la lista")).clicked() {
                                    change = Some((i, None));
                                }
                                if ordered {
                                    if icon_button(ui, Icon::ArrowDown, tr("Move down", "Bajar")).clicked() && i + 1 < total {
                                        change = Some((i, Some(i + 1)));
                                    }
                                    if icon_button(ui, Icon::ArrowUp, tr("Move up", "Subir")).clicked() && i > 0 {
                                        change = Some((i, Some(i - 1)));
                                    }
                                }
                                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                    let mut name = files::name(path);
                                    if self.op == Op::Rename {
                                        name += &format!("  >  {}", files::new_name(path, i, total, &self.options));
                                    }
                                    let full = path.display().to_string();
                                    if !choose {
                                        ui.add(Label::new(name).truncate()).on_hover_text(full);
                                    } else if ui
                                        .add(Button::selectable(self.bench.chosen == i, name).truncate())
                                        .on_hover_text(full)
                                        .clicked()
                                    {
                                        self.bench.chosen = i;
                                    }
                                });
                            });
                        });
                    }
                });
        });
        match change {
            Some((i, Some(other))) => self.files.swap(i, other),
            Some((i, None)) => {
                self.files.remove(i);
            }
            None => {}
        }
    }

    fn panel_frame(&self) -> Frame {
        Frame::new()
            .fill(self.palette.field)
            .stroke(Stroke::new(1.0, self.palette.border))
            .corner_radius(12)
            .inner_margin(Margin::same(12))
    }

    fn primary(&self, ui: &mut Ui, label: &str, enabled: bool) -> bool {
        let text = theme::title(label, 14.0).color(if enabled { self.palette.on_accent } else { self.palette.muted });
        let fill = if enabled { self.palette.accent } else { self.palette.inset };
        ui.tap_on(enabled, Button::new(text).fill(fill)).clicked()
    }

    fn actions(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            if let Some(job) = &self.job {
                ui.spinner();
                let done = crate::media::PROGRESS.load(Relaxed);
                if done > 0 {
                    ui.label(format!("{} %", done / 10));
                    ui.ctx().request_repaint_after(Duration::from_millis(250));
                }
                if ui.tap(tr("Stop", "Detener")).clicked() {
                    job.stop.store(true, Relaxed);
                }
                return;
            }
            let label = match self.op {
                Op::ViewMetadata | Op::ZipList | Op::FontInspect | Op::InspectFile | Op::Hex => tr("Show", "Ver"),
                Op::PdfPictures | Op::PdfAttachments => tr("Extract", "Extraer"),
                Op::PdfCompress | Op::VideoCompress => tr("Compress", "Comprimir"),
                Op::Count => tr("Count", "Contar"),
                Op::FileHash | Op::FolderSizes | Op::FolderTypes => tr("Calculate", "Calcular"),
                Op::Duplicates => tr("Search", "Buscar"),
                Op::Compare => tr("Compare", "Comparar"),
                Op::QrScan => tr("Read", "Leer"),
                Op::EncryptFile => tr("Encrypt", "Cifrar"),
                Op::DecryptFile => tr("Decrypt", "Descifrar"),
                Op::Rename => tr("Save renamed copies", "Guardar copias renombradas"),
                _ => tr("Save", "Guardar"),
            };
            if self.primary(ui, label, !self.files.is_empty()) {
                self.start(ui.ctx());
            }
            if self.op.only_shows() {
                return;
            }
            self.place(ui);
        });
    }

    /// Dónde se guarda, y cómo cambiarlo.
    fn place(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let usual = if self.op.kind() == Kind::Record {
                tr("in your own folders", "en tus carpetas de siempre")
            } else {
                tr("next to the original", "junto al original")
            };
            theme::caption(ui, tr("Save to", "Guardar en"));
            let place = self.options.folder.as_ref().map_or(usual.into(), |f| f.display().to_string());
            ui.label(RichText::new(place).size(13.0));
            if ui.tap(tr("Change folder…", "Cambiar carpeta…")).clicked()
                && let Some(folder) = rfd::FileDialog::new().pick_folder()
            {
                self.options.folder = Some(folder);
            }
            if self.options.folder.is_some() && icon_button(ui, Icon::X, &format!("{}: {usual}", tr("Save", "Guardar"))).clicked()
            {
                self.options.folder = None;
            }
        });
    }

    fn report(&self, ui: &mut Ui) {
        if self.lines.is_empty() {
            return;
        }
        self.panel_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ScrollArea::vertical().id_salt("report").max_height(ui.available_height().max(160.0)).show(ui, |ui| {
                for line in &self.lines {
                    ui.horizontal_top(|ui| {
                        let (icon, color) =
                            if line.ok { (Icon::Check, self.palette.accent) } else { (Icon::X, self.palette.error) };
                        ui.label(RichText::new(icon.unicode()).font(theme::icons(15.0)).color(color));
                        if let Some(path) = &line.saved {
                            let folder = if path.is_dir() { path } else { path.parent().unwrap_or(path) };
                            if icon_button(ui, Icon::FolderOpen, tr("Open folder", "Abrir carpeta")).clicked() {
                                open(folder);
                            }
                        }
                        let text = RichText::new(shorten(&line.text)).color(if line.ok {
                            self.palette.text
                        } else {
                            self.palette.error
                        });
                        // Las columnas de bytes y tamaños solo cuadran con letra de ancho fijo.
                        let text = if self.op.panel() == Panel::Inside { text.monospace() } else { text };
                        ui.add(Label::new(text).wrap());
                    });
                }
            });
        });
    }

    fn text_body(&mut self, ui: &mut Ui) {
        let mut height = ((ui.available_height() - 110.0) / 2.0).max(110.0);
        if self.op.works_empty()
            || matches!(self.op.panel(), Panel::Url | Panel::Network | Panel::Reference | Panel::Git | Panel::System)
        {
            // Entrada de unas líneas; el sitio es para el resultado.
            height = 90.0;
        }
        if matches!(self.op, Op::CsvTable | Op::CsvChart) {
            height = 110.0;
        }
        if self.op.kind() == Kind::Generator {
            if self.primary(ui, tr("Generate", "Generar"), true) {
                self.output = text::generate(self.op, &self.options).map(String::into_bytes);
                self.view = View::Text;
            }
        } else {
            if compares(self.op) {
                ui.columns(2, |sides| {
                    self.input_box(&mut sides[0], height);
                    let hint = tr("The second one", "El segundo");
                    ScrollArea::vertical().id_salt("second").max_height(height).show(&mut sides[1], |ui| {
                        let edit = TextEdit::multiline(&mut self.options.second).code_editor().lock_focus(false).hint_text(hint);
                        let edit = ui.add_sized([ui.available_width(), height], edit.margin(Margin::same(10)));
                        edit.widget_info(|| WidgetInfo::labeled(Role::MultilineTextInput, true, hint));
                    });
                });
            } else {
                self.input_box(ui, height);
            }
            // Se calcula solo, y solo cuando algo cambia.
            let now = Some((self.op, self.options.clone()));
            if self.computed != now {
                let input = self.loaded.as_ref().map_or(self.input.as_bytes(), |(_, bytes)| bytes);
                let nothing = input.is_empty() && !self.op.works_empty();
                self.output = if nothing { Ok(Vec::new()) } else { text::run(self.op, input, &self.options) };
                let shown = self.output.as_ref().ok().and_then(|bytes| std::str::from_utf8(bytes).ok()).unwrap_or("");
                self.view = View::new(self.op, shown, &self.options);
                let is_csv = self.op.panel() == Panel::Csv;
                self.columns = if is_csv { data::columns(&String::from_utf8_lossy(input), &self.options) } else { Vec::new() };
                self.computed = now;
            }
        }
        let height = height.max(ui.available_height() - 60.0);
        self.output_box(ui, height);
    }

    fn input_box(&mut self, ui: &mut Ui, height: f32) {
        if let Some((name, bytes)) = &self.loaded {
            let text = format!("{name} · {}", files::size(bytes.len() as u64));
            let mut close = false;
            self.panel_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(text);
                    close = icon_button(ui, Icon::X, tr("Close the file", "Cerrar el archivo")).clicked();
                });
            });
            if close {
                self.loaded = None;
                self.computed = None;
            }
        } else {
            let hint = settings::hint(self.op);
            ScrollArea::vertical().id_salt("input").max_height(height).show(ui, |ui| {
                let edit = TextEdit::multiline(&mut self.input).code_editor().lock_focus(false).hint_text(hint);
                let edit = ui.add_sized([ui.available_width(), height], edit.margin(Margin::same(10)));
                edit.widget_info(|| WidgetInfo::labeled(Role::MultilineTextInput, true, tr("Input", "Entrada")));
                if edit.changed() {
                    self.computed = None;
                }
            });
        }
    }

    fn output_box(&mut self, ui: &mut Ui, height: f32) {
        let output = std::mem::replace(&mut self.output, Ok(Vec::new()));
        self.show_output(ui, &output, height);
        self.output = output;
    }

    fn show_output(&mut self, ui: &mut Ui, output: &Result<Vec<u8>, String>, height: f32) {
        let bytes = match output {
            Err(e) => {
                ui.label(RichText::new(e).color(self.palette.error));
                return;
            }
            Ok(bytes) if bytes.is_empty() => return,
            Ok(bytes) => bytes,
        };
        let text = std::str::from_utf8(bytes).ok();
        let mut back = None;
        ui.horizontal_wrapped(|ui| {
            if let Some(text) = text {
                if self.primary(ui, tr("Copy", "Copiar"), true) {
                    ui.ctx().copy_text(text.into());
                }
                if self.op.kind() == Kind::Text
                    && text.len() <= SHOWN
                    && ui.tap(tr("Use as input", "Usar como entrada")).clicked()
                {
                    back = Some(text.to_owned());
                }
            }
            if self.op == Op::Shuffle && ui.tap(tr("Shuffle again", "Mezclar otra vez")).clicked() {
                self.computed = None;
            }
            if ui.tap(tr("Save as…", "Guardar como…")).clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .set_file_name(match text {
                        Some(_) if self.op == Op::Playground => "naica.html",
                        Some(_) => "naica.txt",
                        None => "naica.bin",
                    })
                    .save_file()
            {
                self.notice = std::fs::write(&path, bytes).err().map(|e| e.to_string());
            }
        });
        if let (Some(text), false) = (text, matches!(self.view, View::Text)) {
            self.view.show(ui, text, &mut self.options, &self.palette, height);
            self.put_back(back);
            return;
        }
        let shown = match text {
            Some(text) => shorten(text),
            None => format!(
                "{}: {}",
                tr("Not text; save it to open it", "No es texto; guárdalo para abrirlo"),
                files::size(bytes.len() as u64)
            ),
        };
        ScrollArea::vertical().id_salt("output").max_height(height).show(ui, |ui| {
            let mut shown = shown.as_str();
            let edit = TextEdit::multiline(&mut shown).code_editor().lock_focus(false).margin(Margin::same(10));
            let edit = ui.add_sized([ui.available_width(), height], edit);
            edit.widget_info(|| WidgetInfo::labeled(Role::MultilineTextInput, true, tr("Result", "Resultado")));
        });
        self.put_back(back);
    }

    fn put_back(&mut self, text: Option<String>) {
        if let Some(text) = text {
            self.input = text;
            self.loaded = None;
            self.computed = None;
        }
    }

    fn form_body(&mut self, ui: &mut Ui) {
        let (op, key) = (self.op, forms::key(self.op));
        let mut values = self.forms.remove(&key).unwrap_or_else(|| forms::defaults(op));
        if beside(op) {
            ui.columns(2, |sides| {
                settings::form(&mut sides[0], op, &mut values, true);
                if op.on_demand() {
                    self.ask(&mut sides[1], &values);
                } else {
                    self.calculate(&sides[1], &values);
                }
                self.show_answer(&mut sides[1]);
            });
        } else {
            settings::form(ui, op, &mut values, false);
            if op.on_demand() {
                self.ask(ui, &values);
            } else {
                self.calculate(ui, &values);
            }
            self.show_answer(ui);
        }
        self.forms.insert(key, values);
    }

    fn sound_body(&mut self, ui: &mut Ui) {
        let op = self.op;
        let mut values = self.forms.remove(&op).unwrap_or_else(|| forms::defaults(op));
        settings::form(ui, op, &mut values, false);
        let made = sound::wave(&Form { op, values: &values });
        let playing = self.player.playing();
        ui.horizontal(|ui| {
            if playing {
                ui.ctx().request_repaint_after(Duration::from_millis(200));
                if self.primary(ui, tr("Silence", "Callar"), true) {
                    self.player.stop();
                    return;
                }
            }
            let ready = made.is_ok();
            // Con otros ajustes, vuelve a empezar; mientras se arrastra una barra, espera.
            let changed = playing && self.played != values && !ui.input(|i| i.pointer.any_down());
            if !playing && self.primary(ui, tr("Listen", "Escuchar"), ready) || changed && ready {
                if let Ok(wave) = sound::wave(&Form { op, values: &values }) {
                    self.notice = self.player.play_wave(wave).err();
                }
                self.played = values.clone();
            }
            if ui.tap_on(ready, Button::new(tr("Save WAV…", "Guardar WAV…"))).clicked() {
                self.save_as("wav", || sound::wave(&Form { op, values: &values }).map(sound::wav));
            }
        });
        if let Err(e) = made {
            ui.label(RichText::new(e).color(self.palette.error));
        }
        self.forms.insert(op, values);
    }

    /// Lo que se calcula solo, cada vez que algo cambia.
    fn calculate(&mut self, ui: &Ui, values: &[String]) {
        let pixels = (ui.available_width() * ui.ctx().pixels_per_point()).max(1.0) as u32;
        let now = Some((self.op, values.to_vec(), pixels));
        if self.op.ticks() {
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        } else if self.asked == now {
            return;
        }
        self.asked = now;
        // Sin haber escrito nada todavía, un error sobraría.
        let untouched = forms::fields(self.op)[0].value.is_empty() && *values == forms::defaults(self.op);
        let empty = untouched && !matches!(self.op.panel(), Panel::Dates | Panel::Papers);
        let answer = (!empty).then(|| forms::run(&Form { op: self.op, values }));
        self.answered(ui.ctx(), answer, pixels);
    }

    fn answered(&mut self, ctx: &egui::Context, answer: Option<Result<Answer, String>>, pixels: u32) {
        self.output = Ok(Vec::new());
        self.pictures.clear();
        let pages = match &answer {
            Some(Ok(Answer::Picture(svg) | Answer::Css(_, svg))) => std::slice::from_ref(svg),
            Some(Ok(Answer::Pages(pages))) => pages,
            _ => &[],
        };
        let mut failed = None;
        for svg in pages.iter().take(PREVIEW) {
            match draw::to_width(svg, pixels) {
                Ok(picture) => self.pictures.push(ctx.load_texture("page", color_image(&picture), TextureOptions::LINEAR)),
                Err(e) => failed = Some(Err(e)),
            }
        }
        if let Some(Ok(Answer::Pdf { pages, .. })) = &answer {
            let draw = |page| ctx.load_texture("page", color_image(page), SMOOTH);
            self.pictures = pages.iter().map(draw).collect();
        }
        if let Some(Ok(Answer::Text(text, _) | Answer::Css(text, _))) = &answer {
            self.output = Ok(text.clone().into_bytes());
        }
        self.answer = failed.or(answer);
    }

    /// Lo que tarda o sale al azar espera a que se pulse el botón, y se hace aparte para no parar la ventana.
    fn ask(&mut self, ui: &mut Ui, values: &[String]) {
        if let Some(waiting) = &self.waiting {
            let answer = match waiting.try_recv() {
                Ok(answer) => answer,
                Err(TryRecvError::Empty) => {
                    ui.spinner();
                    if self.op == Op::Latex {
                        if ui.tap(tr("Stop", "Detener")).clicked() {
                            office::STOP.store(true, Relaxed);
                        }
                        ui.label(
                            RichText::new(tr(
                                "The first time, tectonic downloads what it needs and may take several minutes.",
                                "La primera vez, tectonic descarga lo que necesita y puede tardar varios minutos.",
                            ))
                            .color(self.palette.muted),
                        );
                    }
                    return;
                }
                Err(TryRecvError::Disconnected) => Err(tr("Unexpected error", "Error inesperado").into()),
            };
            self.waiting = None;
            self.answered(ui.ctx(), Some(answer), 1);
        }
        let label = match self.op {
            Op::EncryptText => tr("Encrypt", "Cifrar"),
            Op::DecryptText => tr("Decrypt", "Descifrar"),
            Op::Picker => tr("Pick", "Elegir"),
            Op::Dice => tr("Roll", "Tirar"),
            Op::Latex => tr("Create the PDF", "Crear el PDF"),
            _ => tr("Generate", "Generar"),
        };
        if self.primary(ui, label, true) {
            let (sender, waiting) = channel();
            let (op, values, ctx) = (self.op, values.to_vec(), ui.ctx().clone());
            office::STOP.store(false, Relaxed);
            self.waiting = Some(waiting);
            std::thread::spawn(move || {
                let _ = sender.send(forms::run(&Form { op, values: &values }));
                drop(sender);
                ctx.request_repaint();
            });
        }
    }

    fn show_answer(&mut self, ui: &mut Ui) {
        let Some(answer) = self.answer.take() else { return };
        let op = self.op;
        match &answer {
            Err(e) => drop(ui.label(RichText::new(e).color(self.palette.error))),
            Ok(Answer::Rows(rows)) => self.rows(ui, rows),
            Ok(Answer::Text(_, note)) => {
                if !note.is_empty() {
                    ui.label(RichText::new(note).color(self.palette.muted));
                }
                if op == Op::Playground {
                    self.open_page(ui);
                }
                let height = (ui.available_height() - 60.0).max(160.0);
                self.output_box(ui, height);
            }
            Ok(Answer::Picture(svg)) => {
                ui.horizontal_wrapped(|ui| {
                    // Grande, para imprimirlo; en SVG no pierde nunca.
                    if self.primary(ui, tr("Save PNG…", "Guardar PNG…"), true) {
                        self.save_as("png", || draw::png(&draw::enlarged(svg, least(op))?));
                    }
                    if op == Op::TextFavicon && ui.tap(tr("Save ICO…", "Guardar ICO…")).clicked() {
                        self.save_as("ico", || studio::ico(&draw::exact(svg)?, &[16, 32, 48, 256]));
                    }
                    if ui.tap(tr("Save SVG…", "Guardar SVG…")).clicked() {
                        self.save_as("svg", || Ok(svg.clone().into_bytes()));
                    }
                    if ui.tap(tr("Copy image", "Copiar imagen")).clicked() {
                        match draw::enlarged(svg, least(op)) {
                            Ok(picture) => ui.ctx().copy_image(color_image(&picture)),
                            Err(e) => self.notice = Some(e),
                        }
                    }
                });
                self.preview(ui);
            }
            Ok(Answer::Css(..)) => {
                self.preview(ui);
                self.output_box(ui, 170.0);
            }
            // Estas salen en la mesa de trabajo.
            Ok(Answer::Image(_) | Answer::Files(..)) => {}
            Ok(Answer::Pdf { bytes, pages, total }) => {
                if ui.tap(tr("Save PDF…", "Guardar PDF…")).clicked() {
                    self.save_as("pdf", || Ok(bytes.to_vec()));
                }
                self.preview(ui);
                if *total > pages.len() {
                    ui.label(tr("The PDF has more pages.", "El PDF tiene más páginas."));
                }
            }
            Ok(Answer::Pages(pages)) => {
                ui.horizontal_wrapped(|ui| {
                    if self.primary(ui, tr("Save PDF…", "Guardar PDF…"), true) {
                        self.save_as("pdf", || draw::pdf(pages));
                    }
                    if pages.len() > 1 {
                        ui.label(format!("{} {}", pages.len(), tr("pages", "páginas")));
                    }
                });
                self.preview(ui);
                if pages.len() > PREVIEW {
                    ui.label(tr("The PDF has more pages.", "El PDF tiene más páginas."));
                }
            }
        }
        self.answer = Some(answer);
    }

    fn computer_body(&mut self, ui: &mut Ui) {
        if self.answer.is_none() {
            let scale = ui.ctx().pixels_per_point();
            let screen = ui.input(|i| i.viewport().monitor_size).map(|size| (size.x * scale, size.y * scale));
            self.answer = Some(Ok(Answer::Rows(crate::computer::rows(screen, scale))));
        }
        self.show_answer(ui);
    }

    /// El mismo archivo mientras la ventana esté abierta: en el navegador basta con recargar.
    fn open_page(&mut self, ui: &mut Ui) {
        if ui.tap(tr("Open in the browser", "Abrir en el navegador")).clicked() {
            let html = self.output.clone().unwrap_or_default();
            let made = match self.page.clone().filter(|path| path.exists()) {
                Some(path) => std::fs::write(&path, html).map(|()| path).map_err(|e| e.to_string()),
                None => files::fresh(&crate::record::home(self.op), "naica-playground", ".html", |path| {
                    std::fs::File::create_new(path)
                })
                .and_then(|(mut file, path)| {
                    std::io::Write::write_all(&mut file, &html).map(|()| path).map_err(|e| e.to_string())
                }),
            };
            match made {
                Ok(path) => {
                    open(&path);
                    self.page = Some(path);
                }
                Err(e) => self.notice = Some(e),
            }
        }
        if let Some(path) = &self.page {
            ui.label(RichText::new(path.display().to_string()).size(13.0).color(self.palette.muted));
        }
    }

    fn preview(&self, ui: &mut Ui) {
        for picture in &self.pictures {
            ui.add(Image::from_texture(picture).max_width(ui.available_width()));
        }
    }

    fn save_as(&mut self, extension: &str, bytes: impl FnOnce() -> Result<Vec<u8>, String>) {
        let name = format!("{}.{extension}", text::slug(tools::name(self.op)));
        if let Some(path) = rfd::FileDialog::new().set_file_name(name).save_file() {
            self.notice = bytes().and_then(|bytes| std::fs::write(&path, bytes).map_err(|e| e.to_string())).err();
        }
    }

    /// El primer resultado, en grande; los demás, debajo.
    fn rows(&mut self, ui: &mut Ui, rows: &[(String, String)]) {
        let (muted, accent) = (self.palette.muted, self.palette.accent);
        self.panel_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            for (i, (name, value)) in rows.iter().enumerate() {
                // Un color se enseña; si es el nombre de la fila, es también lo que se copia.
                let named = name.starts_with('#');
                let color = [name, value].into_iter().find(|text| text.len() == 7).and_then(|text| Color32::from_hex(text).ok());
                let long = value.contains('\n') || value.len() > 80;
                ui.horizontal(|ui| {
                    if icon_button(ui, Icon::Copy, &format!("{}: {name}", tr("Copy", "Copiar"))).clicked() {
                        ui.ctx().copy_text(if named { name.clone() } else { value.clone() });
                    }
                    if self.op == Op::KeyPair && long && ui.tap(tr("Save as…", "Guardar como…")).clicked() {
                        let file = if i == 0 { "naica-key" } else { "naica-key.pub" };
                        if let Some(path) = rfd::FileDialog::new().set_file_name(file).save_file() {
                            self.notice = files::write_private(&path, value.as_bytes()).err().map(|e| e.to_string());
                        }
                    }
                    if let Some(color) = color {
                        let (rect, _) = ui.allocate_exact_size(vec2(44.0, 26.0), Sense::hover());
                        ui.painter().rect_filled(rect, 6, color);
                    }
                    ui.label(RichText::new(name).color(muted));
                    if !long {
                        let value = RichText::new(value);
                        let big = i == 0 && !named;
                        ui.add(Label::new(if big { value.size(24.0).color(accent) } else { value }).wrap());
                    }
                });
                if long {
                    ui.add(Label::new(RichText::new(value).monospace().size(12.5)).wrap());
                }
            }
        });
    }

    // shortcut: egui no distingue izquierda de derecha ni ve las teclas que se queda el sistema (Impr Pant, multimedia);
    // si hiciera falta, leerlas de winit.
    fn keyboard_body(&mut self, ui: &mut Ui) {
        ui.input(|i| {
            for event in &i.events {
                if let egui::Event::Key { key, physical_key, pressed: true, .. } = event {
                    self.last_key = physical_key.filter(|other| other != key).map_or(key.name().into(), |other| {
                        format!(
                            "{} ({}: {})",
                            key.name(),
                            tr("its place on the keyboard", "su sitio en el teclado"),
                            other.name()
                        )
                    });
                    self.keys.insert(key.name().into());
                }
            }
            for (on, name) in [(i.modifiers.shift, "Shift"), (i.modifiers.ctrl, "Ctrl"), (i.modifiers.alt, "Alt")] {
                if on {
                    self.keys.insert(name.into());
                }
            }
        });
        let held = ui.input(|i| i.keys_down.iter().map(|key| key.name()).collect::<Vec<_>>().join(" + "));
        self.panel_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(format!("{}: {}", tr("Last", "Última"), self.last_key));
            ui.label(format!("{}: {held}", tr("Held down now", "Pulsadas ahora")));
            ui.label(format!("{}: {}", tr("They work", "Funcionan"), self.keys.len()));
            ui.horizontal_wrapped(|ui| {
                self.keys.iter().for_each(|key| drop(ui.label(RichText::new(key).monospace().color(self.palette.accent))))
            });
        });
        if !self.keys.is_empty() && ui.tap(tr("Start over", "Empezar de nuevo")).clicked() {
            self.keys.clear();
            self.last_key.clear();
        }
    }

    fn note(&self) -> &'static str {
        match self.op {
            Op::StripMetadata => tr(
                "Removes camera, date and location without losing quality. It keeps only the color profile and the rotation.",
                "Quita cámara, fecha y ubicación sin perder calidad. Conserva solo el perfil de color y el giro.",
            ),
            Op::Merge => tr(
                "They are joined in this order. Bookmarks are not kept.",
                "Se unen en este orden. Los marcadores no se conservan.",
            ),
            Op::Extract | Op::Delete | Op::Split | Op::OddEven => tr(
                "The result does not keep bookmarks, and form fields may stop being editable.",
                "El resultado no conserva los marcadores, y los formularios pueden dejar de ser editables.",
            ),
            Op::Interleave => tr(
                "First the PDF with the fronts, then the one with the backs.",
                "Primero el PDF de los anversos y luego el de los reversos.",
            ),
            Op::PdfOrganize => tr(
                "Drag a page onto another place, or use its buttons. 2+90 is page 2 turned to the right.",
                "Arrastra una página a otro sitio, o usa sus botones. 2+90 es la página 2 girada a la derecha.",
            ),
            Op::PdfPresent => {
                tr("Arrows, space or click to move on; Esc to leave.", "Flechas, espacio o clic para avanzar; Esc para salir.")
            }
            Op::PdfShot => tr("Drag over the page to choose what to save.", "Arrastra sobre la página para elegir qué guardar."),
            Op::PdfCompare => {
                tr("What changes is shown in red, over the second one.", "Lo que cambia sale en rojo, sobre el segundo.")
            }
            Op::PdfText | Op::PdfHtml | Op::PdfWords => tr(
                "It reads the text the PDF has. It does not recognize letters in scanned pages.",
                "Lee el texto que tiene el PDF. No reconoce letras en páginas escaneadas.",
            ),
            Op::PdfClean => tr(
                "Removes author, dates, programs and photo data. It does not touch what the pages say.",
                "Quita autor, fechas, programas y datos de las fotos. No toca lo que dicen las páginas.",
            ),
            Op::PdfUnmark => tr(
                "For your own documents. It removes the marks the PDF declares as such, and the text you write.",
                "Para documentos tuyos. Quita las marcas que el PDF declara como tales, y el texto que escribas.",
            ),
            Op::PdfNumbers => tr("{n} is the page and {total} the last one.", "{n} es la página y {total} la última."),
            Op::PdfHeader | Op::PdfDate => tr(
                "{n}, {total}, {date} and {file} are filled in on each page.",
                "{n}, {total}, {date} y {file} se rellenan en cada página.",
            ),
            Op::PdfBates => tr(
                "With several files, the numbering goes on from one to the next, in the order of the list.",
                "Con varios archivos, la numeración sigue de uno al siguiente, en el orden de la lista.",
            ),
            Op::PdfNUp => tr("Links and bookmarks are not kept.", "Los enlaces y marcadores no se conservan."),
            Op::PdfBooklet => tr(
                "Print it on both sides, flipping on the short edge, and fold it in half.",
                "Imprímelo a doble cara, volteando por el borde corto, y dóblalo por la mitad.",
            ),
            Op::PdfCrop => tr(
                "What is left out is hidden, not deleted. To delete something, use Redact.",
                "Lo que queda fuera se esconde, no se borra. Para borrar algo, usa Censurar.",
            ),
            Op::PdfUnlock => tr(
                "You need the password. If it only restricts printing or copying, leave it empty.",
                "Hace falta la contraseña. Si solo restringe imprimir o copiar, déjala vacía.",
            ),
            Op::PdfProtect | Op::PdfPassword => tr(
                "256-bit AES encryption. Without the password nobody can open it, not even you.",
                "Cifrado AES de 256 bits. Sin la contraseña nadie puede abrirlo, tampoco tú.",
            ),
            Op::PdfRestrict => tr(
                "Anyone can open it. The restrictions are a request: many programs ignore them.",
                "Cualquiera puede abrirlo. Las restricciones son una petición: muchos programas no las respetan.",
            ),
            Op::PdfSign => tr(
                "Drag where it goes. It is the drawing of a signature, not a digital certificate.",
                "Arrastra donde va. Es el dibujo de una firma, no un certificado digital.",
            ),
            Op::PdfEdit | Op::PdfStudio => tr(
                "Cover only hides: the text underneath stays in the file. To delete it, use Redact.",
                "Tapar solo esconde: el texto de debajo sigue en el archivo. Para borrarlo, usa Censurar.",
            ),
            Op::WordToPdf | Op::SlidesToPdf | Op::SheetToPdf => tr(
                "It uses the LibreOffice on this computer. The look may change a little if a font is missing.",
                "Usa el LibreOffice de este equipo. El aspecto puede cambiar un poco si falta alguna letra.",
            ),
            Op::HtmlToPdf => tr(
                "It uses the Chrome, Chromium, Edge or Brave on this computer, without a window. What the page has on the internet is left out.",
                "Usa el Chrome, Chromium, Edge o Brave de este equipo, sin abrir ventana. Lo que la página tenga en internet no sale.",
            ),
            Op::Playground => tr(
                "It is saved in your downloads folder and your browser opens it. naica does not connect, but if the code asks for something on the internet, the browser will.",
                "Se guarda en tu carpeta de descargas y la abre tu navegador. naica no se conecta, pero si el código pide algo de internet, el navegador sí.",
            ),
            Op::Latex => tr(
                "It uses the LaTeX on this computer: tectonic, or TeX Live. A single document, without images of its own.",
                "Usa el LaTeX de este equipo: tectonic, o TeX Live. Un solo documento, sin imágenes propias.",
            ),
            Op::PdfAnnotate => tr(
                "Choose the mark and drag over the page. Other programs can edit or delete it.",
                "Elige la marca y arrastra sobre la página. Otros programas pueden editarla o borrarla.",
            ),
            Op::PdfRedact => tr(
                "Pages with something covered become an image, so nothing is left underneath. Bookmarks, forms, attachments and metadata go too. Check the result: words inside pictures are not found.",
                "Las páginas con algo tapado pasan a ser una imagen: debajo no queda nada. También se quitan marcadores, formularios, adjuntos y metadatos. Revisa el resultado: las palabras dentro de una imagen no se encuentran.",
            ),
            Op::PdfFlatten => tr(
                "Notes and forms become part of the page. Links still work.",
                "Las notas y los formularios pasan a ser parte de la página. Los enlaces siguen funcionando.",
            ),
            Op::MarkdownToPdf => {
                tr("Images are not included, only their description.", "Las imágenes no se incluyen, solo su descripción.")
            }
            Op::Clean => {
                tr("Extra spaces, empty lines and repeated lines.", "Espacios de más, líneas vacías y líneas repetidas.")
            }
            Op::Rename => tr(
                "{name} is the current name and {n} the number. Your originals stay as they are.",
                "{name} es el nombre actual y {n} el número. Tus originales se quedan como están.",
            ),
            Op::Duplicates => tr(
                "Compares the content, not the name. It deletes nothing.",
                "Compara el contenido, no el nombre. No borra nada.",
            ),
            Op::Redact => tr(
                "It finds emails, phone numbers and cards. Check the result: names and addresses are only found if you write them.",
                "Encuentra correos, teléfonos y tarjetas. Revisa el resultado: los nombres y direcciones solo si los escribes.",
            ),
            Op::Fancy | Op::BoldText | Op::ItalicText | Op::CursiveText | Op::Bubble | Op::UpsideDown => tr(
                "Screen readers do not read these letters well, and letters with accents stay as they are.",
                "Los lectores de pantalla no leen bien estas letras, y las que llevan tilde se quedan como están.",
            ),
            Op::YamlFormat => tr("Comments are lost.", "Los comentarios se pierden."),
            Op::MarkdownToHtml => tr(
                "HTML inside the Markdown is shown as text, so the result is safe to publish.",
                "El HTML que haya dentro del Markdown sale como texto, para que publicarlo sea seguro.",
            ),
            Op::Mock => {
                tr("Emails use example.com, which belongs to no one.", "Los correos usan example.com, que no es de nadie.")
            }
            Op::RegexTest | Op::RegexExtract | Op::RegexSplit => {
                tr("Rust syntax: without (?=…), (?<=…) or \\1.", "Sintaxis de Rust: sin (?=…), (?<=…) ni \\1.")
            }
            Op::Scientific => tr(
                "One sum per line. ans is the previous result; name = … keeps a value. sin, sqrt, ln, log, 5!, 15 %, max(1, 2)…",
                "Una cuenta por línea. ans es el resultado anterior; nombre = … guarda un valor. sin, sqrt, ln, log, 5!, 15 %, max(1, 2)…",
            ),
            Op::Bmi | Op::Calories => {
                tr("An estimate for adults, not medical advice.", "Una estimación para adultos, no un consejo médico.")
            }
            Op::EncryptFile | Op::EncryptText => tr(
                "Without the password nobody can recover it, not even you. It uses the open age format.",
                "Sin la contraseña nadie puede recuperarlo, tampoco tú. Usa el formato abierto age.",
            ),
            Op::DecryptFile | Op::DecryptText => tr(
                "For what was encrypted with a password in naica or in age.",
                "Para lo que se cifró con contraseña en naica o en age.",
            ),
            Op::Totp => tr(
                "The key is not saved: it is forgotten when you close naica.",
                "La clave no se guarda: se olvida al cerrar naica.",
            ),
            Op::Vat => tr("Write the rate of your country.", "Escribe la tasa de tu país."),
            op if op.panel() == Panel::Papers => tr(
                "All these documents share what you write. They do not replace an official electronic invoice (CFDI in Mexico).",
                "Todos estos documentos comparten lo que escribes. No sustituyen a una factura electrónica oficial (CFDI en México).",
            ),
            Op::Cover => tr(
                "Drag over the image. What is covered is erased from the saved copy.",
                "Arrastra sobre la imagen. Lo tapado se borra de la copia que se guarda.",
            ),
            Op::Pixelate => tr(
                "Pixelated or blurred text can sometimes be recovered. For something secret, use Cover.",
                "Un texto pixelado o desenfocado a veces se puede recuperar. Para algo secreto, usa Tapar.",
            ),
            Op::Heal => tr(
                "Fills the area with what surrounds it. It works on plain or soft backgrounds.",
                "Rellena la zona con lo que la rodea. Funciona con fondos lisos o suaves.",
            ),
            Op::CutOut => tr(
                "For backgrounds of an even color. It does not recognize people or objects.",
                "Para fondos de un color parejo. No reconoce personas ni objetos.",
            ),
            Op::Stitch => tr(
                "In the order of the list. A bar that stays fixed in every screenshot prevents finding what is repeated.",
                "En el orden de la lista. Una barra fija en todas las capturas impide encontrar lo que se repite.",
            ),
            Op::ColorBlind => tr("An approximation.", "Es una aproximación."),
            Op::AudioTrim => tr("Drag over the picture to choose the piece.", "Arrastra sobre el dibujo para elegir el trozo."),
            Op::AudioJoin => tr("In the order of the list.", "En el orden de la lista."),
            Op::VideoTrim => tr(
                "The fast cut starts at the closest point it can, up to a few seconds earlier.",
                "El corte rápido empieza en el punto más cercano que puede, hasta unos segundos antes.",
            ),
            Op::VideoConvert => tr(
                "When the video already fits in that format, it is moved without losing quality.",
                "Si el vídeo ya cabe en ese formato, se pasa sin perder calidad.",
            ),
            Op::VideoCompress => tr("H.265 and AV1 take longer.", "H.265 y AV1 tardan más."),
            Op::Tone | Op::Sweep => tr(
                "Raise the volume little by little, above all with headphones.",
                "Sube el volumen poco a poco, sobre todo con auriculares.",
            ),
            Op::Binaural => tr(
                "Only with headphones. There is no solid proof that it helps to sleep or concentrate.",
                "Solo con auriculares. No hay pruebas sólidas de que ayude a dormir o a concentrarse.",
            ),
            Op::ScreenShot => tr(
                "On Wayland the desktop lets you choose the whole screen, a window or an area. Elsewhere it captures the whole screen.",
                "En Wayland el escritorio deja elegir la pantalla entera, una ventana o una zona. En otros, captura la pantalla entera.",
            ),
            Op::ScreenRecord | Op::ScreenGif | Op::WebcamRecord | Op::Voice => tr(
                "It keeps recording if you look at another tool, up to four hours. Ask permission before recording others.",
                "Sigue grabando si miras otra herramienta, hasta cuatro horas. Pide permiso antes de grabar a otras personas.",
            ),
            Op::SvgOptimize => tr(
                "Removes comments and editor data. It checks that the drawing looks the same.",
                "Quita comentarios y datos del editor. Comprueba que el dibujo se vea igual.",
            ),
            Op::FontPairs => tr("All of them are free fonts.", "Todas son letras libres."),
            Op::UserAgent => tr("Browsers can lie here.", "Los navegadores pueden mentir aquí."),
            Op::Keyboard => tr(
                "Press any key. Some are kept by the system and never arrive.",
                "Pulsa cualquier tecla. Algunas se las queda el sistema y no llegan.",
            ),
            _ => "",
        }
    }

    fn tool(&mut self, ui: &mut Ui) {
        if !matches!(self.op.kind(), Kind::Form | Kind::Clock | Kind::Picture | Kind::Record | Kind::Sound | Kind::Editor) {
            self.options(ui);
        }
        let note = self.note();
        if !note.is_empty() {
            ui.label(RichText::new(note).size(13.0).color(self.palette.muted));
        }
        if let Some(notice) = &self.notice {
            ui.label(RichText::new(notice).color(self.palette.error));
        }
        if let Some(message) = self.clocks.message {
            ui.horizontal(|ui| {
                ui.label(RichText::new(message).size(17.0).color(self.palette.accent));
                if icon_button(ui, Icon::X, tr("Close", "Cerrar")).clicked() {
                    self.clocks.message = None;
                }
            });
        }
        match self.op.kind() {
            Kind::Files | Kind::Picture => self.files_body(ui),
            Kind::Text | Kind::Generator => self.text_body(ui),
            Kind::Keyboard => self.keyboard_body(ui),
            Kind::Computer => self.computer_body(ui),
            Kind::Form => self.form_body(ui),
            Kind::Clock => self.clocks.show(ui, self.op, &self.palette),
            Kind::Sound => self.sound_body(ui),
            Kind::Editor => {
                let op = self.op;
                let mut editor = self.editors.remove(&op).unwrap_or_else(|| Editor::new(op));
                let folder = self.options.folder.clone();
                let palette = self.palette.clone();
                if let Some(folder) = editor.show(ui, folder.as_deref(), &palette, |ui| self.place(ui)) {
                    open(&folder);
                }
                self.editors.insert(op, editor);
            }
            Kind::Record => {
                self.place(ui);
                if let Some(folder) = self.recorder.show(ui, self.op, self.options.folder.as_deref(), &self.palette) {
                    open(&folder);
                }
            }
        }
    }
}

impl Window {
    /// Con algo a medio editar, cerrar pregunta antes.
    fn farewell(&mut self, ui: &mut Ui) {
        let Some(op) = self.editors.iter().find(|(_, editor)| editor.unsaved()).map(|(op, _)| *op) else {
            self.closing = false;
            return;
        };
        if ui.input(|i| i.viewport().close_requested()) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.closing = true;
        }
        if !self.closing {
            return;
        }
        egui::Modal::new(egui::Id::unique("closing")).show(ui.ctx(), |ui| {
            ui.set_max_width(360.0);
            let text = tr("There are changes you have not saved:", "Hay cambios sin guardar:");
            ui.label(RichText::new(format!("{text} {}", tools::name(op))).size(16.0));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if self.primary(ui, tr("Keep editing", "Seguir editando"), true) {
                    self.closing = false;
                    self.query.clear();
                    self.choose(op);
                }
                if ui.tap(tr("Close without saving", "Cerrar sin guardar")).clicked() {
                    self.editors.clear();
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
        });
    }
}

/// Lo que cabe mostrar sin que la ventana vaya lenta. Copiar y guardar usan el texto entero.
fn shorten(text: &str) -> String {
    if text.len() <= SHOWN {
        return text.into();
    }
    let end = text.floor_char_boundary(SHOWN);
    format!("{}\n… {}", &text[..end], tr("(only the beginning is shown)", "(solo se muestra el principio)"))
}

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        // Windows y macOS dicen si van en claro u oscuro con la ventana ya abierta, y avisan si cambia.
        if cfg!(not(target_os = "linux")) {
            let palette = theme::palette(ui.ctx(), self.config.stone, self.config.mode);
            if palette.dark != self.palette.dark {
                theme::install(ui.ctx(), &palette);
                self.palette = palette;
                self.logo = None;
            }
        }
        self.progress();
        self.clocks.tick(ui.ctx());
        self.recorder.tick(ui.ctx());
        if std::mem::take(&mut self.leaving) {
            self.recorder.leave(ui.ctx());
        }
        self.farewell(ui);
        if self.bench.presenting {
            self.bench.update(ui.ctx(), self.op, &[], &self.files);
            self.bench.present(ui);
            return;
        }
        let dropped = ui.input(|i| i.raw.dropped_files.iter().map(|file| file.path().to_path_buf()).collect());
        self.receive(ui.ctx(), dropped);

        let window = ui.max_rect();
        // Si dibujar la herramienta ya cuesta, el fondo se queda quieto.
        let calm = frame.info().cpu_usage.is_some_and(|seconds| seconds > 0.03);
        self.scene.paint(ui, window, &self.palette, calm);
        let (inside, gap) = (window.shrink(16.0), 12.0);
        let top = Rect::from_min_size(inside.min, vec2(inside.width(), 58.0));
        let side = Rect::from_min_max(pos2(inside.left(), top.bottom() + gap), pos2(inside.left() + 232.0, inside.bottom()));
        let body = Rect::from_min_max(pos2(side.right() + gap, side.top()), inside.max);
        for pane in [top, side, body] {
            self.scene.pane(ui.painter(), pane, &self.palette);
        }
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        let island = |rect| egui::UiBuilder::new().max_rect(rect);
        ui.scope_builder(island(top.shrink2(vec2(12.0, 0.0))), |ui| self.header(ui));
        ui.scope_builder(island(side.shrink2(vec2(6.0, 10.0))), |ui| {
            ScrollArea::vertical().id_salt("panels").auto_shrink(false).show(ui, |ui| self.sidebar(ui));
        });
        ui.scope_builder(island(body.shrink2(vec2(20.0, 16.0))), |ui| {
            let searching = !self.query.trim().is_empty();
            if !searching && !self.settings {
                self.page(ui);
                return;
            }
            ScrollArea::vertical().id_salt("tool").auto_shrink(false).show(ui, |ui| {
                if searching {
                    self.results(ui);
                } else {
                    self.preferences(ui);
                }
            });
        });
        if ui.input(|i| !i.raw.hovered_files.is_empty()) {
            let rect = Rect::from_min_max(window.min, window.max).shrink(8.0);
            ui.painter().rect_filled(rect, 14, Color32::from_black_alpha(150));
            let text = tr("Drop to add", "Suelta para añadir");
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, FontId::proportional(26.0), Color32::WHITE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_open_the_right_tool() {
        for (name, op) in [
            ("a.PDF", Op::Merge),
            ("a.jpeg", Op::Convert),
            ("a.zip", Op::ZipExtract),
            ("a.csv", Op::CsvTable),
            ("a.iso", Op::FileHash),
        ] {
            assert_eq!(op_for(Path::new(name)), op, "{name}");
            assert!(accepts(op, Path::new(name)), "{name}");
        }
        assert!(accepts(Op::Hex, Path::new("a.bin")));
        assert!(!accepts(Op::Merge, Path::new("a.png")) && !accepts(Op::StripMetadata, Path::new("a.gif")));
    }

    #[test]
    fn each_panel_keeps_its_settings() {
        let mut window = Window::new(theme::palette(&egui::Context::default(), Default::default(), Default::default()));
        window.choose(Op::RegexTest);
        window.options.find = "a".into();
        window.choose(Op::Redact);
        assert_eq!(window.options.find, "");
        window.choose(Op::RegexSplit);
        assert_eq!(window.options.find, "a");
    }

    /// Entre un nombre y el siguiente hay un hueco claro, y al elegir otra pestaña ninguno se mueve.
    #[test]
    fn tabs_keep_their_distance() {
        let mut hand = Hand::new(Op::CompareImages, 1040.0);
        let names: Vec<_> = tools::of(Op::CompareImages.panel()).iter().map(|tool| tool.name()).collect();
        let places = |hand: &Hand| names.iter().map(|name| hand.see(name).expect("a la vista")).collect::<Vec<_>>();
        let before = places(&hand);
        for pair in before.windows(2) {
            assert!(pair[1].left() - pair[0].right() > 24.0, "{pair:?}");
        }
        hand.click("Color blindness");
        assert_eq!(tools::name(hand.window.op), "Color blindness");
        for (old, new) in before.iter().zip(places(&hand)) {
            assert!((old.center().x - new.center().x).abs() < 1.0, "{old:?} {new:?}");
        }
    }

    /// Pocas, en pestañas; muchas, una por línea al lado, y en una ventana estrecha solo se ve la elegida.
    #[test]
    fn long_menus_are_a_list_and_fold_when_narrow() {
        let ctx = egui::Context::default();
        let palette = theme::palette(&ctx, Default::default(), Default::default());
        theme::install(&ctx, &palette);
        let mut window = Window::new(palette);
        let mut names = |op: Op, width: f32| {
            window.choose(op);
            let all: Vec<_> = tools::of(op.panel()).iter().map(|tool| tool.name()).collect();
            let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 1500.0));
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            let output = ctx.run_ui(input, |ui| window.page(ui));
            let found = output.shapes.iter().filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) if all.contains(&text.galley.text()) => Some(text.pos),
                _ => None,
            });
            let found: Vec<egui::Pos2> = found.collect();
            output.drop_without_applying_deltas();
            (found, all.len())
        };
        let (list, count) = names(Op::Percentage, 724.0);
        assert_eq!(list.len(), count);
        assert!(list.windows(2).all(|pair| pair[0].x == pair[1].x && pair[1].y - pair[0].y > 24.0), "{list:?}");
        assert_eq!(names(Op::Percentage, 444.0).0.len(), 1);
        // Los ajustes y el resultado de estas van en dos columnas: el menú al lado necesita más sitio.
        assert_eq!(names(Op::Qr, 724.0).0.len(), 1);
        assert!(names(Op::Qr, 1000.0).0.len() > 5);
        let (tabs, count) = names(Op::CompareImages, 724.0);
        assert_eq!(tabs.len(), count);
        assert!(tabs.windows(2).all(|pair| pair[0].x < pair[1].x), "{tabs:?}");
        // Pocas pero largas: si no caben en una fila, también se pliegan.
        assert_eq!(names(Op::RegexTest, 444.0).0.len(), 1);
    }

    /// La ventana entera, usada como lo haría alguien: con el ratón, la rueda y el teclado.
    struct Hand {
        ctx: egui::Context,
        window: Window,
        frame: eframe::Frame,
        width: f32,
        time: f64,
        texts: Vec<(String, Rect)>,
    }

    impl Hand {
        fn new(op: Op, width: f32) -> Hand {
            let ctx = egui::Context::default();
            let palette = theme::palette(&ctx, Default::default(), Default::default());
            theme::install(&ctx, &palette);
            let mut window = Window::new(palette);
            window.choose(op);
            let mut hand = Hand { ctx, window, frame: eframe::Frame::_new_kittest(), width, time: 0.0, texts: Vec::new() };
            hand.wait();
            hand
        }

        /// Un fotograma con lo que se hace en él. Apunta los textos que quedan a la vista.
        fn act(&mut self, events: Vec<egui::Event>) {
            self.time += 0.05;
            let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(self.width, 720.0));
            let input = egui::RawInput { screen_rect: Some(screen), time: Some(self.time), events, ..Default::default() };
            let output = self.ctx.run_ui(input, |ui| eframe::App::ui(&mut self.window, ui, &mut self.frame));
            let seen = output.shapes.iter().filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => {
                    let rect = text.visual_bounding_rect();
                    clipped.clip_rect.contains(rect.center()).then(|| (text.galley.text().to_owned(), rect))
                }
                _ => None,
            });
            self.texts = seen.collect();
            output.drop_without_applying_deltas();
        }

        fn wait(&mut self) {
            (0..20).for_each(|_| self.act(Vec::new()));
        }

        /// Dónde se ve un texto; el último es el que está más arriba.
        fn see(&self, text: &str) -> Option<Rect> {
            self.texts.iter().rev().find(|(seen, _)| seen == text).map(|(_, rect)| *rect)
        }

        fn click(&mut self, text: &str) {
            let pos = self.see(text).unwrap_or_else(|| panic!("no se ve «{text}»")).center();
            self.act(vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                let (button, modifiers) = (egui::PointerButton::Primary, Modifiers::NONE);
                self.act(vec![egui::Event::PointerButton { pos, button, pressed, modifiers }]);
            }
            self.wait();
        }

        fn wheel(&mut self, at: egui::Pos2, down: f32) {
            self.act(vec![egui::Event::PointerMoved(at)]);
            self.act(vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, -down),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: Modifiers::NONE,
            }]);
            self.wait();
        }

        fn press(&mut self, key: Key, modifiers: Modifiers) {
            for pressed in [true, false] {
                self.act(vec![egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }]);
            }
        }
    }

    #[test]
    fn a_long_menu_answers_to_mouse_and_wheel() {
        let mut hand = Hand::new(Op::PixelArt, 1040.0);
        hand.window.files.push("a.png".into());
        hand.wait();
        // La elegida es de las últimas: se llega a ella sin buscarla, y la primera se ve al subir.
        assert!(hand.see("Pixel art").is_some() && hand.see("Light and color").is_none());
        let at = hand.see("Pixel art").unwrap().center();
        let still = hand.see("Add files…").unwrap();
        hand.wheel(at, -2000.0);
        assert!(hand.see("Light and color").is_some() && hand.see("Pixel art").is_none());
        assert_eq!(hand.see("Add files…"), Some(still), "la herramienta no se mueve con el menú");
        for (name, op) in [("Sepia", Op::Sepia), ("Blur", Op::Blur)] {
            hand.click(name);
            assert_eq!(hand.window.op, op);
            assert_eq!(hand.window.files.len(), 1, "los archivos siguen al cambiar de efecto");
        }
        // Estrecha, la lista se pliega sin cambiar de herramienta.
        hand.width = 760.0;
        hand.wait();
        assert!(hand.window.op == Op::Blur && hand.see("Blur").is_some() && hand.see("Sepia").is_none());
    }

    #[test]
    fn a_folded_menu_opens_scrolls_and_closes() {
        let mut hand = Hand::new(Op::AudioTrim, 760.0);
        hand.click("Trim audio");
        let at = hand.see("Join audio").expect("abierto").center();
        assert!(hand.see("Stereo to mono").is_none());
        hand.wheel(at, 2000.0);
        hand.click("Stereo to mono");
        assert_eq!(tools::name(hand.window.op), "Stereo to mono");
        assert!(hand.see("Remove silence").is_none(), "se cierra al elegir");
    }

    #[test]
    fn a_long_menu_answers_to_the_keyboard() {
        let mut hand = Hand::new(Op::Convert, 1040.0);
        hand.press(Key::K, Modifiers::COMMAND);
        hand.act(vec![egui::Event::Text("Freelance rate".into())]);
        hand.wait();
        hand.click("Freelance rate");
        hand.wait();
        assert_eq!(hand.window.op, Op::Freelance);
        assert!(hand.see("Freelance rate").is_some_and(|rect| rect.left() > 260.0), "a la vista en su lista");
        // Hacia atrás con el tabulador: la que tiene el foco siempre se ve.
        let mut reached = 0;
        for _ in 0..80 {
            hand.press(Key::Tab, Modifiers::SHIFT);
            hand.wait();
            let focus = hand.ctx.memory(|memory| memory.focused()).and_then(|id| hand.ctx.read_response(id));
            let Some(focus) = focus.map(|focus| focus.rect) else { continue };
            // Las filas del menú: a la derecha de la barra lateral y a la izquierda de la herramienta.
            if focus.left() > 260.0 && focus.right() < 560.0 && focus.height() == 34.0 {
                reached += 1;
                let seen = hand.texts.iter().any(|(_, text)| focus.contains(text.center()));
                assert!(seen, "el foco se sale de la vista: {focus:?}");
                if reached == 21 {
                    break;
                }
            }
        }
        assert_eq!(reached, 21);
        hand.press(Key::Space, Modifiers::NONE);
        hand.wait();
        assert_eq!(tools::name(hand.window.op), "Compound interest");
    }

    #[test]
    fn a_long_result_leaves_the_menu_in_place() {
        let mut hand = Hand::new(Op::CsvTable, 1040.0);
        hand.window.input = format!("name,total\n{}", (0..300).map(|i| format!("quartz {i},12\n")).collect::<String>());
        hand.window.computed = None;
        hand.wait();
        let menu = hand.see("Clean CSV").unwrap();
        let result = |hand: &Hand| hand.texts.iter().filter(|(_, rect)| rect.left() > 450.0).cloned().collect::<Vec<_>>();
        let before = result(&hand);
        hand.wheel(pos2(700.0, 560.0), 600.0);
        assert_ne!(result(&hand), before, "el resultado baja");
        assert_eq!(hand.see("Clean CSV"), Some(menu), "el menú no");
    }

    #[test]
    fn a_page_a_color_and_this_computer_are_drawn() {
        let ctx = egui::Context::default();
        let palette = theme::palette(&ctx, Default::default(), Default::default());
        theme::install(&ctx, &palette);
        let mut window = Window::new(palette);
        let mut seen = |op| {
            window.choose(op);
            for _ in 0..2 {
                let draw = |ui: &mut Ui| if op == Op::Computer { window.computer_body(ui) } else { window.form_body(ui) };
                ctx.run_ui(egui::RawInput::default(), draw).drop_without_applying_deltas();
            }
            (window.output.clone().unwrap(), matches!(&window.answer, Some(Ok(Answer::Rows(rows))) if rows.len() > 4))
        };
        assert!(String::from_utf8(seen(Op::Playground).0).unwrap().contains("<h1>Naica</h1>"));
        assert!(seen(Op::ColorTools).1 && seen(Op::Computer).1);
    }

    /// Ninguna herramienta de texto debe caerse, escriba lo que escriba quien la usa.
    #[test]
    fn nothing_panics() {
        let odd = [
            "",
            " ",
            "a",
            "ñ🌵\n",
            "{",
            "[1,{\"a\":[]}]",
            "a,b\n\"",
            "<a",
            "<é>",
            "/*",
            "'",
            "\\",
            "$$",
            "url(",
            "-",
            "0",
            "1/0",
            "curl -",
            "::/0",
            "#",
            "@",
            "\u{feff}",
            "a\r\n\r\nb",
            "--é=ñ",
            "99999999999999999999.0.0",
        ];
        for tool in tools::TOOLS.iter().filter(|tool| tool.op.kind() == Kind::Text) {
            for text in odd {
                for decode in [false, true] {
                    let o = Options {
                        decode,
                        find: text.into(),
                        column: "1".into(),
                        second: "{}".into(),
                        query: text.into(),
                        ..Default::default()
                    };
                    let output = text::run(tool.op, text.as_bytes(), &o);
                    if let Some(shown) = output.ok().and_then(|bytes| String::from_utf8(bytes).ok()) {
                        View::new(tool.op, &shown, &o);
                    }
                }
            }
        }
    }
}
