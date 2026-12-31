//! El editor de imágenes y el de PDF: una hoja, cosas encima y lo que se le hace, con deshacer.
use crate::bench::{SMOOTH, color_image, shade};
use crate::canvas::{self, Item, Page, Picture, Shape, Style};
use crate::forms::{self, Form};
use crate::images::{self, Opened};
use crate::lang::tr;
use crate::render::Paper;
use crate::theme::{self, Palette, Springy};
use crate::tools::{self, Op};
use crate::{files, pixels, press, settings};
use eframe::egui::{
    self, Align2, Button, Color32, ColorImage, CursorIcon, DragAndDrop, FontId, Key, Mesh, Modifiers, Pos2, Rect, RichText,
    ScrollArea, Sense, Shape as Drawn, Slider, Stroke, StrokeKind, TextEdit, TextureHandle, TextureId, Ui, UiBuilder, pos2, vec2,
};
use image::{RgbaImage, imageops};
use lucide_icons::Icon;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

/// El lado mayor de lo que se dibuja en pantalla.
const LARGEST: f32 = 2400.0;
/// Copias de la imagen que guarda deshacer: cada una ocupa memoria.
const COPIES: usize = 8;
const STEPS: usize = 100;
/// Sin cambios durante este tiempo, lo hecho es un paso.
const QUIET: f64 = 0.4;
const THUMB: f32 = 76.0;

/// Lo que se puede hacer con una foto y con una captura.
const PHOTO: &[Op] = &[
    Op::Crop,
    Op::Turn,
    Op::Flip,
    Op::Transform,
    Op::Adjust,
    Op::Gamma,
    Op::Hue,
    Op::Gray,
    Op::Sepia,
    Op::Invert,
    Op::Duotone,
    Op::Colorize,
    Op::Blur,
    Op::Sharpen,
    Op::Vignette,
    Op::Grain,
    Op::Posterize,
    Op::Sketch,
    Op::PixelArt,
    Op::Heal,
    Op::CutOut,
    Op::Rounded,
    Op::Border,
];
const SHOT: &[Op] = &[
    Op::ShotEdit,
    Op::Crop,
    Op::Browser,
    Op::MacWindow,
    Op::WindowsWindow,
    Op::Phone,
    Op::Laptop,
    Op::Adjust,
    Op::Rounded,
    Op::Border,
];

/// De dónde salió la imagen: hace falta para guardarla igual y a su lado.
struct Origin {
    path: PathBuf,
    /// Sin su imagen, que ya está en `Base`.
    opened: Opened,
}

#[derive(Clone)]
struct Base {
    image: Arc<RgbaImage>,
    origin: Arc<Origin>,
}

#[derive(Clone, Default)]
struct State {
    base: Option<Base>,
    pages: Vec<Page>,
}

impl PartialEq for State {
    fn eq(&self, other: &Self) -> bool {
        let image = |state: &State| state.base.as_ref().map(|base| Arc::as_ptr(&base.image));
        image(self) == image(other) && self.pages == other.pages
    }
}

struct Source {
    path: PathBuf,
    bytes: Arc<Vec<u8>>,
}

/// Un efecto que se está ajustando, todavía sin aplicar.
struct Effect {
    op: Op,
    values: Vec<String>,
    input: Arc<RgbaImage>,
    asked: Option<Vec<String>>,
    waiting: Option<Receiver<Result<RgbaImage, String>>>,
    result: Option<Result<Arc<RgbaImage>, String>>,
}

#[derive(Clone, Copy)]
enum Grab {
    /// Se está dibujando lo último que se puso.
    Draw,
    Handle(usize),
    Move(canvas::Point),
    /// Una zona para el efecto.
    Area(canvas::Point, canvas::Point),
}

/// Qué hay dibujado en una textura: de qué documento o imagen, qué página y a qué tamaño.
type Key3 = (usize, usize, u32);

pub struct Editor {
    op: Op,
    state: State,
    /// Lo último que ya es un paso, y cómo estaba al guardar o abrir.
    settled: State,
    kept: State,
    undo: Vec<State>,
    redo: Vec<State>,
    seen: State,
    changed: f64,
    sources: Vec<Source>,
    page: usize,
    selected: Option<usize>,
    tool: Option<Shape>,
    styles: HashMap<Shape, Style>,
    zoom: f32,
    grab: Option<Grab>,
    /// Hay que poner el cursor en el cuadro del texto.
    focus: bool,
    effect: Option<Effect>,
    base: Option<(Key3, TextureHandle)>,
    drawing: Option<(Key3, Receiver<Result<ColorImage, String>>)>,
    over: Option<(Page, f32, usize, TextureHandle)>,
    thumbs: HashMap<(usize, usize), TextureHandle>,
    coming: Vec<Receiver<((usize, usize), ColorImage)>>,
    saving: Option<(State, Receiver<Result<PathBuf, String>>)>,
    saved: Option<PathBuf>,
    error: Option<String>,
}

fn address<T>(shared: &Arc<T>) -> usize {
    Arc::as_ptr(shared) as *const () as usize
}

/// Algo hecho en otro hilo, que avisa a la ventana al acabar.
fn apart<T: Send + 'static>(ctx: &egui::Context, work: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (sender, receiver) = channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let _ = sender.send(work());
        ctx.request_repaint();
    });
    receiver
}

/// `None` si aún no ha acabado. Un hilo caído cuenta como un fallo.
fn ready<T>(receiver: &Receiver<Result<T, String>>) -> Option<Result<T, String>> {
    match receiver.try_recv() {
        Ok(done) => Some(done),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => Some(Err(tr("Unexpected error", "Error inesperado").into())),
    }
}

/// Una textura girada a la derecha.
fn paint(ui: &Ui, texture: TextureId, rect: Rect, turn: i64) {
    let around = [pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0)];
    let skip = 4 - (turn.rem_euclid(360) / 90) as usize;
    let mut mesh = Mesh::with_texture(texture);
    for (i, corner) in [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()].into_iter().enumerate() {
        mesh.vertices.push(egui::epaint::Vertex { pos: corner, uv: around[(i + skip) % 4], color: Color32::WHITE });
    }
    mesh.indices = vec![0, 1, 2, 0, 2, 3];
    ui.painter().add(Drawn::mesh(mesh));
}

pub fn button(ui: &mut Ui, icon: Icon, label: &str, on: bool, enabled: bool) -> bool {
    let button = Button::new(RichText::new(icon.unicode()).font(theme::icons(15.0))).min_size(vec2(30.0, 30.0)).selected(on);
    let response = ui.tap_on(enabled, button);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, on, label));
    response.on_hover_text(label).clicked()
}

/// Cómo se llama una herramienta dentro del editor.
fn effect_name(op: Op) -> &'static str {
    if op == Op::ShotEdit { tr("Background and shadow", "Fondo y sombra") } else { tools::name(op) }
}

impl Editor {
    pub fn new(op: Op) -> Editor {
        Editor {
            op,
            state: State::default(),
            settled: State::default(),
            kept: State::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            seen: State::default(),
            changed: 0.0,
            sources: Vec::new(),
            page: 0,
            selected: None,
            tool: None,
            styles: HashMap::new(),
            zoom: 1.0,
            grab: None,
            focus: false,
            effect: None,
            base: None,
            drawing: None,
            over: None,
            thumbs: HashMap::new(),
            coming: Vec::new(),
            saving: None,
            saved: None,
            error: None,
        }
    }

    fn is_pdf(&self) -> bool {
        matches!(self.op, Op::PdfEdit | Op::PdfStudio)
    }

    /// Hay cambios sin guardar.
    pub fn unsaved(&self) -> bool {
        self.state != self.kept
    }

    pub fn open(&mut self, ctx: &egui::Context, paths: &[PathBuf]) {
        self.settle();
        let clean = !self.unsaved();
        self.error = None;
        // Solo el estudio junta varios.
        for path in &paths[..if self.op == Op::PdfStudio { paths.len() } else { paths.len().min(1) }] {
            if let Err(e) = self.open_one(ctx, path) {
                self.error = Some(format!("{}: {e}", files::name(path)));
            }
        }
        if clean {
            self.kept = self.state.clone();
        }
    }

    fn open_one(&mut self, ctx: &egui::Context, path: &Path) -> Result<(), String> {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        (self.selected, self.effect, self.saved) = (None, None, None);
        if !self.is_pdf() {
            let mut opened = images::open(&bytes)?;
            let image = Arc::new(std::mem::take(&mut opened.picture));
            self.state.pages = vec![Page::new(None, (image.width() as f32, image.height() as f32))];
            self.state.base = Some(Base { image, origin: Arc::new(Origin { path: path.into(), opened }) });
            (self.page, self.zoom) = (0, 1.0);
            return Ok(());
        }
        press::open(&bytes)?;
        let bytes = Arc::new(bytes);
        let paper = Paper::open(bytes.clone())?;
        let doc = self.sources.len();
        let new: Vec<Page> = (0..paper.len()).map(|i| Page::new(Some((doc, i)), paper.size(i))).collect();
        self.sources.push(Source { path: path.into(), bytes: bytes.clone() });
        if self.op == Op::PdfStudio {
            self.page = self.state.pages.len();
            self.state.pages.extend(new);
            let (sender, receiver) = channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                for page in 0..paper.len() {
                    let Ok(small) = paper.fit(page, THUMB * 2.0) else { continue };
                    if sender.send(((doc, page), color_image(&small))).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            });
            self.coming.push(receiver);
        } else {
            self.state.pages = new;
            (self.page, self.zoom) = (0, 1.0);
        }
        Ok(())
    }

    /// Lo hecho hasta ahora pasa a ser un paso que se puede deshacer.
    fn settle(&mut self) {
        // Un texto recién puesto y todavía vacío no es nada.
        let blank = |item: &Item| item.shape == Shape::Text && item.is_empty(0.0);
        if self.state == self.settled || self.state.pages.iter().flat_map(|page| &page.items).any(blank) {
            return;
        }
        self.undo.push(std::mem::replace(&mut self.settled, self.state.clone()));
        self.redo.clear();
        let copies = |undo: &[State]| {
            let mut all: Vec<_> = undo.iter().filter_map(|s| s.base.as_ref().map(|base| address(&base.image))).collect();
            all.dedup();
            all.len()
        };
        while self.undo.len() > STEPS || copies(&self.undo) > COPIES {
            self.undo.remove(0);
        }
    }

    fn travel(&mut self, back: bool) {
        self.select(None);
        self.settle();
        let (from, to) = if back { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
        if let Some(state) = from.pop() {
            to.push(std::mem::replace(&mut self.settled, state.clone()));
            self.state = state;
            self.page = self.page.min(self.state.pages.len().saturating_sub(1));
        }
    }

    /// Elige otra cosa, y quita el texto que se haya quedado vacío.
    fn select(&mut self, item: Option<usize>) {
        if self.selected == item {
            return;
        }
        let gone = self.selected.take().filter(|&i| {
            let old = self.state.pages.get(self.page).and_then(|page| page.items.get(i));
            old.is_some_and(|old| old.shape == Shape::Text && old.is_empty(0.0))
        });
        if let Some(gone) = gone {
            self.state.pages[self.page].items.remove(gone);
        }
        self.selected = item.map(|i| if gone.is_some_and(|gone| gone < i) { i - 1 } else { i });
    }

    fn turn_to(&mut self, page: usize) {
        self.select(None);
        self.page = page;
    }

    /// Las medidas de lo que se pone salen del tamaño de la hoja.
    fn style(&self, shape: Shape) -> Style {
        if let Some(style) = self.styles.get(&shape) {
            return *style;
        }
        let side = self.state.pages.get(self.page).map_or(800.0, |page| page.size.0.max(page.size.1));
        let pdf = self.is_pdf();
        let color = match shape {
            Shape::Marker => [255, 217, 74],
            Shape::Cover => [17, 17, 17],
            Shape::Text if pdf => [17, 17, 17],
            Shape::Pen if pdf => [27, 42, 107],
            _ => [217, 45, 32],
        };
        Style {
            color,
            thick: if pdf { 2.0 } else { (side / 250.0).max(1.0) },
            size: if pdf { 14.0 } else { (side / 40.0).max(8.0) },
            opacity: if shape == Shape::Marker { 40.0 } else { 100.0 },
            filled: false,
        }
    }

    /// Lo que se ve ahora, si es una imagen: el efecto a medias, o la imagen.
    fn image(&self) -> Option<Arc<RgbaImage>> {
        if let Some(effect) = &self.effect {
            // Al recortar hay que ver lo que queda fuera.
            return match &effect.result {
                Some(Ok(image)) if effect.op != Op::Crop => Some(image.clone()),
                _ => Some(effect.input.clone()),
            };
        }
        self.state.base.as_ref().map(|base| base.image.clone())
    }

    fn progress(&mut self, ui: &Ui) {
        let ctx = ui.ctx();
        for coming in &self.coming {
            for (key, small) in coming.try_iter().take(8) {
                self.thumbs.insert(key, ctx.load_texture("thumb", small, SMOOTH));
            }
        }
        if let Some((state, saving)) = &self.saving
            && let Some(done) = ready(saving)
        {
            match done {
                Ok(path) => (self.kept, self.saved, self.error) = (state.clone(), Some(path), None),
                Err(e) => self.error = Some(e),
            }
            self.saving = None;
        }
        if let Some(effect) = &mut self.effect {
            if let Some(done) = effect.waiting.as_ref().and_then(ready) {
                (effect.waiting, effect.result) = (None, Some(done.map(Arc::new)));
            }
            if effect.waiting.is_none() && effect.asked.as_ref() != Some(&effect.values) {
                let (op, values, input) = (effect.op, effect.values.clone(), effect.input.clone());
                effect.asked = Some(values.clone());
                effect.waiting = Some(apart(ctx, move || canvas::effect(op, &values, &input)));
            }
        }
        let now = ui.input(|i| i.time);
        if self.state != self.seen {
            (self.seen, self.changed) = (self.state.clone(), now);
        }
        if self.state != self.settled {
            if now - self.changed > QUIET && !ui.input(|i| i.pointer.any_down()) {
                self.settle();
            } else {
                ctx.request_repaint_after(Duration::from_secs_f64(QUIET + 0.05));
            }
        }
    }

    /// Devuelve la carpeta que hay que abrir, si se ha pedido.
    pub fn show(&mut self, ui: &mut Ui, folder: Option<&Path>, p: &Palette, place: impl FnOnce(&mut Ui)) -> Option<PathBuf> {
        self.progress(ui);
        let mut show = None;
        ui.horizontal_wrapped(|ui| {
            self.files_row(ui, folder, p);
            if self.saving.is_some() {
                ui.spinner();
            }
            place(ui);
        });
        if let Some(e) = &self.error {
            ui.label(RichText::new(e).color(p.error));
        }
        if let Some(path) = &self.saved {
            ui.horizontal(|ui| {
                ui.label(format!("{}: {}", tr("Saved", "Guardado"), files::name(path)));
                if ui.tap(tr("Open folder", "Abrir carpeta")).clicked() {
                    show = path.parent().map(Into::into);
                }
            });
        }
        if self.state.pages.is_empty() {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 160.0), Sense::hover());
            theme::card(ui.painter(), rect, p);
            let hint = if self.is_pdf() {
                tr("Drop a PDF here", "Suelta aquí un PDF")
            } else {
                tr("Drop an image here", "Suelta aquí una imagen")
            };
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, hint, FontId::proportional(16.0), p.muted);
            return show;
        }
        self.keys(ui);
        if self.effect.is_some() {
            // Los ajustes a un lado, para que la imagen se vea entera mientras se cambian.
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(250.0);
                    self.effect_row(ui, p);
                });
                ui.vertical(|ui| self.sheet(ui, p));
            });
            return show;
        } else {
            self.tools_row(ui);
            // Siempre igual de alta: si creciera al elegir algo, la hoja se movería bajo el ratón.
            let size = vec2(ui.available_width(), if ui.available_width() < 640.0 { 72.0 } else { 34.0 });
            let (row, _) = ui.allocate_exact_size(size, Sense::hover());
            self.style_row(&mut ui.new_child(UiBuilder::new().max_rect(row)));
        }
        if self.op == Op::PdfStudio {
            self.strip(ui, p);
        }
        // Quitar la última página deja la hoja vacía.
        if !self.state.pages.is_empty() {
            self.sheet(ui, p);
        }
        show
    }

    fn files_row(&mut self, ui: &mut Ui, folder: Option<&Path>, p: &Palette) {
        let label = match self.op {
            Op::PdfStudio => tr("Add PDF…", "Añadir PDF…"),
            _ => tr("Open…", "Abrir…"),
        };
        if ui.tap(label).clicked() {
            let dialog = files::dialog(self.op.extensions());
            let paths = if self.op == Op::PdfStudio { dialog.pick_files() } else { dialog.pick_file().map(|path| vec![path]) };
            if let Some(paths) = paths {
                self.open(ui.ctx(), &paths);
            }
        }
        if self.state.pages.is_empty() && self.undo.is_empty() {
            return;
        }
        let idle = self.effect.is_none();
        if button(ui, Icon::Undo2, tr("Undo", "Deshacer"), false, idle && (!self.undo.is_empty() || self.state != self.settled)) {
            self.travel(true);
        }
        if button(ui, Icon::Redo2, tr("Redo", "Rehacer"), false, idle && !self.redo.is_empty()) {
            self.travel(false);
        }
        if self.state.pages.is_empty() {
            return;
        }
        let can = idle && self.saving.is_none();
        let color = if can { p.on_accent } else { p.muted };
        let save = Button::new(theme::title(tr("Save", "Guardar"), 14.0).color(color));
        if ui.tap_on(can, if can { save.fill(p.accent) } else { save }).clicked() {
            self.save(ui.ctx(), folder);
        }
        if !self.is_pdf() && ui.tap_on(can, Button::new(tr("Copy image", "Copiar imagen"))).clicked() {
            self.select(None);
            let base = self.state.base.as_ref().expect("hay una imagen abierta");
            match self.state.pages[0].flat(&base.image) {
                Ok(image) => ui.ctx().copy_image(color_image(&image)),
                Err(e) => self.error = Some(e),
            }
        }
        ui.separator();
        if button(ui, Icon::ZoomOut, tr("Smaller", "Más pequeño"), false, self.zoom > 1.0) {
            self.zoom = (self.zoom / 1.5).max(1.0);
        }
        if button(ui, Icon::ZoomIn, tr("Larger", "Más grande"), false, self.zoom < 6.0) {
            self.zoom *= 1.5;
        }
        if self.op == Op::PdfEdit && self.state.pages.len() > 1 {
            ui.separator();
            let last = self.state.pages.len() - 1;
            if button(ui, Icon::ChevronLeft, tr("Previous page", "Página anterior"), false, self.page > 0) {
                self.turn_to(self.page - 1);
            }
            ui.label(format!("{} / {}", self.page + 1, last + 1));
            if button(ui, Icon::ChevronRight, tr("Next page", "Página siguiente"), false, self.page < last) {
                self.turn_to(self.page + 1);
            }
        }
    }

    fn save(&mut self, ctx: &egui::Context, folder: Option<&Path>) {
        self.select(None);
        self.settle();
        self.saved = None;
        let state = self.state.clone();
        let all: Vec<_> = self.sources.iter().map(|source| (source.path.clone(), source.bytes.clone())).collect();
        let folder = folder.map(Path::to_path_buf);
        let work = move || {
            let (path, bytes, extension) = if let Some(base) = &state.base {
                let (bytes, extension) = images::save(state.pages[0].flat(&base.image)?, &base.origin.opened)?;
                (base.origin.path.clone(), bytes, extension)
            } else {
                // Solo los documentos que siguen teniendo alguna página.
                let mut pages = state.pages;
                let mut used: Vec<usize> = Vec::new();
                for (doc, _) in pages.iter_mut().filter_map(|page| page.source.as_mut()) {
                    *doc = used.iter().position(|old| old == doc).unwrap_or_else(|| {
                        used.push(*doc);
                        used.len() - 1
                    });
                }
                let sources: Vec<_> = used.iter().map(|&doc| all[doc].1.clone()).collect();
                let first = &all[used.first().copied().unwrap_or(0)].0;
                (first.clone(), press::edited(&sources, &pages)?, "pdf")
            };
            let folder = folder.as_deref().or(path.parent()).unwrap_or(Path::new("."));
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            files::save(folder, &format!("{stem}-{}", tr("edited", "editado")), &format!(".{extension}"), &bytes)
        };
        self.saving = Some((self.state.clone(), apart(ctx, work)));
    }

    fn keys(&mut self, ui: &Ui) {
        // Mientras se escribe, las teclas son del texto.
        if ui.memory(|memory| memory.focused().is_some()) || self.effect.is_some() {
            return;
        }
        let pressed = |modifiers, key| ui.input_mut(|i| i.consume_key(modifiers, key));
        if pressed(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || pressed(Modifiers::COMMAND, Key::Y) {
            self.travel(false);
        } else if pressed(Modifiers::COMMAND, Key::Z) {
            self.travel(true);
        }
        if pressed(Modifiers::NONE, Key::Delete) || pressed(Modifiers::NONE, Key::Backspace) {
            self.erase();
        }
        if pressed(Modifiers::NONE, Key::Escape) {
            self.tool = None;
            self.select(None);
        }
    }

    fn erase(&mut self) {
        if let Some(i) = self.selected.take() {
            self.state.pages[self.page].items.remove(i);
        }
    }

    fn tools_row(&mut self, ui: &mut Ui) {
        const TOOLS: [(Shape, Icon, &str, &str); 10] = [
            (Shape::Text, Icon::Type, "Text", "Texto"),
            (Shape::Pen, Icon::Pen, "Draw", "Dibujar"),
            (Shape::Marker, Icon::Highlighter, "Highlight", "Resaltar"),
            (Shape::Arrow, Icon::MoveUpRight, "Arrow", "Flecha"),
            (Shape::Line, Icon::Slash, "Line", "Línea"),
            (Shape::Frame, Icon::Square, "Rectangle", "Rectángulo"),
            (Shape::Ellipse, Icon::Circle, "Ellipse", "Elipse"),
            (Shape::Number, Icon::ListOrdered, "Numbered step", "Paso numerado"),
            (Shape::Cover, Icon::PaintBucket, "Cover", "Tapar"),
            (Shape::Blocks, Icon::Grid2x2, "Pixelate", "Pixelar"),
        ];
        ui.horizontal_wrapped(|ui| {
            if button(ui, Icon::MousePointer2, tr("Select and move", "Elegir y mover"), self.tool.is_none(), true) {
                self.tool = None;
            }
            for (shape, icon, english, spanish) in TOOLS {
                if shape == Shape::Blocks && self.is_pdf() {
                    continue;
                }
                if button(ui, icon, tr(english, spanish), self.tool == Some(shape), true) {
                    self.select(None);
                    self.tool = Some(shape);
                }
            }
            if button(ui, Icon::ImagePlus, tr("Add an image…", "Añadir una imagen…"), false, true)
                && let Some(path) = files::dialog(images::EXTENSIONS).pick_file()
            {
                self.add_picture(&path);
            }
            let effects = match self.op {
                Op::PhotoEdit => PHOTO,
                Op::ShotEdit => SHOT,
                _ => &[],
            };
            if !effects.is_empty() {
                ui.menu_button(tr("Crop and effects", "Recorte y efectos"), |ui| {
                    ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                        for &op in effects {
                            if ui.tap(effect_name(op)).clicked() {
                                self.begin(op);
                                ui.close();
                            }
                        }
                    });
                });
            }
        });
    }

    /// En medio de la hoja y a un tercio de su tamaño.
    fn add_picture(&mut self, path: &Path) {
        match Picture::open(path) {
            Err(e) => self.error = Some(e),
            Ok(picture) => {
                let page = &self.state.pages[self.page];
                let (w, h) = page.seen();
                let scale = (w / picture.size.0).min(h / picture.size.1) / 3.0;
                let (wide, high) = (picture.size.0 * scale, picture.size.1 * scale);
                let from = ((w - wide) / 2.0, (h - high) / 2.0);
                let mut item = Item::new(Shape::Picture, from, self.style(Shape::Picture), page.turn);
                item.to = (from.0 + wide, from.1 + high);
                item.picture = Some(Arc::new(picture));
                self.add(item);
                self.tool = None;
            }
        }
    }

    fn add(&mut self, item: Item) {
        self.select(None);
        let items = &mut self.state.pages[self.page].items;
        items.push(item);
        self.selected = Some(items.len() - 1);
    }

    fn style_row(&mut self, ui: &mut Ui) {
        let page = &self.state.pages[self.page];
        let chosen = self.selected.and_then(|i| page.items.get(i));
        let Some(shape) = chosen.map(|item| item.shape).or(self.tool) else {
            ui.label(RichText::new(tr(
                "Choose a tool, or click something you added to change it.",
                "Elige una herramienta, o haz clic en algo que hayas puesto para cambiarlo.",
            )));
            return;
        };
        let side = page.size.0.max(page.size.1);
        let mut style = chosen.map_or_else(|| self.style(shape), |item| item.style);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().slider_width = 110.0;
            if !matches!(shape, Shape::Blocks | Shape::Picture) {
                ui.color_edit_button_srgb(&mut style.color).on_hover_text(tr("Color", "Color"));
            }
            let slide = |ui: &mut Ui, label: &str, value: &mut f32, low: f32, high: f32| {
                let id = ui.label(label).id;
                ui.add(Slider::new(value, low..=high).max_decimals(1)).labelled_by(id);
            };
            if matches!(shape, Shape::Pen | Shape::Line | Shape::Arrow | Shape::Frame | Shape::Ellipse) {
                slide(ui, tr("Thickness", "Grosor"), &mut style.thick, 0.5, (side / 30.0).max(4.0));
            }
            if matches!(shape, Shape::Text | Shape::Number | Shape::Blocks) {
                slide(ui, tr("Size", "Tamaño"), &mut style.size, 4.0, (side / 5.0).max(20.0));
            }
            if shape != Shape::Blocks {
                slide(ui, tr("Opacity", "Opacidad"), &mut style.opacity, 5.0, 100.0);
            }
            match shape {
                Shape::Text => drop(ui.checkbox(&mut style.filled, tr("Background", "Fondo"))),
                Shape::Frame | Shape::Ellipse => drop(ui.checkbox(&mut style.filled, tr("Filled", "Relleno"))),
                _ => {}
            }
            if self.selected.is_some() && button(ui, Icon::Trash2, tr("Delete", "Borrar"), false, true) {
                self.erase();
            }
        });
        self.styles.insert(shape, style);
        let Some(item) = self.selected.and_then(|i| self.state.pages[self.page].items.get_mut(i)) else { return };
        item.style = style;
    }

    /// El cuadro donde se escribe, junto a lo escrito.
    fn words(&mut self, ui: &Ui, rect: Rect, scale: f32) {
        let page = &mut self.state.pages[self.page];
        let Some(i) = self.selected.filter(|&i| i < page.items.len()) else { return };
        if !matches!(page.items[i].shape, Shape::Text | Shape::Number) || self.grab.is_some() {
            return;
        }
        let [x, y, w, h] = page.items[i].bounds();
        let corners = [(x, y), (x + w, y + h)].map(|corner| page.shown(&page.items[i], corner));
        let at = pos2(rect.left() + corners[0].0.min(corners[1].0) * scale, rect.top() + corners[0].1.max(corners[1].1) * scale);
        let item = &mut page.items[i];
        egui::Area::new(ui.scope_id().with("words")).fixed_pos(at + vec2(0.0, 8.0)).order(egui::Order::Foreground).show(
            ui,
            |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    let hint = tr("Write here", "Escribe aquí");
                    let edit = if item.shape == Shape::Text {
                        TextEdit::multiline(&mut item.text).desired_rows(2).desired_width(240.0)
                    } else {
                        TextEdit::singleline(&mut item.text).desired_width(60.0)
                    };
                    let edit = ui.add(edit.hint_text(hint));
                    edit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, tr("Text", "Texto")));
                    if self.focus {
                        // Al soltar el botón, egui le quita el foco: hay que esperar a que esté suelto.
                        self.focus = !edit.has_focus() || ui.input(|i| i.pointer.any_down() || i.pointer.any_released());
                        edit.request_focus();
                    }
                });
            },
        );
    }

    fn begin(&mut self, op: Op) {
        self.select(None);
        self.settle();
        let Some(base) = &self.state.base else { return };
        let input = if canvas::moves(op) && !self.state.pages[0].items.is_empty() {
            match self.state.pages[0].flat(&base.image) {
                Ok(image) => Arc::new(image),
                Err(e) => return self.error = Some(e),
            }
        } else {
            base.image.clone()
        };
        self.tool = None;
        self.effect = Some(Effect { op, values: forms::defaults(op), input, asked: None, waiting: None, result: None });
    }

    fn effect_row(&mut self, ui: &mut Ui, p: &Palette) {
        let Some(effect) = &mut self.effect else { return };
        ui.label(RichText::new(effect_name(effect.op)).strong());
        if effect.op.has_areas() {
            ui.label(RichText::new(tr("Drag over the image.", "Arrastra sobre la imagen.")).color(p.muted));
        }
        settings::form(ui, effect.op, &mut effect.values, true);
        if let Some(Err(e)) = &effect.result {
            // Todavía no se ha marcado nada: es una indicación, no un fallo.
            let waiting = effect.op.has_areas() && effect.values[0].trim().is_empty();
            ui.label(RichText::new(e).color(if waiting { p.muted } else { p.error }));
        }
        let done = effect.waiting.is_none() && effect.asked.as_ref() == Some(&effect.values);
        let can = done && matches!(effect.result, Some(Ok(_)));
        let (mut apply, mut leave) = (false, false);
        ui.horizontal(|ui| {
            apply = ui.tap_on(can, Button::new(RichText::new(tr("Apply", "Aplicar")).strong())).clicked();
            leave = ui.tap(tr("Cancel", "Cancelar")).clicked();
            if !done {
                ui.spinner();
            }
        });
        if apply && let Some(Effect { op, result: Some(Ok(image)), .. }) = self.effect.take() {
            let page = &mut self.state.pages[0];
            page.size = (image.width() as f32, image.height() as f32);
            if canvas::moves(op) {
                page.items.clear();
            }
            self.state.base.as_mut().expect("hay una imagen abierta").image = image;
            self.settle();
        } else if leave {
            self.effect = None;
        }
    }

    /// Las páginas en pequeño: elegir, ordenar, girar, repetir y quitar.
    fn strip(&mut self, ui: &mut Ui, p: &Palette) {
        let count = self.state.pages.len();
        let mut go = self.page;
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{} / {count}", self.page + 1));
            let page = self.page;
            if button(ui, Icon::ArrowLeft, tr("Move back", "Mover antes"), false, page > 0) {
                self.select(None);
                self.state.pages.swap(page, page - 1);
                go = page - 1;
            }
            if button(ui, Icon::ArrowRight, tr("Move forward", "Mover después"), false, page + 1 < count) {
                self.select(None);
                self.state.pages.swap(page, page + 1);
                go = page + 1;
            }
            if button(ui, Icon::RotateCw, tr("Turn to the right", "Girar a la derecha"), false, true) {
                let turn = &mut self.state.pages[page].turn;
                *turn = (*turn + 90) % 360;
            }
            if button(ui, Icon::Copy, tr("Duplicate", "Duplicar"), false, true) {
                self.select(None);
                self.state.pages.insert(page + 1, self.state.pages[page].clone());
                go = page + 1;
            }
            if button(ui, Icon::FilePlus, tr("Add a blank page", "Añadir una página en blanco"), false, true) {
                self.select(None);
                let size = self.state.pages[page].seen();
                self.state.pages.insert(page + 1, Page::new(None, size));
                go = page + 1;
            }
            if button(ui, Icon::Trash2, tr("Remove this page", "Quitar esta página"), false, count > 1) {
                self.select(None);
                self.state.pages.remove(page);
                go = page.min(count - 2);
            }
        });
        let count = self.state.pages.len();
        let step = THUMB + 10.0;
        let mut moved = None;
        ScrollArea::horizontal().id_salt("strip").auto_shrink([false, true]).show_viewport(ui, |ui, view| {
            let (row, _) = ui.allocate_exact_size(vec2(step * count as f32, THUMB + 6.0), Sense::hover());
            // Solo las que se ven: un documento puede tener cientos.
            let first = (view.left() / step).max(0.0) as usize;
            for i in first..count.min((view.right() / step) as usize + 1) {
                let page = &self.state.pages[i];
                let cell = Rect::from_min_size(row.min + vec2(step * i as f32, 0.0), vec2(THUMB, THUMB));
                let (w, h) = page.seen();
                let scale = THUMB / w.max(h);
                let rect = Rect::from_center_size(cell.center(), vec2(w * scale, h * scale));
                let response = ui.interact(cell, ui.scope_id().with(("page", i)), Sense::click_and_drag());
                let label = format!("{} {}", tr("Page", "Página"), i + 1);
                response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, i == self.page, &label));
                ui.painter().rect_filled(rect, 2.0, Color32::WHITE);
                if let Some(small) = page.source.and_then(|source| self.thumbs.get(&source)) {
                    paint(ui, small.id(), rect, page.turn);
                }
                let current = i == go;
                let edge = if current { Stroke::new(2.5, p.accent) } else { Stroke::new(1.0, p.border) };
                ui.painter().rect_stroke(rect, 2.0, edge, StrokeKind::Outside);
                let tag = Rect::from_min_size(rect.min, vec2(24.0, 16.0));
                ui.painter().rect_filled(tag, 2.0, Color32::from_black_alpha(170));
                let number = (i + 1).to_string();
                ui.painter().text(tag.center(), Align2::CENTER_CENTER, number, FontId::proportional(11.0), Color32::WHITE);
                if response.clicked() {
                    go = i;
                }
                if response.drag_started() {
                    DragAndDrop::set_payload(ui.ctx(), i);
                }
                if response.dnd_hover_payload::<usize>().is_some() {
                    ui.painter().rect_stroke(cell, 2.0, Stroke::new(2.0, p.accent), StrokeKind::Outside);
                }
                if let Some(from) = response.dnd_release_payload::<usize>() {
                    moved = Some((*from, i));
                }
                if go != self.page && i == go {
                    ui.scroll_to_rect(cell, None);
                }
            }
        });
        if let Some((from, to)) = moved.filter(|(from, to)| from != to && *from < count) {
            self.select(None);
            let page = self.state.pages.remove(from);
            self.state.pages.insert(to, page);
            go = to;
        }
        if go != self.page {
            self.turn_to(go);
        }
    }

    /// La hoja dibujada, o en camino.
    fn texture(&mut self, ctx: &egui::Context, wanted: f32) -> Option<(TextureId, i64)> {
        if let Some(image) = self.image() {
            let key = (address(&image), 0, 0);
            if self.base.as_ref().is_none_or(|(old, _)| *old != key) {
                let most = image.width().max(image.height()) as f32;
                let picture = if most > LARGEST {
                    let small = |side: u32| ((side as f32 * LARGEST / most) as u32).max(1);
                    color_image(&imageops::thumbnail(&*image, small(image.width()), small(image.height())))
                } else {
                    color_image(&image)
                };
                self.base = Some((key, ctx.load_texture("sheet", picture, SMOOTH)));
            }
            return self.base.as_ref().map(|(_, texture)| (texture.id(), 0));
        }
        if let Some((key, drawing)) = &self.drawing
            && let Some(done) = ready(drawing)
        {
            match done {
                Ok(picture) => self.base = Some((*key, ctx.load_texture("sheet", picture, SMOOTH))),
                Err(e) => self.error = Some(e),
            }
            self.drawing = None;
        }
        let page = &self.state.pages[self.page];
        let (doc, number) = page.source?;
        // De escalón en escalón, para no dibujarla otra vez con cada cambio de la ventana.
        let key = (doc, number, ((wanted / 400.0).ceil() * 400.0).min(LARGEST) as u32);
        let known = self.base.as_ref().is_some_and(|(old, _)| *old == key);
        let failed = self.error.is_some();
        if !known && self.drawing.is_none() && !failed {
            let bytes = self.sources[doc].bytes.clone();
            let work = move || Paper::open(bytes)?.fit(number, key.2 as f32).map(|image| color_image(&image));
            self.drawing = Some((key, apart(ctx, work)));
        }
        // Mientras, la misma página a otro tamaño, o la pequeña.
        let close = self.base.as_ref().filter(|(old, _)| (old.0, old.1) == (doc, number)).map(|(_, texture)| texture);
        close.or_else(|| self.thumbs.get(&(doc, number))).map(|texture| (texture.id(), page.turn))
    }

    fn sheet(&mut self, ui: &mut Ui, p: &Palette) {
        let image = self.image();
        let size = match (&self.effect, &image) {
            (Some(_), Some(image)) => (image.width() as f32, image.height() as f32),
            _ => self.state.pages[self.page].seen(),
        };
        let room = vec2(ui.available_width(), (ui.available_height() - 6.0).max(340.0));
        let fit = (room.x / size.0).min(room.y / size.1);
        // Una imagen pequeña no se agranda hasta verse borrosa.
        let scale = if image.is_some() { fit.min(2.0) } else { fit } * self.zoom;
        let area = ScrollArea::both()
            .id_salt("sheet")
            .max_height(room.y)
            .scroll_source(egui::scroll_area::ScrollSource { drag: egui::scroll_area::DragScroll::Never, ..Default::default() });
        area.show(ui, |ui| {
            let whole = vec2(size.0 * scale, size.1 * scale);
            let (outer, response) = ui.allocate_exact_size(whole.max(vec2(ui.available_width(), 0.0)), Sense::click_and_drag());
            let rect = Rect::from_center_size(outer.center(), whole);
            let label = tr("Sheet", "Hoja");
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Canvas, true, label));
            let pixels = ui.ctx().pixels_per_point();
            ui.painter().rect_filled(rect, 0.0, if self.is_pdf() { Color32::WHITE } else { p.surface });
            if let Some((texture, turn)) = self.texture(ui.ctx(), whole.max_elem() * pixels) {
                paint(ui, texture, rect, turn);
            }
            if self.effect.as_ref().is_none_or(|effect| !canvas::moves(effect.op)) {
                self.overlay(ui, rect, scale * pixels);
            }
            ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, p.border), StrokeKind::Outside);
            #[cfg(test)]
            ui.data_mut(|data| data.insert_temp(egui::Id::unique("test-sheet"), (rect, scale)));
            let point = |pos: Pos2| ((pos.x - rect.left()) / scale, (pos.y - rect.top()) / scale);
            self.pointer(ui, &response, point, scale);
            self.marks(&mut ui.new_child(UiBuilder::new().max_rect(outer)), rect, scale, p);
            self.words(ui, rect, scale);
        });
    }

    fn overlay(&mut self, ui: &Ui, rect: Rect, scale: f32) {
        let base = self.state.base.as_ref().map(|base| base.image.clone());
        let page = &self.state.pages[self.page];
        if page.items.is_empty() {
            return;
        }
        let most = LARGEST.min(if base.is_some() { page.size.0.max(page.size.1) } else { LARGEST });
        let scale = scale.min(most / page.size.0.max(page.size.1));
        let from = base.as_ref().map_or(0, address);
        if self.over.as_ref().is_none_or(|(old, at, image, _)| old != page || *at != scale || *image != from) {
            match page.overlay(base.as_deref(), scale) {
                Ok(image) => {
                    let texture = ui.ctx().load_texture("over", color_image(&image), SMOOTH);
                    self.over = Some((page.clone(), scale, from, texture));
                }
                Err(e) => return self.error = Some(e),
            }
        }
        if let Some((.., texture)) = &self.over {
            paint(ui, texture.id(), rect, 0);
        }
    }

    fn pointer(&mut self, ui: &Ui, response: &egui::Response, point: impl Fn(Pos2) -> canvas::Point, scale: f32) {
        let (pressed, down, at) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.interact_pos()));
        let Some(p) = at.map(point) else { return };
        let near = 7.0 / scale;
        if pressed && response.contains_pointer() {
            // Lo que se estuviera escribiendo se da por acabado.
            ui.memory_mut(|memory| memory.focused().into_iter().for_each(|id| memory.surrender_focus(id)));
            self.press(p, near);
        }
        if response.hovered() {
            let icon = if self.tool.is_some() || self.effect.as_ref().is_some_and(|effect| effect.op.has_areas()) {
                CursorIcon::Crosshair
            } else if self.effect.is_none() && self.state.pages[self.page].hit(p, near).is_some() {
                CursorIcon::Move
            } else {
                CursorIcon::Default
            };
            ui.set_cursor_icon(icon);
        }
        let Some(grab) = self.grab else { return };
        if down {
            self.pull(grab, p, scale);
        } else {
            self.grab = None;
            self.release(grab, scale);
        }
    }

    fn press(&mut self, p: canvas::Point, near: f32) {
        if let Some(effect) = &self.effect {
            if effect.op.has_areas() {
                self.grab = Some(Grab::Area(p, p));
            }
            return;
        }
        let page = &self.state.pages[self.page];
        if let Some(item) = self.selected.and_then(|i| page.items.get(i)) {
            let local = page.local(item, p);
            let close = |h: &canvas::Point| (h.0 - local.0).hypot(h.1 - local.1) <= near * 1.4;
            if let Some(handle) = item.handles().iter().position(close) {
                self.grab = Some(Grab::Handle(handle));
                return;
            }
            // Con el lápiz se puede seguir dibujando sobre el trazo anterior.
            if item.touches(local, near) && self.tool != Some(Shape::Pen) {
                self.grab = Some(Grab::Move(p));
                return;
            }
        }
        let Some(shape) = self.tool else {
            let hit = page.hit(p, near);
            self.grab = hit.map(|_| Grab::Move(p));
            // Los índices cambian si se quita un texto vacío, pero nunca el de lo que se acaba de tocar.
            self.select(hit);
            return;
        };
        let mut item = Item::new(shape, p, self.style(shape), page.turn);
        match shape {
            Shape::Text => {
                // Que el cursor quede a la altura de la primera línea.
                item.from.1 -= item.style.size * 0.6;
                self.add(item);
                (self.tool, self.focus) = (None, true);
            }
            Shape::Number => {
                let used = self.state.pages.iter().flat_map(|page| &page.items).filter(|item| item.shape == Shape::Number);
                item.text = (used.filter_map(|item| item.text.parse::<u32>().ok()).max().unwrap_or(0) + 1).to_string();
                self.add(item);
                self.grab = Some(Grab::Move(p));
            }
            _ => {
                self.add(item);
                self.grab = Some(Grab::Draw);
            }
        }
    }

    fn pull(&mut self, grab: Grab, p: canvas::Point, scale: f32) {
        if let Grab::Area(from, _) = grab {
            self.grab = Some(Grab::Area(from, p));
            return;
        }
        let page = &mut self.state.pages[self.page];
        let Some(i) = self.selected.filter(|&i| i < page.items.len()) else { return self.grab = None };
        let local = page.local(&page.items[i], p);
        match grab {
            Grab::Draw if page.items[i].shape == Shape::Pen => {
                let points = &mut page.items[i].points;
                if points.last().is_none_or(|last| (last.0 - local.0).hypot(last.1 - local.1) * scale > 1.5) {
                    points.push(local);
                }
            }
            Grab::Draw => page.items[i].to = local,
            Grab::Handle(handle) => page.items[i].pull(handle, local),
            Grab::Move(last) => {
                let last = page.local(&page.items[i], last);
                page.items[i].shift(local.0 - last.0, local.1 - last.1);
                self.grab = Some(Grab::Move(p));
            }
            Grab::Area(..) => {}
        }
    }

    fn release(&mut self, grab: Grab, scale: f32) {
        match grab {
            Grab::Draw => {
                let empty = self.selected.and_then(|i| self.state.pages[self.page].items.get(i));
                if empty.is_some_and(|item| item.is_empty(4.0 / scale)) {
                    self.erase();
                }
            }
            Grab::Area(a, b) => {
                let Some(effect) = &mut self.effect else { return };
                let (w, h) = (effect.input.width() as f32, effect.input.height() as f32);
                let (x0, x1) = (a.0.min(b.0).clamp(0.0, w).round(), a.0.max(b.0).clamp(0.0, w).round());
                let (y0, y1) = (a.1.min(b.1).clamp(0.0, h).round(), a.1.max(b.1).clamp(0.0, h).round());
                if (x1 - x0).min(y1 - y0) * scale < 4.0 || x1 <= x0 || y1 <= y0 {
                    return;
                }
                let zone = format!("{x0}, {y0}, {}, {}", x1 - x0, y1 - y0);
                let areas = &mut effect.values[0];
                if effect.op.has_one_area() || areas.trim().is_empty() {
                    *areas = zone;
                } else {
                    *areas = format!("{}\n{zone}", areas.trim_end());
                }
            }
            Grab::Handle(_) | Grab::Move(_) => {}
        }
    }

    /// Lo que no se guarda: el contorno de lo elegido y la zona que se marca.
    fn marks(&self, ui: &mut Ui, rect: Rect, scale: f32, p: &Palette) {
        let pos = |(x, y): canvas::Point| pos2(rect.left() + x * scale, rect.top() + y * scale);
        if let Some(effect) = &self.effect {
            let dragged = match self.grab {
                Some(Grab::Area(a, b)) => Some(Rect::from_two_pos(pos(a), pos(b)).intersect(rect)),
                _ if effect.op == Op::Crop => {
                    let form = Form { op: effect.op, values: &effect.values };
                    let area = pixels::crop_area(&form, &effect.input).ok();
                    area.map(|area| area.map(|n| n as f32))
                        .map(|[x, y, w, h]| Rect::from_two_pos(pos((x, y)), pos((x + w, y + h))))
                }
                _ => None,
            };
            if let Some(area) = dragged {
                shade(ui, rect, area);
            }
            return;
        }
        let page = &self.state.pages[self.page];
        let Some(item) = self.selected.and_then(|i| page.items.get(i)) else { return };
        let painter = ui.painter();
        if !item.is_line() {
            let [x, y, w, h] = item.bounds();
            let corners = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)].map(|corner| pos(page.shown(item, corner)));
            painter.add(Drawn::closed_line(corners.to_vec(), Stroke::new(1.5, p.accent)));
        }
        for handle in item.handles() {
            painter.circle(pos(page.shown(item, handle)), 5.0, Color32::WHITE, Stroke::new(1.5, p.accent));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, PointerButton, RawInput};
    use image::Rgba;

    /// La ventana de mentira donde se mueve el ratón.
    struct Desk {
        ctx: egui::Context,
        editor: Editor,
        time: f64,
        palette: Palette,
        folder: PathBuf,
    }

    impl Desk {
        fn new(op: Op, name: &str, bytes: &[u8]) -> Desk {
            let folder = std::env::temp_dir().join(format!("naica-editor-{name}"));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            let path = folder.join(name);
            std::fs::write(&path, bytes).unwrap();
            let ctx = egui::Context::default();
            let palette = theme::palette(&ctx, Default::default(), Default::default());
            theme::install(&ctx, &palette);
            let mut desk = Desk { editor: Editor::new(op), ctx, time: 0.0, palette, folder };
            desk.editor.open(&desk.ctx, &[path]);
            assert_eq!(desk.editor.error, None);
            desk.frame(vec![]);
            desk
        }

        fn frame(&mut self, events: Vec<Event>) {
            self.time += 0.1;
            let screen = Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 900.0)));
            let input = RawInput { screen_rect: screen, time: Some(self.time), events, ..Default::default() };
            let mut out = self.ctx.run_ui(input, |ui| drop(self.editor.show(ui, None, &self.palette, |_| {})));
            out.textures_delta.clear();
        }

        fn wait(&mut self, done: impl Fn(&Editor) -> bool) {
            for _ in 0..2000 {
                self.frame(vec![]);
                if done(&self.editor) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            panic!("no acaba");
        }

        /// De un punto a otro de la hoja.
        fn drag(&mut self, from: canvas::Point, to: canvas::Point) {
            let (rect, scale) = self.sheet();
            let pos = |(x, y): canvas::Point| pos2(rect.left() + x * scale, rect.top() + y * scale);
            let button =
                |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            self.frame(vec![Event::PointerMoved(pos(from))]);
            self.frame(vec![button(pos(from), true)]);
            self.frame(vec![Event::PointerMoved(pos(((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0)))]);
            self.frame(vec![Event::PointerMoved(pos(to))]);
            self.frame(vec![button(pos(to), false)]);
            (0..6).for_each(|_| self.frame(vec![]));
        }

        fn sheet(&self) -> (Rect, f32) {
            self.ctx.data(|data| data.get_temp(egui::Id::unique("test-sheet"))).unwrap()
        }

        fn key(&mut self, key: Key, modifiers: Modifiers) {
            self.frame(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }]);
        }

        fn items(&self) -> &[Item] {
            &self.editor.state.pages[self.editor.page].items
        }
    }

    fn png() -> Vec<u8> {
        crate::draw::png(&RgbaImage::from_pixel(400, 300, Rgba([240, 240, 240, 255]))).unwrap()
    }

    #[test]
    fn a_photo_is_drawn_on_undone_and_saved() {
        let mut desk = Desk::new(Op::PhotoEdit, "foto.png", &png());
        assert!(!desk.editor.unsaved());
        desk.editor.tool = Some(Shape::Arrow);
        desk.drag((50.0, 50.0), (200.0, 150.0));
        assert_eq!(desk.items().len(), 1);
        let near = |a: canvas::Point, b: canvas::Point| (a.0 - b.0).abs() < 1.5 && (a.1 - b.1).abs() < 1.5;
        assert!(near(desk.items()[0].from, (50.0, 50.0)) && near(desk.items()[0].to, (200.0, 150.0)));
        // Tirar del extremo, y luego moverla entera.
        desk.drag((200.0, 150.0), (250.0, 50.0));
        assert!(near(desk.items()[0].from, (50.0, 50.0)) && near(desk.items()[0].to, (250.0, 50.0)));
        desk.editor.tool = None;
        desk.drag((150.0, 50.0), (150.0, 100.0));
        assert!(near(desk.items()[0].from, (50.0, 100.0)) && near(desk.items()[0].to, (250.0, 100.0)));
        assert_eq!(desk.editor.undo.len(), 3);
        desk.key(Key::Z, Modifiers::COMMAND);
        assert!(near(desk.items()[0].to, (250.0, 50.0)));
        desk.key(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT);
        assert!(near(desk.items()[0].to, (250.0, 100.0)));
        // Un clic suelto con una herramienta no deja nada.
        desk.editor.tool = Some(Shape::Frame);
        desk.drag((300.0, 200.0), (300.0, 200.0));
        assert_eq!(desk.items().len(), 1);
        // Un texto: se escribe sin más, y vacío no se queda.
        desk.editor.tool = Some(Shape::Text);
        desk.drag((60.0, 200.0), (60.0, 200.0));
        desk.frame(vec![Event::Text("naica".into())]);
        assert_eq!(desk.items()[1].text, "naica");
        desk.editor.tool = Some(Shape::Text);
        desk.drag((300.0, 40.0), (300.0, 40.0));
        assert_eq!(desk.items().len(), 3);
        desk.drag((380.0, 280.0), (380.0, 280.0));
        assert_eq!(desk.items().len(), 2);
        assert!(desk.editor.unsaved());
        let (ctx, folder) = (desk.ctx.clone(), desk.folder.clone());
        desk.editor.save(&ctx, None);
        desk.wait(|editor| editor.saving.is_none());
        assert_eq!(desk.editor.error, None);
        assert!(!desk.editor.unsaved());
        let path = desk.editor.saved.clone().unwrap();
        assert_eq!(path.parent(), Some(folder.as_path()));
        let saved = images::open(&std::fs::read(path).unwrap()).unwrap().picture;
        let ink = saved.get_pixel(150, 100);
        assert!(saved.dimensions() == (400, 300) && ink[2] < 120 && ink[3] == 255, "{ink:?}");
        assert_eq!(std::fs::read(folder.join("foto.png")).unwrap(), png());
    }

    #[test]
    fn effects_wait_to_be_applied() {
        let mut desk = Desk::new(Op::PhotoEdit, "efecto.png", &png());
        desk.editor.tool = Some(Shape::Cover);
        desk.drag((10.0, 10.0), (60.0, 60.0));
        desk.editor.begin(Op::Crop);
        desk.frame(vec![]);
        desk.drag((0.0, 0.0), (100.0, 80.0));
        assert_eq!(desk.editor.effect.as_ref().unwrap().values[0], "0, 0, 100, 80");
        desk.wait(|editor| editor.effect.as_ref().is_some_and(|e| e.waiting.is_none() && e.asked.as_ref() == Some(&e.values)));
        assert_eq!(desk.editor.state.pages[0].size, (400.0, 300.0));
        let effect = desk.editor.effect.take().unwrap();
        let image = effect.result.unwrap().unwrap();
        // Lo de encima va dentro del recorte.
        assert_eq!((image.dimensions(), image.get_pixel(30, 30).0), ((100, 80), [17, 17, 17, 255]));
    }

    #[test]
    fn pdf_pages_are_moved_and_written_on() {
        let page = |text: &str| press::svg((300.0, 400.0), &format!(r#"<text x="20" y="40">{text}</text>"#));
        let source = crate::draw::pdf(&[page("uno"), page("dos")]).unwrap();
        let mut desk = Desk::new(Op::PdfStudio, "hojas.pdf", &source);
        desk.wait(|editor| editor.thumbs.len() == 2 && editor.base.is_some());
        desk.editor.state.pages.swap(0, 1);
        desk.editor.state.pages[0].turn = 90;
        desk.editor.tool = Some(Shape::Text);
        desk.frame(vec![]);
        desk.drag((50.0, 100.0), (50.0, 100.0));
        desk.frame(vec![Event::Text("nota".into())]);
        let ctx = desk.ctx.clone();
        // Un segundo documento, que se añade detrás.
        let other = desk.folder.join("otro.pdf");
        std::fs::write(&other, crate::draw::pdf(&[page("tres")]).unwrap()).unwrap();
        desk.editor.open(&ctx, &[other]);
        desk.editor.save(&ctx, None);
        desk.wait(|editor| editor.saving.is_none());
        assert_eq!(desk.editor.error, None);
        let saved = std::fs::read(desk.editor.saved.clone().unwrap()).unwrap();
        let paper = Paper::open(Arc::new(saved)).unwrap();
        assert_eq!((paper.len(), paper.size(0)), (3, (400.0, 300.0)));
        for (i, text) in [(0, "dos"), (0, "nota"), (1, "uno"), (2, "tres")] {
            assert!(paper.text(i).contains(text), "{i} {text}");
        }
    }
}
