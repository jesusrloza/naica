//! La mesa de trabajo: ajustes a la izquierda y, a la derecha, cómo va quedando la imagen. Se calcula aparte, para que
//! mover una barra no pare la ventana.
use crate::editor::button;
use crate::forms::{Answer, Form};
use crate::lang::tr;
use crate::media;
use crate::pixels::{self, PROPORTIONS};
use crate::press::{self, Look};
use crate::render;
use crate::sound::Player;
use crate::studio::{self, Source};
use crate::theme::{Palette, Springy};
use crate::tools::Op;
use eframe::egui::{
    self, Button, Color32, ColorImage, DragValue, Id, Image, Key, Pos2, Rect, Scene, Sense, Slider, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Ui, pos2, vec2,
};
use image::RgbaImage;
use lucide_icons::Icon;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

pub fn color_image(picture: &RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([picture.width() as usize, picture.height() as usize], picture.as_raw())
}

/// Las imágenes abiertas y con qué se abrieron: archivos y tamaño de cada una en la hoja de contactos.
type Opened = ((Vec<PathBuf>, String), Arc<Vec<Source>>);

struct Made {
    sources: Option<Opened>,
    answer: Known,
    preview: Option<ColorImage>,
    /// De un documento: la página que se enseña, cuántas hay y lo que mide en puntos.
    page: Option<Shown>,
    /// Las páginas en pequeño, para ordenarlas.
    small: Vec<ColorImage>,
    /// Con qué se escucha.
    listen: Option<Command>,
    /// Algo que decir de lo que se ve.
    note: String,
}

/// Se enseña más pequeña de lo que es: sin niveles intermedios, las letras salen dentadas.
pub const SMOOTH: TextureOptions = TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));

type Shown = (usize, usize, (f32, f32));
type Known = Arc<Result<Answer, String>>;

pub struct Bench {
    /// La que se enseña, si cada una se hace por separado.
    pub chosen: usize,
    sources: Option<Opened>,
    /// Con qué se hizo, o se está haciendo, `answer`.
    asked: Option<(Op, Vec<String>, Vec<PathBuf>)>,
    /// La página que se enseña, y la que se está pidiendo.
    page: usize,
    drawn: usize,
    total: usize,
    points: (f32, f32),
    small: Vec<TextureHandle>,
    /// A pantalla completa.
    pub presenting: bool,
    waiting: Option<Receiver<Made>>,
    pub answer: Option<Known>,
    texture: Option<TextureHandle>,
    note: String,
    drag: Option<Pos2>,
    /// La parte que se ve en el visor.
    view: Rect,
    /// Lo que se puede oír, y lo que suena.
    listen: Option<Command>,
    player: Player,
    /// ffplay no se pudo abrir.
    silent: Option<String>,
}

impl Default for Bench {
    fn default() -> Self {
        Bench {
            chosen: 0,
            sources: None,
            asked: None,
            page: 0,
            drawn: 0,
            total: 0,
            points: (0.0, 0.0),
            small: Vec::new(),
            presenting: false,
            waiting: None,
            answer: None,
            texture: None,
            note: String::new(),
            drag: None,
            view: Rect::ZERO,
            listen: None,
            player: Player::default(),
            silent: None,
        }
    }
}

impl Bench {
    pub fn clear(&mut self) {
        // Las imágenes abiertas se quedan: la siguiente herramienta suele usar las mismas.
        *self = Bench { sources: self.sources.take(), chosen: self.chosen, page: self.page, ..Default::default() };
    }

    /// Recoge lo que se ha terminado y, si algo ha cambiado, empieza otra vez. `true` si hay respuesta nueva.
    pub fn update(&mut self, ctx: &egui::Context, op: Op, values: &[String], files: &[PathBuf]) -> bool {
        let mut fresh = false;
        if let Some(waiting) = &self.waiting {
            match waiting.try_recv() {
                Err(TryRecvError::Empty) => return false,
                Ok(made) => {
                    self.sources = made.sources;
                    self.note = made.note;
                    let before = self.texture.as_ref().map(TextureHandle::resolution);
                    self.texture = made.preview.map(|image| ctx.load_texture("bench", image, SMOOTH));
                    // Lado a lado mide el doble: lo que se veía ya no vale.
                    if op == Op::CompareImages && before != self.texture.as_ref().map(TextureHandle::resolution) {
                        self.view = Rect::ZERO;
                    }
                    if let Some(Ok(old)) = self.answer.as_deref() {
                        gif(old).inspect(|(uri, _)| ctx.forget_image(uri));
                    }
                    self.answer = Some(made.answer);
                    self.listen = made.listen;
                    if let Some((page, total, points)) = made.page {
                        // Mientras se dibujaba se ha podido pedir otra.
                        if self.page == self.drawn {
                            self.page = page;
                        }
                        (self.drawn, self.total, self.points) = (page, total, points);
                    } else {
                        self.total = 0;
                    }
                    if !made.small.is_empty() {
                        let load = |image| ctx.load_texture("page", image, SMOOTH);
                        self.small = made.small.into_iter().map(load).collect();
                    }
                    fresh = true;
                }
                Err(TryRecvError::Disconnected) => {
                    let failed = Err(tr("Unexpected error", "Error inesperado").into());
                    (self.answer, self.texture) = (Some(Arc::new(failed)), None);
                    fresh = true;
                }
            }
            self.waiting = None;
        }
        self.chosen = self.chosen.min(files.len().saturating_sub(1));
        let paths = if op.uses_all() { files } else { files.get(self.chosen..=self.chosen).unwrap_or(&[]) }.to_vec();
        if paths.is_empty() {
            let had = self.answer.is_some();
            self.clear();
            self.sources = None;
            return had;
        }
        let now = Some((op, values.to_vec(), paths.clone()));
        if self.asked == now && self.page == self.drawn {
            return fresh;
        }
        if self.asked.as_ref().is_some_and(|asked| asked.2 != paths) {
            (self.page, self.small) = (0, Vec::new());
        }
        // Pasar de página no cambia la respuesta.
        let known = if self.asked == now { self.answer.clone() } else { None };
        self.asked = now;
        self.drawn = self.page;
        let page = self.page;
        let small = op == Op::PdfOrganize && self.small.is_empty();
        let (sender, waiting) = channel();
        self.waiting = Some(waiting);
        let (values, ctx, opened) = (values.to_vec(), ctx.clone(), self.sources.take());
        let most = match op {
            Op::Viewer | Op::CompareImages => ctx.input(|i| i.max_texture_side).min(8192) as u32,
            Op::PdfView | Op::PdfPresent => 2600,
            _ => 1600,
        };
        std::thread::spawn(move || {
            let form = Form { op, values: &values };
            let work = std::panic::AssertUnwindSafe(|| {
                if op.opens_media() {
                    make_media(&form, &paths, page, most)
                } else if op.opens_pdf() {
                    make_pdf(&form, &paths, known, page, small, most)
                } else {
                    make(&form, paths, opened, known, page, most)
                }
            });
            let failed = |_| Made {
                sources: None,
                preview: None,
                answer: Arc::new(Err(tr("Unexpected error with this file", "Error inesperado con este archivo").into())),
                page: None,
                small: Vec::new(),
                listen: None,
                note: String::new(),
            };
            let _ = sender.send(std::panic::catch_unwind(work).unwrap_or_else(failed));
            drop(sender);
            ctx.request_repaint();
        });
        fresh
    }

    pub fn show(&mut self, ui: &mut Ui, op: Op, values: &mut [String], palette: &Palette) {
        if self.waiting.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
        if self.waiting.is_some() && self.texture.is_none() {
            ui.spinner();
        }
        if op == Op::PdfOrganize {
            self.organize(ui, values);
            return;
        }
        if op.opens_media() {
            self.media(ui, op, values, palette);
        } else if self.total > 1 {
            self.pager(ui, op);
        }
        if op == Op::PdfPresent && self.total > 0 && ui.tap(tr("Present full screen", "Presentar a pantalla completa")).clicked()
        {
            self.presenting = true;
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        }
        if let Some(Ok(answer)) = self.answer.as_deref()
            && let Some((uri, bytes)) = gif(answer)
        {
            let image = Image::from_bytes(uri, bytes.clone()).max_width(ui.available_width()).max_height(room(ui));
            ui.add(image);
            return;
        }
        let Some(texture) = &self.texture else { return };
        let size = texture.resolution_vec2();
        if matches!(op, Op::Viewer | Op::PdfView | Op::CompareImages) {
            // Los mismos límites que la rueda.
            let scale = ui.available_width() / self.view.width();
            ui.horizontal(|ui| {
                let mut by = 1.0;
                if button(ui, Icon::ZoomOut, tr("Zoom out", "Alejar"), false, scale > 0.01) {
                    by = 1.5;
                }
                if button(ui, Icon::ZoomIn, tr("Zoom in", "Acercar"), false, scale < 20.0) {
                    by = 1.0 / 1.5;
                }
                if by != 1.0 {
                    self.view = Rect::from_center_size(self.view.center(), self.view.size() * by);
                }
                if ui.tap(tr("Fit", "Ver entera")).clicked() {
                    self.view = Rect::ZERO;
                }
                if op == Op::CompareImages
                    && let Some(Ok(Answer::Image(image))) = self.answer.as_deref()
                {
                    let (width, height) = image.dimensions();
                    ui.label(egui::RichText::new(format!("{width} × {height}")).size(13.0).color(palette.muted));
                    ui.label(&self.note);
                }
                if self.waiting.is_some() {
                    ui.spinner();
                }
            });
            let height = room(ui);
            ui.label(
                egui::RichText::new(tr(
                    "Wheel with Ctrl to zoom, drag to move, double click to fit.",
                    "Rueda con Ctrl para acercar, arrastra para mover y doble clic para verla entera.",
                ))
                .size(13.0)
                .color(palette.muted),
            );
            ui.allocate_ui(vec2(ui.available_width(), height), |ui| {
                let scene = Scene::new().zoom_range(0.01..=20.0);
                let shown = scene
                    .show(ui, &mut self.view, |ui| ui.add(Image::from_texture((texture.id(), size)).fit_to_exact_size(size)));
                if shown.response.double_clicked() {
                    self.view = Rect::ZERO;
                }
            });
            return;
        }
        let scale = (ui.available_width() / size.x).min(room(ui) / size.y).min(1.0);
        let sense = if op.has_areas() || op == Op::AudioTrim { Sense::drag() } else { Sense::hover() };
        let (rect, response) = ui.allocate_exact_size(size * scale, sense);
        Image::from_texture(texture).paint_at(ui, rect);
        if op == Op::AudioTrim {
            self.stretch(ui, values, rect, &response, palette);
        }
        // La medida real, aunque aquí se vea reducida.
        let real = match self.answer.as_deref() {
            Some(Ok(Answer::Image(image) | Answer::Files(_, image))) if self.total == 0 => Some(image.dimensions()),
            _ => None,
        };
        let whole = self.sources.as_ref().and_then(|(_, sources)| sources.first()).map(|source| &source.opened.picture);
        let measures = if op.opens_pdf() || op.opens_media() {
            Some((self.points.0.round() as u32, self.points.1.round() as u32)).filter(|(w, h)| *w > 0 && *h > 0)
        } else {
            whole.map(RgbaImage::dimensions)
        };
        if op.has_areas()
            && let Some(measures) = measures
        {
            let form = Form { op, values };
            if matches!(op, Op::PdfCrop | Op::PdfShot)
                && let Ok((page, [x, y, w, h])) = press::area(form.text(0))
                && page == self.drawn
            {
                let scale = rect.width() / self.points.0;
                let inner = Rect::from_min_size(rect.min + vec2(x, y) * scale, vec2(w, h) * scale).intersect(rect);
                shade(ui, rect, inner);
            }
            if op == Op::Crop
                && let Some(whole) = whole
                && let Ok([x, y, w, h]) = pixels::crop_area(&form, whole)
            {
                let scale = rect.width() / whole.width() as f32;
                let inner = Rect::from_min_size(rect.min + vec2(x as f32, y as f32) * scale, vec2(w as f32, h as f32) * scale);
                shade(ui, rect, inner);
            }
            if op == Op::VideoCrop
                && let Ok([x, y, w, h]) = pixels::area(form.text(0), &RgbaImage::new(measures.0, measures.1))
            {
                let scale = rect.width() / measures.0 as f32;
                let inner = Rect::from_min_size(rect.min + vec2(x as f32, y as f32) * scale, vec2(w as f32, h as f32) * scale);
                shade(ui, rect, inner);
            }
            let ratio = if op == Op::Crop { PROPORTIONS[form.choice(1).min(6)] } else { (0, 0) };
            if response.drag_started() {
                self.drag = ui.input(|i| i.pointer.press_origin());
            }
            if let (Some(from), Some(to)) = (self.drag, response.interact_pointer_pos().or(ui.input(|i| i.pointer.latest_pos())))
            {
                let marked = marked(rect, from, to, ratio);
                ui.painter().rect_stroke(marked, 0.0, Stroke::new(2.0, palette.accent), StrokeKind::Inside);
                if response.drag_stopped() {
                    self.drag = None;
                    let text = in_points(marked, rect, measures);
                    if let Some(text) = text {
                        let text = if op.opens_pdf() { on_page(op, values, self.drawn, &text) } else { text };
                        if op.has_one_area() || values[0].trim().is_empty() {
                            values[0] = text;
                        } else {
                            values[0] = format!("{}\n{text}", values[0].trim_end());
                        }
                    }
                }
            }
            response.on_hover_cursor(egui::CursorIcon::Crosshair);
        }
        ui.horizontal(|ui| {
            if let Some((width, height)) = real {
                ui.label(egui::RichText::new(format!("{width} × {height}")).size(13.0).color(palette.muted));
            }
            if op.has_areas() && !values[0].is_empty() && ui.tap(tr("Remove the last area", "Quitar la última zona")).clicked() {
                values[0] = values[0].trim_end().rsplit_once('\n').map_or("", |(rest, _)| rest).into();
            }
            if self.waiting.is_some() {
                ui.spinner();
            }
        });
    }
}

impl Bench {
    /// Escuchar y, en un vídeo, qué momento se mira.
    fn media(&mut self, ui: &mut Ui, op: Op, values: &mut [String], palette: &Palette) {
        let video = self.points.1 > 0.0;
        if video && self.total > 1 {
            ui.horizontal(|ui| {
                let label = ui.label(tr("Moment", "Momento"));
                ui.spacing_mut().slider_width = (ui.available_width() - 90.0).clamp(80.0, 420.0);
                let last = self.total - 1;
                let clock = |n: f64, _| media::stamp(n);
                ui.add(Slider::new(&mut self.page, 0..=last).custom_formatter(clock)).labelled_by(label.id);
            });
            if op == Op::VideoTrim {
                ui.horizontal(|ui| {
                    let here = media::stamp(self.page as f64);
                    if ui.tap(tr("Start here", "Empezar aquí")).clicked() {
                        values[0] = here.clone();
                    }
                    if ui.tap(tr("End here", "Acabar aquí")).clicked() {
                        values[1] = here;
                    }
                });
            }
        }
        if self.player.playing() {
            // Para que el botón cambie cuando se acabe.
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            if ui.tap(tr("Silence", "Callar")).clicked() {
                self.player.stop();
            }
        } else if let Some(listen) = &self.listen
            && ui.tap(tr("Listen", "Escuchar")).clicked()
        {
            let mut again = media::command("ffplay");
            again.args(listen.get_args());
            self.silent = self.player.play(again).err();
        }
        if let Some(e) = &self.silent {
            ui.label(egui::RichText::new(e).color(palette.error));
        }
    }

    /// El trozo de audio elegido, que se marca arrastrando sobre el dibujo.
    fn stretch(&mut self, ui: &Ui, values: &mut [String], rect: Rect, response: &egui::Response, palette: &Palette) {
        let whole = f64::from(self.points.0);
        let across = |time: f64| rect.left() + (time / whole.max(0.01)) as f32 * rect.width();
        if let Ok((from, to)) = media::cut(&Form { op: Op::AudioTrim, values }, whole) {
            shade(ui, rect, Rect::from_x_y_ranges(across(from)..=across(to), rect.y_range()));
        }
        if response.drag_started() {
            self.drag = ui.input(|i| i.pointer.press_origin());
        }
        let Some((from, to)) = self.drag.zip(ui.input(|i| i.pointer.latest_pos())) else { return };
        let (from, to) = (from.x.min(to.x).max(rect.left()), from.x.max(to.x).min(rect.right()));
        let marked = Rect::from_x_y_ranges(from..=to.max(from), rect.y_range());
        ui.painter().rect_stroke(marked, 0.0, Stroke::new(2.0, palette.accent), StrokeKind::Inside);
        if response.drag_stopped() {
            self.drag = None;
            if marked.width() >= 3.0 {
                let time = |x: f32| media::stamp(f64::from((x - rect.left()) / rect.width()) * whole);
                (values[0], values[1]) = (time(from), time(to));
            }
        }
    }

    fn turn(&mut self, by: isize) {
        self.page = self.page.saturating_add_signed(by).min(self.total.saturating_sub(1));
    }

    /// Atrás, qué página y adelante. Con las flechas también, si no se está escribiendo.
    fn pager(&mut self, ui: &mut Ui, op: Op) {
        ui.horizontal(|ui| {
            let mut go = 0;
            if ui.tap_on(self.page > 0, Button::new("<")).on_hover_text(tr("Previous page", "Página anterior")).clicked() {
                go = -1;
            }
            let label = ui.label(tr("Page", "Página"));
            let mut page = self.page + 1;
            ui.add(DragValue::new(&mut page).range(1..=self.total)).labelled_by(label.id);
            self.page = page - 1;
            ui.label(format!("{} {}", tr("of", "de"), self.total));
            let more = self.page + 1 < self.total;
            if ui.tap_on(more, Button::new(">")).on_hover_text(tr("Next page", "Página siguiente")).clicked() {
                go = 1;
            }
            if matches!(op, Op::PdfView | Op::PdfPresent | Op::PdfCompare) && ui.memory(|m| m.focused().is_none()) {
                go += arrows(ui);
            }
            self.turn(go);
        });
    }

    /// La página sola, sobre negro.
    pub fn present(&mut self, ui: &mut Ui) {
        let all = ui.max_rect();
        ui.painter().rect_filled(all, 0.0, Color32::BLACK);
        if let Some(texture) = &self.texture {
            let size = texture.resolution_vec2();
            let size = size * (all.width() / size.x).min(all.height() / size.y);
            Image::from_texture(texture).paint_at(ui, Rect::from_center_size(all.center(), size));
        }
        let clicked = ui.interact(all, Id::unique("slide"), Sense::click()).on_hover_cursor(egui::CursorIcon::None).clicked();
        let go = arrows(ui) + isize::from(clicked);
        self.turn(go);
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            self.presenting = false;
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
    }

    /// Las páginas en pequeño; el orden queda escrito en el primer campo.
    fn organize(&mut self, ui: &mut Ui, values: &mut [String]) {
        let Ok(mut order) = press::order(&values[0], self.small.len()) else { return };
        let before = order.clone();
        let mut change: Option<(usize, usize)> = None;
        let mut act: Option<(usize, u8)> = None;
        let count = order.len();
        egui::ScrollArea::vertical().id_salt("pages").max_height(room(ui).max(380.0)).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (i, &(page, turn)) in order.iter().enumerate() {
                    let cell = vec2(142.0, 196.0);
                    let id = Id::unique(("page", i));
                    ui.allocate_ui(cell, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(cell.x);
                            let shown = ui.dnd_drag_source(id, i, |ui| {
                                let (rect, _) = ui.allocate_exact_size(vec2(cell.x, 150.0), Sense::hover());
                                let texture = &self.small[page];
                                let size = texture.resolution_vec2();
                                let turned = if turn % 180 == 0 { size } else { vec2(size.y, size.x) };
                                let scale = (rect.width() / turned.x).min(rect.height() / turned.y);
                                let place = Rect::from_center_size(rect.center(), size * scale);
                                Image::from_texture(texture)
                                    .rotate((turn as f32).to_radians(), vec2(0.5, 0.5))
                                    .paint_at(ui, place);
                            });
                            if let Some(from) = shown.response.dnd_release_payload::<usize>() {
                                change = Some((*from, i));
                            }
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                ui.label((page + 1).to_string());
                                for (what, sign, name, on) in [
                                    (0, "<", tr("Earlier", "Antes"), i > 0),
                                    (1, ">", tr("Later", "Después"), i + 1 < count),
                                    (2, "90°", tr("Turn right", "Girar a la derecha"), true),
                                    (3, "+", tr("Duplicate", "Duplicar"), true),
                                    (4, "×", tr("Remove", "Quitar"), count > 1),
                                ] {
                                    let button = ui.tap_on(on, Button::new(sign).small());
                                    button.widget_info(|| {
                                        egui::WidgetInfo::labeled(
                                            egui::accesskit::Role::Button,
                                            on,
                                            format!("{name}: {}", page + 1),
                                        )
                                    });
                                    if button.on_hover_text(name).clicked() {
                                        act = Some((i, what));
                                    }
                                }
                            });
                        });
                    });
                }
            });
        });
        if let Some((from, to)) = change.filter(|(from, _)| *from < count) {
            let page = order.remove(from);
            order.insert(to, page);
        }
        match act {
            Some((i, 0)) => order.swap(i, i - 1),
            Some((i, 1)) => order.swap(i, i + 1),
            Some((i, 2)) => order[i].1 = (order[i].1 + 90) % 360,
            Some((i, 3)) => order.insert(i, order[i]),
            Some((i, _)) => drop(order.remove(i)),
            None => {}
        }
        if order != before {
            let one =
                |(page, turn): &(usize, i64)| if *turn == 0 { (page + 1).to_string() } else { format!("{}+{turn}", page + 1) };
            values[0] = order.iter().map(one).collect::<Vec<_>>().join(", ");
        }
    }
}

/// Cuántas páginas piden avanzar las teclas; los mandos de presentar mandan RePág y AvPág.
fn arrows(ui: &Ui) -> isize {
    let on = [Key::ArrowRight, Key::ArrowDown, Key::PageDown, Key::Space];
    let back = [Key::ArrowLeft, Key::ArrowUp, Key::PageUp];
    ui.input(|i| {
        on.iter().filter(|key| i.key_pressed(**key)).count() as isize
            - back.iter().filter(|key| i.key_pressed(**key)).count() as isize
    })
}

/// Alto que puede ocupar la vista previa.
fn room(ui: &Ui) -> f32 {
    (ui.available_height() - 50.0).max(260.0)
}

/// Un GIF se enseña en movimiento. La dirección cambia con el contenido, para no ver uno anterior.
fn gif(answer: &Answer) -> Option<(String, &Vec<u8>)> {
    let Answer::Files(files, _) = answer else { return None };
    let [(name, bytes)] = &files[..] else { return None };
    name.ends_with(".gif").then(|| (format!("bytes://naica-{:p}-{}.gif", bytes.as_ptr(), bytes.len()), bytes))
}

/// Una zona con su página y, si se anota, con qué marca.
fn on_page(op: Op, values: &[String], page: usize, zone: &str) -> String {
    let area = format!("{}: {zone}", page + 1);
    if op != Op::PdfAnnotate {
        return area;
    }
    let form = Form { op, values };
    let (english, spanish) = press::MARKS[form.choice(1).min(press::MARKS.len() - 1)];
    // La barra separa las partes, y un texto no puede llevarla.
    format!("{area} | {} | {} | {}", tr(english, spanish), form.text(2), form.text(3).replace('|', "/"))
}

fn make_pdf(form: &Form, paths: &[PathBuf], known: Option<Known>, page: usize, small: bool, most: u32) -> Made {
    let given = match press::gather(paths) {
        Ok(given) => given,
        Err(e) => {
            return Made {
                sources: None,
                answer: Arc::new(Err(e)),
                preview: None,
                page: None,
                small: Vec::new(),
                listen: None,
                note: String::new(),
            };
        }
    };
    let answer = known.unwrap_or_else(|| Arc::new(press::run(form, &given, true)));
    let look = press::look(form, &given, &answer, page, most as f32);
    let small = if small {
        let all: Vec<usize> = (0..render::Paper::open(given[0].bytes.clone()).map_or(0, |paper| paper.len())).collect();
        let all = render::each(&given[0].bytes, &all, |paper, page| Ok(color_image(&paper.fit(page, 260.0)?)));
        all.unwrap_or_default()
    } else {
        Vec::new()
    };
    let (preview, page) = seen(look);
    Made { sources: None, answer, preview, page, small, listen: None, note: String::new() }
}

/// Lo que dirá el resultado, cómo se ve en ese segundo y con qué se oye.
fn make_media(form: &Form, paths: &[PathBuf], second: usize, most: u32) -> Made {
    let nothing = || Answer::Files(Vec::new(), RgbaImage::new(0, 0));
    let shows = matches!(form.op, Op::AudioInspect | Op::VideoInspect | Op::Waveform | Op::Spectrogram | Op::Thumbnails);
    let plan = if shows { Ok(media::Plan::default()) } else { media::plan(form, paths, &AtomicBool::new(false)) };
    let answer = match &plan {
        Err(e) => Err(e.clone()),
        Ok(_) if shows => media::run(form, paths),
        Ok(plan) if form.op == Op::AudioJoin => {
            Ok(Answer::Rows(vec![(tr("It will last", "Durará").into(), media::stamp(plan.seconds))]))
        }
        Ok(_) => Ok(nothing()),
    };
    let mut made = Made {
        sources: None,
        answer: Arc::new(answer),
        preview: None,
        page: None,
        small: Vec::new(),
        listen: None,
        note: String::new(),
    };
    if form.op == Op::AudioJoin {
        return made;
    }
    let sound = matches!(form.op.panel(), crate::tools::Panel::Audio);
    // Con un ajuste mal escrito se enseña el original.
    let usual = media::Plan::default();
    let plan = plan.as_ref().unwrap_or(&usual);
    if let Ok(Answer::Files(files, image)) = &*made.answer
        && !files.is_empty()
    {
        made.preview = Some(color_image(&studio::preview(image, most)));
        made.page = Some((0, 1, (0.0, 0.0)));
    } else {
        match media::look(form, &paths[0], plan, second) {
            Ok((image, seconds, size)) => {
                // Una onda se ve sobre el fondo de la ventana, sin los cuadros de lo transparente.
                let picture = if size.1 > 0.0 { studio::preview(&image, most) } else { image };
                made.preview = Some(color_image(&picture));
                made.page = Some((second, (seconds.ceil() as usize).max(1), size));
            }
            Err(e) if made.answer.is_ok() && !shows => made.answer = Arc::new(Err(e)),
            Err(_) => {}
        }
    }
    made.listen = (sound && made.answer.is_ok()).then(|| media::listen(plan, &paths[0]));
    made
}

fn seen(look: Option<Look>) -> (Option<ColorImage>, Option<Shown>) {
    look.map_or((None, None), |look| (Some(color_image(&look.image)), Some((look.page, look.total, look.size))))
}

fn make(form: &Form, paths: Vec<PathBuf>, opened: Option<Opened>, known: Option<Known>, page: usize, most: u32) -> Made {
    let cell = if form.op == Op::ContactSheet { form.text(1).to_owned() } else { String::new() };
    let key = (paths, cell);
    let sources = match opened {
        Some((old, sources)) if old == key => sources,
        // Antes de abrir otras, se sueltan las anteriores.
        old => {
            drop(old);
            match studio::gather(form, &key.0) {
                Ok(sources) => Arc::new(sources),
                Err(e) => {
                    return Made {
                        sources: None,
                        answer: Arc::new(Err(e)),
                        preview: None,
                        page: None,
                        small: Vec::new(),
                        listen: None,
                        note: String::new(),
                    };
                }
            }
        }
    };
    let answer = known.unwrap_or_else(|| Arc::new(studio::run(form, &sources)));
    if form.op == Op::ImagesToPdf {
        let (preview, page) = seen(press::look(form, &[], &answer, page, most as f32));
        return Made {
            answer,
            preview,
            sources: Some((key, sources)),
            page,
            small: Vec::new(),
            listen: None,
            note: String::new(),
        };
    }
    let whole = &sources[0].opened.picture;
    let shown = match &*answer {
        // Se elige sobre la imagen entera; y un error, como no haber marcado nada, tampoco la esconde.
        _ if form.op == Op::Crop => Some(whole),
        Err(_) if form.op.has_areas() => Some(whole),
        Ok(Answer::Image(image) | Answer::Files(_, image)) => Some(image),
        Ok(Answer::Rows(_)) => Some(whole),
        _ => None,
    };
    let preview = shown.map(|image| color_image(&studio::preview(image, most)));
    let note = match &*answer {
        Ok(Answer::Image(image)) if form.op == Op::CompareImages && form.choice(0) == 2 => studio::changed(image),
        _ => String::new(),
    };
    Made { answer, preview, sources: Some((key, sources)), page: None, small: Vec::new(), listen: None, note }
}

/// Oscurece lo que se va a quitar.
pub fn shade(ui: &Ui, whole: Rect, inner: Rect) {
    let dark = Color32::from_black_alpha(140);
    for part in [
        Rect::from_min_max(whole.min, pos2(whole.right(), inner.top())),
        Rect::from_min_max(pos2(whole.left(), inner.bottom()), whole.max),
        Rect::from_min_max(pos2(whole.left(), inner.top()), pos2(inner.left(), inner.bottom())),
        Rect::from_min_max(pos2(inner.right(), inner.top()), pos2(whole.right(), inner.bottom())),
    ] {
        ui.painter().rect_filled(part, 0.0, dark);
    }
    ui.painter().rect_stroke(inner, 0.0, Stroke::new(1.5, Color32::WHITE), StrokeKind::Inside);
}

/// Lo arrastrado, sin salirse de la imagen y con la proporción pedida, si la hay.
fn marked(whole: Rect, from: Pos2, to: Pos2, (w, h): (u32, u32)) -> Rect {
    let (from, to) = (whole.clamp(from), whole.clamp(to));
    let mut size = to - from;
    if w > 0 {
        let ratio = w as f32 / h as f32;
        let wide = size.x.abs().min(size.y.abs() * ratio);
        size = vec2(wide * size.x.signum(), wide / ratio * size.y.signum());
    }
    Rect::from_two_pos(from, from + size)
}

/// En puntos de la imagen: `x, y, ancho, alto`. Un clic sin arrastrar no marca nada.
fn in_points(marked: Rect, whole: Rect, (width, height): (u32, u32)) -> Option<String> {
    if marked.width() < 3.0 || marked.height() < 3.0 {
        return None;
    }
    let across = |x: f32| ((x - whole.left()) / whole.width() * width as f32).round() as u32;
    let down = |y: f32| ((y - whole.top()) / whole.height() * height as f32).round() as u32;
    let (x, y) = (across(marked.left()).min(width - 1), down(marked.top()).min(height - 1));
    Some(format!("{x}, {y}, {}, {}", (across(marked.right()) - x).max(1), (down(marked.bottom()) - y).max(1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragging_marks_points_of_the_image() {
        let whole = Rect::from_min_size(pos2(100.0, 50.0), vec2(400.0, 200.0));
        let points = |from, to, ratio| in_points(marked(whole, from, to, ratio), whole, (4000, 2000));
        assert_eq!(points(pos2(110.0, 60.0), pos2(210.0, 110.0), (0, 0)).as_deref(), Some("100, 100, 1000, 500"));
        // Al revés, y saliéndose.
        assert_eq!(points(pos2(150.0, 100.0), pos2(0.0, 0.0), (0, 0)).as_deref(), Some("0, 0, 500, 500"));
        assert_eq!(points(pos2(100.0, 50.0), pos2(500.0, 250.0), (1, 1)).as_deref(), Some("0, 0, 2000, 2000"));
        assert_eq!(points(pos2(150.0, 100.0), pos2(151.0, 100.0), (0, 0)), None);
    }

    #[test]
    fn one_set_of_images_serves_many_settings() {
        let folder = std::env::temp_dir().join(format!("naica-bench-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("a.png");
        RgbaImage::from_pixel(30, 20, image::Rgba([9, 9, 9, 255])).save(&path).unwrap();
        let values = |text: &str| vec![text.to_owned(), "0".into()];
        let first = make(&Form { op: Op::Crop, values: &values("1,1,5,6") }, vec![path.clone()], None, None, 0, 100);
        // Se ve entera, para poder elegir otra zona; la respuesta ya va recortada.
        assert_eq!(first.preview.unwrap().resolution(), [30, 20]);
        assert!(matches!(&*first.answer, Ok(Answer::Image(image)) if image.dimensions() == (5, 6)));
        std::fs::remove_dir_all(&folder).unwrap();
        let again = make(&Form { op: Op::Crop, values: &values("x") }, vec![path], first.sources, None, 0, 100);
        assert!(again.answer.is_err() && again.preview.is_some());
    }

    #[test]
    fn two_images_are_seen_closer_and_whole_again() {
        let ctx = egui::Context::default();
        let palette = crate::theme::palette(&ctx, Default::default(), Default::default());
        crate::theme::install(&ctx, &palette);
        let picture = ColorImage::filled([800, 600], Color32::GRAY);
        let mut bench = Bench { texture: Some(ctx.load_texture("bench", picture, SMOOTH)), ..Default::default() };
        // Con el teclado: así se comprueba también que se llega a los botones.
        let mut press = |keys: &[Key]| {
            for key in [None, None].into_iter().chain(keys.iter().copied().map(Some)).chain([None, None]) {
                let events = [true, false].into_iter().filter_map(|pressed| {
                    let (repeat, modifiers) = (false, egui::Modifiers::NONE);
                    key.map(|key| egui::Event::Key { key, physical_key: None, pressed, repeat, modifiers })
                });
                let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 800.0)));
                let input = egui::RawInput { screen_rect, events: events.collect(), ..Default::default() };
                ctx.run_ui(input, |ui| bench.show(ui, Op::CompareImages, &mut [], &palette)).drop_without_applying_deltas();
            }
            bench.view
        };
        let whole = press(&[]);
        assert!(whole.expand(0.5).contains_rect(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))));
        let closer = press(&[Key::Tab, Key::Tab, Key::Space]);
        assert!((closer.width() * 1.5 - whole.width()).abs() < 1.0 && closer.center().distance(whole.center()) < 1.0);
        let again = press(&[Key::Tab, Key::Space]);
        assert!((again.width() - whole.width()).abs() < 1.0);
    }

    #[test]
    fn the_wheel_zooms_the_same_in_both_views() {
        let turned = |op: Op, modifiers: egui::Modifiers| {
            let ctx = egui::Context::default();
            let palette = crate::theme::palette(&ctx, Default::default(), Default::default());
            crate::theme::install(&ctx, &palette);
            let picture = ColorImage::filled([800, 600], Color32::GRAY);
            let mut bench = Bench { texture: Some(ctx.load_texture("bench", picture, SMOOTH)), ..Default::default() };
            let mut views = Vec::new();
            for frame in 0..40 {
                let wheel = egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: vec2(0.0, 1.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    modifiers,
                };
                let events = match frame {
                    2 => vec![egui::Event::PointerMoved(pos2(300.0, 400.0))],
                    5 => vec![wheel],
                    _ => Vec::new(),
                };
                let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 800.0)));
                let input = egui::RawInput { screen_rect, events, ..Default::default() };
                ctx.run_ui(input, |ui| bench.show(ui, op, &mut [], &palette)).drop_without_applying_deltas();
                views.push(bench.view);
            }
            (views[4], views[39])
        };
        let (before, after) = turned(Op::CompareImages, egui::Modifiers::COMMAND | egui::Modifiers::CTRL);
        assert!(after.width() < before.width() * 0.95, "{before:?} {after:?}");
        assert_eq!((before, after), turned(Op::Viewer, egui::Modifiers::COMMAND | egui::Modifiers::CTRL));
    }
}
