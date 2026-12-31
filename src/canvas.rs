//! Lo que se pone encima de una imagen o de las páginas de un PDF: texto, flechas, trazos… Un solo dibujo en SVG sirve
//! para la pantalla y para guardar, así que sale lo que se ve.
use crate::draw::{self, escape};
use crate::forms::Form;
use crate::tools::{Op, Panel};
use crate::{files, pixels, press, studio};
use image::{RgbaImage, imageops};
use std::path::Path;
use std::sync::Arc;

pub type Point = (f32, f32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shape {
    Text,
    Pen,
    Marker,
    Line,
    Arrow,
    Frame,
    Ellipse,
    /// Un rectángulo lleno, para tapar.
    Cover,
    /// Un paso numerado.
    Number,
    /// Pixela lo que hay debajo; solo en imágenes.
    Blocks,
    Picture,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub color: [u8; 3],
    pub thick: f32,
    /// La altura de la letra, o de los cuadros al pixelar.
    pub size: f32,
    /// De 0 a 100.
    pub opacity: f32,
    /// Con fondo o relleno.
    pub filled: bool,
}

/// Una imagen puesta encima: entera, y en pequeño para que moverla sea fluido.
#[derive(Debug)]
pub struct Picture {
    whole: String,
    small: String,
    pub size: (f32, f32),
}

/// Son iguales si son la misma: compararlas por dentro en cada fotograma sería lento.
impl PartialEq for Picture {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Picture {
    pub fn open(path: &Path) -> Result<Picture, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", files::name(path)))?;
        let source = studio::open(files::name(path), bytes)?;
        let (whole, w, h) = press::embed(&source)?;
        let picture = &source.opened.picture;
        let small = if w.max(h) > 900.0 {
            let scale = 900.0 / w.max(h);
            let small = imageops::thumbnail(picture, ((w * scale) as u32).max(1), ((h * scale) as u32).max(1));
            use base64::Engine;
            format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(draw::png(&small)?))
        } else {
            whole.clone()
        };
        Ok(Picture { whole, small, size: (w, h) })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub shape: Shape,
    /// Dos esquinas opuestas, o los extremos de una línea.
    pub from: Point,
    pub to: Point,
    pub points: Vec<Point>,
    pub text: String,
    pub style: Style,
    pub picture: Option<Arc<Picture>>,
    /// Cómo estaba girada la página cuando se puso: si luego se gira, va con ella.
    pub turn: i64,
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// Letra blanca o negra, la que se lea sobre ese color.
fn readable([r, g, b]: [u8; 3]) -> &'static str {
    if 0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b) > 150.0 { "#111111" } else { "#FFFFFF" }
}

fn far(a: Point, b: Point) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// De un punto a un segmento.
fn to_segment(p: Point, a: Point, b: Point) -> f32 {
    let (x, y) = (b.0 - a.0, b.1 - a.1);
    let along = (((p.0 - a.0) * x + (p.1 - a.1) * y) / (x * x + y * y).max(1e-6)).clamp(0.0, 1.0);
    far(p, (a.0 + x * along, a.1 + y * along))
}

impl Item {
    pub fn new(shape: Shape, at: Point, style: Style, turn: i64) -> Item {
        Item { shape, from: at, to: at, points: vec![at], text: String::new(), style, picture: None, turn }
    }

    /// `x, y, ancho, alto`.
    pub fn bounds(&self) -> [f32; 4] {
        let size = self.style.size;
        match self.shape {
            Shape::Text => {
                let wide = self.text.lines().map(|line| draw::width(line, size)).fold(size * 0.6, f32::max);
                let edge = if self.style.filled { size * 0.35 } else { 0.0 };
                let high = self.text.split('\n').count() as f32 * size * 1.25;
                [self.from.0 - edge, self.from.1 - edge, wide + 2.0 * edge, high + 2.0 * edge]
            }
            Shape::Number => [self.from.0 - size, self.from.1 - size, size * 2.0, size * 2.0],
            Shape::Pen => {
                let all = self.points.iter();
                let [x0, y0, x1, y1] = all.fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |[a, b, c, d], &(x, y)| {
                    [a.min(x), b.min(y), c.max(x), d.max(y)]
                });
                [x0, y0, x1 - x0, y1 - y0]
            }
            _ => {
                let (a, b) = (self.from, self.to);
                [a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs()]
            }
        }
    }

    pub fn is_line(&self) -> bool {
        matches!(self.shape, Shape::Line | Shape::Arrow)
    }

    /// Los puntos de los que se tira para cambiarlo. Una letra se cambia de tamaño con su ajuste.
    pub fn handles(&self) -> Vec<Point> {
        match self.shape {
            Shape::Text | Shape::Number | Shape::Pen => Vec::new(),
            Shape::Line | Shape::Arrow => vec![self.from, self.to],
            _ => vec![self.from, self.to, (self.from.0, self.to.1), (self.to.0, self.from.1)],
        }
    }

    pub fn pull(&mut self, handle: usize, to: Point) {
        match handle {
            0 => self.from = to,
            1 => self.to = to,
            2 => (self.from.0, self.to.1) = to,
            _ => (self.to.0, self.from.1) = to,
        }
        // Una foto no se deforma: el alto sigue al ancho.
        if let Some(picture) = &self.picture {
            let high = (self.to.0 - self.from.0).abs() * picture.size.1 / picture.size.0;
            if matches!(handle, 0 | 3) {
                self.from.1 = self.to.1 - high;
            } else {
                self.to.1 = self.from.1 + high;
            }
        }
    }

    pub fn shift(&mut self, x: f32, y: f32) {
        for p in [&mut self.from, &mut self.to].into_iter().chain(&mut self.points) {
            *p = (p.0 + x, p.1 + y);
        }
    }

    pub fn touches(&self, p: Point, near: f32) -> bool {
        let near = near + self.style.thick / 2.0;
        match self.shape {
            Shape::Line | Shape::Arrow => to_segment(p, self.from, self.to) <= near,
            Shape::Pen => self.points.windows(2).any(|w| to_segment(p, w[0], w[1]) <= near) || far(p, self.points[0]) <= near,
            _ => {
                let [x, y, w, h] = self.bounds();
                let inside = |by: f32| p.0 >= x - by && p.0 <= x + w + by && p.1 >= y - by && p.1 <= y + h + by;
                // De un marco vacío se coge el borde: lo de dentro es de otros.
                let hollow = matches!(self.shape, Shape::Frame | Shape::Ellipse) && !self.style.filled;
                inside(near) && !(hollow && w.min(h) > near * 4.0 && inside(-near))
            }
        }
    }

    /// No se ha llegado a dibujar nada.
    pub fn is_empty(&self, least: f32) -> bool {
        match self.shape {
            Shape::Text => self.text.trim().is_empty(),
            Shape::Number | Shape::Pen => false,
            _ => far(self.from, self.to) < least,
        }
    }

    fn svg(&self, small: bool) -> String {
        let Style { color, thick, size, opacity, filled } = self.style;
        let ink = hex(color);
        let [x, y, w, h] = self.bounds();
        let stroke = format!(r#"stroke="{ink}" stroke-width="{thick}" stroke-linecap="round" stroke-linejoin="round""#);
        let fill = if filled { ink.as_str() } else { "none" };
        let body = match self.shape {
            Shape::Text => {
                let (back, ink) = if filled {
                    let round = size * 0.25;
                    (format!(r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{round}" fill="{ink}"/>"#), readable(color))
                } else {
                    (String::new(), ink.as_str())
                };
                let line = |(i, line): (usize, &str)| {
                    let y = self.from.1 + size * (0.95 + 1.25 * i as f32);
                    // Los espacios seguidos también cuentan.
                    let text = escape(line);
                    format!(
                        r#"<text x="{}" y="{y}" font-size="{size}" fill="{ink}" xml:space="preserve">{text}</text>"#,
                        self.from.0
                    )
                };
                back + &self.text.split('\n').enumerate().map(line).collect::<String>()
            }
            Shape::Pen => {
                let points: Vec<String> = self.points.iter().map(|(x, y)| format!("{x:.2} {y:.2}")).collect();
                // Un punto solo también se ve.
                let again = if points.len() == 1 { format!("L{}", points[0]) } else { String::new() };
                format!(r#"<path d="M{}{again}" fill="none" {stroke}/>"#, points.join("L"))
            }
            Shape::Marker | Shape::Cover => format!(r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{ink}"/>"#),
            Shape::Line => {
                format!(r#"<path d="M{} {}L{} {}" fill="none" {stroke}/>"#, self.from.0, self.from.1, self.to.0, self.to.1)
            }
            Shape::Arrow => {
                let long = far(self.from, self.to).max(0.01);
                let head = (thick * 4.5).min(long);
                let (dx, dy) = ((self.to.0 - self.from.0) / long, (self.to.1 - self.from.1) / long);
                let at = |back: f32, side: f32| (self.to.0 - dx * back - dy * side, self.to.1 - dy * back + dx * side);
                let (neck, a, b) = (at(head * 0.8, 0.0), at(head, head * 0.5), at(head, -head * 0.5));
                format!(
                    r#"<path d="M{} {}L{} {}" fill="none" {stroke}/><path d="M{} {}L{} {}L{} {}Z" fill="{ink}"/>"#,
                    self.from.0, self.from.1, neck.0, neck.1, self.to.0, self.to.1, a.0, a.1, b.0, b.1
                )
            }
            Shape::Frame => format!(r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{thick}" fill="{fill}" {stroke}/>"#),
            Shape::Ellipse => {
                let (rx, ry) = (w / 2.0, h / 2.0);
                format!(r#"<ellipse cx="{}" cy="{}" rx="{rx}" ry="{ry}" fill="{fill}" {stroke}/>"#, x + rx, y + ry)
            }
            Shape::Number => {
                let (cx, cy) = self.from;
                let letter = size * if self.text.chars().count() > 2 { 0.8 } else { 1.15 };
                format!(
                    r#"<circle cx="{cx}" cy="{cy}" r="{size}" fill="{ink}"/><text x="{cx}" y="{}" font-size="{letter}" text-anchor="middle" fill="{}">{}</text>"#,
                    cy + letter * 0.35,
                    readable(color),
                    escape(&self.text)
                )
            }
            Shape::Picture => {
                let Some(picture) = &self.picture else { return String::new() };
                let uri = if small { &picture.small } else { &picture.whole };
                format!(r#"<image x="{x}" y="{y}" width="{w}" height="{h}" preserveAspectRatio="none" href="{uri}"/>"#)
            }
            Shape::Blocks => return String::new(),
        };
        format!(r#"<g opacity="{}">{body}</g>"#, opacity.clamp(0.0, 100.0) / 100.0)
    }
}

/// De dónde sale una página: del documento tal, la número tal; o en blanco.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub source: Option<(usize, usize)>,
    /// Como venía.
    pub size: Point,
    /// Lo que se ha girado aquí.
    pub turn: i64,
    pub items: Vec<Item>,
}

/// Un punto de una hoja de ese tamaño, después de girarla a la derecha.
fn rotated((x, y): Point, (w, h): Point, turn: i64) -> Point {
    match turn.rem_euclid(360) {
        90 => (h - y, x),
        180 => (w - x, h - y),
        270 => (y, w - x),
        _ => (x, y),
    }
}

impl Page {
    pub fn new(source: Option<(usize, usize)>, size: Point) -> Page {
        Page { source, size, turn: 0, items: Vec::new() }
    }

    fn size_at(&self, turn: i64) -> Point {
        if turn.rem_euclid(180) == 0 { self.size } else { (self.size.1, self.size.0) }
    }

    /// Como se ve ahora.
    pub fn seen(&self) -> Point {
        self.size_at(self.turn)
    }

    /// Un punto de la página como se ve, en las medidas de lo que se puso con otro giro.
    pub fn local(&self, item: &Item, p: Point) -> Point {
        rotated(p, self.seen(), item.turn - self.turn)
    }

    /// Y al revés.
    pub fn shown(&self, item: &Item, p: Point) -> Point {
        rotated(p, self.size_at(item.turn), self.turn - item.turn)
    }

    /// El de más arriba en ese punto.
    pub fn hit(&self, p: Point, near: f32) -> Option<usize> {
        self.items.iter().rposition(|item| item.touches(self.local(item, p), near))
    }

    pub fn svg(&self, small: bool) -> String {
        let one = |item: &Item| {
            let (w, h) = self.size_at(item.turn);
            let body = item.svg(small);
            match (self.turn - item.turn).rem_euclid(360) {
                90 => format!(r#"<g transform="matrix(0 1 -1 0 {h} 0)">{body}</g>"#),
                180 => format!(r#"<g transform="matrix(-1 0 0 -1 {w} {h})">{body}</g>"#),
                270 => format!(r#"<g transform="matrix(0 -1 1 0 0 {w})">{body}</g>"#),
                _ => body,
            }
        };
        self.items.iter().map(one).collect()
    }

    /// Todo lo puesto encima, sobre transparente. A escala 1 es lo que se guarda.
    pub fn overlay(&self, base: Option<&RgbaImage>, scale: f32) -> Result<RgbaImage, String> {
        let (w, h) = self.seen();
        let (wide, high) = (((w * scale).round() as u32).max(1), ((h * scale).round() as u32).max(1));
        let body = self.svg(scale < 1.0);
        let mut out = RgbaImage::new(wide, high);
        let hidden = self.items.iter().filter(|item| item.shape == Shape::Blocks);
        for (item, base) in hidden.filter_map(|item| Some((item, base?))) {
            let [x, y, w, h] = item.bounds();
            let (x0, y0) = (x.max(0.0) as u32, y.max(0.0) as u32);
            let (x1, y1) =
                (((x + w).max(0.0).ceil() as u32).min(base.width()), ((y + h).max(0.0).ceil() as u32).min(base.height()));
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            let part = imageops::crop_imm(base, x0, y0, x1 - x0, y1 - y0).to_image();
            let part = pixels::blocks(&part, (item.style.size as u32).max(2));
            let (left, top) = ((x0 as f32 * scale) as u32, (y0 as f32 * scale) as u32);
            let small =
                (((x1 as f32 * scale).ceil() as u32).min(wide) - left, ((y1 as f32 * scale).ceil() as u32).min(high) - top);
            let part = if scale == 1.0 {
                part
            } else {
                imageops::resize(&part, small.0.max(1), small.1.max(1), imageops::FilterType::Nearest)
            };
            imageops::replace(&mut out, &part, left.into(), top.into());
        }
        if !body.is_empty() {
            let drawn = draw::exact(&format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" preserveAspectRatio="none" width="{wide}" height="{high}">{body}</svg>"#
            ))?;
            pixels::over(&mut out, &drawn, 0, 0);
        }
        Ok(out)
    }

    /// La imagen con todo lo de encima ya dentro.
    pub fn flat(&self, base: &RgbaImage) -> Result<RgbaImage, String> {
        let mut out = base.clone();
        if !self.items.is_empty() {
            pixels::over(&mut out, &self.overlay(Some(base), 1.0)?, 0, 0);
        }
        Ok(out)
    }
}

/// El efecto mueve o cambia de tamaño la imagen: lo de encima tiene que ir ya dentro.
pub fn moves(op: Op) -> bool {
    op.panel() != Panel::Effects
}

/// Cualquier herramienta de imagen, como un paso más del editor.
pub fn effect(op: Op, values: &[String], image: &RgbaImage) -> Result<RgbaImage, String> {
    let form = Form { op, values };
    match op.panel() {
        Panel::Mockup => studio::mockup(&form, image),
        Panel::Edit => backdrop(&form, image),
        _ => pixels::edit(&form, image),
    }
}

/// Una captura sobre un fondo de dos colores, con esquinas redondas y sombra.
fn backdrop(form: &Form, image: &RgbaImage) -> Result<RgbaImage, String> {
    let (a, b) = (hex(form.color(0)?), hex(form.color(1)?));
    let part = |i: usize, most: f64| form.number(i).map(|n| (n.clamp(0.0, most) / 100.0) as f32);
    let (w, h) = (image.width() as f32, image.height() as f32);
    let (edge, radius, dark) = ((part(2, 100.0)? * w.max(h)).round(), part(3, 50.0)? * w.min(h), part(4, 100.0)?);
    let (wide, high, soft) = (w + 2.0 * edge, h + 2.0 * edge, w.max(h) * 0.018);
    let mut out = draw::exact(&press::svg(
        (wide, high),
        &format!(
            r##"<linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop stop-color="{a}"/><stop offset="1" stop-color="{b}"/></linearGradient><filter id="s" x="-20%" y="-20%" width="140%" height="150%"><feGaussianBlur stdDeviation="{soft}"/></filter><rect width="{wide}" height="{high}" fill="url(#g)"/><rect x="{edge}" y="{}" width="{w}" height="{h}" rx="{radius}" fill="#000" opacity="{dark}" filter="url(#s)"/>"##,
            edge + soft * 0.7
        ),
    ))?;
    let image = if radius > 0.0 { pixels::rounded(image.clone(), radius) } else { image.clone() };
    pixels::over(&mut out, &image, edge as i64, edge as i64);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::Paper;
    use image::Rgba;

    const INK: Style = Style { color: [200, 0, 0], thick: 4.0, size: 20.0, opacity: 100.0, filled: false };

    fn item(shape: Shape, from: Point, to: Point) -> Item {
        Item { to, ..Item::new(shape, from, INK, 0) }
    }

    #[test]
    fn a_turned_page_takes_its_items_along() {
        let mut page = Page::new(None, (300.0, 200.0));
        page.items.push(Item { style: Style { filled: true, ..INK }, ..item(Shape::Cover, (10.0, 20.0), (60.0, 40.0)) });
        for turn in [0, 90, 180, 270] {
            page.turn = turn;
            let (w, h) = page.seen();
            let image = page.overlay(None, 1.0).unwrap();
            assert_eq!(image.dimensions(), (w as u32, h as u32));
            let p = page.shown(&page.items[0], (35.0, 30.0));
            assert_eq!(image.get_pixel(p.0 as u32, p.1 as u32).0, [200, 0, 0, 255], "{turn}");
            assert_eq!(page.local(&page.items[0], p), (35.0, 30.0));
            assert_eq!((page.hit(p, 0.0), page.hit((w / 2.0, h / 2.0), 0.0)), (Some(0), None), "{turn}");
            assert_eq!(image.pixels().filter(|p| p[3] > 0).count(), 1000, "{turn}");
        }
    }

    #[test]
    fn everything_can_be_drawn_and_caught() {
        let base = RgbaImage::from_fn(200, 200, |x, y| Rgba([(x * 7) as u8, (y * 5) as u8, 90, 255]));
        for shape in
            [Shape::Pen, Shape::Marker, Shape::Line, Shape::Arrow, Shape::Frame, Shape::Ellipse, Shape::Cover, Shape::Blocks]
        {
            let mut one = item(shape, (150.0, 160.0), (40.0, 50.0));
            one.points = vec![(150.0, 160.0), (40.0, 50.0)];
            let mut page = Page::new(None, (200.0, 200.0));
            page.items.push(one);
            let on_it = if matches!(shape, Shape::Frame | Shape::Ellipse) { (40.0, 105.0) } else { (95.0, 105.0) };
            assert_eq!(page.hit(on_it, 1.0), Some(0), "{shape:?}");
            assert_eq!(page.hit((190.0, 10.0), 1.0), None, "{shape:?}");
            let out = page.flat(&base).unwrap();
            assert!(out.get_pixel(on_it.0 as u32, on_it.1 as u32) != base.get_pixel(on_it.0 as u32, on_it.1 as u32), "{shape:?}");
            assert_eq!(out.get_pixel(190, 10), base.get_pixel(190, 10), "{shape:?}");
        }
        for shape in [Shape::Text, Shape::Number] {
            let mut one = item(shape, (50.0, 50.0), (0.0, 0.0));
            one.text = "Ñ <b>\n& 2".into();
            let page = Page { items: vec![one], ..Page::new(None, (200.0, 200.0)) };
            assert!(page.overlay(None, 1.0).unwrap().pixels().any(|p| p[3] > 0) && page.hit((55.0, 55.0), 0.0) == Some(0));
        }
    }

    #[test]
    fn pulling_a_photo_keeps_its_shape() {
        let picture = Arc::new(Picture { whole: String::new(), small: String::new(), size: (200.0, 100.0) });
        for handle in 0..4 {
            let mut one = Item { picture: Some(picture.clone()), ..item(Shape::Picture, (100.0, 100.0), (300.0, 200.0)) };
            one.pull(handle, if matches!(handle, 0 | 2) { (0.0, 0.0) } else { (400.0, 0.0) });
            let [_, _, w, h] = one.bounds();
            assert_eq!((w, h), (300.0, 150.0), "{handle}");
        }
    }

    #[test]
    fn pages_become_a_pdf() {
        let source = draw::pdf(&[
            press::svg((300.0, 400.0), r#"<text x="20" y="40">primera</text>"#),
            press::svg((200.0, 100.0), r#"<text x="20" y="40">segunda</text>"#),
        ])
        .unwrap();
        let docs = [Arc::new(source)];
        let mut first = Page::new(Some((0, 0)), (300.0, 400.0));
        let note = |text: &str, turn| Item { text: text.into(), ..Item::new(Shape::Text, (30.0, 60.0), INK, turn) };
        first.items.push(note("nota á", 0));
        let second = Page::new(Some((0, 1)), (200.0, 100.0));
        let open = |pages: &[Page]| Paper::open(Arc::new(press::edited(&docs, pages).unwrap())).unwrap();
        // Sin mover nada, solo se añade.
        let same = open(&[first.clone(), second.clone()]);
        assert!(same.len() == 2 && same.text(0).contains("nota á") && same.text(0).contains("primera"));
        // La segunda girada, una en blanco y la primera dos veces.
        let mut turned = Page { turn: 90, ..second };
        turned.items.push(note("derecha", 90));
        let mut blank = Page::new(None, (150.0, 150.0));
        blank.items.push(note("en blanco", 0));
        let plain = Page { items: Vec::new(), ..first.clone() };
        let all = open(&[turned, blank, first, plain]);
        assert_eq!((all.len(), all.size(0), all.size(1)), (4, (100.0, 200.0), (150.0, 150.0)));
        for (i, text) in [(0, "derecha"), (0, "segunda"), (1, "en blanco"), (2, "nota"), (3, "primera")] {
            assert!(all.text(i).contains(text), "{i} {text}: {}", all.text(i));
        }
        assert!(!all.text(3).contains("nota"));
        // Lo escrito en la página ya girada sale derecho y en su sitio.
        let spot = all.find(0, "derecha")[0];
        assert!((spot.x0 - 30.0).abs() < 3.0 && spot.width() > spot.height(), "{spot:?}");
    }

    #[test]
    fn effects_are_steps() {
        let image = RgbaImage::from_pixel(100, 60, Rgba([10, 20, 30, 255]));
        let go = |op| effect(op, &crate::forms::defaults(op), &image).unwrap();
        assert_eq!(go(Op::Invert).get_pixel(5, 5).0, [245, 235, 225, 255]);
        let out = go(Op::ShotEdit);
        assert!(out.width() > 100 && out.get_pixel(out.width() / 2, out.height() / 2) == image.get_pixel(1, 1));
        assert!(go(Op::MacWindow).height() > 60);
    }
}
