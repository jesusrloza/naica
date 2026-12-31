//! Páginas de PDF tal como se ven: su imagen, y dónde está cada letra.
use crate::lang::tr;
use hayro::hayro_interpret::font::GlyphRun;
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps, InterpreterCache, InterpreterSettings,
    SoftMask, interpret_page,
};
use hayro::hayro_syntax::Pdf;
use hayro::kurbo::{BezPath, Point, Rect, Vec2};
use hayro::vello_cpu::color::palette::css::{TRANSPARENT, WHITE};
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};
use image::RgbaImage;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// Más de esto no cabe en memoria con holgura.
const MOST_POINTS: f32 = 120_000_000.0;

pub struct Paper(Pdf);

/// Una letra, medida en puntos desde la esquina de arriba a la izquierda de la página como se ve.
#[derive(Clone)]
struct Letter {
    text: String,
    at: Point,
    /// Hacia dónde sigue el texto y cuánto ocupa la letra.
    along: Vec2,
    size: f64,
}

pub struct Line {
    pub text: String,
    pub size: f64,
    pub area: Rect,
    /// Lo que ocupa cada carácter de `text`; un espacio añadido no ocupa nada.
    spots: Vec<Rect>,
}

impl Paper {
    pub fn open(bytes: Arc<Vec<u8>>) -> Result<Paper, String> {
        let broken = tr("naica cannot read this PDF", "naica no puede leer este PDF");
        let pdf = Pdf::new(bytes).map_err(|_| broken)?;
        if pdf.pages().is_empty() { Err(tr("It has no pages", "No tiene páginas").into()) } else { Ok(Paper(pdf)) }
    }

    pub fn len(&self) -> usize {
        self.0.pages().len()
    }

    /// Ancho y alto en puntos, ya girada.
    pub fn size(&self, page: usize) -> (f32, f32) {
        self.0.pages()[page].render_dimensions()
    }

    /// `scale` son píxeles por punto: 1 son 72 por pulgada.
    pub fn draw(&self, page: usize, scale: f32) -> Result<RgbaImage, String> {
        self.paint(page, scale, false)
    }

    /// Lo que la página no pinta queda transparente.
    pub fn clear(&self, page: usize, scale: f32) -> Result<RgbaImage, String> {
        self.paint(page, scale, true)
    }

    /// Con el lado largo de esa medida.
    pub fn fit(&self, page: usize, most: f32) -> Result<RgbaImage, String> {
        let (width, height) = self.size(page);
        self.draw(page, most / width.max(height))
    }

    fn paint(&self, page: usize, scale: f32, clear: bool) -> Result<RgbaImage, String> {
        let (width, height) = self.size(page);
        let (wide, high) = ((width * scale).round().max(1.0), (height * scale).round().max(1.0));
        if !(wide <= 32_000.0 && high <= 32_000.0 && wide * high <= MOST_POINTS) {
            return Err(tr(
                "The page would be too large; use fewer points per inch",
                "La página saldría demasiado grande; usa menos puntos por pulgada",
            )
            .into());
        }
        let page = &self.0.pages()[page];
        // hayro corta los decimales: con la escala justa la imagen mide lo que se ha calculado.
        let settings = PixmapSettings {
            x_scale: (wide + 0.01) / width,
            y_scale: (high + 0.01) / height,
            bg_color: if clear { TRANSPARENT } else { WHITE },
        };
        let drawn = render(page, &RenderCache::new(), &InterpreterSettings::default(), &RenderSettings::default(), &settings);
        let (width, height) = (u32::from(drawn.width()), u32::from(drawn.height()));
        let mut bytes = drawn.data_as_u8_slice().to_vec();
        if clear {
            for p in bytes.as_chunks_mut::<4>().0.iter_mut().filter(|p| p[3] > 0 && p[3] < 255) {
                let alpha = u32::from(p[3]);
                for c in &mut p[..3] {
                    *c = ((u32::from(*c) * 255 + alpha / 2) / alpha).min(255) as u8;
                }
            }
        }
        RgbaImage::from_raw(width, height, bytes).ok_or_else(|| "RGBA".into())
    }

    fn letters(&self, page: usize) -> Vec<Letter> {
        let page = &self.0.pages()[page];
        let cache = InterpreterCache::new();
        let (width, height) = page.render_dimensions();
        let area = Rect::new(0.0, 0.0, width.into(), height.into());
        let start = page.initial_transform(true).to_kurbo();
        let mut context = Context::new(start, area, &cache, page.xref(), InterpreterSettings::default());
        let mut reader = Reader(Vec::new());
        interpret_page(page, &mut context, &mut reader);
        // Lo que cae fuera de la página no se ve, y no es suyo.
        reader.0.retain(|letter| area.inflate(2.0, 2.0).contains(letter.at));
        reader.0
    }

    /// En el orden en que está escrito, que es lo que mantiene separadas las columnas.
    pub fn lines(&self, page: usize) -> Vec<Line> {
        let mut lines: Vec<Line> = Vec::new();
        let mut last: Option<Letter> = None;
        for letter in self.letters(page) {
            let Letter { text, at, along, size } = &letter;
            let step = along.hypot();
            let ahead = if step > 0.0 { *along / step } else { Vec2::new(1.0, 0.0) };
            let down = Vec2::new(-ahead.y, ahead.x);
            let mut gap = false;
            let same = last.as_ref().is_some_and(|last| {
                // La misma letra casi en el mismo sitio: así se finge la negrita.
                let from_end = *at - (last.at + last.along);
                let (forward, side) = (from_end.dot(ahead), from_end.dot(down));
                gap = forward > 0.18 * size;
                side.abs() < 0.5 * size.max(last.size) && forward > -0.6 * size - last.along.hypot() * 0.5
            });
            if last.as_ref().is_some_and(|last| last.text == *text && (last.at - *at).hypot() < 0.1 * size) {
                continue;
            }
            let (top, bottom) = (*at - down * (0.8 * size), *at + down * (0.22 * size));
            let spot = Rect::from_points(top, bottom + *along).union(Rect::from_points(bottom, top + *along));
            if !same || lines.is_empty() {
                lines.push(Line { text: String::new(), size: *size, area: spot, spots: Vec::new() });
            }
            let line = lines.last_mut().expect("se acaba de poner");
            if same && gap && !line.text.ends_with(char::is_whitespace) && !text.starts_with(char::is_whitespace) {
                line.text.push(' ');
                line.spots.push(Rect::ZERO);
            }
            for c in text.chars() {
                line.text.push(if c.is_control() { ' ' } else { c });
                line.spots.push(spot);
            }
            line.area = line.area.union(spot);
            line.size = line.size.max(*size);
            last = Some(letter);
        }
        lines.retain(|line| !line.text.trim().is_empty());
        lines
    }

    /// El texto de una página. Una línea vacía separa los párrafos.
    pub fn text(&self, page: usize) -> String {
        paragraphs(&self.lines(page))
            .iter()
            .map(|p| p.iter().map(|line| line.text.trim()).collect::<Vec<_>>().join("\n"))
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    /// Dónde aparece un texto, sin distinguir mayúsculas ni tildes. Se encuentra igual partido en dos renglones, con un
    /// guion en medio o con las tildes sueltas, como las escriben algunos programas: al censurar, mejor de más.
    pub fn find(&self, page: usize, wanted: &str) -> Vec<Rect> {
        let skip = |c: char| {
            c.is_whitespace()
                || matches!(c, '-' | '\u{ad}' | '‐' | '‑' | '´' | '`' | '¨' | '˜' | '^' | 'ˆ' | '\u{300}'..='\u{36f}')
        };
        let base = |c: char| crate::tools::plain(c.encode_utf8(&mut [0; 4])).chars().filter(|c| !skip(*c)).collect::<Vec<_>>();
        let wanted: Vec<char> = wanted.chars().flat_map(base).collect();
        let lines = self.lines(page);
        let all: Vec<(char, Rect)> = lines
            .iter()
            .flat_map(|line| line.text.chars().zip(&line.spots))
            .flat_map(|(c, spot)| base(c).into_iter().map(|c| (c, *spot)))
            .collect();
        if wanted.is_empty() {
            return Vec::new();
        }
        let mut out: Vec<Rect> = Vec::new();
        for part in all.windows(wanted.len()).filter(|part| part.iter().zip(&wanted).all(|(a, b)| a.0 == *b)) {
            let first = out.len();
            let mut last = Rect::ZERO;
            for (_, spot) in part {
                // Seguidas en el mismo renglón, derecho o de lado, un solo rectángulo.
                let (away, tall) = (spot.center() - last.center(), spot.width().max(spot.height()) * 0.5);
                let beside = away.x.abs() < tall || away.y.abs() < tall;
                if out.len() > first && beside && !spot.inflate(tall, tall).intersect(last).is_zero_area() {
                    let area = out.last_mut().expect("hay uno");
                    *area = area.union(*spot);
                } else {
                    out.push(*spot);
                }
                last = *spot;
            }
        }
        out
    }
}

/// Líneas que van juntas: la separación y el tamaño cambian entre un párrafo y el siguiente.
pub fn paragraphs(lines: &[Line]) -> Vec<&[Line]> {
    lines
        .chunk_by(|a, b| {
            let gap = b.area.y0 - a.area.y1;
            (a.size - b.size).abs() < 0.15 * a.size && gap < 0.75 * a.size && b.area.y0 > a.area.y0 - 0.5 * a.size
        })
        .collect()
}

/// Dos letras dibujadas como una: quien busque «fin» debe encontrar «ﬁn».
fn apart(c: char) -> Option<&'static str> {
    Some(match c {
        'ﬀ' => "ff",
        'ﬁ' => "fi",
        'ﬂ' => "fl",
        'ﬃ' => "ffi",
        'ﬄ' => "ffl",
        'ﬅ' | 'ﬆ' => "st",
        _ => return None,
    })
}

/// No dibuja: apunta las letras.
struct Reader(Vec<Letter>);

impl<'a> Device<'a> for Reader {
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for glyph in run.glyphs() {
            let to = props.transform * glyph.transform();
            let wide = match &**glyph {
                hayro::hayro_interpret::font::Glyph::Outline(glyph) => glyph.advance_width(),
                hayro::hayro_interpret::font::Glyph::Type3(glyph) => glyph.advance_width(),
            };
            let text = match glyph.as_unicode() {
                Some(BfString::Char(c)) => c.to_string(),
                Some(BfString::String(text)) => text,
                None => continue,
            };
            let text = text.chars().map(|c| apart(c).map_or_else(|| c.to_string(), String::from)).collect();
            let at = to * Point::ZERO;
            let along = to * Point::new(wide.unwrap_or(500.0).into(), 0.0) - at;
            let size = (to * Point::new(0.0, 1000.0) - at).hypot();
            self.0.push(Letter { text, at, along, size });
        }
    }
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode, _: bool, _: bool) {}
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

/// Reparte un trabajo entre los núcleos y devuelve los resultados en orden. `start` prepara cada hilo.
pub fn spread<S, T: Send>(
    total: usize,
    start: impl Fn() -> Result<S, String> + Sync,
    work: impl Fn(&S, usize) -> Result<T, String> + Sync,
) -> Result<Vec<T>, String> {
    // Cada página puede ocupar cientos de megas al dibujarse: no más de ocho a la vez.
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8).min(total);
    let next = AtomicUsize::new(0);
    let mut done = std::thread::scope(|scope| {
        let run = || {
            let ready = start()?;
            let mut out = Vec::new();
            loop {
                let i = next.fetch_add(1, Relaxed);
                if i >= total {
                    return Ok(out);
                }
                out.push((i, work(&ready, i)?));
            }
        };
        let threads: Vec<_> = (0..threads).map(|_| scope.spawn(run)).collect();
        let failed = |_| Err(tr("Unexpected error with this PDF", "Error inesperado con este PDF").to_owned());
        let parts = threads.into_iter().map(|thread| thread.join().unwrap_or_else(failed));
        parts.collect::<Result<Vec<_>, String>>().map(|parts| parts.into_iter().flatten().collect::<Vec<(usize, T)>>())
    })?;
    done.sort_by_key(|(i, _)| *i);
    Ok(done.into_iter().map(|(_, made)| made).collect())
}

/// Hace algo con cada página. Cada hilo abre el PDF por su cuenta.
pub fn each<T: Send>(
    bytes: &Arc<Vec<u8>>,
    pages: &[usize],
    work: impl Fn(&Paper, usize) -> Result<T, String> + Sync,
) -> Result<Vec<T>, String> {
    spread(pages.len(), || Paper::open(bytes.clone()), |paper, i| work(paper, pages[i]))
}

/// De puntos por pulgada a escala.
pub fn dpi(n: usize) -> f32 {
    n as f32 / 72.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_words_however_they_are_written() {
        let line = |y: u32, text: &str| format!(r#"<text x="20" y="{y}" font-size="14">{text}</text>"#);
        let body = [line(40, "El ﬁnal de JOSÉ"), line(60, "secre-"), line(78, "to a\u{301}rbol")].concat();
        let pdf = crate::draw::pdf(&[crate::press::svg((300.0, 200.0), &body)]).unwrap();
        let paper = Paper::open(Arc::new(pdf)).unwrap();
        assert!(paper.text(0).contains("final"), "{}", paper.text(0));
        let found = |text| paper.find(0, text).len();
        assert_eq!([found("final"), found("jose"), found("José"), found("secreto"), found("árbol")], [1, 1, 1, 2, 1]);
        assert_eq!([found("joseph"), found(""), found("--")], [0, 0, 0]);
    }
}
