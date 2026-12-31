//! El fondo de filamentos, el vidrio esmerilado y el símbolo. El fondo lo dibuja la app, así que el vidrio es una copia
//! pequeña y desenfocada de ese mismo fondo, pintada bajo cada panel.
use crate::theme::{self, Palette};
use eframe::egui::epaint::{PathStroke, RectShape, RoundedRect, Shadow, tessellator::path};
use eframe::egui::{
    Color32, ColorImage, Context, Mesh, Painter, Pos2, Rect, Shape, TextureHandle, TextureOptions, Ui, Vec2, pos2, vec2,
};

use std::time::Duration;

type Rgb = [f32; 3];

/// Puntos de la ventana por cada punto de las copias pequeñas.
const CELL: f32 = 6.0;
const BLUR: f32 = 8.0;
/// Lo que el panel deja pasar.
const CLEAR: f32 = 0.58;
/// Desde qué gris se frena el brillo del vidrio oscuro, y de cuál no pasa.
const KNEE: f32 = 44.0;
const BRIGHTEST: f32 = 58.0;
/// Y en claro, el gris del que no baja.
const DARKEST: f32 = 230.0;
/// Las esquinas de un panel.
const ROUND: f32 = 20.0;
const LINES: usize = 54;
/// Cada cuántos puntos de ancho se dobla un hilo: más tramos en una ventana grande, para que no se vean los codos.
const STEP: f32 = 8.0;
/// La forma de las ondas está pensada para esta proporción; en otras se repiten más o menos, sin estirarse.
const SHAPE: f32 = 1.35;

fn rgb(color: Color32) -> Rgb {
    [color.r(), color.g(), color.b()].map(f32::from)
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

fn color(c: Rgb) -> Color32 {
    let [r, g, b] = c.map(|v| v.round().clamp(0.0, 255.0) as u8);
    Color32::from_rgb(r, g, b)
}

/// Un punto de un hilo: dónde, de qué color y cuánto se ve.
type Bead = (Pos2, Rgb, f32);

/// Dos cintas de hilos que se tuercen. `time`, en segundos, las mueve muy despacio.
fn strands(p: &Palette, size: Vec2, time: f32) -> impl Iterator<Item = Vec<Bead>> {
    let [light, deep] = p.crystal.map(rgb);
    let ribbons = [(0.62, 0.20, 0.0, light, rgb(p.accent)), (0.40, 0.17, 2.1, rgb(p.blobs[2]), deep)];
    let base = if p.dark { 0.05 } else { 0.10 };
    let steps = ((size.x / STEP).ceil() as usize).max(60);
    let stretch = (size.x / size.y.max(1.0) / SHAPE).clamp(0.75, 1.6);
    ribbons.into_iter().flat_map(move |(height, wave, phase, first, second)| {
        let phase = phase + time * 0.05;
        (0..LINES).map(move |line| {
            let t = line as f32 / (LINES - 1) as f32;
            let strength = base + 0.3 * ((t - 0.5).abs() * 2.0).powi(6);
            let start = 0.3 + 0.3 * t;
            (0..=steps)
                .map(|step| {
                    let u = step as f32 / steps as f32;
                    let x = u * stretch;
                    // Cada hilo se tuerce un poco después que el anterior: si todos se cruzaran a la vez, haría un nudo.
                    let twist = (t - 0.5) * 0.24 * (x * 5.2 + phase + t * 0.9).sin();
                    let y = height + wave * (x * 4.4 + phase).sin() + twist + 0.03 * (x * 9.0 + t * 2.0).sin();
                    let ends = (u / start).min((1.0 - u) / 0.25).clamp(0.0, 1.0);
                    let tint = mix(first, second, ((u - start) / (0.75 - start)).clamp(0.0, 1.0));
                    (pos2(u * size.x, y * size.y), tint, strength * ends)
                })
                .collect()
        })
    })
}

/// El color de un hilo. En claro, los tonos pálidos de los hilos apenas se distinguen del fondo: se oscurecen hacia el
/// acento, que en claro es oscuro, para que se vean sin llamar la atención.
fn ink(p: &Palette, tint: Rgb) -> Rgb {
    if p.dark { tint } else { mix(tint, rgb(p.accent), 0.55) }
}

/// Una imagen pequeña en números con decimales, para que al desenfocar no salgan escalones.
struct Field {
    width: usize,
    height: usize,
    points: Vec<Rgb>,
}

impl Field {
    /// El fondo y sus tres manchas.
    fn blobs(p: &Palette, size: Vec2, time: f32) -> Field {
        let (width, height) = ((size.x / CELL).ceil().max(1.0) as usize, (size.y / CELL).ceil().max(1.0) as usize);
        let strength = if p.dark { 0.42 } else { 0.7 };
        let places = [(0.23, 0.17, 0.31), (0.87, 0.09, 0.29), (0.76, 0.88, 0.30)];
        let blobs: Vec<_> = places
            .iter()
            .zip(p.blobs)
            .enumerate()
            .map(|(i, (&(x, y, radius), blob))| {
                let turn = time * 0.12 + i as f32 * 2.1;
                let at = vec2((x + 0.045 * turn.sin()) * size.x, (y + 0.035 * turn.cos()) * size.y);
                (at, radius * size.x, rgb(blob))
            })
            .collect();
        let points = (0..width * height)
            .map(|n| {
                let at = vec2((n % width) as f32 + 0.5, (n / width) as f32 + 0.5) * CELL;
                blobs.iter().fold(rgb(p.background), |under, (center, radius, blob)| {
                    let edge = ((radius + 170.0 - (at - *center).length()) / 340.0).clamp(0.0, 1.0);
                    mix(under, *blob, strength * edge * edge * (3.0 - 2.0 * edge))
                })
            })
            .collect();
        Field { width, height, points }
    }

    /// Los hilos, repartidos entre las celdas por donde pasan.
    fn thread(&mut self, p: &Palette, size: Vec2, time: f32) {
        for beads in strands(p, size, time) {
            for pair in beads.windows(2) {
                let ((from, tint, a), (to, _, b)) = (pair[0], pair[1]);
                let tint = ink(p, tint);
                let length = (to - from).length();
                // Pasos de media celda, y cada uno repartido entre las cuatro celdas que toca: si cayera entero en una,
                // los hilos saldrían a cuentas.
                let parts = (length * 2.0 / CELL).ceil().max(1.0);
                // Lo que un hilo de poco más de un punto de ancho cubre de una celda.
                let cover = length / parts * 1.1 / (CELL * CELL) * (a + b) / 2.0;
                for part in 0..parts as usize {
                    let at = (from + (to - from) * ((part as f32 + 0.5) / parts)).to_vec2() / CELL - vec2(0.5, 0.5);
                    let (x, y) = (at.x.floor(), at.y.floor());
                    let (fx, fy) = (at.x - x, at.y - y);
                    for (dx, dy, share) in
                        [(0, 0, (1.0 - fx) * (1.0 - fy)), (1, 0, fx * (1.0 - fy)), (0, 1, (1.0 - fx) * fy), (1, 1, fx * fy)]
                    {
                        let (cx, cy) = (x as isize + dx, y as isize + dy);
                        if cx < 0 || cy < 0 || cx as usize >= self.width || cy as usize >= self.height {
                            continue;
                        }
                        let point = &mut self.points[cy as usize * self.width + cx as usize];
                        let cover = cover * share;
                        *point = if p.dark { [0, 1, 2].map(|i| point[i] + tint[i] * cover) } else { mix(*point, tint, cover) };
                    }
                }
            }
        }
    }

    fn blur(&mut self) {
        let sigma = BLUR / CELL;
        let reach = (sigma * 2.5).ceil() as isize;
        let weights: Vec<f32> = (-reach..=reach).map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp()).collect();
        let total: f32 = weights.iter().sum();
        for (step, count, other, jump) in [(1, self.width, self.height, self.width), (self.width, self.height, self.width, 1)] {
            let mut line = vec![[0.0; 3]; count];
            for start in (0..other).map(|n| n * jump) {
                line.iter_mut().enumerate().for_each(|(i, out)| *out = self.points[start + i * step]);
                for i in 0..count {
                    let mut sum = [0.0; 3];
                    for (offset, weight) in (-reach..=reach).zip(&weights) {
                        let near = line[(i as isize + offset).clamp(0, count as isize - 1) as usize];
                        (0..3).for_each(|c| sum[c] += near[c] * weight);
                    }
                    self.points[start + i * step] = sum.map(|v| v / total);
                }
            }
        }
    }

    /// El color final de un panel: lo de detrás más vivo, y encima la superficie.
    fn frost(&mut self, p: &Palette) {
        let surface = rgb(p.surface);
        for point in &mut self.points {
            let gray = 0.2126 * point[0] + 0.7152 * point[1] + 0.0722 * point[2];
            let vivid = point.map(|v| (gray + (v - gray) * 1.5).clamp(0.0, 255.0));
            *point = mix(surface, vivid, CLEAR);
            // Donde se juntan muchos hilos, el vidrio brillaría tanto que las letras claras no se leerían.
            let gray = 0.2126 * point[0] + 0.7152 * point[1] + 0.0722 * point[2];
            if p.dark && gray > KNEE {
                let calm = KNEE + (BRIGHTEST - KNEE) * (1.0 - (-(gray - KNEE) / (BRIGHTEST - KNEE)).exp());
                *point = point.map(|v| v * calm / gray);
            } else if !p.dark && gray < DARKEST {
                *point = mix(*point, surface, (DARKEST - gray) / (255.0 - gray));
            }
        }
    }

    /// Con un poco de tramado: un degradado oscuro y estirado en 256 tonos sale a escalones.
    fn image(&self) -> ColorImage {
        const BAYER: [f32; 16] = [0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0];
        let pixels = self.points.iter().enumerate().map(|(n, &point)| {
            let (x, y) = (n % self.width, n / self.width);
            let shift = (BAYER[(y % 4) * 4 + x % 4] + 0.5) / 16.0 - 0.5;
            color(point.map(|v| v + shift))
        });
        ColorImage::new([self.width, self.height], pixels.collect())
    }
}

/// El fondo de la ventana y su copia para los paneles.
#[derive(Default)]
pub struct Scene {
    plain: Option<TextureHandle>,
    frosted: Option<TextureHandle>,
    seen: Option<(Rect, f32, Color32)>,
    /// Los segundos que lleva moviéndose.
    clock: f32,
    threads: Mesh,
}

impl Scene {
    /// Calcula el fondo si ha cambiado el tamaño, la hora o el tema, y lo pinta. `calm`, para no moverlo.
    pub fn paint(&mut self, ui: &Ui, whole: Rect, p: &Palette, calm: bool) {
        // Quince fondos por segundo bastan para algo tan lento, y ninguno si la ventana no está delante.
        if !calm && theme::moves(ui.ctx()) && ui.input(|i| i.focused) {
            self.clock += ui.input(|i| i.stable_dt).min(0.1);
            ui.ctx().request_repaint_after(Duration::from_millis(66));
        }
        let (painter, time) = (ui.painter(), (self.clock * 15.0).floor() / 15.0);
        // El acento cambia con cada paleta.
        if self.seen != Some((whole, time, p.accent)) {
            self.seen = Some((whole, time, p.accent));
            let mut field = Field::blobs(p, whole.size(), time);
            put(painter.ctx(), &mut self.plain, "plain", field.image());
            field.thread(p, whole.size(), time);
            field.blur();
            field.frost(p);
            put(painter.ctx(), &mut self.frosted, "frosted", field.image());
            self.threads = threads(p, whole, time);
        }
        let full = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        if let Some(plain) = &self.plain {
            painter.image(plain.id(), whole, full, Color32::WHITE);
        }
        painter.add(self.threads.clone());
    }

    /// Un panel de vidrio: sombra, copia desenfocada y un filo de luz arriba.
    pub fn pane(&self, painter: &Painter, rect: Rect, p: &Palette) {
        let (Some(frosted), Some((whole, ..))) = (&self.frosted, self.seen) else { return };
        let shade = if p.dark { Color32::from_black_alpha(120) } else { Color32::from_rgba_unmultiplied(39, 52, 74, 50) };
        let shadow = Shadow { offset: [0, 12], blur: 34, spread: 0, color: shade };
        painter.add(shadow.as_shape(rect, ROUND));
        let part = Rect::from_min_max(
            ((rect.min - whole.min) / whole.size()).to_pos2(),
            ((rect.max - whole.min) / whole.size()).to_pos2(),
        );
        painter.add(RectShape::filled(rect, ROUND, Color32::WHITE).with_texture(frosted.id(), part));
        let mut edge = Vec::new();
        path::rounded_rectangle(&mut edge, RoundedRect::new(rect.shrink(0.5), ROUND));
        let (top, rest) = if p.dark { (0.42, 0.09) } else { (1.0, 0.45) };
        let light = PathStroke::new_uv(1.0, move |bounds, at| {
            let down = ((at.y - bounds.top()) / 60.0).clamp(0.0, 1.0);
            Color32::WHITE.gamma_multiply(top + (rest - top) * down.sqrt())
        });
        painter.add(Shape::closed_line(edge, light));
    }
}

fn put(ctx: &Context, texture: &mut Option<TextureHandle>, name: &str, image: ColorImage) {
    match texture {
        Some(texture) => texture.set(image, TextureOptions::LINEAR),
        None => *texture = Some(ctx.load_texture(name, image, TextureOptions::LINEAR)),
    }
}

/// Los hilos nítidos: cada uno, una tira fina que se apaga hacia los lados.
fn threads(p: &Palette, whole: Rect, time: f32) -> Mesh {
    let mut mesh = Mesh::default();
    for beads in strands(p, whole.size(), time) {
        for (i, &(at, tint, strength)) in beads.iter().enumerate() {
            let along = beads[(i + 1).min(beads.len() - 1)].0 - beads[i.saturating_sub(1)].0;
            let side = along.normalized().rot90() * 1.1;
            // En oscuro la luz se suma: donde los hilos se juntan, brillan.
            let middle = color(ink(p, tint)).gamma_multiply(strength);
            let middle = if p.dark { middle.additive() } else { middle };
            let first = mesh.vertices.len() as u32;
            for (shift, color) in [(-side, Color32::TRANSPARENT), (Vec2::ZERO, middle), (side, Color32::TRANSPARENT)] {
                mesh.colored_vertex(whole.min + at.to_vec2() + shift, color);
            }
            if i > 0 {
                for n in [first, first + 1] {
                    mesh.add_triangle(n - 3, n - 2, n);
                    mesh.add_triangle(n - 2, n + 1, n);
                }
            }
        }
    }
    mesh
}

/// Diez rombos de Penrose en un cuadro de 100: cinco anchos en estrella y cinco estrechos que cierran el decágono. Con cada
/// uno, su tono, de 0 a 1.
fn rhombs() -> Vec<([Pos2; 4], f32)> {
    let edge = |degrees: f32| Vec2::angled(degrees.to_radians()) * 28.0;
    let center = pos2(50.0, 50.0);
    let wide = (0..5).map(|i| {
        let (a, b) = (edge(i as f32 * 72.0 - 126.0), edge(i as f32 * 72.0 - 54.0));
        ([center, center + a, center + a + b, center + b], i as f32 / 5.0)
    });
    let narrow = (0..5).map(|i| {
        let turn = i as f32 * 72.0 - 54.0;
        let (start, a, b) = (center + edge(turn), edge(turn - 72.0), edge(turn + 72.0));
        ([start, start + a, start + a + b, start + b], 0.95 - i as f32 * 0.1)
    });
    wide.chain(narrow).collect()
}

/// El icono de la app, en SVG: el símbolo sobre un cuadro de esquinas continuas. Para 24 píxeles o menos, `small`: el
/// símbolo ocupa más y pierde los tonos intermedios.
pub fn icon(p: &Palette, small: bool) -> String {
    const WHITE: Rgb = [255.0; 3];
    const SQUARE: &str = r#"d="M64 4C108 4 124 20 124 64s-16 60-60 60S4 108 4 64 20 4 64 4Z""#;
    let hex = |c: Rgb| color(c).to_hex()[..7].to_owned();
    let [light, deep] = p.crystal.map(rgb);
    let (top, bottom) = if p.dark {
        (mix(rgb(p.blobs[0]), WHITE, 0.04), mix(rgb(p.background), rgb(p.blobs[0]), 0.18))
    } else {
        (mix(deep, WHITE, 0.12), mix(deep, [0.0; 3], 0.35))
    };
    let (bright, dim) = if p.dark { (WHITE, mix(deep, WHITE, 0.25)) } else { (mix(light, WHITE, 0.8), mix(deep, WHITE, 0.4)) };
    let grow = if small { 1.08 } else { 0.9 };
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128">
<linearGradient id="a" x2="0" y2="1"><stop stop-color="{}"/><stop offset="1" stop-color="{}"/></linearGradient>
<linearGradient id="b" x2="0" y2="1"><stop stop-color="#fff" stop-opacity=".6"/><stop offset=".5" stop-color="#fff" stop-opacity=".1"/><stop offset="1" stop-color="#fff" stop-opacity=".35"/></linearGradient>
<path {SQUARE} fill="url(#a)" stroke="url(#b)" stroke-width="2"/>
"##,
        hex(top),
        hex(bottom)
    );
    for (n, (corners, tone)) in rhombs().into_iter().enumerate() {
        let tone = match small {
            true if n < 5 => 0.0,
            true => 0.9,
            false => tone,
        };
        let points = corners.map(|at| format!("{:.2},{:.2}", 64.0 + (at.x - 50.0) * grow, 64.0 + (at.y - 50.0) * grow)).join(" ");
        // En pequeño, una separación oscura mantiene la estrella legible.
        let (opacity, line) = if small {
            (1.0, format!(r#"stroke="{}" stroke-width="5""#, hex(mix(top, bottom, 0.5))))
        } else {
            (0.92 - 0.3 * tone, r##"stroke="#fff" stroke-opacity=".5""##.into())
        };
        let fill = hex(mix(bright, dim, tone));
        svg += &format!("<polygon points=\"{points}\" fill=\"{fill}\" fill-opacity=\"{opacity:.2}\" {line}/>\n");
    }
    svg + "</svg>\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: Rgb) -> f32 {
        let [r, g, b] = c.map(|v| v / 255.0).map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    fn contrast(a: Rgb, b: Rgb) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// En cada punto del vidrio, en los dos temas, a lo largo del movimiento y con ventanas de varias medidas.
    #[test]
    fn text_reads_on_every_point_of_the_glass() {
        for p in &theme::Stone::ALL.into_iter().flat_map(theme::Stone::palettes).collect::<Vec<_>>() {
            assert!(contrast(rgb(p.on_accent), rgb(p.accent)) >= 4.5);
            let fronts = [p.text, p.muted, p.accent, p.error].map(rgb);
            let mut worst = [f32::MAX; 4];
            let mut check = |back: Rgb| {
                worst.iter_mut().zip(fronts).for_each(|(worst, front)| *worst = worst.min(contrast(front, back)));
            };
            [p.surface, p.accent_soft].map(rgb).into_iter().for_each(&mut check);
            for size in [vec2(760.0, 520.0), vec2(1040.0, 720.0), vec2(1920.0, 1080.0)] {
                for time in (0..12).map(|n| n as f32 * 11.0) {
                    let mut field = Field::blobs(p, size, time);
                    field.thread(p, size, time);
                    field.blur();
                    field.frost(p);
                    for &point in &field.points {
                        check(point);
                        // Los botones y los campos son velos blancos o negros.
                        for veil in [p.inset, p.field] {
                            check(point.map(|v| v * (1.0 - f32::from(veil.a()) / 255.0) + f32::from(veil.r())));
                        }
                    }
                }
            }
            println!("oscuro: {}; texto, secundario, acento y error: {worst:.2?}", p.dark);
            assert!(worst.iter().all(|&contrast| contrast >= 4.5), "{worst:?}");
        }
    }

    /// Los iconos que se instalan son los que dibuja la app. Con `NAICA_ICONS=1` se vuelven a escribir.
    #[test]
    fn installed_icons_match_the_symbol() {
        for (file, small) in [("naica.svg", false), ("naica-small.svg", true)] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join(file);
            let drawn = icon(&theme::DARK, small);
            if std::env::var_os("NAICA_ICONS").is_some() {
                std::fs::write(&path, &drawn).unwrap();
            }
            // Git en Windows puede cambiar los finales de línea.
            assert!(std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n") == drawn, "{file}");
        }
    }

    #[test]
    fn rhombs_close_the_decagon() {
        let all = rhombs();
        let area = |c: &[Pos2; 4]| {
            let (a, b) = (c[1] - c[0], c[3] - c[0]);
            (a.x * b.y - a.y * b.x).abs()
        };
        let sum: f32 = all.iter().map(|(corners, _)| area(corners)).sum();
        // Un decágono regular del mismo lado: ni huecos ni piezas encimadas.
        let decagon = 2.5 * 28.0f32.powi(2) / 18f32.to_radians().tan();
        assert!((sum - decagon).abs() < 1.0, "{sum} {decagon}");
        assert!(all.iter().flat_map(|(corners, _)| corners).all(|at| (*at - pos2(50.0, 50.0)).length() < 50.0));
    }
}
